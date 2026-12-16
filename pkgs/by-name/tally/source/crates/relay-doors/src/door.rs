//! One isolated door: mailbox broker + execution gate + household-letta wake adapter +
//! the disposable resident runtime behind it (design §3.6, §4.2).
//!
//! Every step is driven from the gate's durable journal, so the door can be interrupted at
//! any point and resumed: an action is recorded before staging, `WAKING` is recorded before
//! the external wake (a restart that finds `WAKING` reports `Ambiguous` and never re-wakes),
//! and admission, installation, receipt and termination are each journaled.
use crate::gate::{ActionRec, GateJournal, RuntimeRec};
use crate::mailbox::FileMailbox;
use crate::resident::{Resident, ResidentLog, RunState, TurnCtx};
use relay_core::adapters::{HouseholdLetta, ResidentMailbox, RuntimeStart, WakeMessage};
use relay_core::clock::Clock;
use relay_core::ids::sha256_hex;
use relay_core::ops::*;
use relay_core::policy::ensure_test_identity;
use std::path::Path;
use std::sync::Arc;

pub struct MailboxDoor<M: ResidentMailbox = FileMailbox> {
    pub resident: String,
    credential: String,
    pub mailbox: M,
    pub journal: GateJournal,
    letta: Arc<dyn HouseholdLetta>,
    behaviour: Box<dyn Resident>,
    clock: Arc<dyn Clock>,
    heartbeat_ms: i64,
    /// Simulates an unreachable XDDD / isolated gate: the door does nothing while paused.
    pub paused: bool,
    pub log: ResidentLog,
}

const LIVE: [&str; 4] = ["STARTING", "ADMITTED", "INSTALLED", "RUNNING"];

impl MailboxDoor<FileMailbox> {
    pub fn open(
        base: &Path,
        resident: &str,
        credential: &str,
        letta: Arc<dyn HouseholdLetta>,
        behaviour: Box<dyn Resident>,
        clock: Arc<dyn Clock>,
        heartbeat_ms: i64,
    ) -> Result<Self, String> {
        ensure_test_identity(resident)?;
        let mailbox = FileMailbox::open(&base.join(resident))?;
        let service_dir = mailbox.service_dir();
        let log_path = mailbox.root().join("mailbox/resident-log.jsonl");
        Self::assemble(resident, credential, mailbox, &service_dir, &log_path, letta, behaviour, clock, heartbeat_ms)
    }
}

impl<M: ResidentMailbox> MailboxDoor<M> {
    /// Production construction (§5.2): the mailbox is supplied by the caller (on XDDD,
    /// a client of the separate broker service), gate state lives in `service_dir`,
    /// and production identities are permitted. Everything else — the gate journal,
    /// admission state machine, evidence flow — is the same code the prototype proved.
    #[allow(clippy::too_many_arguments)]
    pub fn open_with(
        resident: &str,
        credential: &str,
        mailbox: M,
        service_dir: &Path,
        log_path: &Path,
        letta: Arc<dyn HouseholdLetta>,
        behaviour: Box<dyn Resident>,
        clock: Arc<dyn Clock>,
        heartbeat_ms: i64,
    ) -> Result<Self, String> {
        Self::assemble(resident, credential, mailbox, service_dir, log_path, letta, behaviour, clock, heartbeat_ms)
    }

    fn assemble(
        resident: &str,
        credential: &str,
        mailbox: M,
        service_dir: &Path,
        log_path: &Path,
        letta: Arc<dyn HouseholdLetta>,
        behaviour: Box<dyn Resident>,
        clock: Arc<dyn Clock>,
        heartbeat_ms: i64,
    ) -> Result<Self, String> {
        std::fs::create_dir_all(service_dir).map_err(|e| e.to_string())?;
        std::fs::write(service_dir.join("credential"), credential).map_err(|e| e.to_string())?;
        let journal = GateJournal::open(&service_dir.join("gate.sqlite")).map_err(|e| e.to_string())?;
        let log = ResidentLog::with_file(log_path.to_path_buf());
        let door = MailboxDoor {
            resident: resident.to_string(),
            credential: credential.to_string(),
            mailbox,
            journal,
            letta,
            behaviour,
            clock,
            heartbeat_ms,
            paused: false,
            log,
        };
        door.recover()?;
        Ok(door)
    }

    /// The door's service credential (tests use it to attempt forbidden operations).
    pub fn credential(&self) -> &str {
        &self.credential
    }

    /// Door restart: runtimes executing in a previous door process did not survive it.
    fn recover(&self) -> Result<(), String> {
        for rt in self.journal.runtimes_in(&LIVE).map_err(|e| e.to_string())? {
            self.end_runtime(&rt, None, "runtime did not survive a door restart");
        }
        Ok(())
    }

    fn now(&self) -> i64 {
        self.clock.now_ms()
    }

