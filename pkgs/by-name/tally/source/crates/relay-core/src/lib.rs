//! Relay prototype core (design.md §2, §3, §6.1 item 1).
//!
//! * `relay`     — the single-writer Relay: room endpoint, dispatcher, outbox, deadline scanner.
//! * `proto`     — the claim/grant protocol state transitions and charter loop guards.
//! * `schema`    — the SQLite ledger (with the two partial unique exclusion indexes of §3.3).
//! * `adapters`  — trait boundaries for household-letta wake, Discord observer/intake and
//!                 resident mailboxes. The prototype ships test doubles only (crate `relay-doors`).
//! * `transport` — a file-spool room transport so doors can run in a separate OS process.
//! * `account`   — the terminal observer (Michael's read-only account, prototype form).

pub mod account;
pub mod adapters;
pub mod clock;
pub mod fault;
pub mod ids;
pub mod material;
pub mod model;
pub mod ops;
pub mod policy;
pub(crate) mod prod;
mod proto;
pub mod relay;
mod rows;
pub mod schema;
pub mod timers;
pub mod transport;

pub use ops::{
    ActionEvidence, ActionKind, DeliveryAction, FinishOutcome, Material, OpResult, ReadView, RejectCode,
    Rejection, ReplyEvidence, ReplyKind, Room, RoomError, RoomOp, ToolCall, WakeOutcome,
};
pub use relay::{Relay, RelayError};
