use relay_core::adapters::*;
use relay_core::policy::ensure_test_identity;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WakeMode {
    #[default]
    Normal,
    Swallow,
    Fail,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WakeRecord {
    pub subject: String,
    pub wake_ref: String,
    pub runtime_id: String,
    pub opaque_ref: String,
    pub mode: String,
    pub text: String,
}

#[derive(Default)]
struct Inner {
    pending: HashMap<String, VecDeque<RuntimeStart>>,
    held: HashMap<String, Vec<RuntimeStart>>,
    modes: HashMap<String, WakeMode>,
    counter: u64,
    wakes: Vec<WakeRecord>,
}

#[derive(Default)]
pub struct FakeHouseholdLetta {
    inner: Mutex<Inner>,
    log: Option<PathBuf>,
}

impl FakeHouseholdLetta {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_log(path: PathBuf) -> Self {
        FakeHouseholdLetta { inner: Default::default(), log: Some(path) }
    }
    pub fn set_mode(&self, subject: &str, mode: WakeMode) {
        self.inner.lock().unwrap().modes.insert(subject.to_string(), mode);
    }
    pub fn release_held(&self, subject: &str) -> usize {
        let mut g = self.inner.lock().unwrap();
        let held = g.held.remove(subject).unwrap_or_default();
        let n = held.len();
        g.pending.entry(subject.to_string()).or_default().extend(held);
        n
    }
    pub fn inject_runtime(&self, subject: &str, opaque_ref: &str) -> String {
        let mut g = self.inner.lock().unwrap();
        g.counter += 1;
        let runtime_id = format!("RT-{subject}-{:03}x", g.counter);
        g.pending.entry(subject.to_string()).or_default().push_back(RuntimeStart {
            runtime_id: runtime_id.clone(),
            opaque_ref: opaque_ref.to_string(),
        });
        runtime_id
    }
    pub fn wakes(&self) -> Vec<WakeRecord> {
        self.inner.lock().unwrap().wakes.clone()
    }
    pub fn wakes_for(&self, subject: &str) -> usize {
        self.wakes().iter().filter(|w| w.subject == subject).count()
    }
    pub fn load_log(path: &std::path::Path) -> Vec<WakeRecord> {
        std::fs::read_to_string(path).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
    }
}

impl HouseholdLetta for FakeHouseholdLetta {
    fn wake(&self, subject: &str, msg: &WakeMessage) -> Result<String, String> {
        ensure_test_identity(subject)?;
        let mut g = self.inner.lock().unwrap();
        g.counter += 1;
        let n = g.counter;
        let mode = g.modes.get(subject).copied().unwrap_or_default();
        let rec = WakeRecord {
            subject: subject.to_string(),
            wake_ref: format!("LW-{n:04}"),
            runtime_id: format!("RT-{subject}-{n:03}"),
            opaque_ref: msg.opaque_ref.clone(),
            mode: format!("{mode:?}"),
            text: msg.text.clone(),
        };
        if let Some(p) = &self.log {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                let _ = writeln!(f, "{}", serde_json::to_string(&rec).unwrap());
                let _ = f.sync_all();
            }
        }
        g.wakes.push(rec.clone());
        let start = RuntimeStart { runtime_id: rec.runtime_id.clone(), opaque_ref: msg.opaque_ref.clone() };
        match mode {
            WakeMode::Normal => g.pending.entry(subject.to_string()).or_default().push_back(start),
            WakeMode::Swallow => g.held.entry(subject.to_string()).or_default().push(start),
            WakeMode::Fail => return Err("household-letta test double: injected wake failure".into()),
        }
        Ok(rec.wake_ref)
    }

    fn poll_runtime_starts(&self, subject: &str) -> Vec<RuntimeStart> {
        self.inner.lock().unwrap().pending.remove(subject).map(Vec::from).unwrap_or_default()
    }
}

#[derive(Default)]
pub struct RecordingDiscordObserver {
    pub entries: Vec<IndexEntry>,
    pub outage: bool,
    file: Option<PathBuf>,
}

impl RecordingDiscordObserver {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_file(path: PathBuf) -> Self {
        RecordingDiscordObserver { entries: vec![], outage: false, file: Some(path) }
    }
    pub fn latest(&self) -> HashMap<String, IndexEntry> {
        let mut m = HashMap::new();
        for e in &self.entries {
            m.insert(e.item.clone(), e.clone());
        }
        m
    }
}

impl DiscordObserver for RecordingDiscordObserver {
    fn publish_index(&mut self, entry: &IndexEntry) -> Result<String, String> {
        if self.outage {
            return Err("discord test double: simulated outage".into());
        }
        if let Some(p) = &self.file {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                let _ = writeln!(f, "{}", serde_json::to_string(entry).unwrap());
            }
        }
        self.entries.push(entry.clone());
        Ok(format!("discord-test-double:{}:v{}", entry.item, entry.version))
    }
}

#[derive(Default)]
pub struct InertDiscordIntake;

impl DiscordCommandIntake for InertDiscordIntake {
    fn poll(&mut self, _after_cursor: Option<&str>) -> Vec<InboundCommand> {
        Vec::new()
    }
}