    /// Earliest time at which this door has timed work (heartbeats, slow residents).
    pub fn next_timer(&self) -> Option<i64> {
        let mut t: Vec<i64> = self
            .journal
            .runtimes_in(&["RUNNING"])
            .unwrap_or_default()
            .iter()
            .filter_map(|r| r.last_heartbeat.map(|h| h + self.heartbeat_ms))
            .collect();
        if !self.journal.runtimes_in(&["RUNNING"]).unwrap_or_default().is_empty() {
            t.extend(self.behaviour.next_timer());
        }
        t.into_iter().min()
    }

    /// One pass of the door's event loop. Returns true if anything changed.
    pub fn step(&mut self, room: &mut dyn Room) -> bool {
        if self.paused {
            return false;
        }
        let mut progress = false;
        // 1. retrieve published actions over the authenticated outbound connection
        if let Ok(OpResult::Actions { actions }) = room.call(&self.credential, "", RoomOp::PullActions) {
            for a in actions {
                if self.journal.record_action(&a, self.now()).expect("gate journal") {
                    progress = true;
                } else if let Ok(Some(rec)) = self.journal.action(&a.action_id) {
                    if rec.state == "ACKED" {
                        // Relay did not record our acknowledgement (e.g. it restarted): repeat the
                        // acknowledgement from the journal. Nothing external is repeated.
                        let _ = self.send_ack(room, &rec);
                    }
                }
            }
        }
        // 2. advance every unacknowledged action from its journaled state
        for rec in self.journal.unacked_actions().expect("gate journal") {
            progress |= self.advance_action(room, rec);
        }
        // 3. runtime starts observed by the admission wrapper
        for start in self.letta.poll_runtime_starts(&self.resident) {
            progress |= self.on_runtime_start(start);
        }
        // 4. advance runtimes
        for rt in self.journal.runtimes_in(&["STARTING", "ADMITTED", "INSTALLED", "RUNNING", "TERMINATED"]).expect("gate journal") {
            progress |= self.advance_runtime(room, rt);
        }
        // 5. service heartbeats for admitted runtimes
        self.heartbeats(room);
        progress
    }

    fn send_ack(&self, room: &mut dyn Room, rec: &ActionRec) -> bool {
        let ev = rec.evidence.clone().unwrap_or(ActionEvidence {
            staged_file_sha256: None, staged_body_sha256: None, staged_ref: None,
            wake: WakeOutcome::NotApplicable, note: None,
        });
        let op = RoomOp::AckAction { action_id: rec.action.action_id.clone(), evidence: ev };
        match room.call(&self.credential, &format!("ack:{}", rec.action.action_id), op) {
            Ok(_) | Err(RoomError::Rejected(_)) => {
                self.journal.set_action(&rec.action.action_id, "ACKED", None).expect("gate journal");
                true
            }
            Err(RoomError::Unavailable(_)) => false,
        }
    }

