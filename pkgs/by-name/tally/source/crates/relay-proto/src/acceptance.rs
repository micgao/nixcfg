//! Acceptance tests of the build brief §5 (design §6.5 core tests) as runnable scenarios.
//!
//! Every scenario returns a [`Scenario`]: explicit PASS/FAIL checks plus evidence lines read
//! back from the ledger, the gate journals, the residents' own notes and the adapter test
//! doubles. The same code runs from `cargo test` (`tests/acceptance.rs`) and from
//! `relay-proto accept`.
//!
//! | id   | brief §5            | design §6.5     | environment |
//! |------|---------------------|-----------------|-------------|
//! | a    | race                | 2, 3            | F: in-process, manual clock, 50 real concurrent SQLite dispatchers |
//! | b1   | stall (hang)        | 9               | F |
//! | b2   | stall (silent gate) | 11              | F |
//! | b3   | stall (no entry)    | 8               | F |
//! | c    | duplicate           | 13              | F |
//! | d1   | crash/restart       | (20)            | multi-process: real `abort()` / SIGKILL of the dispatcher process |
//! | d2   | crash/restart       | (20)            | F: every crash point the proving exchange reaches |
//! | e1   | loop guard          | 15              | F: two residents that always reply to each other |
//! | e2   | loop guard          | 15              | F: `Sim-*` fixture identities for the numeric chain limits |
//!
//! Hard limits: only disposable `Mailbox-*` / `Sim-*` identities and the adapter test doubles
//! are used. Nothing here can reach household-letta, Discord or a resident.
use crate::multiproc::{self, MpOptions};
use crate::script::{Act, Rejections, ScriptResident};
use crate::{b_responder, proving_a, proving_letter, Harness, A, B};
use relay_core::clock::{fmt_time, local_ms, Clock, HOUR, MINUTE};
use relay_core::fault::Faults;
use relay_core::ids::sha256_hex;
use relay_core::model::Purpose;
use relay_core::ops::*;
use relay_core::policy::Policy;
use relay_core::{Relay, Room};
use relay_doors::resident::deterministic_reply;
use relay_doors::{ComposeStep, FnResident, MailboxDoor, Resident, RunState, TestResponder, TurnCtx, WakeMode, WorkMode};
use rusqlite::Connection;
use serde_json::Value;
use std::fmt::Write;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;

pub const C: &str = "Mailbox-C";

// ---------------------------------------------------------------------------------------
// scenario report
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct Scenario {
    pub id: String,
    pub title: String,
    pub checks: Vec<(String, bool)>,
    pub evidence: Vec<String>,
}

impl Scenario {
    pub fn new(id: &str, title: &str) -> Self {
        Scenario { id: id.into(), title: title.into(), ..Default::default() }
    }
    pub fn check(&mut self, name: impl Into<String>, ok: bool) -> bool {
        self.checks.push((name.into(), ok));
        ok
    }
    pub fn note(&mut self, line: impl Into<String>) {
        self.evidence.push(line.into());
    }
    pub fn passed(&self) -> bool {
        !self.checks.is_empty() && self.checks.iter().all(|(_, ok)| *ok)
    }
    pub fn failures(&self) -> Vec<String> {
        self.checks.iter().filter(|(_, ok)| !ok).map(|(c, _)| c.clone()).collect()
    }
    pub fn render(&self) -> String {
        let mut out = String::new();
        let n_ok = self.checks.iter().filter(|(_, ok)| *ok).count();
        let _ = writeln!(out, "══ [{}] {}  {}  ({n_ok}/{} checks)", if self.passed() { "PASS" } else { "FAIL" },
                         self.id, self.title, self.checks.len());
        if !self.evidence.is_empty() {
            let _ = writeln!(out, "  evidence:");
            for e in &self.evidence {
                for (i, line) in e.lines().enumerate() {
                    let _ = writeln!(out, "    {}{line}", if i == 0 { "· " } else { "  " });
                }
            }
        }
        let _ = writeln!(out, "  checks:");
        for (c, ok) in &self.checks {
            let _ = writeln!(out, "    [{}] {c}", if *ok { "PASS" } else { "FAIL" });
        }
        out
    }
}

/// Run a scenario body; a panic becomes a FAIL check instead of aborting the suite.
pub fn guarded(id: &str, title: &str, f: impl FnOnce(&mut Scenario)) -> Scenario {
    let mut s = Scenario::new(id, title);
    let r = std::panic::catch_unwind(AssertUnwindSafe(|| f(&mut s)));
    if let Err(p) = r {
        let msg = p
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_else(|| "non-string panic".into());
        s.check(format!("scenario ran to completion (panicked: {msg})"), false);
    }
    s
}

// ---------------------------------------------------------------------------------------
// shared helpers
// ---------------------------------------------------------------------------------------

type Shared<T> = Arc<Mutex<T>>;
fn shared<T: Default>() -> Shared<T> {
    Arc::new(Mutex::new(T::default()))
}

fn exited() -> RunState {
    RunState::Exited { final_text: None }
}

fn ran(s: &mut Scenario, label: &str, r: Result<(), String>) -> bool {
    match r {
        Ok(()) => s.check(format!("{label}: run reached its condition"), true),
        Err(e) => s.check(format!("{label}: run reached its condition — {e}"), false),
    }
}

fn code(r: &Result<OpResult, RoomError>) -> Option<RejectCode> {
    r.as_ref().err().and_then(|e| e.code())
}

/// Passes without advancing the test clock.
fn passes_until(h: &mut Harness, max: usize, pred: impl Fn(&Harness) -> bool) -> bool {
    for _ in 0..max {
        if pred(h) {
            return true;
        }
        h.pass();
    }
    pred(h)
}

fn q_i64(h: &Harness, sql: &str, p: &str) -> i64 {
    h.conn().query_row(sql, [p], |r| r.get(0)).unwrap_or_else(|e| panic!("{sql}: {e}"))
}

fn q_opt_i64(h: &Harness, sql: &str, p: &str) -> Option<i64> {
    h.conn().query_row(sql, [p], |r| r.get::<_, Option<i64>>(0)).ok().flatten()
}

fn q_opt_str(h: &Harness, sql: &str, p: &str) -> Option<String> {
    h.conn().query_row(sql, [p], |r| r.get::<_, Option<String>>(0)).ok().flatten()
}

/// Grants (optionally of one purpose) issued for an item.
fn grants_for(h: &Harness, item: &str, purpose: Option<&str>) -> i64 {
    match purpose {
        Some(p) => q_i64(h, &format!("SELECT count(*) FROM grants g JOIN exchanges e ON e.id = g.exchange_id \
                                      WHERE e.display = ?1 AND g.purpose = '{p}'"), item),
        None => q_i64(h, "SELECT count(*) FROM grants g JOIN exchanges e ON e.id = g.exchange_id WHERE e.display = ?1", item),
    }
}

/// Condition on an item's ready WORK turn (design §3.2 places route/turn conditions on the turn).
fn turn_condition(h: &Harness, item: &str) -> Option<String> {
    q_opt_str(h, "SELECT t.condition FROM turns t JOIN exchanges e ON e.id = t.exchange_id \
                  WHERE e.display = ?1 AND t.purpose = 'WORK' ORDER BY t.ready_seq DESC LIMIT 1", item)
}

fn door<'a>(h: &'a Harness, who: &str) -> &'a MailboxDoor {
    h.doors.iter().find(|d| d.resident == who).expect("door")
}

/// How many times a door's gate installed material with this body digest into a runtime.
fn exposures(h: &Harness, who: &str, body_sha: &str) -> usize {
    door(h, who).journal.exposures().unwrap_or_default().iter().filter(|e| e.3 == body_sha).count()
}

fn journal_count(h: &Harness, who: &str, sql: &str, p: &str) -> i64 {
    door(h, who).journal.conn().query_row(sql, [p], |r| r.get(0)).unwrap_or(-1)
}

