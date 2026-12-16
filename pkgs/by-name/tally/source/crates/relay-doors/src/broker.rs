//! The mailbox broker service boundary (design §5.2, XDDD): a separate small service
//! owns the mailbox roots. Gates hold only a client: they can stage, install, read,
//! collect and archive under a grant display name — they cannot enumerate another
//! resident's root or address the filesystem directly. The transport is a unix
//! socket with owner-only permissions; the protocol is newline-delimited JSON.
use crate::mailbox::FileMailbox;
use base64::Engine as _;
use relay_core::adapters::{Installed, ResidentMailbox, StagedEvidence};
use relay_core::ops::{DeliveryAction, ReplyEvidence, ReplyKind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Deserialize)]
pub struct BrokerRequest {
    pub resident: String,
    pub method: String,
    #[serde(default)]
    pub action: Option<DeliveryAction>,
    #[serde(default)]
    pub display: Option<String>,
    #[serde(default)]
    pub body_offset: Option<usize>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub bytes_b64: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BrokerResponse {
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub staged: Option<StagedEvidence>,
    #[serde(default)]
    pub installed: Option<Installed>,
    #[serde(default)]
    pub reply: Option<ReplyEvidence>,
    #[serde(default)]
    pub bytes_b64: Option<String>,
    #[serde(default)]
    pub files: Option<Vec<String>>,
}

fn err(msg: impl Into<String>) -> BrokerResponse {
    BrokerResponse { ok: false, error: Some(msg.into()), staged: None, installed: None, reply: None, bytes_b64: None, files: None }
}
fn ok() -> BrokerResponse {
    BrokerResponse { ok: true, error: None, staged: None, installed: None, reply: None, bytes_b64: None, files: None }
}

fn parse_kind(s: &str) -> ReplyKind {
    match s {
        "UNFINISHED" => ReplyKind::Unfinished,
        "ORDINARY" => ReplyKind::Ordinary,
        _ => ReplyKind::Done,
    }
}

// ---------------------------------------------------------------------------------------
// client
// ---------------------------------------------------------------------------------------

pub struct BrokerMailbox {
    socket: PathBuf,
    resident: String,
}

impl BrokerMailbox {
    pub fn new(socket: &Path, resident: &str) -> BrokerMailbox {
        BrokerMailbox { socket: socket.to_path_buf(), resident: resident.to_string() }
    }

    fn call(&self, req: BrokerRequest) -> Result<BrokerResponse, String> {
        let mut stream = UnixStream::connect(&self.socket).map_err(|e| format!("broker unavailable: {e}"))?;
        let line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
        stream.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
        stream.write_all(b"\n").map_err(|e| e.to_string())?;
        let mut reader = BufReader::new(stream);
        let mut resp_line = String::new();
        reader.read_line(&mut resp_line).map_err(|e| e.to_string())?;
        let resp: BrokerResponse = serde_json::from_str(&resp_line).map_err(|e| format!("broker response: {e}"))?;
        if resp.ok {
            Ok(resp)
        } else {
            Err(resp.error.unwrap_or_else(|| "broker error".into()))
        }
    }

