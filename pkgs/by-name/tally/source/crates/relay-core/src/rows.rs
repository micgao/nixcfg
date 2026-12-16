//! Typed row access and small ledger helpers shared by the protocol code.
#![allow(dead_code)] // complete ledger records; not every field is read by the prototype
use crate::ids::new_id;
use crate::model::Purpose;
use crate::relay::RelayError;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::Value;

pub type R<T> = Result<T, RelayError>;

pub const GRANT_COLS: &str = "id, display, turn_id, exchange_id, resident_id, door, purpose, writer_generation, \
    entry_nonce, nonce_state, runtime_id, authority, material_file_sha256, material_body_sha256, granted_at, \
    presented_at, entered_at, received_at, last_heartbeat_at, sealed_at, terminate_requested_at, drained_at, \
    released_at, release_reason";

#[derive(Debug, Clone)]
pub struct GrantRow {
    pub id: String,
    pub display: String,
    pub turn_id: String,
    pub exchange_id: Option<String>,
    pub resident: String,
    pub door: String,
    pub purpose: Purpose,
    pub generation: i64,
    pub nonce: String,
    pub nonce_state: String,
    pub runtime_id: Option<String>,
    pub authority: String,
    pub file_sha: String,
    pub body_sha: String,
    pub granted_at: i64,
    pub presented_at: Option<i64>,
    pub entered_at: Option<i64>,
    pub received_at: Option<i64>,
    pub last_heartbeat_at: Option<i64>,
    pub sealed_at: Option<i64>,
    pub terminate_requested_at: Option<i64>,
    pub drained_at: Option<i64>,
    pub released_at: Option<i64>,
    pub release_reason: Option<String>,
}

impl GrantRow {
    pub fn from_row(r: &Row) -> rusqlite::Result<Self> {
        Ok(GrantRow {
            id: r.get(0)?,
            display: r.get(1)?,
            turn_id: r.get(2)?,
            exchange_id: r.get(3)?,
            resident: r.get(4)?,
            door: r.get(5)?,
            purpose: Purpose::parse(&r.get::<_, String>(6)?).expect("purpose"),
            generation: r.get(7)?,
            nonce: r.get(8)?,
            nonce_state: r.get(9)?,
            runtime_id: r.get(10)?,
            authority: r.get(11)?,
            file_sha: r.get(12)?,
            body_sha: r.get(13)?,
            granted_at: r.get(14)?,
            presented_at: r.get(15)?,
            entered_at: r.get(16)?,
            received_at: r.get(17)?,
            last_heartbeat_at: r.get(18)?,
            sealed_at: r.get(19)?,
            terminate_requested_at: r.get(20)?,
            drained_at: r.get(21)?,
            released_at: r.get(22)?,
            release_reason: r.get(23)?,
        })
    }
}

pub fn grant(c: &Connection, key: &str) -> R<Option<GrantRow>> {
    Ok(c.query_row(
        &format!("SELECT {GRANT_COLS} FROM grants WHERE id = ?1 OR display = ?1"),
        [key],
        GrantRow::from_row,
    )
    .optional()?)
}