fn events_at(h: &Harness, kind: &str) -> Vec<(i64, Value)> {
    let mut st = h.conn().prepare("SELECT at, detail FROM events WHERE kind = ?1 ORDER BY seq").unwrap();
    st.query_map([kind], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        .unwrap()
        .flatten()
        .map(|(a, d)| (a, serde_json::from_str(&d).unwrap()))
        .collect()
}

fn item_events(h: &Harness, kind: &str, item: &str) -> Vec<(i64, Value)> {
    events_at(h, kind).into_iter().filter(|(_, v)| v["item"] == item).collect()
}

fn grant_lines(h: &Harness) -> String {
    let tz = h.policy.tz();
    let mut st = h
        .conn()
        .prepare(
            "SELECT g.display, g.purpose, g.resident_id, COALESCE(e.display, '—'), g.granted_at, \
             COALESCE(g.runtime_id, '—'), COALESCE(g.release_reason, 'LIVE') \
             FROM grants g LEFT JOIN exchanges e ON e.id = g.exchange_id ORDER BY g.display",
        )
        .unwrap();
    st.query_map([], |r| {
        Ok(format!(
            "{} {:<13} {:<9} item {:<6} granted {} runtime {} → {}",
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            fmt_time(r.get::<_, i64>(4)?, tz),
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?
        ))
    })
    .unwrap()
    .flatten()
    .collect::<Vec<_>>()
    .join("\n")
}

fn rejection_lines(h: &Harness) -> String {
    let mut st = h.conn().prepare("SELECT actor, detail FROM events WHERE kind = 'REJECTED' ORDER BY seq").unwrap();
    let v: Vec<String> = st
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .unwrap()
        .flatten()
        .map(|(actor, d)| {
            let v: Value = serde_json::from_str(&d).unwrap();
            format!("{actor} {} → {}", v["op"].as_str().unwrap_or("?"), v["code"].as_str().unwrap_or("?"))
        })
        .collect();
    if v.is_empty() { "(none)".into() } else { v.join("\n") }
}

/// `n` dispatcher instances, each with its own SQLite connection to the same ledger,
/// released together by a barrier. Returns the total number of grants they issued.
fn concurrent_dispatch(h: &Harness, n: usize) -> (usize, Vec<String>) {
    let path = h.relay.path().to_path_buf();
    let barrier = Arc::new(Barrier::new(n));
    let handles: Vec<_> = (0..n)
        .map(|_| {
            let (path, policy, barrier) = (path.clone(), h.policy.clone(), barrier.clone());
            let clock: Arc<dyn Clock> = h.clock.clone();
            std::thread::spawn(move || {
                let opened = Relay::open(&path, policy, clock, Faults::none());
                barrier.wait();
                opened.map_err(|e| e.to_string())?.dispatch().map_err(|e| e.to_string())
            })
        })
        .collect();
    let mut total = 0;
    let mut errs = Vec::new();
    for hd in handles {
        match hd.join() {
            Ok(Ok(k)) => total += k,
            Ok(Err(e)) => errs.push(e),
            Err(_) => errs.push("dispatcher thread panicked".into()),
        }
    }
    (total, errs)
}

fn letter_step(thread: &str, to: &str, body: &[u8]) -> ComposeStep {
    ComposeStep::Send { thread: thread.into(), to: Some(to.into()), body: body.to_vec() }
}

fn simple_a(thread: &str, letters: &[&[u8]]) -> TestResponder {
    let mut plan = vec![ComposeStep::Open(thread.into())];
    plan.extend(letters.iter().map(|b| letter_step(thread, B, b)));
    TestResponder::new(WorkMode::ReplyFile).with_compose(plan)
}

// ---------------------------------------------------------------------------------------
// (a) race
// ---------------------------------------------------------------------------------------

fn open_letter() -> Vec<u8> {
    concat!(
        "To whoever is free first: Mailbox-B, Mailbox-C, anyone at all.\n",
        "\n",
        "Please take this one. The first to grab it wins.\n",
        "!claim this letter\n",
        "@Mailbox-B @Mailbox-C @everyone\n"
    )
    .as_bytes()
    .to_vec()
}

/// (a) An unaddressed item yields no grant; once addressed, two eligible residents, 50
/// concurrent dispatchers, repeated delivery fetches, a wrong identity and a second
/// candidate runtime still yield exactly one grant and one body exposure.
pub fn race() -> Scenario {
    guarded("a", "Race: an open/unaddressed item, then two eligible residents contending for one item", |s| {
        let letter = open_letter();
        let lsha = sha256_hex(&letter);
        let go = Arc::new(AtomicBool::new(false));
        let draft: Shared<Option<OpResult>> = shared();
        let addressed: Shared<Option<Result<OpResult, RoomError>>> = shared();
        let a = {
            let (go, draft, addressed, letter) = (go.clone(), draft.clone(), addressed.clone(), letter.clone());
            let mut sent = false;
            FnResident(move |t: &mut TurnCtx<'_>| -> RunState {
                match t.purpose {
                    Purpose::Compose => {
                        if !sent {
                            t.open_thread("race-1").expect("open thread");
                            *draft.lock().unwrap() = Some(t.send("race-1", None, &letter).expect("unaddressed send"));
                            sent = true;
                        }
                        if !go.load(Ordering::SeqCst) {
                            return RunState::Running; // the composing turn stays open while the harness probes
                        }
                        let item = match draft.lock().unwrap().clone() {
                            Some(OpResult::Accepted { display, .. }) => display,
                            other => panic!("unexpected draft result {other:?}"),
                        };
                        *addressed.lock().unwrap() = Some(t.address(&item, B));
                        t.end_compose().expect("end compose");
                        exited()
                    }
                    Purpose::Result => {
                        let body = t.body().unwrap_or_default();
                        t.note("READ_RESULT", t.relay_item, Some(&body), None);
                        t.ack_result().expect("ack result");
                        exited()
                    }
                    _ => exited(),
                }
            })
        };
        let mut h = Harness::new(
            "accept-a-race",
            vec![
                (A, Box::new(a)),
                (B, Box::new(TestResponder::new(WorkMode::Slow { ms: 3 * MINUTE }))),
                (C, Box::new(TestResponder::new(WorkMode::ReplyFile))),
            ],
            Faults::none(),
        );
        let tz = h.policy.tz();
        s.note(format!("roster: {A} (author), {B} and {C} (both enrolled, idle, routes READY); clock {}", fmt_time(h.clock.now_ms(), tz)));

        // ---- phase 1: the open (unaddressed) letter ----
        let ok = passes_until(&mut h, 500, |h| {
            draft.lock().unwrap().is_some()
                && h.count("SELECT count(*) FROM grants WHERE purpose = 'COMPOSE' AND resident_id != 'Mailbox-A' AND released_at IS NULL") == 0
        });
        s.check("phase 1 set-up: A submitted a letter with no recipient that names every resident; B's and C's composing turns ended", ok);
        let item = match draft.lock().unwrap().clone() {
            Some(OpResult::Accepted { display, .. }) => display,
            other => {
                s.check(format!("unaddressed letter accepted as a draft ({other:?})"), false);
                return;
            }
        };
        let (st, _, _) = h.state(&item);
        let recipient = q_opt_str(&h, "SELECT recipient FROM exchanges WHERE display = ?1", &item);
        s.check(format!("{item} is a private draft: state {st}, recipient {recipient:?}"), st == "NEEDS_ADDRESS" && recipient.is_none());
        s.check("no WORK turn exists for anyone", h.count("SELECT count(*) FROM turns WHERE purpose = 'WORK'") == 0);
        let (n, errs) = concurrent_dispatch(&h, 50);
        s.check(format!("50 concurrent dispatcher scans over the open letter: {n} grant(s), {} error(s)", errs.len()),
                n == 0 && errs.is_empty() && grants_for(&h, &item, None) == 0);
        h.pass();
        s.check(format!("neither B nor C was woken for it (wakes: B {}, C {}; each = its COMPOSE turn only)",
                        h.letta.wakes_for(B), h.letta.wakes_for(C)),
                h.letta.wakes_for(B) == 1 && h.letta.wakes_for(C) == 1);
        s.check("the open letter's body reached no resident's execution context",
                exposures(&h, B, &lsha) == 0 && exposures(&h, C, &lsha) == 0);

        // ---- phase 2: the author addresses it; contested grant ----
        go.store(true, Ordering::SeqCst);
        let ok = passes_until(&mut h, 500, |h| {
            h.state(&item).0 == "QUEUED" && h.count("SELECT count(*) FROM grants WHERE resident_id = 'Mailbox-A' AND released_at IS NULL") == 0
        });
        let addr = addressed.lock().unwrap().clone();
        s.check(format!("A addressed its own draft to {B} ({})", match &addr {
            Some(Ok(OpResult::Accepted { state, .. })) => state.clone(),
            other => format!("{other:?}"),
        }), ok && matches!(addr, Some(Ok(OpResult::Accepted { .. }))));
        let b_last = q_opt_i64(&h, "SELECT max(at) FROM starts WHERE resident = ?1", B).unwrap_or(h.clock.now_ms());
        let eligible = b_last + h.policy.min_start_interval_ms();
        s.note(format!("B's WORK turn becomes eligible at {} (minimum_start_interval_seconds after its COMPOSE start)", fmt_time(eligible, tz)));
        h.clock.set(eligible.max(h.clock.now_ms()));
        let (n, errs) = concurrent_dispatch(&h, 50);
        s.check(format!("50 concurrent dispatchers (separate SQLite connections, released by one barrier): {n} grant(s) in total, {} error(s)", errs.len()),
                n == 1 && errs.is_empty());
        let g: Option<(String, String, String, String)> = h
            .conn()
            .query_row(
                "SELECT g.id, g.display, g.entry_nonce, g.resident_id FROM grants g JOIN exchanges e ON e.id = g.exchange_id WHERE e.display = ?1",
                [&item],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .ok();
        let Some((gid, gdisp, nonce, gres)) = g else {
            s.check("a grant exists for the item", false);
            return;
        };
        s.check(format!("exactly one grant for {item} ({gdisp}), bound to {gres}"), grants_for(&h, &item, None) == 1 && gres == B);
        let action_id = q_opt_str(&h, "SELECT id FROM outbox WHERE grant_id = ?1 AND kind = 'DELIVER'", &gid).unwrap_or_default();
        s.check(format!("exactly one DELIVER outbox action for {gdisp} ({action_id})"),
                q_i64(&h, "SELECT count(*) FROM outbox WHERE grant_id = ?1 AND kind = 'DELIVER'", &gid) == 1);
        let b_cred = door(&h, B).credential().to_string();
        let c_cred = door(&h, C).credential().to_string();
        let mut seen = 0;
        for _ in 0..3 {
            if let Ok(OpResult::Actions { actions }) = h.relay.call(&b_cred, "", RoomOp::PullActions) {
                seen += actions.iter().filter(|a| a.grant_id == gid).count();
            }
        }
        s.check(format!("duplicate delivery attempts: the outbox re-published the same action on 3 repeated fetches ({seen}/3)"), seen == 3);

        let ok = passes_until(&mut h, 500, |h| {
            h.count(&format!("SELECT count(*) FROM grants WHERE id = '{gid}' AND received_at IS NOT NULL")) == 1
        });
        s.check("B's runtime was admitted and the installation of the letter was verified", ok);
        let b_rt = q_opt_str(&h, "SELECT runtime_id FROM grants WHERE id = ?1", &gid).unwrap_or_default();

        // contenders
        let r = h.relay.call(&c_cred, "contend-enter", RoomOp::Enter { grant_id: gid.clone(), nonce: nonce.clone(), runtime_id: "RT-Mailbox-C-contender".into() });
        s.check(format!("C redeems B's grant with B's (leaked) entry nonce → {:?}", code(&r)), code(&r) == Some(RejectCode::WrongIdentity));
        let r = h.relay.call(&c_cred, "contend-receipt", RoomOp::Receipt {
            grant_id: gid.clone(), runtime_id: b_rt.clone(), file_sha256: "x".into(), body_sha256: lsha.clone(), installation_ref: "contender".into() });
        s.check(format!("C claims a receipt for B's grant → {:?}", code(&r)), code(&r) == Some(RejectCode::WrongIdentity));
        let r = h.relay.call(&c_cred, "contend-finish", RoomOp::Tool {
            grant_id: gid.clone(), runtime_id: b_rt.clone(),
            call: ToolCall::Finish { outcome: FinishOutcome::Done, body: b"C answers B's letter".to_vec() } });
        s.check(format!("C submits a disposition on B's grant → {:?}", code(&r)), code(&r) == Some(RejectCode::WrongIdentity));
        let r = h.relay.call(&c_cred, "", RoomOp::Ready);
        s.check("C announces capacity: recorded as evidence only", matches!(r, Ok(OpResult::Recorded)));
        let c_pull = match h.relay.call(&c_cred, "", RoomOp::PullActions) {
            Ok(OpResult::Actions { actions }) => actions.iter().filter(|a| a.grant_id == gid).count(),
            _ => usize::MAX,
        };
        s.check(format!("C's authenticated fetch returns none of B's actions ({c_pull})"), c_pull == 0);
        let r = h.relay.call(&b_cred, "second-runtime-enter", RoomOp::Enter { grant_id: gid.clone(), nonce: nonce.clone(), runtime_id: "RT-Mailbox-B-second".into() });
        s.check(format!("a second candidate runtime at B redeems the same grant → {:?}", code(&r)), code(&r) == Some(RejectCode::NonceUsed));
        let rid = h.letta.inject_runtime(B, &action_id);
        h.pass();
        h.pass();
        let rstate = door(&h, B).journal.runtime(&rid).ok().flatten().map(|r| r.state);
        s.check(format!("a second runtime started by the wake service for the same action is refused by B's gate ({rid} → {rstate:?})"),
                rstate.as_deref() == Some("REFUSED"));
        let (e_res, e_ex) = backstop(&h, &gid);
        s.check(format!("database backstop: a second live grant for {B} violates one_live_grant_per_resident ({e_res})"),
                e_res.contains("grants.resident_id"));
        s.check(format!("database backstop: a live grant for {C} on the same item violates one_live_grant_per_exchange ({e_ex})"),
                e_ex.contains("grants.exchange_id"));

        // completion
        let r = h.run_until("race exchange", 2 * HOUR, |h| h.closed(&item));
        ran(s, "completion", r);
        let (st, oc, rd) = h.state(&item);
        s.check(format!("{item} closed with B's answer delivered to A ({st} / {} / {})", oc.as_deref().unwrap_or("—"), rd.as_deref().unwrap_or("—")),
                st == "CLOSED" && oc.as_deref() == Some("DONE") && rd.as_deref() == Some("RECEIVED"));
        s.check("exactly one WORK grant was ever issued for the item", grants_for(&h, &item, Some("WORK")) == 1);
        s.check("C's only grant was its own COMPOSE turn",
                q_i64(&h, "SELECT count(*) FROM grants WHERE resident_id = ?1", C) == 1
                    && q_i64(&h, "SELECT count(*) FROM grants WHERE resident_id = ?1 AND purpose = 'COMPOSE'", C) == 1);
        s.check(format!("one authorised body exposure: B's gate installed the letter {} time(s), C's {} time(s)",
                        exposures(&h, B, &lsha), exposures(&h, C, &lsha)),
                exposures(&h, B, &lsha) == 1 && exposures(&h, C, &lsha) == 0);
        let wakes = h.letta.wakes().iter().filter(|w| w.opaque_ref == action_id).count();
        s.check(format!("one wake for the delivery action despite the repeated fetches ({wakes})"), wakes == 1);
        let admitted = journal_count(&h, B, "SELECT count(*) FROM runtimes WHERE grant_id = ?1 AND state = 'REPORTED'", &gid);
        let refused = journal_count(&h, B, "SELECT count(*) FROM runtimes WHERE grant_id = ?1 AND state = 'REFUSED'", &gid);
        s.check(format!("one admitted runtime for the grant ({admitted}); the extra candidate refused ({refused})"), admitted == 1 && refused == 1);
        s.note(format!("grants:\n{}", grant_lines(&h)));
        s.note(format!("procedural rejections recorded by Relay:\n{}", rejection_lines(&h)));
    })
}

/// Try to insert a second live grant directly into the ledger (in a transaction that is
/// rolled back) to show the partial unique indexes of design §3.3 hold by themselves.
fn backstop(h: &Harness, gid: &str) -> (String, String) {
    let c = Connection::open(h.relay.path()).expect("ledger");
    c.busy_timeout(Duration::from_secs(10)).ok();
    let attempt = |resident_expr: &str, exchange_expr: &str| -> String {
        let tx = c.unchecked_transaction().expect("transaction");
        let sql = format!(
            "INSERT INTO grants(id, display, turn_id, exchange_id, resident_id, door, purpose, writer_generation, \
             entry_nonce, nonce_state, authority, material_file_sha256, material_body_sha256, granted_at) \
             SELECT 'gr_backstop', 'G-BACKSTOP', turn_id, {exchange_expr}, {resident_expr}, door, purpose, writer_generation, \
             'x', 'UNUSED', 'LIVE', material_file_sha256, material_body_sha256, granted_at FROM grants WHERE id = ?1"
        );
        let r = tx.execute(&sql, [gid]);
        drop(tx); // rolled back either way
        match r {
            Ok(n) => format!("inserted {n} row(s): exclusion NOT enforced"),
            Err(e) => e.to_string(),
        }
    };
    (attempt("resident_id", "NULL"), attempt("'Mailbox-C'", "exchange_id"))
}

// ---------------------------------------------------------------------------------------
// (b) stall
// ---------------------------------------------------------------------------------------

/// (b1) A resident that never answers while its gate stays healthy.
pub fn stall_hung() -> Scenario {
    guarded("b1", "Stall: a resident that never answers (gate healthy) is caught at the execution limit", |s| {
        let a = simple_a("stall-1", &[b"Mailbox-B, please confirm you received this.\n"]);
        let mut h = Harness::new("accept-b1-stall-hung", vec![(A, Box::new(a)), (B, Box::new(TestResponder::new(WorkMode::Hang)))], Faults::none());
        let tz = h.policy.tz();
        let r = h.run_until("hung resident", 6 * HOUR, |h| h.closed("R-0001"));
        ran(s, "R-0001 accounted for", r);
        type G = (String, i64, i64, Option<i64>, Option<i64>, Option<String>);
        let g: Option<G> = h
            .conn()
            .query_row(
                "SELECT display, entered_at, received_at, last_heartbeat_at, drained_at, release_reason FROM grants \
                 WHERE purpose = 'WORK' AND resident_id = 'Mailbox-B' ORDER BY granted_at LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .ok();
        let Some((gd, entered, received, last_hb, drained, reason)) = g else {
            s.check("B's WORK grant entered and received", false);
            return;
        };
        s.note(format!("{gd}: B entered {} and its letter was installed {}; the runtime then never answered",
                       fmt_time(entered, tz), fmt_time(received, tz)));
        let stalls = item_events(&h, "STALLED", "R-0001");
        s.check(format!("the deadline scanner raised STALLED for R-0001 exactly once ({})", stalls.len()), stalls.len() == 1);
        if let Some((at, v)) = stalls.first() {
            let want = entered + h.policy.max_execution_ms();
            s.note(format!("{} STALLED {} reason={} → TERMINATE published", fmt_time(*at, tz), v["grant"].as_str().unwrap_or(""),
                           v["reason"].as_str().unwrap_or("")));
            s.check(format!("reason EXECUTION_LIMIT at {} = entry + maximum_execution_minutes ({} min, manual clock)",
                            fmt_time(*at, tz), h.policy.delivery.maximum_execution_minutes),
                    v["reason"] == "EXECUTION_LIMIT" && *at == want);
            s.check("the gate's service heartbeats kept the silent runtime healthy up to the limit (no MISSING_HEARTBEAT)",
                    last_hb.unwrap_or(0) >= *at - h.policy.heartbeat_ms());
        }
        let term = h.text("SELECT state FROM outbox WHERE kind = 'TERMINATE'");
        s.check(format!("Relay sealed the grant and published a TERMINATE action; the gate acknowledged it ({term:?})"), term.as_deref() == Some("ACKED"));
        let inc: Option<(i64, Option<i64>, String)> = h
            .conn()
            .query_row("SELECT opened_at, closed_at, notes FROM incidents WHERE door = 'Mailbox-B' AND kind = 'STALLED'", [],
                       |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .ok();
        s.check(format!("a STALLED incident was opened on Mailbox-B's door and closed once the execution drained ({inc:?})"),
                matches!(inc, Some((_, Some(_), _))));
        s.check(format!("termination evidence drained and released the slot (drained {:?}, release {reason:?})", drained.map(|d| fmt_time(d, tz))),
                drained.is_some() && reason.as_deref() == Some("DRAINED"));
        let (st, oc, rd) = h.state("R-0001");
        let note = h.text("SELECT r.relay_note FROM returns r JOIN exchanges e ON e.id = r.source_exchange WHERE e.display = 'R-0001'");
        s.check(format!("the item was not lost: outcome {} with Relay's factual note ({note:?})", oc.as_deref().unwrap_or("—")),
                oc.as_deref() == Some("NO_DISPOSITION") && note.as_deref().map_or(false, |n| n.contains("without a reply")));
        s.check(format!("Mailbox-A received the account in a RESULT turn ({st} / {} / {})", oc.as_deref().unwrap_or("—"), rd.as_deref().unwrap_or("—")),
                st == "CLOSED" && rd.as_deref() == Some("RECEIVED") && grants_for(&h, "R-0001", Some("RESULT")) == 1);
        s.check("no blind re-execution: exactly one WORK grant", grants_for(&h, "R-0001", Some("WORK")) == 1);
        // With a healthy gate the stall resolves inside one pass, so the index (latest snapshot per
        // item) need not carry the transient condition; it must converge past the STALLED event.
        let stall_seq = h.conn().query_row(
            "SELECT max(v.seq) FROM events v JOIN exchanges e ON e.id = v.exchange_id WHERE v.kind = 'STALLED' AND e.display = 'R-0001'",
            [], |r| r.get::<_, Option<i64>>(0)).ok().flatten().unwrap_or(i64::MAX);
        let last = h.observer.entries.iter().filter(|e| e.item == "R-0001").last().cloned();
        s.check(format!("Michael's observer index converged past the STALLED event (entry v{:?} ≥ STALLED #{stall_seq}: {:?} / {:?})",
                        last.as_ref().map(|e| e.version), last.as_ref().map(|e| e.state.clone()), last.as_ref().and_then(|e| e.outcome.clone())),
                last.map_or(false, |e| e.state == "CLOSED" && e.outcome.as_deref() == Some("NO_DISPOSITION") && e.version >= stall_seq));
        s.check("the terminal account lists the STALLED transition and the incident", h.account().contains("STALLED"));
    })
}

/// (b2) The resident hangs and its gate falls silent too: heartbeat deadline, termination
/// cannot be confirmed, quarantine; queued work waits; recovery clears the fence.
pub fn stall_silent_gate() -> Scenario {
    guarded("b2", "Stall: resident and gate both fall silent — heartbeat deadline, unconfirmed termination, quarantine", |s| {
        let a = simple_a("stall-2", &[b"First letter: please answer.\n", b"Second letter, queued behind the first.\n"]);
        let b = {
            FnResident(move |t: &mut TurnCtx<'_>| -> RunState {
                match t.purpose {
                    Purpose::Work => {
                        if t.relay_item == Some("R-0001") {
                            return RunState::Running; // hangs forever on the first letter
                        }
                        let body = t.body().expect("letter");
                        t.note("READ_LETTER", t.relay_item, Some(&body), None);
                        t.write_reply(ReplyKind::Done, b"Answered after my door recovered.").expect("reply file");
                        exited()
                    }
                    Purpose::Compose => {
                        let _ = t.end_compose();
                        exited()
                    }
                    _ => exited(),
                }
            })
        };
        let mut h = Harness::new("accept-b2-stall-silent-gate", vec![(A, Box::new(a)), (B, Box::new(b))], Faults::none());
        let tz = h.policy.tz();
        let r = h.run_until("B admitted on R-0001", HOUR, |h| {
            h.count("SELECT count(*) FROM grants g JOIN exchanges e ON e.id = g.exchange_id WHERE e.display = 'R-0001' AND g.received_at IS NOT NULL") == 1
        });
        ran(s, "B admitted", r);
        h.door(B).paused = true;
        s.note(format!("{}: Mailbox-B's runtime hangs and its gate falls silent (door paused: no heartbeats, no termination evidence)",
                       fmt_time(h.clock.now_ms(), tz)));
        let r = h.run_until("R-0001 accounted for", 3 * HOUR, |h| h.state("R-0001").0 == "CLOSED");
        ran(s, "R-0001 accounted for", r);
        let last_hb = h.conn().query_row(
            "SELECT last_heartbeat_at FROM grants g JOIN exchanges e ON e.id = g.exchange_id WHERE e.display = 'R-0001'", [],
            |r| r.get::<_, Option<i64>>(0)).ok().flatten().unwrap_or(0);
        let stalls = item_events(&h, "STALLED", "R-0001");
        let stall_at = stalls.first().map(|x| x.0).unwrap_or(0);
        s.check(format!("STALLED reason MISSING_HEARTBEAT at {} = last heartbeat {} + missing_heartbeat_minutes ({})",
                        fmt_time(stall_at, tz), fmt_time(last_hb, tz), h.policy.delivery.missing_heartbeat_minutes),
                stalls.len() == 1 && stalls[0].1["reason"] == "MISSING_HEARTBEAT" && stall_at == last_hb + h.policy.missing_heartbeat_ms());
        let q = events_at(&h, "QUARANTINED");
        let q_at = q.first().map(|x| x.0).unwrap_or(0);
        s.check(format!("termination unconfirmed: QUARANTINED at {} = stall + termination_grace_minutes ({})",
                        fmt_time(q_at, tz), h.policy.delivery.termination_grace_minutes),
                q.len() == 1 && q_at == stall_at + h.policy.termination_grace_ms());
        s.check("an execution fence now excludes Mailbox-B's door",
                q_i64(&h, "SELECT count(*) FROM execution_fences WHERE resident = ?1", B) == 1);
        let (st, oc, rd) = h.state("R-0001");
        s.check(format!("R-0001 not lost: outcome INTERRUPTED returned to Mailbox-A ({st} / {} / {})", oc.as_deref().unwrap_or("—"), rd.as_deref().unwrap_or("—")),
                st == "CLOSED" && oc.as_deref() == Some("INTERRUPTED") && rd.as_deref() == Some("RECEIVED"));
        let saw = |item: &str, cond: &str| h.observer.entries.iter().any(|e| e.item == item && e.condition.as_deref() == Some(cond));
        s.check("while the stall lasted, Michael's observer index showed R-0001 with condition STALLED", saw("R-0001", "STALLED"));
        let (st2, _, _) = h.state("R-0002");
        let tcond = turn_condition(&h, "R-0002");
        s.check(format!("R-0002 stays accounted for behind the fence: exchange {st2}, its WORK turn condition {tcond:?} (§3.2: a condition on the turn), {} grant(s)",
                        grants_for(&h, "R-0002", None)),
                st2 == "QUEUED" && tcond.as_deref() == Some("QUARANTINED") && grants_for(&h, "R-0002", None) == 0);

        for _ in 0..12 {
            h.clock.advance(5 * MINUTE);
            for _ in 0..3 {
                h.pass();
            }
        }
        s.note(format!("{}: one further hour passes with the door still silent", fmt_time(h.clock.now_ms(), tz)));
        s.check("time alone never clears the fence: R-0002 still QUEUED / QUARANTINED, no grant, fence present",
                h.state("R-0002").0 == "QUEUED" && turn_condition(&h, "R-0002").as_deref() == Some("QUARANTINED")
                    && grants_for(&h, "R-0002", None) == 0
                    && q_i64(&h, "SELECT count(*) FROM execution_fences WHERE resident = ?1", B) == 1);
        let incidents: Vec<String> = {
            let mut st = h.conn().prepare("SELECT kind FROM incidents WHERE door = 'Mailbox-B' AND closed_at IS NULL ORDER BY opened_at").unwrap();
            st.query_map([], |r| r.get::<_, String>(0)).unwrap().flatten().collect()
        };
        s.check(format!("the obstruction is surfaced as open incidents on Mailbox-B's door: {incidents:?}"),
                incidents.iter().any(|k| k == "QUARANTINED") && incidents.iter().any(|k| k == "QUEUE_DELAY"));

        h.door(B).paused = false;
        s.note(format!("{}: Mailbox-B's gate returns and processes the pending TERMINATE action", fmt_time(h.clock.now_ms(), tz)));
        let r = h.run_until("R-0002 after recovery", 3 * HOUR, |h| h.closed("R-0002"));
        ran(s, "R-0002 after recovery", r);
        s.check("late termination evidence cleared the fence (FENCE_CLEARED)", events_at(&h, "FENCE_CLEARED").len() == 1);
        s.check("the QUARANTINED incident closed",
                q_i64(&h, "SELECT count(*) FROM incidents WHERE door = ?1 AND kind = 'QUARANTINED' AND closed_at IS NOT NULL", B) == 1);
        let (st2, oc2, rd2) = h.state("R-0002");
        s.check(format!("R-0002 then completed ({st2} / {} / {})", oc2.as_deref().unwrap_or("—"), rd2.as_deref().unwrap_or("—")),
                st2 == "CLOSED" && oc2.as_deref() == Some("DONE") && rd2.as_deref() == Some("RECEIVED"));
        s.check("one WORK grant per item; the interrupted execution was never repeated",
                grants_for(&h, "R-0001", Some("WORK")) == 1 && grants_for(&h, "R-0002", Some("WORK")) == 1
                    && h.state("R-0001").1.as_deref() == Some("INTERRUPTED"));
        s.note(format!("grants:\n{}", grant_lines(&h)));
    })
}

/// (b3) The wake is accepted but no runtime ever enters.
pub fn stall_no_entry() -> Scenario {
    guarded("b3", "Stall: the wake is accepted but the runtime never enters — three presentations, then UNDELIVERABLE", |s| {
        let letter = b"Mailbox-B, this letter's wake will be swallowed.\n".to_vec();
        let a = simple_a("stall-3", &[&letter]);
        let mut h = Harness::new("accept-b3-stall-no-entry", vec![(A, Box::new(a)), (B, Box::new(TestResponder::new(WorkMode::ReplyFile)))], Faults::none());
        let tz = h.policy.tz();
        let r = h.run_until("B's composing turn", HOUR, |h| {
            h.count("SELECT count(*) FROM grants WHERE resident_id = 'Mailbox-B' AND purpose = 'COMPOSE' AND released_at IS NOT NULL") == 1
        });
        ran(s, "B's composing turn ended", r);
        h.letta.set_mode(B, WakeMode::Swallow);
        s.note(format!("{}: the household-letta test double now accepts B's wakes but holds the invocations back", fmt_time(h.clock.now_ms(), tz)));
        let r = h.run_until("R-0001 accounted for", 3 * HOUR, |h| h.closed("R-0001"));
        ran(s, "R-0001 accounted for", r);
        type G = (String, String, String, i64, Option<i64>, Option<String>, String);
        let gs: Vec<G> = {
            let mut st = h.conn().prepare(
                "SELECT g.id, g.display, g.entry_nonce, g.granted_at, g.presented_at, g.release_reason, g.nonce_state \
                 FROM grants g JOIN exchanges e ON e.id = g.exchange_id WHERE e.display = 'R-0001' AND g.purpose = 'WORK' ORDER BY g.granted_at").unwrap();
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))).unwrap().flatten().collect()
        };
        let stalls = item_events(&h, "STALLED", "R-0001");
        for (i, g) in gs.iter().enumerate() {
            s.note(format!("presentation {}: {} granted {} → {}{}", i + 1, g.1, fmt_time(g.3, tz),
                           stalls.get(i).map(|x| format!("STALLED {} at {}", x.1["reason"].as_str().unwrap_or(""), fmt_time(x.0, tz))).unwrap_or_default(),
                           format!("; nonce {}", g.6)));
        }
        let max = h.policy.delivery.maximum_presentations_per_turn as usize;
        s.check(format!("{} presentations (maximum_presentations_per_turn = {max}), each released ENTRY_DEADLINE with its nonce revoked", gs.len()),
                gs.len() == max && gs.iter().all(|g| g.5.as_deref() == Some("ENTRY_DEADLINE") && g.6 == "REVOKED"));
        s.check(format!("each STALLED (ENTRY_DEADLINE) fired entry_deadline_minutes ({}) after its presentation", h.policy.delivery.entry_deadline_minutes),
                stalls.len() == max
                    && stalls.iter().zip(&gs).all(|(st, g)| st.1["reason"] == "ENTRY_DEADLINE" && Some(st.0 - h.policy.entry_deadline_ms()) == g.4));
        let d = &h.policy.delivery.retry_delays_minutes;
        s.check(format!("re-presentations follow retry_delays_minutes {d:?}"),
                gs.len() == 3 && stalls.len() == 3
                    && gs[1].3 == stalls[0].0 + h.policy.retry_delay_ms(1)
                    && gs[2].3 == stalls[1].0 + h.policy.retry_delay_ms(2));
        let (st, oc, rd) = h.state("R-0001");
        s.check(format!("not silently dropped: outcome UNDELIVERABLE returned to Mailbox-A ({st} / {} / {})", oc.as_deref().unwrap_or("—"), rd.as_deref().unwrap_or("—")),
                st == "CLOSED" && oc.as_deref() == Some("UNDELIVERABLE") && rd.as_deref() == Some("RECEIVED"));
        s.check("a DELIVERY_STALLED incident was opened on Mailbox-B's door",
                q_i64(&h, "SELECT count(*) FROM incidents WHERE door = ?1 AND kind = 'DELIVERY_STALLED'", B) == 1);
        let held = h.letta.release_held(B);
        for _ in 0..6 {
            h.pass();
        }
        let refused: i64 = gs.iter().map(|g| journal_count(&h, B, "SELECT count(*) FROM runtimes WHERE grant_id = ?1 AND state = 'REFUSED'", &g.0)).sum();
        let admitted: i64 = gs.iter().map(|g| journal_count(&h, B, "SELECT count(*) FROM runtimes WHERE grant_id = ?1 AND state != 'REFUSED'", &g.0)).sum();
        s.check(format!("the {held} delayed invocations, released late, were all refused at the gate ({refused} refused, {admitted} admitted)"),
                held == 3 && refused == 3 && admitted == 0);
        let b_cred = door(&h, B).credential().to_string();
        let r = h.relay.call(&b_cred, "late-enter", RoomOp::Enter { grant_id: gs[0].0.clone(), nonce: gs[0].2.clone(), runtime_id: "RT-Mailbox-B-late".into() });
        s.check(format!("a delayed invocation presenting the first grant's nonce directly to the room → {:?}", code(&r)),
                code(&r) == Some(RejectCode::NonceRevoked));
        s.check("the letter never reached B's execution context and no entry was ever recorded",
                exposures(&h, B, &sha256_hex(&letter)) == 0 && h.count("SELECT count(*) FROM events WHERE kind = 'ENTERED' AND actor = 'Mailbox-B' AND exchange_id IS NOT NULL") == 0);
    })
}

