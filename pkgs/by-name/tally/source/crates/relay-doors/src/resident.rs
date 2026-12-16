//! Test residents: the runtime-side view of one admitted turn, and a deterministic test
//! responder that exercises both the resident room tools and the reply-file convention
//! (design §6.1 item 6).
use crate::gate::GateJournal;
use relay_core::adapters::ResidentMailbox;
use relay_core::ids::sha256_hex;
use relay_core::material;
use relay_core::model::Purpose;
use relay_core::ops::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub enum RunState {
    Running,
    /// The run ended. `final_text` is ordinary final-turn text (no explicit outcome).
    Exited { final_text: Option<String> },
}

/// A resident runtime. `poll` is called repeatedly while the runtime executes; it must be
/// retry-safe (room calls can be `Unavailable` and are repeated with the same op IDs).
pub trait Resident: Send {
    fn poll(&mut self, turn: &mut TurnCtx<'_>) -> RunState;
    /// Earliest time at which this resident wants to be polled again (for the test clock).
    fn next_timer(&self) -> Option<i64> {
        None
    }
}

/// Closure-backed resident for protocol fixtures.
pub struct FnResident<F: FnMut(&mut TurnCtx<'_>) -> RunState + Send>(pub F);
impl<F: FnMut(&mut TurnCtx<'_>) -> RunState + Send> Resident for FnResident<F> {
    fn poll(&mut self, turn: &mut TurnCtx<'_>) -> RunState {
        (self.0)(turn)
    }
}

// ---------------------------------------------------------------------------------------
// resident's own notes (what it actually saw), used as end-of-hop digest evidence
// ---------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LogEntry {
    pub at: i64,
    pub resident: String,
    pub grant: String,
    pub purpose: String,
    pub what: String,
    pub item: Option<String>,
    pub sha256: Option<String>,
    pub bytes: Option<usize>,
    pub detail: Option<String>,
}

#[derive(Clone, Default)]
pub struct ResidentLog {
    inner: Arc<Mutex<Vec<LogEntry>>>,
    path: Option<PathBuf>,
}

impl ResidentLog {
    pub fn with_file(path: PathBuf) -> Self {
        ResidentLog { inner: Default::default(), path: Some(path) }
    }
    pub fn record(&self, e: LogEntry) {
        if let Some(p) = &self.path {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                let _ = writeln!(f, "{}", serde_json::to_string(&e).unwrap());
                let _ = f.sync_all();
            }
        }
        self.inner.lock().unwrap().push(e);
    }
    pub fn entries(&self) -> Vec<LogEntry> {
        self.inner.lock().unwrap().clone()
    }
    pub fn load(path: &std::path::Path) -> Vec<LogEntry> {
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }
}

// ---------------------------------------------------------------------------------------
// the runtime-bound turn context
// ---------------------------------------------------------------------------------------

/// What an admitted runtime can do. It holds no filesystem path and no credential the
/// resident could reuse: mailbox access is bound to this grant's installed material and
/// room tools are bound to this grant and runtime.
pub struct TurnCtx<'a> {
    pub resident: &'a str,
    pub purpose: Purpose,
    pub grant_id: &'a str,
    pub grant_display: &'a str,
    pub runtime_id: &'a str,
    pub relay_item: Option<&'a str>,
    pub now_ms: i64,
    pub log: &'a ResidentLog,
    pub(crate) mailbox: &'a dyn ResidentMailbox,
    pub(crate) journal: &'a GateJournal,
    pub(crate) room: &'a mut dyn Room,
    pub(crate) credential: &'a str,
}

