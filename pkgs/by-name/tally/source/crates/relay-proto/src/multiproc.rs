//! Multi-process run of the proving exchange:
//!
//! * `relay-proto relay` — the dispatcher process: SQLite ledger, room endpoint (file spool),
//!   dispatcher, deadline scanner, observer projection. It may be killed at any moment.
//! * `relay-proto doors` — the XDDD-side process: Mailbox-A and Mailbox-B brokers and gates,
//!   the household-letta test double and the two disposable test residents.
//! * the orchestrator (this module) — owns the shared controllable test clock, advances it
//!   only when both processes are quiescent, and kills/restarts the dispatcher on request.
use crate::{proving_a, proving_report, start_ms, work_mode, ProvingReport, A, B};
use relay_core::account;
use relay_core::clock::{Clock, FileClock};
use relay_core::fault::Faults;
use relay_core::policy::Policy;
use relay_core::transport::{FileRoomClient, FileRoomServer};
use relay_core::Relay;
use relay_doors::{FakeHouseholdLetta, MailboxDoor, RecordingDiscordObserver, TestResponder};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct Status {
    pub pid: u32,
    pub iteration: u64,
    pub idle_streak: u64,
    pub clock_seen: i64,
    pub next_timer: Option<i64>,
}

struct StatusWriter {
    path: PathBuf,
    s: Status,
}

impl StatusWriter {
    fn new(path: PathBuf) -> Self {
        std::fs::create_dir_all(path.parent().unwrap()).ok();
        StatusWriter { path, s: Status { pid: std::process::id(), ..Default::default() } }
    }
    fn update(&mut self, busy: bool, clock: i64, next: Option<i64>) {
        self.s.iteration += 1;
        if busy || clock != self.s.clock_seen {
            self.s.idle_streak = 0;
        } else {
            self.s.idle_streak += 1;
        }
        self.s.clock_seen = clock;
        self.s.next_timer = next;
        if self.s.idle_streak <= 25 {
            let tmp = self.path.with_extension("tmp");
            if std::fs::write(&tmp, serde_json::to_vec(&self.s).unwrap()).is_ok() {
                let _ = std::fs::rename(&tmp, &self.path);
            }
        }
    }
}

fn read_status(path: &Path) -> Option<Status> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Create a fresh disposable run directory: ledger, enrolled test identities, door roots
/// holding their own service credentials, and the shared test clock.
pub fn init_dir(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        if !dir.join("PROTOTYPE-RUN").exists() && std::fs::read_dir(dir).map(|mut d| d.next().is_some()).unwrap_or(false) {
            return Err(format!("{} exists and is not a prototype run directory; refusing to delete it", dir.display()));
        }
        std::fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(dir.join("logs")).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("PROTOTYPE-RUN"), "disposable Relay prototype run directory; safe to delete\n").unwrap();
    let policy = Policy::test_charter();
    FileClock::set(&dir.join("clock"), start_ms(&policy)).map_err(|e| e.to_string())?;
    let clock = Arc::new(FileClock::new(dir.join("clock")));
    let mut relay = Relay::open(&dir.join("ledger.sqlite"), policy, clock, Faults::none()).map_err(|e| e.to_string())?;
    for who in [A, B] {
        let cred = relay.enroll(who).map_err(|e| e.to_string())?;
        let svc = dir.join("doors").join(who).join("service");
        std::fs::create_dir_all(&svc).unwrap();
        std::fs::write(svc.join("credential"), cred).unwrap();
    }
    Ok(())
}

