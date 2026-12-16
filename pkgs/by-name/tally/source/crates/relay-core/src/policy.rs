//! The enforced policy (design §2.1). The dispatcher reads it directly; a schema check
//! rejects unknown or inconsistent values (`deny_unknown_fields` + `validate`).
use crate::clock::{HOUR, MINUTE, SECOND};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

/// Identities that belong to the real household. The prototype refuses to enrol,
/// address or wake any of them (design §6.1 "They use no production resident identity").
pub const PRODUCTION_IDENTITIES: &[&str] =
    &["Michael", "Skye", "Puck", "Slork", "Nova", "Kit", "Astra", "Languid"];

/// The test charter policy shipped with the prototype.
pub const TEST_POLICY_YAML: &str = include_str!("../../../charter/policy.yaml");
/// The test charter text (founding charter of design §2, marked as a test charter).
pub const TEST_CHARTER_MD: &str = include_str!("../../../charter/CHARTER.md");

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub policy_version: u32,
    pub residents: Vec<String>,
    pub eligible_guests: Vec<String>,
    pub guest_sponsor: String,
    pub time_zone: String,
    pub work: Work,
    pub autonomous_turns: AutonomousTurns,
    pub delivery: Delivery,
    pub commissioning: Commissioning,
    pub account: Account,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Work {
    pub recipients_per_request: u32,
    pub live_grants_per_item: u32,
    pub live_grants_per_resident: u32,
    pub max_request_depth: u32,
    pub max_requests_per_root: u32,
    pub max_children_per_request: u32,
    pub max_outstanding_children_per_request: u32,
    pub max_clarifications_per_request: u32,
    pub max_clarifications_per_root: u32,
    pub max_timed_yields_per_request: u32,
    pub timed_yield_minutes: u32,
    pub root_lifetime_hours: u32,
    pub final_return_lifetime_hours: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutonomousTurns {
    pub minimum_start_interval_seconds: u32,
    pub maximum_starts_per_rolling_day: u32,
    pub compose_windows: Vec<String>,
    pub compose_window_minutes: u32,
    pub maximum_submissions_per_window: u32,
    pub maximum_roots_per_rolling_day: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Delivery {
    pub maximum_presentations_per_turn: u32,
    pub retry_delays_minutes: Vec<u32>,
    pub entry_deadline_minutes: u32,
    pub receipt_deadline_after_entry_seconds: u32,
    pub heartbeat_seconds: u32,
    pub missing_heartbeat_minutes: u32,
    pub maximum_execution_minutes: u32,
    pub termination_grace_minutes: u32,
    pub maximum_health_backoff_minutes: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Commissioning {
    pub maximum_attempts_per_campaign: u32,
    pub retry_delays_minutes: Vec<u32>,
    pub campaign_lifetime_hours: u32,
    pub maximum_diagnostic_starts_per_resident_per_rolling_day: u32,
    pub minimum_recovery_check_interval_hours: u32,
    pub readiness_lifetime_seconds: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Account {
    pub daily_digest: String,
    pub queue_delay_minutes: u32,
    pub human_attention_hours: u32,
    pub incident_notification_interval_minutes: u32,
}

fn parse_hhmm(s: &str) -> Option<(u32, u32)> {
    let (h, m) = s.split_once(':')?;
    let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

impl Policy {
    pub fn parse(yaml: &str) -> Result<Policy, String> {
        let p: Policy = serde_yaml::from_str(yaml).map_err(|e| format!("policy schema: {e}"))?;
        p.validate()?;
        Ok(p)
    }

    /// The shipped test charter policy.
    pub fn test_charter() -> Policy {
        Policy::parse(TEST_POLICY_YAML).expect("shipped test policy is valid")
    }

    /// The test charter with a different (still test-only) roster, for protocol fixtures (env F).
    pub fn with_residents(mut self, residents: &[&str]) -> Policy {
        self.residents = residents.iter().map(|s| s.to_string()).collect();
        self
    }

    /// Schema and consistency checks (design §2.1 "A schema check rejects unknown or inconsistent values").
    pub fn validate(&self) -> Result<(), String> {
        let w = &self.work;
        let a = &self.autonomous_turns;
        let d = &self.delivery;
        let mut errs = Vec::new();
        if self.policy_version != 3 {
            errs.push(format!("unsupported policy_version {}", self.policy_version));
        }
        if self.residents.is_empty() {
            errs.push("residents must not be empty".into());
        }
        let mut seen = std::collections::HashSet::new();
        for r in &self.residents {
            if !seen.insert(r) {
                errs.push(format!("duplicate resident {r}"));
            }
            if !valid_identity(r) {
                errs.push(format!("invalid identity name {r:?}"));
            }
        }
        if self.time_zone.parse::<Tz>().is_err() {
            errs.push(format!("unknown time_zone {}", self.time_zone));
        }
        if w.recipients_per_request != 1 || w.live_grants_per_item != 1 || w.live_grants_per_resident != 1 {
            errs.push("this dispatcher implements exactly one recipient and one live grant per item and resident".into());
        }
        if w.max_outstanding_children_per_request != 1 {
            errs.push("consult yields the turn, so exactly one outstanding child is supported".into());
        }
        if w.max_request_depth == 0 || w.max_requests_per_root == 0 {
            errs.push("chain limits must be positive".into());
        }
        if w.max_clarifications_per_request > w.max_clarifications_per_root {
            errs.push("per-request clarification limit exceeds per-root limit".into());
        }
        if d.maximum_presentations_per_turn == 0
            || d.retry_delays_minutes.len() + 1 != d.maximum_presentations_per_turn as usize
        {
            errs.push("retry_delays_minutes must have maximum_presentations_per_turn - 1 entries".into());
        }
        if d.heartbeat_seconds == 0 || d.missing_heartbeat_minutes as u64 * 60 <= d.heartbeat_seconds as u64 {
            errs.push("missing_heartbeat must exceed the heartbeat interval".into());
        }
        if a.compose_windows.iter().any(|s| parse_hhmm(s).is_none()) {
            errs.push("compose_windows must be HH:MM".into());
        }
        if parse_hhmm(&self.account.daily_digest).is_none() {
            errs.push("daily_digest must be HH:MM".into());
        }
        if a.compose_window_minutes == 0 || a.maximum_submissions_per_window == 0 {
            errs.push("compose window must be positive".into());
        }
        if errs.is_empty() {
            Ok(())
        } else {
            Err(errs.join("; "))
        }
    }

    /// Prototype separation guard (design §6.1, §6.8 test 36): the roster must consist of
    /// disposable test identities only.
    pub fn validate_prototype(&self) -> Result<(), String> {
        for r in self.residents.iter().chain(self.eligible_guests.iter()) {
            ensure_test_identity(r)?;
        }
        Ok(())
    }

    pub fn tz(&self) -> Tz {
        self.time_zone.parse().expect("validated time zone")
    }

    pub fn is_resident(&self, name: &str) -> bool {
        self.residents.iter().any(|r| r == name)
    }

    /// A guest identity from the charter's eligibility list (§2.4). Decision 1 (15 Dec
    /// 2026) generalised sponsorship to any guest; the list names the founding-eligible
    /// guests, and provisioning an identity is what makes a future guest addressable.
    pub fn is_guest(&self, name: &str) -> bool {
        self.eligible_guests.iter().any(|g| g == name)
    }

    pub fn is_member(&self, name: &str) -> bool {
        self.is_resident(name) || self.is_guest(name)
    }

    pub fn compose_windows(&self) -> Vec<(u32, u32)> {
        self.autonomous_turns.compose_windows.iter().filter_map(|s| parse_hhmm(s)).collect()
    }

    // ---- derived durations (milliseconds) ----
    pub fn timed_yield_ms(&self) -> i64 { self.work.timed_yield_minutes as i64 * MINUTE }
    pub fn root_lifetime_ms(&self) -> i64 { self.work.root_lifetime_hours as i64 * HOUR }
    pub fn return_lifetime_ms(&self) -> i64 { self.work.final_return_lifetime_hours as i64 * HOUR }
    pub fn min_start_interval_ms(&self) -> i64 { self.autonomous_turns.minimum_start_interval_seconds as i64 * SECOND }
    pub fn compose_window_ms(&self) -> i64 { self.autonomous_turns.compose_window_minutes as i64 * MINUTE }
    pub fn entry_deadline_ms(&self) -> i64 { self.delivery.entry_deadline_minutes as i64 * MINUTE }
    pub fn receipt_deadline_ms(&self) -> i64 { self.delivery.receipt_deadline_after_entry_seconds as i64 * SECOND }
    pub fn heartbeat_ms(&self) -> i64 { self.delivery.heartbeat_seconds as i64 * SECOND }
    pub fn missing_heartbeat_ms(&self) -> i64 { self.delivery.missing_heartbeat_minutes as i64 * MINUTE }
    pub fn max_execution_ms(&self) -> i64 { self.delivery.maximum_execution_minutes as i64 * MINUTE }
    pub fn termination_grace_ms(&self) -> i64 { self.delivery.termination_grace_minutes as i64 * MINUTE }
    pub fn queue_delay_ms(&self) -> i64 { self.account.queue_delay_minutes as i64 * MINUTE }
    /// Delay before presentation `n+1` after `n` presentations (n >= 1).
    pub fn retry_delay_ms(&self, presentations: u32) -> i64 {
        let idx = presentations.saturating_sub(1) as usize;
        self.delivery.retry_delays_minutes.get(idx).copied().unwrap_or(0) as i64 * MINUTE
    }
}

/// Identity names: ASCII letters, digits and '-', 1..=32 characters.
pub fn valid_identity(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Hard guard used by enrolment and by every adapter test double.
pub fn ensure_test_identity(name: &str) -> Result<(), String> {
    if PRODUCTION_IDENTITIES.iter().any(|p| p.eq_ignore_ascii_case(name)) {
        return Err(format!(
            "{name} is a production household identity; the prototype may not enrol, address or wake it"
        ));
    }
    if !(name.starts_with("Mailbox-") || name.starts_with("Sim-")) {
        return Err(format!("{name} is not a disposable test identity (Mailbox-* or Sim-*)"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The test charter must carry exactly the design's numbers (§2.1); only the roster differs.
    #[test]
    fn test_policy_uses_the_design_numbers() {
        let design = include_str!("../../../design.md");
        let start = design.find("### 2.1 Enforced policy").expect("design §2.1");
        let block = &design[start..];
        let open = block.find("```yaml\n").expect("yaml block") + "```yaml\n".len();
        let close = block[open..].find("```").expect("end of yaml block") + open;
        let production = Policy::parse(&block[open..close]).expect("design policy parses");
        let test = Policy::test_charter();
        assert_eq!(production.policy_version, test.policy_version);
        assert_eq!(production.time_zone, test.time_zone);
        assert_eq!(production.work, test.work);
        assert_eq!(production.autonomous_turns, test.autonomous_turns);
        assert_eq!(production.delivery, test.delivery);
        assert_eq!(production.commissioning, test.commissioning);
        assert_eq!(production.account, test.account);
        assert!(production.validate_prototype().is_err(), "production roster must be refused");
        test.validate_prototype().expect("test roster is disposable");
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let bad = TEST_POLICY_YAML.replace("max_request_depth: 4", "max_request_depth: 4\n  surprise: 1");
        assert!(Policy::parse(&bad).is_err());
        let inconsistent = TEST_POLICY_YAML.replace("retry_delays_minutes: [1, 5]", "retry_delays_minutes: [1]");
        assert!(Policy::parse(&inconsistent).is_err());
    }

    #[test]
    fn production_identities_are_refused() {
        for p in PRODUCTION_IDENTITIES {
            assert!(ensure_test_identity(p).is_err());
        }
        ensure_test_identity("Mailbox-A").unwrap();
        ensure_test_identity("Sim-C").unwrap();
        assert!(ensure_test_identity("Mallory").is_err());
    }
}
