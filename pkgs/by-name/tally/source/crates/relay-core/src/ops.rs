use crate::model::Purpose;
use serde::{Deserialize, Serialize};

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
    PullActions,
    Ready,
    Heartbeat { grant_id: String, runtime_id: String },
    AckAction { action_id: String, evidence: ActionEvidence },
    Enter { grant_id: String, nonce: String, runtime_id: String },
    Receipt {
        grant_id: String,
        runtime_id: String,
        file_sha256: String,
        body_sha256: String,
        installation_ref: String,
    },
    Terminated {
        grant_id: String,
        runtime_id: String,
        installed: bool,
        reply: Option<ReplyEvidence>,
    },
    Tool { grant_id: String, runtime_id: String, call: ToolCall },
    Status { exchange: String },
    Invite { thread: String, guest: String },
    Revoke { thread: String, guest: String },
    CloseThread { thread: String },
    Withdraw { exchange: String },
    HumanSend { thread: String, to: Option<String>, #[serde(with = "b64")] body: Vec<u8> },
    HumanAddress { exchange: String, to: String },
    HumanAnswer { exchange: String, unavailable: bool, #[serde(with = "b64")] body: Vec<u8> },
    HumanDeposit { exchange: String, index_ref: String },
    GateEcho { grant_id: String, runtime_id: String, input_sha256: String, installation_ref: String },
    RouteHealth { resident: String, health: String },
    RecordRehearsal { resident: String, fingerprint: String, evidence: String },
    Read { exchange: String },
    Index { after_seq: i64 },
}

impl RoomOp {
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
    pub sha256: String,
    pub file_ref: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "wake", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WakeOutcome {
    Submitted { wake_ref: String },
    Failed { reason: String },
    Ambiguous,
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

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Material {
    pub file_name: String,
    #[serde(with = "b64")]
    pub bytes: Vec<u8>,
    pub body_offset: usize,
    pub file_sha256: String,
    pub body_sha256: String,
}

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

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Rejection {
    pub code: RejectCode,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RoomError {
    Rejected(Rejection),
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

pub trait Room {
    fn call(&mut self, credential: &str, op_id: &str, op: RoomOp) -> Result<OpResult, RoomError>;
}
