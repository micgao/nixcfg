use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Purpose {
    Compose,
    Work,
    Resume,
    Clarification,
    Result,
    Intro,
    Check,
    Probe,
}

impl Purpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Purpose::Compose => "COMPOSE",
            Purpose::Work => "WORK",
            Purpose::Resume => "RESUME",
            Purpose::Clarification => "CLARIFICATION",
            Purpose::Result => "RESULT",
            Purpose::Intro => "INTRO",
            Purpose::Check => "CHECK",
            Purpose::Probe => "PROBE",
        }
    }
    pub fn parse(s: &str) -> Option<Purpose> {
        Some(match s {
            "COMPOSE" => Purpose::Compose,
            "WORK" => Purpose::Work,
            "RESUME" => Purpose::Resume,
            "CLARIFICATION" => Purpose::Clarification,
            "RESULT" => Purpose::Result,
            "INTRO" => Purpose::Intro,
            "CHECK" => Purpose::Check,
            "PROBE" => Purpose::Probe,
            _ => return None,
        })
    }
    pub fn permitted_tools(self) -> &'static [&'static str] {
        match self {
            Purpose::Compose => &["open", "send", "address", "end_compose"],
            Purpose::Work | Purpose::Resume => &["progress", "consult", "ask", "blocked", "finish"],
            Purpose::Clarification => &["answer", "unavailable"],
            Purpose::Result => &["ack_result"],
            Purpose::Intro => &[],
            Purpose::Check => &[],
            Purpose::Probe => &["probe_send"],
        }
    }
}

impl std::fmt::Display for Purpose {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

pub mod xstate {
    pub const NEEDS_ADDRESS: &str = "NEEDS_ADDRESS";
    pub const QUEUED: &str = "QUEUED";
    pub const ACTIVE: &str = "ACTIVE";
    pub const WAIT_CHILD: &str = "WAIT_CHILD";
    pub const WAIT_CLARIFICATION: &str = "WAIT_CLARIFICATION";
    pub const WAIT_TIMER: &str = "WAIT_TIMER";
    pub const WAIT_HUMAN: &str = "WAIT_HUMAN";
    pub const RETURN_PENDING: &str = "RETURN_PENDING";
    pub const CLOSED: &str = "CLOSED";
    pub const EXPIRED: &str = "EXPIRED";
}

pub mod xkind {
    pub const REQUEST: &str = "REQUEST";
    pub const CLARIFICATION: &str = "CLARIFICATION";
}

pub mod tstate {
    pub const READY: &str = "READY";
    pub const GRANTED: &str = "GRANTED";
    pub const ENTERED: &str = "ENTERED";
    pub const RECEIVED: &str = "RECEIVED";
    pub const SEALED: &str = "SEALED";
    pub const RELEASED: &str = "RELEASED";
    pub const EXPIRED: &str = "EXPIRED";
    pub const UNDELIVERABLE: &str = "UNDELIVERABLE";
    pub const INTERRUPTED: &str = "INTERRUPTED";
    pub const CANCELLED: &str = "CANCELLED";
}

pub mod outcome {
    pub const DONE: &str = "DONE";
    pub const RETURNED_UNFINISHED: &str = "RETURNED_UNFINISHED";
    pub const INTERRUPTED: &str = "INTERRUPTED";
    pub const NO_DISPOSITION: &str = "NO_DISPOSITION";
    pub const UNDELIVERABLE: &str = "UNDELIVERABLE";
    pub const DEADLINE_EXPIRED: &str = "DEADLINE_EXPIRED";
    pub const ANSWERED: &str = "ANSWERED";
    pub const UNAVAILABLE: &str = "UNAVAILABLE";
}

pub mod rstate {
    pub const RETURN_READY: &str = "RETURN_READY";
    pub const RETURN_GRANTED: &str = "RETURN_GRANTED";
    pub const RETURN_PRESENTED: &str = "RETURN_PRESENTED";
    pub const RETURN_RECEIVED: &str = "RETURN_RECEIVED";
    pub const RETURN_FAILED: &str = "RETURN_FAILED";
}

pub mod disposition {
    pub const RECEIVED: &str = "RECEIVED";
    pub const INBOX_DELIVERED: &str = "INBOX_DELIVERED";
    pub const RETURN_FAILED: &str = "RETURN_FAILED";
    pub const SCOPE_REVOKED: &str = "SCOPE_REVOKED";
}

pub mod condition {
    pub const RATE_WAIT: &str = "RATE_WAIT";
    pub const STALLED: &str = "STALLED";
    pub const QUARANTINED: &str = "QUARANTINED";
    pub const DELIVERY_UNCERTAIN: &str = "DELIVERY_UNCERTAIN";
}

pub const RELAY: &str = "Relay";
