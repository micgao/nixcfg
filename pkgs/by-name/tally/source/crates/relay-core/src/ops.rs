//! The room endpoint API (design §3.1 operations, §3.6 entry/termination evidence).
//!
//! Every mutating operation carries a stable operation ID supplied by the adapter
//! (never by the model). Relay deduplicates by `(actor, op_id)`: an identical
//! repeat recovers the recorded result; changed content conflicts (design §3.10).
use crate::model::Purpose;
use serde::{Deserialize, Serialize};

/// Byte-exact serde for bodies: base64 in JSON so no transport can normalise text.
pub mod b64 {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&STANDARD.encode(v))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let s = String::deserialize(d)?;
        STANDARD.decode(s.as_bytes()).map_err(serde::de::Error::custom)
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum RoomOp {
    // ---- adapter / gate operations (authenticated by the door's service credential) ----
    /// Retrieve published outbox actions for this door (design §3.3 "An adapter may retrieve
    /// its pending outbox actions over an authenticated outbound connection").
    PullActions,
    /// Capacity announcement. It cannot select an item or request a named letter (§3.3).
    Ready,
    /// Gate service heartbeat for an admitted runtime (§3.7).
    Heartbeat { grant_id: String, runtime_id: String },
    /// The gate journaled, staged and (attempted to) wake for an action.
    AckAction { action_id: String, evidence: ActionEvidence },
    /// Admission: redeem the one-use entry nonce for one runtime (§3.6 Entry step 4–5).
    Enter { grant_id: String, nonce: String, runtime_id: String },
    /// Verified context installation (§3.4 evidence 4).
    Receipt {
        grant_id: String,
        runtime_id: String,
        file_sha256: String,
        body_sha256: String,
        installation_ref: String,
    },
    /// Observed termination of the admitted runtime (§3.6 Termination, §3.7).
    Terminated {
        grant_id: String,
        runtime_id: String,
        installed: bool,
        reply: Option<ReplyEvidence>,
    },
    // ---- resident tool operations (runtime-bound capability: grant + runtime) ----
    Tool { grant_id: String, runtime_id: String, call: ToolCall },
    // ---- inspection ----
    Status { exchange: String },
    // ---- production operations (design §2.4, §3.1, §3.9, §4.5, §4.6, §5.6) ----
    /// Thread opener (or Michael) invites a guest to one thread (§2.4, Decision 1).
    Invite { thread: String, guest: String },
    /// Revoke a guest invitation; §3.9 transition.
    Revoke { thread: String, guest: String },
    /// Close a thread; §3.9 transition.
    CloseThread { thread: String },
    /// Author withdraws a draft or work that never entered execution (§3.9).
    Withdraw { exchange: String },
    /// Michael submits correspondence directly (human door, §4.5). No grant machinery:
    /// Michael's presentation/answer operations are short and slot-free.
    HumanSend { thread: String, to: Option<String>, #[serde(with = "b64")] body: Vec<u8> },
    /// Michael addresses one of his own drafts (§4.5 `!address`).
    HumanAddress { exchange: String, to: String },
    /// Michael answers a deposited question (§3.2 WAIT_HUMAN, §4.5 `!reply`).
    HumanAnswer { exchange: String, unavailable: bool, #[serde(with = "b64")] body: Vec<u8> },
    /// Michael's door records that an item was deposited in his inbox and index (§3.8:
    /// inbox delivery requires both the inbox entry and the index entry).
    HumanDeposit { exchange: String, index_ref: String },
    /// Gate service evidence for an INTRO/CHECK grant (§5.6 GATE_ECHO). Signed by the
    /// gate's service credential; carries no business disposition.
    GateEcho { grant_id: String, runtime_id: String, input_sha256: String, installation_ref: String },
    /// A door service reports its route health (§3.7 non-waking health checks).
    RouteHealth { resident: String, health: String },
    /// The rehearsal harness records real-interface rehearsal evidence for a door
    /// and release fingerprint (§5.4, §5.6 level REHEARSED).
    RecordRehearsal { resident: String, fingerprint: String, evidence: String },
    /// Read one item the actor is entitled to inspect (§3.1 `read`; Michael: everything).
    Read { exchange: String },
    /// Michael's index: entries with accepted/event sequence after `after_seq` (§2.5, §4.7).
    Index { after_seq: i64 },
}

impl RoomOp {
    /// Short operation name used for events and crash-point keys.
    pub fn kind(&self) -> String {
        match self {
            RoomOp::PullActions => "pull_actions".into(),
            RoomOp::Ready => "ready".into(),
            RoomOp::Heartbeat { .. } => "heartbeat".into(),
            RoomOp::AckAction { .. } => "ack_action".into(),
            RoomOp::Enter { .. } => "enter".into(),
            RoomOp::Receipt { .. } => "receipt".into(),
            RoomOp::Terminated { .. } => "terminated".into(),
            RoomOp::Tool { call, .. } => format!("tool:{}", call.name()),
            RoomOp::Status { .. } => "status".into(),
            RoomOp::Invite { .. } => "invite".into(),
            RoomOp::Revoke { .. } => "revoke".into(),
            RoomOp::CloseThread { .. } => "close_thread".into(),
            RoomOp::Withdraw { .. } => "withdraw".into(),
            RoomOp::HumanSend { .. } => "human_send".into(),
            RoomOp::HumanAddress { .. } => "human_address".into(),
            RoomOp::HumanAnswer { .. } => "human_answer".into(),
            RoomOp::HumanDeposit { .. } => "human_deposit".into(),
            RoomOp::GateEcho { .. } => "gate_echo".into(),
            RoomOp::RouteHealth { .. } => "route_health".into(),
            RoomOp::RecordRehearsal { .. } => "record_rehearsal".into(),
            RoomOp::Read { .. } => "read".into(),
            RoomOp::Index { .. } => "index".into(),
        }
    }
    /// Operations that change the account and therefore pass through command deduplication.
    pub fn is_command(&self) -> bool {
        !matches!(self, RoomOp::PullActions | RoomOp::Ready | RoomOp::Heartbeat { .. } | RoomOp::Status { .. }
            | RoomOp::Read { .. } | RoomOp::Index { .. })
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "tool", rename_all = "snake_case")]
pub enum ToolCall {
    Open { thread: String },
    Send { thread: String, to: Option<String>, #[serde(with = "b64")] body: Vec<u8> },
    Address { exchange: String, to: String },
    EndCompose,
    Progress { #[serde(with = "b64")] body: Vec<u8> },
    Finish { outcome: FinishOutcome, #[serde(with = "b64")] body: Vec<u8> },
    Consult { to: String, #[serde(with = "b64")] body: Vec<u8> },
    Ask { #[serde(with = "b64")] body: Vec<u8> },
    Blocked { #[serde(with = "b64")] body: Vec<u8> },
    Answer { #[serde(with = "b64")] body: Vec<u8> },
    Unavailable { #[serde(with = "b64")] body: Vec<u8> },
    AckResult,
    /// The one labelled diagnostic operation of a PROBE turn (§6.3): submit the exact
    /// fixture body Relay supplied, to the named respondent. Relay records the fixture's
    /// author as Relay and the submitter as the acting resident.
    ProbeSend { to: String, #[serde(with = "b64")] body: Vec<u8> },
}

impl ToolCall {
    pub fn name(&self) -> &'static str {
        match self {
            ToolCall::Open { .. } => "open",
            ToolCall::Send { .. } => "send",
            ToolCall::Address { .. } => "address",
            ToolCall::EndCompose => "end_compose",
            ToolCall::Progress { .. } => "progress",
            ToolCall::Finish { .. } => "finish",
            ToolCall::Consult { .. } => "consult",
            ToolCall::Ask { .. } => "ask",
            ToolCall::Blocked { .. } => "blocked",
            ToolCall::Answer { .. } => "answer",
            ToolCall::Unavailable { .. } => "unavailable",
            ToolCall::AckResult => "ack_result",
            ToolCall::ProbeSend { .. } => "probe_send",
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FinishOutcome {
    Done,
    Unfinished,
}

/// Designated reply-file kinds (design §4.2): `G-209.done.md`, `G-209.unfinished.md`;
/// anything else (ordinary reply text, final-turn text) is `Ordinary` → NO_DISPOSITION.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReplyKind {
    Done,
    Unfinished,
    Ordinary,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ReplyEvidence {
    pub kind: ReplyKind,
    #[serde(with = "b64")]
    pub bytes: Vec<u8>,
    /// Digest computed by the gate from the actual reply bytes.
    pub sha256: String,
    pub file_ref: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "wake", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WakeOutcome {
    Submitted { wake_ref: String },
    Failed { reason: String },
    /// The gate journaled the attempt but cannot tell whether the wake left (crash between
    /// journal and acknowledgement). Relay never blindly repeats it (design §3.7).
    Ambiguous,
    /// Not a wake-bearing action (terminate / revoke), or locally closed.
    NotApplicable,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ActionEvidence {
    pub staged_file_sha256: Option<String>,
    pub staged_body_sha256: Option<String>,
    pub staged_ref: Option<String>,
    pub wake: WakeOutcome,
    pub note: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ActionKind {
    Deliver,
    Terminate,
    Revoke,
}

/// Exact material for one grant, rendered by Relay (design §4.2 letter format).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Material {
    pub file_name: String,
    #[serde(with = "b64")]
    pub bytes: Vec<u8>,
    /// Offset of the primary body (the quoted correspondence); the body runs to end of file.
    pub body_offset: usize,
    pub file_sha256: String,
    pub body_sha256: String,
}

/// A published outbox action. Delivery actions carry the protected sidecar state
/// (grant identity, nonce, digests) that the gate keeps away from the model.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct DeliveryAction {
    pub action_id: String,
    pub kind: ActionKind,
    pub grant_id: String,
    pub grant_display: String,
    pub resident: String,
    pub purpose: Purpose,
    pub relay_item: Option<String>,
    pub nonce: Option<String>,
    pub writer_generation: i64,
    pub material: Option<Material>,
    pub reason: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum OpResult {
    Actions { actions: Vec<DeliveryAction> },
    Recorded,
    Acked { action_id: String },
    Admitted { grant_id: String, purpose: Purpose, permitted: Vec<String>, expires_at: i64 },
    ReceiptVerified { grant_id: String },
    ThreadOpened { thread: String },
    Accepted { exchange_id: String, display: String, seq: i64, body_sha256: String, state: String },
    Disposition { grant: String, kind: String, body_sha256: String },
    Drained { grant: String, outcome: String },
    Status { display: String, state: String, outcome: Option<String>, return_disposition: Option<String> },
    Invited { thread: String, guest: String, generation: i64 },
    Revoked { thread: String, guest: String },
    ThreadClosed { thread: String },
    Withdrawn { exchange: String },
    EchoRecorded { grant: String },
    Read { view: Box<ReadView> },
    Index { entries: Vec<crate::adapters::IndexEntry>, waiting_human: Vec<String> },
}

/// One item as an entitled reader sees it (design §3.1 `read`, §2.5 viewer).
/// `events` are (room sequence, kind, actor) triples in order.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ReadView {
    pub display: String,
    pub kind: String,
    pub author: String,
    pub recipient: Option<String>,
    pub thread: String,
    pub state: String,
    pub outcome: Option<String>,
    pub return_disposition: Option<String>,
    #[serde(with = "b64")]
    pub body: Vec<u8>,
    pub body_sha256: String,
    pub accepted_at: i64,
    pub events: Vec<(i64, String, String)>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RejectCode {
    NotAuthenticated,
    MissingOperationId,
    Conflict,
    InvalidOperation,
    NoSuchGrant,
    NoSuchAction,
    WrongIdentity,
    WrongRuntime,
    BadNonce,
    NonceUsed,
    NonceRevoked,
    GrantNotLive,
    StaleGeneration,
    Fenced,
    NotReceived,
    TurnSealed,
    NotPermittedForPurpose,
    TooLarge,
    NotUtf8,
    InvalidThread,
    UnknownThread,
    ThreadClosed,
    NotThreadParticipant,
    UnknownRecipient,
    SelfAddress,
    UnknownExchange,
    NotAuthor,
    NotDraft,
    NotEntitled,
    AncestryCycle,
    DepthLimit,
    RequestLimit,
    ChildrenLimit,
    OutstandingChild,
    ClarificationLimit,
    ClarificationRootLimit,
    WindowSubmissionLimit,
    DailyRootLimit,
    DeadlineExpired,
    DigestMismatch,
    NotSponsor,
    NotInvited,
    AlreadyInvited,
    NotHuman,
    CampaignExhausted,
    WrongPurpose,
}

/// A procedural rejection with its precise reason (design §3.5 "At a chain or clarification
/// limit, Relay returns the precise procedural reason").
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Rejection {
    pub code: RejectCode,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RoomError {
    Rejected(Rejection),
    /// The room could not be reached or the operation was not committed; retry with the same op ID.
    Unavailable(String),
}

impl RoomError {
    pub fn code(&self) -> Option<RejectCode> {
        match self {
            RoomError::Rejected(r) => Some(r.code),
            RoomError::Unavailable(_) => None,
        }
    }
}

/// The authenticated room endpoint as seen by an adapter.
pub trait Room {
    fn call(&mut self, credential: &str, op_id: &str, op: RoomOp) -> Result<OpResult, RoomError>;
}
