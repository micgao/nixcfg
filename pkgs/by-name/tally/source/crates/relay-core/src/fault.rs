//! Fault injection for crash/restart tests (design §6.1 item 5, environment F/R only).
//!
//! A crash point is a named place in Relay's code, e.g. `grant_commit:WORK` (just after the
//! grant + outbox transaction committed) or `op_commit:enter:Mailbox-B` (just after an
//! admission committed, before its acknowledgement left). `op_precommit:*` fires with the
//! transaction still open, so its work is rolled back.
//!
//! * `Abort` — `std::process::abort()`: the real process dies with no destructors or flushes,
//!   equivalent to SIGKILL at that instruction. Used by the multi-process crash test.
//! * `Poison` — the in-process instance marks itself crashed and refuses all further calls;
//!   the harness discards it and reopens the ledger, leaving doors and runtimes running.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FaultMode {
    #[default]
    Poison,
    Abort,
}

#[derive(Clone, Debug, Default)]
pub struct Faults {
    pub crash_at: Vec<String>,
    pub mode: FaultMode,
}

impl Faults {
    pub fn none() -> Self {
        Faults::default()
    }
    pub fn poison(points: &[&str]) -> Self {
        Faults { crash_at: points.iter().map(|s| s.to_string()).collect(), mode: FaultMode::Poison }
    }
    pub fn abort(points: &[&str]) -> Self {
        Faults { crash_at: points.iter().map(|s| s.to_string()).collect(), mode: FaultMode::Abort }
    }
    pub fn matches(&self, keys: &[String]) -> Option<String> {
        keys.iter().find(|k| self.crash_at.iter().any(|c| c == *k)).cloned()
    }
}
