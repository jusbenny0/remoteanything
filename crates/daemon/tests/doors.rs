//! Runs `doors.sh`, which builds networks out of namespaces. That needs `unshare`,
//! `ip`, `nsenter`, `curl` and `ping`, and a system that allows it without root.

#![cfg(target_os = "linux")]

use std::io::Write;
use std::process::Command;

#[test]
fn only_home_networks_reach_the_agent() {
    let namespaces = |argv: &[&str]| Command::new("unshare").arg("-rnm").args(argv).output();
    let possible = namespaces(&[
        "sh",
        "-c",
        "for p in nsenter curl ping; do command -v $p || exit 1; done; ip link add test0 type veth peer name test1",
    ]);
    if !possible.as_ref().is_ok_and(|o| o.status.success()) {
        let why = possible
            .map_or_else(|e| e.to_string(), |o| String::from_utf8_lossy(&o.stderr).trim().to_string());
        assert!(std::env::var_os("CI").is_none(), "no network namespaces here: {why}");
        // The test harness does not capture this, so nobody takes it for a pass.
        let text =
            format!("\nSKIPPED only_home_networks_reach_the_agent, no network namespaces here: {why}\n");
        std::io::stderr().write_all(text.as_bytes()).unwrap();
        return;
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doors.sh");
    let run = namespaces(&["sh", script, env!("CARGO_BIN_EXE_remoteanythingd")]).unwrap();
    let text = String::from_utf8_lossy(&run.stdout) + String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{text}");
}