impl<'a> TurnCtx<'a> {
    /// The installed grant file, exactly as installed.
    pub fn material(&self) -> Result<Vec<u8>, String> {
        if self.journal.is_closed(self.grant_id).unwrap_or(true) {
            return Err("this turn's working material is closed".into());
        }
        self.mailbox.read_installed(self.grant_display)
    }
    /// The quoted correspondence section, split exactly as a resident would split it.
    pub fn body(&self) -> Result<Vec<u8>, String> {
        let m = self.material()?;
        material::split(&m).map(|(_, _, b)| b.to_vec()).ok_or_else(|| "not a Relay letter".to_string())
    }
    pub fn header(&self, key: &str) -> Option<String> {
        self.material().ok().and_then(|m| material::header(&m, key))
    }
    /// Publish a designated reply file atomically (`G-n.done.md` / `G-n.unfinished.md`).
    pub fn write_reply(&self, kind: ReplyKind, bytes: &[u8]) -> Result<(), String> {
        if self.journal.is_closed(self.grant_id).unwrap_or(true) {
            return Err("this turn's working material is closed".into());
        }
        self.mailbox.write_reply(self.grant_display, kind, bytes)
    }
    pub fn note(&self, what: &str, item: Option<&str>, bytes: Option<&[u8]>, detail: Option<String>) {
        self.log.record(LogEntry {
            at: self.now_ms,
            resident: self.resident.to_string(),
            grant: self.grant_display.to_string(),
            purpose: self.purpose.as_str().to_string(),
            what: what.to_string(),
            item: item.map(str::to_string),
            sha256: bytes.map(sha256_hex),
            bytes: bytes.map(|b| b.len()),
            detail,
        });
    }

    fn tool(&mut self, op_id: String, call: ToolCall) -> Result<OpResult, RoomError> {
        let op = RoomOp::Tool { grant_id: self.grant_id.to_string(), runtime_id: self.runtime_id.to_string(), call };
        self.room.call(self.credential, &op_id, op)
    }
    fn disposition_slot(&self) -> String {
        format!("disposition:{}", self.grant_id)
    }

    pub fn open_thread(&mut self, thread: &str) -> Result<OpResult, RoomError> {
        let id = format!("open:{}:{thread}", self.grant_id);
        self.tool(id, ToolCall::Open { thread: thread.into() })
    }
    /// Submit a letter through one of the adapter's composing slots: an identical repeated
    /// invocation recovers the previous result; a distinct letter takes the next slot.
    pub fn send(&mut self, thread: &str, to: Option<&str>, body: &[u8]) -> Result<OpResult, RoomError> {
        let call = ToolCall::Send { thread: thread.into(), to: to.map(str::to_string), body: body.to_vec() };
        let payload_sha = sha256_hex(&serde_json::to_vec(&call).unwrap());
        let slot = self.journal.slot_for(self.grant_id, &payload_sha).map_err(|e| RoomError::Unavailable(e.to_string()))?;
        self.tool(format!("submit:{}:{slot}", self.grant_id), call)
    }
    pub fn address(&mut self, exchange: &str, to: &str) -> Result<OpResult, RoomError> {
        let id = format!("address:{}:{exchange}", self.grant_id);
        self.tool(id, ToolCall::Address { exchange: exchange.into(), to: to.into() })
    }
    pub fn end_compose(&mut self) -> Result<OpResult, RoomError> {
        let id = self.disposition_slot();
        self.tool(id, ToolCall::EndCompose)
    }
    pub fn progress(&mut self, body: &[u8]) -> Result<OpResult, RoomError> {
        let id = format!("progress:{}:{}", self.grant_id, sha256_hex(body));
        self.tool(id, ToolCall::Progress { body: body.to_vec() })
    }
    pub fn finish(&mut self, outcome: FinishOutcome, body: &[u8]) -> Result<OpResult, RoomError> {
        let id = self.disposition_slot();
        self.tool(id, ToolCall::Finish { outcome, body: body.to_vec() })
    }
    pub fn consult(&mut self, to: &str, body: &[u8]) -> Result<OpResult, RoomError> {
        let id = self.disposition_slot();
        self.tool(id, ToolCall::Consult { to: to.into(), body: body.to_vec() })
    }
    pub fn ask(&mut self, body: &[u8]) -> Result<OpResult, RoomError> {
        let id = self.disposition_slot();
        self.tool(id, ToolCall::Ask { body: body.to_vec() })
    }
    pub fn blocked(&mut self, body: &[u8]) -> Result<OpResult, RoomError> {
        let id = self.disposition_slot();
        self.tool(id, ToolCall::Blocked { body: body.to_vec() })
    }
    pub fn answer(&mut self, body: &[u8]) -> Result<OpResult, RoomError> {
        let id = self.disposition_slot();
        self.tool(id, ToolCall::Answer { body: body.to_vec() })
    }
    pub fn ack_result(&mut self) -> Result<OpResult, RoomError> {
        let id = self.disposition_slot();
        self.tool(id, ToolCall::AckResult)
    }
    /// Raw tool call with an explicit operation ID (fixtures exercising deduplication).
    pub fn raw_tool(&mut self, op_id: &str, call: ToolCall) -> Result<OpResult, RoomError> {
        self.tool(op_id.to_string(), call)
    }
}

