use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let socket = args
        .iter()
        .position(|a| a == "--socket")
        .and_then(|i| args.get(i + 1))
        .expect("--socket <path>");
    let stdin = std::io::stdin();
    let mut line = String::new();
    if stdin.lock().read_line(&mut line).is_err() {
        std::process::exit(1);
    }
    let req: relay_doors::toolproto::ToolRequest = match serde_json::from_str(&line) {
        Ok(r) => r,
        Err(e) => {
            println!("{{\"ok\":false,\"error\":\"bad request: {e}\"}}");
            std::process::exit(1);
        }
    };
    match relay_doors::toolproto::tool_call_unix(&PathBuf::from(socket), &req) {
        Ok(resp) => {
            println!("{}", serde_json::to_string(&resp).unwrap_or_default());
        }
        Err(e) => {
            println!("{{\"ok\":false,\"error\":\"{e}\"}}");
            std::process::exit(1);
        }
    }
    let _ = std::io::stdout().flush();
}
