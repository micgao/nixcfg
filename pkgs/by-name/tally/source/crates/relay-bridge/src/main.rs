//! relay-bridge: the gadget-lane execution gate (design §4.3 Skye, §4.4 Nova).
//!
//! Same gate state machine as the Letta door (relay-doors), with the lane's own
//! mechanics: staging/installation are bridge-local files the resident reads only
//! through the bridge's tool socket; the wake is a Muse Gadget SDK pointer message
//! into the resident's fixed side chat; the resident's turn end (the gadget call's
//! `--wait` return) is the termination evidence. A gadget turn cannot be
//! force-stopped from outside: Relay's seal is the enforcement, and the bridge
//! records that honestly when a termination lands mid-turn.
//!
//! `send_enabled: false` is the rehearsal posture: wakes are journaled as simulated
//! and no message ever reaches the resident's real chat; a rehearsal driver
//! completes turns with `simulate-turn`.
use base64::Engine as _;
use relay_core::clock::{Clock, SystemClock};
use relay_core::ids::sha256_hex;
use relay_core::ops::{
    ActionEvidence, ActionKind, DeliveryAction, OpResult, ReplyEvidence, ReplyKind, RoomError, RoomOp,
    WakeOutcome,
};
use relay_core::Room;
use relay_doors::gate::GateJournal;
use relay_doors::http_room::HttpRoom;
use relay_doors::toolproto::{ToolRequest, ToolResponse};
use serde::Deserialize;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Deserialize)]
struct BridgeConfig {
    resident: String,
    credential_file: PathBuf,
    room_url: String,
    session_id: String,
    state_dir: PathBuf,
    tool_socket: PathBuf,
    #[serde(default)]
    send_enabled: bool,
    #[serde(default = "default_gadget")]
    musegadget_cmd: Vec<String>,
    #[serde(default = "default_hb")]
    heartbeat_ms: i64,
    #[serde(default = "default_poll")]
    poll_ms: u64,
    #[serde(default = "default_name")]
    display_name: String,
}

fn default_gadget() -> Vec<String> {
    vec!["musegadget".to_string()]
}
fn default_hb() -> i64 {
    30_000
}
fn default_poll() -> u64 {
    1000
}
fn default_name() -> String {
    "Tally".to_string()
}

struct Bridge {
    cfg: BridgeConfig,
    credential: String,
    journal: GateJournal,
    room: HttpRoom,
    clock: Arc<SystemClock>,
}

impl Bridge {
    fn now(&self) -> i64 {
        self.clock.now_ms()
    }
    fn staged_path(&self, display: &str) -> PathBuf {
        self.cfg.state_dir.join("staged").join(format!("{display}.eml"))
    }
    fn installed_path(&self, display: &str) -> PathBuf {
        self.cfg.state_dir.join("installed").join(format!("{display}.eml"))
    }
    fn reply_path(&self, display: &str, kind: &str) -> PathBuf {
        self.cfg.state_dir.join("replies").join(format!("{display}.{}", kind.to_lowercase()))
    }
    fn turn_out(&self, runtime_id: &str) -> PathBuf {
        self.cfg.state_dir.join("turns").join(format!("{runtime_id}.out"))
    }
    fn turn_done(&self, runtime_id: &str) -> PathBuf {
        self.cfg.state_dir.join("turns").join(format!("{runtime_id}.done"))
    }

    fn call(&mut self, op_id: &str, op: RoomOp) -> Result<OpResult, RoomError> {
        self.room.call(&self.credential, op_id, op)
    }

