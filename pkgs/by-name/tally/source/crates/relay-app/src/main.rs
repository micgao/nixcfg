//! relay-app — the production Relay application service (design §1.3, §3.11, §5.1).
//!
//! One binary, three roles decided from the journal at runtime:
//!   * writer   — the bound application writer: serves the room endpoint, journals
//!                every mutation before materialising it, dispatches and scans.
//!   * follower — materialises the committed journal into a local SQLite copy and
//!                serves nothing.
//!   * spare    — a follower that is designated to take over: after two minutes
//!                without a writer health record it asks the quorum for the next
//!                generation, and only the committed generation change gives it
//!                authority (§3.11). A writer fenced in this process never takes
//!                over in the same process; hostd restarts it as a follower.
//!
//! Subcommands:
//!   serve       — run the service (role from config + journal state)
//!   provision   — one-shot installation: bootstrap the binding, journal the
//!                 ledger initialisation and the identity enrolments, materialise
//!   call        — operator/test client for the room endpoint (no resident use)
use relay_core::clock::{Clock, ManualClock, SystemClock};
use relay_core::ops::{OpResult, RoomError, RoomOp};
use relay_core::policy::Policy;
use relay_core::{Relay, RelayError};
use relay_journal::{Head, Health, Journal, JournalError, Record, WriterBinding};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read as _;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Deserialize)]
struct Config {
    /// This installation's name in the writer binding (e.g. "bogg-vm", "xddd-spare").
    owner: String,
    /// Designated spare: may request takeover when the writer's health goes stale.
    spare: bool,
    ledger: String,
    policy_file: String,
    journal_endpoints: Vec<String>,
    room_bind: String,
    viewer_bind: Option<String>,
    viewer_token_file: Option<String>,
    /// Michael's room credential (his door). Used only by the viewer, which is his
    /// authenticated window; the Discord adapter on this host uses the same file.
    viewer_credential_file: Option<String>,
    /// Host-local commissioning socket (unix, owner-only): the local operator
    /// interface for system calls (queue_intro / queue_check / queue_probe). It is
    /// not a network surface and not a founder control — it belongs to the same
    /// trust domain as the service account itself, like `provision`.
    operator_socket: Option<String>,
}

