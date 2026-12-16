//! Acceptance tests of the build brief §5 (design §6.5 core tests), run by `cargo test`.
//! The scenarios live in `relay_proto::acceptance`; `relay-proto accept` runs the same code.
//! Run with `-- --nocapture` to see each scenario's evidence and per-check PASS/FAIL report.
use relay_proto::acceptance::{self as acc, Scenario};
use std::path::Path;

fn assert_passed(s: &Scenario) {
    println!("{}", s.render());
    assert!(s.passed(), "scenario {} failed: {:#?}", s.id, s.failures());
}

#[test]
fn a_race_open_item_and_contested_grant() {
    assert_passed(&acc::race());
}

#[test]
fn b1_stall_resident_never_answers() {
    assert_passed(&acc::stall_hung());
}

#[test]
fn b2_stall_silent_gate_quarantine() {
    assert_passed(&acc::stall_silent_gate());
}

#[test]
fn b3_stall_runtime_never_enters() {
    assert_passed(&acc::stall_no_entry());
}

#[test]
fn c_duplicate_submission() {
    assert_passed(&acc::duplicate());
}

/// Real process death: spawns the `relay-proto` binary as dispatcher and doors processes.
#[test]
fn d1_crash_restart_multiprocess() {
    let exe = Path::new(env!("CARGO_BIN_EXE_relay-proto"));
    let base = std::env::temp_dir().join("relay-proto-tests").join("accept-d1");
    let results = acc::crash_multiprocess(exe, &base);
    for s in &results {
        println!("{}", s.render());
    }
    println!("{}", acc::summary(&results));
    let failed: Vec<_> = results.iter().filter(|s| !s.passed()).map(|s| (s.id.clone(), s.failures())).collect();
    assert!(failed.is_empty(), "crash/restart failures: {failed:#?}");
}

#[test]
fn d2_crash_restart_inproc_sweep() {
    assert_passed(&acc::crash_inproc_sweep());
}

#[test]
fn e1_loop_guard_two_residents_ping_pong() {
    assert_passed(&acc::loop_ping_pong());
}

#[test]
fn e2_loop_guard_numeric_chain_limits() {
    assert_passed(&acc::chain_limits());
}