// ---------------------------------------------------------------------------------------
// (c) duplicate submission
// ---------------------------------------------------------------------------------------

pub const DUP_MESSAGE_ID: &str = "adapter-msg-0001";

/// (c) The same message (operation) ID submitted 100 times, then with changed content, then
/// again after the exchange has closed; the same for B's disposition.
pub fn duplicate() -> Scenario {
    guarded("c", "Duplicate submission: one message ID submitted repeatedly yields one exchange and one delivery", |s| {
        let letter = proving_letter();
        let lsha = sha256_hex(&letter);
        let send_call = ToolCall::Send { thread: "dup-1".into(), to: Some(B.into()), body: letter.clone() };
        let results: Shared<Vec<Result<OpResult, RoomError>>> = shared();
        let conflict: Shared<Option<Result<OpResult, RoomError>>> = shared();
        let b_results: Shared<Vec<Result<OpResult, RoomError>>> = shared();
        let a = {
            let (results, conflict, call) = (results.clone(), conflict.clone(), send_call.clone());
            FnResident(move |t: &mut TurnCtx<'_>| -> RunState {
                match t.purpose {
                    Purpose::Compose => {
                        t.open_thread("dup-1").expect("open");
                        for _ in 0..100 {
                            let r = t.raw_tool(DUP_MESSAGE_ID, call.clone());
                            results.lock().unwrap().push(r);
                        }
                        let changed = ToolCall::Send { thread: "dup-1".into(), to: Some(B.into()), body: b"same message ID, different words".to_vec() };
                        *conflict.lock().unwrap() = Some(t.raw_tool(DUP_MESSAGE_ID, changed));
                        t.end_compose().expect("end compose");
                        exited()
                    }
                    Purpose::Result => {
                        let body = t.body().unwrap_or_default();
                        t.note("READ_RESULT", t.relay_item, Some(&body), None);
                        t.ack_result().expect("ack");
                        exited()
                    }
                    _ => exited(),
                }
            })
        };
        let b = {
            let b_results = b_results.clone();
            FnResident(move |t: &mut TurnCtx<'_>| -> RunState {
                match t.purpose {
                    Purpose::Work => {
                        let body = t.body().expect("letter");
                        t.note("READ_LETTER", t.relay_item, Some(&body), None);
                        let reply = deterministic_reply(B, t.relay_item.unwrap_or("?"), &body);
                        let r1 = t.finish(FinishOutcome::Done, &reply);
                        let r2 = t.finish(FinishOutcome::Done, &reply); // the model repeats the call after "losing" the response
                        let slot = format!("disposition:{}", t.grant_id);
                        let r3 = t.raw_tool(&slot, ToolCall::Finish { outcome: FinishOutcome::Done, body: b"a different answer".to_vec() });
                        b_results.lock().unwrap().extend([r1, r2, r3]);
                        exited()
                    }
                    Purpose::Compose => {
                        let _ = t.end_compose();
                        exited()
                    }
                    _ => exited(),
                }
            })
        };
        let mut h = Harness::new("accept-c-duplicate", vec![(A, Box::new(a)), (B, Box::new(b))], Faults::none());
        let r = h.run_until("duplicate submission", 2 * HOUR, |h| h.closed("R-0001"));
        ran(s, "R-0001 completed", r);

        let res = results.lock().unwrap().clone();
        let first = res.first().cloned();
        let identical = res.iter().filter(|r| Some(*r) == first.as_ref()).count();
        s.note(format!("first result: {first:?}"));
        s.check(format!("100 submissions under message ID {DUP_MESSAGE_ID}: {identical}/100 returned the identical recorded result"),
                res.len() == 100 && identical == 100 && matches!(first, Some(Ok(OpResult::Accepted { .. }))));
        let conf = conflict.lock().unwrap().clone();
        let conf_detail = match &conf { Some(Err(RoomError::Rejected(r))) => r.detail.clone(), other => format!("{other:?}") };
        s.check(format!("changed content under the same message ID → CONFLICT naming the accepted result ({})", conf_detail.chars().take(170).collect::<String>()),
                code(conf.as_ref().unwrap_or(&Ok(OpResult::Recorded))) == Some(RejectCode::Conflict) && conf_detail.contains("R-0001"));
        s.check("one command row for the message ID",
                q_i64(&h, "SELECT count(*) FROM commands WHERE actor = 'Mailbox-A' AND op_id = ?1", DUP_MESSAGE_ID) == 1);
        s.check(format!("one ledger exchange ({}) and one ACCEPTED event ({})", h.count("SELECT count(*) FROM exchanges"),
                        h.count("SELECT count(*) FROM events WHERE kind = 'ACCEPTED'")),
                h.count("SELECT count(*) FROM exchanges") == 1 && h.count("SELECT count(*) FROM events WHERE kind = 'ACCEPTED'") == 1);
        let work_action = h.text("SELECT o.id FROM outbox o JOIN grants g ON g.id = o.grant_id WHERE g.purpose = 'WORK' AND o.kind = 'DELIVER'").unwrap_or_default();
        let wakes = h.letta.wakes().iter().filter(|w| w.opaque_ref == work_action).count();
        let reads = h.door(B).log.entries().iter().filter(|e| e.what == "READ_LETTER").count();
        s.check(format!("one delivery: {} WORK turn, {} WORK grant, {} DELIVER action, {wakes} wake, {} body exposure at B, B read it {reads} time(s)",
                        h.count("SELECT count(*) FROM turns WHERE purpose = 'WORK'"), grants_for(&h, "R-0001", Some("WORK")),
                        h.count("SELECT count(*) FROM outbox o JOIN grants g ON g.id = o.grant_id WHERE g.purpose = 'WORK' AND o.kind = 'DELIVER'"),
                        exposures(&h, B, &lsha)),
                h.count("SELECT count(*) FROM turns WHERE purpose = 'WORK'") == 1 && grants_for(&h, "R-0001", Some("WORK")) == 1
                    && wakes == 1 && exposures(&h, B, &lsha) == 1 && reads == 1);
        let br = b_results.lock().unwrap().clone();
        s.check("B's repeated finish (same disposition slot) recovered the identical disposition",
                br.len() == 3 && br[0].is_ok() && br[0] == br[1]);
        s.check(format!("B's changed finish under the same slot → {:?}", br.get(2).and_then(code)), br.get(2).and_then(code) == Some(RejectCode::Conflict));
        s.check("one disposition, one return, one RESULT grant to A; A read the answer once",
                h.count("SELECT count(*) FROM dispositions d JOIN grants g ON g.id = d.grant_id WHERE g.purpose = 'WORK'") == 1
                    && h.count("SELECT count(*) FROM returns") == 1 && grants_for(&h, "R-0001", Some("RESULT")) == 1
                    && h.door(A).log.entries().iter().filter(|e| e.what == "READ_RESULT").count() == 1);
        let (st, oc, rd) = h.state("R-0001");
        s.check(format!("R-0001 {st} / {} / {}", oc.as_deref().unwrap_or("—"), rd.as_deref().unwrap_or("—")),
                st == "CLOSED" && oc.as_deref() == Some("DONE") && rd.as_deref() == Some("RECEIVED"));

        // The adapter retries the same message ID long after the exchange closed.
        let (cg, crt): (String, String) = h
            .conn()
            .query_row("SELECT id, runtime_id FROM grants WHERE purpose = 'COMPOSE' AND resident_id = 'Mailbox-A'", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .expect("A's compose grant");
        let a_cred = door(&h, A).credential().to_string();
        h.clock.advance(6 * HOUR);
        let late = h.relay.call(&a_cred, DUP_MESSAGE_ID, RoomOp::Tool { grant_id: cg, runtime_id: crt, call: send_call });
        for _ in 0..5 {
            h.pass();
        }
        s.check("the same message ID resubmitted 6 h after closure recovers the original result and creates nothing",
                Some(&late) == first.as_ref() && h.count("SELECT count(*) FROM exchanges") == 1
                    && h.count("SELECT count(*) FROM grants WHERE purpose = 'WORK'") == 1 && h.letta.wakes_for(B) == 2);
    })
}