fn load_config(path: &str) -> Config {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("config {path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("config {path}: {e}"))
}

fn now_ms() -> i64 {
    SystemClock.now_ms()
}

fn sha256_hex(bytes: &[u8]) -> String {
    relay_core::ids::sha256_hex(bytes)
}

// ---------------------------------------------------------------------------------------
// journal record application
// ---------------------------------------------------------------------------------------

struct Applier {
    relay: Relay,
    clock: Arc<ManualClock>,
}

/// How one journal record's materialisation ended. A rejection is a normal,
/// recorded outcome; a failure means the materialisation cannot proceed and the
/// service must stop rather than diverge (§3.11: a conflicting history stops
/// publication).
enum ApplyErr {
    Rejected(relay_core::Rejection),
    Failed(String),
}

impl Applier {
    fn open(cfg: &Config) -> Applier {
        let policy_text = std::fs::read_to_string(&cfg.policy_file).expect("policy file");
        let policy = Policy::parse(&policy_text).expect("policy parses");
        let clock = ManualClock::new(now_ms());
        let relay = Relay::open_production(
            std::path::Path::new(&cfg.ledger),
            policy,
            clock.clone() as Arc<dyn Clock>,
        )
        .expect("ledger opens");
        Applier { relay, clock }
    }

    /// Materialise one committed record. Deterministic: the record carries its own
    /// timestamp and ID seed, so any materialisation of the same prefix is identical.
    fn apply(&mut self, rec: &Record) -> Result<Option<OpResult>, ApplyErr> {
        self.clock.set(rec.now);
        let seed = rec.seed();
        let f = |e: String| ApplyErr::Failed(e);
        let out = match rec.kind.as_str() {
            "init" => {
                let s = rec.system.as_ref().ok_or_else(|| f("init record without payload".into()))?;
                self.relay
                    .init_production(
                        s["policy_yaml"].as_str().ok_or_else(|| f("init.policy_yaml".into()))?,
                        s["charter_md"].as_str().ok_or_else(|| f("init.charter_md".into()))?,
                        s["intro_text"].as_str().ok_or_else(|| f("init.intro_text".into()))?,
                        s["name"].as_str().ok_or_else(|| f("init.name".into()))?,
                    )
                    .map(|_| None)
                    .map_err(|e| f(e.to_string()))
            }
            "bind" => {
                let s = rec.system.as_ref().ok_or_else(|| f("bind record without payload".into()))?;
                self.relay
                    .bind_generation(
                        s["generation"].as_i64().ok_or_else(|| f("bind.generation".into()))?,
                        s["owner"].as_str().ok_or_else(|| f("bind.owner".into()))?,
                    )
                    .map(|_| None)
                    .map_err(|e| f(e.to_string()))
            }
            "enroll" => {
                let s = rec.system.as_ref().ok_or_else(|| f("enroll record without payload".into()))?;
                self.relay
                    .enroll_identity(
                        s["name"].as_str().ok_or_else(|| f("enroll.name".into()))?,
                        s["kind"].as_str().ok_or_else(|| f("enroll.kind".into()))?,
                        s["door"].as_str().ok_or_else(|| f("enroll.door".into()))?,
                        s["credential_sha256"].as_str().ok_or_else(|| f("enroll.credential_sha256".into()))?,
                        s["introduced"].as_bool().unwrap_or(false),
                    )
                    .map(|_| None)
                    .map_err(|e| f(e.to_string()))
            }
            "op" => {
                let op: RoomOp = serde_json::from_value(rec.op.clone().ok_or_else(|| f("op record without op".into()))?)
                    .map_err(|e| f(format!("op decode: {e}")))?;
                let cred = rec
                    .system
                    .as_ref()
                    .and_then(|s| s["credential"].as_str())
                    .ok_or_else(|| f("op record without credential".into()))?
                    .to_string();
                match self.relay.call_journaled(&seed, &cred, rec.op_id.as_deref().unwrap_or(""), op) {
                    Ok(r) => Ok(Some(r)),
                    Err(RoomError::Rejected(rj)) => Err(ApplyErr::Rejected(rj)),
                    Err(RoomError::Unavailable(e)) => Err(f(format!("UNAVAILABLE: {e}"))),
                }
            }
            "dispatch" => self.relay.dispatch_journaled(&seed).map(|_| None).map_err(|e| f(e.to_string())),
            "scan" => self.relay.scan_journaled(&seed).map(|_| None).map_err(|e| f(e.to_string())),
            "system" => {
                let s = rec.system.as_ref().ok_or_else(|| f("system record without payload".into()))?;
                let call = s["call"].as_str().ok_or_else(|| f("system.call".into()))?;
                let resident = s["resident"].as_str().ok_or_else(|| f("system.resident".into()))?;
                let r = match call {
                    "queue_intro" => self.relay.queue_intro(resident),
                    "queue_check" => self.relay.queue_check(resident),
                    "queue_probe" => {
                        let fixture = base64::Engine::decode(
                            &base64::engine::general_purpose::STANDARD,
                            s["fixture_b64"].as_str().ok_or_else(|| f("system.fixture_b64".into()))?,
                        )
                        .map_err(|e| f(e.to_string()))?;
                        self.relay.queue_probe(resident, s["to"].as_str().ok_or_else(|| f("system.to".into()))?, &fixture)
                    }
                    _ => return Err(f(format!("unknown system call {call}"))),
                };
                match r {
                    Ok(_) => Ok(None),
                    Err(RelayError::Rejected(rj)) => Err(ApplyErr::Rejected(rj)),
                    Err(e) => Err(f(e.to_string())),
                }
            }
            other => Err(f(format!("unknown record kind {other}"))),
        };
        // A rejected operation still materialised (its REJECTED event is part of the
        // record), so the applied position advances for rejections too. Only a hard
        // failure leaves the position frozen — and stops the service.
        match &out {
            Ok(_) | Err(ApplyErr::Rejected(_)) => self.relay.note_applied(rec.seq),
            Err(ApplyErr::Failed(_)) => {}
        }
        out
    }
}

// ---------------------------------------------------------------------------------------
// room HTTP endpoint
// ---------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct RoomRequest {
    credential: String,
    op_id: String,
    op: RoomOp,
}

