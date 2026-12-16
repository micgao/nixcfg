//! Scripted residents for protocol fixtures (environment F). Each resident pops one act per
//! WORK / RESUME / CLARIFICATION turn, in the deterministic order the dispatcher serves them.
use relay_core::ops::{FinishOutcome, OpResult, RejectCode, RoomError};
use relay_core::model::Purpose;
use relay_doors::{ComposeStep, Resident, RunState, TurnCtx};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub enum Act {
    Consult(&'static str),
    Ask,
    Answer,
    Blocked,
    Finish,
    ReplyFile,
}

#[derive(Clone, Debug)]
pub struct Rejected {
    pub resident: String,
    pub purpose: Purpose,
    pub op: String,
    pub code: RejectCode,
    pub detail: String,
}

pub type Rejections = Arc<Mutex<Vec<Rejected>>>;

pub struct ScriptResident {
    pub name: &'static str,
    acts: VecDeque<Act>,
    compose: Option<Vec<ComposeStep>>,
    pub rejections: Rejections,
    /// In RESULT turns, first try to `send` (a forbidden reply loop) before acknowledging.
    pub try_send_from_result: bool,
}

impl ScriptResident {
    pub fn new(name: &'static str, acts: Vec<Act>, rejections: Rejections) -> Self {
        ScriptResident { name, acts: acts.into(), compose: None, rejections, try_send_from_result: false }
    }
    pub fn composing(mut self, steps: Vec<ComposeStep>) -> Self {
        self.compose = Some(steps);
        self
    }
    fn record(&self, t: &TurnCtx<'_>, op: &str, e: RoomError) {
        if let RoomError::Rejected(r) = e {
            self.rejections.lock().unwrap().push(Rejected {
                resident: self.name.to_string(),
                purpose: t.purpose,
                op: op.to_string(),
                code: r.code,
                detail: r.detail,
            });
        } else {
            panic!("room unavailable in an in-process fixture: {e:?}");
        }
    }
}

impl Resident for ScriptResident {
    fn poll(&mut self, t: &mut TurnCtx<'_>) -> RunState {
        match t.purpose {
            Purpose::Compose => {
                for step in self.compose.take().unwrap_or_default() {
                    let r = match &step {
                        ComposeStep::Open(th) => t.open_thread(th),
                        ComposeStep::Send { thread, to, body } => t.send(thread, to.as_deref(), body),
                    };
                    if let Err(e) = r {
                        self.record(t, "compose", e);
                    }
                }
                let _ = t.end_compose();
                RunState::Exited { final_text: None }
            }
            Purpose::Result => {
                if self.try_send_from_result {
                    if let Err(e) = t.send("anything", Some("Mailbox-B"), b"a reply that would restart the loop") {
                        self.record(t, "send", e);
                    }
                    if let Err(e) = t.consult("Mailbox-B", b"consult from a result turn") {
                        self.record(t, "consult", e);
                    }
                }
                let _ = t.ack_result();
                RunState::Exited { final_text: None }
            }
            _ => {
                let act = self.acts.pop_front().unwrap_or(Act::Finish);
                let me = self.name;
                let finish = |t: &mut TurnCtx<'_>, why: String| {
                    t.finish(FinishOutcome::Done, why.as_bytes()).expect("finish is always permitted");
                };
                match act {
                    Act::Consult(to) => match t.consult(to, format!("{me} consults {to}").as_bytes()) {
                        Ok(OpResult::Disposition { .. }) => {}
                        Ok(other) => panic!("unexpected {other:?}"),
                        Err(e) => {
                            let code = e.code();
                            self.record(t, "consult", e);
                            finish(t, format!("{me} could not consult {to}: {code:?}; finishing with an explicit account"));
                        }
                    },
                    Act::Ask => {
                        if let Err(e) = t.ask(b"Which revision, Tuesday's or today's?") {
                            let code = e.code();
                            self.record(t, "ask", e);
                            finish(t, format!("{me} could not ask: {code:?}"));
                        }
                    }
                    Act::Answer => {
                        t.answer(b"Tuesday's revision.").expect("answer");
                    }
                    Act::Blocked => {
                        t.blocked(b"The shared printer is offline.").expect("blocked");
                    }
                    Act::Finish => finish(t, format!("{me} finished {}", t.relay_item.unwrap_or("?"))),
                    Act::ReplyFile => t.write_reply(relay_core::ops::ReplyKind::Done, b"pong").expect("reply file"),
                }
                RunState::Exited { final_text: None }
            }
        }
    }
}

/// Count rejections by code.
pub fn codes(r: &Rejections) -> HashMap<RejectCode, usize> {
    let mut m = HashMap::new();
    for x in r.lock().unwrap().iter() {
        *m.entry(x.code).or_insert(0) += 1;
    }
    m
}
