//! Controllable clocks (design §6.1 item 5). All ledger times are UTC milliseconds.
use chrono::{TimeZone, Utc};
use chrono_tz::Tz;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

pub trait Clock: Send + Sync {
    fn now_ms(&self) -> i64;
}

/// In-process test clock. Only the harness moves it.
#[derive(Debug)]
pub struct ManualClock(AtomicI64);

impl ManualClock {
    pub fn new(ms: i64) -> Arc<Self> {
        Arc::new(ManualClock(AtomicI64::new(ms)))
    }
    pub fn set(&self, ms: i64) {
        self.0.store(ms, Ordering::SeqCst)
    }
    pub fn advance(&self, ms: i64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// A test clock shared between processes through a small file. The multi-process
/// orchestrator is the only writer; Relay and the door process read it.
#[derive(Debug, Clone)]
pub struct FileClock {
    path: PathBuf,
}

impl FileClock {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        FileClock { path: path.into() }
    }
    pub fn set(path: &Path, ms: i64) -> std::io::Result<()> {
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, ms.to_string())?;
        std::fs::rename(&tmp, path)
    }
}

impl Clock for FileClock {
    fn now_ms(&self) -> i64 {
        for _ in 0..1000 {
            if let Ok(s) = std::fs::read_to_string(&self.path) {
                if let Ok(v) = s.trim().parse::<i64>() {
                    return v;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("test clock file {} unreadable", self.path.display());
    }
}

/// Wall clock (not used by the tests; available for manual experiments).
pub struct SystemClock;
impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        Utc::now().timestamp_millis()
    }
}

/// UTC milliseconds for a civil time in the household time zone.
pub fn local_ms(tz: Tz, y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> i64 {
    tz.with_ymd_and_hms(y, mo, d, h, mi, s)
        .earliest()
        .expect("valid civil time")
        .timestamp_millis()
}

/// Human-readable civil time, e.g. `2026-12-15 09:15:00.000 EST`.
pub fn fmt_local(ms: i64, tz: Tz) -> String {
    match Utc.timestamp_millis_opt(ms).single() {
        Some(t) => t.with_timezone(&tz).format("%Y-%m-%d %H:%M:%S%.3f %Z").to_string(),
        None => format!("{ms}ms"),
    }
}

/// Compact civil time of day, e.g. `09:15:00.000`.
pub fn fmt_time(ms: i64, tz: Tz) -> String {
    match Utc.timestamp_millis_opt(ms).single() {
        Some(t) => t.with_timezone(&tz).format("%H:%M:%S%.3f").to_string(),
        None => format!("{ms}ms"),
    }
}

pub const SECOND: i64 = 1000;
pub const MINUTE: i64 = 60 * SECOND;
pub const HOUR: i64 = 60 * MINUTE;