#[derive(Debug, Serialize)]
struct RoomResponse {
    ok: bool,
    result: Option<OpResult>,
    rejection: Option<relay_core::Rejection>,
    error: Option<String>,
}

/// The outcome of one submitted op, delivered back to its HTTP waiter.
#[derive(Debug)]
struct PendingOutcome {
    result: Option<OpResult>,
    rejection: Option<relay_core::Rejection>,
    error: Option<String>,
}

impl PendingOutcome {
    fn error(msg: &str) -> PendingOutcome {
        PendingOutcome { result: None, rejection: None, error: Some(msg.to_string()) }
    }
}

type Submit = std::sync::mpsc::Sender<(Record, std::sync::mpsc::Sender<PendingOutcome>)>;

struct Pending {
    seq: u64,
    reply: std::sync::mpsc::Sender<PendingOutcome>,
}

struct Shared {
    results: Mutex<HashMap<u64, Result<OpResult, String>>>,
    fatal: AtomicBool,
    role: Mutex<String>,
    head_seq: AtomicI64,
    generation: AtomicI64,
}

fn spawn_room_server(bind: &str, submit: Submit, shared: Arc<Shared>) {
    let server = tiny_http::Server::http(bind).unwrap_or_else(|e| panic!("room bind {bind}: {e:?}"));
    std::thread::spawn(move || {
        for mut req in server.incoming_requests() {
            let url = req.url().to_string();
            if url == "/health" {
                let body = serde_json::json!({
                    "role": *shared.role.lock().unwrap(),
                    "head_seq": shared.head_seq.load(Ordering::SeqCst),
                    "generation": shared.generation.load(Ordering::SeqCst),
                    "fatal": shared.fatal.load(Ordering::SeqCst),
                })
                .to_string();
                let _ = req.respond(tiny_http::Response::from_string(body));
                continue;
            }
            if url != "/room" || req.method() != &tiny_http::Method::Post {
                let _ = req.respond(tiny_http::Response::from_string("not found").with_status_code(404));
                continue;
            }
            let mut text = String::new();
            if req.as_reader().read_to_string(&mut text).is_err() {
                let _ = req.respond(tiny_http::Response::from_string("bad request").with_status_code(400));
                continue;
            }
            let parsed: Result<RoomRequest, _> = serde_json::from_str(&text);
            let rr = match parsed {
                Ok(r) => r,
                Err(e) => {
                    let _ = req.respond(tiny_http::Response::from_string(format!("bad op: {e}")).with_status_code(400));
                    continue;
                }
            };
            let (tx, rx) = std::sync::mpsc::channel();
            let rec = Record {
                seq: 0,
                gen: 0,
                kind: "op".into(),
                actor: None,
                op_id: Some(rr.op_id.clone()),
                op: Some(serde_json::to_value(&rr.op).expect("op serialises")),
                system: Some(serde_json::json!({ "credential": rr.credential })),
                now: now_ms(),
                digest: String::new(),
            };
            if submit.send((rec, tx)).is_err() {
                let _ = req.respond(tiny_http::Response::from_string("service unavailable").with_status_code(503));
                continue;
            }
            let resp = match rx.recv_timeout(Duration::from_secs(30)) {
                Ok(outcome) => RoomResponse {
                    ok: outcome.result.is_some(),
                    result: outcome.result,
                    rejection: outcome.rejection,
                    error: outcome.error,
                },
                Err(_) => RoomResponse {
                    ok: false, result: None, rejection: None,
                    error: Some("UNAVAILABLE: timed out".into()),
                },
            };
            let _ = req.respond(tiny_http::Response::from_string(serde_json::to_string(&resp).unwrap()));
        }
    });
}

// ---------------------------------------------------------------------------------------
// viewer (Michael's authenticated read-only window, §2.5)
// ---------------------------------------------------------------------------------------

