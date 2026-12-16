//! relay-tool: the runtime-side CLI for a Tally working turn (design §3.2).
//! It carries no credential and no mailbox path: the runtime binding (runtime ID +
//! the wake's action reference) and the tool endpoint come from the environment or
//! a small config file, and the gate/bridge resolves everything else from its
//! journal.
//!
//! Transports:
//!   unix: RELAY_TOOL_SOCKET=/path/tool.sock            (same host as the gate)
//!   ssh:  RELAY_TOOL_SSH_HOST=bogg RELAY_TOOL_SSH_CONFIG=... \
//!         RELAY_TOOL_REMOTE_SOCKET=/path/tool.sock     (via relay-tool-serve-once)
//!
//! Usage:
//!   relay-tool await [--timeout-ms N]     wait for the letter to be installed
//!   relay-tool read                       print the installed letter to stdout
//!   relay-tool tool '<ToolCall JSON>'     call a room tool (finish/consult/...)
//!   relay-tool reply DONE|UNFINISHED [FILE]  write the designated reply file
use base64::Engine as _;
use relay_core::ops::ToolCall;
use relay_doors::toolproto::{tool_call_unix, ToolRequest, ToolResponse};
use std::io::{Read, Write};
use std::path::PathBuf;

fn call_ssh(req: &ToolRequest) -> Result<ToolResponse, String> {
    let host = std::env::var("RELAY_TOOL_SSH_HOST").map_err(|_| "RELAY_TOOL_SSH_HOST unset".to_string())?;
    let remote_socket = std::env::var("RELAY_TOOL_REMOTE_SOCKET").map_err(|_| "RELAY_TOOL_REMOTE_SOCKET unset".to_string())?;
    let mut cmd = std::process::Command::new("ssh");
    if let Ok(cfg) = std::env::var("RELAY_TOOL_SSH_CONFIG") {
        cmd.arg("-F").arg(cfg);
    }
    cmd.arg(&host)
        .arg("relay-tool-serve-once")
        .arg("--socket")
        .arg(&remote_socket)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("ssh spawn: {e}"))?;
    let line = serde_json::to_string(req).map_err(|e| e.to_string())?;
    child
        .stdin
        .as_mut()
        .ok_or("ssh stdin")?
        .write_all(format!("{line}\n").as_bytes())
        .map_err(|e| e.to_string())?;
    let mut out = String::new();
    child.stdout.as_mut().ok_or("ssh stdout")?.read_to_string(&mut out).map_err(|e| e.to_string())?;
    let _ = child.wait();
    serde_json::from_str(out.trim()).map_err(|e| format!("tool response over ssh: {e}"))
}

fn main() {
    let runtime_id = std::env::var("RELAY_RUNTIME_ID").expect("RELAY_RUNTIME_ID");
    let action_ref = std::env::var("RELAY_ACTION_REF").expect("RELAY_ACTION_REF");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("");
    let mut req = ToolRequest {
        runtime_id,
        action_ref,
        kind: String::new(),
        tool: None,
        reply_kind: None,
        bytes_b64: None,
        timeout_ms: None,
    };
    match cmd {
        "await" => {
            req.kind = "await".into();
            if let Some(pos) = args.iter().position(|a| a == "--timeout-ms") {
                req.timeout_ms = args.get(pos + 1).and_then(|v| v.parse().ok());
            }
        }
        "read" => req.kind = "read".into(),
        "tool" => {
            req.kind = "tool".into();
            let json = args.get(1).expect("tool <ToolCall JSON>");
            req.tool = Some(serde_json::from_str::<ToolCall>(json).expect("parse ToolCall"));
        }
        "reply" => {
            req.kind = "write_reply".into();
            req.reply_kind = Some(args.get(1).cloned().unwrap_or_else(|| "DONE".into()));
            let bytes = match args.get(2) {
                Some(path) => std::fs::read(path).expect("read reply file"),
                None => {
                    let mut buf = Vec::new();
                    std::io::stdin().read_to_end(&mut buf).expect("read stdin");
                    buf
                }
            };
            req.bytes_b64 = Some(base64::engine::general_purpose::STANDARD.encode(bytes));
        }
        _ => {
            eprintln!("usage: relay-tool await|read|tool <json>|reply DONE|UNFINISHED [file]");
            std::process::exit(64);
        }
    }
    let resp = if std::env::var("RELAY_TOOL_SOCKET").is_ok() {
        let socket = PathBuf::from(std::env::var("RELAY_TOOL_SOCKET").unwrap());
        tool_call_unix(&socket, &req)
    } else {
        call_ssh(&req)
    };
    match resp {
        Ok(resp) => {
            if cmd == "read" {
                if let Some(b64) = &resp.bytes_b64 {
                    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).unwrap_or_default();
                    let _ = std::io::stdout().write_all(&bytes);
                    return;
                }
            }
            println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
            if resp.rejection.is_some() {
                std::process::exit(2);
            }
            if !resp.ok {
                std::process::exit(1);
            }
        }
        Err(e) => {
            eprintln!("relay-tool: {e}");
            std::process::exit(1);
        }
    }
}
