//! relay-discord: Tally's Discord window process (design §4.1).
//! Modes:
//!   mock  --config C --scenario S --out T   rehearsal against the scripted transport
//!   live  --config C                        the real gateway (bot token from file)
use relay_discord::{AdapterConfig, DiscordAdapter, DiscordEvent, GatewayTransport, MockTransport};
use relay_doors::http_room::HttpRoom;
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Deserialize)]
struct Cfg {
    room_url: String,
    credential_file: PathBuf,
    #[serde(default)]
    token_file: Option<PathBuf>,
    michael_user_id: String,
    command_channel_id: String,
    index_channel_id: String,
    viewer_base: String,
    viewer_token: String,
    #[serde(default = "default_name")]
    display_name: String,
    #[serde(default = "default_poll")]
    poll_ms: u64,
}

fn default_name() -> String {
    "Tally".to_string()
}
fn default_poll() -> u64 {
    3000
}

fn load_cfg(path: &str) -> (Cfg, AdapterConfig, String) {
    let cfg: Cfg = serde_json::from_str(&std::fs::read_to_string(path).expect("read discord config"))
        .expect("parse discord config");
    let credential = std::fs::read_to_string(&cfg.credential_file)
        .expect("read michael credential")
        .trim()
        .to_string();
    let adapter_cfg = AdapterConfig {
        michael_user_id: cfg.michael_user_id.clone(),
        command_channel_id: cfg.command_channel_id.clone(),
        index_channel_id: cfg.index_channel_id.clone(),
        viewer_base: cfg.viewer_base.clone(),
        viewer_token: cfg.viewer_token.clone(),
        display_name: cfg.display_name.clone(),
    };
    (cfg, adapter_cfg, credential)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().cloned().unwrap_or_default();
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1).cloned());
    let cfg_path = get("--config").expect("--config");
    let (cfg, adapter_cfg, credential) = load_cfg(&cfg_path);
    match mode.as_str() {
        "mock" => {
            let scenario_path = get("--scenario").expect("--scenario");
            let out_path = get("--out").expect("--out");
            let steps: Vec<Vec<DiscordEvent>> =
                serde_json::from_str(&std::fs::read_to_string(&scenario_path).expect("read scenario"))
                    .expect("parse scenario");
            let mut adapter = DiscordAdapter::new(
                MockTransport::default(),
                Box::new(HttpRoom::new(&cfg.room_url)),
                credential,
                adapter_cfg,
            );
            let mut notes: Vec<String> = Vec::new();
            for step in steps {
                adapter.transport.feed(step);
                notes.extend(adapter.step());
            }
            let transcript = serde_json::json!({
                "mode": "mock",
                "notes": notes,
                "actions": adapter.transport.actions,
            });
            std::fs::write(&out_path, serde_json::to_string_pretty(&transcript).unwrap()).expect("write transcript");
            println!("relay-discord mock: {} notes, {} actions -> {}", notes.len(), adapter.transport.actions.len(), out_path);
        }
        "live" => {
            let token_path = cfg.token_file.clone().expect("token_file required for live mode");
            let token = std::fs::read_to_string(&token_path).expect("read bot token").trim().to_string();
            let transport = GatewayTransport::connect(&token).expect("gateway connect");
            let mut adapter = DiscordAdapter::new(
                transport,
                Box::new(HttpRoom::new(&cfg.room_url)),
                credential,
                adapter_cfg,
            );
            eprintln!("relay-discord: live as {}", cfg.display_name);
            loop {
                let notes = adapter.step();
                for n in notes {
                    eprintln!("relay-discord: {n}");
                }
                std::thread::sleep(std::time::Duration::from_millis(cfg.poll_ms));
            }
        }
        _ => {
            eprintln!("usage: relay-discord mock|live --config C [--scenario S --out T]");
            std::process::exit(64);
        }
    }
}