fn spawn_viewer(cfg: &Config, submit: Submit) {
    let (Some(bind), Some(token_file), Some(cred_file)) =
        (&cfg.viewer_bind, &cfg.viewer_token_file, &cfg.viewer_credential_file)
    else {
        return;
    };
    let token = std::fs::read_to_string(token_file).unwrap_or_default().trim().to_string();
    let credential = std::fs::read_to_string(cred_file).unwrap_or_default().trim().to_string();
    let server = tiny_http::Server::http(bind).unwrap_or_else(|e| panic!("viewer bind {bind}: {e:?}"));
    std::thread::spawn(move || {
        for req in server.incoming_requests() {
            let url = req.url().to_string();
            // Michael's window: bearer header, or his personal link token as a query
            // parameter (the form his Discord index links take — the token is a
            // read-only viewer credential for his own account, nothing else).
            let authed = req
                .headers()
                .iter()
                .any(|h| h.field.as_str() == "Authorization" && h.value.as_str() == format!("Bearer {token}"))
                || url.split_once('?').map(|(_, q)| {
                    q.split('&').any(|kv| kv == format!("t={token}"))
                }).unwrap_or(false);
            if !authed {
                let _ = req.respond(tiny_http::Response::from_string("unauthorised").with_status_code(401));
                continue;
            }
            let call = |op: RoomOp| -> Result<OpResult, String> {
                let (tx, rx) = std::sync::mpsc::channel();
                let rec = Record {
                    seq: 0, gen: 0, kind: "op".into(), actor: None,
                    op_id: Some(format!("viewer:{}", now_ms())),
                    op: Some(serde_json::to_value(&op).expect("op serialises")),
                    system: Some(serde_json::json!({ "credential": credential })),
                    now: now_ms(), digest: String::new(),
                };
                submit.send((rec, tx)).map_err(|_| "service unavailable".to_string())?;
                let outcome = rx.recv_timeout(Duration::from_secs(15)).map_err(|_| "timeout".to_string())?;
                match (outcome.result, outcome.rejection, outcome.error) {
                    (Some(r), _, _) => Ok(r),
                    (_, Some(rj), _) => Err(format!("rejected {:?}: {}", rj.code, rj.detail)),
                    (_, _, Some(e)) => Err(e),
                    _ => Err("no outcome".into()),
                }
            };
            let (path, _query) = url.split_once('?').map(|(p, q)| (p.to_string(), q.to_string())).unwrap_or((url.clone(), String::new()));
            let body = if path == "/" || path == "/index" {
                match call(RoomOp::Index { after_seq: 0 }) {
                    Ok(OpResult::Index { entries, waiting_human }) => {
                        let mut out = String::from("<!doctype html><meta charset=utf-8><title>Household account</title><h1>Household account</h1>");
                        if !waiting_human.is_empty() {
                            out += &format!("<p><strong>Waiting for Michael:</strong> {}</p>", waiting_human.join(", "));
                        }
                        out += "<ul>";
                        for e in &entries {
                            out += &format!(
                                "<li><a href=\"/item/{}\">{}</a> · {} · {} → {} · {} · {}</li>",
                                e.item, e.item, e.kind, e.author,
                                e.recipient.clone().unwrap_or_else(|| "—".into()),
                                e.state,
                                e.outcome.clone().unwrap_or_default(),
                            );
                        }
                        out += "</ul>";
                        out
                    }
                    Ok(other) => format!("unexpected: {other:?}"),
                    Err(e) => format!("error: {e}"),
                }
            } else if let Some(item) = path.strip_prefix("/item/") {
                match call(RoomOp::Read { exchange: item.to_string() }) {
                    Ok(OpResult::Read { view }) => {
                        let mut out = format!(
                            "<!doctype html><meta charset=utf-8><title>{}</title><h1>{} · {} → {}</h1><p>state {} · outcome {}</p><pre>",
                            view.display, view.display, view.author,
                            view.recipient.clone().unwrap_or_else(|| "—".into()),
                            view.state, view.outcome.clone().unwrap_or_default());
                        out += &html_escape(&String::from_utf8_lossy(&view.body));
                        out += "</pre><h2>History</h2><ul>";
                        for (seq, kind, actor) in &view.events {
                            out += &format!("<li>{seq} · {kind} · {actor}</li>");
                        }
                        out += "</ul>";
                        out
                    }
                    Ok(other) => format!("unexpected: {other:?}"),
                    Err(e) => format!("error: {e}"),
                }
            } else {
                let _ = req.respond(tiny_http::Response::from_string("not found").with_status_code(404));
                continue;
            };
            let header = tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..]).unwrap();
            let _ = req.respond(tiny_http::Response::from_string(body).with_header(header));
        }
    });
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

// ---------------------------------------------------------------------------------------
// serve
// ---------------------------------------------------------------------------------------

