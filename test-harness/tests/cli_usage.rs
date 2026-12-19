//! CLI usage validation.

#![allow(clippy::too_many_lines)]

use std::process::Command;

#[test]
fn cli_rejects_the_retired_grpc_flag() {
    let output = Command::new(env!("CARGO_BIN_EXE_flex-odbc-test-harness"))
        .arg("--grpc")
        .output()
        .expect("spawn the harness");
    assert!(!output.status.success(), "--grpc is no longer an argument");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("unknown argument") && stderr.contains("--grpc"),
        "the message must name the unknown argument: {stderr}"
    );
}