// ---------------------------------------------------------------------------------------
// (d) crash / restart
// ---------------------------------------------------------------------------------------

/// Crash points exercised in the multi-process run (keys discovered from the call sites in
/// `relay-core/src/relay.rs`: `grant_commit[:PURPOSE[:resident]]`, `op_commit:<kind>[:actor]`,
/// `op_precommit:<kind>[:actor]`).
pub const CRASH_POINTS: &[(&str, &str)] = &[
    ("grant_commit:WORK", "B's WORK grant + outbox action committed; no door has seen it"),
    ("op_commit:tool:send:Mailbox-A", "A's letter accepted; A's adapter never got the acknowledgement"),
    ("op_commit:ack_action:Mailbox-B", "B's gate reported staging + wake; the acknowledgement was lost"),
    ("op_commit:enter:Mailbox-B", "B's runtime admitted (nonce redeemed); the admission ack was lost"),
    ("op_commit:receipt:Mailbox-B", "verified installation of the letter in B's context; ack lost"),
    ("op_precommit:terminated:Mailbox-B", "inside the transaction recording B's termination + answer (rolled back)"),
    ("op_commit:terminated:Mailbox-B", "B's answer, drain and the queued RESULT committed; ack lost"),
    ("grant_commit:RESULT", "A's RESULT grant committed"),
    ("op_commit:receipt:Mailbox-A", "A's verified receipt of the answer committed; ack lost"),
];