    fn step(&mut self) {
        // 1. pull actions; journal new ones; re-ack any whose evidence is complete.
        if let Ok(OpResult::Actions { actions }) = self.call("", RoomOp::PullActions) {
            for a in actions {
                match self.journal.action(&a.action_id) {
                    Ok(Some(rec)) => {
                        if matches!(rec.state.as_str(), "WOKEN" | "WAKE_FAILED" | "WAKE_AMBIGUOUS" | "LOCAL_DONE") {
                            self.send_ack(&a.action_id);
                        }
                    }
                    Ok(None) => {
                        let _ = self.journal.record_action(&a, self.now());
                    }
                    Err(_) => {}
                }
            }
        }
        // 2. advance actions
        if let Ok(recs) = self.journal.unacked_actions() {
            for rec in recs {
                self.advance_action(rec.action, &rec.state);
            }
        }
        // 3. advance runtimes
        if let Ok(rts) = self.journal.runtimes_in(&["STARTING", "ADMITTED", "INSTALLED", "RUNNING", "TERMINATED"]) {
            for rt in rts {
                self.advance_runtime(&rt);
            }
        }
        // 4. heartbeats
        let now = self.now();
        if let Ok(rts) = self.journal.runtimes_in(&["RUNNING"]) {
            for rt in rts {
                if now >= rt.last_heartbeat.unwrap_or(0) + self.cfg.heartbeat_ms {
                    if self.call("", RoomOp::Heartbeat { grant_id: rt.grant_id.clone(), runtime_id: rt.runtime_id.clone() }).is_ok() {
                        let _ = self.journal.heartbeat(&rt.runtime_id, now);
                    }
                }
            }
        }
    }

    fn send_ack(&mut self, action_id: &str) {
        let Ok(Some(rec)) = self.journal.action(action_id) else { return };
        let ev = rec.evidence.clone().unwrap_or(ActionEvidence {
            staged_file_sha256: None,
            staged_body_sha256: None,
            staged_ref: None,
            wake: WakeOutcome::NotApplicable,
            note: None,
        });
        let op = RoomOp::AckAction { action_id: action_id.to_string(), evidence: ev };
        match self.call(&format!("ack:{action_id}"), op) {
            Ok(_) | Err(RoomError::Rejected(_)) => {
                let _ = self.journal.set_action(action_id, "ACKED", None);
            }
            Err(RoomError::Unavailable(_)) => {}
        }
    }

