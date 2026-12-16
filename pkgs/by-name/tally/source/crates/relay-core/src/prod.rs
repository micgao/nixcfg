//! Production protocol extensions (design §2.4, §3.1, §3.9, §4.5, §4.6, §5.6, §5.7).
//!
//! Everything here runs inside the same single-writer transactions as `proto`:
//! invitations and revocation, Michael's human door, gate echo / qualification
//! records, bounded commissioning campaigns, and entitled reads. The prototype
//! never calls these paths (its roster guard keeps production identities out).
use crate::ids::sha256_hex;
use crate::model::{outcome, xkind, xstate, Purpose, RELAY};
use crate::ops::*;
use crate::proto::{check_body, create_exchange, insert_action, queue_turn, rej, Ctx};
use crate::rows::{event, exchange, grant, incident, next_counter, return_for_exchange, turn, ExRow, GrantRow, R};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;

pub const MICHAEL: &str = "Michael";

/// The founding introduction text (design §5.6, verbatim). Installed ledgers carry the
/// rendered text in meta ('intro_text'), rendered from the charter name file at
/// installation; this constant is the fallback and carries the household name
/// (Tally, christened by Michael on 15 Dec 2026).
pub const DEFAULT_INTRO_TEXT: &str = "I am Tally. I carry correspondence for the household.\n\
\n\
I deliver each letter to its named recipient, keep the outstanding account and bring the answer back.\n\
\n\
A letter delivered through me has already been assigned to you. Its number identifies the exchange.\n\
\n\
In a working turn, your room tools can return a result, request a consultation, ask for clarification or record a blocker.\n\
\n\
You will have separate opportunities to originate correspondence. My regular composing windows begin at 09:15 and 17:15 household time, where your route supports them.\n\
\n\
This introduction requires no written reply.";
const TERMINAL: [&str; 6] = ["CLOSED", "WITHDRAWN", "CANCELLED", "EXPIRED", "RETURN_PENDING", "WAIT_HUMAN"];

// ---------------------------------------------------------------------------------------
// invitations (§2.4)
// ---------------------------------------------------------------------------------------

