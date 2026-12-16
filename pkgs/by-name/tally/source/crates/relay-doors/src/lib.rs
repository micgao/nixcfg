//! Relay doors: mailbox brokers and execution gates (design §5.2, §6.1 items 2
//! and 6). The prototype modules (door/gate/mailbox/resident/doubles) are the same
//! code the production binaries run; the production modules add the real adapters:
//! the household-letta process supervisor, the broker service boundary, the HTTP
//! room transport, and the runtime tool protocol.
pub mod broker;
pub mod door;
pub mod doubles;
pub mod gate;
pub mod http_room;
pub mod letta;
pub mod mailbox;
pub mod resident;
pub mod toolproto;

pub use door::MailboxDoor;
pub use doubles::{FakeHouseholdLetta, InertDiscordIntake, RecordingDiscordObserver, WakeMode};
pub use resident::{ComposeStep, FnResident, Resident, ResidentLog, RunState, TestResponder, TurnCtx, WorkMode};
