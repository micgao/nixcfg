//! relay-gate: one resident's production execution gate on XDDD (design §5.2).
//! Owns no mailbox files: mailbox operations go to the broker service; room
//! operations go to Relay over authenticated HTTP; the resident runtime is the
//! real `household-letta` process, supervised as a child (§4.2).
//!
//! Config (JSON):
//! {
//!   "resident": "Puck", "credential_file": "...", "room_url": "http://10.37.1.20:8400",
//!   "broker_socket": "...", "service_dir": "...", "log_path": "...",
//!   "tool_socket": "...", "heartbeat_ms": 30000, "tick_ms": 500,
//!   "letta": { "agent_id": "...", "cmd": ["household-letta"], "runs_root": "...",
//!              "env": [["K","V"]], "prompt_suffix": "...", "max_run_ms": 900000 }
//! }
use relay_core::adapters::HouseholdLetta;
use relay_core::clock::SystemClock;
use relay_core::ops::RoomOp;
use relay_core::Room;
use relay_doors::broker::BrokerMailbox;
use relay_doors::gate::GateJournal;
use relay_doors::http_room::HttpRoom;
use relay_doors::letta::{LettaConfig, LettaSupervisor};
use relay_doors::toolproto::{handle_tool_request, ToolRequest};
use relay_doors::MailboxDoor;
use serde::Deserialize;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Deserialize)]
struct GateConfig {
    resident: String,
    credential_file: PathBuf,
    room_url: String,
    broker_socket: PathBuf,
    service_dir: PathBuf,
    log_path: PathBuf,
    tool_socket: PathBuf,
    heartbeat_ms: i64,
    #[serde(default = "default_tick")]
    tick_ms: u64,
    letta: LettaCfg,
}

fn default_tick() -> u64 {
    500
}

#[derive(Debug, Deserialize)]
struct LettaCfg {
    agent_id: String,
    cmd: Vec<String>,
    runs_root: PathBuf,
    #[serde(default)]
    env: Vec<(String, String)>,
    #[serde(default)]
    prompt_suffix: String,
    #[serde(default = "default_max_run")]
    max_run_ms: i64,
}

fn default_max_run() -> i64 {
    900_000
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cfg_path = args.iter().position(|a| a == "--config").map(|i| args[i + 1].clone()).expect("--config <path>");
    let cfg_text = std::fs::read_to_string(&cfg_path).expect("read gate config");
    let cfg: GateConfig = serde_json::from_str(&cfg_text).expect("parse gate config");
    let credential = std::fs::read_to_string(&cfg.credential_file)
        .expect("read door credential")
        .trim()
        .to_string();

    let supervisor = LettaSupervisor::new(LettaConfig {
        agent_id: cfg.letta.agent_id.clone(),
        cmd: cfg.letta.cmd.clone(),
        runs_root: cfg.letta.runs_root.clone(),
        env: cfg.letta.env.clone(),
        prompt_suffix: cfg.letta.prompt_suffix.clone(),
        max_run_ms: cfg.letta.max_run_ms,
    });
    let mailbox = BrokerMailbox::new(&cfg.broker_socket, &cfg.resident);
    let behaviour = supervisor.resident();
    let letta: Arc<dyn HouseholdLetta> = supervisor.clone();
    let mut door = MailboxDoor::open_with(
        &cfg.resident,
        &credential,
        mailbox,
        &cfg.service_dir,
        &cfg.log_path,
        letta,
        behaviour,
        Arc::new(SystemClock),
        cfg.heartbeat_ms,
    )
    .unwrap_or_else(|e| panic!("open gate for {}: {e}", cfg.resident));
    let mut room = HttpRoom::new(&cfg.room_url);

    // Tool socket thread: runtime-bound room tools for this gate's runtimes.
    {
        let socket_path = cfg.tool_socket.clone();
        let broker_socket = cfg.broker_socket.clone();
        let resident = cfg.resident.clone();
        let service_dir = cfg.service_dir.clone();
        let room_url = cfg.room_url.clone();
        let credential = credential.clone();
        std::thread::spawn(move || {
            if socket_path.exists() {
                let _ = std::fs::remove_file(&socket_path);
            }
            if let Some(parent) = socket_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let listener = UnixListener::bind(&socket_path).expect("bind tool socket");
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
                        let journal = match GateJournal::open(&service_dir.join("gate.sqlite")) {
                            Ok(j) => j,
                            Err(e) => {
                                let _ = stream.write_all(
                                    format!("{{\"ok\":false,\"error\":\"gate journal: {e}\"}}\n").as_bytes(),
                                );
                                continue;
                            }
                        };
                        let broker = BrokerMailbox::new(&broker_socket, &resident);
                        let mut room = HttpRoom::new(&room_url);
                        handle_tool_request(&req, &journal, &broker, &mut room, &credential)
                    }
                    Err(e) => relay_doors::toolproto::ToolResponse {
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

    // Route health: this door's lane is ready (supervisor + broker + room reachable
    // is re-verified continuously by operation; READY here means the gate process
    // itself is up and stepping).
    use relay_core::clock::Clock as _;
    let boot = relay_core::clock::SystemClock.now_ms();
    let _ = room.call(
        &credential,
        &format!("health:{}:{}", cfg.resident, boot),
        RoomOp::RouteHealth { resident: cfg.resident.clone(), health: "READY".to_string() },
    );

    eprintln!("relay-gate[{}]: running (door of {})", cfg.resident, cfg.room_url);
    loop {
        door.step(&mut room);
        // Reconcile terminations: a grant Relay has closed must not leave a live
        // child process behind (§3.6 — termination is observed, not assumed).
        for runtime_id in supervisor.live_runtime_ids() {
            if let Ok(Some(rt)) = door.journal.runtime(&runtime_id) {
                if door.journal.is_closed(&rt.grant_id).unwrap_or(false) {
                    supervisor.kill(&runtime_id);
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(cfg.tick_ms));
    }
}
