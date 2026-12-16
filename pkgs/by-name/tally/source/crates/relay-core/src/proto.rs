//! Claim/grant protocol transitions (design §3.3–§3.9) and charter loop guards (§2.3).
//!
//! Every function here runs inside a single-writer `BEGIN IMMEDIATE` transaction opened
//! by `Relay`; a returned `Err` rolls the whole transition back.
use crate::clock::fmt_local;
use crate::ids::{new_id, random_hex, sha256_hex};
use crate::material::{render, MaterialSpec};
use crate::model::{condition, outcome, rstate, xkind, xstate, Purpose, RELAY};
use crate::ops::*;
use crate::policy::Policy;
use crate::relay::RelayError;
use crate::rows::*;
use chrono::{Duration, TimeZone, Utc};
use chrono_tz::Tz;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;

pub(crate) struct Ctx<'a> {
    pub policy: &'a Policy,
    pub now: i64,
    pub generation: i64,
    pub tz: Tz,
}

pub const MAX_BODY: usize = 64 * 1024;

pub const COMPOSE_PROMPT: &str = "This is a composing opportunity offered by Relay under its charter.\n\
It contains no requests from other residents.\n\
You may open a thread and submit up to three letters of your own.\n\
An empty composing turn may end immediately.\n";

pub(crate) fn rej(code: RejectCode, detail: impl Into<String>) -> RelayError {
    RelayError::Rejected(Rejection { code, detail: detail.into() })
}

pub(crate) fn check_body(body: &[u8]) -> R<()> {
    if body.len() > MAX_BODY {
        return Err(rej(
            RejectCode::TooLarge,
            format!(
                "letter is {} bytes; the room accepts UTF-8 letters up to 64 KiB. Larger material must be \
                 submitted as a separately identified attachment. Relay never silently truncates correspondence.",
                body.len()
            ),
        ));
    }
    if std::str::from_utf8(body).is_err() {
        return Err(rej(RejectCode::NotUtf8, "the room accepts UTF-8 letters only"));
    }
    Ok(())
}

