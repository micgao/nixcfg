//! relay-hostd: the fixed-command host agent (design §5.1). It answers exactly
//! three questions — does the installed release match its signed manifest, is the
//! journal quorum reachable and who is the writer, are the expected units active —
//! and nothing else. It has no shell, no correspondence access, and no way to
//! change Relay's behaviour: maintenance travels by signed release (§5.8), and
//! this tool only *verifies* what a release installed.
use base64::Engine as _;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Deserialize)]
struct Manifest {
    release: String,
    name: String,
    files: BTreeMap<String, String>,
    #[serde(default)]
    charter_sha256: Option<String>,
}

fn sha256_file(path: &std::path::Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut h = Sha256::new();
    h.update(&bytes);
    Ok(format!("{:x}", h.finalize()))
}

fn cmd_verify(manifest_path: &str, root: &str) -> i32 {
    let text = match std::fs::read_to_string(manifest_path) {
        Ok(t) => t,
        Err(e) => {
            println!("{}", serde_json::json!({"ok": false, "error": format!("manifest: {e}")}));
            return 1;
        }
    };
    let manifest: Manifest = match serde_json::from_str(&text) {
        Ok(m) => m,
        Err(e) => {
            println!("{}", serde_json::json!({"ok": false, "error": format!("manifest parse: {e}")}));
            return 1;
        }
    };
    let root = PathBuf::from(root);
    let mut mismatches = Vec::new();
    let mut checked = 0usize;
    for (rel, want) in &manifest.files {
        checked += 1;
        match sha256_file(&root.join(rel)) {
            Ok(got) if &got == want => {}
            Ok(got) => mismatches.push(serde_json::json!({"file": rel, "want": want, "got": got})),
            Err(e) => mismatches.push(serde_json::json!({"file": rel, "error": e})),
        }
    }
    let ok = mismatches.is_empty();
    println!(
        "{}",
        serde_json::json!({
            "ok": ok, "release": manifest.release, "name": manifest.name,
            "files_checked": checked, "mismatches": mismatches,
            "charter_sha256": manifest.charter_sha256,
        })
    );
    if ok { 0 } else { 1 }
}

fn etcd_get(endpoints: &[String], key: &str) -> Result<Option<String>, String> {
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(5)).build();
    let kb = base64::engine::general_purpose::STANDARD.encode(key.as_bytes());
    let mut last_err = String::new();
    for ep in endpoints {
        let url = format!("{}/v3/kv/range", ep.trim_end_matches('/'));
        match agent.post(&url).send_json(serde_json::json!({"key": kb})) {
            Ok(resp) => {
                let v: serde_json::Value = resp.into_json().map_err(|e| e.to_string())?;
                if let Some(kv) = v["kvs"].as_array().and_then(|a| a.first()) {
                    if let Some(val) = kv["value"].as_str() {
                        let bytes = base64::engine::general_purpose::STANDARD
                            .decode(val)
                            .map_err(|e| e.to_string())?;
                        return Ok(Some(String::from_utf8_lossy(&bytes).to_string()));
                    }
                }
                return Ok(None);
            }
            Err(e) => last_err = format!("{ep}: {e}"),
        }
    }
    Err(last_err)
}

fn cmd_journal(endpoints: &[String]) -> i32 {
    let writer = etcd_get(endpoints, "relay/v1/writer");
    let head = etcd_get(endpoints, "relay/v1/head");
    let health = etcd_get(endpoints, "relay/v1/health");
    let reachable = writer.is_ok();
    println!(
        "{}",
        serde_json::json!({
            "quorum_reachable": reachable,
            "writer": writer.clone().ok().flatten(),
            "head": head.ok().flatten(),
            "health": health.ok().flatten(),
            "error": writer.err(),
        })
    );
    if reachable { 0 } else { 1 }
}

fn cmd_units(units: &[String], user: bool) -> i32 {
    let mut states = serde_json::Map::new();
    for unit in units {
        let mut cmd = std::process::Command::new("systemctl");
        if user {
            cmd.arg("--user");
        }
        let out = cmd.args(["is-active", unit]).output();
        let state = match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
            Err(e) => format!("error: {e}"),
        };
        states.insert(unit.clone(), serde_json::Value::String(state));
    }
    println!("{}", serde_json::json!({"units": states}));
    0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |flag: &str| -> Option<String> {
        args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1).cloned())
    };
    let code = match args.first().map(|s| s.as_str()) {
        Some("verify") => {
            let manifest = get("--manifest").expect("--manifest");
            let root = get("--root").expect("--root");
            cmd_verify(&manifest, &root)
        }
        Some("journal") => {
            let eps = get("--endpoints").expect("--endpoints");
            cmd_journal(&eps.split(',').map(|s| s.to_string()).collect::<Vec<_>>())
        }
        Some("units") => {
            let list = get("--units").expect("--units");
            cmd_units(&list.split(',').map(|s| s.to_string()).collect::<Vec<_>>(), args.iter().any(|a| a == "--user"))
        }
        _ => {
            eprintln!("usage: relay-hostd verify --manifest M --root R | journal --endpoints a,b,c | units --units a,b [--user]");
            64
        }
    };
    std::process::exit(code);
}
