//! Adapter trait boundaries (design §4). The prototype ships **test doubles only**
//! (crate `relay-doors::doubles`). No implementation in this workspace contacts the real
//! household-letta service, Discord, any resident, or the Languid trial.
use crate::ops::{DeliveryAction, ReplyEvidence, ReplyKind};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------------------
// household-letta direct wake (Puck/Slork lane, design §4.2)
// ---------------------------------------------------------------------------------------

/// The wake carries an opaque reference and authenticated Relay attribution. It carries
/// no unprotected work body (design §3.6 Entry step 3).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WakeMessage {
    pub opaque_ref: String,
    pub relay_header: String,
    pub text: String,
}

/// A runtime start observed by the gate's admission wrapper, immediately before the
/// runtime can consume correspondence.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RuntimeStart {
    pub runtime_id: String,
    pub opaque_ref: String,
}

pub trait HouseholdLetta: Send + Sync {
    /// Submit a direct wake for `subject` using Relay's own service identity.
    fn wake(&self, subject: &str, msg: &WakeMessage) -> Result<String, String>;
    /// Runtime starts for `subject` that the admission wrapper must now admit or refuse.
    fn poll_runtime_starts(&self, subject: &str) -> Vec<RuntimeStart>;
}

// ---------------------------------------------------------------------------------------
// Discord observer projection and command intake (Michael's view, design §2.5, §4.5, §4.7)
// ---------------------------------------------------------------------------------------

/// One index entry: mechanical identifiers, participants, timestamps, outcomes and a viewer
/// link. Never the letter body (custody default, design §7).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IndexEntry {
    pub item: String,
    pub kind: String,
    pub author: String,
    pub recipient: Option<String>,
    pub thread: String,
    pub state: String,
    pub outcome: Option<String>,
    pub return_disposition: Option<String>,
    pub condition: Option<String>,
    pub accepted_at: i64,
    pub body_sha256: String,
    pub body_bytes: i64,
    /// Stable reference version (room sequence of the last event for the item).
    pub version: i64,
    pub viewer_link: String,
}

pub trait DiscordObserver {
    /// Publish or edit the index entry; returns a transport reference.
    fn publish_index(&mut self, entry: &IndexEntry) -> Result<String, String>;
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InboundCommand {
    pub message_id: String,
    pub channel: String,
    pub author: String,
    pub text: String,
}

pub trait DiscordCommandIntake {
    /// Retained messages after the durable cursor (design §4.7).
    fn poll(&mut self, after_cursor: Option<&str>) -> Vec<InboundCommand>;
}

// ---------------------------------------------------------------------------------------
// Resident mailbox broker (design §4.2 Delivery / Isolation)
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct StagedEvidence {
    pub file_sha256: String,
    pub body_sha256: String,
    pub staged_ref: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Installed {
    pub installation_ref: String,
    pub file_sha256: String,
    pub body_sha256: String,
}

/// A centrally mediated mailbox broker. No method accepts a filesystem path or resident
/// ID from the model: every path is derived from the broker's own root and the grant.
pub trait ResidentMailbox {
    /// Stage a temporary file, flush it and atomically rename it into service-only staging.
    fn stage(&self, action: &DeliveryAction) -> Result<StagedEvidence, String>;
    /// Install staged material into the resident-visible mailbox after admission.
    fn install(&self, grant_display: &str, body_offset: usize) -> Result<Installed, String>;
    fn read_installed(&self, grant_display: &str) -> Result<Vec<u8>, String>;
    /// Atomically publish a designated reply file (`G-n.done.md`, `G-n.unfinished.md`) or an ordinary reply.
    fn write_reply(&self, grant_display: &str, kind: ReplyKind, bytes: &[u8]) -> Result<(), String>;
    fn collect_reply(&self, grant_display: &str) -> Result<Option<ReplyEvidence>, String>;
    /// On termination: remove working files from the active mailbox into service-only archive.
    fn archive(&self, grant_display: &str) -> Result<(), String>;
    fn discard_staged(&self, grant_display: &str) -> Result<(), String>;
}
