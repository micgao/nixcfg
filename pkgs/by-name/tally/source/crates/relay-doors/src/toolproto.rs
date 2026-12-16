//! The runtime-side tool protocol (design §3.2/§4.2): a gate serves a unix socket;
//! an admitted runtime's `relay-tool` CLI speaks newline-delimited JSON to it. The
//! runtime presents only its runtime ID and the wake's opaque action reference — the
//! gate resolves the grant from its own journal, so the runtime never holds a door
//! credential, a grant UUID, or a filesystem path. The same protocol shape is served
//! by the gadget bridges (relay-bridge) for Skye and Nova.
use crate::broker::BrokerMailbox;
use crate::gate::GateJournal;
use base64::Engine as _;
use relay_core::adapters::ResidentMailbox;
use relay_core::ids::sha256_hex;
use relay_core::ops::{OpResult, Rejection, ReplyKind, RoomError, RoomOp, ToolCall};
use relay_core::Room;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct ToolRequest {
    pub runtime_id: String,
    pub action_ref: String,
    pub kind: String,
    #[serde(default)]
    pub tool: Option<ToolCall>,
    #[serde(default)]
    pub reply_kind: Option<String>,
    #[serde(default)]
    pub bytes_b64: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ToolResponse {
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub installation_ref: Option<String>,
    #[serde(default)]
    pub grant_display: Option<String>,
    #[serde(default)]
    pub bytes_b64: Option<String>,
    #[serde(default)]
    pub file_sha256: Option<String>,
    #[serde(default)]
    pub result: Option<OpResult>,
    #[serde(default)]
    pub rejection: Option<Rejection>,
}

fn err(msg: impl Into<String>) -> ToolResponse {
    ToolResponse {
        ok: false,
        error: Some(msg.into()),
        installation_ref: None,
        grant_display: None,
        bytes_b64: None,
        file_sha256: None,
        result: None,
        rejection: None,
    }
}
fn ok() -> ToolResponse {
    ToolResponse {
        ok: true,
        error: None,
        installation_ref: None,
        grant_display: None,
        bytes_b64: None,
        file_sha256: None,
        result: None,
        rejection: None,
    }
}

/// Server side: validate the runtime binding against the gate journal, then serve.
pub fn handle_tool_request(
    req: &ToolRequest,
    journal: &GateJournal,
    broker: &BrokerMailbox,
    room: &mut dyn Room,
    credential: &str,
) -> ToolResponse {
    let runtime = match journal.runtime(&req.runtime_id) {
        Ok(Some(r)) => r,
        Ok(None) => return err("unknown runtime"),
        Err(e) => return err(e.to_string()),
    };
    if runtime.action_id != req.action_ref {
        return err("action reference does not match this runtime");
    }
    if journal.is_closed(&runtime.grant_id).unwrap_or(true) {
        return err("this turn's working material is closed");
    }
    let grant_display = match journal.action(&runtime.action_id) {
        Ok(Some(rec)) => rec.action.grant_display.clone(),
        _ => return err("gate journal has no action for this runtime"),
    };
    match req.kind.as_str() {
        "await" => {
            let deadline = std::time::Instant::now()
                + std::time::Duration::from_millis(req.timeout_ms.unwrap_or(120_000).max(0) as u64);
            loop {
                match journal.runtime(&req.runtime_id) {
                    Ok(Some(r)) if r.state == "INSTALLED" || r.state == "RUNNING" => {
                        return ToolResponse {
                            installation_ref: r.installed_ref.clone(),
                            grant_display: Some(grant_display.clone()),
                            ..ok()
                        };
                    }
                    Ok(Some(r)) if r.state == "SEALED" || r.state == "TERMINATED" => {
                        return err(format!("runtime {}", r.state.to_lowercase()));
                    }
                    _ => {
                        if std::time::Instant::now() > deadline {
                            return err("timed out waiting for installation");
                        }
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                }
            }
        }
        "read" => match broker.read_installed(&grant_display) {
            Ok(bytes) => ToolResponse {
                bytes_b64: Some(base64::engine::general_purpose::STANDARD.encode(&bytes)),
                file_sha256: Some(sha256_hex(&bytes)),
                grant_display: Some(grant_display.clone()),
                ..ok()
            },
            Err(e) => err(e),
        },
        "tool" => {
            let Some(call) = req.tool.clone() else {
                return err("tool request without a call");
            };
            let op_id = format!(
                "tool-{}",
                &sha256_hex(
                    format!("{}:{}:{}", req.runtime_id, req.action_ref, serde_json::to_string(&call).unwrap_or_default())
                        .as_bytes()
                )[..24]
            );
            let op = RoomOp::Tool { grant_id: runtime.grant_id.clone(), runtime_id: req.runtime_id.clone(), call };
            match room.call(credential, &op_id, op) {
                Ok(result) => ToolResponse { result: Some(result), ..ok() },
                Err(RoomError::Rejected(rj)) => ToolResponse { rejection: Some(rj), ..ok() },
                Err(RoomError::Unavailable(m)) => err(format!("UNAVAILABLE: {m}")),
            }
        }
        "write_reply" => {
            let bytes = req
                .bytes_b64
                .as_deref()
                .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
                .unwrap_or_default();
            let kind = match req.reply_kind.as_deref().unwrap_or("DONE") {
                "UNFINISHED" => ReplyKind::Unfinished,
                "ORDINARY" => ReplyKind::Ordinary,
                _ => ReplyKind::Done,
            };
            match broker.write_reply(&grant_display, kind, &bytes) {
                Ok(()) => ok(),
                Err(e) => err(e),
            }
        }
        other => err(format!("unknown tool request kind {other}")),
    }
}

// ---------------------------------------------------------------------------------------
// client side (used by the relay-tool binary)
// ---------------------------------------------------------------------------------------

pub fn tool_call_unix(socket: &std::path::Path, req: &ToolRequest) -> Result<ToolResponse, String> {
    use std::io::{BufRead, BufReader, Write};
    let mut stream = std::os::unix::net::UnixStream::connect(socket)
        .map_err(|e| format!("tool socket unavailable: {e}"))?;
    let line = serde_json::to_string(req).map_err(|e| e.to_string())?;
    stream.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    stream.write_all(b"\n").map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    reader.read_line(&mut resp_line).map_err(|e| e.to_string())?;
    serde_json::from_str(&resp_line).map_err(|e| format!("tool response: {e}"))
}