    fn advance_action(&mut self, a: DeliveryAction, state: &str) {
        let id = a.action_id.clone();
        match state {
            "RECORDED" => match a.kind {
                ActionKind::Deliver => {
                    if self.journal.is_closed(&a.grant_id).unwrap_or(false) {
                        let ev = ActionEvidence {
                            staged_file_sha256: None,
                            staged_body_sha256: None,
                            staged_ref: None,
                            wake: WakeOutcome::NotApplicable,
                            note: Some("admission already closed locally".into()),
                        };
                        let _ = self.journal.set_action(&id, "LOCAL_DONE", Some(&ev));
                        return;
                    }
                    let Some(material) = &a.material else {
                        let ev = ActionEvidence {
                            staged_file_sha256: None,
                            staged_body_sha256: None,
                            staged_ref: None,
                            wake: WakeOutcome::Failed { reason: "deliver action without material".into() },
                            note: None,
                        };
                        let _ = self.journal.set_action(&id, "LOCAL_DONE", Some(&ev));
                        return;
                    };
                    let path = self.staged_path(&a.grant_display);
                    if let Some(parent) = path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    match std::fs::write(&path, &material.bytes) {
                        Ok(()) => {
                            let ev = ActionEvidence {
                                staged_file_sha256: Some(sha256_hex(&material.bytes)),
                                staged_body_sha256: Some(sha256_hex(&material.bytes[material.body_offset..])),
                                staged_ref: Some(format!("bridge-staged:{}", a.grant_display)),
                                wake: WakeOutcome::NotApplicable,
                                note: None,
                            };
                            let _ = self.journal.set_action(&id, "STAGED", Some(&ev));
                            self.advance_action(a, "STAGED");
                        }
                        Err(e) => {
                            let ev = ActionEvidence {
                                staged_file_sha256: None,
                                staged_body_sha256: None,
                                staged_ref: None,
                                wake: WakeOutcome::Failed { reason: format!("staging failed: {e}") },
                                note: None,
                            };
                            let _ = self.journal.set_action(&id, "LOCAL_DONE", Some(&ev));
                        }
                    }
                }
                ActionKind::Terminate => {
                    if let Ok(Some(rt)) = self.journal.runtime_for_grant(&a.grant_id) {
                        if ["STARTING", "ADMITTED", "INSTALLED", "RUNNING"].contains(&rt.state.as_str()) {
                            self.end_runtime(&rt, None, "terminated by Relay");
                        }
                    } else {
                        let _ = self.journal.close_grant(&a.grant_id, "terminated by Relay", self.now());
                    }
                    let ev = ActionEvidence {
                        staged_file_sha256: None,
                        staged_body_sha256: None,
                        staged_ref: None,
                        wake: WakeOutcome::NotApplicable,
                        note: Some("gadget turns cannot be force-stopped; the admission is sealed".into()),
                    };
                    let _ = self.journal.set_action(&id, "LOCAL_DONE", Some(&ev));
                }
                ActionKind::Revoke => {
                    let _ = self.journal.close_grant(&a.grant_id, "revoked by Relay", self.now());
                    let _ = std::fs::remove_file(self.staged_path(&a.grant_display));
                    let ev = ActionEvidence {
                        staged_file_sha256: None,
                        staged_body_sha256: None,
                        staged_ref: None,
                        wake: WakeOutcome::NotApplicable,
                        note: None,
                    };
                    let _ = self.journal.set_action(&id, "LOCAL_DONE", Some(&ev));
                }
            },
            "STAGED" => {
                // Journal the wake attempt before any external effect (§3.6).
                let _ = self.journal.set_action(&id, "WAKING", None);
                let runtime_id = format!("gadget-{id}");
                let item = a.relay_item.clone().unwrap_or_default();
                let pointer = format!(
                    "{name} · Household letter {item}\nA letter has been granted to you in this conversation. \
                     Work it with relay-tool: await, read, then answer (tool or reply). \
                     Runtime: {runtime_id} · Action reference: {id}",
                    name = self.cfg.display_name
                );
                let ev = if self.cfg.send_enabled {
                    let _ = self.journal.start_runtime(&runtime_id, &a.grant_id, &id, self.now());
                    let out_path = self.turn_out(&runtime_id);
                    let done_path = self.turn_done(&runtime_id);
                    if let Some(parent) = out_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let cmd = self.cfg.musegadget_cmd.clone();
                    let session = self.cfg.session_id.clone();
                    std::thread::spawn(move || {
                        let output = std::process::Command::new(&cmd[0])
                            .args(&cmd[1..])
                            .args(["send-user-msg", "--session-id", &session, "--wait"])
                            .arg(&pointer)
                            .output();
                        let text = match output {
                            Ok(o) => {
                                let mut t = String::from_utf8_lossy(&o.stdout).to_string();
                                if !o.status.success() {
                                    t.push_str(&format!("\n[gadget exit {}: {}]", o.status, String::from_utf8_lossy(&o.stderr)));
                                }
                                t
                            }
                            Err(e) => format!("[gadget spawn failed: {e}]"),
                        };
                        let _ = std::fs::write(&out_path, text);
                        let _ = std::fs::write(&done_path, "done");
                    });
                    ActionEvidence {
                        staged_file_sha256: None,
                        staged_body_sha256: None,
                        staged_ref: None,
                        wake: WakeOutcome::Submitted { wake_ref: format!("gadget:{}", self.cfg.session_id) },
                        note: None,
                    }
                } else {
                    let _ = self.journal.start_runtime(&runtime_id, &a.grant_id, &id, self.now());
                    ActionEvidence {
                        staged_file_sha256: None,
                        staged_body_sha256: None,
                        staged_ref: None,
                        wake: WakeOutcome::Submitted { wake_ref: format!("gadget-simulated:{}", self.cfg.session_id) },
                        note: Some("SIMULATED wake: send disabled; no message reached the resident".into()),
                    }
                };
                // Preserve the staged digests recorded in the STAGED evidence.
                let mut ev = ev;
                if let Ok(Some(rec)) = self.journal.action(&id) {
                    if let Some(prev) = rec.evidence {
                        ev.staged_file_sha256 = prev.staged_file_sha256;
                        ev.staged_body_sha256 = prev.staged_body_sha256;
                        ev.staged_ref = prev.staged_ref;
                    }
                }
                let _ = self.journal.set_action(&id, "WOKEN", Some(&ev));
                self.send_ack(&id);
            }
            "WAKING" => {
                let mut ev = ActionEvidence {
                    staged_file_sha256: None,
                    staged_body_sha256: None,
                    staged_ref: None,
                    wake: WakeOutcome::Ambiguous,
                    note: Some("bridge interrupted mid-wake; never repeated blindly".into()),
                };
                if let Ok(Some(rec)) = self.journal.action(&id) {
                    if let Some(prev) = rec.evidence {
                        ev.staged_file_sha256 = prev.staged_file_sha256;
                        ev.staged_body_sha256 = prev.staged_body_sha256;
                        ev.staged_ref = prev.staged_ref;
                    }
                }
                let _ = self.journal.set_action(&id, "WAKE_AMBIGUOUS", Some(&ev));
                self.send_ack(&id);
            }
            "WOKEN" | "WAKE_FAILED" | "WAKE_AMBIGUOUS" | "LOCAL_DONE" => {
                self.send_ack(&id);
            }
            _ => {}
        }
    }