    fn advance_action(&mut self, room: &mut dyn Room, rec: ActionRec) -> bool {
        let a = rec.action.clone();
        let id = a.action_id.clone();
        let mut ev = rec.evidence.clone().unwrap_or(ActionEvidence {
            staged_file_sha256: None, staged_body_sha256: None, staged_ref: None,
            wake: WakeOutcome::NotApplicable, note: None,
        });
        let mut state = rec.state.clone();
        let mut progressed = false;
        loop {
            match state.as_str() {
                "RECORDED" => {
                    match a.kind {
                        ActionKind::Deliver => {
                            if self.journal.is_closed(&a.grant_id).unwrap_or(false) {
                                ev.note = Some("admission already closed locally".into());
                                self.journal.set_action(&id, "LOCAL_DONE", Some(&ev)).unwrap();
                            } else {
                                match self.mailbox.stage(&a) {
                                    Ok(s) => {
                                        ev.staged_file_sha256 = Some(s.file_sha256);
                                        ev.staged_body_sha256 = Some(s.body_sha256);
                                        ev.staged_ref = Some(s.staged_ref);
                                        self.journal.set_action(&id, "STAGED", Some(&ev)).unwrap();
                                    }
                                    Err(e) => {
                                        ev.wake = WakeOutcome::Failed { reason: format!("staging failed: {e}") };
                                        self.journal.set_action(&id, "LOCAL_DONE", Some(&ev)).unwrap();
                                    }
                                }
                            }
                        }
                        ActionKind::Terminate => {
                            self.terminate_grant(&a.grant_id, a.reason.as_deref().unwrap_or("terminated by Relay"));
                            self.journal.set_action(&id, "LOCAL_DONE", Some(&ev)).unwrap();
                        }
                        ActionKind::Revoke => {
                            self.journal.close_grant(&a.grant_id, a.reason.as_deref().unwrap_or("revoked by Relay"), self.now()).unwrap();
                            let _ = self.mailbox.discard_staged(&a.grant_display);
                            self.journal.set_action(&id, "LOCAL_DONE", Some(&ev)).unwrap();
                        }
                    }
                }
                "STAGED" => {
                    // Journal before attempting the external wake (design §3.6 Entry step 2).
                    self.journal.set_action(&id, "WAKING", None).unwrap();
                    let item = a.relay_item.clone().unwrap_or_default();
                    let msg = WakeMessage {
                        opaque_ref: a.action_id.clone(),
                        relay_header: format!("X-Relay-Attribution: Relay (prototype service identity); action {}", a.action_id),
                        text: format!(
                            "Relay · Household letter {item}\nYour granted letter is available through the room's mailbox tool.\n\
                             You can return a result, request a consultation or clarification, or record a blocker. \
                             A designated reply file is also accepted."),
                    };
                    match self.letta.wake(&self.resident, &msg) {
                        Ok(r) => {
                            ev.wake = WakeOutcome::Submitted { wake_ref: r };
                            self.journal.set_action(&id, "WOKEN", Some(&ev)).unwrap();
                        }
                        Err(e) => {
                            ev.wake = WakeOutcome::Failed { reason: e };
                            self.journal.set_action(&id, "WAKE_FAILED", Some(&ev)).unwrap();
                        }
                    }
                }
                "WAKING" => {
                    // Found after an interruption: the wake may or may not have left. Never repeat it.
                    ev.wake = WakeOutcome::Ambiguous;
                    self.journal.set_action(&id, "WAKE_AMBIGUOUS", Some(&ev)).unwrap();
                }
                "WOKEN" | "WAKE_FAILED" | "WAKE_AMBIGUOUS" | "LOCAL_DONE" => {
                    let rec = self.journal.action(&id).unwrap().expect("journaled action");
                    return self.send_ack(room, &rec) || progressed;
                }
                _ => return progressed,
            }
            progressed = true;
            state = self.journal.action(&id).unwrap().expect("journaled action").state;
        }
    }

    fn on_runtime_start(&mut self, start: RuntimeStart) -> bool {
        let now = self.now();
        let Some(rec) = self.journal.action(&start.opaque_ref).unwrap() else {
            self.journal.refuse_runtime(&start.runtime_id, "?", &start.opaque_ref, "unknown opaque reference", now).unwrap();
            return true;
        };
        let a = rec.action;
        if self.journal.is_closed(&a.grant_id).unwrap() {
            self.journal
                .refuse_runtime(&start.runtime_id, &a.grant_id, &a.action_id,
                                "admission closed locally; a delayed invocation cannot enter", now)
                .unwrap();
            return true;
        }
        if !self.journal.start_runtime(&start.runtime_id, &a.grant_id, &a.action_id, now).unwrap() {
            self.journal
                .refuse_runtime(&start.runtime_id, &a.grant_id, &a.action_id,
                                "local execution lock is held by another runtime", now)
                .unwrap();
        }
        true
    }

