//! The production household-letta lane (design §4.2): the gate spawns the actual
//! `household-letta` headless run as a supervised child process, in a per-run working
//! directory, with the runtime binding in its environment. The child process IS the
//! execution unit: its exit is the termination evidence, and the gate can kill it —
//! supervising only the wake submission would not meet §3.6.
//!
//! The wake prompt carries no work body. The letter is installed into the resident's
//! broker mailbox after admission; the runtime learns of the installation through
//! the gate's tool socket (`relay-tool await`), then reads the exact bytes through
//! the same mediated path.
use crate::resident::{Resident, RunState, TurnCtx};
use relay_core::adapters::{HouseholdLetta, RuntimeStart, WakeMessage};
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct LettaConfig {
    /// The Letta agent ID this gate serves (exactly one resident per gate).
    pub agent_id: String,
    /// Command and fixed prefix arguments, e.g. ["household-letta"].
    pub cmd: Vec<String>,
    /// Per-run working directories live under here.
    pub runs_root: PathBuf,
    /// Extra environment for the run (the gate adds the runtime binding itself).
    pub env: Vec<(String, String)>,
    /// Instructions appended to every wake prompt. `{run_dir}` is substituted.
    pub prompt_suffix: String,
    /// Gate-local watchdog: a run may not outlive this, whatever Relay says (§3.6).
    pub max_run_ms: i64,
}

struct RunHandle {
    child: Child,
    out_path: PathBuf,
    started: Instant,
    killed: bool,
}

#[derive(Default)]
struct Sup {
    seq: u64,
    starts: VecDeque<RuntimeStart>,
    runs: HashMap<String, RunHandle>,
}

pub struct LettaSupervisor {
    cfg: LettaConfig,
    sup: Arc<Mutex<Sup>>,
}

impl LettaSupervisor {
    pub fn new(cfg: LettaConfig) -> Arc<LettaSupervisor> {
        Arc::new(LettaSupervisor { cfg, sup: Arc::new(Mutex::new(Sup::default())) })
    }

    /// Kill a run whose grant the gate has closed (Relay termination / revocation).
    pub fn kill(&self, runtime_id: &str) {
        let mut sup = self.sup.lock().unwrap();
        if let Some(run) = sup.runs.get_mut(runtime_id) {
            if !run.killed {
                run.killed = true;
                let _ = run.child.kill();
            }
        }
    }

    pub fn live_runtime_ids(&self) -> Vec<String> {
        let sup = self.sup.lock().unwrap();
        sup.runs
            .iter()
            .filter(|(_, r)| !r.killed)
            .map(|(id, _)| id.clone())
            .collect()
    }

    fn behaviour(self: &Arc<Self>) -> Box<dyn Resident> {
        Box::new(ProcBehaviour { sup: self.sup.clone(), max_run_ms: self.cfg.max_run_ms })
    }

    /// The behaviour half of this supervisor, for `MailboxDoor::open_with`.
    pub fn resident(self: &Arc<Self>) -> Box<dyn Resident> {
        self.behaviour()
    }
}

impl HouseholdLetta for LettaSupervisor {
    fn wake(&self, _subject: &str, msg: &WakeMessage) -> Result<String, String> {
        let mut sup = self.sup.lock().unwrap();
        sup.seq += 1;
        let runtime_id = format!("letta-{}-{}", std::process::id(), sup.seq);
        let run_dir = self.cfg.runs_root.join(&runtime_id);
        std::fs::create_dir_all(&run_dir).map_err(|e| format!("run dir: {e}"))?;
        // The wake is journaled by the gate before this call; record it in the run dir
        // too, so the run's own evidence survives independently.
        let wake_json = serde_json::json!({
            "opaque_ref": msg.opaque_ref, "relay_header": msg.relay_header, "text": msg.text,
            "runtime_id": runtime_id,
        });
        std::fs::write(run_dir.join("wake.json"), wake_json.to_string()).map_err(|e| e.to_string())?;
        let prompt = format!(
            "{}\n\n{}",
            msg.text,
            self.cfg.prompt_suffix.replace("{run_dir}", &run_dir.to_string_lossy())
        );
        let out_path = run_dir.join("stdout.txt");
        let err_path = run_dir.join("stderr.txt");
        let out = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
        let err = std::fs::File::create(&err_path).map_err(|e| e.to_string())?;
        let mut cmd = Command::new(&self.cfg.cmd[0]);
        cmd.args(&self.cfg.cmd[1..])
            .arg("--agent")
            .arg(&self.cfg.agent_id)
            .arg("-p")
            .arg(&prompt)
            .current_dir(&run_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::from(out))
            .stderr(Stdio::from(err));
        cmd.env("RELAY_RUNTIME_ID", &runtime_id);
        cmd.env("RELAY_ACTION_REF", &msg.opaque_ref);
        cmd.env("RELAY_RUN_DIR", &run_dir);
        for (k, v) in &self.cfg.env {
            cmd.env(k, v);
        }
        let child = cmd.spawn().map_err(|e| format!("spawn household-letta: {e}"))?;
        sup.runs.insert(
            runtime_id.clone(),
            RunHandle { child, out_path, started: Instant::now(), killed: false },
        );
        sup.starts.push_back(RuntimeStart { runtime_id: runtime_id.clone(), opaque_ref: msg.opaque_ref.clone() });
        Ok(format!("letta:{runtime_id}"))
    }

    fn poll_runtime_starts(&self, _subject: &str) -> Vec<RuntimeStart> {
        let mut sup = self.sup.lock().unwrap();
        sup.starts.drain(..).collect()
    }
}

/// The runtime-side behaviour: the gate's view of the supervised child process.
pub struct ProcBehaviour {
    sup: Arc<Mutex<Sup>>,
    max_run_ms: i64,
}

impl Resident for ProcBehaviour {
    fn poll(&mut self, turn: &mut TurnCtx<'_>) -> RunState {
        let mut sup = self.sup.lock().unwrap();
        let Some(run) = sup.runs.get_mut(turn.runtime_id) else {
            return RunState::Exited { final_text: None };
        };
        if !run.killed && run.started.elapsed().as_millis() as i64 > self.max_run_ms {
            // Gate-local watchdog (§3.6): operates independently of Relay's health.
            run.killed = true;
            let _ = run.child.kill();
        }
        match run.child.try_wait() {
            Ok(Some(_status)) => {
                let text = std::fs::read_to_string(&run.out_path).unwrap_or_default();
                let text = text.trim().to_string();
                RunState::Exited { final_text: if text.is_empty() { None } else { Some(text) } }
            }
            Ok(None) => RunState::Running,
            Err(_) => RunState::Exited { final_text: None },
        }
    }
}

/// Append a line to a run's evidence log (used by the gate binary).
pub fn append_run_note(run_dir: &std::path::Path, note: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(run_dir.join("gate-notes.log")) {
        let _ = writeln!(f, "{note}");
    }
}