pub(crate) fn invitation_active(c: &Connection, thread: &str, guest: &str) -> R<Option<(String, i64)>> {
    Ok(c.query_row(
        "SELECT sponsor, generation FROM invitations WHERE thread = ?1 AND guest = ?2 AND active = 1",
        params![thread, guest],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()?)
}

/// Thread participants: the opener, plus guests holding an active invitation.
pub(crate) fn is_participant(c: &Connection, thread: &str, actor: &str) -> R<bool> {
    let opener: Option<String> = c
        .query_row("SELECT opener FROM threads WHERE id = ?1", [thread], |r| r.get(0))
        .optional()?;
    match opener {
        None => Ok(false),
        Some(o) if o == actor => Ok(true),
        Some(_) => Ok(invitation_active(c, thread, actor)?.is_some()),
    }
}

fn thread_opener(c: &Connection, thread: &str) -> R<String> {
    c.query_row("SELECT opener FROM threads WHERE id = ?1", [thread], |r| r.get(0))
        .optional()?
        .ok_or_else(|| rej(RejectCode::UnknownThread, format!("no thread {thread}")))
}

fn check_guest(c: &Connection, ctx: &Ctx, guest: &str) -> R<()> {
    if ctx.policy.is_guest(guest) {
        return Ok(());
    }
    // Decision 1 generalised the guest class: any provisioned guest identity qualifies.
    let kind: Option<String> = c
        .query_row("SELECT kind FROM identities WHERE name = ?1", [guest], |r| r.get(0))
        .optional()?;
    match kind.as_deref() {
        Some("guest") => Ok(()),
        _ => Err(rej(RejectCode::NotInvited, format!("{guest} is not an eligible guest identity"))),
    }
}

pub(crate) fn invite(c: &Connection, ctx: &Ctx, actor: &str, thread: &str, guest: &str) -> R<OpResult> {
    let opener = thread_opener(c, thread)?;
    if actor != opener && actor != MICHAEL {
        return Err(rej(RejectCode::NotSponsor, format!(
            "only the thread opener ({opener}) or Michael may invite a guest to {thread}")));
    }
    check_guest(c, ctx, guest)?;
    if invitation_active(c, thread, guest)?.is_some() {
        return Err(rej(RejectCode::AlreadyInvited, format!("{guest} already holds an active invitation to {thread}")));
    }
    let generation: i64 = c.query_row(
        "SELECT COALESCE(max(generation), 0) + 1 FROM invitations WHERE thread = ?1 AND guest = ?2",
        params![thread, guest], |r| r.get(0))?;
    let seq = event(c, ctx.now, "INVITED", actor, None, None, None, json!({
        "thread": thread, "guest": guest, "sponsor": actor, "generation": generation,
        "note": "thread-scoped invitation; no earlier history or wider access is conveyed"}))?;
    c.execute(
        "INSERT INTO invitations(thread, guest, sponsor, generation, effective_seq, active, created_at) \
         VALUES (?1,?2,?3,?4,?5,1,?6)",
        params![thread, guest, actor, generation, seq, ctx.now],
    )?;
    Ok(OpResult::Invited { thread: thread.into(), guest: guest.into(), generation })
}

/// Cancel one exchange's outstanding execution authority (shared by revoke / close /
/// withdraw, §3.9). Queued turns are cancelled; an unentered grant is revoked in place;
/// an entered grant gets a Terminate action and its cleanup is tracked to drain.
fn cancel_work(c: &Connection, ctx: &Ctx, ex: &ExRow, reason: &str) -> R<()> {
    c.execute(
        "UPDATE turns SET state = 'CANCELLED' WHERE exchange_id = ?1 AND state = 'READY'",
        [&ex.id],
    )?;
    let live: Vec<GrantRow> = {
        let mut st = c.prepare(
            "SELECT g.id FROM grants g WHERE g.exchange_id = ?1 AND g.released_at IS NULL")?;
        let ids = st.query_map([&ex.id], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        let mut v = Vec::new();
        for id in ids {
            if let Some(g) = grant(c, &id)? {
                v.push(g);
            }
        }
        v
    };
    for g in live {
        if g.entered_at.is_some() {
            c.execute("UPDATE grants SET terminate_requested_at = ?2 WHERE id = ?1", params![g.id, ctx.now])?;
            insert_action(c, ctx, ActionKind::Terminate, &g, None, Some(reason))?;
            event(c, ctx.now, "TERMINATION_REQUESTED", RELAY, Some(&ex.id), Some(&g.turn_id), Some(&g.id),
                  json!({"grant": g.display, "reason": reason}))?;
        } else {
            c.execute(
                "UPDATE grants SET released_at = ?2, release_reason = ?3, authority = 'REVOKED', nonce_state = 'REVOKED' WHERE id = ?1",
                params![g.id, ctx.now, reason],
            )?;
            c.execute("UPDATE turns SET state = 'CANCELLED' WHERE id = ?1", [&g.turn_id])?;
            c.execute(
                "UPDATE outbox SET state = 'SUPERSEDED' WHERE grant_id = ?1 AND kind = 'DELIVER' AND state IN ('PENDING','FETCHED')",
                [&g.id],
            )?;
            insert_action(c, ctx, ActionKind::Revoke, &g, None, Some(reason))?;
            event(c, ctx.now, "GRANT_REVOKED", RELAY, Some(&ex.id), Some(&g.turn_id), Some(&g.id),
                  json!({"grant": g.display, "reason": reason}))?;
        }
    }
    Ok(())
}

pub(crate) fn revoke(c: &Connection, ctx: &Ctx, actor: &str, thread: &str, guest: &str) -> R<OpResult> {
    let (sponsor, generation) = invitation_active(c, thread, guest)?
        .ok_or_else(|| rej(RejectCode::NotInvited, format!("{guest} holds no active invitation to {thread}")))?;
    let opener = thread_opener(c, thread)?;
    if actor != opener && actor != MICHAEL && actor != sponsor {
        return Err(rej(RejectCode::NotSponsor, "only the sponsor, the thread opener or Michael may revoke this invitation"));
    }
    c.execute(
        "UPDATE invitations SET active = 0, revoked_at = ?3 WHERE thread = ?1 AND guest = ?2 AND generation = ?4",
        params![thread, guest, ctx.now, generation],
    )?;
    event(c, ctx.now, "INVITATION_REVOKED", actor, None, None, None, json!({
        "thread": thread, "guest": guest, "generation": generation,
        "note": "queued authority removed; executing work sealed and terminated; history preserved"}))?;
    // §3.9 steps 2–5: remove the guest's queued/unentered work in this thread, terminate
    // executing work, cancel the guest's exchanges, and resolve resident dependencies
    // with a factual scope-cancellation account.
    let affected = {
        let mut st = c.prepare(
            "SELECT id FROM exchanges WHERE thread = ?1 AND (author = ?2 OR recipient = ?2) \
             AND state NOT IN ('CLOSED','WITHDRAWN','CANCELLED','EXPIRED')")?;
        let ids = st.query_map(params![thread, guest], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        let mut v = Vec::new();
        for id in ids {
            if let Some(e) = exchange(c, &id)? {
                v.push(e);
            }
        }
        v
    };
    for ex in affected {
        cancel_work(c, ctx, &ex, "invitation revoked")?;
        let waiting_parent = ex.parent_id.as_ref().and_then(|p| exchange(c, p).ok().flatten())
            .filter(|p| p.state == xstate::WAIT_CHILD);
        c.execute("UPDATE exchanges SET state = 'CANCELLED' WHERE id = ?1", [&ex.id])?;
        event(c, ctx.now, "CANCELLED", RELAY, Some(&ex.id), None, None, json!({
            "item": ex.display, "reason": "guest invitation revoked", "thread": thread}))?;
        if let Some(parent) = waiting_parent {
            crate::proto::record_outcome(c, ctx, &ex, outcome::NO_DISPOSITION, b"",
                Some("the invited guest's scope in this thread was revoked before the work completed"))?;
            let _ = parent; // record_outcome queued the resumption and re-queued the parent
            c.execute("UPDATE exchanges SET return_disposition = 'SCOPE_REVOKED' WHERE id = ?1", [&ex.id])?;
        }
    }
    Ok(OpResult::Revoked { thread: thread.into(), guest: guest.into() })
}

pub(crate) fn close_thread(c: &Connection, ctx: &Ctx, actor: &str, thread: &str) -> R<OpResult> {
    let opener = thread_opener(c, thread)?;
    if actor != opener && actor != MICHAEL {
        return Err(rej(RejectCode::NotSponsor, format!("only the thread opener ({opener}) or Michael may close {thread}")));
    }
    c.execute("UPDATE threads SET closed = 1 WHERE id = ?1", [thread])?;
    event(c, ctx.now, "THREAD_CLOSED", actor, None, None, None, json!({"thread": thread}))?;
    let affected = {
        let mut st = c.prepare(
            "SELECT id FROM exchanges WHERE thread = ?1 AND state NOT IN ('CLOSED','WITHDRAWN','CANCELLED','EXPIRED')")?;
        let ids = st.query_map([thread], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        let mut v = Vec::new();
        for id in ids {
            if let Some(e) = exchange(c, &id)? {
                v.push(e);
            }
        }
        v
    };
    for ex in affected {
        cancel_work(c, ctx, &ex, "thread closed")?;
        if !TERMINAL.contains(&ex.state.as_str()) || ex.state == "RETURN_PENDING" {
            c.execute("UPDATE exchanges SET state = 'CANCELLED' WHERE id = ?1 AND state != 'RETURN_PENDING'", [&ex.id])?;
        }
        event(c, ctx.now, "CANCELLED", RELAY, Some(&ex.id), None, None, json!({
            "item": ex.display, "reason": "thread closed"}))?;
    }
    Ok(OpResult::ThreadClosed { thread: thread.into() })
}

pub(crate) fn withdraw(c: &Connection, ctx: &Ctx, actor: &str, key: &str) -> R<OpResult> {
    let ex = exchange(c, key)?.ok_or_else(|| rej(RejectCode::UnknownExchange, format!("no item {key}")))?;
    if ex.author != actor {
        return Err(rej(RejectCode::NotAuthor, format!("only {} can withdraw {}", ex.author, ex.display)));
    }
    if ex.state != xstate::NEEDS_ADDRESS && ex.state != xstate::QUEUED {
        return Err(rej(RejectCode::NotDraft, format!(
            "{} is {}; only a draft or work that never entered execution can be withdrawn", ex.display, ex.state)));
    }
    let entered: i64 = c.query_row(
        "SELECT count(*) FROM grants WHERE exchange_id = ?1 AND entered_at IS NOT NULL", [&ex.id], |r| r.get(0))?;
    if entered > 0 {
        return Err(rej(RejectCode::NotDraft, format!("{} has entered execution and cannot be withdrawn", ex.display)));
    }
    cancel_work(c, ctx, &ex, "withdrawn by author")?;
    c.execute("UPDATE exchanges SET state = 'WITHDRAWN' WHERE id = ?1", [&ex.id])?;
    event(c, ctx.now, "WITHDRAWN", actor, Some(&ex.id), None, None, json!({"item": ex.display}))?;
    Ok(OpResult::Withdrawn { exchange: ex.display })
}

// ---------------------------------------------------------------------------------------
// Michael's human door (§4.5)
// ---------------------------------------------------------------------------------------

fn require_michael(actor: &str) -> R<()> {
    if actor != MICHAEL {
        return Err(rej(RejectCode::NotHuman, "this operation belongs to Michael's human door"));
    }
    Ok(())
}

/// Validate an address from a human/guest-aware sender and queue the work turn, or park
/// the exchange for Michael when he is the recipient.
pub(crate) fn address_and_queue(
    c: &Connection, ctx: &Ctx, ex: &ExRow, to: &str,
) -> R<()> {
    if to == MICHAEL {
        c.execute("UPDATE exchanges SET state = 'WAIT_HUMAN' WHERE id = ?1", [&ex.id])?;
        event(c, ctx.now, "WAIT_HUMAN", RELAY, Some(&ex.id), None, None, json!({
            "item": ex.display, "note": "deposited for Michael; his answer is preserved under the same attribution rules"}))?;
        return Ok(());
    }
    if ctx.policy.is_guest(to) || is_enrolled_guest(c, to)? {
        if invitation_active(c, &ex.thread, to)?.is_none() {
            return Err(rej(RejectCode::NotInvited, format!("{to} holds no invitation to thread {}", ex.thread)));
        }
    } else if !ctx.policy.is_resident(to) {
        return Err(rej(RejectCode::UnknownRecipient, format!("{to} is not a household member in this charter")));
    }
    queue_turn(c, ctx, Purpose::Work, to, Some(&ex.id), None, ctx.now, None, None)?;
    Ok(())
}

pub(crate) fn is_enrolled_guest(c: &Connection, name: &str) -> R<bool> {
    let kind: Option<String> = c
        .query_row("SELECT kind FROM identities WHERE name = ?1", [name], |r| r.get(0))
        .optional()?;
    Ok(kind.as_deref() == Some("guest"))
}

pub(crate) fn human_send(c: &Connection, ctx: &Ctx, actor: &str, thread: &str, to: &Option<String>, body: &[u8]) -> R<OpResult> {
    require_michael(actor)?;
    check_body(body)?;
    if !crate::proto::valid_thread_id(thread) {
        return Err(rej(RejectCode::InvalidThread, "thread ids are 1-64 of [a-z0-9-]"));
    }
    let existing: Option<(String, i64)> = c
        .query_row("SELECT opener, closed FROM threads WHERE id = ?1", [thread], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    match existing {
        Some((_, 1)) => return Err(rej(RejectCode::ThreadClosed, format!("thread {thread} is closed"))),
        Some(_) => {}
        None => {
            let seq = next_counter(c, "thread_seq")?;
            c.execute("INSERT INTO threads(id, opener, created_seq) VALUES (?1,?2,?3)", params![thread, actor, seq])?;
            event(c, ctx.now, "THREAD_OPENED", actor, None, None, None, json!({"thread": thread, "opener": actor}))?;
        }
    }
    if let Some(t) = to {
        if t == MICHAEL {
            return Err(rej(RejectCode::SelfAddress, "Michael cannot address a letter to himself"));
        }
    }
    let ex = create_exchange(c, ctx, xkind::REQUEST, actor, to.as_deref(), thread, None, body, None)?;
    if let Some(t) = to {
        address_and_queue(c, ctx, &ex, t)?;
    }
    let ex = exchange(c, &ex.id)?.expect("just created");
    Ok(OpResult::Accepted {
        exchange_id: ex.id.clone(), display: ex.display.clone(), seq: ex.accepted_seq,
        body_sha256: ex.body_sha.clone(), state: ex.state.clone(),
    })
}

pub(crate) fn human_address(c: &Connection, ctx: &Ctx, actor: &str, key: &str, to: &str) -> R<OpResult> {
    require_michael(actor)?;
    let ex = exchange(c, key)?.ok_or_else(|| rej(RejectCode::UnknownExchange, format!("no item {key}")))?;
    if ex.author != MICHAEL {
        return Err(rej(RejectCode::NotAuthor, format!("{} is not Michael's draft", ex.display)));
    }
    if ex.state != xstate::NEEDS_ADDRESS {
        return Err(rej(RejectCode::NotDraft, format!("{} is not an unaddressed draft", ex.display)));
    }
    if to == MICHAEL {
        return Err(rej(RejectCode::SelfAddress, "Michael cannot address a letter to himself"));
    }
    c.execute("UPDATE exchanges SET recipient = ?2, state = 'QUEUED' WHERE id = ?1", params![ex.id, to])?;
    event(c, ctx.now, "ADDRESSED", actor, Some(&ex.id), None, None, json!({"item": ex.display, "to": to}))?;
    address_and_queue(c, ctx, &ex, to)?;
    let ex = exchange(c, &ex.id)?.expect("addressed");
    Ok(OpResult::Accepted {
        exchange_id: ex.id.clone(), display: ex.display.clone(), seq: ex.accepted_seq,
        body_sha256: ex.body_sha.clone(), state: ex.state.clone(),
    })
}

pub(crate) fn human_answer(c: &Connection, ctx: &Ctx, actor: &str, key: &str, unavailable: bool, body: &[u8]) -> R<OpResult> {
    require_michael(actor)?;
    check_body(body)?;
    let ex = exchange(c, key)?.ok_or_else(|| rej(RejectCode::UnknownExchange, format!("no item {key}")))?;
    if ex.state != xstate::WAIT_HUMAN {
        return Err(rej(RejectCode::InvalidOperation, format!("{} is not waiting for Michael (state {})", ex.display, ex.state)));
    }
    if ctx.now >= ex.root_deadline {
        // §4.5: a late answer is preserved as a linked draft; the expired obligation
        // stays terminal and no execution is silently resurrected. The adapter reports
        // this rejection and offers the explicit fresh-send path.
        return Err(rej(RejectCode::DeadlineExpired, format!(
            "{} reached its deadline; the answer text is preserved by the caller as a linked late-answer draft", ex.display)));
    }
    event(c, ctx.now, "HUMAN_ANSWERED", actor, Some(&ex.id), None, None, json!({
        "item": ex.display, "unavailable": unavailable, "body_sha256": sha256_hex(body), "bytes": body.len()}))?;
    let oc = if ex.kind == xkind::CLARIFICATION {
        if unavailable { outcome::UNAVAILABLE } else { outcome::ANSWERED }
    } else if unavailable {
        outcome::RETURNED_UNFINISHED
    } else {
        outcome::DONE
    };
    crate::proto::record_outcome(c, ctx, &ex, oc, body, None)?;
    Ok(OpResult::Recorded)
}

pub(crate) fn human_deposit(c: &Connection, ctx: &Ctx, actor: &str, key: &str, index_ref: &str) -> R<OpResult> {
    require_michael(actor)?;
    let ex = exchange(c, key)?.ok_or_else(|| rej(RejectCode::UnknownExchange, format!("no item {key}")))?;
    if ex.state == xstate::WAIT_HUMAN {
        event(c, ctx.now, "HUMAN_PRESENTED", actor, Some(&ex.id), None, None, json!({
            "item": ex.display, "index_ref": index_ref,
            "note": "question deposited in Michael's inbox and index; his slot is free while he considers it"}))?;
        return Ok(OpResult::Recorded);
    }
    if ex.state == "RETURN_PENDING" {
        let ret = return_for_exchange(c, &ex.id)?
            .ok_or_else(|| rej(RejectCode::InvalidOperation, format!("{} has no return record", ex.display)))?;
        if ret.destination != MICHAEL {
            return Err(rej(RejectCode::NotEntitled, format!("{}'s return is not addressed to Michael", ex.display)));
        }
        c.execute("UPDATE returns SET state = 'RETURN_RECEIVED', received_at = ?2 WHERE id = ?1", params![ret.id, ctx.now])?;
        c.execute(
            "UPDATE exchanges SET state = 'CLOSED', return_disposition = 'INBOX_DELIVERED' WHERE id = ?1", [&ex.id])?;
        event(c, ctx.now, "RETURN_INBOX_DELIVERED", actor, Some(&ex.id), None, None, json!({
            "item": ex.display, "outcome": ret.outcome, "index_ref": index_ref,
            "note": "inbox entry and Discord index entry both recorded (§3.8)"}))?;
        return Ok(OpResult::Recorded);
    }
    Err(rej(RejectCode::InvalidOperation, format!("{} (state {}) has nothing to deposit for Michael", ex.display, ex.state)))
}

// ---------------------------------------------------------------------------------------
// gate echo, qualification records, campaigns (§5.6, §5.7)
// ---------------------------------------------------------------------------------------

fn current_fingerprint(c: &Connection, resident: &str) -> R<String> {
    // The column is nullable (no fingerprint until a door's release is recorded):
    // read it as Option<String> inside the row, not via the outer optional.
    let fp: Option<Option<String>> = c
        .query_row("SELECT release_fingerprint FROM routes WHERE resident = ?1", [resident], |r| {
            r.get::<_, Option<String>>(0)
        })
        .optional()?;
    Ok(fp.flatten().unwrap_or_else(|| "unfingerprinted".to_string()))
}

fn level_rank(level: &str) -> i64 {
    match level {
        "UNAVAILABLE" => 0,
        "REHEARSED" => 1,
        "CONTACTED" => 2,
        "IN_SERVICE" => 3,
        "RESIDENT_OPS_VERIFIED" => 4,
        _ => 0,
    }
}

/// Recompute a door's qualification level from its recorded evidence (§5.6 ladder).
pub(crate) fn refresh_level(c: &Connection, ctx: &Ctx, resident: &str) -> R<()> {
    let fp = current_fingerprint(c, resident)?;
    let row: Option<(String, Option<i64>, Option<i64>, Option<i64>, i64, i64, i64, i64, i64)> = c
        .query_row(
            "SELECT level, intro_received_at, echo_at, drained_at, ops_retrieval, ops_send, \
             ops_disposition, ops_reply_file, ops_result_receipt FROM qualifications \
             WHERE resident = ?1 AND release_fingerprint = ?2",
            params![resident, fp],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)),
        )
        .optional()?;
    let Some((level, intro_at, echo_at, drained_at, o1, o2, o3, o4, o5)) = row else { return Ok(()) };
    let mut target = level.clone();
    if intro_at.is_some() && level_rank(&target) < 2 {
        target = "CONTACTED".into();
    }
    if intro_at.is_some() && echo_at.is_some() && drained_at.is_some() && level_rank(&target) < 3 {
        target = "IN_SERVICE".into();
    }
    if target == "IN_SERVICE" && (o1 + o2 + o3 + o4 + o5) > 0 {
        target = "RESIDENT_OPS_VERIFIED".into();
    }
    if target != level {
        c.execute(
            "UPDATE qualifications SET level = ?3, updated_at = ?4 WHERE resident = ?1 AND release_fingerprint = ?2",
            params![resident, fp, target, ctx.now],
        )?;
        event(c, ctx.now, "QUALIFICATION_LEVEL", RELAY, None, None, None, json!({
            "resident": resident, "fingerprint": fp, "from": level, "to": target}))?;
    }
    Ok(())
}

fn qual_upsert(c: &Connection, ctx: &Ctx, resident: &str) -> R<String> {
    let door: String = c
        .query_row("SELECT door FROM identities WHERE name = ?1", [resident], |r| r.get(0))
        .unwrap_or_else(|_| resident.to_string());
    let fp = current_fingerprint(c, resident)?;
    c.execute(
        "INSERT OR IGNORE INTO qualifications(resident, door, release_fingerprint, level, updated_at) \
         VALUES (?1,?2,?3,'UNAVAILABLE',?4)",
        params![resident, door, fp, ctx.now],
    )?;
    Ok(fp)
}

pub(crate) fn note_op_flag(c: &Connection, ctx: &Ctx, resident: &str, flag: &str) -> R<()> {
    let fp = qual_upsert(c, ctx, resident)?;
    let col = match flag {
        "ops_retrieval" | "ops_send" | "ops_disposition" | "ops_reply_file" | "ops_result_receipt" => flag,
        _ => return Ok(()),
    };
    c.execute(
        &format!("UPDATE qualifications SET {col} = 1, updated_at = ?3 WHERE resident = ?1 AND release_fingerprint = ?2"),
        params![resident, fp, ctx.now],
    )?;
    refresh_level(c, ctx, resident)
}

/// Called from the receipt transition: context installation evidence for this grant.
pub(crate) fn note_receipt(c: &Connection, ctx: &Ctx, g: &GrantRow, installation_ref: &str) -> R<()> {
    let fp = qual_upsert(c, ctx, &g.resident)?;
    if g.purpose == Purpose::Intro {
        c.execute(
            "UPDATE qualifications SET intro_installed_ref = ?3, intro_received_at = ?4, ops_retrieval = 1, updated_at = ?4 \
             WHERE resident = ?1 AND release_fingerprint = ?2",
            params![g.resident, fp, installation_ref, ctx.now],
        )?;
        let item = turn(c, &g.turn_id).map(|t| t.display).unwrap_or_default();
        c.execute(
            "UPDATE qualifications SET intro_item = ?3 WHERE resident = ?1 AND release_fingerprint = ?2",
            params![g.resident, current_fingerprint(c, &g.resident)?, item],
        )?;
    } else {
        c.execute(
            "UPDATE qualifications SET ops_retrieval = 1, updated_at = ?3 WHERE resident = ?1 AND release_fingerprint = ?2",
            params![g.resident, fp, ctx.now],
        )?;
    }
    refresh_level(c, ctx, &g.resident)
}

/// Called from the termination transition once a grant has drained.
pub(crate) fn note_drained(c: &Connection, ctx: &Ctx, g: &GrantRow) -> R<()> {
    let fp = qual_upsert(c, ctx, &g.resident)?;
    if g.purpose == Purpose::Intro && g.received_at.is_some() {
        // The introduction reached its context and the execution drained: the door's
        // introduction condition is satisfied (§3.3, §5.6). A recorded introduction is
        // never repeated.
        c.execute("UPDATE routes SET introduced = 1, updated_at = ?2 WHERE resident = ?1",
                  params![g.resident, ctx.now])?;
        event(c, ctx.now, "INTRODUCTION_RECORDED", RELAY, None, Some(&g.turn_id), Some(&g.id), json!({
            "resident": g.resident, "grant": g.display,
            "note": "founding notice installed and drained; never repeated, including across releases"}))?;
    }
    if matches!(g.purpose, Purpose::Intro | Purpose::Check) {
        c.execute(
            "UPDATE qualifications SET drained_at = ?3, updated_at = ?3 WHERE resident = ?1 AND release_fingerprint = ?2",
            params![g.resident, fp, ctx.now],
        )?;
    }
    refresh_level(c, ctx, &g.resident)
}

pub(crate) fn gate_echo(
    c: &Connection, ctx: &Ctx, actor: &str, grant_id: &str, runtime_id: &str,
    input_sha256: &str, installation_ref: &str,
) -> R<OpResult> {
    let g = crate::proto::grant_for(c, actor, grant_id)?;
    if g.runtime_id.as_deref() != Some(runtime_id) {
        return Err(rej(RejectCode::WrongRuntime, format!("grant {} is bound to another runtime", g.display)));
    }
    if !matches!(g.purpose, Purpose::Intro | Purpose::Check) {
        return Err(rej(RejectCode::WrongPurpose, format!(
            "GATE_ECHO is service evidence for INTRO/CHECK grants; {} is a {} grant", g.display, g.purpose)));
    }
    if g.received_at.is_none() {
        return Err(rej(RejectCode::NotReceived, "no verified installation exists for this grant yet"));
    }
    if input_sha256 != g.body_sha {
        return Err(rej(RejectCode::DigestMismatch, format!(
            "echo input digest {input_sha256} does not match the installed material digest {}", g.body_sha)));
    }
    let fp = qual_upsert(c, ctx, &g.resident)?;
    c.execute(
        "UPDATE qualifications SET echo_at = ?3, echo_input_sha256 = ?4, updated_at = ?3 \
         WHERE resident = ?1 AND release_fingerprint = ?2",
        params![g.resident, fp, ctx.now, input_sha256],
    )?;
    event(c, ctx.now, "GATE_ECHO", actor, g.exchange_id.as_deref(), Some(&g.turn_id), Some(&g.id), json!({
        "grant": g.display, "runtime": runtime_id, "input_sha256": input_sha256,
        "installation_ref": installation_ref,
        "note": "gate service evidence (§5.6); carries no business disposition and cannot satisfy a resident-response test"}))?;
    refresh_level(c, ctx, &g.resident)?;
    Ok(OpResult::EchoRecorded { grant: g.display })
}

pub(crate) fn route_health(c: &Connection, ctx: &Ctx, actor: &str, resident: &str, health: &str) -> R<OpResult> {
    if actor != resident && actor != MICHAEL {
        return Err(rej(RejectCode::WrongIdentity, "a route health report must come from the door's own service identity"));
    }
    if health != "READY" && health != "OFFLINE" {
        return Err(rej(RejectCode::InvalidOperation, format!("unknown route health {health}")));
    }
    c.execute(
        "INSERT INTO routes(resident, health, introduced, updated_at) VALUES (?1,?2,0,?3) \
         ON CONFLICT(resident) DO UPDATE SET health = excluded.health, updated_at = excluded.updated_at",
        params![resident, health, ctx.now],
    )?;
    event(c, ctx.now, "ROUTE_HEALTH", actor, None, None, None, json!({"resident": resident, "health": health}))?;
    if health == "OFFLINE" {
        incident(c, ctx.now, resident, "OFFLINE", &format!("{resident}'s door reports OFFLINE"))?;
    }
    Ok(OpResult::Recorded)
}

pub(crate) fn record_rehearsal(c: &Connection, ctx: &Ctx, actor: &str, resident: &str, fingerprint: &str, evidence: &str) -> R<OpResult> {
    if actor != resident && actor != MICHAEL {
        return Err(rej(RejectCode::WrongIdentity, "rehearsal evidence is recorded by the door itself or Michael"));
    }
    c.execute(
        "INSERT INTO routes(resident, health, introduced, updated_at, release_fingerprint) VALUES (?1,'OFFLINE',0,?2,?3) \
         ON CONFLICT(resident) DO UPDATE SET release_fingerprint = excluded.release_fingerprint, updated_at = excluded.updated_at",
        params![resident, ctx.now, fingerprint],
    )?;
    let door: String = c
        .query_row("SELECT door FROM identities WHERE name = ?1", [resident], |r| r.get(0))
        .unwrap_or_else(|_| resident.to_string());
    c.execute(
        "INSERT INTO qualifications(resident, door, release_fingerprint, level, rehearsal_evidence, updated_at) \
         VALUES (?1,?2,?3,'REHEARSED',?4,?5) \
         ON CONFLICT(resident, release_fingerprint) DO UPDATE SET \
           level = CASE WHEN level IN ('UNAVAILABLE','REHEARSED') THEN 'REHEARSED' ELSE level END, \
           rehearsal_evidence = excluded.rehearsal_evidence, updated_at = excluded.updated_at",
        params![resident, door, fingerprint, evidence, ctx.now],
    )?;
    event(c, ctx.now, "REHEARSAL_RECORDED", actor, None, None, None, json!({
        "resident": resident, "fingerprint": fingerprint, "evidence": evidence}))?;
    Ok(OpResult::Recorded)
}

// ---------------------------------------------------------------------------------------
// entitled reads (§3.1 read, §2.5 index)
// ---------------------------------------------------------------------------------------

fn entitled(c: &Connection, actor: &str, ex: &ExRow) -> R<bool> {
    if actor == MICHAEL || ex.author == actor || ex.recipient.as_deref() == Some(actor) {
        return Ok(true);
    }
    let granted: i64 = c.query_row(
        "SELECT count(*) FROM grants WHERE exchange_id = ?1 AND resident_id = ?2",
        params![ex.id, actor], |r| r.get(0))?;
    if granted > 0 {
        return Ok(true);
    }
    Ok(invitation_active(c, &ex.thread, actor)?.is_some())
}

pub(crate) fn read(c: &Connection, _ctx: &Ctx, actor: &str, key: &str) -> R<OpResult> {
    let ex = exchange(c, key)?.ok_or_else(|| rej(RejectCode::UnknownExchange, format!("no item {key}")))?;
    if !entitled(c, actor, &ex)? {
        return Err(rej(RejectCode::NotEntitled, format!("{} is not visible to {actor}", ex.display)));
    }
    let events: Vec<(i64, String, String)> = {
        let mut st = c.prepare(
            "SELECT seq, kind, actor FROM events WHERE exchange_id = ?1 ORDER BY seq")?;
        let v = st.query_map([&ex.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        v
    };
    Ok(OpResult::Read {
        view: Box::new(ReadView {
            display: ex.display.clone(),
            kind: ex.kind.clone(),
            author: ex.author.clone(),
            recipient: ex.recipient.clone(),
            thread: ex.thread.clone(),
            state: ex.state.clone(),
            outcome: ex.outcome.clone(),
            return_disposition: ex.return_disposition.clone(),
            body: ex.body.clone(),
            body_sha256: ex.body_sha.clone(),
            accepted_at: ex.accepted_at,
            events,
        }),
    })
}

pub(crate) fn index(c: &Connection, _ctx: &Ctx, actor: &str, after_seq: i64) -> R<OpResult> {
    if actor != MICHAEL {
        return Err(rej(RejectCode::NotHuman, "the household index is Michael's private view"));
    }
    let entries: Vec<crate::adapters::IndexEntry> = {
        let mut st = c.prepare(
            "SELECT e.display, e.kind, e.author, e.recipient, e.thread, e.state, e.outcome, e.return_disposition, \
             e.condition, e.accepted_at, e.body_sha256, length(e.body), \
             (SELECT max(seq) FROM events v WHERE v.exchange_id = e.id) AS last_seq \
             FROM exchanges e WHERE (SELECT max(seq) FROM events v WHERE v.exchange_id = e.id) > ?1 \
             ORDER BY e.accepted_seq")?;
        let v = st
            .query_map([after_seq], |r| {
                Ok(crate::adapters::IndexEntry {
                    item: r.get(0)?,
                    kind: r.get(1)?,
                    author: r.get(2)?,
                    recipient: r.get(3)?,
                    thread: r.get(4)?,
                    state: r.get(5)?,
                    outcome: r.get(6)?,
                    return_disposition: r.get(7)?,
                    condition: r.get(8)?,
                    accepted_at: r.get(9)?,
                    body_sha256: r.get(10)?,
                    body_bytes: r.get(11)?,
                    version: r.get(12)?,
                    viewer_link: String::new(),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        v
    };
    let waiting_human: Vec<String> = {
        let mut st = c.prepare(
            "SELECT display FROM exchanges WHERE state = 'WAIT_HUMAN' \
             OR (state = 'RETURN_PENDING' AND id IN (SELECT source_exchange FROM returns WHERE destination = 'Michael' AND state = 'RETURN_READY')) \
             ORDER BY accepted_seq")?;
        let v = st.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        v
    };
    Ok(OpResult::Index { entries, waiting_human })
}

// ---------------------------------------------------------------------------------------
// commissioning turn creation (§5.6, §5.7) — Relay-internal, invoked by the
// application service under the charter, never by a resident operation.
// ---------------------------------------------------------------------------------------

fn campaign_gate(c: &Connection, ctx: &Ctx, resident: &str, kind: &str) -> R<String> {
    let fp = current_fingerprint(c, resident)?;
    let comm = &ctx.policy.commissioning;
    let existing: Option<(String, String, i64, Option<i64>, Option<i64>)> = c
        .query_row(
            "SELECT id, state, attempts, next_eligible_at, expires_at FROM campaigns \
             WHERE resident = ?1 AND kind = ?2 AND release_fingerprint = ?3 AND state = 'OPEN'",
            params![resident, kind, fp],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?;
    let (id, attempts, next_eligible, expires) = match existing {
        Some((id, _state, attempts, next_eligible, expires)) => (id, attempts, next_eligible, expires),
        None => {
            let id = crate::ids::new_id("cp");
            c.execute(
                "INSERT INTO campaigns(id, kind, resident, door, release_fingerprint, state, expires_at) \
                 VALUES (?1,?2,?3,?4,?5,'OPEN',?6)",
                params![id, kind, resident,
                        c.query_row("SELECT door FROM identities WHERE name = ?1", [resident], |r| r.get::<_, String>(0))
                            .unwrap_or_else(|_| resident.to_string()),
                        fp, ctx.now + comm.campaign_lifetime_hours as i64 * crate::clock::HOUR],
            )?;
            (id, 0, None, Some(ctx.now + comm.campaign_lifetime_hours as i64 * crate::clock::HOUR))
        }
    };
    if let Some(exp) = expires {
        if ctx.now >= exp {
            c.execute("UPDATE campaigns SET state = 'EXPIRED' WHERE id = ?1", [&id])?;
            return Err(rej(RejectCode::CampaignExhausted, format!(
                "the {kind} campaign for {resident} expired after {} attempts; it is DIAGNOSTIC_INCOMPLETE / QUALIFICATION_STALLED and no further automatic attempt is permitted for this release", attempts)));
        }
    }
    if attempts >= comm.maximum_attempts_per_campaign as i64 {
        c.execute("UPDATE campaigns SET state = 'STALLED' WHERE id = ?1", [&id])?;
        incident(c, ctx.now, resident, "QUALIFICATION_STALLED",
                 &format!("{resident}'s {kind} campaign exhausted {} attempts", attempts))?;
        return Err(rej(RejectCode::CampaignExhausted, format!(
            "the {kind} campaign for {resident} used all {} attempts for this release fingerprint", comm.maximum_attempts_per_campaign)));
    }
    if let Some(next) = next_eligible {
        if ctx.now < next {
            return Err(rej(RejectCode::CampaignExhausted, format!(
                "the {kind} campaign for {resident} is not eligible again until {next} (bounded retry delays, §5.7)")));
        }
    }
    // diagnostic start ceiling: 8 admitted diagnostic legs per resident per rolling day,
    // counted from the starts the dispatcher actually reserved (§2.2).
    let diag_starts: i64 = c.query_row(
        "SELECT count(*) FROM starts s JOIN grants g ON g.id = s.grant_id \
         WHERE s.resident = ?1 AND g.purpose IN ('CHECK','PROBE','INTRO') AND s.at > ?2",
        params![resident, ctx.now - crate::clock::HOUR * 24], |r| r.get(0))?;
    if diag_starts >= comm.maximum_diagnostic_starts_per_resident_per_rolling_day as i64 {
        return Err(rej(RejectCode::CampaignExhausted, format!(
            "{resident} already used {diag_starts} diagnostic starts in the rolling day (maximum {})",
            comm.maximum_diagnostic_starts_per_resident_per_rolling_day)));
    }
    let delay_min = comm.retry_delays_minutes.get(attempts as usize).copied().unwrap_or(0) as i64;
    c.execute(
        "UPDATE campaigns SET attempts = attempts + 1, \
         first_attempt_at = COALESCE(first_attempt_at, ?2), last_attempt_at = ?2, \
         next_eligible_at = ?3, diagnostic_starts = diagnostic_starts + 1 WHERE id = ?1",
        params![id, ctx.now, ctx.now + delay_min * crate::clock::MINUTE],
    )?;
    Ok(id)
}

pub(crate) fn queue_intro(c: &Connection, ctx: &Ctx, resident: &str) -> R<String> {
    if !ctx.policy.is_resident(resident) || resident == MICHAEL {
        return Err(rej(RejectCode::InvalidOperation, format!("{resident} does not take a founding introduction turn")));
    }
    let introduced: i64 = c
        .query_row("SELECT introduced FROM routes WHERE resident = ?1", [resident], |r| r.get(0))
        .optional()?
        .unwrap_or(0);
    if introduced == 1 {
        return Err(rej(RejectCode::InvalidOperation, format!("{resident}'s introduction is already recorded; it is never repeated")));
    }
    let pending: Option<String> = c
        .query_row(
            "SELECT display FROM turns WHERE resident = ?1 AND purpose = 'INTRO' AND state IN ('READY','GRANTED','ENTERED','RECEIVED')",
            [resident], |r| r.get(0))
        .optional()?;
    if let Some(d) = pending {
        return Ok(d);
    }
    let (_id, display) = queue_turn(c, ctx, Purpose::Intro, resident, None, None, ctx.now, None, None)?;
    event(c, ctx.now, "INTRO_QUEUED", RELAY, None, None, None, json!({
        "resident": resident, "turn": display,
        "note": "Relay's founding introduction; no written reply is required (§5.6)"}))?;
    Ok(display)
}

pub(crate) fn queue_check(c: &Connection, ctx: &Ctx, resident: &str) -> R<String> {
    if !ctx.policy.is_resident(resident) || resident == MICHAEL {
        return Err(rej(RejectCode::InvalidOperation, format!("{resident} does not take CHECK turns")));
    }
    campaign_gate(c, ctx, resident, "TECHNICAL")?;
    let (_id, display) = queue_turn(c, ctx, Purpose::Check, resident, None, None, ctx.now, None, None)?;
    event(c, ctx.now, "CHECK_QUEUED", RELAY, None, None, None, json!({
        "resident": resident, "turn": display,
        "note": "purpose-restricted technical verification (§5.6); grants no general sending authority"}))?;
    Ok(display)
}

pub(crate) fn queue_probe(c: &Connection, ctx: &Ctx, resident: &str, to: &str, fixture: &[u8]) -> R<String> {
    check_body(fixture)?;
    if resident == to {
        return Err(rej(RejectCode::SelfAddress, "a diagnostic cannot be addressed to its own submitter"));
    }
    campaign_gate(c, ctx, resident, "DIAGNOSTIC")?;
    let n = next_counter(c, "thread_seq")?;
    let thread = format!("diagnostic-{n:04}");
    c.execute("INSERT INTO threads(id, opener, created_seq) VALUES (?1,?2,?3)", params![thread, RELAY, n])?;
    let fixture_ex = create_exchange(c, ctx, "DIAGNOSTIC", RELAY, Some(to), &thread, None, fixture, None)?;
    let (_id, display) = queue_turn(c, ctx, Purpose::Probe, resident, Some(&fixture_ex.id), None, ctx.now, None, None)?;
    event(c, ctx.now, "PROBE_QUEUED", RELAY, Some(&fixture_ex.id), None, None, json!({
        "submitter": resident, "respondent": to, "turn": display, "fixture": fixture_ex.display,
        "note": "openly labelled delivery diagnostic (§6.3); no household business effect"}))?;
    Ok(display)
}