    fn advance_runtime(&mut self, rt: &relay_doors::gate::RuntimeRec) {
        let Ok(Some(rec)) = self.journal.action(&rt.action_id) else { return };
        let a = rec.action;
        let now = self.now();
        match rt.state.as_str() {
            "STARTING" => {
                if self.journal.is_closed(&a.grant_id).unwrap_or(false) {
                    self.end_runtime(rt, None, "admission closed before entry");
                    return;
                }
                let op = RoomOp::Enter {
                    grant_id: a.grant_id.clone(),
                    nonce: a.nonce.clone().unwrap_or_default(),
                    runtime_id: rt.runtime_id.clone(),
                };
                match self.call(&format!("enter:{}:{}", a.grant_id, rt.runtime_id), op) {
                    Ok(OpResult::Admitted { .. }) => {
                        if self.journal.is_closed(&a.grant_id).unwrap_or(false) {
                            self.end_runtime(rt, None, "admission acknowledgement arrived after local closure");
                        } else {
                            let _ = self.journal.set_runtime(&rt.runtime_id, "ADMITTED");
                        }
                    }
                    Ok(_) => {}
                    Err(RoomError::Rejected(r)) => {
                        let _ = self.journal.refuse_runtime(
                            &rt.runtime_id,
                            &a.grant_id,
                            &a.action_id,
                            &format!("room refused entry: {:?}: {}", r.code, r.detail),
                            now,
                        );
                    }
                    Err(RoomError::Unavailable(_)) => {}
                }
            }
            "ADMITTED" => {
                let staged = self.staged_path(&a.grant_display);
                let installed = self.installed_path(&a.grant_display);
                if let Some(parent) = installed.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                match std::fs::copy(&staged, &installed).and_then(|_| std::fs::read(&installed)) {
                    Ok(bytes) => {
                        let off = a.material.as_ref().map(|m| m.body_offset).unwrap_or(0);
                        let _ = self.journal.set_installed(
                            &rt.runtime_id,
                            &format!("bridge-installed:{}", a.grant_display),
                            &sha256_hex(&bytes),
                            &sha256_hex(&bytes[off.min(bytes.len())..]),
                            now,
                        );
                    }
                    Err(e) => self.end_runtime(rt, None, &format!("installation failed: {e}")),
                }
            }
            "INSTALLED" => {
                let op = RoomOp::Receipt {
                    grant_id: a.grant_id.clone(),
                    runtime_id: rt.runtime_id.clone(),
                    file_sha256: rt.file_sha256.clone().unwrap_or_default(),
                    body_sha256: rt.body_sha256.clone().unwrap_or_default(),
                    installation_ref: rt.installed_ref.clone().unwrap_or_default(),
                };
                match self.call(&format!("receipt:{}:{}", a.grant_id, rt.runtime_id), op) {
                    Ok(_) => {
                        let _ = self.journal.set_runtime(&rt.runtime_id, "RUNNING");
                        let _ = self.journal.heartbeat(&rt.runtime_id, now);
                    }
                    Err(RoomError::Rejected(r)) => {
                        self.end_runtime(rt, None, &format!("receipt refused: {:?}", r.code));
                    }
                    Err(RoomError::Unavailable(_)) => {}
                }
            }
            "RUNNING" => {
                if self.turn_done(&rt.runtime_id).exists() {
                    let text = std::fs::read_to_string(self.turn_out(&rt.runtime_id)).unwrap_or_default();
                    let text = text.trim().to_string();
                    self.end_runtime(rt, if text.is_empty() { None } else { Some(text) }, "gadget turn ended");
                }
            }
            "TERMINATED" => {
                let op = RoomOp::Terminated {
                    grant_id: a.grant_id.clone(),
                    runtime_id: rt.runtime_id.clone(),
                    installed: rt.installed_ref.is_some(),
                    reply: rt.reply.clone(),
                };
                match self.call(&format!("terminated:{}:{}", a.grant_id, rt.runtime_id), op) {
                    Ok(_) | Err(RoomError::Rejected(_)) => {
                        let _ = self.journal.set_runtime(&rt.runtime_id, "REPORTED");
                    }
                    Err(RoomError::Unavailable(_)) => {}
                }
            }
            _ => {}
        }
    }

