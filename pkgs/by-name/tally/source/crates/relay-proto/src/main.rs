//! `relay-proto` — the disposable Relay prototype.
//!
//! ```text
//! relay-proto prove   [--dir DIR] [--b-mode reply-file|finish-tool|slow] [--crash-at POINT] [--kill-when b-received]
//!                     multi-process §6.2 proving exchange; prints the observer account and digest trail
//! relay-proto prove-inproc [--b-mode MODE]      the same exchange in one process with a manual clock
//! relay-proto account --dir DIR                 terminal observer: the account of an existing run
//! relay-proto body    --dir DIR ITEM [--answer] exact original bytes of a letter (or its answer) on stdout
//! relay-proto accept  [all|race|stall|dup|crash|loop|a|b1..b3|c|d1|d2|e1|e2] [--dir DIR]
//!                     acceptance tests (brief §5); PASS/FAIL per check; exit 1 on any failure
//! relay-proto relay   --dir DIR [--crash-at P]  (internal) the dispatcher process
//! relay-proto doors   --dir DIR [--b-mode M]    (internal) the XDDD-side doors process
//! ```
use relay_core::account::{self, Which};
use relay_core::policy::Policy;
use relay_proto::acceptance;
use relay_proto::multiproc::{self, MpOptions};
use relay_proto::{proving_a, Harness, A, B};
use rusqlite::{Connection, OpenFlags};
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("help");
    let dir = PathBuf::from(arg(&args, "--dir").unwrap_or_else(|| "runs/proving".into()));
    let b_mode = arg(&args, "--b-mode").unwrap_or_else(|| "reply-file".into());
    let code = match cmd {
        "relay" => report(multiproc::relay_process(&dir, arg(&args, "--crash-at"))),
        "doors" => report(multiproc::doors_process(&dir, &b_mode)),
        "prove" => {
            let opts = MpOptions {
                dir: dir.clone(),
                exe: std::env::current_exe().expect("own executable"),
                b_mode,
                crash_at: arg(&args, "--crash-at"),
                kill_when: arg(&args, "--kill-when"),
                timeout: Duration::from_secs(60),
            };
            match multiproc::run(&opts) {
                Ok(o) => {
                    println!("{}", o.account);
                    println!("{}", o.report.render());
                    println!(" PROCESSES: dispatcher started {} time(s); doors process ran throughout", o.relay_starts);
                    for i in &o.interruptions {
                        println!("  interruption: {i}");
                    }
                    println!("\n run directory: {}", o.dir.display());
                    if o.report.passed() { 0 } else { 1 }
                }
                Err(e) => {
                    eprintln!("prove failed: {e}");
                    2
                }
            }
        }
        "prove-inproc" => {
            let mut h = Harness::new(
                "prove-inproc",
                vec![(A, Box::new(proving_a())), (B, Box::new(relay_proto::b_responder(&b_mode)))],
                relay_core::fault::Faults::none(),
            );
            match h.run_until("proving exchange", 60 * 60_000, |h| h.closed("R-0001")) {
                Ok(()) => {
                    let r = h.report("R-0001");
                    println!("{}", h.account());
                    println!("{}", r.render());
                    if r.passed() { 0 } else { 1 }
                }
                Err(e) => {
                    eprintln!("{e}");
                    2
                }
            }
        }
        "accept" => {
            let sel = args.get(2).filter(|a| !a.starts_with("--")).cloned().unwrap_or_else(|| "all".into());
            let base = PathBuf::from(arg(&args, "--dir").unwrap_or_else(|| "runs/acceptance".into()));
            let exe = std::env::current_exe().expect("own executable");
            let results = acceptance::run_suite(&sel, &exe, &base);
            for s in &results {
                println!("{}", s.render());
            }
            println!("{}", acceptance::summary(&results));
            if results.is_empty() {
                eprintln!("no scenario matches `{sel}`");
                2
            } else if results.iter().all(|s| s.passed()) {
                0
            } else {
                1
            }
        }
        "account" => {
            let c = Connection::open_with_flags(dir.join("ledger.sqlite"), OpenFlags::SQLITE_OPEN_READ_ONLY).expect("ledger");
            println!("{}", account::render(&c, Policy::test_charter().tz()));
            0
        }
        "body" => {
            let c = Connection::open_with_flags(dir.join("ledger.sqlite"), OpenFlags::SQLITE_OPEN_READ_ONLY).expect("ledger");
            let item = args.iter().skip(2).find(|a| a.starts_with("R-")).cloned().unwrap_or_else(|| "R-0001".into());
            let which = if args.iter().any(|a| a == "--answer") { Which::Answer } else { Which::Letter };
            match account::body_of(&c, &item, which) {
                Some(b) => {
                    std::io::stdout().write_all(&b).unwrap();
                    0
                }
                None => {
                    eprintln!("no such body");
                    1
                }
            }
        }
        _ => {
            eprintln!("{}", include_str!("main.rs").lines().take(15).collect::<Vec<_>>().join("\n"));
            2
        }
    };
    std::process::exit(code);
}

fn report(r: Result<(), String>) -> i32 {
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}