pub(crate) fn valid_thread_id(t: &str) -> bool {
    !t.is_empty() && t.len() <= 64 && t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

// ---------------------------------------------------------------------------------------
// creation helpers
// ---------------------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub(crate) fn queue_turn(
    c: &Connection,
    ctx: &Ctx,
    purpose: Purpose,
    resident: &str,
    exchange_id: Option<&str>,
    return_id: Option<&str>,
    eligible_at: i64,
    expires_at: Option<i64>,
    window_key: Option<&str>,
) -> R<(String, String)> {
    let n = next_counter(c, "turn")?;
    let seq = next_counter(c, "ready_seq")?;
    let id = new_id("tu");
    let display = format!("T-{n:04}");
    c.execute(
        "INSERT INTO turns(id, display, purpose, exchange_id, return_id, resident, ready_seq, ready_at, \
         next_eligible_at, state, presentations, expires_at, window_key) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'READY',0,?10,?11)",
        params![id, display, purpose.as_str(), exchange_id, return_id, resident, seq, ctx.now, eligible_at,
                expires_at, window_key],
    )?;
    event(c, ctx.now, "TURN_READY", RELAY, exchange_id, Some(&id), None,
          json!({"turn": display, "purpose": purpose, "resident": resident, "ready_seq": seq}))?;
    Ok((id, display))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn create_exchange(
    c: &Connection,
    ctx: &Ctx,
    kind: &str,
    author: &str,
    recipient: Option<&str>,
    thread: &str,
    parent: Option<&ExRow>,
    body: &[u8],
    created_by_grant: Option<&str>,
) -> R<ExRow> {
    let n = next_counter(c, "exchange")?;
    let display = format!("R-{n:04}");
    let id = new_id("ex");
    let (root_id, depth, deadline) = match parent {
        Some(p) => (p.root_id.clone(), if kind == xkind::REQUEST { p.depth + 1 } else { p.depth }, p.root_deadline),
        None => (id.clone(), 1, ctx.now + ctx.policy.root_lifetime_ms()),
    };
    let state = if recipient.is_some() { xstate::QUEUED } else { xstate::NEEDS_ADDRESS };
    let sha = sha256_hex(body);
    c.execute(
        "INSERT INTO exchanges(id, display, kind, author, recipient, thread, root_id, parent_id, depth, body, \
         body_sha256, state, accepted_seq, accepted_at, root_deadline, created_by_grant) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,0,?13,?14,?15)",
        params![id, display, kind, author, recipient, thread, root_id, parent.map(|p| p.id.clone()), depth, body,
                sha, state, ctx.now, deadline, created_by_grant],
    )?;
    let seq = event(c, ctx.now, "ACCEPTED", author, Some(&id), None, created_by_grant, json!({
        "item": display, "kind": kind, "author": author, "recipient": recipient, "thread": thread,
        "body_sha256": sha, "bytes": body.len(), "parent": parent.map(|p| p.display.clone()), "depth": depth,
    }))?;
    c.execute("UPDATE exchanges SET accepted_seq = ?2 WHERE id = ?1", params![id, seq])?;
    if recipient.is_none() {
        event(c, ctx.now, "NEEDS_ADDRESS", RELAY, Some(&id), None, None, json!({
            "item": display,
            "note": "durable draft without one valid recipient; potential recipients cannot see it",
        }))?;
    }
    Ok(exchange(c, &id)?.expect("just inserted"))
}

/// Insert one outbox action. The unique action key makes repeated scans idempotent (§3.3).
pub(crate) fn insert_action(
    c: &Connection,
    ctx: &Ctx,
    kind: ActionKind,
    g: &GrantRow,
    material: Option<Material>,
    reason: Option<&str>,
) -> R<String> {
    let key = format!("{kind:?}:{}", g.id).to_lowercase();
    if let Some(id) = c
        .query_row("SELECT id FROM outbox WHERE action_key = ?1", [&key], |r| r.get::<_, String>(0))
        .optional()?
    {
        return Ok(id);
    }
    let n = next_counter(c, "action")?;
    let id = format!("DA-{n:04}");
    let relay_item = match &g.exchange_id {
        Some(e) => exchange(c, e)?.map(|x| x.display),
        None => Some(turn(c, &g.turn_id)?.display),
    };
    let action = DeliveryAction {
        action_id: id.clone(),
        kind,
        grant_id: g.id.clone(),
        grant_display: g.display.clone(),
        resident: g.resident.clone(),
        purpose: g.purpose,
        relay_item,
        nonce: (kind == ActionKind::Deliver).then(|| g.nonce.clone()),
        writer_generation: ctx.generation,
        material,
        reason: reason.map(str::to_string),
    };
    let kind_s = match kind {
        ActionKind::Deliver => "DELIVER",
        ActionKind::Terminate => "TERMINATE",
        ActionKind::Revoke => "REVOKE",
    };
    // The outbox is routed per resident identity: the door service authenticates as the
    // resident and pulls only its own actions, even where several residents share one
    // physical door (production: Puck and Slork both ride the XDDD door). The physical
    // door binding stays on the grant and the identities record.
    c.execute(
        "INSERT INTO outbox(id, action_key, kind, door, grant_id, payload, state, created_at) \
         VALUES (?1,?2,?3,?4,?5,?6,'PENDING',?7)",
        params![id, key, kind_s, g.resident, g.id, serde_json::to_string(&action).unwrap(), ctx.now],
    )?;
    event(c, ctx.now, "OUTBOX_ACTION", RELAY, g.exchange_id.as_deref(), Some(&g.turn_id), Some(&g.id),
          json!({"action": id, "kind": kind_s, "door": g.door, "grant": g.display, "reason": reason}))?;
    Ok(id)
}

// ---------------------------------------------------------------------------------------
// material
// ---------------------------------------------------------------------------------------

fn h(k: &str, v: impl Into<String>) -> (String, String) {
    (k.to_string(), v.into())
}

pub(crate) fn material_for(c: &Connection, ctx: &Ctx, t: &TurnRow, grant_display: &str) -> R<Material> {
    let file_name = format!("{grant_display}.md");
    let ex = match &t.exchange_id {
        Some(e) => exchange(c, e)?,
        None => None,
    };
    let base = |item: &str| vec![h("relay_item", item), h("grant_display", grant_display), h("purpose", t.purpose.as_str())];
    let spec = match t.purpose {
        Purpose::Compose => {
            let mut hs = base(&t.display);
            hs.push(h("from", RELAY));
            hs.push(h("to", t.resident.clone()));
            if let Some(w) = &t.window_key {
                hs.push(h("window", w.clone()));
            }
            if let Some(e) = t.expires_at {
                hs.push(h("window_closes", fmt_local(e, ctx.tz)));
            }
            hs.push(h("submissions_allowed", ctx.policy.autonomous_turns.maximum_submissions_per_window.to_string()));
            MaterialSpec { file_name, headers: hs, heading: "Composing opportunity".into(), body: COMPOSE_PROMPT.as_bytes().to_vec() }
        }
        Purpose::Work => {
            let ex = ex.expect("work turn has an exchange");
            let mut hs = base(&ex.display);
            // A diagnostic child preserves both attributions (§6.3): Relay authored the
            // fixture text; the probe resident submitted it.
            let parent_is_diagnostic = match &ex.parent_id {
                Some(p) => exchange(c, p)?.map(|p| p.kind == "DIAGNOSTIC").unwrap_or(false),
                None => false,
            };
            if parent_is_diagnostic {
                hs.push(h("text_author", RELAY));
                if let Some(gr) = &ex.created_by_grant {
                    if let Some(g) = grant(c, gr)? {
                        hs.push(h("submitted_by", g.resident.clone()));
                    }
                }
            }
            hs.push(h("from", ex.author.clone()));
            hs.push(h("to", ex.recipient().to_string()));
            hs.push(h("thread", ex.thread.clone()));
            hs.push(h("depth", ex.depth.to_string()));
            if let Some(p) = &ex.parent_id {
                if let Some(p) = exchange(c, p)? {
                    hs.push(h("consulted_for", p.display));
                }
            }
            MaterialSpec { file_name, headers: hs, heading: "Original correspondence".into(), body: ex.body }
        }
        Purpose::Clarification => {
            let q = ex.expect("clarification turn has an exchange");
            let mut hs = base(&q.display);
            hs.push(h("from", q.author.clone()));
            hs.push(h("to", q.recipient().to_string()));
            hs.push(h("thread", q.thread.clone()));
            if let Some(p) = &q.parent_id {
                if let Some(p) = exchange(c, p)? {
                    hs.push(h("concerning", p.display));
                }
            }
            MaterialSpec { file_name, headers: hs, heading: format!("Clarification requested by {}", q.author), body: q.body }
        }
        Purpose::Resume => {
            let ex = ex.expect("resume turn has an exchange");
            let mut hs = base(&ex.display);
            hs.push(h("to", t.resident.clone()));
            hs.push(h("thread", ex.thread.clone()));
            match &t.return_id {
                Some(rid) => {
                    let ret = return_row(c, rid)?.expect("return");
                    let src = exchange(c, &ret.source_exchange)?.expect("return source");
                    hs.push(h("from", src.recipient().to_string()));
                    hs.push(h("return_item", src.display.clone()));
                    hs.push(h("return_outcome", ret.outcome.clone()));
                    if let Some(n) = &ret.relay_note {
                        hs.push(h("relay_note", n.clone()));
                    }
                    let heading = if src.kind == xkind::CLARIFICATION {
                        format!("Answer to your clarification from {}", src.recipient())
                    } else {
                        format!("Return from {}", src.recipient())
                    };
                    MaterialSpec { file_name, headers: hs, heading, body: ret.body }
                }
                None => {
                    hs.push(h("from", RELAY));
                    hs.push(h("relay_note", "your single timed yield has elapsed; this is your resumption"));
                    MaterialSpec { file_name, headers: hs, heading: "Your recorded blocker".into(), body: ex.blocker.clone().unwrap_or_default() }
                }
            }
        }
        Purpose::Result => {
            let ex = ex.expect("result turn has an exchange");
            let ret = return_row(c, t.return_id.as_deref().expect("result turn has a return"))?.expect("return");
            let mut hs = base(&ex.display);
            hs.push(h("from", ex.recipient().to_string()));
            hs.push(h("to", ex.author.clone()));
            hs.push(h("thread", ex.thread.clone()));
            hs.push(h("outcome", ret.outcome.clone()));
            if let Some(n) = &ret.relay_note {
                hs.push(h("relay_note", n.clone()));
            }
            MaterialSpec { file_name, headers: hs, heading: format!("Answer from {}", ex.recipient()), body: ret.body }
        }
        Purpose::Intro => {
            // The founding introduction (§5.6). Its text is installed with the charter
            // (meta 'intro_text'); the fallback is the design's text with the working name.
            let text: String = c
                .query_row("SELECT value FROM meta WHERE key = 'intro_text'", [], |r| r.get(0))
                .optional()?
                .unwrap_or_else(|| crate::prod::DEFAULT_INTRO_TEXT.to_string());
            let mut hs = base(&t.display);
            hs.push(h("from", RELAY));
            hs.push(h("to", t.resident.clone()));
            MaterialSpec { file_name, headers: hs, heading: "Introduction".into(), body: text.into_bytes() }
        }
        Purpose::Check => {
            // The deterministic technical challenge (§5.6): the gate returns this exact
            // digest through its signed echo. No model response is required or used.
            let challenge = format!(
                "RELAY TECHNICAL CHECK\nresident: {}\nturn: {}\nThis is a service-level verification of the delivery path. \
                 It requires no written reply and carries no household business.",
                t.resident, t.display);
            let mut hs = base(&t.display);
            hs.push(h("from", RELAY));
            hs.push(h("to", t.resident.clone()));
            MaterialSpec { file_name, headers: hs, heading: "Technical check".into(), body: challenge.into_bytes() }
        }
        Purpose::Probe => {
            let fixture = ex.expect("probe turn has a fixture exchange");
            let mut hs = base(&fixture.display);
            hs.push(h("text_author", RELAY));
            hs.push(h("submitted_by", t.resident.clone()));
            hs.push(h("to", fixture.recipient().to_string()));
            hs.push(h("thread", fixture.thread.clone()));
            MaterialSpec { file_name, headers: hs, heading: "Relay delivery diagnostic".into(), body: fixture.body }
        }
    };
    Ok(render(spec))
}

// ---------------------------------------------------------------------------------------
// dispatcher (design §3.3)
// ---------------------------------------------------------------------------------------

/// Grant the head of one resident's FIFO if every condition holds. Returns the grant display.
pub(crate) fn dispatch_resident(c: &Connection, ctx: &Ctx, resident: &str) -> R<Option<String>> {
    let p = ctx.policy;
    // check current writer generation
    let gen: i64 = c.query_row("SELECT generation FROM writer_epoch WHERE id = 1", [], |r| r.get(0))?;
    if gen != ctx.generation {
        return Err(RelayError::Invalid(format!("writer generation {} superseded by {gen}", ctx.generation)));
    }
    // Michael's door is the human queue (no grants, §4.5) and Relay never grants itself.
    if resident == crate::prod::MICHAEL || resident == RELAY {
        return Ok(None);
    }
    // check route capability
    let route: Option<(String, i64)> = c
        .query_row("SELECT health, introduced FROM routes WHERE resident = ?1", [resident], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    let introduced = match route {
        Some((h, intro)) if h == "READY" => intro,
        _ => return Ok(None),
    };
    // check no live grant for resident
    let live: i64 = c.query_row(
        "SELECT count(*) FROM grants WHERE resident_id = ?1 AND released_at IS NULL", [resident], |r| r.get(0))?;
    if live > 0 {
        return Ok(None);
    }
    // select earliest eligible ready turn for resident
    let head = {
        let mut st = c.prepare(&format!(
            "SELECT {TURN_COLS} FROM turns WHERE resident = ?1 AND state = 'READY' \
             AND next_eligible_at <= ?2 AND (expires_at IS NULL OR expires_at > ?2) ORDER BY ready_seq LIMIT 1"))?;
        st.query_row(params![resident, ctx.now], TurnRow::from_row).optional()?
    };
    let Some(t) = head else { return Ok(None) };
    // introduction evidence (§3.3): business waits until the door's introduction is
    // recorded — except the INTRO turn itself. A guest's eligibility is its active
    // invitation to the head turn's thread (§2.4) instead of an introduction.
    if t.purpose != Purpose::Intro {
        if ctx.policy.is_guest(resident) || crate::prod::is_enrolled_guest(c, resident)? {
            let invited = match &t.exchange_id {
                Some(e) => match exchange(c, e)? {
                    Some(ex) => crate::prod::invitation_active(c, &ex.thread, resident)?.is_some(),
                    None => false,
                },
                None => false,
            };
            if !invited {
                return Ok(None);
            }
        } else if introduced != 1 {
            return Ok(None);
        }
    }
    // check no unresolved execution fence for resident
    let fenced: Option<String> = c
        .query_row("SELECT grant_id FROM execution_fences WHERE resident = ?1", [resident], |r| r.get(0))
        .optional()?;
    if fenced.is_some() {
        if t.condition.as_deref() != Some(condition::QUARANTINED) {
            c.execute("UPDATE turns SET condition = 'QUARANTINED' WHERE id = ?1", [&t.id])?;
            event(c, ctx.now, "QUARANTINE_WAIT", RELAY, t.exchange_id.as_deref(), Some(&t.id), None,
                  json!({"turn": t.display, "resident": resident,
                         "note": "an unresolved previous execution fences this door; work remains queued"}))?;
        }
        return Ok(None);
    }
    // check no live grant for the exchange
    if let Some(e) = &t.exchange_id {
        let live_ex: i64 = c.query_row(
            "SELECT count(*) FROM grants WHERE exchange_id = ?1 AND released_at IS NULL", [e], |r| r.get(0))?;
        if live_ex > 0 {
            return Ok(None);
        }
    }
    // check household limits: autonomous start interval and rolling-day allowance
    let last: Option<i64> = c.query_row("SELECT max(at) FROM starts WHERE resident = ?1", [resident], |r| r.get(0))?;
    let (count, oldest): (i64, Option<i64>) = c.query_row(
        "SELECT count(*), min(at) FROM starts WHERE resident = ?1 AND at > ?2",
        params![resident, ctx.now - crate::clock::HOUR * 24],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut wait: Option<(i64, &str)> = None;
    if let Some(l) = last {
        if ctx.now < l + p.min_start_interval_ms() {
            wait = Some((l + p.min_start_interval_ms(), "minimum_start_interval_seconds"));
        }
    }
    if count >= p.autonomous_turns.maximum_starts_per_rolling_day as i64 {
        let until = oldest.unwrap_or(ctx.now) + crate::clock::HOUR * 24;
        if wait.map_or(true, |(w, _)| until > w) {
            wait = Some((until, "maximum_starts_per_rolling_day"));
        }
    }
    if let Some((until, why)) = wait {
        if t.condition.as_deref() != Some(condition::RATE_WAIT) {
            c.execute("UPDATE turns SET condition = 'RATE_WAIT' WHERE id = ?1", [&t.id])?;
            event(c, ctx.now, "RATE_WAIT", RELAY, t.exchange_id.as_deref(), Some(&t.id), None,
                  json!({"turn": t.display, "resident": resident, "limit": why, "eligible_at": until,
                         "starts_in_rolling_day": count}))?;
        }
        return Ok(None);
    }
    // check thread scope
    if let Some(e) = &t.exchange_id {
        let closed: i64 = c.query_row(
            "SELECT t.closed FROM threads t JOIN exchanges e ON e.thread = t.id WHERE e.id = ?1", [e], |r| r.get(0))?;
        if closed != 0 {
            return Ok(None);
        }
    }
    // assign grant ID, generation and one-use entry nonce; bind to resident, door, turn
    let n = next_counter(c, "grant")?;
    let display = format!("G-{n:04}");
    let gid = new_id("gr");
    let nonce = random_hex(16);
    let material = material_for(c, ctx, &t, &display)?;
    let door: String = c.query_row("SELECT door FROM identities WHERE name = ?1", [resident], |r| r.get(0))?;
    c.execute(
        "INSERT INTO grants(id, display, turn_id, exchange_id, resident_id, door, purpose, writer_generation, \
         entry_nonce, nonce_state, authority, material_file_sha256, material_body_sha256, granted_at) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'UNUSED','LIVE',?10,?11,?12)",
        params![gid, display, t.id, t.exchange_id, resident, door, t.purpose.as_str(), ctx.generation, nonce,
                material.file_sha256, material.body_sha256, ctx.now],
    )?;
    c.execute("UPDATE turns SET state = 'GRANTED', condition = NULL WHERE id = ?1", [&t.id])?;
    match t.purpose {
        Purpose::Work | Purpose::Resume | Purpose::Clarification => {
            c.execute("UPDATE exchanges SET state = 'ACTIVE', condition = NULL WHERE id = ?1", [&t.exchange_id])?;
        }
        Purpose::Result => {
            c.execute("UPDATE returns SET state = 'RETURN_GRANTED' WHERE id = ?1", [&t.return_id])?;
        }
        Purpose::Compose | Purpose::Intro | Purpose::Check | Purpose::Probe => {}
    }
    // reserve the relevant wake allowance
    c.execute("INSERT INTO starts(resident, at, grant_id) VALUES (?1,?2,?3)", params![resident, ctx.now, gid])?;
    let g = grant(c, &gid)?.expect("just inserted");
    event(c, ctx.now, "GRANTED", RELAY, t.exchange_id.as_deref(), Some(&t.id), Some(&gid), json!({
        "grant": display, "generation": ctx.generation, "turn": t.display, "purpose": t.purpose,
        "resident": resident, "door": door, "file_sha256": material.file_sha256, "body_sha256": material.body_sha256,
        "permitted": t.purpose.permitted_tools(),
    }))?;
    if t.purpose == Purpose::Result {
        event(c, ctx.now, "RETURN_GRANTED", RELAY, t.exchange_id.as_deref(), Some(&t.id), Some(&gid),
              json!({"grant": display, "destination": resident}))?;
    }
    // insert one delivery action in the outbox
    insert_action(c, ctx, ActionKind::Deliver, &g, Some(material), None)?;
    Ok(Some(display))
}

// ---------------------------------------------------------------------------------------
// room operations
// ---------------------------------------------------------------------------------------

pub(crate) fn apply(c: &Connection, ctx: &Ctx, actor: &str, op: &RoomOp) -> R<OpResult> {
    match op {
        RoomOp::AckAction { action_id, evidence } => ack_action(c, ctx, actor, action_id, evidence),
        RoomOp::Enter { grant_id, nonce, runtime_id } => enter(c, ctx, actor, grant_id, nonce, runtime_id),
        RoomOp::Receipt { grant_id, runtime_id, file_sha256, body_sha256, installation_ref } => {
            receipt(c, ctx, actor, grant_id, runtime_id, file_sha256, body_sha256, installation_ref)
        }
        RoomOp::Terminated { grant_id, runtime_id, installed, reply } => {
            terminated(c, ctx, actor, grant_id, runtime_id, *installed, reply)
        }
        RoomOp::Tool { grant_id, runtime_id, call } => tool(c, ctx, actor, grant_id, runtime_id, call),
        RoomOp::Invite { thread, guest } => crate::prod::invite(c, ctx, actor, thread, guest),
        RoomOp::Revoke { thread, guest } => crate::prod::revoke(c, ctx, actor, thread, guest),
        RoomOp::CloseThread { thread } => crate::prod::close_thread(c, ctx, actor, thread),
        RoomOp::Withdraw { exchange } => crate::prod::withdraw(c, ctx, actor, exchange),
        RoomOp::HumanSend { thread, to, body } => crate::prod::human_send(c, ctx, actor, thread, to, body),
        RoomOp::HumanAddress { exchange, to } => crate::prod::human_address(c, ctx, actor, exchange, to),
        RoomOp::HumanAnswer { exchange, unavailable, body } => {
            crate::prod::human_answer(c, ctx, actor, exchange, *unavailable, body)
        }
        RoomOp::HumanDeposit { exchange, index_ref } => crate::prod::human_deposit(c, ctx, actor, exchange, index_ref),
        RoomOp::GateEcho { grant_id, runtime_id, input_sha256, installation_ref } => {
            crate::prod::gate_echo(c, ctx, actor, grant_id, runtime_id, input_sha256, installation_ref)
        }
        RoomOp::RouteHealth { resident, health } => crate::prod::route_health(c, ctx, actor, resident, health),
        RoomOp::RecordRehearsal { resident, fingerprint, evidence } => {
            crate::prod::record_rehearsal(c, ctx, actor, resident, fingerprint, evidence)
        }
        RoomOp::Read { exchange } => crate::prod::read(c, ctx, actor, exchange),
        RoomOp::Index { after_seq } => crate::prod::index(c, ctx, actor, *after_seq),
        _ => Err(rej(RejectCode::InvalidOperation, "not a command operation")),
    }
}

pub(crate) fn grant_for(c: &Connection, actor: &str, key: &str) -> R<GrantRow> {
    let g = grant(c, key)?.ok_or_else(|| rej(RejectCode::NoSuchGrant, format!("no grant {key}")))?;
    if g.resident != actor {
        return Err(rej(
            RejectCode::WrongIdentity,
            format!("grant {} is bound to {}; {actor} cannot redeem or act on it", g.display, g.resident),
        ));
    }
    Ok(g)
}

fn ack_action(c: &Connection, ctx: &Ctx, actor: &str, action_id: &str, ev: &ActionEvidence) -> R<OpResult> {
    let row: Option<(String, String, String, String)> = c
        .query_row("SELECT kind, door, grant_id, state FROM outbox WHERE id = ?1", [action_id],
                   |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()?;
    let (kind, door, grant_id, state) = row.ok_or_else(|| rej(RejectCode::NoSuchAction, action_id.to_string()))?;
    if door != actor {
        return Err(rej(RejectCode::WrongIdentity, format!("action {action_id} belongs to {door}")));
    }
    let ok = OpResult::Acked { action_id: action_id.to_string() };
    if state == "ACKED" {
        return Ok(ok);
    }
    c.execute("UPDATE outbox SET state = 'ACKED', acked_at = ?2, evidence = ?3 WHERE id = ?1",
              params![action_id, ctx.now, serde_json::to_string(ev).unwrap()])?;
    let g = grant(c, &grant_id)?.expect("outbox grant");
    let (ex, tu, gr) = (g.exchange_id.as_deref(), Some(g.turn_id.as_str()), Some(g.id.as_str()));
    match kind.as_str() {
        "DELIVER" => {
            if state == "SUPERSEDED" || g.released_at.is_some() {
                event(c, ctx.now, "STALE_DELIVERY_ACK", actor, ex, tu, gr, json!({
                    "action": action_id, "grant": g.display,
                    "note": "grant was revoked before this acknowledgement; its revoke action closes the local admission"}))?;
                return Ok(ok);
            }
            if let (Some(fs), Some(bs)) = (&ev.staged_file_sha256, &ev.staged_body_sha256) {
                let verified = *fs == g.file_sha && *bs == g.body_sha;
                event(c, ctx.now, if verified { "FILE_STAGED" } else { "FILE_STAGE_MISMATCH" }, actor, ex, tu, gr, json!({
                    "grant": g.display, "file_sha256": fs, "body_sha256": bs, "digest_verified": verified,
                    "staged_ref": ev.staged_ref}))?;
                if !verified {
                    c.execute("UPDATE turns SET presentations = presentations + 1 WHERE id = ?1", [&g.turn_id])?;
                    failed_presentation(c, ctx, &g, "STAGED_DIGEST_MISMATCH")?;
                    return Ok(ok);
                }
            }
            c.execute("UPDATE turns SET presentations = presentations + 1 WHERE id = ?1", [&g.turn_id])?;
            match &ev.wake {
                WakeOutcome::Submitted { wake_ref } => {
                    c.execute("UPDATE grants SET presented_at = ?2 WHERE id = ?1", params![g.id, ctx.now])?;
                    event(c, ctx.now, "WAKE_SUBMITTED", actor, ex, tu, gr, json!({
                        "grant": g.display, "wake_ref": wake_ref, "interface": g.door}))?;
                }
                WakeOutcome::Ambiguous => {
                    c.execute("UPDATE grants SET presented_at = ?2 WHERE id = ?1", params![g.id, ctx.now])?;
                    c.execute("UPDATE turns SET condition = 'DELIVERY_UNCERTAIN' WHERE id = ?1", [&g.turn_id])?;
                    event(c, ctx.now, "WAKE_AMBIGUOUS", actor, ex, tu, gr, json!({
                        "grant": g.display,
                        "note": "the gate cannot establish whether the wake left; Relay will not repeat it blindly"}))?;
                }
                WakeOutcome::Failed { reason } => {
                    event(c, ctx.now, "WAKE_FAILED", actor, ex, tu, gr, json!({"grant": g.display, "reason": reason}))?;
                    failed_presentation(c, ctx, &g, "WAKE_FAILED")?;
                }
                WakeOutcome::NotApplicable => {
                    event(c, ctx.now, "NOT_WOKEN", actor, ex, tu, gr, json!({"grant": g.display, "note": ev.note}))?;
                    failed_presentation(c, ctx, &g, "NOT_WOKEN")?;
                }
            }
        }
        "TERMINATE" => {
            event(c, ctx.now, "TERMINATE_ACKED", actor, ex, tu, gr, json!({"action": action_id, "grant": g.display}))?;
        }
        _ => {
            event(c, ctx.now, "REVOKE_ACKED", actor, ex, tu, gr, json!({"action": action_id, "grant": g.display}))?;
        }
    }
    Ok(ok)
}

fn admitted(ctx: &Ctx, g: &GrantRow, entered_at: i64) -> OpResult {
    OpResult::Admitted {
        grant_id: g.id.clone(),
        purpose: g.purpose,
        permitted: g.purpose.permitted_tools().iter().map(|s| s.to_string()).collect(),
        expires_at: entered_at + ctx.policy.max_execution_ms(),
    }
}

fn enter(c: &Connection, ctx: &Ctx, actor: &str, grant_id: &str, nonce: &str, runtime_id: &str) -> R<OpResult> {
    let g = grant_for(c, actor, grant_id)?;
    match g.nonce_state.as_str() {
        "REDEEMED" if g.runtime_id.as_deref() == Some(runtime_id) => {
            // A repeated admission request from the same runtime recovers its acknowledgement.
            return Ok(admitted(ctx, &g, g.entered_at.unwrap_or(ctx.now)));
        }
        "REDEEMED" => {
            return Err(rej(RejectCode::NonceUsed, format!(
                "grant {} was already redeemed by runtime {}; a second runtime cannot enter",
                g.display, g.runtime_id.as_deref().unwrap_or("?"))));
        }
        "REVOKED" => {
            return Err(rej(RejectCode::NonceRevoked, format!(
                "the entry nonce for grant {} was revoked; a delayed invocation cannot enter", g.display)));
        }
        _ => {}
    }
    if nonce != g.nonce {
        return Err(rej(RejectCode::BadNonce, format!("entry nonce does not match grant {}", g.display)));
    }
    if g.released_at.is_some() || g.authority != "LIVE" {
        return Err(rej(RejectCode::GrantNotLive, format!("grant {} is not live", g.display)));
    }
    if g.generation != ctx.generation {
        return Err(rej(RejectCode::StaleGeneration, format!(
            "grant {} was issued by writer generation {}, current is {}", g.display, g.generation, ctx.generation)));
    }
    let fence: Option<String> = c
        .query_row("SELECT grant_id FROM execution_fences WHERE resident = ?1", [actor], |r| r.get(0))
        .optional()?;
    if fence.is_some() {
        return Err(rej(RejectCode::Fenced, format!("{actor} has an unresolved execution fence")));
    }
    c.execute(
        "UPDATE grants SET nonce_state = 'REDEEMED', runtime_id = ?2, entered_at = ?3, last_heartbeat_at = ?3 \
         WHERE id = ?1 AND nonce_state = 'UNUSED'",
        params![g.id, runtime_id, ctx.now],
    )?;
    c.execute("UPDATE turns SET state = 'ENTERED' WHERE id = ?1", [&g.turn_id])?;
    let t = turn(c, &g.turn_id)?;
    if g.purpose == Purpose::Result {
        c.execute("UPDATE returns SET state = 'RETURN_PRESENTED' WHERE id = ?1", [&t.return_id])?;
    }
    event(c, ctx.now, "ENTERED", actor, g.exchange_id.as_deref(), Some(&g.turn_id), Some(&g.id),
          json!({"grant": g.display, "runtime": runtime_id, "purpose": g.purpose}))?;
    Ok(admitted(ctx, &g, ctx.now))
}

#[allow(clippy::too_many_arguments)]
fn receipt(c: &Connection, ctx: &Ctx, actor: &str, grant_id: &str, runtime_id: &str, file_sha: &str, body_sha: &str,
           installation_ref: &str) -> R<OpResult> {
    let g = grant_for(c, actor, grant_id)?;
    if g.runtime_id.as_deref() != Some(runtime_id) {
        return Err(rej(RejectCode::WrongRuntime, format!("grant {} is bound to another runtime", g.display)));
    }
    let ok = OpResult::ReceiptVerified { grant_id: g.id.clone() };
    if g.received_at.is_some() {
        return Ok(ok);
    }
    if g.released_at.is_some() {
        return Err(rej(RejectCode::GrantNotLive, format!("grant {} is not live", g.display)));
    }
    if file_sha != g.file_sha || body_sha != g.body_sha {
        return Err(rej(RejectCode::DigestMismatch, format!(
            "installed digests file={file_sha} body={body_sha} do not match granted material file={} body={}",
            g.file_sha, g.body_sha)));
    }
    c.execute("UPDATE grants SET received_at = ?2, received_ref = ?3 WHERE id = ?1",
              params![g.id, ctx.now, installation_ref])?;
    c.execute("UPDATE turns SET state = 'RECEIVED', condition = NULL WHERE id = ?1", [&g.turn_id])?;
    event(c, ctx.now, "RECEIVED", actor, g.exchange_id.as_deref(), Some(&g.turn_id), Some(&g.id), json!({
        "grant": g.display, "runtime": runtime_id, "file_sha256": file_sha, "body_sha256": body_sha,
        "installation_ref": installation_ref, "context_installation_verified": true}))?;
    close_incidents(c, ctx.now, &g.resident, &["DELIVERY_STALLED"], &format!("verified receipt for {}", g.display))?;
    crate::prod::note_receipt(c, ctx, &g, installation_ref)?;
    let t = turn(c, &g.turn_id)?;
    if let Some(rid) = &t.return_id {
        let ret = return_row(c, rid)?.expect("return");
        c.execute("UPDATE returns SET state = 'RETURN_RECEIVED', received_at = ?2 WHERE id = ?1", params![rid, ctx.now])?;
        let src = exchange(c, &ret.source_exchange)?.expect("return source");
        event(c, ctx.now, "RETURN_RECEIVED", actor, Some(&src.id), Some(&g.turn_id), Some(&g.id), json!({
            "item": src.display, "destination": actor, "body_sha256": ret.body_sha, "via": g.purpose}))?;
        if g.purpose == Purpose::Resume {
            // Its verified receipt closes the child's return obligation (§3.5).
            c.execute("UPDATE exchanges SET state = 'CLOSED', return_disposition = 'RECEIVED' WHERE id = ?1", [&src.id])?;
            event(c, ctx.now, "CLOSED", RELAY, Some(&src.id), None, None, json!({
                "item": src.display, "outcome": src.outcome, "return": "RECEIVED"}))?;
        }
    }
    Ok(ok)
}

fn seal(c: &Connection, ctx: &Ctx, g: &GrantRow, kind: &str, target: Option<&str>, body: &[u8]) -> R<OpResult> {
    let sha = sha256_hex(body);
    c.execute(
        "INSERT INTO dispositions(grant_id, kind, target, body, body_sha256, recorded_at) VALUES (?1,?2,?3,?4,?5,?6)",
        params![g.id, kind, target, body, sha, ctx.now],
    )?;
    c.execute("UPDATE grants SET authority = 'SEALED', sealed_at = ?2 WHERE id = ?1", params![g.id, ctx.now])?;
    c.execute("UPDATE turns SET state = 'SEALED' WHERE id = ?1", [&g.turn_id])?;
    event(c, ctx.now, "DISPOSITION", &g.resident, g.exchange_id.as_deref(), Some(&g.turn_id), Some(&g.id), json!({
        "grant": g.display, "kind": kind, "target": target, "body_sha256": sha, "bytes": body.len(),
        "sealed": true}))?;
    Ok(OpResult::Disposition { grant: g.display.clone(), kind: kind.to_string(), body_sha256: sha })
}

fn validate_recipient(ctx: &Ctx, actor: &str, to: &str) -> R<()> {
    if !ctx.policy.is_resident(to) {
        return Err(rej(RejectCode::UnknownRecipient, format!("{to} is not a household member in this charter")));
    }
    if to == actor {
        return Err(rej(RejectCode::SelfAddress, "a request cannot be addressed to its author"));
    }
    Ok(())
}

fn tool(c: &Connection, ctx: &Ctx, actor: &str, grant_id: &str, runtime_id: &str, call: &ToolCall) -> R<OpResult> {
    let g = grant_for(c, actor, grant_id)?;
    if g.runtime_id.as_deref() != Some(runtime_id) {
        return Err(rej(RejectCode::WrongRuntime, format!("grant {} is bound to another runtime", g.display)));
    }
    if g.released_at.is_some() || g.authority == "REVOKED" {
        return Err(rej(RejectCode::GrantNotLive, format!("grant {} no longer carries authority", g.display)));
    }
    if g.authority == "SEALED" {
        return Err(rej(RejectCode::TurnSealed, format!(
            "turn {} is sealed; ending a turn permanently seals its command authority", g.display)));
    }
    if g.received_at.is_none() {
        return Err(rej(RejectCode::NotReceived, "material has not been installed for this turn"));
    }
    if !g.purpose.permitted_tools().contains(&call.name()) {
        return Err(rej(RejectCode::NotPermittedForPurpose, format!(
            "`{}` is not permitted in a {} turn (permitted: {})",
            call.name(), g.purpose, g.purpose.permitted_tools().join(", "))));
    }
    let w = &ctx.policy.work;
    match call {
        ToolCall::Open { thread } => {
            if !valid_thread_id(thread) {
                return Err(rej(RejectCode::InvalidThread, "thread ids are 1-64 of [a-z0-9-]"));
            }
            let row: Option<String> = c
                .query_row("SELECT opener FROM threads WHERE id = ?1", [thread], |r| r.get(0))
                .optional()?;
            match row {
                Some(o) if o == actor => {}
                Some(o) => return Err(rej(RejectCode::NotThreadParticipant, format!("thread {thread} belongs to {o}"))),
                None => {
                    let seq = next_counter(c, "thread_seq")?;
                    c.execute("INSERT INTO threads(id, opener, created_seq) VALUES (?1,?2,?3)", params![thread, actor, seq])?;
                    event(c, ctx.now, "THREAD_OPENED", actor, None, Some(&g.turn_id), Some(&g.id),
                          json!({"thread": thread, "opener": actor}))?;
                }
            }
            Ok(OpResult::ThreadOpened { thread: thread.clone() })
        }
        ToolCall::Send { thread, to, body } => {
            check_body(body)?;
            let th: Option<(String, i64)> = c
                .query_row("SELECT opener, closed FROM threads WHERE id = ?1", [thread], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?;
            let (opener, closed) = th.ok_or_else(|| rej(RejectCode::UnknownThread, format!("no thread {thread}")))?;
            if closed != 0 {
                return Err(rej(RejectCode::ThreadClosed, format!("thread {thread} is closed")));
            }
            if opener != actor {
                return Err(rej(RejectCode::NotThreadParticipant, format!("thread {thread} belongs to {opener}")));
            }
            let a = &ctx.policy.autonomous_turns;
            let in_window: i64 = c.query_row(
                "SELECT count(*) FROM exchanges WHERE created_by_grant = ?1 AND parent_id IS NULL", [&g.id], |r| r.get(0))?;
            if in_window >= a.maximum_submissions_per_window as i64 {
                return Err(rej(RejectCode::WindowSubmissionLimit, format!(
                    "this composing turn already submitted {in_window} letters (maximum_submissions_per_window = {})",
                    a.maximum_submissions_per_window)));
            }
            let in_day: i64 = c.query_row(
                "SELECT count(*) FROM exchanges WHERE author = ?1 AND parent_id IS NULL AND kind = 'REQUEST' AND accepted_at > ?2",
                params![actor, ctx.now - crate::clock::HOUR * 24], |r| r.get(0))?;
            if in_day >= a.maximum_roots_per_rolling_day as i64 {
                return Err(rej(RejectCode::DailyRootLimit, format!(
                    "{actor} already authored {in_day} roots in the rolling day (maximum_roots_per_rolling_day = {})",
                    a.maximum_roots_per_rolling_day)));
            }
            if let Some(to) = to {
                if to == actor {
                    return Err(rej(RejectCode::SelfAddress, "a request cannot be addressed to its author"));
                }
                if ctx.policy.is_guest(to) || crate::prod::is_enrolled_guest(c, to)? {
                    // A guest is addressable only inside a thread it is invited to (§2.4).
                    if crate::prod::invitation_active(c, thread, to)?.is_none() {
                        return Err(rej(RejectCode::NotInvited, format!("{to} holds no invitation to thread {thread}")));
                    }
                } else if to != crate::prod::MICHAEL {
                    validate_recipient(ctx, actor, to)?;
                }
            }
            let ex = create_exchange(c, ctx, xkind::REQUEST, actor, to.as_deref(), thread, None, body, Some(&g.id))?;
            if let Some(to) = to {
                if to == crate::prod::MICHAEL {
                    c.execute("UPDATE exchanges SET state = 'WAIT_HUMAN' WHERE id = ?1", [&ex.id])?;
                    event(c, ctx.now, "WAIT_HUMAN", RELAY, Some(&ex.id), None, None, json!({
                        "item": ex.display, "note": "addressed to Michael; deposited in his inbox, never granted to an agent"}))?;
                } else {
                    queue_turn(c, ctx, Purpose::Work, to, Some(&ex.id), None, ctx.now, None, None)?;
                }
            }
            crate::prod::note_op_flag(c, ctx, actor, "ops_send")?;
            Ok(OpResult::Accepted {
                exchange_id: ex.id, display: ex.display, seq: ex.accepted_seq, body_sha256: ex.body_sha, state: ex.state,
            })
        }
        ToolCall::Address { exchange: key, to } => {
            let ex = exchange(c, key)?.ok_or_else(|| rej(RejectCode::UnknownExchange, format!("no item {key}")))?;
            if ex.author != actor {
                return Err(rej(RejectCode::NotAuthor, format!("only {} can address draft {}", ex.author, ex.display)));
            }
            if ex.state != xstate::NEEDS_ADDRESS {
                return Err(rej(RejectCode::NotDraft, format!("{} is not an unaddressed draft", ex.display)));
            }
            if to == actor {
                return Err(rej(RejectCode::SelfAddress, "a request cannot be addressed to its author"));
            }
            if ctx.policy.is_guest(to) || crate::prod::is_enrolled_guest(c, to)? {
                if crate::prod::invitation_active(c, &ex.thread, to)?.is_none() {
                    return Err(rej(RejectCode::NotInvited, format!("{to} holds no invitation to thread {}", ex.thread)));
                }
            } else if to != crate::prod::MICHAEL {
                validate_recipient(ctx, actor, to)?;
            }
            c.execute("UPDATE exchanges SET recipient = ?2, state = 'QUEUED' WHERE id = ?1", params![ex.id, to])?;
            event(c, ctx.now, "ADDRESSED", actor, Some(&ex.id), Some(&g.turn_id), Some(&g.id),
                  json!({"item": ex.display, "to": to}))?;
            crate::prod::address_and_queue(c, ctx, &ex, to)?;
            let now_ex = exchange(c, &ex.id)?.expect("addressed");
            Ok(OpResult::Accepted {
                exchange_id: ex.id, display: ex.display, seq: ex.accepted_seq, body_sha256: ex.body_sha,
                state: now_ex.state,
            })
        }
        ToolCall::EndCompose => seal(c, ctx, &g, "END", None, b""),
        ToolCall::Progress { body } => {
            check_body(body)?;
            event(c, ctx.now, "PROGRESS", actor, g.exchange_id.as_deref(), Some(&g.turn_id), Some(&g.id), json!({
                "grant": g.display, "body_sha256": sha256_hex(body), "text": String::from_utf8_lossy(body)}))?;
            Ok(OpResult::Recorded)
        }
        ToolCall::Finish { outcome, body } => {
            check_body(body)?;
            seal(c, ctx, &g, match outcome { FinishOutcome::Done => "DONE", FinishOutcome::Unfinished => "UNFINISHED" }, None, body)
        }
        ToolCall::Consult { to, body } => {
            check_body(body)?;
            let ex = exchange(c, g.exchange_id.as_deref().unwrap_or(""))?.expect("work exchange");
            check_consult(c, ctx, &ex, to)?;
            seal(c, ctx, &g, "CONSULT", Some(to), body)
        }
        ToolCall::Ask { body } => {
            check_body(body)?;
            let ex = exchange(c, g.exchange_id.as_deref().unwrap_or(""))?.expect("work exchange");
            if ex.clarifications >= w.max_clarifications_per_request as i64 {
                return Err(rej(RejectCode::ClarificationLimit, format!(
                    "{} already used its clarification (max_clarifications_per_request = {}); you may still finish \
                     with an explicit account of what remains unresolved", ex.display, w.max_clarifications_per_request)));
            }
            let in_root: i64 = c.query_row(
                "SELECT count(*) FROM exchanges WHERE root_id = ?1 AND kind = 'CLARIFICATION'", [&ex.root_id], |r| r.get(0))?;
            if in_root >= w.max_clarifications_per_root as i64 {
                return Err(rej(RejectCode::ClarificationRootLimit, format!(
                    "this chain already used {in_root} clarifications (max_clarifications_per_root = {})",
                    w.max_clarifications_per_root)));
            }
            seal(c, ctx, &g, "ASK", None, body)
        }
        ToolCall::Blocked { body } => {
            check_body(body)?;
            let ex = exchange(c, g.exchange_id.as_deref().unwrap_or(""))?.expect("work exchange");
            if ex.timed_yields >= w.max_timed_yields_per_request as i64 {
                event(c, ctx.now, "BLOCKER_LIMIT", actor, Some(&ex.id), Some(&g.turn_id), Some(&g.id), json!({
                    "item": ex.display,
                    "note": "a second timed blocker on the same exchange produces RETURNED_UNFINISHED with the exact blocker text"}))?;
                seal(c, ctx, &g, "UNFINISHED", Some("BLOCKER_LIMIT"), body)
            } else {
                seal(c, ctx, &g, "BLOCKED", None, body)
            }
        }
        ToolCall::Answer { body } => {
            check_body(body)?;
            seal(c, ctx, &g, "ANSWER", None, body)
        }
        ToolCall::Unavailable { body } => {
            check_body(body)?;
            seal(c, ctx, &g, "UNAVAILABLE", None, body)
        }
        ToolCall::AckResult => seal(c, ctx, &g, "ACK", None, b""),
        ToolCall::ProbeSend { to, body } => {
            check_body(body)?;
            let fixture = exchange(c, g.exchange_id.as_deref().unwrap_or(""))?.expect("probe fixture");
            if fixture.kind != "DIAGNOSTIC" {
                return Err(rej(RejectCode::WrongPurpose, "probe_send is only valid on a diagnostic turn"));
            }
            if body != &fixture.body {
                return Err(rej(RejectCode::DigestMismatch,
                    "a PROBE turn submits the exact fixture Relay supplied; the body differs"));
            }
            if to != fixture.recipient() {
                return Err(rej(RejectCode::UnknownRecipient, format!(
                    "this diagnostic is addressed to {}; the submitter cannot choose a different respondent", fixture.recipient())));
            }
            seal(c, ctx, &g, "PROBE_SEND", Some(to), body)
        }
    }
}

/// Charter loop guards for `consult` (design §2.1 work limits, §2.3).
fn check_consult(c: &Connection, ctx: &Ctx, ex: &ExRow, to: &str) -> R<()> {
    let w = &ctx.policy.work;
    if ctx.policy.is_guest(to) || crate::prod::is_enrolled_guest(c, to)? {
        // A child may be addressed to a guest only inside the thread of its invitation.
        if crate::prod::invitation_active(c, &ex.thread, to)?.is_none() {
            return Err(rej(RejectCode::NotInvited, format!("{to} holds no invitation to thread {}", ex.thread)));
        }
    } else if !ctx.policy.is_resident(to) {
        return Err(rej(RejectCode::UnknownRecipient, format!("{to} is not a household member in this charter")));
    }
    // A child cannot address anyone already on its active ancestry path, including the root author.
    let mut path: Vec<String> = Vec::new();
    let mut cur = Some(ex.clone());
    while let Some(e) = cur {
        if let Some(r) = &e.recipient {
            path.insert(0, r.clone());
        }
        path.insert(0, e.author.clone());
        cur = match &e.parent_id {
            Some(p) => exchange(c, p)?,
            None => None,
        };
    }
    path.dedup();
    if path.iter().any(|p| p == to) {
        return Err(rej(RejectCode::AncestryCycle, format!(
            "{to} is already on this chain's active ancestry path ({}); a child cannot address anyone on its \
             ancestry, including the root author. `ask` is the bounded reverse path.", path.join(" → "))));
    }
    if ex.depth + 1 > w.max_request_depth as i64 {
        return Err(rej(RejectCode::DepthLimit, format!(
            "a child of {} would be request level {} (max_request_depth = {})", ex.display, ex.depth + 1, w.max_request_depth)));
    }
    if ex.children >= w.max_children_per_request as i64 {
        return Err(rej(RejectCode::ChildrenLimit, format!(
            "{} already has {} children (max_children_per_request = {})", ex.display, ex.children, w.max_children_per_request)));
    }
    let outstanding: i64 = c.query_row(
        "SELECT count(*) FROM exchanges WHERE parent_id = ?1 AND kind = 'REQUEST' AND state != 'CLOSED'", [&ex.id], |r| r.get(0))?;
    if outstanding >= w.max_outstanding_children_per_request as i64 {
        return Err(rej(RejectCode::OutstandingChild, format!("{} already has an outstanding child", ex.display)));
    }
    let in_root: i64 = c.query_row(
        "SELECT count(*) FROM exchanges WHERE root_id = ?1 AND kind = 'REQUEST'", [&ex.root_id], |r| r.get(0))?;
    if in_root >= w.max_requests_per_root as i64 {
        return Err(rej(RejectCode::RequestLimit, format!(
            "this chain already holds {in_root} requests (max_requests_per_root = {})", w.max_requests_per_root)));
    }
    if ctx.now >= ex.root_deadline {
        return Err(rej(RejectCode::DeadlineExpired, "the chain has reached its root lifetime"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// termination, outcomes and returns
// ---------------------------------------------------------------------------------------

struct Disp {
    kind: String,
    target: Option<String>,
    body: Vec<u8>,
}

fn disposition_of(c: &Connection, grant_id: &str) -> R<Option<Disp>> {
    Ok(c.query_row("SELECT kind, target, body FROM dispositions WHERE grant_id = ?1", [grant_id],
                   |r| Ok(Disp { kind: r.get(0)?, target: r.get(1)?, body: r.get(2)? }))
        .optional()?)
}

fn terminated(c: &Connection, ctx: &Ctx, actor: &str, grant_id: &str, runtime_id: &str, installed: bool,
              reply: &Option<ReplyEvidence>) -> R<OpResult> {
    let g = grant_for(c, actor, grant_id)?;
    if g.runtime_id.as_deref() != Some(runtime_id) {
        return Err(rej(RejectCode::WrongRuntime, format!("grant {} is bound to another runtime", g.display)));
    }
    if let Some(r) = reply {
        if sha256_hex(&r.bytes) != r.sha256 {
            return Err(rej(RejectCode::DigestMismatch, "reply evidence digest does not match its bytes"));
        }
        check_body(&r.bytes)?;
    }
    if g.drained_at.is_some() {
        return Ok(OpResult::Drained { grant: g.display, outcome: "ALREADY_DRAINED".into() });
    }
    let (ex, tu, gr) = (g.exchange_id.as_deref(), Some(g.turn_id.as_str()), Some(g.id.as_str()));
    c.execute("UPDATE grants SET drained_at = ?2 WHERE id = ?1", params![g.id, ctx.now])?;
    event(c, ctx.now, "DRAINED", actor, ex, tu, gr, json!({
        "grant": g.display, "runtime": runtime_id, "installed": installed,
        "reply": reply.as_ref().map(|r| json!({"kind": r.kind, "sha256": r.sha256, "bytes": r.bytes.len(), "file_ref": r.file_ref})),
    }))?;
    if g.released_at.is_some() {
        // Late termination evidence for an execution whose authority was already revoked.
        let n = c.execute("DELETE FROM execution_fences WHERE resident = ?1 AND grant_id = ?2", params![g.resident, g.id])?;
        if n > 0 {
            event(c, ctx.now, "FENCE_CLEARED", RELAY, ex, tu, gr, json!({
                "resident": g.resident, "grant": g.display, "runtime": runtime_id,
                "note": "the gate supplied termination evidence for the fenced runtime"}))?;
            close_incidents(c, ctx.now, &g.resident, &["QUARANTINED"], &format!("termination evidence for {}", g.display))?;
        }
        if let Some(r) = reply {
            use base64::Engine;
            event(c, ctx.now, "LATE_REPLY_PRESERVED", actor, ex, tu, gr, json!({
                "grant": g.display, "kind": r.kind, "sha256": r.sha256,
                "body_b64": base64::engine::general_purpose::STANDARD.encode(&r.bytes)}))?;
        }
        return Ok(OpResult::Drained { grant: g.display, outcome: "LATE_TERMINATION_EVIDENCE".into() });
    }
    c.execute(
        "UPDATE grants SET released_at = ?2, release_reason = 'DRAINED', \
         authority = CASE WHEN authority = 'LIVE' THEN 'SEALED' ELSE authority END WHERE id = ?1",
        params![g.id, ctx.now],
    )?;
    c.execute("UPDATE turns SET state = 'RELEASED' WHERE id = ?1", [&g.turn_id])?;
    event(c, ctx.now, "RELEASED", RELAY, ex, tu, gr, json!({"grant": g.display, "resident": g.resident}))?;
    close_incidents(c, ctx.now, &g.resident, &["STALLED"], &format!("{} drained", g.display))?;
    if g.received_at.is_none() {
        // Nothing reached the execution context: a failed presentation, never a delivery.
        crate::prod::note_drained(c, ctx, &g)?;
        failed_presentation(c, ctx, &g, "DRAINED_WITHOUT_RECEIPT")?;
        return Ok(OpResult::Drained { grant: g.display, outcome: "NOT_RECEIVED".into() });
    }
    let outcome = apply_turn_end(c, ctx, &g, disposition_of(c, &g.id)?, reply)?;
    crate::prod::note_drained(c, ctx, &g)?;
    if disposition_of(c, &g.id)?.is_some() {
        crate::prod::note_op_flag(c, ctx, &g.resident, "ops_disposition")?;
    }
    if let Some(r) = reply {
        if r.kind != ReplyKind::Ordinary {
            crate::prod::note_op_flag(c, ctx, &g.resident, "ops_reply_file")?;
        }
    }
    if g.purpose == Purpose::Result {
        crate::prod::note_op_flag(c, ctx, &g.resident, "ops_result_receipt")?;
    }
    Ok(OpResult::Drained { grant: g.display, outcome })
}

fn apply_turn_end(c: &Connection, ctx: &Ctx, g: &GrantRow, disp: Option<Disp>, reply: &Option<ReplyEvidence>) -> R<String> {
    // Scope was removed while this execution ran (§3.9): its drain is recorded, but no
    // outcome is published from a cancelled exchange.
    if let Some(eid) = &g.exchange_id {
        if let Some(ex) = exchange(c, eid)? {
            if ex.state == "CANCELLED" {
                event(c, ctx.now, "DRAINED_UNDER_CANCELLATION", &g.resident, Some(&ex.id), Some(&g.turn_id), Some(&g.id),
                      json!({"grant": g.display, "note": "the exchange's scope was removed during execution; no outcome is published"}))?;
                return Ok("CANCELLED".into());
            }
        }
    }
    match g.purpose {
        Purpose::Intro => {
            event(c, ctx.now, "INTRO_DRAINED", &g.resident, None, Some(&g.turn_id), Some(&g.id),
                  json!({"grant": g.display, "received": g.received_at.is_some()}))?;
            Ok("INTRO_DRAINED".into())
        }
        Purpose::Check => {
            event(c, ctx.now, "CHECK_DRAINED", &g.resident, None, Some(&g.turn_id), Some(&g.id),
                  json!({"grant": g.display, "received": g.received_at.is_some()}))?;
            Ok("CHECK_DRAINED".into())
        }
        Purpose::Probe => {
            match disp {
                Some(d) if d.kind == "PROBE_SEND" => {
                    let fixture = exchange(c, g.exchange_id.as_deref().unwrap_or(""))?.expect("probe fixture");
                    let to = d.target.clone().unwrap_or_default();
                    // The delivered copy is authored by Relay (text author) and submitted
                    // by the probe resident; both attributions are preserved (§6.3).
                    let child = create_exchange(c, ctx, xkind::REQUEST, RELAY, Some(&to), &fixture.thread,
                                                Some(&fixture), &d.body, Some(&g.id))?;
                    queue_turn(c, ctx, Purpose::Work, &to, Some(&child.id), None, ctx.now, None, None)?;
                    c.execute("UPDATE exchanges SET state = 'WAIT_CHILD', children = children + 1 WHERE id = ?1",
                              [&fixture.id])?;
                    event(c, ctx.now, "PROBE_SUBMITTED", &g.resident, Some(&fixture.id), Some(&g.turn_id), Some(&g.id),
                          json!({"fixture": fixture.display, "child": child.display, "to": to,
                                 "text_author": RELAY, "submitted_by": g.resident}))?;
                    Ok("PROBE_SUBMITTED".into())
                }
                _ => {
                    event(c, ctx.now, "PROBE_NO_SUBMISSION", &g.resident, g.exchange_id.as_deref(), Some(&g.turn_id), Some(&g.id),
                          json!({"grant": g.display, "note": "the probe turn ended without the labelled submission"}))?;
                    Ok("PROBE_NO_SUBMISSION".into())
                }
            }
        }
        Purpose::Compose => {
            event(c, ctx.now, "COMPOSE_ENDED", &g.resident, None, Some(&g.turn_id), Some(&g.id), json!({"grant": g.display}))?;
            Ok("COMPOSE_ENDED".into())
        }
        Purpose::Result => {
            let ex = exchange(c, g.exchange_id.as_deref().unwrap_or(""))?.expect("result exchange");
            let ret = return_for_exchange(c, &ex.id)?.expect("result return");
            if ret.state == rstate::RETURN_RECEIVED {
                c.execute("UPDATE exchanges SET state = 'CLOSED', return_disposition = 'RECEIVED' WHERE id = ?1", [&ex.id])?;
                event(c, ctx.now, "CLOSED", RELAY, Some(&ex.id), Some(&g.turn_id), Some(&g.id), json!({
                    "item": ex.display, "outcome": ex.outcome, "return": "RECEIVED",
                    "acknowledged_by_resident": disp.as_ref().map(|d| d.kind == "ACK").unwrap_or(false)}))?;
            }
            Ok("CLOSED".into())
        }
        Purpose::Work | Purpose::Resume | Purpose::Clarification => {
            let ex = exchange(c, g.exchange_id.as_deref().unwrap_or(""))?.expect("work exchange");
            let (kind, target, body, note): (String, Option<String>, Vec<u8>, Option<String>) = match disp {
                Some(d) => {
                    let note = (d.target.as_deref() == Some("BLOCKER_LIMIT"))
                        .then(|| "second timed blocker: returned unfinished with the exact blocker text".to_string());
                    (d.kind, d.target, d.body, note)
                }
                None => match reply {
                    Some(r) if r.kind == ReplyKind::Done => ("DONE".into(), None, r.bytes.clone(), None),
                    Some(r) if r.kind == ReplyKind::Unfinished => ("UNFINISHED".into(), None, r.bytes.clone(), None),
                    Some(r) => ("NO_DISPOSITION".into(), None, r.bytes.clone(),
                                Some("ordinary reply text without an explicit outcome; preserved verbatim".into())),
                    None => ("NO_DISPOSITION".into(), None, Vec::new(), Some("the run ended without a reply".into())),
                },
            };
            if let Some(r) = reply {
                if r.kind != ReplyKind::Ordinary {
                    event(c, ctx.now, "REPLY_FILE", &g.resident, Some(&ex.id), Some(&g.turn_id), Some(&g.id), json!({
                        "grant": g.display, "file": r.file_ref, "kind": r.kind, "sha256": r.sha256,
                        "applied": kind != "CONSULT" && kind != "ASK" && kind != "BLOCKED" && kind != "ACK",
                    }))?;
                }
            }
            if g.purpose == Purpose::Clarification {
                let oc = match kind.as_str() {
                    "ANSWER" => outcome::ANSWERED,
                    "UNAVAILABLE" => outcome::UNAVAILABLE,
                    _ => outcome::NO_DISPOSITION,
                };
                record_outcome(c, ctx, &ex, oc, &body, note.as_deref())?;
                return Ok(oc.into());
            }
            match kind.as_str() {
                "CONSULT" => {
                    publish_child(c, ctx, &ex, g, target.as_deref().unwrap_or(""), &body)?;
                    Ok("CONSULT".into())
                }
                "ASK" => {
                    publish_clarification(c, ctx, &ex, g, &body)?;
                    Ok("ASK".into())
                }
                "BLOCKED" => {
                    c.execute(
                        "UPDATE exchanges SET state = 'WAIT_TIMER', timer_at = ?2, timed_yields = timed_yields + 1, \
                         blocker = ?3 WHERE id = ?1",
                        params![ex.id, ctx.now + ctx.policy.timed_yield_ms(), body],
                    )?;
                    event(c, ctx.now, "WAIT_TIMER", RELAY, Some(&ex.id), Some(&g.turn_id), Some(&g.id), json!({
                        "item": ex.display, "resume_at": ctx.now + ctx.policy.timed_yield_ms(),
                        "blocker_sha256": sha256_hex(&body)}))?;
                    Ok("WAIT_TIMER".into())
                }
                "DONE" => record_outcome(c, ctx, &ex, outcome::DONE, &body, None),
                "UNFINISHED" => record_outcome(c, ctx, &ex, outcome::RETURNED_UNFINISHED, &body, note.as_deref()),
                _ => record_outcome(c, ctx, &ex, outcome::NO_DISPOSITION, &body, note.as_deref()),
            }
        }
    }
}

/// Record a work outcome and start its return journey (design §3.8).
pub(crate) fn record_outcome(c: &Connection, ctx: &Ctx, ex: &ExRow, oc: &str, body: &[u8], note: Option<&str>) -> R<String> {
    c.execute("UPDATE exchanges SET outcome = ?2, state = 'RETURN_PENDING', condition = NULL WHERE id = ?1",
              params![ex.id, oc])?;
    let sha = sha256_hex(body);
    event(c, ctx.now, "OUTCOME", ex.recipient.as_deref().unwrap_or(RELAY), Some(&ex.id), None, None, json!({
        "item": ex.display, "outcome": oc, "body_sha256": sha, "bytes": body.len(), "relay_note": note}))?;
    // The return destination is the author — except for a diagnostic child, whose text
    // author is Relay and whose return belongs to the resident who submitted it (§6.3).
    let dest: String = if ex.author == RELAY {
        let mut d = RELAY.to_string();
        if let Some(p) = &ex.parent_id {
            if let Some(fx) = exchange(c, p)? {
                if fx.kind == "DIAGNOSTIC" {
                    let submitter: Option<String> = c
                        .query_row("SELECT resident FROM turns WHERE exchange_id = ?1 AND purpose = 'PROBE'",
                                   [&fx.id], |r| r.get(0))
                        .optional()?;
                    if let Some(s) = submitter {
                        d = s;
                    }
                }
            }
        }
        d
    } else {
        ex.author.clone()
    };
    let rid = new_id("rt");
    c.execute(
        "INSERT INTO returns(id, source_exchange, destination, outcome, body, body_sha256, relay_note, state, deadline, created_at) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,'RETURN_READY',?8,?9)",
        params![rid, ex.id, dest, oc, body, sha, note, ctx.now + ctx.policy.return_lifetime_ms(), ctx.now],
    )?;
    // Returns to Michael are completed by his inbox deposit (§3.8), and returns to
    // Relay itself (diagnostic fixtures) are observed from the record: neither queues
    // an execution turn.
    if dest == crate::prod::MICHAEL || dest == RELAY {
        event(c, ctx.now, "RETURN_READY", RELAY, Some(&ex.id), None, None, json!({
            "item": ex.display, "destination": dest, "via": "HUMAN_DEPOSIT",
            "body_sha256": sha}))?;
        return Ok(oc.into());
    }
    let (tid, via) = if ex.kind == xkind::CLARIFICATION || ex.parent_id.is_some() {
        let p = exchange(c, ex.parent_id.as_deref().unwrap_or(""))?.expect("parent");
        let (tid, _) = queue_turn(c, ctx, Purpose::Resume, &dest, Some(&p.id), Some(&rid), ctx.now, None, None)?;
        c.execute("UPDATE exchanges SET state = 'QUEUED' WHERE id = ?1", [&p.id])?;
        (tid, "RESUME")
    } else {
        let (tid, _) = queue_turn(c, ctx, Purpose::Result, &dest, Some(&ex.id), Some(&rid), ctx.now, None, None)?;
        (tid, "RESULT")
    };
    c.execute("UPDATE returns SET resumption_turn = ?2 WHERE id = ?1", params![rid, tid])?;
    event(c, ctx.now, "RETURN_READY", RELAY, Some(&ex.id), Some(&tid), None, json!({
        "item": ex.display, "destination": dest, "via": via, "body_sha256": sha}))?;
    Ok(oc.into())
}

fn publish_child(c: &Connection, ctx: &Ctx, parent: &ExRow, g: &GrantRow, to: &str, body: &[u8]) -> R<()> {
    // The child is published only now, after the parent's execution released its slot (§3.5).
    if (ctx.policy.is_guest(to) || crate::prod::is_enrolled_guest(c, to)?)
        && crate::prod::invitation_active(c, &parent.thread, to)?.is_none()
    {
        // The invitation was revoked between the consult and its publication: the child
        // is never published; the parent resumes with the factual account (§3.9 step 5).
        event(c, ctx.now, "CHILD_SCOPE_REVOKED", RELAY, Some(&parent.id), Some(&g.turn_id), Some(&g.id),
              json!({"item": parent.display, "to": to,
                     "note": "the guest's invitation was revoked before the child could be published"}))?;
        return record_outcome(c, ctx, parent, outcome::NO_DISPOSITION, b"",
            Some("the consulted guest's invitation to this thread was revoked before the request could be published"))
            .map(|_| ());
    }
    let child = create_exchange(c, ctx, xkind::REQUEST, parent.recipient(), Some(to), &parent.thread, Some(parent), body, Some(&g.id))?;
    if to == crate::prod::MICHAEL {
        c.execute("UPDATE exchanges SET state = 'WAIT_HUMAN' WHERE id = ?1", [&child.id])?;
        event(c, ctx.now, "WAIT_HUMAN", RELAY, Some(&child.id), None, None, json!({
            "item": child.display, "note": "child addressed to Michael; deposited in his inbox"}))?;
    } else {
        queue_turn(c, ctx, Purpose::Work, to, Some(&child.id), None, ctx.now, None, None)?;
    }
    c.execute("UPDATE exchanges SET state = 'WAIT_CHILD', children = children + 1 WHERE id = ?1", [&parent.id])?;
    event(c, ctx.now, "WAIT_CHILD", RELAY, Some(&parent.id), Some(&g.turn_id), Some(&g.id),
          json!({"item": parent.display, "child": child.display, "to": to}))?;
    Ok(())
}

fn publish_clarification(c: &Connection, ctx: &Ctx, parent: &ExRow, g: &GrantRow, body: &[u8]) -> R<()> {
    let q = create_exchange(c, ctx, xkind::CLARIFICATION, parent.recipient(), Some(&parent.author), &parent.thread,
                            Some(parent), body, Some(&g.id))?;
    if parent.author == crate::prod::MICHAEL {
        // A question for Michael is deposited in his inbox (§3.2 WAIT_HUMAN): no agent
        // turn is granted for it and his slot is never occupied while he considers it.
        c.execute("UPDATE exchanges SET state = 'WAIT_HUMAN' WHERE id = ?1", [&q.id])?;
        c.execute("UPDATE exchanges SET state = 'WAIT_HUMAN', clarifications = clarifications + 1 WHERE id = ?1",
                  [&parent.id])?;
        event(c, ctx.now, "WAIT_HUMAN", RELAY, Some(&parent.id), Some(&g.turn_id), Some(&g.id),
              json!({"item": parent.display, "clarification": q.display, "to": parent.author}))?;
        return Ok(());
    }
    queue_turn(c, ctx, Purpose::Clarification, &parent.author, Some(&q.id), None, ctx.now, None, None)?;
    c.execute("UPDATE exchanges SET state = 'WAIT_CLARIFICATION', clarifications = clarifications + 1 WHERE id = ?1",
              [&parent.id])?;
    event(c, ctx.now, "WAIT_CLARIFICATION", RELAY, Some(&parent.id), Some(&g.turn_id), Some(&g.id),
          json!({"item": parent.display, "clarification": q.display, "to": parent.author}))?;
    Ok(())
}

/// A presentation that never reached the execution context (§3.7).
pub(crate) fn failed_presentation(c: &Connection, ctx: &Ctx, g: &GrantRow, reason: &str) -> R<()> {
    c.execute(
        "UPDATE grants SET nonce_state = CASE WHEN nonce_state = 'UNUSED' THEN 'REVOKED' ELSE nonce_state END, \
         authority = CASE WHEN authority = 'LIVE' THEN 'REVOKED' ELSE authority END, \
         released_at = COALESCE(released_at, ?2), release_reason = COALESCE(release_reason, ?3) WHERE id = ?1",
        params![g.id, ctx.now, reason],
    )?;
    c.execute(
        "UPDATE outbox SET state = 'SUPERSEDED' WHERE grant_id = ?1 AND kind = 'DELIVER' AND state IN ('PENDING','FETCHED')",
        [&g.id],
    )?;
    insert_action(c, ctx, ActionKind::Revoke, g, None, Some(reason))?;
    let t = turn(c, &g.turn_id)?;
    let (ex, tu, gr) = (g.exchange_id.as_deref(), Some(t.id.as_str()), Some(g.id.as_str()));
    event(c, ctx.now, "PRESENTATION_FAILED", RELAY, ex, tu, gr, json!({
        "grant": g.display, "reason": reason, "presentations": t.presentations,
        "nonce": "revoked unless already redeemed; a delayed invocation cannot enter"}))?;
    let max = ctx.policy.delivery.maximum_presentations_per_turn as i64;
    if t.presentations >= max {
        c.execute("UPDATE turns SET state = 'UNDELIVERABLE', condition = NULL WHERE id = ?1", [&t.id])?;
        event(c, ctx.now, "UNDELIVERABLE", RELAY, ex, tu, gr, json!({
            "turn": t.display, "presentations": t.presentations}))?;
        let note = format!("Relay could not deliver turn {} after {} presentations ({reason})", t.display, t.presentations);
        match g.purpose {
            Purpose::Work | Purpose::Resume | Purpose::Clarification => {
                let ex = exchange(c, g.exchange_id.as_deref().unwrap_or(""))?.expect("exchange");
                if let Some(rid) = &t.return_id {
                    c.execute("UPDATE returns SET state = 'RETURN_FAILED' WHERE id = ?1", [rid])?;
                }
                record_outcome(c, ctx, &ex, outcome::UNDELIVERABLE, b"", Some(&note))?;
            }
            Purpose::Result => {
                c.execute("UPDATE returns SET state = 'RETURN_FAILED' WHERE id = ?1", [&t.return_id])?;
                c.execute("UPDATE exchanges SET state = 'CLOSED', return_disposition = 'RETURN_FAILED' WHERE id = ?1",
                          [&g.exchange_id])?;
                event(c, ctx.now, "CLOSED", RELAY, ex, tu, gr, json!({"return": "RETURN_FAILED", "note": note}))?;
            }
            Purpose::Compose | Purpose::Intro | Purpose::Check | Purpose::Probe => {}
        }
    } else {
        let delay = if t.presentations == 0 { 0 } else { ctx.policy.retry_delay_ms(t.presentations as u32) };
        c.execute(
            "UPDATE turns SET state = 'READY', next_eligible_at = ?2, condition = 'STALLED' WHERE id = ?1",
            params![t.id, ctx.now + delay],
        )?;
        match g.purpose {
            Purpose::Work | Purpose::Resume | Purpose::Clarification => {
                c.execute("UPDATE exchanges SET state = 'QUEUED', condition = 'STALLED' WHERE id = ?1 AND state = 'ACTIVE'",
                          [&g.exchange_id])?;
            }
            Purpose::Result => {
                c.execute("UPDATE returns SET state = 'RETURN_READY' WHERE id = ?1", [&t.return_id])?;
            }
            Purpose::Compose | Purpose::Intro | Purpose::Check | Purpose::Probe => {}
        }
        event(c, ctx.now, "RETRY_SCHEDULED", RELAY, ex, tu, gr, json!({
            "turn": t.display, "presentations": t.presentations, "eligible_at": ctx.now + delay}))?;
    }
    Ok(())
}

/// Seal further tool access and initiate termination (§3.7).
fn request_termination(c: &Connection, ctx: &Ctx, g: &GrantRow, reason: &str) -> R<()> {
    c.execute(
        "UPDATE grants SET terminate_requested_at = COALESCE(terminate_requested_at, ?2), \
         authority = CASE WHEN authority = 'LIVE' THEN 'SEALED' ELSE authority END, \
         sealed_at = COALESCE(sealed_at, ?2) WHERE id = ?1",
        params![g.id, ctx.now],
    )?;
    c.execute("UPDATE turns SET condition = 'STALLED' WHERE id = ?1", [&g.turn_id])?;
    let item = match &g.exchange_id {
        Some(e) => {
            c.execute("UPDATE exchanges SET condition = 'STALLED' WHERE id = ?1", [e])?;
            exchange(c, e)?.map(|x| x.display).unwrap_or_default()
        }
        None => turn(c, &g.turn_id)?.display,
    };
    event(c, ctx.now, "STALLED", RELAY, g.exchange_id.as_deref(), Some(&g.turn_id), Some(&g.id), json!({
        "item": item, "grant": g.display, "resident": g.resident, "reason": reason,
        "note": "seal further tool access and initiate termination"}))?;
    insert_action(c, ctx, ActionKind::Terminate, g, None, Some(reason))?;
    incident(c, ctx.now, &g.resident, "STALLED", &format!("{item} {}: {reason}", g.display))?;
    Ok(())
}

/// Termination remains unconfirmed: revoke authority, record the interruption, quarantine the door (§3.7).
fn quarantine(c: &Connection, ctx: &Ctx, g: &GrantRow) -> R<()> {
    c.execute(
        "UPDATE grants SET authority = 'REVOKED', released_at = ?2, release_reason = 'TERMINATION_UNCONFIRMED' WHERE id = ?1",
        params![g.id, ctx.now],
    )?;
    c.execute(
        "INSERT OR REPLACE INTO execution_fences(resident, grant_id, runtime_id, reason, since) VALUES (?1,?2,?3,?4,?5)",
        params![g.resident, g.id, g.runtime_id, "termination unconfirmed", ctx.now],
    )?;
    c.execute("UPDATE turns SET state = 'INTERRUPTED' WHERE id = ?1", [&g.turn_id])?;
    event(c, ctx.now, "QUARANTINED", RELAY, g.exchange_id.as_deref(), Some(&g.turn_id), Some(&g.id), json!({
        "grant": g.display, "resident": g.resident, "runtime": g.runtime_id,
        "note": "termination unconfirmed after the grace period; authority revoked, door fenced until termination evidence"}))?;
    incident(c, ctx.now, &g.resident, "QUARANTINED", &format!("{} runtime {:?}: termination unconfirmed", g.display, g.runtime_id))?;
    let note = "execution termination could not be confirmed; authority was revoked and the door quarantined";
    match g.purpose {
        Purpose::Work | Purpose::Resume | Purpose::Clarification => {
            let ex = exchange(c, g.exchange_id.as_deref().unwrap_or(""))?.expect("exchange");
            let body = disposition_of(c, &g.id)?.map(|d| d.body).unwrap_or_default();
            record_outcome(c, ctx, &ex, outcome::INTERRUPTED, &body, Some(note))?;
        }
        Purpose::Result => {
            let t = turn(c, &g.turn_id)?;
            let ret = return_row(c, t.return_id.as_deref().unwrap_or(""))?.expect("return");
            if ret.state == rstate::RETURN_RECEIVED {
                c.execute("UPDATE exchanges SET state = 'CLOSED', return_disposition = 'RECEIVED' WHERE id = ?1", [&g.exchange_id])?;
            } else {
                c.execute("UPDATE returns SET state = 'RETURN_READY' WHERE id = ?1", [&ret.id])?;
                let (tid, _) = queue_turn(c, ctx, Purpose::Result, &g.resident, g.exchange_id.as_deref(), Some(&ret.id), ctx.now, None, None)?;
                c.execute("UPDATE returns SET resumption_turn = ?2 WHERE id = ?1", params![ret.id, tid])?;
            }
        }
        Purpose::Compose | Purpose::Intro | Purpose::Check | Purpose::Probe => {}
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// deadline scanner (design §3.7 table, §2.3 compose windows)
// ---------------------------------------------------------------------------------------

pub(crate) fn compose_window_bounds(ctx: &Ctx, day_offset: i64) -> Vec<(String, i64, i64)> {
    let local = Utc.timestamp_millis_opt(ctx.now).single().expect("time").with_timezone(&ctx.tz);
    let date = local.date_naive() + Duration::days(day_offset);
    ctx.policy
        .compose_windows()
        .into_iter()
        .filter_map(|(hh, mm)| {
            let start = ctx.tz.from_local_datetime(&date.and_hms_opt(hh, mm, 0)?).earliest()?.timestamp_millis();
            Some((format!("{date}T{hh:02}:{mm:02}"), start, start + ctx.policy.compose_window_ms()))
        })
        .collect()
}

pub(crate) fn scan(c: &Connection, ctx: &Ctx) -> R<usize> {
    let p = ctx.policy;
    let now = ctx.now;
    let mut n = 0;

    // Composing opportunities at 09:15 and 17:15; a missed window creates no backlog.
    for day in [-1, 0] {
        for (key, start, end) in compose_window_bounds(ctx, day) {
            if start <= now && now < end {
                for r in &p.residents {
                    if r == crate::prod::MICHAEL || r == RELAY {
                        continue; // Michael composes through his own door at will (§4.5)
                    }
                    let exists: i64 = c.query_row(
                        "SELECT count(*) FROM turns WHERE resident = ?1 AND window_key = ?2", params![r, key], |x| x.get(0))?;
                    if exists == 0 {
                        queue_turn(c, ctx, Purpose::Compose, r, None, None, now, Some(end), Some(&key))?;
                        event(c, now, "COMPOSE_WINDOW_OPENED", RELAY, None, None, None, json!({"resident": r, "window": key}))?;
                        n += 1;
                    }
                }
            }
        }
    }
    for t in turns_where(c, &format!("purpose = 'COMPOSE' AND state = 'READY' AND expires_at <= {now}"))? {
        c.execute("UPDATE turns SET state = 'EXPIRED' WHERE id = ?1", [&t.id])?;
        event(c, now, "COMPOSE_WINDOW_EXPIRED", RELAY, None, Some(&t.id), None, json!({
            "turn": t.display, "resident": t.resident, "note": "a missed window expires and creates no backlog"}))?;
        n += 1;
    }

    // Live grants.
    for g in grants_where(c, "released_at IS NULL")? {
        let Some(entered) = g.entered_at else {
            if let Some(pa) = g.presented_at {
                if now >= pa + p.entry_deadline_ms() {
                    let item = g.exchange_id.as_deref().map(|e| exchange(c, e)).transpose()?.flatten()
                        .map(|x| x.display).unwrap_or_else(|| g.display.clone());
                    event(c, now, "STALLED", RELAY, g.exchange_id.as_deref(), Some(&g.turn_id), Some(&g.id), json!({
                        "item": item, "grant": g.display, "resident": g.resident, "reason": "ENTRY_DEADLINE",
                        "note": "presentation has no admitted runtime; nonce revoked"}))?;
                    incident(c, now, &g.resident, "DELIVERY_STALLED", &format!("{item} {}: no admitted runtime within {} min",
                                                                              g.display, p.delivery.entry_deadline_minutes))?;
                    failed_presentation(c, ctx, &g, "ENTRY_DEADLINE")?;
                    n += 1;
                }
            }
            continue;
        };
        if let Some(tr) = g.terminate_requested_at {
            if now >= tr + p.termination_grace_ms() {
                quarantine(c, ctx, &g)?;
                n += 1;
            }
            continue;
        }
        if g.received_at.is_none() && now >= entered + p.receipt_deadline_ms() {
            request_termination(c, ctx, &g, "RECEIPT_DEADLINE")?;
            n += 1;
        } else if now >= g.last_heartbeat_at.unwrap_or(entered) + p.missing_heartbeat_ms() {
            request_termination(c, ctx, &g, "MISSING_HEARTBEAT")?;
            n += 1;
        } else if now >= entered + p.max_execution_ms() {
            request_termination(c, ctx, &g, "EXECUTION_LIMIT")?;
            n += 1;
        }
    }

    // Timed yields.
    for ex in exchanges_where(c, &format!("state = 'WAIT_TIMER' AND timer_at <= {now}"))? {
        c.execute("UPDATE exchanges SET state = 'QUEUED', timer_at = NULL WHERE id = ?1", [&ex.id])?;
        event(c, now, "TIMER_ELAPSED", RELAY, Some(&ex.id), None, None, json!({"item": ex.display}))?;
        queue_turn(c, ctx, Purpose::Resume, ex.recipient(), Some(&ex.id), None, now, None, None)?;
        n += 1;
    }

    // Ready work has waited: update the door's incident (at most once per notification interval).
    for r in &p.residents {
        let (cnt, oldest): (i64, Option<i64>) = c.query_row(
            "SELECT count(*), min(ready_at) FROM turns WHERE resident = ?1 AND state = 'READY' AND ready_at + ?2 <= ?3",
            params![r, p.queue_delay_ms(), now], |x| Ok((x.get(0)?, x.get(1)?)))?;
        if cnt > 0 {
            let last: Option<i64> = c.query_row(
                "SELECT updated_at FROM incidents WHERE door = ?1 AND kind = 'QUEUE_DELAY' AND closed_at IS NULL",
                [r], |x| x.get(0)).optional()?;
            let interval = p.account.incident_notification_interval_minutes as i64 * crate::clock::MINUTE;
            if last.map_or(true, |l| now >= l + interval) {
                incident(c, now, r, "QUEUE_DELAY", &format!("{cnt} ready turn(s) waiting; oldest since {}",
                                                           fmt_local(oldest.unwrap_or(now), ctx.tz)))?;
                n += 1;
            }
        }
    }

    // Final return remains undelivered for 24 hours: RETURN_FAILED, answer preserved.
    let overdue: Vec<ReturnRow> = {
        let mut st = c.prepare(&format!(
            "SELECT {RET_COLS} FROM returns WHERE state IN ('RETURN_READY','RETURN_GRANTED') AND deadline <= ?1 \
             AND source_exchange IN (SELECT id FROM exchanges WHERE parent_id IS NULL AND kind = 'REQUEST')"))?;
        let v = st.query_map([now], ReturnRow::from_row)?.collect::<Result<Vec<_>, _>>()?;
        v
    };
    for ret in overdue {
        c.execute("UPDATE returns SET state = 'RETURN_FAILED' WHERE id = ?1", [&ret.id])?;
        if let Some(tid) = &ret.resumption_turn {
            for g in grants_where(c, &format!("turn_id = '{tid}' AND released_at IS NULL AND entered_at IS NULL"))? {
                c.execute("UPDATE grants SET nonce_state = 'REVOKED', authority = 'REVOKED', released_at = ?2, \
                           release_reason = 'RETURN_LIFETIME' WHERE id = ?1", params![g.id, now])?;
                insert_action(c, ctx, ActionKind::Revoke, &g, None, Some("RETURN_LIFETIME"))?;
            }
            c.execute("UPDATE turns SET state = 'CANCELLED' WHERE id = ?1 AND state IN ('READY','GRANTED')", [tid])?;
        }
        let src = exchange(c, &ret.source_exchange)?.expect("source");
        c.execute("UPDATE exchanges SET state = 'CLOSED', return_disposition = 'RETURN_FAILED' WHERE id = ?1", [&src.id])?;
        event(c, now, "RETURN_FAILED", RELAY, Some(&src.id), ret.resumption_turn.as_deref(), None, json!({
            "item": src.display, "destination": ret.destination, "answer_sha256": ret.body_sha,
            "note": "final return undelivered within its lifetime; the exact answer remains preserved"}))?;
        n += 1;
    }

    // Root lifetime (prototype subset): unaddressed drafts expire; unstarted queued roots get a deadline account.
    for ex in exchanges_where(c, &format!("state = 'NEEDS_ADDRESS' AND root_deadline <= {now}"))? {
        c.execute("UPDATE exchanges SET state = 'EXPIRED' WHERE id = ?1", [&ex.id])?;
        event(c, now, "EXPIRED", RELAY, Some(&ex.id), None, None, json!({"item": ex.display}))?;
        n += 1;
    }
    for ex in exchanges_where(c, &format!("state = 'QUEUED' AND root_deadline <= {now} AND kind = 'REQUEST'"))? {
        let live: i64 = c.query_row("SELECT count(*) FROM grants WHERE exchange_id = ?1 AND released_at IS NULL", [&ex.id], |r| r.get(0))?;
        if live == 0 {
            c.execute("UPDATE turns SET state = 'CANCELLED' WHERE exchange_id = ?1 AND state = 'READY'", [&ex.id])?;
            record_outcome(c, ctx, &ex, outcome::DEADLINE_EXPIRED, b"", Some("the chain reached its 72-hour lifetime"))?;
            n += 1;
        }
    }
    Ok(n)
}