/// `relay-proto relay`: the dispatcher process.
pub fn relay_process(dir: &Path, crash_at: Option<String>) -> Result<(), String> {
    let clock = Arc::new(FileClock::new(dir.join("clock")));
    let faults = crash_at.as_deref().map(|p| Faults::abort(&[p])).unwrap_or_default();
    let mut relay = Relay::open(&dir.join("ledger.sqlite"), Policy::test_charter(), clock.clone(), faults).map_err(|e| e.to_string())?;
    eprintln!("relay[{}]: ledger open, generation {}, crash point {:?}", std::process::id(), relay.generation(), crash_at);
    let server = FileRoomServer::new(dir.join("transport"));
    let mut obs = RecordingDiscordObserver::with_file(dir.join("observer-index.jsonl"));
    let mut status = StatusWriter::new(dir.join("status/relay.json"));
    loop {
        if dir.join("stop").exists() {
            return Ok(());
        }
        let served = server.serve_once(&mut relay).map_err(|e| e.to_string())?;
        let scanned = relay.scan().map_err(|e| e.to_string())?;
        let granted = relay.dispatch().map_err(|e| e.to_string())?;
        relay.project(&mut obs).map_err(|e| e.to_string())?;
        let busy = served + scanned + granted > 0;
        status.update(busy, clock.now_ms(), relay.next_timer().map_err(|e| e.to_string())?);
        if !busy {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// `relay-proto doors`: the XDDD-side process with both isolated doors.
pub fn doors_process(dir: &Path, b_mode: &str) -> Result<(), String> {
    let policy = Policy::test_charter();
    let clock: Arc<dyn Clock> = Arc::new(FileClock::new(dir.join("clock")));
    let letta = Arc::new(FakeHouseholdLetta::with_log(dir.join("wakes.jsonl")));
    let cred = |who: &str| std::fs::read_to_string(dir.join("doors").join(who).join("service/credential")).map_err(|e| e.to_string());
    let base = dir.join("doors");
    let mut a = MailboxDoor::open(&base, A, &cred(A)?, letta.clone(), Box::new(proving_a()), clock.clone(), policy.heartbeat_ms())?;
    let mut b = MailboxDoor::open(&base, B, &cred(B)?, letta.clone(), Box::new(TestResponder::new(work_mode(b_mode))), clock.clone(), policy.heartbeat_ms())?;
    let mut ca = FileRoomClient::new(&dir.join("transport"), A);
    let mut cb = FileRoomClient::new(&dir.join("transport"), B);
    let mut status = StatusWriter::new(dir.join("status/doors.json"));
    eprintln!("doors[{}]: Mailbox-A and Mailbox-B open (B mode {b_mode})", std::process::id());
    loop {
        if dir.join("stop").exists() {
            return Ok(());
        }
        let busy = a.step(&mut ca) | b.step(&mut cb);
        let next = [a.next_timer(), b.next_timer()].into_iter().flatten().min();
        status.update(busy, clock.now_ms(), next);
        if !busy {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

#[derive(Clone, Debug)]
pub struct MpOptions {
    pub dir: PathBuf,
    pub exe: PathBuf,
    pub b_mode: String,
    /// Crash point for the first dispatcher process (`std::process::abort()` there).
    pub crash_at: Option<String>,
    /// SIGKILL the dispatcher when the ledger shows this condition (`b-received`, `b-entered`).
    pub kill_when: Option<String>,
    pub timeout: Duration,
}

pub struct MpOutcome {
    pub dir: PathBuf,
    pub interruptions: Vec<String>,
    pub relay_starts: usize,
    pub report: ProvingReport,
    pub account: String,
}

fn spawn(exe: &Path, args: &[&str], log: PathBuf) -> Result<Child, String> {
    let f = std::fs::File::create(&log).map_err(|e| e.to_string())?;
    let f2 = f.try_clone().map_err(|e| e.to_string())?;
    Command::new(exe).args(args).stdout(Stdio::from(f)).stderr(Stdio::from(f2)).spawn().map_err(|e| e.to_string())
}

fn ro(dir: &Path) -> Option<Connection> {
    let c = Connection::open_with_flags(dir.join("ledger.sqlite"), OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    c.busy_timeout(Duration::from_secs(5)).ok()?;
    Some(c)
}

fn ledger_count(dir: &Path, sql: &str) -> i64 {
    ro(dir).and_then(|c| c.query_row(sql, [], |r| r.get(0)).ok()).unwrap_or(-1)
}

fn kill_condition(dir: &Path, cond: &str) -> bool {
    let sql = match cond {
        "b-entered" => "SELECT count(*) FROM grants WHERE resident_id = 'Mailbox-B' AND purpose = 'WORK' AND entered_at IS NOT NULL AND drained_at IS NULL",
        "b-received" => "SELECT count(*) FROM grants WHERE resident_id = 'Mailbox-B' AND purpose = 'WORK' AND received_at IS NOT NULL AND drained_at IS NULL",
        "result-granted" => "SELECT count(*) FROM grants WHERE purpose = 'RESULT' AND entered_at IS NULL",
        _ => return false,
    };
    ledger_count(dir, sql) > 0
}

/// Run the proving exchange across processes. Returns the evidence and the observer account.
pub fn run(opts: &MpOptions) -> Result<MpOutcome, String> {
    let dir = opts.dir.clone();
    init_dir(&dir)?;
    let d = dir.to_string_lossy().to_string();
    let clock_path = dir.join("clock");
    let clock = FileClock::new(&clock_path);
    let mut interruptions = Vec::new();
    let mut relay_starts = 1;
    let mut relay_args = vec!["relay", "--dir", d.as_str()];
    if let Some(p) = &opts.crash_at {
        relay_args.extend(["--crash-at", p.as_str()]);
    }
    let mut relay = spawn(&opts.exe, &relay_args, dir.join("logs/relay-1.log"))?;
    let mut doors = spawn(&opts.exe, &["doors", "--dir", d.as_str(), "--b-mode", opts.b_mode.as_str()], dir.join("logs/doors.log"))?;
    let mut killed = false;
    let started = Instant::now();
    let result = loop {
        if started.elapsed() > opts.timeout {
            break Err(format!("timed out after {:?}", opts.timeout));
        }
        // dispatcher died?
        if let Ok(Some(st)) = relay.try_wait() {
            interruptions.push(format!("dispatcher process exited ({st}) — {}",
                                       opts.crash_at.as_deref().map(|p| format!("injected abort at crash point {p}")).unwrap_or_default()));
            relay_starts += 1;
            relay = spawn(&opts.exe, &["relay", "--dir", d.as_str()], dir.join(format!("logs/relay-{relay_starts}.log")))?;
        }
        if let Ok(Some(st)) = doors.try_wait() {
            break Err(format!("doors process exited unexpectedly ({st})"));
        }
        // external SIGKILL on a ledger condition
        if let Some(cond) = &opts.kill_when {
            if !killed && kill_condition(&dir, cond) {
                let _ = relay.kill();
                let _ = relay.wait();
                killed = true;
                interruptions.push(format!("dispatcher SIGKILLed by the orchestrator when the ledger showed `{cond}`"));
                std::thread::sleep(Duration::from_millis(300));
                relay_starts += 1;
                relay = spawn(&opts.exe, &["relay", "--dir", d.as_str()], dir.join(format!("logs/relay-{relay_starts}.log")))?;
            }
        }
        // done?
        if ledger_count(&dir, "SELECT count(*) FROM exchanges WHERE display = 'R-0001' AND state = 'CLOSED'") == 1
            && ledger_count(&dir, "SELECT count(*) FROM grants WHERE released_at IS NULL") == 0
        {
            break Ok(());
        }
        // quiescent? then advance the shared test clock to the next timer
        let now = clock.now_ms();
        let rs = read_status(&dir.join("status/relay.json"));
        let ds = read_status(&dir.join("status/doors.json"));
        if let (Some(rs), Some(ds)) = (rs, ds) {
            let quiet = rs.pid == relay.id()
                && ds.pid == doors.id()
                && rs.clock_seen == now
                && ds.clock_seen == now
                && rs.idle_streak >= 5
                && ds.idle_streak >= 5
                && FileRoomServer::pending(&dir.join("transport")) == 0;
            if quiet {
                let next = [rs.next_timer, ds.next_timer].into_iter().flatten().filter(|t| *t > now).min().unwrap_or(now + 1000);
                FileClock::set(&clock_path, next).map_err(|e| e.to_string())?;
            }
        }
        std::thread::sleep(Duration::from_millis(3));
    };
    std::fs::write(dir.join("stop"), "stop").ok();
    for child in [&mut relay, &mut doors] {
        let t = Instant::now();
        while child.try_wait().ok().flatten().is_none() && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
    result?;
    let c = ro(&dir).ok_or("ledger unreadable")?;
    let wakes = FakeHouseholdLetta::load_log(&dir.join("wakes.jsonl"));
    let index: Vec<relay_core::adapters::IndexEntry> = std::fs::read_to_string(dir.join("observer-index.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let report = proving_report(&c, &dir, &wakes, "R-0001", Some(&index));
    let account = account::render(&c, Policy::test_charter().tz());
    Ok(MpOutcome { dir, interruptions, relay_starts, report, account })
}