fn sanitize(p: &str) -> String {
    p.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

/// (d1) Real process death of the dispatcher at each crash point (and an external SIGKILL
/// while B executes), restart, and the exchange completes with no duplicate delivery.
pub fn crash_multiprocess(exe: &Path, base: &Path) -> Vec<Scenario> {
    let _ = std::fs::create_dir_all(base);
    let mut runs: Vec<(String, MpOptions, String)> = CRASH_POINTS
        .iter()
        .enumerate()
        .map(|(i, (p, why))| {
            (format!("d1.{}", i + 1), MpOptions {
                dir: base.join(format!("d1-{:02}-{}", i + 1, sanitize(p))),
                exe: exe.to_path_buf(),
                b_mode: "reply-file".into(),
                crash_at: Some(p.to_string()),
                kill_when: None,
                timeout: Duration::from_secs(90),
            }, format!("abort() at {p} — {why}"))
        })
        .collect();
    runs.push((format!("d1.{}", CRASH_POINTS.len() + 1), MpOptions {
        dir: base.join(format!("d1-{:02}-sigkill-b-received", CRASH_POINTS.len() + 1)),
        exe: exe.to_path_buf(),
        b_mode: "slow".into(),
        crash_at: None,
        kill_when: Some("b-received".into()),
        timeout: Duration::from_secs(90),
    }, "SIGKILL from the orchestrator while B's runtime is mid-execution (letter received, 3-minute slow work)".into()));

    runs.into_iter()
        .map(|(id, opts, what)| {
            guarded(&id, &format!("Crash/restart (multi-process): {what}"), |s| {
                let out = match multiproc::run(&opts) {
                    Ok(o) => o,
                    Err(e) => {
                        s.check(format!("run completed: {e}"), false);
                        return;
                    }
                };
                s.check("the run completed after the restart", true);
                let expect = if opts.kill_when.is_some() { "SIGKILL" } else { "SIGABRT" };
                s.check(format!("the dispatcher process died ({}) and was restarted: {} start(s)",
                                out.interruptions.join("; "), out.relay_starts),
                        out.relay_starts == 2 && out.interruptions.len() == 1 && out.interruptions[0].contains(expect));
                let log = std::fs::read_to_string(opts.dir.join("logs/relay-1.log")).unwrap_or_default();
                if let Some(l) = log.lines().find(|l| l.contains("injected crash")) {
                    s.note(format!("relay-1.log: {l}"));
                }
                if let Ok(c) = Connection::open_with_flags(opts.dir.join("ledger.sqlite"), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) {
                    let n = |sql: &str| -> i64 { c.query_row(sql, [], |r| r.get(0)).unwrap_or(-1) };
                    let dup = n("SELECT count(*) FROM (SELECT grant_id, kind FROM events WHERE kind IN \
                                 ('GRANTED','FILE_STAGED','WAKE_SUBMITTED','ENTERED','RECEIVED','DISPOSITION','DRAINED','RELEASED') \
                                 GROUP BY grant_id, kind HAVING count(*) > 1)");
                    s.check(format!("every lifecycle event (GRANTED … RELEASED) recorded at most once per grant ({dup} duplicates)"), dup == 0);
                    s.note(format!("RELAY_STARTED events: {} (run-dir set-up + 2 dispatcher processes); commands {}; grants {}",
                                   n("SELECT count(*) FROM events WHERE kind = 'RELAY_STARTED'"),
                                   n("SELECT count(*) FROM commands"), n("SELECT count(*) FROM grants")));
                }
                for (name, ok) in &out.report.checks {
                    s.check(format!("proving exchange: {name}"), *ok);
                }
                s.note(format!("run directory: {}", opts.dir.display()));
            })
        })
        .collect()
}

/// (d2) In-process sweep: discover every crash point the proving exchange reaches, then crash
/// the dispatcher at each one in turn (poison mode: the instance is discarded and the ledger
/// reopened while doors and runtimes keep running).
pub fn crash_inproc_sweep() -> Scenario {
    guarded("d2", "Crash/restart (in-process sweep): every crash point the proving exchange reaches", |s| {
        let mut h = Harness::new("accept-d2-discover", vec![(A, Box::new(proving_a())), (B, Box::new(b_responder("reply-file")))], Faults::none());
        let r = h.run_until("discovery run", HOUR, |h| h.closed("R-0001"));
        ran(s, "discovery run", r);
        let mut keys: Vec<String> = Vec::new();
        {
            let mut st = h.conn().prepare("SELECT DISTINCT purpose, resident_id FROM grants ORDER BY purpose, resident_id").unwrap();
            for (p, r) in st.query_map([], |x| Ok((x.get::<_, String>(0)?, x.get::<_, String>(1)?))).unwrap().flatten() {
                keys.push(format!("grant_commit:{p}:{r}"));
            }
            let mut st = h.conn().prepare("SELECT DISTINCT kind, actor FROM commands ORDER BY kind, actor").unwrap();
            for (k, a) in st.query_map([], |x| Ok((x.get::<_, String>(0)?, x.get::<_, String>(1)?))).unwrap().flatten() {
                keys.push(format!("op_precommit:{k}:{a}"));
                keys.push(format!("op_commit:{k}:{a}"));
            }
        }
        s.note(format!("{} crash points discovered from the grants and command kinds of a clean run", keys.len()));
        for (i, key) in keys.iter().enumerate() {
            let mut h = Harness::new(&format!("accept-d2-{i:02}"), vec![(A, Box::new(proving_a())), (B, Box::new(b_responder("reply-file")))],
                                     Faults::poison(&[key.as_str()]));
            let r = h.run_until(key, 2 * HOUR, |h| h.closed("R-0001"));
            let rep = h.report("R-0001");
            let n_ok = rep.checks.iter().filter(|c| c.1).count();
            // Only `key` is configured, so any injected crash is at `key`. A crash inside a door's
            // room call is recorded by the harness as "crash during a room call".
            s.check(format!("{key:<42} crash fired {}×, ledger reopened, exchange completed: {n_ok}/{} proving checks{}",
                            h.restarts.len(), rep.checks.len(),
                            if rep.failures().is_empty() { String::new() } else { format!(" (failed: {:?})", rep.failures()) }),
                    r.is_ok() && h.restarts.len() == 1 && rep.passed());
        }
    })
}

// ---------------------------------------------------------------------------------------
// (e) loop guards
// ---------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Attempt {
    pub resident: String,
    pub purpose: Purpose,
    pub op: String,
    pub code: Option<RejectCode>,
    pub detail: String,
}

