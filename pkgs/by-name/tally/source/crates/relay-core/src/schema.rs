//! The SQLite ledger (design §3.10 records). Single writer; WAL; synchronous=FULL.
//!
//! Exclusion is enforced by the database itself, not only by dispatcher logic:
//! the two partial unique indexes are exactly those of design §3.3.

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

-- Current application writer generation (design §3.11). The prototype has one host and
-- no replicated journal; the generation is still checked at grant and at entry.
CREATE TABLE IF NOT EXISTS writer_epoch (
  id         INTEGER PRIMARY KEY CHECK (id = 1),
  generation INTEGER NOT NULL,
  owner      TEXT NOT NULL,
  since      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS counters (
  name  TEXT PRIMARY KEY,
  value INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS identities (
  name                  TEXT PRIMARY KEY,
  kind                  TEXT NOT NULL,
  door                  TEXT NOT NULL,
  credential_sha256     TEXT NOT NULL UNIQUE,
  credential_generation INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS routes (
  resident   TEXT PRIMARY KEY REFERENCES identities(name),
  health     TEXT NOT NULL,          -- READY | OFFLINE
  introduced INTEGER NOT NULL,       -- eligibility condition on the door (§3.3)
  updated_at INTEGER NOT NULL,
  release_fingerprint TEXT           -- current release fingerprint of the door (§3.10, §5.8)
);

-- Guest invitations (design §2.4, §3.10). A mention has no membership effect; only a
-- recorded invitation confers thread-scoped access, with a generation per invitation.
CREATE TABLE IF NOT EXISTS invitations (
  thread          TEXT NOT NULL REFERENCES threads(id),
  guest           TEXT NOT NULL,
  sponsor         TEXT NOT NULL,
  generation      INTEGER NOT NULL,
  effective_seq   INTEGER NOT NULL,
  active          INTEGER NOT NULL DEFAULT 1,
  created_at      INTEGER NOT NULL,
  revoked_at      INTEGER,
  PRIMARY KEY (thread, guest, generation)
);
CREATE INDEX IF NOT EXISTS invitations_guest ON invitations(guest, active);

-- Per-door, per-release qualification records (design §5.6 capability ladder, §3.10).
CREATE TABLE IF NOT EXISTS qualifications (
  resident            TEXT NOT NULL,
  door                TEXT NOT NULL,
  release_fingerprint TEXT NOT NULL,
  level               TEXT NOT NULL,  -- UNAVAILABLE | REHEARSED | CONTACTED | IN_SERVICE | RESIDENT_OPS_VERIFIED
  rehearsal_evidence  TEXT,
  intro_item          TEXT,
  intro_installed_ref TEXT,
  intro_received_at   INTEGER,
  echo_at             INTEGER,
  echo_input_sha256   TEXT,
  drained_at          INTEGER,
  ops_retrieval       INTEGER NOT NULL DEFAULT 0,
  ops_send            INTEGER NOT NULL DEFAULT 0,
  ops_disposition     INTEGER NOT NULL DEFAULT 0,
  ops_reply_file      INTEGER NOT NULL DEFAULT 0,
  ops_result_receipt  INTEGER NOT NULL DEFAULT 0,
  updated_at          INTEGER NOT NULL,
  PRIMARY KEY (resident, release_fingerprint)
);

-- Bounded diagnostic / qualification campaigns (design §5.7, §3.10). Counters here can
-- never be reset by a restart, duplicate event, readiness announcement or credential
-- renewal: they live in the same ledger as everything else.
CREATE TABLE IF NOT EXISTS campaigns (
  id                  TEXT PRIMARY KEY,
  kind                TEXT NOT NULL,  -- TECHNICAL | DIAGNOSTIC
  resident            TEXT NOT NULL,
  door                TEXT NOT NULL,
  release_fingerprint TEXT NOT NULL,
  state               TEXT NOT NULL,  -- OPEN | STALLED | INCOMPLETE | COMPLETE | EXPIRED
  attempts            INTEGER NOT NULL DEFAULT 0,
  diagnostic_starts   INTEGER NOT NULL DEFAULT 0,
  day_key             TEXT,
  first_attempt_at    INTEGER,
  last_attempt_at     INTEGER,
  next_eligible_at    INTEGER,
  expires_at          INTEGER,
  detail              TEXT
);
CREATE UNIQUE INDEX IF NOT EXISTS one_open_campaign
  ON campaigns(resident, kind, release_fingerprint)
  WHERE state = 'OPEN';

CREATE TABLE IF NOT EXISTS threads (
  id          TEXT PRIMARY KEY,
  opener      TEXT NOT NULL,
  created_seq INTEGER NOT NULL,
  closed      INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS exchanges (
  id                 TEXT PRIMARY KEY,
  display            TEXT NOT NULL UNIQUE,
  kind               TEXT NOT NULL,       -- REQUEST | CLARIFICATION
  author             TEXT NOT NULL,
  recipient          TEXT,
  thread             TEXT NOT NULL REFERENCES threads(id),
  root_id            TEXT NOT NULL,
  parent_id          TEXT,
  depth              INTEGER NOT NULL,
  body               BLOB NOT NULL,
  body_sha256        TEXT NOT NULL,
  state              TEXT NOT NULL,
  outcome            TEXT,
  return_disposition TEXT,
  condition          TEXT,
  accepted_seq       INTEGER NOT NULL,
  accepted_at        INTEGER NOT NULL,
  root_deadline      INTEGER NOT NULL,
  created_by_grant   TEXT,
  timer_at           INTEGER,
  timed_yields       INTEGER NOT NULL DEFAULT 0,
  clarifications     INTEGER NOT NULL DEFAULT 0,
  children           INTEGER NOT NULL DEFAULT 0,
  blocker            BLOB
);
CREATE INDEX IF NOT EXISTS exchanges_root ON exchanges(root_id);

CREATE TABLE IF NOT EXISTS turns (
  id               TEXT PRIMARY KEY,
  display          TEXT NOT NULL UNIQUE,
  purpose          TEXT NOT NULL,
  exchange_id      TEXT,
  return_id        TEXT,
  resident         TEXT NOT NULL,
  ready_seq        INTEGER NOT NULL,
  ready_at         INTEGER NOT NULL,
  next_eligible_at INTEGER NOT NULL,
  state            TEXT NOT NULL,
  condition        TEXT,
  presentations    INTEGER NOT NULL DEFAULT 0,
  expires_at       INTEGER,
  window_key       TEXT
);
CREATE INDEX IF NOT EXISTS turns_fifo ON turns(resident, state, ready_seq);
-- A missed composing window creates no backlog: at most one COMPOSE turn per resident per window.
CREATE UNIQUE INDEX IF NOT EXISTS one_compose_turn_per_window
  ON turns(resident, window_key) WHERE window_key IS NOT NULL;

CREATE TABLE IF NOT EXISTS grants (
  id                     TEXT PRIMARY KEY,
  display                TEXT NOT NULL UNIQUE,
  turn_id                TEXT NOT NULL REFERENCES turns(id),
  exchange_id            TEXT,
  resident_id            TEXT NOT NULL,
  door                   TEXT NOT NULL,
  purpose                TEXT NOT NULL,
  writer_generation      INTEGER NOT NULL,
  entry_nonce            TEXT NOT NULL,
  nonce_state            TEXT NOT NULL,   -- UNUSED | REDEEMED | REVOKED
  runtime_id             TEXT,
  authority              TEXT NOT NULL,   -- LIVE | SEALED | REVOKED
  material_file_sha256   TEXT NOT NULL,
  material_body_sha256   TEXT NOT NULL,
  granted_at             INTEGER NOT NULL,
  presented_at           INTEGER,
  entered_at             INTEGER,
  received_at            INTEGER,
  received_ref           TEXT,
  last_heartbeat_at      INTEGER,
  sealed_at              INTEGER,
  terminate_requested_at INTEGER,
  drained_at             INTEGER,
  released_at            INTEGER,
  release_reason         TEXT
);

-- design §3.3, verbatim
CREATE UNIQUE INDEX IF NOT EXISTS one_live_grant_per_resident
ON grants(resident_id)
WHERE released_at IS NULL;

CREATE UNIQUE INDEX IF NOT EXISTS one_live_grant_per_exchange
ON grants(exchange_id)
WHERE released_at IS NULL;

CREATE TABLE IF NOT EXISTS dispositions (
  grant_id    TEXT PRIMARY KEY REFERENCES grants(id),
  kind        TEXT NOT NULL,     -- DONE | UNFINISHED | CONSULT | ASK | BLOCKED | ANSWER | UNAVAILABLE | ACK | END
  target      TEXT,
  body        BLOB NOT NULL,
  body_sha256 TEXT NOT NULL,
  recorded_at INTEGER NOT NULL
);

-- An unresolved previous execution blocks new grants for the resident (design §3.3, §3.7).
CREATE TABLE IF NOT EXISTS execution_fences (
  resident   TEXT PRIMARY KEY,
  grant_id   TEXT NOT NULL,
  runtime_id TEXT,
  reason     TEXT NOT NULL,
  since      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS returns (
  id              TEXT PRIMARY KEY,
  source_exchange TEXT NOT NULL UNIQUE REFERENCES exchanges(id),
  destination     TEXT NOT NULL,
  outcome         TEXT NOT NULL,
  body            BLOB NOT NULL,
  body_sha256     TEXT NOT NULL,
  relay_note      TEXT,
  state           TEXT NOT NULL,
  resumption_turn TEXT,
  deadline        INTEGER NOT NULL,
  created_at      INTEGER NOT NULL,
  received_at     INTEGER
);

-- Durable command identities (design §3.10). Only accepted commands are recorded, so a
-- procedurally rejected disposition does not consume the terminal-disposition slot.
CREATE TABLE IF NOT EXISTS commands (
  actor          TEXT NOT NULL,
  op_id          TEXT NOT NULL,
  payload_sha256 TEXT NOT NULL,
  kind           TEXT NOT NULL,
  result         TEXT NOT NULL,
  at             INTEGER NOT NULL,
  PRIMARY KEY (actor, op_id)
);

-- Ordered immutable transitions; `seq` is the room sequence.
CREATE TABLE IF NOT EXISTS events (
  seq         INTEGER PRIMARY KEY AUTOINCREMENT,
  at          INTEGER NOT NULL,
  kind        TEXT NOT NULL,
  actor       TEXT NOT NULL,
  exchange_id TEXT,
  turn_id     TEXT,
  grant_id    TEXT,
  detail      TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS events_exchange ON events(exchange_id, seq);
CREATE TRIGGER IF NOT EXISTS events_are_immutable_u BEFORE UPDATE ON events
  BEGIN SELECT RAISE(ABORT, 'events are immutable'); END;
CREATE TRIGGER IF NOT EXISTS events_are_immutable_d BEFORE DELETE ON events
  BEGIN SELECT RAISE(ABORT, 'events are immutable'); END;

-- Durable outbox (design §3.3). The unique action key prevents repeated scans from
-- creating additional delivery actions.
CREATE TABLE IF NOT EXISTS outbox (
  id          TEXT PRIMARY KEY,
  action_key  TEXT NOT NULL UNIQUE,
  kind        TEXT NOT NULL,     -- DELIVER | TERMINATE | REVOKE
  door        TEXT NOT NULL,
  grant_id    TEXT NOT NULL,
  payload     TEXT NOT NULL,
  state       TEXT NOT NULL,     -- PENDING | FETCHED | ACKED | SUPERSEDED
  created_at  INTEGER NOT NULL,
  fetch_count INTEGER NOT NULL DEFAULT 0,
  acked_at    INTEGER,
  evidence    TEXT
);

-- Wake allowance reservations (autonomous start limits, design §2.1).
CREATE TABLE IF NOT EXISTS starts (
  resident TEXT NOT NULL,
  at       INTEGER NOT NULL,
  grant_id TEXT NOT NULL UNIQUE
);
CREATE INDEX IF NOT EXISTS starts_by_resident ON starts(resident, at);

-- One obstruction creates one incident for the affected door (design §2.5).
CREATE TABLE IF NOT EXISTS incidents (
  id         TEXT PRIMARY KEY,
  display    TEXT NOT NULL UNIQUE,
  door       TEXT NOT NULL,
  kind       TEXT NOT NULL,
  opened_at  INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  updates    INTEGER NOT NULL DEFAULT 0,
  notes      TEXT NOT NULL,
  closed_at  INTEGER
);
CREATE UNIQUE INDEX IF NOT EXISTS one_open_incident_per_door_kind
  ON incidents(door, kind) WHERE closed_at IS NULL;

-- Discord observer projection cursor (design §4.7: stable reference, last-published version).
CREATE TABLE IF NOT EXISTS projections (
  item           TEXT PRIMARY KEY,
  published_seq  INTEGER NOT NULL,
  transport_ref  TEXT
);
"#;