    fn advance_runtime(&mut self, room: &mut dyn Room, rt: RuntimeRec) -> bool {
        let Some(rec) = self.journal.action(&rt.action_id).unwrap() else { return false };
        let a = rec.action;
        let now = self.now();
        match rt.state.as_str() {
            "STARTING" => {
                if self.journal.is_closed(&a.grant_id).unwrap() {
                    self.end_runtime(&rt, None, "admission closed before entry");
                    return true;
                }
                let op = RoomOp::Enter {
                    grant_id: a.grant_id.clone(),
                    nonce: a.nonce.clone().unwrap_or_default(),
                    runtime_id: rt.runtime_id.clone(),
                };
                match room.call(&self.credential, &format!("enter:{}:{}", a.grant_id, rt.runtime_id), op) {
                    Ok(OpResult::Admitted { .. }) => {
                        if self.journal.is_closed(&a.grant_id).unwrap() {
                            // A delayed acknowledgement cannot resurrect a closed execution (§3.6).
                            self.end_runtime(&rt, None, "admission acknowledgement arrived after local closure");
                        } else {
                            self.journal.set_runtime(&rt.runtime_id, "ADMITTED").unwrap();
                        }
                        true
                    }
                    Ok(_) => false,
                    Err(RoomError::Rejected(r)) => {
                        self.journal
                            .refuse_runtime(&rt.runtime_id, &a.grant_id, &a.action_id,
                                            &format!("room refused entry: {:?}: {}", r.code, r.detail), now)
                            .unwrap();
                        true
                    }
                    Err(RoomError::Unavailable(_)) => false,
                }
            }
            "ADMITTED" => {
                let off = a.material.as_ref().map(|m| m.body_offset).unwrap_or(0);
                match self.mailbox.install(&a.grant_display, off) {
                    Ok(ins) => {
                        self.journal
                            .set_installed(&rt.runtime_id, &ins.installation_ref, &ins.file_sha256, &ins.body_sha256, now)
                            .unwrap();
                    }
                    Err(e) => self.end_runtime(&rt, None, &format!("installation failed: {e}")),
                }
                true
            }
            "INSTALLED" => {
                let op = RoomOp::Receipt {
                    grant_id: a.grant_id.clone(),
                    runtime_id: rt.runtime_id.clone(),
                    file_sha256: rt.file_sha256.clone().unwrap_or_default(),
                    body_sha256: rt.body_sha256.clone().unwrap_or_default(),
                    installation_ref: rt.installed_ref.clone().unwrap_or_default(),
                };
                match room.call(&self.credential, &format!("receipt:{}:{}", a.grant_id, rt.runtime_id), op) {
                    Ok(_) => {
                        self.journal.set_runtime(&rt.runtime_id, "RUNNING").unwrap();
                        self.journal.heartbeat(&rt.runtime_id, now).unwrap();
                        true
                    }
                    Err(RoomError::Rejected(r)) => {
                        self.end_runtime(&rt, None, &format!("receipt refused: {:?}", r.code));
                        true
                    }
                    Err(RoomError::Unavailable(_)) => false,
                }
            }
            "RUNNING" => {
                let state = {
                    let MailboxDoor { resident, credential, mailbox, journal, behaviour, log, clock, .. } = self;
                    let mut ctx = TurnCtx {
                        resident,
                        purpose: a.purpose,
                        grant_id: &a.grant_id,
                        grant_display: &a.grant_display,
                        runtime_id: &rt.runtime_id,
                        relay_item: a.relay_item.as_deref(),
                        now_ms: clock.now_ms(),
                        log,
                        mailbox,
                        journal,
                        room: &mut *room,
                        credential,
                    };
                    behaviour.poll(&mut ctx)
                };
                match state {
                    RunState::Running => false,
                    RunState::Exited { final_text } => {
                        self.end_runtime(&rt, final_text, "run ended");
                        true
                    }
                }
            }
            "TERMINATED" => {
                let op = RoomOp::Terminated {
                    grant_id: a.grant_id.clone(),
                    runtime_id: rt.runtime_id.clone(),
                    installed: rt.installed_ref.is_some(),
                    reply: rt.reply.clone(),
                };
                match room.call(&self.credential, &format!("terminated:{}:{}", a.grant_id, rt.runtime_id), op) {
                    Ok(_) | Err(RoomError::Rejected(_)) => {
                        self.journal.set_runtime(&rt.runtime_id, "REPORTED").unwrap();
                        true
                    }
                    Err(RoomError::Unavailable(_)) => false,
                }
            }
            _ => false,
        }
    }

    /// Observe termination: collect the designated reply (or final text), remove working
    /// files into service-only archive, close the admission and record the terminal event.
    fn end_runtime(&self, rt: &RuntimeRec, final_text: Option<String>, note: &str) {
        let Some(rec) = self.journal.action(&rt.action_id).unwrap() else { return };
        let display = rec.action.grant_display;
        let reply = if rt.installed_ref.is_some() {
            match self.mailbox.collect_reply(&display) {
                Ok(Some(r)) => Some(r),
                _ => final_text.map(|t| {
                    let bytes = t.into_bytes();
                    ReplyEvidence { kind: ReplyKind::Ordinary, sha256: sha256_hex(&bytes), bytes, file_ref: "final-turn text".into() }
                }),
            }
        } else {
            None
        };
        let _ = self.mailbox.archive(&display);
        self.journal.close_grant(&rt.grant_id, note, self.now()).unwrap();
        self.journal.set_terminated(&rt.runtime_id, reply.as_ref(), note, self.now()).unwrap();
    }

    fn terminate_grant(&mut self, grant_id: &str, reason: &str) {
        match self.journal.runtime_for_grant(grant_id).unwrap() {
            Some(rt) if LIVE.contains(&rt.state.as_str()) => self.end_runtime(&rt, None, &format!("terminated by Relay: {reason}")),
            _ => self.journal.close_grant(grant_id, reason, self.now()).unwrap(),
        }
    }

    fn heartbeats(&mut self, room: &mut dyn Room) {
        let now = self.now();
        for rt in self.journal.runtimes_in(&["RUNNING"]).unwrap_or_default() {
            if now >= rt.last_heartbeat.unwrap_or(0) + self.heartbeat_ms {
                let op = RoomOp::Heartbeat { grant_id: rt.grant_id.clone(), runtime_id: rt.runtime_id.clone() };
                if room.call(&self.credential, "", op).is_ok() {
                    self.journal.heartbeat(&rt.runtime_id, now).unwrap();
                }
            }
        }
    }
}