    fn end_runtime(&mut self, rt: &relay_doors::gate::RuntimeRec, final_text: Option<String>, note: &str) {
        let Ok(Some(rec)) = self.journal.action(&rt.action_id) else { return };
        let display = rec.action.grant_display.clone();
        let reply = if rt.installed_ref.is_some() {
            let mut found = None;
            for (kind, rk) in [("done", ReplyKind::Done), ("unfinished", ReplyKind::Unfinished)] {
                let p = self.reply_path(&display, kind);
                if let Ok(bytes) = std::fs::read(&p) {
                    found = Some(ReplyEvidence {
                        kind: rk,
                        sha256: sha256_hex(&bytes),
                        bytes,
                        file_ref: format!("bridge-reply:{display}.{kind}"),
                    });
                    break;
                }
            }
            found.or_else(|| {
                final_text.map(|t| {
                    let bytes = t.into_bytes();
                    ReplyEvidence { kind: ReplyKind::Ordinary, sha256: sha256_hex(&bytes), bytes, file_ref: "gadget final-turn text".into() }
                })
            })
        } else {
            None
        };
        // Working files move to the bridge's service-only archive.
        let archive = self.cfg.state_dir.join("archive").join(&display);
        let _ = std::fs::create_dir_all(&archive);
        let _ = std::fs::rename(self.installed_path(&display), archive.join("letter.eml"));
        let _ = std::fs::remove_file(self.staged_path(&display));
        let _ = self.journal.close_grant(&rt.grant_id, note, self.now());
        let _ = self.journal.set_terminated(&rt.runtime_id, reply.as_ref(), note, self.now());
    }
}