fn serve(cfg: Config) {
    let journal = Journal::new(cfg.journal_endpoints.clone());
    let mut applier = Applier::open(&cfg);
    let shared = Arc::new(Shared {
        results: Mutex::new(HashMap::new()),
        fatal: AtomicBool::new(false),
        role: Mutex::new("follower".into()),
        head_seq: AtomicI64::new(0),
        generation: AtomicI64::new(0),
    });
    let (submit_tx, submit_rx) = std::sync::mpsc::channel::<(Record, std::sync::mpsc::Sender<PendingOutcome>)>();
    let mut pending: Vec<Pending> = Vec::new();
    let mut servers_started = false;
    let mut fenced_once = false;
    let mut last_health_write = Instant::now() - Duration::from_secs(60);
    let mut last_dispatch = Instant::now();
    let mut last_scan = Instant::now();

    // Determine the current binding; a fresh journal has none (provision first).
    let mut writer: Option<WriterBinding> = journal.writer().ok().flatten();
    let mut head: Head = journal.head().ok().flatten().unwrap_or(Head { seq: 0, digest: String::new() });
    let mut i_am_writer = writer.as_ref().map(|w| w.owner == cfg.owner).unwrap_or(false);
    if i_am_writer {
        *shared.role.lock().unwrap() = "writer".into();
        shared.generation.store(writer.as_ref().unwrap().generation, Ordering::SeqCst);
    }

    loop {
        if shared.fatal.load(Ordering::SeqCst) {
            eprintln!("relay-app: fatal materialisation error; stopping (hostd will restart; the journal is intact)");
            std::process::exit(70);
        }
        // 1. accept locally submitted ops (writer only): journal first, apply second.
        while let Ok((rec, reply)) = submit_rx.try_recv() {
            if !i_am_writer {
                let _ = reply.send(PendingOutcome::error("UNAVAILABLE: not the writer"));
                continue;
            }
            let Some(w) = writer.clone() else {
                let _ = reply.send(PendingOutcome::error("UNAVAILABLE: no writer binding"));
                continue;
            };
            match journal.append(&w, &head, rec) {
                Ok(committed) => {
                    head = Head { seq: committed.seq, digest: committed.digest.clone() };
                    pending.push(Pending { seq: committed.seq, reply });
                }
                Err(JournalError::Fenced { .. }) => {
                    fenced_once = true;
                    i_am_writer = false;
                    *shared.role.lock().unwrap() = "fenced".into();
                    let _ = reply.send(PendingOutcome::error("UNAVAILABLE: writer fenced"));
                    if let Ok(w) = journal.writer() {
                        writer = w;
                    }
                    if let Ok(h) = journal.head() {
                        head = h.unwrap_or(head);
                    }
                }
                Err(e) => {
                    let _ = reply.send(PendingOutcome::error(&format!("UNAVAILABLE: {e}")));
                }
            }
        }
        // 2. materialise everything committed that we have not applied.
        let applied = applier.relay.applied_seq() as u64;
        match journal.read_after(applied, 200) {
            Ok(records) => {
                for rec in records {
                    match applier.apply(&rec) {
                        Ok(result) => {
                            shared.head_seq.store(rec.seq as i64, Ordering::SeqCst);
                            if let Some(pos) = pending.iter().position(|p| p.seq == rec.seq) {
                                let p = pending.remove(pos);
                                let _ = p.reply.send(PendingOutcome {
                                    result: Some(result.unwrap_or(OpResult::Recorded)),
                                    rejection: None,
                                    error: None,
                                });
                            }
                        }
                        Err(ApplyErr::Rejected(rj)) => {
                            shared.head_seq.store(rec.seq as i64, Ordering::SeqCst);
                            if let Some(pos) = pending.iter().position(|p| p.seq == rec.seq) {
                                let p = pending.remove(pos);
                                let _ = p.reply.send(PendingOutcome {
                                    result: None,
                                    rejection: Some(rj),
                                    error: None,
                                });
                            }
                        }
                        Err(ApplyErr::Failed(e)) => {
                            eprintln!("relay-app: materialisation failed at seq {}: {e}", rec.seq);
                            shared.fatal.store(true, Ordering::SeqCst);
                            break;
                        }
                    }
                }
            }
            Err(e) => {
                eprintln!("relay-app: journal read failed: {e}");
            }
        }
        // 3. writer duties: health, dispatch, scan.
        if i_am_writer {
            if !servers_started {
                spawn_room_server(&cfg.room_bind, submit_tx.clone(), shared.clone());
                spawn_viewer(&cfg, submit_tx.clone());
                spawn_operator_server(&cfg, submit_tx.clone());
                servers_started = true;
                *shared.role.lock().unwrap() = "writer".into();
            }
            if last_health_write.elapsed() >= Duration::from_secs(30) {
                last_health_write = Instant::now();
                if let Some(w) = &writer {
                    let h = Health { owner: cfg.owner.clone(), generation: w.generation, ts: now_ms() };
                    match journal.put_health(w, &h) {
                        Ok(true) => {}
                        Ok(false) => {
                            fenced_once = true;
                            i_am_writer = false;
                            *shared.role.lock().unwrap() = "fenced".into();
                            eprintln!("relay-app: health write fenced; standing down");
                        }
                        Err(e) => eprintln!("relay-app: health write failed: {e}"),
                    }
                }
            }
            if last_dispatch.elapsed() >= Duration::from_secs(2) {
                last_dispatch = Instant::now();
                if let Some(w) = writer.clone() {
                    let rec = Record {
                        seq: 0, gen: 0, kind: "dispatch".into(), actor: None, op_id: None,
                        op: None, system: None, now: now_ms(), digest: String::new(),
                    };
                    match journal.append(&w, &head, rec) {
                        Ok(committed) => head = Head { seq: committed.seq, digest: committed.digest },
                        Err(JournalError::Fenced { .. }) => {
                            fenced_once = true;
                            i_am_writer = false;
                            *shared.role.lock().unwrap() = "fenced".into();
                        }
                        Err(e) => eprintln!("relay-app: dispatch journal failed: {e}"),
                    }
                }
            }
            if last_scan.elapsed() >= Duration::from_secs(10) {
                last_scan = Instant::now();
                if let Some(w) = writer.clone() {
                    let rec = Record {
                        seq: 0, gen: 0, kind: "scan".into(), actor: None, op_id: None,
                        op: None, system: None, now: now_ms(), digest: String::new(),
                    };
                    match journal.append(&w, &head, rec) {
                        Ok(committed) => head = Head { seq: committed.seq, digest: committed.digest },
                        Err(JournalError::Fenced { .. }) => {
                            fenced_once = true;
                            i_am_writer = false;
                        }
                        Err(e) => eprintln!("relay-app: scan journal failed: {e}"),
                    }
                }
            }
        } else if cfg.spare && !fenced_once {
            // 4. spare duty: watch for a stale writer and ask the quorum for authority.
            if let (Ok(Some(w)), Ok(Some(h))) = (journal.writer(), journal.health()) {
                writer = Some(w.clone());
                if h.generation == w.generation && now_ms() - h.ts > 120_000 {
                    let new_binding = WriterBinding {
                        generation: w.generation + 1,
                        owner: cfg.owner.clone(),
                        since: now_ms(),
                    };
                    match journal.takeover(&w, &h, &new_binding) {
                        Ok(true) => {
                            // Authority comes from the committed generation change; the
                            // bind record makes it part of the materialised account.
                            let rec = Record {
                                seq: 0, gen: 0, kind: "bind".into(), actor: None, op_id: None,
                                op: None,
                                system: Some(serde_json::json!({
                                    "generation": new_binding.generation, "owner": new_binding.owner,
                                })),
                                now: now_ms(), digest: String::new(),
                            };
                            if let Ok(hd) = journal.head() {
                                head = hd.unwrap_or(head);
                            }
                            match journal.append(&new_binding, &head, rec) {
                                Ok(committed) => {
                                    head = Head { seq: committed.seq, digest: committed.digest };
                                    writer = Some(new_binding);
                                    i_am_writer = true;
                                    shared.generation.store(writer.as_ref().unwrap().generation, Ordering::SeqCst);
                                    *shared.role.lock().unwrap() = "writer".into();
                                    eprintln!("relay-app: takeover complete at generation {}", writer.as_ref().unwrap().generation);
                                }
                                Err(e) => eprintln!("relay-app: bind after takeover failed: {e}"),
                            }
                        }
                        Ok(false) => {}
                        Err(e) => eprintln!("relay-app: takeover failed: {e}"),
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

// ---------------------------------------------------------------------------------------
// operator socket (host-local commissioning plane: system calls)
// ---------------------------------------------------------------------------------------

fn spawn_operator_server(cfg: &Config, submit: Submit) {
    let Some(path) = cfg.operator_socket.clone() else { return };
    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::net::UnixListener;
        let p = std::path::Path::new(&path);
        if p.exists() {
            let _ = std::fs::remove_file(p);
        }
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let listener = UnixListener::bind(p).unwrap_or_else(|e| panic!("operator socket {path}: {e}"));
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600));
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
            let req: serde_json::Value = serde_json::from_str(&line).unwrap_or(serde_json::Value::Null);
            let call = req["call"].as_str().unwrap_or("").to_string();
            let resident = req["resident"].as_str().unwrap_or("").to_string();
            let (tx, rx) = std::sync::mpsc::channel();
            let rec = Record {
                seq: 0,
                gen: 0,
                kind: "system".into(),
                actor: None,
                op_id: Some(format!("syscall:{call}:{}", now_ms())),
                op: None,
                system: Some(serde_json::json!({
                    "call": call, "resident": resident,
                    "to": req["to"].as_str(), "fixture_b64": req["fixture_b64"].as_str(),
                })),
                now: now_ms(),
                digest: String::new(),
            };
            let resp = match submit.send((rec, tx)) {
                Ok(()) => match rx.recv_timeout(Duration::from_secs(20)) {
                    Ok(outcome) => serde_json::json!({
                        "ok": outcome.error.is_none() && outcome.rejection.is_none(),
                        "result": outcome.result, "rejection": outcome.rejection, "error": outcome.error,
                    }),
                    Err(_) => serde_json::json!({"ok": false, "error": "timeout"}),
                },
                Err(_) => serde_json::json!({"ok": false, "error": "service unavailable"}),
            };
            let _ = stream.write_all(format!("{resp}\n").as_bytes());
        }
    });
}

fn syscall(socket: &str, call_name: &str, resident: &str, to: Option<String>, fixture_file: Option<String>) {
    use std::io::{BufRead, BufReader, Write};
    let fixture_b64 = fixture_file.map(|f| {
        let bytes = std::fs::read(&f).unwrap_or_else(|e| panic!("fixture {f}: {e}"));
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &bytes)
    });
    let req = serde_json::json!({
        "call": call_name, "resident": resident, "to": to, "fixture_b64": fixture_b64,
    });
    let mut stream = std::os::unix::net::UnixStream::connect(socket)
        .unwrap_or_else(|e| panic!("operator socket {socket}: {e}"));
    stream.write_all(format!("{req}\n").as_bytes()).expect("write syscall");
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).expect("read syscall response");
    println!("{line}");
}

