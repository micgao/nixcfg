//! The single-writer Relay (design §3.3 "Relay's dispatcher is the only component that
//! selects a turn or creates a grant").
use crate::adapters::{DiscordObserver, IndexEntry};
use crate::clock::Clock;
use crate::fault::{FaultMode, Faults};
use crate::ids::{random_hex, sha256_hex};
use crate::model::RELAY;
use crate::ops::*;
use crate::policy::{ensure_test_identity, Policy, TEST_CHARTER_MD};
use crate::proto::{self, rej, Ctx};
use crate::rows::{self, event};
use crate::schema::SCHEMA;
use chrono_tz::Tz;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug)]
pub enum RelayError {
    Rejected(Rejection),
    Db(rusqlite::Error),
    /// An injected crash fired; this instance must be discarded and the ledger reopened.
    Crashed(String),
    Invalid(String),
}

impl std::fmt::Display for RelayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RelayError::Rejected(r) => write!(f, "rejected {:?}: {}", r.code, r.detail),
            RelayError::Db(e) => write!(f, "ledger: {e}"),
            RelayError::Crashed(k) => write!(f, "injected crash at {k}"),
            RelayError::Invalid(s) => write!(f, "{s}"),
        }
    }
}
impl std::error::Error for RelayError {}

impl From<rusqlite::Error> for RelayError {
    fn from(e: rusqlite::Error) -> Self {
        RelayError::Db(e)
    }
}

pub struct Relay {
    conn: Connection,
    clock: Arc<dyn Clock>,
    policy: Policy,
    tz: Tz,
    generation: i64,
    faults: Faults,
    crashed: bool,
    path: PathBuf,
}

fn is_constraint(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation)
}