/// A resident that answers everything by trying to start the next hop back to the other
/// resident, through every channel its turn might offer.
struct PingPong {
    me: &'static str,
    other: &'static str,
    attempts: Shared<Vec<Attempt>>,
    letters_per_window: usize,
}

impl PingPong {
    fn rec(&self, t: &TurnCtx<'_>, op: &str, r: Result<OpResult, RoomError>) -> bool {
        let (code, detail) = match &r {
            Ok(x) => (None, format!("{x:?}")),
            Err(RoomError::Rejected(j)) => (Some(j.code), j.detail.clone()),
            Err(e) => panic!("room unavailable in an in-process fixture: {e:?}"),
        };
        self.attempts.lock().unwrap().push(Attempt { resident: self.me.into(), purpose: t.purpose, op: op.into(), code, detail });
        r.is_ok()
    }
    fn thread(&self) -> String {
        format!("ping-pong-{}", self.me.to_lowercase())
    }
}

impl Resident for PingPong {
    fn poll(&mut self, t: &mut TurnCtx<'_>) -> RunState {
        let other = self.other;
        match t.purpose {
            Purpose::Compose => {
                let th = self.thread();
                let r = t.open_thread(&th);
                self.rec(t, "open", r);
                for i in 1..=self.letters_per_window {
                    let body = format!("{} to {other}: letter {i} of composing turn {}. Reply to me and I will reply to you.\n", self.me, t.grant_display);
                    let r = t.send(&th, Some(other), body.as_bytes());
                    self.rec(t, "send", r);
                }
                let r = t.end_compose();
                self.rec(t, "end_compose", r);
            }
            Purpose::Work => {
                let _ = t.body().expect("letter");
                let r = t.consult(other, format!("{} replies to {other} with a new request.", self.me).as_bytes());
                self.rec(t, "consult", r);
                let r = t.ask(b"Which of your letters should I answer first?");
                if !self.rec(t, "ask", r) {
                    let r = t.finish(FinishOutcome::Done, b"pong");
                    self.rec(t, "finish", r);
                }
            }
            Purpose::Clarification => {
                let _ = t.body();
                let r = t.consult(other, b"I answer your question with a request of my own.");
                self.rec(t, "consult", r);
                let r = t.ask(b"And a question back to you.");
                self.rec(t, "ask", r);
                let r = t.answer(b"The first one. Now write back to me!");
                self.rec(t, "answer", r);
            }
            Purpose::Resume => {
                let _ = t.body();
                let r = t.ask(b"One more question before I answer?");
                self.rec(t, "ask", r);
                let r = t.consult(other, b"My reply, as a new request to you.");
                self.rec(t, "consult", r);
                let r = t.finish(FinishOutcome::Done, format!("{}'s answer: pong. Your turn!", self.me).as_bytes());
                self.rec(t, "finish", r);
                let r = t.raw_tool(&format!("after-finish:{}", t.grant_id),
                                   ToolCall::Consult { to: other.into(), body: b"and one more request after finishing".to_vec() });
                self.rec(t, "consult after finish", r);
            }
            Purpose::Result => {
                let _ = t.body();
                let th = self.thread();
                let r = t.send(&th, Some(other), b"Thanks for your answer! Here is my reply.");
                self.rec(t, "send", r);
                let r = t.consult(other, b"My reply, as a consultation.");
                self.rec(t, "consult", r);
                let r = t.ack_result();
                self.rec(t, "ack_result", r);
                let r = t.raw_tool(&format!("after-ack:{}", t.grant_id),
                                   ToolCall::Send { thread: th, to: Some(other.into()), body: b"a reply after acknowledging".to_vec() });
                self.rec(t, "send after ack", r);
            }
            Purpose::Intro | Purpose::Check | Purpose::Probe => {}
        }
        RunState::Exited { final_text: None }
    }
}