    fn base(&self, method: &str) -> BrokerRequest {
        BrokerRequest {
            resident: self.resident.clone(),
            method: method.to_string(),
            action: None,
            display: None,
            body_offset: None,
            kind: None,
            bytes_b64: None,
        }
    }
}

impl ResidentMailbox for BrokerMailbox {
    fn stage(&self, action: &DeliveryAction) -> Result<StagedEvidence, String> {
        let mut req = self.base("stage");
        req.action = Some(action.clone());
        self.call(req)?.staged.ok_or_else(|| "broker stage returned no evidence".to_string())
    }
    fn install(&self, display: &str, body_offset: usize) -> Result<Installed, String> {
        let mut req = self.base("install");
        req.display = Some(display.to_string());
        req.body_offset = Some(body_offset);
        self.call(req)?.installed.ok_or_else(|| "broker install returned no record".to_string())
    }
    fn read_installed(&self, display: &str) -> Result<Vec<u8>, String> {
        let mut req = self.base("read_installed");
        req.display = Some(display.to_string());
        let resp = self.call(req)?;
        match resp.bytes_b64 {
            Some(b64) => base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string()),
            None => Err("broker read_installed returned no bytes".into()),
        }
    }
    fn write_reply(&self, display: &str, kind: ReplyKind, bytes: &[u8]) -> Result<(), String> {
        let mut req = self.base("write_reply");
        req.display = Some(display.to_string());
        req.kind = Some(format!("{kind:?}").to_uppercase());
        req.bytes_b64 = Some(base64::engine::general_purpose::STANDARD.encode(bytes));
        self.call(req)?;
        Ok(())
    }
    fn collect_reply(&self, display: &str) -> Result<Option<ReplyEvidence>, String> {
        let mut req = self.base("collect_reply");
        req.display = Some(display.to_string());
        Ok(self.call(req)?.reply)
    }
    fn archive(&self, display: &str) -> Result<(), String> {
        let mut req = self.base("archive");
        req.display = Some(display.to_string());
        self.call(req)?;
        Ok(())
    }
    fn discard_staged(&self, display: &str) -> Result<(), String> {
        let mut req = self.base("discard_staged");
        req.display = Some(display.to_string());
        self.call(req)?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------
// server
// ---------------------------------------------------------------------------------------

pub struct BrokerServer {
    roots: HashMap<String, PathBuf>,
    boxes: HashMap<String, FileMailbox>,
}

impl BrokerServer {
    pub fn new(roots: HashMap<String, PathBuf>) -> Result<BrokerServer, String> {
        let mut boxes = HashMap::new();
        for (name, root) in &roots {
            boxes.insert(name.clone(), FileMailbox::open(root)?);
        }
        Ok(BrokerServer { roots, boxes })
    }

    fn handle(&mut self, req: &BrokerRequest) -> BrokerResponse {
        let Some(mb) = self.boxes.get(&req.resident) else {
            return err(format!("unknown resident {}", req.resident));
        };
        let display = req.display.clone().unwrap_or_default();
        match req.method.as_str() {
            "stage" => match &req.action {
                Some(a) => match mb.stage(a) {
                    Ok(s) => BrokerResponse { staged: Some(s), ..ok() },
                    Err(e) => err(e),
                },
                None => err("stage requires an action"),
            },
            "install" => match mb.install(&display, req.body_offset.unwrap_or(0)) {
                Ok(m) => BrokerResponse { installed: Some(m), ..ok() },
                Err(e) => err(e),
            },
            "read_installed" => match mb.read_installed(&display) {
                Ok(bytes) => BrokerResponse {
                    bytes_b64: Some(base64::engine::general_purpose::STANDARD.encode(bytes)),
                    ..ok()
                },
                Err(e) => err(e),
            },
            "write_reply" => {
                let bytes = req
                    .bytes_b64
                    .as_deref()
                    .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
                    .unwrap_or_default();
                mb.write_reply(&display, parse_kind(req.kind.as_deref().unwrap_or("DONE")), &bytes)
                    .map(|_| ok())
                    .unwrap_or_else(err)
            }
            "collect_reply" => match mb.collect_reply(&display) {
                Ok(r) => BrokerResponse { reply: r, ..ok() },
                Err(e) => err(e),
            },
            "archive" => mb.archive(&display).map(|_| ok()).unwrap_or_else(err),
            "discard_staged" => mb.discard_staged(&display).map(|_| ok()).unwrap_or_else(err),
            "visible_files" => BrokerResponse { files: Some(mb.visible_files()), ..ok() },
            other => err(format!("unknown broker method {other}")),
        }
    }

    pub fn serve(&mut self, socket: &Path) -> Result<(), String> {
        if socket.exists() {
            std::fs::remove_file(socket).map_err(|e| e.to_string())?;
        }
        if let Some(parent) = socket.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let listener = UnixListener::bind(socket).map_err(|e| format!("bind broker socket: {e}"))?;
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600));
        }
        for stream in listener.incoming() {
            let mut stream = match stream {
                Ok(s) => s,
                Err(_) => continue,
            };
            // Access control is the socket's filesystem permissions (0600) plus the
            // broker's fixed resident roots: a caller can only ever address the
            // configured roots, by grant display name.
            let mut reader = BufReader::new(match stream.try_clone() {
                Ok(s) => s,
                Err(_) => continue,
            });
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            let resp = match serde_json::from_str::<BrokerRequest>(&line) {
                Ok(req) => self.handle(&req),
                Err(e) => err(format!("bad request: {e}")),
            };
            let _ = stream.write_all(serde_json::to_string(&resp).unwrap_or_default().as_bytes());
            let _ = stream.write_all(b"\n");
        }
        Ok(())
    }

    pub fn resident_names(&self) -> Vec<String> {
        self.roots.keys().cloned().collect()
    }
}
