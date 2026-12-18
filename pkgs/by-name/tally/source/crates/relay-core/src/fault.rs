#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FaultMode {
    #[default]
    Poison,
    Abort,
}

#[derive(Clone, Debug, Default)]
pub struct Faults {
    pub crash_at: Vec<String>,
    pub mode: FaultMode,
}

impl Faults {
    pub fn none() -> Self {
        Faults::default()
    }
    pub fn poison(points: &[&str]) -> Self {
        Faults { crash_at: points.iter().map(|s| s.to_string()).collect(), mode: FaultMode::Poison }
    }
    pub fn abort(points: &[&str]) -> Self {
        Faults { crash_at: points.iter().map(|s| s.to_string()).collect(), mode: FaultMode::Abort }
    }
    pub fn matches(&self, keys: &[String]) -> Option<String> {
        keys.iter().find(|k| self.crash_at.iter().any(|c| c == *k)).cloned()
    }
}