// ---------------------------------------------------------------------------------------
// provision (one-shot installation)
// ---------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct ProvisionFile {
    name: String,
    policy_file: String,
    charter_file: String,
    intro_file: String,
    identities: Vec<ProvisionIdentity>,
}

#[derive(Debug, Deserialize)]
struct ProvisionIdentity {
    name: String,
    kind: String,
    door: String,
    introduced: bool,
    credential_file: String,
}

fn provision(cfg: &Config, file: &str) {
    let text = std::fs::read_to_string(file).unwrap_or_else(|e| panic!("provision {file}: {e}"));
    let prov: ProvisionFile = serde_json::from_str(&text).unwrap_or_else(|e| panic!("provision {file}: {e}"));
    let journal = Journal::new(cfg.journal_endpoints.clone());
    // Bootstrap the writer binding if the journal is fresh.
    let binding = match journal.writer() {
        Ok(Some(w)) => w,
        Ok(None) => {
            let b = WriterBinding { generation: 1, owner: cfg.owner.clone(), since: now_ms() };
            match journal.bootstrap_writer(&b) {
                Ok(true) => b,
                Ok(false) => journal.writer().ok().flatten().expect("binding exists after race"),
                Err(e) => panic!("bootstrap failed: {e}"),
            }
        }
        Err(e) => panic!("journal read failed: {e}"),
    };
    let mut head = journal.head().ok().flatten().unwrap_or(Head { seq: 0, digest: String::new() });
    macro_rules! append {
        ($rec:expr) => {
            match journal.append(&binding, &head, $rec) {
                Ok(committed) => {
                    head = Head { seq: committed.seq, digest: committed.digest.clone() };
                    committed
                }
                Err(e) => panic!("provision append failed: {e}"),
            }
        };
    }
    if head.seq == 0 {
        let policy_yaml = std::fs::read_to_string(&prov.policy_file).expect("policy file");
        let charter_md = std::fs::read_to_string(&prov.charter_file).expect("charter file");
        let intro_text = std::fs::read_to_string(&prov.intro_file).expect("intro file");
        append!(Record {
            seq: 0, gen: 0, kind: "init".into(), actor: None, op_id: None, op: None,
            system: Some(serde_json::json!({
                "policy_yaml": policy_yaml, "charter_md": charter_md,
                "intro_text": intro_text, "name": prov.name,
            })),
            now: now_ms(), digest: String::new(),
        });
        println!("journaled ledger initialisation");
    }
    for id in &prov.identities {
        let secret = relay_core::ids::random_hex(32);
        append!(Record {
            seq: 0, gen: 0, kind: "enroll".into(), actor: None, op_id: None, op: None,
            system: Some(serde_json::json!({
                "name": id.name, "kind": id.kind, "door": id.door,
                "credential_sha256": sha256_hex(secret.as_bytes()),
                "introduced": id.introduced,
            })),
            now: now_ms(), digest: String::new(),
        });
        std::fs::write(&id.credential_file, format!("{secret}\n"))
            .unwrap_or_else(|e| panic!("write credential {}: {e}", id.credential_file));
        println!("enrolled {} ({}, door {}) → credential at {}", id.name, id.kind, id.door, id.credential_file);
    }
    // Materialise locally so the ledger on this host is current before serve starts.
    let mut applier = Applier::open(cfg);
    let applied = applier.relay.applied_seq() as u64;
    if let Ok(records) = journal.read_after(applied, 10_000) {
        for rec in records {
            match applier.apply(&rec) {
                Ok(_) => {}
                Err(ApplyErr::Rejected(rj)) => {
                    panic!("provision record at seq {} rejected: {:?}: {}", rec.seq, rj.code, rj.detail)
                }
                Err(ApplyErr::Failed(e)) => {
                    panic!("provision materialisation failed at seq {}: {e}", rec.seq)
                }
            }
        }
    }
    println!("provision complete; head seq {}", head.seq);
}