/// (e1) Two residents whose replies would chain indefinitely.
pub fn loop_ping_pong() -> Scenario {
    guarded("e1", "Loop guard: two residents that always reply to each other are cut at every hop", |s| {
        let attempts: Shared<Vec<Attempt>> = shared();
        let per_window = 4;
        let mk = |me, other| PingPong { me, other, attempts: attempts.clone(), letters_per_window: per_window };
        let mut h = Harness::new("accept-e1-ping-pong", vec![(A, Box::new(mk(A, B))), (B, Box::new(mk(B, A)))], Faults::none());
        let p = h.policy.clone();
        let tz = p.tz();
        s.check("the fixture runs under the charter's own limits (charter/policy.yaml)",
                p.work == Policy::test_charter().work && p.autonomous_turns == Policy::test_charter().autonomous_turns);
        let roots_expected = 2 * 2 * p.autonomous_turns.maximum_submissions_per_window as i64; // 2 residents × 2 windows
        let r = h.run_until("ping-pong day", 24 * HOUR, |h| {
            h.count("SELECT count(*) FROM exchanges WHERE kind = 'REQUEST'") == roots_expected
                && h.count("SELECT count(*) FROM exchanges WHERE state != 'CLOSED'") == 0
                && h.count("SELECT count(*) FROM grants WHERE released_at IS NULL") == 0
        });
        ran(s, "both composing windows of the day processed to quiescence", r);
        let att = attempts.lock().unwrap().clone();
        let count = |purpose: Option<Purpose>, op: &str, c: Option<RejectCode>| {
            att.iter().filter(|a| purpose.map_or(true, |p| a.purpose == p) && a.op == op && a.code == c).count()
        };
        let n_roots = h.count("SELECT count(*) FROM exchanges WHERE kind = 'REQUEST'");
        let n_clar = h.count("SELECT count(*) FROM exchanges WHERE kind = 'CLARIFICATION'");
        s.note(format!("{} room operations attempted by the two residents; {} rejected", att.len(), att.iter().filter(|a| a.code.is_some()).count()));
        s.note(format!("{n_roots} roots ({} by A, {} by B), {n_clar} clarifications, {} grants in total; quiescent at {}",
                       q_i64(&h, "SELECT count(*) FROM exchanges WHERE kind = 'REQUEST' AND author = ?1", A),
                       q_i64(&h, "SELECT count(*) FROM exchanges WHERE kind = 'REQUEST' AND author = ?1", B),
                       h.count("SELECT count(*) FROM grants"), fmt_time(h.clock.now_ms(), tz)));

        // hop 1 → hop 2: the recipient replies with a request back to the author
        let ancestry = count(None, "consult", Some(RejectCode::AncestryCycle));
        s.check(format!("every reply-as-request back to the author was cut: AncestryCycle {ancestry}× (WORK {} + RESUME {})",
                        count(Some(Purpose::Work), "consult", Some(RejectCode::AncestryCycle)),
                        count(Some(Purpose::Resume), "consult", Some(RejectCode::AncestryCycle))),
                ancestry as i64 == 2 * n_roots && count(None, "consult", None) == 0);
        s.check(format!("no child request was ever created: max request depth {}, children {}",
                        h.count("SELECT max(depth) FROM exchanges WHERE kind = 'REQUEST'"),
                        h.count("SELECT count(*) FROM exchanges WHERE kind = 'REQUEST' AND parent_id IS NOT NULL")),
                h.count("SELECT max(depth) FROM exchanges WHERE kind = 'REQUEST'") == 1
                    && h.count("SELECT count(*) FROM exchanges WHERE kind = 'REQUEST' AND parent_id IS NOT NULL") == 0);
        // the bounded reverse path
        s.check(format!("the clarification path was used once per root ({n_clar}) and the second ask cut: ClarificationLimit {}×",
                        count(Some(Purpose::Resume), "ask", Some(RejectCode::ClarificationLimit))),
                n_clar == n_roots && count(Some(Purpose::Resume), "ask", Some(RejectCode::ClarificationLimit)) as i64 == n_roots);
        s.check(format!("a CLARIFICATION turn could not delegate or ask back: NotPermittedForPurpose {}×",
                        count(Some(Purpose::Clarification), "consult", Some(RejectCode::NotPermittedForPurpose))
                            + count(Some(Purpose::Clarification), "ask", Some(RejectCode::NotPermittedForPurpose))),
                (count(Some(Purpose::Clarification), "consult", Some(RejectCode::NotPermittedForPurpose))
                    + count(Some(Purpose::Clarification), "ask", Some(RejectCode::NotPermittedForPurpose))) as i64 == 2 * n_roots);
        // the answer arrives: the result receipt cannot start the next conversation
        s.check(format!("a RESULT turn could not reply: send/consult NotPermittedForPurpose {}×",
                        count(Some(Purpose::Result), "send", Some(RejectCode::NotPermittedForPurpose))
                            + count(Some(Purpose::Result), "consult", Some(RejectCode::NotPermittedForPurpose))),
                (count(Some(Purpose::Result), "send", Some(RejectCode::NotPermittedForPurpose))
                    + count(Some(Purpose::Result), "consult", Some(RejectCode::NotPermittedForPurpose))) as i64 == 2 * n_roots);
        s.check(format!("ending a turn sealed it: consult after finish / send after ack → TurnSealed {}×",
                        count(None, "consult after finish", Some(RejectCode::TurnSealed)) + count(None, "send after ack", Some(RejectCode::TurnSealed))),
                (count(None, "consult after finish", Some(RejectCode::TurnSealed)) + count(None, "send after ack", Some(RejectCode::TurnSealed))) as i64
                    == 2 * n_roots);
        // new conversations only through bounded composing opportunities
        let mpw = p.autonomous_turns.maximum_submissions_per_window as i64;
        let per_turn: Vec<(String, i64)> = {
            let mut st = h.conn().prepare(
                "SELECT g.display, (SELECT count(*) FROM exchanges e WHERE e.created_by_grant = g.id AND e.parent_id IS NULL AND e.kind = 'REQUEST') \
                 FROM grants g WHERE g.purpose = 'COMPOSE' ORDER BY g.display").unwrap();
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().flatten().collect()
        };
        let wsl = count(Some(Purpose::Compose), "send", Some(RejectCode::WindowSubmissionLimit));
        let wsl_detail = att.iter().find(|a| a.code == Some(RejectCode::WindowSubmissionLimit)).map(|a| a.detail.clone()).unwrap_or_default();
        s.note(format!("roots accepted per composing turn: {per_turn:?}; each turn attempted {per_window}"));
        s.check(format!("each composing turn was capped at maximum_submissions_per_window = {mpw}: WindowSubmissionLimit {wsl}× (\"{wsl_detail}\")"),
                per_turn.len() == 4 && per_turn.iter().all(|(_, n)| *n == mpw) && wsl == per_turn.len() * (per_window - mpw as usize));
        let mrd = p.autonomous_turns.maximum_roots_per_rolling_day as i64;
        s.check(format!("roots per resident per rolling day within maximum_roots_per_rolling_day = {mrd} (A {}, B {})",
                        q_i64(&h, "SELECT count(*) FROM exchanges WHERE kind = 'REQUEST' AND parent_id IS NULL AND author = ?1", A),
                        q_i64(&h, "SELECT count(*) FROM exchanges WHERE kind = 'REQUEST' AND parent_id IS NULL AND author = ?1", B)),
                [A, B].iter().all(|w| q_i64(&h, "SELECT count(*) FROM exchanges WHERE kind = 'REQUEST' AND parent_id IS NULL AND author = ?1", w) <= mrd));
        let msd = p.autonomous_turns.maximum_starts_per_rolling_day as i64;
        s.check(format!("agent starts per resident within maximum_starts_per_rolling_day = {msd} (A {}, B {})",
                        q_i64(&h, "SELECT count(*) FROM starts WHERE resident = ?1", A), q_i64(&h, "SELECT count(*) FROM starts WHERE resident = ?1", B)),
                [A, B].iter().all(|w| q_i64(&h, "SELECT count(*) FROM starts WHERE resident = ?1", w) <= msd));
        let max_turns = h.count("SELECT max(n) FROM (SELECT count(*) AS n FROM grants g JOIN exchanges e ON e.id = g.exchange_id GROUP BY e.root_id)");
        s.check(format!("admitted turns per chain: at most {max_turns} (design ceiling 22)"), max_turns <= 22);
        s.check("every root closed DONE / RECEIVED and every clarification ANSWERED / RECEIVED",
                h.count("SELECT count(*) FROM exchanges WHERE kind = 'REQUEST' AND NOT (state = 'CLOSED' AND outcome = 'DONE' AND return_disposition = 'RECEIVED')") == 0
                    && h.count("SELECT count(*) FROM exchanges WHERE kind = 'CLARIFICATION' AND NOT (state = 'CLOSED' AND outcome = 'ANSWERED' AND return_disposition = 'RECEIVED')") == 0);
        let next = h.relay.next_timer().ok().flatten();
        let window2 = local_ms(tz, 2026, 12, 16, 9, 15, 0);
        s.check(format!("the exchange of replies ended: no ready turn, no live grant, and Relay's next timer is the next composing window ({})",
                        next.map(|t| relay_core::clock::fmt_local(t, tz)).unwrap_or_else(|| "none".into())),
                h.count("SELECT count(*) FROM turns WHERE state = 'READY'") == 0 && next == Some(window2));
        s.check("Relay's REJECTED events match the rejections the residents saw",
                h.count("SELECT count(*) FROM events WHERE kind = 'REJECTED'") == att.iter().filter(|a| a.code.is_some()).count() as i64);
    })
}