pub fn grants_where(c: &Connection, cond: &str) -> R<Vec<GrantRow>> {
    let mut st = c.prepare(&format!("SELECT {GRANT_COLS} FROM grants WHERE {cond} ORDER BY granted_at, display"))?;
    let rows = st.query_map([], GrantRow::from_row)?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub const TURN_COLS: &str = "id, display, purpose, exchange_id, return_id, resident, ready_seq, ready_at, \
    next_eligible_at, state, condition, presentations, expires_at, window_key";

#[derive(Debug, Clone)]
pub struct TurnRow {
    pub id: String,
    pub display: String,
    pub purpose: Purpose,
    pub exchange_id: Option<String>,
    pub return_id: Option<String>,
    pub resident: String,
    pub ready_seq: i64,
    pub ready_at: i64,
    pub next_eligible_at: i64,
    pub state: String,
    pub condition: Option<String>,
    pub presentations: i64,
    pub expires_at: Option<i64>,
    pub window_key: Option<String>,
}

impl TurnRow {
    pub fn from_row(r: &Row) -> rusqlite::Result<Self> {
        Ok(TurnRow {
            id: r.get(0)?,
            display: r.get(1)?,
            purpose: Purpose::parse(&r.get::<_, String>(2)?).expect("purpose"),
            exchange_id: r.get(3)?,
            return_id: r.get(4)?,
            resident: r.get(5)?,
            ready_seq: r.get(6)?,
            ready_at: r.get(7)?,
            next_eligible_at: r.get(8)?,
            state: r.get(9)?,
            condition: r.get(10)?,
            presentations: r.get(11)?,
            expires_at: r.get(12)?,
            window_key: r.get(13)?,
        })
    }
}

pub fn turn(c: &Connection, id: &str) -> R<TurnRow> {
    Ok(c.query_row(
        &format!("SELECT {TURN_COLS} FROM turns WHERE id = ?1 OR display = ?1"),
        [id],
        TurnRow::from_row,
    )?)
}

pub fn turns_where(c: &Connection, cond: &str) -> R<Vec<TurnRow>> {
    let mut st = c.prepare(&format!("SELECT {TURN_COLS} FROM turns WHERE {cond} ORDER BY ready_seq"))?;
    let rows = st.query_map([], TurnRow::from_row)?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub const EX_COLS: &str = "id, display, kind, author, recipient, thread, root_id, parent_id, depth, body, \
    body_sha256, state, outcome, return_disposition, condition, accepted_seq, accepted_at, root_deadline, \
    created_by_grant, timer_at, timed_yields, clarifications, children, blocker";

#[derive(Debug, Clone)]
pub struct ExRow {
    pub id: String,
    pub display: String,
    pub kind: String,
    pub author: String,
    pub recipient: Option<String>,
    pub thread: String,
    pub root_id: String,
    pub parent_id: Option<String>,
    pub depth: i64,
    pub body: Vec<u8>,
    pub body_sha: String,
    pub state: String,
    pub outcome: Option<String>,
    pub return_disposition: Option<String>,
    pub condition: Option<String>,
    pub accepted_seq: i64,
    pub accepted_at: i64,
    pub root_deadline: i64,
    pub created_by_grant: Option<String>,
    pub timer_at: Option<i64>,
    pub timed_yields: i64,
    pub clarifications: i64,
    pub children: i64,
    pub blocker: Option<Vec<u8>>,
}

impl ExRow {
    pub fn from_row(r: &Row) -> rusqlite::Result<Self> {
        Ok(ExRow {
            id: r.get(0)?,
            display: r.get(1)?,
            kind: r.get(2)?,
            author: r.get(3)?,
            recipient: r.get(4)?,
            thread: r.get(5)?,
            root_id: r.get(6)?,
            parent_id: r.get(7)?,
            depth: r.get(8)?,
            body: r.get(9)?,
            body_sha: r.get(10)?,
            state: r.get(11)?,
            outcome: r.get(12)?,
            return_disposition: r.get(13)?,
            condition: r.get(14)?,
            accepted_seq: r.get(15)?,
            accepted_at: r.get(16)?,
            root_deadline: r.get(17)?,
            created_by_grant: r.get(18)?,
            timer_at: r.get(19)?,
            timed_yields: r.get(20)?,
            clarifications: r.get(21)?,
            children: r.get(22)?,
            blocker: r.get(23)?,
        })
    }
    pub fn recipient(&self) -> &str {
        self.recipient.as_deref().unwrap_or("")
    }
}

pub fn exchange(c: &Connection, key: &str) -> R<Option<ExRow>> {
    Ok(c.query_row(
        &format!("SELECT {EX_COLS} FROM exchanges WHERE id = ?1 OR display = ?1"),
        [key],
        ExRow::from_row,
    )
    .optional()?)
}

pub fn exchanges_where(c: &Connection, cond: &str) -> R<Vec<ExRow>> {
    let mut st = c.prepare(&format!("SELECT {EX_COLS} FROM exchanges WHERE {cond} ORDER BY accepted_seq"))?;
    let rows = st.query_map([], ExRow::from_row)?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub const RET_COLS: &str = "id, source_exchange, destination, outcome, body, body_sha256, relay_note, state, \
    resumption_turn, deadline, created_at, received_at";

#[derive(Debug, Clone)]
pub struct ReturnRow {
    pub id: String,
    pub source_exchange: String,
    pub destination: String,
    pub outcome: String,
    pub body: Vec<u8>,
    pub body_sha: String,
    pub relay_note: Option<String>,
    pub state: String,
    pub resumption_turn: Option<String>,
    pub deadline: i64,
    pub created_at: i64,
    pub received_at: Option<i64>,
}

impl ReturnRow {
    pub fn from_row(r: &Row) -> rusqlite::Result<Self> {
        Ok(ReturnRow {
            id: r.get(0)?,
            source_exchange: r.get(1)?,
            destination: r.get(2)?,
            outcome: r.get(3)?,
            body: r.get(4)?,
            body_sha: r.get(5)?,
            relay_note: r.get(6)?,
            state: r.get(7)?,
            resumption_turn: r.get(8)?,
            deadline: r.get(9)?,
            created_at: r.get(10)?,
            received_at: r.get(11)?,
        })
    }
}

pub fn return_row(c: &Connection, id: &str) -> R<Option<ReturnRow>> {
    Ok(c.query_row(&format!("SELECT {RET_COLS} FROM returns WHERE id = ?1"), [id], ReturnRow::from_row)
        .optional()?)
}

pub fn return_for_exchange(c: &Connection, ex_id: &str) -> R<Option<ReturnRow>> {
    Ok(c.query_row(
        &format!("SELECT {RET_COLS} FROM returns WHERE source_exchange = ?1"),
        [ex_id],
        ReturnRow::from_row,
    )
    .optional()?)
}

/// Append an immutable event. Returns its room sequence.
#[allow(clippy::too_many_arguments)]
pub fn event(
    c: &Connection,
    now: i64,
    kind: &str,
    actor: &str,
    ex: Option<&str>,
    turn: Option<&str>,
    grant: Option<&str>,
    detail: Value,
) -> R<i64> {
    c.execute(
        "INSERT INTO events(at, kind, actor, exchange_id, turn_id, grant_id, detail) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![now, kind, actor, ex, turn, grant, detail.to_string()],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn next_counter(c: &Connection, name: &str) -> R<i64> {
    Ok(c.query_row(
        "INSERT INTO counters(name, value) VALUES (?1, 1) \
         ON CONFLICT(name) DO UPDATE SET value = value + 1 RETURNING value",
        [name],
        |r| r.get(0),
    )?)
}

/// Open an incident for a door, or update the open one of the same kind
/// ("One obstruction creates one incident for the affected door. Later queue delays update that incident.").
pub fn incident(c: &Connection, now: i64, door: &str, kind: &str, note: &str) -> R<String> {
    let open: Option<(String, String)> = c
        .query_row(
            "SELECT id, display FROM incidents WHERE door = ?1 AND kind = ?2 AND closed_at IS NULL",
            params![door, kind],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((id, display)) = open {
        c.execute(
            "UPDATE incidents SET updated_at = ?2, updates = updates + 1, \
             notes = substr(notes || char(10) || ?3, -4000) WHERE id = ?1",
            params![id, now, note],
        )?;
        event(c, now, "INCIDENT_UPDATED", crate::model::RELAY, None, None, None,
              serde_json::json!({"incident": display, "door": door, "kind": kind, "note": note}))?;
        return Ok(display);
    }
    let n = next_counter(c, "incident")?;
    let display = format!("INC-{n:04}");
    c.execute(
        "INSERT INTO incidents(id, display, door, kind, opened_at, updated_at, notes) VALUES (?1,?2,?3,?4,?5,?5,?6)",
        params![new_id("in"), display, door, kind, now, note],
    )?;
    event(c, now, "INCIDENT_OPENED", crate::model::RELAY, None, None, None,
          serde_json::json!({"incident": display, "door": door, "kind": kind, "note": note}))?;
    Ok(display)
}

pub fn close_incidents(c: &Connection, now: i64, door: &str, kinds: &[&str], why: &str) -> R<()> {
    for k in kinds {
        let n = c.execute(
            "UPDATE incidents SET closed_at = ?3, updated_at = ?3, notes = notes || char(10) || ?4 \
             WHERE door = ?1 AND kind = ?2 AND closed_at IS NULL",
            params![door, k, now, format!("closed: {why}")],
        )?;
        if n > 0 {
            event(c, now, "INCIDENT_CLOSED", crate::model::RELAY, None, None, None,
                  serde_json::json!({"door": door, "kind": k, "why": why}))?;
        }
    }
    Ok(())
}