/// Tool socket for the gadget lane: same protocol as the XDDD gate, backed by
/// bridge-local files instead of the broker.
fn handle_bridge_tool(
    req: &ToolRequest,
    journal: &GateJournal,
    state_dir: &std::path::Path,
    room: &mut HttpRoom,
    credential: &str,
) -> ToolResponse {
    let err = |msg: &str| ToolResponse {
        ok: false,
        error: Some(msg.to_string()),
        installation_ref: None,
        grant_display: None,
        bytes_b64: None,
        file_sha256: None,
        result: None,
        rejection: None,
    };
    let runtime = match journal.runtime(&req.runtime_id) {
        Ok(Some(r)) => r,
        Ok(None) => return err("unknown runtime"),
        Err(e) => return err(&e.to_string()),
    };
    if runtime.action_id != req.action_ref {
        return err("action reference does not match this runtime");
    }
    if journal.is_closed(&runtime.grant_id).unwrap_or(true) {
        return err("this turn's working material is closed");
    }
    let display = match journal.action(&runtime.action_id) {
        Ok(Some(rec)) => rec.action.grant_display.clone(),
        _ => return err("bridge journal has no action for this runtime"),
    };
    match req.kind.as_str() {
        "await" => {
            let deadline = std::time::Instant::now()
                + std::time::Duration::from_millis(req.timeout_ms.unwrap_or(120_000).max(0) as u64);
            loop {
                match journal.runtime(&req.runtime_id) {
                    Ok(Some(r)) if r.state == "INSTALLED" || r.state == "RUNNING" => {
                        return ToolResponse {
                            ok: true,
                            error: None,
                            installation_ref: r.installed_ref.clone(),
                            grant_display: Some(display),
                            bytes_b64: None,
                            file_sha256: None,
                            result: None,
                            rejection: None,
                        };
                    }
                    Ok(Some(r)) if r.state == "SEALED" || r.state == "TERMINATED" => {
                        return err("runtime closed");
                    }
                    _ => {
                        if std::time::Instant::now() > deadline {
                            return err("timed out waiting for installation");
                        }
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                }
            }
        }
        "read" => {
            let path = state_dir.join("installed").join(format!("{display}.eml"));
            match std::fs::read(&path) {
                Ok(bytes) => ToolResponse {
                    ok: true,
                    error: None,
                    installation_ref: None,
                    grant_display: Some(display),
                    bytes_b64: Some(base64::engine::general_purpose::STANDARD.encode(&bytes)),
                    file_sha256: Some(sha256_hex(&bytes)),
                    result: None,
                    rejection: None,
                },
                Err(e) => err(&format!("installed letter unreadable: {e}")),
            }
        }
        "tool" => {
            let Some(call) = req.tool.clone() else { return err("tool request without a call") };
            let op_id = format!(
                "tool-{}",
                &sha256_hex(format!("{}:{}:{}", req.runtime_id, req.action_ref, serde_json::to_string(&call).unwrap_or_default()).as_bytes())[..24]
            );
            let op = RoomOp::Tool { grant_id: runtime.grant_id.clone(), runtime_id: req.runtime_id.clone(), call };
            match room.call(credential, &op_id, op) {
                Ok(result) => ToolResponse {
                    ok: true,
                    error: None,
                    installation_ref: None,
                    grant_display: None,
                    bytes_b64: None,
                    file_sha256: None,
                    result: Some(result),
                    rejection: None,
                },
                Err(RoomError::Rejected(rj)) => ToolResponse {
                    ok: true,
                    error: None,
                    installation_ref: None,
                    grant_display: None,
                    bytes_b64: None,
                    file_sha256: None,
                    result: None,
                    rejection: Some(rj),
                },
                Err(RoomError::Unavailable(m)) => err(&format!("UNAVAILABLE: {m}")),
            }
        }
        "write_reply" => {
            let kind = req.reply_kind.as_deref().unwrap_or("DONE").to_lowercase();
            let bytes = req
                .bytes_b64
                .as_deref()
                .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
                .unwrap_or_default();
            let dir = state_dir.join("replies");
            let _ = std::fs::create_dir_all(&dir);
            match std::fs::write(dir.join(format!("{display}.{kind}")), bytes) {
                Ok(()) => ToolResponse {
                    ok: true,
                    error: None,
                    installation_ref: None,
                    grant_display: None,
                    bytes_b64: None,
                    file_sha256: None,
                    result: None,
                    rejection: None,
                },
                Err(e) => err(&e.to_string()),
            }
        }
        other => err(&format!("unknown tool request kind {other}")),
    }
}

fn load_cfg(path: &str) -> BridgeConfig {
    serde_json::from_str(&std::fs::read_to_string(path).expect("read bridge config")).expect("parse bridge config")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().cloned().unwrap_or_default();
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1).cloned());
    let cfg = load_cfg(&get("--config").expect("--config"));
    match mode.as_str() {
        "serve" => serve(cfg),
        "simulate-turn" => {
            let action = get("--action").expect("--action");
            let final_text = get("--final-text").unwrap_or_default();
            let journal = GateJournal::open(&cfg.state_dir.join("bridge.sqlite")).expect("bridge journal");
            // Find the runtime for this action and wait for the serve loop to bring
            // it to RUNNING; then drop the completion marker it is waiting for.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
            loop {
                let rts = journal.runtimes_in(&["STARTING", "ADMITTED", "INSTALLED", "RUNNING"]).unwrap_or_default();
                if let Some(rt) = rts.iter().find(|r| r.action_id == action) {
                    if rt.state == "RUNNING" {
                        let out = cfg.state_dir.join("turns").join(format!("{}.out", rt.runtime_id));
                        let done = cfg.state_dir.join("turns").join(format!("{}.done", rt.runtime_id));
                        if let Some(p) = out.parent() {
                            let _ = std::fs::create_dir_all(p);
                        }
                        std::fs::write(&out, &final_text).expect("write simulated turn output");
                        std::fs::write(&done, "simulated").expect("write simulated done marker");
                        println!("simulate-turn: {} marked complete (SIMULATED)", rt.runtime_id);
                        return;
                    }
                }
                if std::time::Instant::now() > deadline {
                    eprintln!("simulate-turn: runtime for {action} never reached RUNNING");
                    std::process::exit(1);
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
        "status" => {
            let journal = GateJournal::open(&cfg.state_dir.join("bridge.sqlite")).expect("bridge journal");
            let actions = journal.unacked_actions().unwrap_or_default();
            let rts = journal
                .runtimes_in(&["STARTING", "ADMITTED", "INSTALLED", "RUNNING", "TERMINATED", "REPORTED", "SEALED", "REFUSED"])
                .unwrap_or_default();
            println!(
                "{}",
                serde_json::json!({
                    "resident": cfg.resident, "send_enabled": cfg.send_enabled,
                    "unacked_actions": actions.iter().map(|a| serde_json::json!({"id": a.action.action_id, "state": a.state})).collect::<Vec<_>>(),
                    "runtimes": rts.iter().map(|r| serde_json::json!({"id": r.runtime_id, "state": r.state, "action": r.action_id})).collect::<Vec<_>>(),
                })
            );
        }
        _ => {
            eprintln!("usage: relay-bridge serve|simulate-turn|status --config C");
            std::process::exit(64);
        }
    }
}

fn serve(cfg: BridgeConfig) {
    for sub in ["staged", "installed", "replies", "turns", "archive"] {
        let _ = std::fs::create_dir_all(cfg.state_dir.join(sub));
    }
    let credential = std::fs::read_to_string(&cfg.credential_file).expect("read bridge credential").trim().to_string();
    let journal = GateJournal::open(&cfg.state_dir.join("bridge.sqlite")).expect("open bridge journal");

    // Tool socket thread.
    {
        let socket_path = cfg.tool_socket.clone();
        let state_dir = cfg.state_dir.clone();
        let room_url = cfg.room_url.clone();
        let credential = credential.clone();
        std::thread::spawn(move || {
            if socket_path.exists() {
                let _ = std::fs::remove_file(&socket_path);
            }
            if let Some(parent) = socket_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let listener = UnixListener::bind(&socket_path).expect("bind bridge tool socket");
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&socket_path, std::fs::Permissions::from_mode(0o600));
            }
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(match stream.try_clone() {
                    Ok(s) => s,
                    Err(_) => continue,
                });
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                let resp = match serde_json::from_str::<ToolRequest>(&line) {
                    Ok(req) => {
                        let journal = match GateJournal::open(&state_dir.join("bridge.sqlite")) {
                            Ok(j) => j,
                            Err(e) => {
                                let _ = stream.write_all(format!("{{\"ok\":false,\"error\":\"journal: {e}\"}}\n").as_bytes());
                                continue;
                            }
                        };
                        let mut room = HttpRoom::new(&room_url);
                        handle_bridge_tool(&req, &journal, &state_dir, &mut room, &credential)
                    }
                    Err(e) => ToolResponse {
                        ok: false,
                        error: Some(format!("bad request: {e}")),
                        installation_ref: None,
                        grant_display: None,
                        bytes_b64: None,
                        file_sha256: None,
                        result: None,
                        rejection: None,
                    },
                };
                let _ = stream.write_all(serde_json::to_string(&resp).unwrap_or_default().as_bytes());
                let _ = stream.write_all(b"\n");
            }
        });
    }

    let mut bridge = Bridge {
        cfg: cfg.clone(),
        credential: credential.clone(),
        journal,
        room: HttpRoom::new(&cfg.room_url),
        clock: Arc::new(SystemClock),
    };
    let boot = bridge.now();
    let _ = bridge.call(
        &format!("health:{}:{}", cfg.resident, boot),
        RoomOp::RouteHealth { resident: cfg.resident.clone(), health: "READY".to_string() },
    );
    eprintln!(
        "relay-bridge[{}]: serving (send_enabled={})",
        cfg.resident, cfg.send_enabled
    );
    loop {
        bridge.step();
        std::thread::sleep(std::time::Duration::from_millis(cfg.poll_ms));
    }
}
