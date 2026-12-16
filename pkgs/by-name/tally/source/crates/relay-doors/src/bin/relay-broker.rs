//! relay-broker: the XDDD mailbox broker service (design §5.2). Owns the mailbox
//! roots for the Letta-lane residents; gates reach it over its unix socket and can
//! perform only the fixed mailbox operations, addressed by grant display name.
use relay_doors::broker::BrokerServer;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Deserialize)]
struct BrokerConfig {
    socket: PathBuf,
    roots: HashMap<String, PathBuf>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cfg_path = args.iter().position(|a| a == "--config").map(|i| args[i + 1].clone()).expect("--config <path>");
    let cfg: BrokerConfig = serde_json::from_str(&std::fs::read_to_string(&cfg_path).expect("read broker config"))
        .expect("parse broker config");
    let mut server = BrokerServer::new(cfg.roots).expect("open mailbox roots");
    eprintln!("relay-broker: serving {} residents on {}", server.resident_names().len(), cfg.socket.display());
    server.serve(&cfg.socket).expect("broker serve");
}
