//! The execution gate's durable local journal (design §3.6): action IDs recorded before
//! any external wake, an exclusive execution lock per resident, permanently closed
//! admissions, compose submission slots and a body-exposure log.
use relay_core::ops::{ActionEvidence, DeliveryAction, ReplyEvidence};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::time::Duration;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS actions (
  action_id   TEXT PRIMARY KEY,
  grant_id    TEXT NOT NULL,
  payload     TEXT NOT NULL,
  state       TEXT NOT NULL,   -- RECORDED | STAGED | WAKING | WOKEN | WAKE_FAILED | WAKE_AMBIGUOUS | LOCAL_DONE | ACKED
  evidence    TEXT,
  recorded_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS runtimes (
  runtime_id    TEXT PRIMARY KEY,
  grant_id      TEXT NOT NULL,
  action_id     TEXT NOT NULL,
  state         TEXT NOT NULL,  -- STARTING | ADMITTED | INSTALLED | RUNNING | TERMINATED | REPORTED | REFUSED
  lock          INTEGER,        -- 1 while the runtime may execute; NULL afterwards
  installed_ref TEXT,
  file_sha256   TEXT,
  body_sha256   TEXT,
  reply         TEXT,
  note          TEXT,
  started_at    INTEGER NOT NULL,
  last_heartbeat INTEGER,
  ended_at      INTEGER
);
-- Exclusive execution lock per resident (this journal belongs to exactly one resident).
CREATE UNIQUE INDEX IF NOT EXISTS one_execution_per_resident ON runtimes(lock) WHERE lock IS NOT NULL;
CREATE TABLE IF NOT EXISTS closures (
  grant_id TEXT PRIMARY KEY,
  reason   TEXT NOT NULL,
  at       INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS slots (
  grant_id       TEXT NOT NULL,
  slot           INTEGER NOT NULL,
  payload_sha256 TEXT NOT NULL,
  PRIMARY KEY (grant_id, slot)
);
CREATE TABLE IF NOT EXISTS exposures (
  seq              INTEGER PRIMARY KEY AUTOINCREMENT,
  grant_id         TEXT NOT NULL,
  runtime_id       TEXT NOT NULL,
  installation_ref TEXT NOT NULL,
  file_sha256      TEXT NOT NULL,
  body_sha256      TEXT NOT NULL,
  at               INTEGER NOT NULL
);
"#;

#[derive(Debug, Clone)]
pub struct ActionRec {
    pub action: DeliveryAction,
    pub state: String,
    pub evidence: Option<ActionEvidence>,
}

#[derive(Debug, Clone)]
pub struct RuntimeRec {
    pub runtime_id: String,
    pub grant_id: String,
    pub action_id: String,
    pub state: String,
    pub installed_ref: Option<String>,
    pub file_sha256: Option<String>,
    pub body_sha256: Option<String>,
    pub reply: Option<ReplyEvidence>,
    pub last_heartbeat: Option<i64>,
}

pub struct GateJournal {
    conn: Connection,
}

type J<T> = Result<T, rusqlite::Error>;

impl GateJournal {
    pub fn open(path: &Path) -> J<Self> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(30))?;
        let _: String = conn.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))?;
        conn.execute_batch("PRAGMA synchronous=FULL;")?;
        conn.execute_batch(SCHEMA)?;
        Ok(GateJournal { conn })
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    // ---- actions ----
    /// Record the action ID before attempting anything external. Returns false if already known.
    pub fn record_action(&self, a: &DeliveryAction, now: i64) -> J<bool> {
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO actions(action_id, grant_id, payload, state, recorded_at) VALUES (?1,?2,?3,'RECORDED',?4)",
            params![a.action_id, a.grant_id, serde_json::to_string(a).unwrap(), now],
        )?;
        Ok(n == 1)
    }
    pub fn set_action(&self, id: &str, state: &str, ev: Option<&ActionEvidence>) -> J<()> {
        self.conn.execute(
            "UPDATE actions SET state = ?2, evidence = COALESCE(?3, evidence) WHERE action_id = ?1",
            params![id, state, ev.map(|e| serde_json::to_string(e).unwrap())],
        )?;
        Ok(())
    }
    fn action_from(payload: String, state: String, ev: Option<String>) -> ActionRec {
        ActionRec {
            action: serde_json::from_str(&payload).expect("journal payload"),
            state,
            evidence: ev.map(|e| serde_json::from_str(&e).expect("journal evidence")),
        }
    }
    pub fn action(&self, id: &str) -> J<Option<ActionRec>> {
        self.conn
            .query_row("SELECT payload, state, evidence FROM actions WHERE action_id = ?1", [id],
                       |r| Ok(Self::action_from(r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()
    }
    pub fn unacked_actions(&self) -> J<Vec<ActionRec>> {
        let mut st = self.conn.prepare("SELECT payload, state, evidence FROM actions WHERE state != 'ACKED' ORDER BY rowid")?;
        let v = st.query_map([], |r| Ok(Self::action_from(r.get(0)?, r.get(1)?, r.get(2)?)))?.collect();
        v
    }
    pub fn deliver_action_for_grant(&self, grant_id: &str) -> J<Option<ActionRec>> {
        self.conn
            .query_row(
                "SELECT payload, state, evidence FROM actions WHERE grant_id = ?1 AND payload LIKE '%\"kind\":\"DELIVER\"%' ORDER BY rowid LIMIT 1",
                [grant_id], |r| Ok(Self::action_from(r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()
    }

    // ---- closures: permanently closed admissions ----
    pub fn close_grant(&self, grant_id: &str, reason: &str, now: i64) -> J<()> {
        self.conn.execute("INSERT OR IGNORE INTO closures(grant_id, reason, at) VALUES (?1,?2,?3)", params![grant_id, reason, now])?;
        Ok(())
    }
    pub fn is_closed(&self, grant_id: &str) -> J<bool> {
        Ok(self.conn.query_row("SELECT count(*) FROM closures WHERE grant_id = ?1", [grant_id], |r| r.get::<_, i64>(0))? > 0)
    }

    // ---- runtimes ----
    /// Acquire the resident's local execution reservation. Fails if another runtime holds it.
    pub fn start_runtime(&self, runtime_id: &str, grant_id: &str, action_id: &str, now: i64) -> J<bool> {
        match self.conn.execute(
            "INSERT INTO runtimes(runtime_id, grant_id, action_id, state, lock, started_at) VALUES (?1,?2,?3,'STARTING',1,?4)",
            params![runtime_id, grant_id, action_id, now],
        ) {
            Ok(_) => Ok(true),
            Err(rusqlite::Error::SqliteFailure(f, _)) if f.code == rusqlite::ErrorCode::ConstraintViolation => Ok(false),
            Err(e) => Err(e),
        }
    }
    pub fn refuse_runtime(&self, runtime_id: &str, grant_id: &str, action_id: &str, note: &str, now: i64) -> J<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO runtimes(runtime_id, grant_id, action_id, state, lock, note, started_at, ended_at) \
             VALUES (?1,?2,?3,'REFUSED',NULL,?4,?5,?5)",
            params![runtime_id, grant_id, action_id, note, now],
        )?;
        Ok(())
    }
    pub fn set_runtime(&self, runtime_id: &str, state: &str) -> J<()> {
        let lock = matches!(state, "STARTING" | "ADMITTED" | "INSTALLED" | "RUNNING").then_some(1);
        self.conn.execute("UPDATE runtimes SET state = ?2, lock = ?3 WHERE runtime_id = ?1", params![runtime_id, state, lock])?;
        Ok(())
    }
    pub fn set_installed(&self, runtime_id: &str, r: &str, file_sha: &str, body_sha: &str, now: i64) -> J<()> {
        self.conn.execute(
            "UPDATE runtimes SET state = 'INSTALLED', installed_ref = ?2, file_sha256 = ?3, body_sha256 = ?4 WHERE runtime_id = ?1",
            params![runtime_id, r, file_sha, body_sha],
        )?;
        let grant_id: String = self.conn.query_row("SELECT grant_id FROM runtimes WHERE runtime_id = ?1", [runtime_id], |x| x.get(0))?;
        self.conn.execute(
            "INSERT INTO exposures(grant_id, runtime_id, installation_ref, file_sha256, body_sha256, at) VALUES (?1,?2,?3,?4,?5,?6)",
            params![grant_id, runtime_id, r, file_sha, body_sha, now],
        )?;
        Ok(())
    }
    pub fn set_terminated(&self, runtime_id: &str, reply: Option<&ReplyEvidence>, note: &str, now: i64) -> J<()> {
        self.conn.execute(
            "UPDATE runtimes SET state = 'TERMINATED', lock = NULL, reply = ?2, note = ?3, ended_at = ?4 WHERE runtime_id = ?1",
            params![runtime_id, reply.map(|r| serde_json::to_string(r).unwrap()), note, now],
        )?;
        Ok(())
    }
    pub fn heartbeat(&self, runtime_id: &str, now: i64) -> J<()> {
        self.conn.execute("UPDATE runtimes SET last_heartbeat = ?2 WHERE runtime_id = ?1", params![runtime_id, now])?;
        Ok(())
    }
    fn runtime_from(r: &rusqlite::Row) -> rusqlite::Result<RuntimeRec> {
        let reply: Option<String> = r.get(7)?;
        Ok(RuntimeRec {
            runtime_id: r.get(0)?,
            grant_id: r.get(1)?,
            action_id: r.get(2)?,
            state: r.get(3)?,
            installed_ref: r.get(4)?,
            file_sha256: r.get(5)?,
            body_sha256: r.get(6)?,
            reply: reply.map(|s| serde_json::from_str(&s).expect("reply json")),
            last_heartbeat: r.get(8)?,
        })
    }
    const RT_COLS: &'static str =
        "runtime_id, grant_id, action_id, state, installed_ref, file_sha256, body_sha256, reply, last_heartbeat";
    pub fn runtime(&self, id: &str) -> J<Option<RuntimeRec>> {
        self.conn
            .query_row(&format!("SELECT {} FROM runtimes WHERE runtime_id = ?1", Self::RT_COLS), [id], Self::runtime_from)
            .optional()
    }
    pub fn runtimes_in(&self, states: &[&str]) -> J<Vec<RuntimeRec>> {
        let list = states.iter().map(|s| format!("'{s}'")).collect::<Vec<_>>().join(",");
        let mut st = self.conn.prepare(&format!(
            "SELECT {} FROM runtimes WHERE state IN ({list}) ORDER BY rowid", Self::RT_COLS))?;
        let v = st.query_map([], Self::runtime_from)?.collect();
        v
    }
    pub fn runtime_for_grant(&self, grant_id: &str) -> J<Option<RuntimeRec>> {
        self.conn
            .query_row(&format!(
                "SELECT {} FROM runtimes WHERE grant_id = ?1 AND state != 'REFUSED' ORDER BY rowid DESC LIMIT 1", Self::RT_COLS),
                [grant_id], Self::runtime_from)
            .optional()
    }

    // ---- compose submission slots (design §3.10) ----
    /// Bind an intended payload to a stable slot: an identical repeat recovers the same slot.
    pub fn slot_for(&self, grant_id: &str, payload_sha: &str) -> J<i64> {
        if let Some(s) = self
            .conn
            .query_row("SELECT slot FROM slots WHERE grant_id = ?1 AND payload_sha256 = ?2", params![grant_id, payload_sha], |r| r.get(0))
            .optional()?
        {
            return Ok(s);
        }
        let next: i64 = self.conn.query_row("SELECT COALESCE(max(slot), 0) + 1 FROM slots WHERE grant_id = ?1", [grant_id], |r| r.get(0))?;
        self.conn.execute("INSERT INTO slots(grant_id, slot, payload_sha256) VALUES (?1,?2,?3)", params![grant_id, next, payload_sha])?;
        Ok(next)
    }

    // ---- evidence for tests ----
    pub fn exposures(&self) -> J<Vec<(String, String, String, String)>> {
        let mut st = self.conn.prepare("SELECT grant_id, runtime_id, file_sha256, body_sha256 FROM exposures ORDER BY seq")?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect();
        v
    }
}