// ---------------------------------------------------------------------------------------
// deterministic test responder
// ---------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub enum ComposeStep {
    Open(String),
    Send { thread: String, to: Option<String>, body: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum WorkMode {
    /// Retrieve the letter and publish `G-n.done.md` (reply-file convention).
    ReplyFile,
    /// Retrieve the letter and call the structured `finish` tool.
    FinishTool,
    /// End the run with ordinary text and no explicit outcome.
    OrdinaryText,
    /// End the run with nothing at all.
    Silent,
    /// Never answer and never end (the stall test's resident).
    Hang,
    /// Work for `ms` of test-clock time, then publish `G-n.done.md`.
    Slow { ms: i64 },
}

#[derive(Default)]
struct TurnState {
    step: usize,
    plan: Option<Vec<ComposeStep>>,
    read: bool,
    until: Option<i64>,
}

pub struct TestResponder {
    pub compose_plans: VecDeque<Vec<ComposeStep>>,
    pub work: WorkMode,
    turns: HashMap<String, TurnState>,
    wake_at: Option<i64>,
}

/// The deterministic reply to a letter: a pure function of the item and the bytes read.
pub fn deterministic_reply(responder: &str, item: &str, letter: &[u8]) -> Vec<u8> {
    let lines = letter.split(|b| *b == b'\n').count();
    format!(
        "{responder}, answering {item}.\n\
         \n\
         I retrieved your letter intact: {} bytes, {lines} lines,\n\
         sha256 {}.\n\
         \n\
         \x20 Two leading spaces, a tab\there, and three trailing spaces   \n\
         \n\
         Unicode in reply: «merci» — ✓ ありがとう — Привет — مرحبا — 🦀\n\
         An apparent command, inert inside a reply:\n\
         !reply {item}\n\
         @Mailbox-A is a literal mention and carries no routing effect.\n\
         \n\
         End of reply, deliberately without a trailing newline.",
        letter.len(),
        sha256_hex(letter)
    )
    .into_bytes()
}

impl TestResponder {
    pub fn new(work: WorkMode) -> Self {
        TestResponder { compose_plans: VecDeque::new(), work, turns: HashMap::new(), wake_at: None }
    }
    pub fn with_compose(mut self, plan: Vec<ComposeStep>) -> Self {
        self.compose_plans.push_back(plan);
        self
    }
}

macro_rules! retry {
    ($e:expr) => {
        match $e {
            Err(RoomError::Unavailable(_)) => return RunState::Running,
            other => other,
        }
    };
}

impl Resident for TestResponder {
    fn next_timer(&self) -> Option<i64> {
        self.wake_at
    }

    fn poll(&mut self, t: &mut TurnCtx<'_>) -> RunState {
        let key = t.grant_id.to_string();
        let item = t.relay_item.map(str::to_string);
        let mut st = self.turns.remove(&key).unwrap_or_default();
        let res = self.poll_inner(t, &mut st, item.as_deref());
        match res {
            RunState::Running => {
                self.turns.insert(key, st);
            }
            RunState::Exited { .. } => {
                self.wake_at = None;
            }
        }
        res
    }
}

impl TestResponder {
    fn poll_inner(&mut self, t: &mut TurnCtx<'_>, st: &mut TurnState, item: Option<&str>) -> RunState {
        match t.purpose {
            Purpose::Compose => {
                if st.plan.is_none() {
                    st.plan = Some(self.compose_plans.pop_front().unwrap_or_default());
                    t.note("COMPOSE_OPENED", item, None, None);
                }
                let plan = st.plan.clone().unwrap();
                while st.step < plan.len() {
                    let r = match &plan[st.step] {
                        ComposeStep::Open(th) => retry!(t.open_thread(th)),
                        ComposeStep::Send { thread, to, body } => {
                            let r = retry!(t.send(thread, to.as_deref(), body));
                            match &r {
                                Ok(OpResult::Accepted { display, .. }) => {
                                    t.note("SENT", Some(display), Some(body), to.clone().map(|x| format!("to {x}")))
                                }
                                Err(e) => t.note("SEND_REJECTED", None, Some(body), Some(format!("{e:?}"))),
                                _ => {}
                            }
                            r
                        }
                    };
                    let _ = r;
                    st.step += 1;
                }
                let _ = retry!(t.end_compose());
                RunState::Exited { final_text: None }
            }
            Purpose::Work => {
                let Ok(body) = t.body() else { return RunState::Exited { final_text: None } };
                if !st.read {
                    t.note("READ_LETTER", item, Some(&body), t.header("from").map(|f| format!("from {f}")));
                    st.read = true;
                }
                let reply = deterministic_reply(t.resident, item.unwrap_or("?"), &body);
                match self.work.clone() {
                    WorkMode::ReplyFile => {
                        t.write_reply(ReplyKind::Done, &reply).expect("reply file");
                        t.note("WROTE_REPLY_FILE", item, Some(&reply), Some(format!("{}.done.md", t.grant_display)));
                        RunState::Exited { final_text: None }
                    }
                    WorkMode::FinishTool => {
                        let r = retry!(t.finish(FinishOutcome::Done, &reply));
                        t.note("FINISHED", item, Some(&reply), Some(format!("{r:?}")));
                        RunState::Exited { final_text: None }
                    }
                    WorkMode::OrdinaryText => RunState::Exited { final_text: Some("Thanks, I read it.".into()) },
                    WorkMode::Silent => RunState::Exited { final_text: None },
                    WorkMode::Hang => RunState::Running,
                    WorkMode::Slow { ms } => {
                        let until = *st.until.get_or_insert(t.now_ms + ms);
                        if t.now_ms < until {
                            self.wake_at = Some(until);
                            return RunState::Running;
                        }
                        t.write_reply(ReplyKind::Done, &reply).expect("reply file");
                        t.note("WROTE_REPLY_FILE", item, Some(&reply), Some(format!("{}.done.md after slow work", t.grant_display)));
                        RunState::Exited { final_text: None }
                    }
                }
            }
            Purpose::Resume => {
                let body = t.body().unwrap_or_default();
                if !st.read {
                    t.note("READ_RETURN", item, Some(&body), t.header("return_item"));
                    st.read = true;
                }
                let _ = retry!(t.finish(FinishOutcome::Done, format!("resumed with return sha256 {}", sha256_hex(&body)).as_bytes()));
                RunState::Exited { final_text: None }
            }
            Purpose::Clarification => {
                let body = t.body().unwrap_or_default();
                t.note("READ_QUESTION", item, Some(&body), None);
                let _ = retry!(t.answer(b"Tuesday's revision."));
                RunState::Exited { final_text: None }
            }
            Purpose::Result => {
                let body = t.body().unwrap_or_default();
                if !st.read {
                    t.note("READ_RESULT", item, Some(&body), t.header("outcome").map(|o| format!("outcome {o}")));
                    st.read = true;
                }
                let _ = retry!(t.ack_result());
                RunState::Exited { final_text: None }
            }
            // Commissioning purposes never reach the prototype's test doubles; a
            // production gate establishes their evidence itself (§5.6 GATE_ECHO).
            Purpose::Intro | Purpose::Check | Purpose::Probe => RunState::Exited { final_text: None },
        }
    }
}