// ---------------------------------------------------------------------------------------
// call (operator / rehearsal client)
// ---------------------------------------------------------------------------------------

fn call(url: &str, credential_file: &str, op_id: &str, op_json: &str) {
    let credential = std::fs::read_to_string(credential_file)
        .unwrap_or_else(|e| panic!("credential {credential_file}: {e}"))
        .trim()
        .to_string();
    let op: RoomOp = serde_json::from_str(op_json).unwrap_or_else(|e| panic!("op json: {e}"));
    let body = serde_json::json!({ "credential": credential, "op_id": op_id, "op": op });
    let resp = ureq::post(&format!("{}/room", url.trim_end_matches('/')))
        .send_json(body)
        .unwrap_or_else(|e| panic!("call failed: {e}"));
    let text = resp.into_string().unwrap_or_default();
    println!("{text}");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("serve");
    let get = |flag: &str| -> Option<String> {
        args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1).cloned())
    };
    match cmd {
        "serve" => {
            let cfg = load_config(&get("--config").expect("--config required"));
            serve(cfg);
        }
        "provision" => {
            let cfg = load_config(&get("--config").expect("--config required"));
            provision(&cfg, &get("--file").expect("--file required"));
        }
        "syscall" => {
            syscall(
                &get("--socket").expect("--socket required"),
                &get("--call").expect("--call required"),
                &get("--resident").expect("--resident required"),
                get("--to"),
                get("--fixture-file"),
            );
        }
        "call" => {
            call(
                &get("--url").expect("--url required"),
                &get("--credential-file").expect("--credential-file required"),
                &get("--op-id").expect("--op-id required"),
                &get("--op").expect("--op required"),
            );
        }
        other => {
            eprintln!("unknown subcommand {other}; use serve|provision|call");
            std::process::exit(2);
        }
    }
}