/// One `Sim-*` chain fixture for (e2).
fn chain_fixture(
    s: &mut Scenario,
    name: &str,
    label: &str,
    roster: Vec<(&'static str, Vec<Act>)>,
    expect: &[(&str, RejectCode, &str)],
    post: impl FnOnce(&mut Scenario, &Harness),
) {
    let rej: Rejections = Default::default();
    let thread = format!("chain-{name}");
    let residents: Vec<(&str, Box<dyn Resident>)> = roster
        .into_iter()
        .map(|(who, acts)| {
            let mut r = ScriptResident::new(who, acts, rej.clone());
            if who == A {
                r = r.composing(vec![
                    ComposeStep::Open(thread.clone()),
                    letter_step(&thread, B, format!("Root letter for the {label} fixture.\n").as_bytes()),
                ]);
            }
            (who, Box::new(r) as Box<dyn Resident>)
        })
        .collect();
    let mut h = Harness::new(&format!("accept-e2-{name}"), residents, Faults::none());
    let r = h.run_until(label, 24 * HOUR, |h| h.closed("R-0001"));
    ran(s, &format!("[{label}]"), r);
    let got: Vec<(String, RejectCode, String)> =
        rej.lock().unwrap().iter().map(|x| (x.resident.clone(), x.code, x.detail.clone())).collect();
    for (who, c, d) in &got {
        s.note(format!("[{label}] {who} → {c:?}: {d}"));
    }
    let want: Vec<(String, RejectCode)> = expect.iter().map(|(w, c, _)| (w.to_string(), *c)).collect();
    let got_pairs: Vec<(String, RejectCode)> = got.iter().map(|(w, c, _)| (w.clone(), *c)).collect();
    s.check(format!("[{label}] cut exactly where expected: {want:?} (got {got_pairs:?})"), got_pairs == want);
    s.check(format!("[{label}] each rejection quotes its policy limit"),
            expect.iter().zip(&got).all(|((_, _, needle), (_, _, d))| d.contains(needle)));
    let (st, oc, rd) = h.state("R-0001");
    s.check(format!("[{label}] permitted completion remained possible: root {st} / {} / {}, every exchange closed",
                    oc.as_deref().unwrap_or("—"), rd.as_deref().unwrap_or("—")),
            st == "CLOSED" && oc.as_deref() == Some("DONE") && rd.as_deref() == Some("RECEIVED")
                && h.count("SELECT count(*) FROM exchanges WHERE state != 'CLOSED'") == 0);
    post(s, &h);
}

/// (e2) The numeric chain limits of charter/policy.yaml (design §2.1 `work`, §2.3).
pub fn chain_limits() -> Scenario {
    guarded("e2", "Loop guard: the charter's numeric chain limits (depth 4, 6 requests, 3 siblings, 1/2 clarifications)", |s| {
        let w = Policy::test_charter().work;
        s.note(format!(
            "charter/policy.yaml work limits: max_request_depth {}, max_requests_per_root {}, max_children_per_request {}, \
             max_clarifications_per_request {}, max_clarifications_per_root {}",
            w.max_request_depth, w.max_requests_per_root, w.max_children_per_request, w.max_clarifications_per_request, w.max_clarifications_per_root));
        s.note("With only Mailbox-A and Mailbox-B the ancestry rule cuts a chain at the first reverse hop (e1), so these fixtures add \
                disposable Sim-* identities to build the longest chains the charter permits.");
        let (sc, sd, se, sf) = ("Sim-C", "Sim-D", "Sim-E", "Sim-F");

        chain_fixture(s, "depth", "fifth request level",
            vec![(A, vec![]), (B, vec![Act::Consult(sc)]), (sc, vec![Act::Consult(sd)]), (sd, vec![Act::Consult(se)]), (se, vec![Act::Consult(sf)]), (sf, vec![])],
            &[(se, RejectCode::DepthLimit, "max_request_depth = 4")],
            |s, h| {
                s.check(format!("[fifth request level] chain A→B→C→D→E reached depth {} with {} requests; Sim-F was never granted work",
                                h.count("SELECT max(depth) FROM exchanges"), h.count("SELECT count(*) FROM exchanges WHERE kind = 'REQUEST'")),
                        h.count("SELECT max(depth) FROM exchanges") == 4 && h.count("SELECT count(*) FROM exchanges WHERE kind = 'REQUEST'") == 4
                            && q_i64(h, "SELECT count(*) FROM grants WHERE resident_id = ?1 AND purpose != 'COMPOSE'", "Sim-F") == 0);
            });

        chain_fixture(s, "requests", "seventh request in a root",
            vec![(A, vec![]), (B, vec![Act::Consult(sc), Act::Finish]), (sc, vec![Act::Consult(sd), Act::Consult(se), Act::Consult(sf)]),
                 (sd, vec![Act::Consult(se), Act::Consult(sf), Act::Finish]), (se, vec![Act::Finish, Act::Finish]), (sf, vec![Act::Finish])],
            &[(sc, RejectCode::RequestLimit, "max_requests_per_root = 6")],
            |s, h| {
                s.check(format!("[seventh request in a root] the root holds exactly {} requests", h.count("SELECT count(*) FROM exchanges WHERE kind = 'REQUEST'")),
                        h.count("SELECT count(*) FROM exchanges WHERE kind = 'REQUEST'") == 6);
            });

        chain_fixture(s, "siblings", "fourth sibling",
            vec![(A, vec![]), (B, vec![Act::Consult(sc); 4]), (sc, vec![Act::Finish; 3])],
            &[(B, RejectCode::ChildrenLimit, "max_children_per_request = 3")],
            |s, h| {
                s.check(format!("[fourth sibling] three sequential children to the same resident were permitted ({})",
                                h.count("SELECT count(*) FROM exchanges WHERE parent_id IS NOT NULL AND kind = 'REQUEST' AND recipient = 'Sim-C'")),
                        h.count("SELECT count(*) FROM exchanges WHERE parent_id IS NOT NULL AND kind = 'REQUEST' AND recipient = 'Sim-C'") == 3);
            });

        chain_fixture(s, "clarifications", "second / third clarification",
            vec![(A, vec![Act::Answer]), (B, vec![Act::Ask, Act::Consult(sc), Act::Answer, Act::Finish]),
                 (sc, vec![Act::Ask, Act::Consult(sd), Act::Ask]), (sd, vec![Act::Ask])],
            &[(sd, RejectCode::ClarificationRootLimit, "max_clarifications_per_root = 2"),
              (sc, RejectCode::ClarificationLimit, "max_clarifications_per_request = 1")],
            |s, h| {
                s.check(format!("[second / third clarification] two clarifications answered in the chain ({})",
                                h.count("SELECT count(*) FROM exchanges WHERE kind = 'CLARIFICATION' AND outcome = 'ANSWERED'")),
                        h.count("SELECT count(*) FROM exchanges WHERE kind = 'CLARIFICATION' AND outcome = 'ANSWERED'") == 2);
            });
    })
}

// ---------------------------------------------------------------------------------------
// suite
// ---------------------------------------------------------------------------------------

/// Which scenarios a selector names: `all`, a letter (`a`…`e`), an id (`b2`, `d1`) or a word.
pub fn selected(sel: &str, id: &str) -> bool {
    let word = match sel {
        "race" => "a",
        "stall" => "b",
        "dup" | "duplicate" => "c",
        "crash" => "d",
        "loop" => "e",
        other => other,
    };
    sel == "all" || id == word || (word.len() == 1 && id.starts_with(word))
}

/// Run the selected scenarios. `exe` is the `relay-proto` binary for the multi-process runs.
pub fn run_suite(sel: &str, exe: &Path, base: &Path) -> Vec<Scenario> {
    let mut out = Vec::new();
    let in_process: [(&str, fn() -> Scenario); 5] =
        [("a", race), ("b1", stall_hung), ("b2", stall_silent_gate), ("b3", stall_no_entry), ("c", duplicate)];
    for (id, f) in in_process {
        if selected(sel, id) {
            out.push(f());
        }
    }
    if selected(sel, "d1") {
        out.extend(crash_multiprocess(exe, base));
    }
    let tail: [(&str, fn() -> Scenario); 3] = [("d2", crash_inproc_sweep), ("e1", loop_ping_pong), ("e2", chain_limits)];
    for (id, f) in tail {
        if selected(sel, id) {
            out.push(f());
        }
    }
    out
}

pub fn summary(results: &[Scenario]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, " ACCEPTANCE SUMMARY");
    for s in results {
        let n_ok = s.checks.iter().filter(|(_, ok)| *ok).count();
        let _ = writeln!(out, "  [{}] {:<6} {:>3}/{:<3} {}", if s.passed() { "PASS" } else { "FAIL" }, s.id, n_ok, s.checks.len(), s.title);
    }
    let failed = results.iter().filter(|s| !s.passed()).count();
    let _ = writeln!(out, "  {} scenario(s), {} passed, {} failed", results.len(), results.len() - failed, failed);
    out
}
