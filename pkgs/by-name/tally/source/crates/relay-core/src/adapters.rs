use crate::ops::{DeliveryAction, ReplyEvidence, ReplyKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WakeMessage {
    pub opaque_ref: String,
    pub relay_header: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RuntimeStart {
    pub runtime_id: String,
    pub opaque_ref: String,
}

pub trait HouseholdLetta: Send + Sync {
    fn wake(&self, subject: &str, msg: &WakeMessage) -> Result<String, String>;
    fn poll_runtime_starts(&self, subject: &str) -> Vec<RuntimeStart>;
}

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
    pub version: i64,
    pub viewer_link: String,
}

pub trait DiscordObserver {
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
    fn poll(&mut self, after_cursor: Option<&str>) -> Vec<InboundCommand>;
}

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

pub trait ResidentMailbox {
    fn stage(&self, action: &DeliveryAction) -> Result<StagedEvidence, String>;
    fn install(&self, grant_display: &str, body_offset: usize) -> Result<Installed, String>;
    fn read_installed(&self, grant_display: &str) -> Result<Vec<u8>, String>;
    fn write_reply(&self, grant_display: &str, kind: ReplyKind, bytes: &[u8]) -> Result<(), String>;
    fn collect_reply(&self, grant_display: &str) -> Result<Option<ReplyEvidence>, String>;
    fn archive(&self, grant_display: &str) -> Result<(), String>;
    fn discard_staged(&self, grant_display: &str) -> Result<(), String>;
}
