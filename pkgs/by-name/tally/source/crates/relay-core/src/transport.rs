//! File-spool room transport, so the mailbox doors can run in a separate OS process from
//! the dispatcher (design §4.2: "A Relay-owned service on XDDD maintains an authenticated
//! outbound connection to the room").
//!
//! ```text
//! <root>/requests/<door>/<client-prefix>-<seq>.json    door  → room   (write tmp, rename)
//! <root>/responses/<door>/<client-prefix>-<seq>.json   room  → door   (write tmp, rename)
//! ```
//!
//! A request file is removed only after its response is written. If the dispatcher dies
//! between committing and answering, the request is still on disk and is processed again
//! after restart; command deduplication by operation ID returns the recorded result.
use crate::ops::*;
use crate::relay::Relay;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize)]
struct Request {
    credential: String,
    op_id: String,
    op: RoomOp,
}

#[derive(Serialize, Deserialize)]
enum Response {
    Ok(OpResult),
    Rejected(Rejection),
    Unavailable(String),
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_file_name(format!(".{}.tmp", path.file_name().unwrap().to_string_lossy()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

pub struct FileRoomServer {
    root: PathBuf,
}

impl FileRoomServer {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        std::fs::create_dir_all(root.join("requests")).ok();
        std::fs::create_dir_all(root.join("responses")).ok();
        FileRoomServer { root }
    }

    /// Serve every pending request once. Returns the number of requests that did something
    /// (empty polls are not counted as activity).
    pub fn serve_once(&self, relay: &mut Relay) -> std::io::Result<usize> {
        let mut activity = 0;
        let mut doors: Vec<PathBuf> = std::fs::read_dir(self.root.join("requests"))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        doors.sort();
        for d in doors {
            let door = d.file_name().unwrap().to_string_lossy().to_string();
            let mut files: Vec<PathBuf> = std::fs::read_dir(&d)?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().map(|x| x == "json").unwrap_or(false)
                    && !p.file_name().unwrap().to_string_lossy().starts_with('.'))
                .collect();
            files.sort();
            for f in files {
                let Ok(bytes) = std::fs::read(&f) else { continue };
                let Ok(req) = serde_json::from_slice::<Request>(&bytes) else {
                    let _ = std::fs::remove_file(&f);
                    continue;
                };
                let quiet = matches!(req.op, RoomOp::PullActions | RoomOp::Status { .. } | RoomOp::Ready);
                let res = relay.call(&req.credential, &req.op_id, req.op);
                if !(quiet && matches!(&res, Ok(OpResult::Actions { actions }) if actions.is_empty())) && !matches!(&res, Ok(OpResult::Status { .. })) {
                    activity += 1;
                }
                let resp = match res {
                    Ok(r) => Response::Ok(r),
                    Err(RoomError::Rejected(r)) => Response::Rejected(r),
                    Err(RoomError::Unavailable(s)) => Response::Unavailable(s),
                };
                let out_dir = self.root.join("responses").join(&door);
                std::fs::create_dir_all(&out_dir)?;
                write_atomic(&out_dir.join(f.file_name().unwrap()), &serde_json::to_vec(&resp).unwrap())?;
                let _ = std::fs::remove_file(&f);
                if relay.is_crashed() {
                    return Ok(activity);
                }
            }
        }
        Ok(activity)
    }

    /// Requests currently waiting (used by the orchestrator's quiescence check).
    pub fn pending(root: &Path) -> usize {
        let Ok(rd) = std::fs::read_dir(root.join("requests")) else { return 0 };
        rd.flatten()
            .filter_map(|d| std::fs::read_dir(d.path()).ok())
            .map(|r| r.flatten().filter(|e| e.path().extension().map(|x| x == "json").unwrap_or(false)).count())
            .sum()
    }
}

pub struct FileRoomClient {
    req_dir: PathBuf,
    resp_dir: PathBuf,
    prefix: String,
    seq: u64,
    pub timeout: Duration,
}

impl FileRoomClient {
    pub fn new(root: &Path, door: &str) -> Self {
        let req_dir = root.join("requests").join(door);
        let resp_dir = root.join("responses").join(door);
        std::fs::create_dir_all(&req_dir).ok();
        std::fs::create_dir_all(&resp_dir).ok();
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        FileRoomClient { req_dir, resp_dir, prefix: format!("{nanos:024}"), seq: 0, timeout: Duration::from_millis(750) }
    }
}

impl Room for FileRoomClient {
    fn call(&mut self, credential: &str, op_id: &str, op: RoomOp) -> Result<OpResult, RoomError> {
        self.seq += 1;
        let name = format!("{}-{:010}.json", self.prefix, self.seq);
        let req_path = self.req_dir.join(&name);
        let resp_path = self.resp_dir.join(&name);
        let req = Request { credential: credential.to_string(), op_id: op_id.to_string(), op };
        write_atomic(&req_path, &serde_json::to_vec(&req).unwrap())
            .map_err(|e| RoomError::Unavailable(format!("spool write: {e}")))?;
        let start = Instant::now();
        loop {
            if let Ok(bytes) = std::fs::read(&resp_path) {
                let _ = std::fs::remove_file(&resp_path);
                return match serde_json::from_slice::<Response>(&bytes) {
                    Ok(Response::Ok(r)) => Ok(r),
                    Ok(Response::Rejected(r)) => Err(RoomError::Rejected(r)),
                    Ok(Response::Unavailable(s)) => Err(RoomError::Unavailable(s)),
                    Err(e) => Err(RoomError::Unavailable(format!("bad response: {e}"))),
                };
            }
            let waited = start.elapsed();
            if waited > self.timeout {
                // Withdraw the request if the room has not taken it; otherwise wait a little longer.
                if std::fs::remove_file(&req_path).is_ok() || waited > self.timeout * 4 {
                    return Err(RoomError::Unavailable("room did not answer".into()));
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
