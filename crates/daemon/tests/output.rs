//! The helper that changes the sound output, as the agent starts it.

#![cfg(windows)]

use std::process::Command;

#[test]
fn an_unknown_output_is_refused_without_a_crash() {
    let id = "{0.0.0.00000000}.{00000000-0000-0000-0000-000000000000}";
    let agent = env!("CARGO_BIN_EXE_remoteanythingd");
    let end = Command::new(agent).args(["--use-output", id]).output().unwrap();
    assert_eq!(end.status.code(), Some(1), "{end:?}");
}