impl Relay {
    /// Open (or recover) the ledger. Restart recovery is implicit: every authoritative fact
    /// is in the committed ledger; unacknowledged outbox actions are simply fetched again.
    pub fn open(path: &Path, policy: Policy, clock: Arc<dyn Clock>, faults: Faults) -> Result<Relay, RelayError> {
        policy.validate().map_err(RelayError::Invalid)?;
        policy.validate_prototype().map_err(RelayError::Invalid)?;
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(60))?;
        let _mode: String = conn.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))?;
        conn.execute_batch("PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;")?;
        let now = clock.now_ms();
        let policy_yaml = serde_yaml::to_string(&policy).expect("policy serialises");
        let policy_sha = sha256_hex(policy_yaml.as_bytes());
        let generation;
        {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute_batch(SCHEMA)?;
            tx.execute(
                "INSERT OR IGNORE INTO writer_epoch(id, generation, owner, since) VALUES (1, 1, 'Relay', ?1)",
                [now],
            )?;
            generation = tx.query_row("SELECT generation FROM writer_epoch WHERE id = 1", [], |r| r.get(0))?;
            let founded: Option<String> = tx
                .query_row("SELECT value FROM meta WHERE key = 'policy_sha256'", [], |r| r.get(0))
                .optional()?;
            match founded {
                None => {
                    tx.execute("INSERT INTO meta(key, value) VALUES ('policy_sha256', ?1)", [&policy_sha])?;
                    tx.execute("INSERT INTO meta(key, value) VALUES ('policy_yaml', ?1)", [&policy_yaml])?;
                    tx.execute("INSERT INTO meta(key, value) VALUES ('charter_sha256', ?1)",
                               [sha256_hex(TEST_CHARTER_MD.as_bytes())])?;
                    tx.execute("INSERT INTO meta(key, value) VALUES ('ledger_kind', 'DISPOSABLE PROTOTYPE — never founds the household Relay')", [])?;
                }
                Some(d) if d != policy_sha => {
                    return Err(RelayError::Invalid(
                        "this ledger was opened under a different policy; charter, policy and dispatcher are verified together".into(),
                    ));
                }
                Some(_) => {}
            }
            event(&tx, now, "RELAY_STARTED", RELAY, None, None, None, json!({
                "generation": generation, "policy_sha256": policy_sha, "pid": std::process::id()}))?;
            tx.commit()?;
        }
        let tz = policy.tz();
        Ok(Relay { conn, clock, policy, tz, generation, faults, crashed: false, path: path.to_path_buf() })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn policy(&self) -> &Policy {
        &self.policy
    }
    pub fn tz(&self) -> Tz {
        self.tz
    }
    pub fn now(&self) -> i64 {
        self.clock.now_ms()
    }
    pub fn generation(&self) -> i64 {
        self.generation
    }
    /// Read access for the observer and for tests. Never used to bypass the protocol.
    pub fn conn(&self) -> &Connection {
        &self.conn
    }
    pub fn is_crashed(&self) -> bool {
        self.crashed
    }

    /// Enrol a disposable test identity with its own door and credential.
    /// Refuses every production household identity.
    pub fn enroll(&mut self, name: &str) -> Result<String, RelayError> {
        ensure_test_identity(name).map_err(RelayError::Invalid)?;
        if !self.policy.is_resident(name) {
            return Err(RelayError::Invalid(format!("{name} is not on this charter's roster")));
        }
        let cred = random_hex(32);
        let now = self.now();
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO identities(name, kind, door, credential_sha256, credential_generation) VALUES (?1,'test-resident',?1,?2,1) \
             ON CONFLICT(name) DO UPDATE SET credential_sha256 = excluded.credential_sha256, \
             credential_generation = credential_generation + 1",
            params![name, sha256_hex(cred.as_bytes())],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO routes(resident, health, introduced, updated_at) VALUES (?1,'READY',1,?2)",
            params![name, now],
        )?;
        event(&tx, now, "ENROLLED", RELAY, None, None, None, json!({
            "identity": name, "door": name,
            "note": "disposable test identity; route pre-qualified for the prototype (commissioning is out of scope)"}))?;
        tx.commit()?;
        Ok(cred)
    }

    // -----------------------------------------------------------------------------------
    // Production installation API (design §5.2, §3.11). These entry points are invoked
    // by the application service only, and in production every one of them is applied
    // from a committed journal record (see the relay-journal crate): the journal is the
    // authority, these methods are its deterministic materialisation.
    // -----------------------------------------------------------------------------------

    /// Open a production ledger. Unlike the prototype constructor this writes nothing:
    /// no founding meta, no start event. Initialisation is an explicit journaled step
    /// (`init_production`), and founding (§5.5) is a later, separate act.
    pub fn open_production(path: &Path, policy: Policy, clock: Arc<dyn Clock>) -> Result<Relay, RelayError> {
        policy.validate().map_err(RelayError::Invalid)?;
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(60))?;
        let _mode: String = conn.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))?;
        conn.execute_batch("PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;")?;
        conn.execute_batch(SCHEMA)?;
        let generation: i64 = conn
            .query_row("SELECT generation FROM writer_epoch WHERE id = 1", [], |r| r.get(0))
            .optional()?
            .unwrap_or(0);
        let tz = policy.tz();
        Ok(Relay {
            conn, clock, policy, tz, generation,
            faults: Faults::default(), crashed: false, path: path.to_path_buf(),
        })
    }

    /// One-time production ledger initialisation (journaled). Idempotent under replay:
    /// the same policy/charter re-applies cleanly; a different one is refused, exactly
    /// like the prototype's founding check. This is NOT the founding event (§5.5).
    pub fn init_production(&mut self, policy_yaml: &str, charter_md: &str, intro_text: &str, name: &str) -> Result<(), RelayError> {
        self.check_alive()?;
        let policy_sha = sha256_hex(policy_yaml.as_bytes());
        let now = self.now();
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(SCHEMA)?;
        let existing: Option<String> = tx
            .query_row("SELECT value FROM meta WHERE key = 'policy_sha256'", [], |r| r.get(0))
            .optional()?;
        if let Some(d) = &existing {
            if *d != policy_sha {
                return Err(RelayError::Invalid(
                    "this ledger was initialised under a different policy; charter, policy and dispatcher are verified together".into()));
            }
            return Ok(());
        }
        tx.execute("INSERT INTO meta(key, value) VALUES ('policy_sha256', ?1)", [&policy_sha])?;
        tx.execute("INSERT INTO meta(key, value) VALUES ('policy_yaml', ?1)", [policy_yaml])?;
        tx.execute("INSERT INTO meta(key, value) VALUES ('charter_sha256', ?1)", [sha256_hex(charter_md.as_bytes())])?;
        tx.execute("INSERT INTO meta(key, value) VALUES ('charter_md', ?1)", [charter_md])?;
        tx.execute("INSERT INTO meta(key, value) VALUES ('intro_text', ?1)", [intro_text])?;
        tx.execute("INSERT INTO meta(key, value) VALUES ('name', ?1)", [name])?;
        tx.execute("INSERT INTO meta(key, value) VALUES ('ledger_kind', 'PRODUCTION')", [])?;
        tx.execute(
            "INSERT OR IGNORE INTO writer_epoch(id, generation, owner, since) VALUES (1, 1, 'Relay', ?1)",
            [now],
        )?;
        event(&tx, now, "LEDGER_INITIALISED", RELAY, None, None, None, json!({
            "policy_sha256": policy_sha, "charter_sha256": sha256_hex(charter_md.as_bytes()),
            "note": "production bundle installed; founding (§5.5) has NOT occurred"}))?;
        tx.commit()?;
        self.generation = 1;
        Ok(())
    }

    /// Provision (or rotate) an identity with an explicit kind and door binding.
    /// Only the credential digest enters the ledger; the secret lives in the door's
    /// root-only credential file.
    pub fn enroll_identity(
        &mut self, name: &str, kind: &str, door: &str, credential_sha256: &str, introduced: bool,
    ) -> Result<(), RelayError> {
        self.check_alive()?;
        let now = self.now();
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO identities(name, kind, door, credential_sha256, credential_generation) VALUES (?1,?2,?3,?4,1) \
             ON CONFLICT(name) DO UPDATE SET kind = excluded.kind, door = excluded.door, \
             credential_sha256 = excluded.credential_sha256, \
             credential_generation = credential_generation + 1",
            params![name, kind, door, credential_sha256],
        )?;
        tx.execute(
            "INSERT INTO routes(resident, health, introduced, updated_at) VALUES (?1,'OFFLINE',?2,?3) \
             ON CONFLICT(resident) DO NOTHING",
            params![name, introduced as i64, now],
        )?;
        event(&tx, now, "ENROLLED", RELAY, None, None, None, json!({
            "identity": name, "kind": kind, "door": door}))?;
        tx.commit()?;
        Ok(())
    }

    /// Bind this materialisation to a writer generation established by the journal
    /// quorum (§3.11 fenced replacement). Journaled; replay reproduces the binding.
    pub fn bind_generation(&mut self, generation: i64, owner: &str) -> Result<(), RelayError> {
        self.check_alive()?;
        let now = self.now();
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO writer_epoch(id, generation, owner, since) VALUES (1, ?1, ?2, ?3) \
             ON CONFLICT(id) DO UPDATE SET generation = excluded.generation, owner = excluded.owner, since = excluded.since",
            params![generation, owner, now],
        )?;
        event(&tx, now, "WRITER_BOUND", RELAY, None, None, None, json!({
            "generation": generation, "owner": owner}))?;
        tx.commit()?;
        self.generation = generation;
        Ok(())
    }

    /// How far this materialisation has applied the journal (local state only,
    /// never journaled: it describes this copy, not the account).
    pub fn applied_seq(&self) -> i64 {
        self.conn
            .query_row("SELECT value FROM meta WHERE key = 'journal_applied_seq'", [], |r| r.get::<_, String>(0))
            .optional()
            .ok()
            .flatten()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    }

    /// Record the local applied position after a journal record has materialised.
    pub fn note_applied(&mut self, seq: u64) {
        let _ = self.conn.execute(
            "INSERT INTO meta(key, value) VALUES ('journal_applied_seq', ?1) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [seq.to_string()],
        );
    }

    /// Relay-internal chartered procedures (§5.6): queue an INTRO turn.
    pub fn queue_intro(&mut self, resident: &str) -> Result<String, RelayError> {
        self.check_alive()?;
        let now = self.now();
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let ctx = Ctx { policy: &self.policy, now, generation: self.generation, tz: self.tz };
        let d = crate::prod::queue_intro(&tx, &ctx, resident)?;
        tx.commit()?;
        Ok(d)
    }

    /// Relay-internal chartered procedures (§5.6): queue a CHECK turn (campaign-bounded).
    pub fn queue_check(&mut self, resident: &str) -> Result<String, RelayError> {
        self.check_alive()?;
        let now = self.now();
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let ctx = Ctx { policy: &self.policy, now, generation: self.generation, tz: self.tz };
        let d = crate::prod::queue_check(&tx, &ctx, resident)?;
        tx.commit()?;
        Ok(d)
    }

    /// Relay-internal chartered procedures (§6.3): queue a PROBE diagnostic turn.
    pub fn queue_probe(&mut self, resident: &str, to: &str, fixture: &[u8]) -> Result<String, RelayError> {
        self.check_alive()?;
        let now = self.now();
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let ctx = Ctx { policy: &self.policy, now, generation: self.generation, tz: self.tz };
        let d = crate::prod::queue_probe(&tx, &ctx, resident, to, fixture)?;
        tx.commit()?;
        Ok(d)
    }

    /// Apply one journaled room call with a deterministic ID seed (§3.11 replay).
    pub fn call_journaled(&mut self, seed: &[u8], credential: &str, op_id: &str, op: RoomOp) -> Result<OpResult, RoomError> {
        crate::ids::seed_ids(seed);
        let r = self.call(credential, op_id, op);
        crate::ids::unseed_ids();
        r
    }

    /// Apply one journaled dispatcher pass with a deterministic ID seed.
    pub fn dispatch_journaled(&mut self, seed: &[u8]) -> Result<usize, RelayError> {
        crate::ids::seed_ids(seed);
        let r = self.dispatch();
        crate::ids::unseed_ids();
        r
    }

    /// Apply one journaled scanner pass with a deterministic ID seed.
    pub fn scan_journaled(&mut self, seed: &[u8]) -> Result<usize, RelayError> {
        crate::ids::seed_ids(seed);
        let r = self.scan();
        crate::ids::unseed_ids();
        r
    }

    fn check_alive(&self) -> Result<(), RelayError> {
        if self.crashed {
            Err(RelayError::Crashed("instance already crashed".into()))
        } else {
            Ok(())
        }
    }

    fn crash_point(&mut self, keys: &[String]) -> Result<(), RelayError> {
        if let Some(k) = self.faults.matches(keys) {
            match self.faults.mode {
                FaultMode::Abort => {
                    eprintln!("relay: injected crash at {k} (process abort)");
                    std::process::abort();
                }
                FaultMode::Poison => {
                    self.crashed = true;
                    return Err(RelayError::Crashed(k));
                }
            }
        }
        Ok(())
    }

    fn authenticate(&self, credential: &str) -> Result<String, RelayError> {
        self.conn
            .query_row("SELECT name FROM identities WHERE credential_sha256 = ?1",
                       [sha256_hex(credential.as_bytes())], |r| r.get(0))
            .optional()?
            .ok_or_else(|| rej(RejectCode::NotAuthenticated, "unknown door credential"))
    }

    fn call_inner(&mut self, credential: &str, op_id: &str, op: RoomOp) -> Result<OpResult, RelayError> {
        self.check_alive()?;
        let actor = self.authenticate(credential)?;
        match &op {
            RoomOp::PullActions => return self.pull_actions(&actor),
            RoomOp::Heartbeat { grant_id, runtime_id } => return self.heartbeat(&actor, grant_id, runtime_id),
            RoomOp::Status { exchange } => return self.status(&actor, exchange),
            RoomOp::Ready => {
                // Capacity is evidence only: it cannot select an item or claim a named letter.
                let now = self.now();
                event(&self.conn, now, "READY_ANNOUNCED", &actor, None, None, None,
                      json!({"note": "capacity announcement; selection remains with the dispatcher"}))?;
                return Ok(OpResult::Recorded);
            }
            _ => {}
        }
        if op_id.is_empty() {
            return Err(rej(RejectCode::MissingOperationId, "mutating operations need a stable operation id"));
        }
        let kind = op.kind();
        let payload = serde_json::to_vec(&op).expect("op serialises");
        let digest = sha256_hex(&payload);
        let now = self.now();
        let result = {
            let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let prior: Option<(String, String)> = tx
                .query_row("SELECT payload_sha256, result FROM commands WHERE actor = ?1 AND op_id = ?2",
                           params![actor, op_id], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?;
            if let Some((d, res)) = prior {
                if d == digest {
                    // Identical repeat: recover the recorded result. Nothing new is committed.
                    return Ok(serde_json::from_str(&res).expect("stored result"));
                }
                Err(rej(RejectCode::Conflict, format!(
                    "operation {op_id} was already accepted with different content; accepted result: {res}")))
            } else {
                let ctx = Ctx { policy: &self.policy, now, generation: self.generation, tz: self.tz };
                match proto::apply(&tx, &ctx, &actor, &op) {
                    Ok(res) => {
                        tx.execute(
                            "INSERT INTO commands(actor, op_id, payload_sha256, kind, result, at) VALUES (?1,?2,?3,?4,?5,?6)",
                            params![actor, op_id, digest, kind, serde_json::to_string(&res).unwrap(), now],
                        )?;
                        let pre = [format!("op_precommit:{kind}"), format!("op_precommit:{kind}:{actor}")];
                        if let Some(k) = self.faults.matches(&pre) {
                            drop(tx); // uncommitted work is rolled back, exactly as on process death
                            match self.faults.mode {
                                FaultMode::Abort => {
                                    eprintln!("relay: injected crash at {k} (process abort)");
                                    std::process::abort();
                                }
                                FaultMode::Poison => {
                                    self.crashed = true;
                                    return Err(RelayError::Crashed(k));
                                }
                            }
                        }
                        tx.commit()?;
                        Ok(res)
                    }
                    Err(e) => Err(e),
                }
            }
        };
        match &result {
            Ok(_) => {
                self.crash_point(&[format!("op_commit:{kind}"), format!("op_commit:{kind}:{actor}")])?;
            }
            Err(RelayError::Rejected(r)) => {
                // Rejections change nothing; they are still part of the attributable record.
                let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let (grant, exch) = op_refs(&tx, &op);
                event(&tx, now, "REJECTED", &actor, exch.as_deref(), None, grant.as_deref(), json!({
                    "op": kind, "op_id": op_id, "code": r.code, "detail": r.detail}))?;
                tx.commit()?;
            }
            Err(_) => {}
        }
        result
    }

    fn pull_actions(&mut self, actor: &str) -> Result<OpResult, RelayError> {
        let rows: Vec<String> = {
            let mut st = self.conn.prepare(
                "SELECT payload FROM outbox WHERE door = ?1 AND state IN ('PENDING','FETCHED') ORDER BY rowid")?;
            let v = st.query_map([actor], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
            v
        };
        if !rows.is_empty() {
            self.conn.execute(
                "UPDATE outbox SET state = 'FETCHED', fetch_count = fetch_count + 1 \
                 WHERE door = ?1 AND state IN ('PENDING','FETCHED')", [actor])?;
        }
        Ok(OpResult::Actions {
            actions: rows.iter().map(|p| serde_json::from_str(p).expect("stored action")).collect(),
        })
    }

    fn heartbeat(&mut self, actor: &str, grant_id: &str, runtime_id: &str) -> Result<OpResult, RelayError> {
        let n = self.conn.execute(
            "UPDATE grants SET last_heartbeat_at = ?4 WHERE (id = ?1 OR display = ?1) AND resident_id = ?2 \
             AND runtime_id = ?3 AND released_at IS NULL",
            params![grant_id, actor, runtime_id, self.clock.now_ms()],
        )?;
        if n == 0 {
            return Err(rej(RejectCode::GrantNotLive, "no live admitted grant for this runtime"));
        }
        Ok(OpResult::Recorded)
    }

    fn status(&mut self, actor: &str, key: &str) -> Result<OpResult, RelayError> {
        let ex = rows::exchange(&self.conn, key)?
            .ok_or_else(|| rej(RejectCode::UnknownExchange, format!("no item {key}")))?;
        let granted_to_actor: i64 = self.conn.query_row(
            "SELECT count(*) FROM grants WHERE exchange_id = ?1 AND resident_id = ?2", params![ex.id, actor], |r| r.get(0))?;
        if ex.author != actor && granted_to_actor == 0 {
            return Err(rej(RejectCode::NotEntitled, format!("{} is not visible to {actor}", ex.display)));
        }
        Ok(OpResult::Status { display: ex.display, state: ex.state, outcome: ex.outcome, return_disposition: ex.return_disposition })
    }

    /// One dispatcher pass: grant the eligible head of each resident's FIFO.
    /// Production also dispatches invited guests (their eligibility is the invitation).
    pub fn dispatch(&mut self) -> Result<usize, RelayError> {
        self.check_alive()?;
        let mut granted = 0;
        let mut roster = self.policy.residents.clone();
        roster.extend(self.policy.eligible_guests.clone());
        for r in roster {
            let now = self.clock.now_ms();
            let outcome = {
                let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let ctx = Ctx { policy: &self.policy, now, generation: self.generation, tz: self.tz };
                match proto::dispatch_resident(&tx, &ctx, &r) {
                    Ok(Some(display)) => {
                        tx.commit()?;
                        Some(display)
                    }
                    Ok(None) => {
                        tx.commit()?;
                        None
                    }
                    // A concurrent scan won the race: the partial unique index held. Roll back.
                    Err(RelayError::Db(e)) if is_constraint(&e) => None,
                    Err(e) => return Err(e),
                }
            };
            if let Some(display) = outcome {
                granted += 1;
                let purpose: String =
                    self.conn.query_row("SELECT purpose FROM grants WHERE display = ?1", [&display], |x| x.get(0))?;
                self.crash_point(&[
                    "grant_commit".to_string(),
                    format!("grant_commit:{purpose}"),
                    format!("grant_commit:{purpose}:{r}"),
                ])?;
            }
        }
        Ok(granted)
    }

    /// One deadline-scanner pass (design §3.7).
    pub fn scan(&mut self) -> Result<usize, RelayError> {
        self.check_alive()?;
        let now = self.clock.now_ms();
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let ctx = Ctx { policy: &self.policy, now, generation: self.generation, tz: self.tz };
        let n = proto::scan(&tx, &ctx)?;
        tx.commit()?;
        Ok(n)
    }

    /// Earliest future time at which the scanner or dispatcher has something to do.
    pub fn next_timer(&self) -> Result<Option<i64>, RelayError> {
        crate::timers::next_timer(&self.conn, &self.policy, self.clock.now_ms())
    }

    /// Project index entries to the Discord observer adapter (metadata only; custody policy §2.5).
    pub fn project(&mut self, obs: &mut dyn DiscordObserver) -> Result<usize, RelayError> {
        self.check_alive()?;
        let entries: Vec<IndexEntry> = {
            let mut st = self.conn.prepare(
                "SELECT e.display, e.kind, e.author, e.recipient, e.thread, e.state, e.outcome, e.return_disposition, \
                 e.condition, e.accepted_at, e.body_sha256, length(e.body), \
                 (SELECT max(seq) FROM events v WHERE v.exchange_id = e.id) AS last_seq \
                 FROM exchanges e LEFT JOIN projections p ON p.item = e.display \
                 WHERE (SELECT max(seq) FROM events v WHERE v.exchange_id = e.id) > COALESCE(p.published_seq, 0) \
                 ORDER BY e.accepted_seq")?;
            let v = st
                .query_map([], |r| {
                    Ok(IndexEntry {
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
        let mut n = 0;
        for mut e in entries {
            e.viewer_link = format!("relay-viewer://item/{}", e.item);
            match obs.publish_index(&e) {
                Ok(tref) => {
                    self.conn.execute(
                        "INSERT INTO projections(item, published_seq, transport_ref) VALUES (?1,?2,?3) \
                         ON CONFLICT(item) DO UPDATE SET published_seq = excluded.published_seq, transport_ref = excluded.transport_ref",
                        params![e.item, e.version, tref],
                    )?;
                    n += 1;
                }
                Err(_) => break, // an outage delays the projection; the ledger preserves the account
            }
        }
        Ok(n)
    }
}

fn op_refs(c: &Connection, op: &RoomOp) -> (Option<String>, Option<String>) {
    let gid = match op {
        RoomOp::Enter { grant_id, .. }
        | RoomOp::Receipt { grant_id, .. }
        | RoomOp::Terminated { grant_id, .. }
        | RoomOp::Tool { grant_id, .. } => Some(grant_id.clone()),
        _ => None,
    };
    let g = gid.as_deref().and_then(|g| rows::grant(c, g).ok().flatten());
    (g.as_ref().map(|g| g.id.clone()), g.and_then(|g| g.exchange_id))
}

impl Room for Relay {
    fn call(&mut self, credential: &str, op_id: &str, op: RoomOp) -> Result<OpResult, RoomError> {
        match self.call_inner(credential, op_id, op) {
            Ok(r) => Ok(r),
            Err(RelayError::Rejected(r)) => Err(RoomError::Rejected(r)),
            Err(e) => Err(RoomError::Unavailable(e.to_string())),
        }
    }
}
