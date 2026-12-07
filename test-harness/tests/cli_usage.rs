//! CLI usage validation for the default (no `grpc` feature) build.
//!
//! The feature-build half of the same scenario lives in
//! `tests/grpc_conformance.rs`; the two halves are separate functions under
//! one scenario name because they require different builds.

#[cfg(not(feature = "grpc"))]
use std::process::Command;

#[cfg(not(feature = "grpc"))]
#[test]
fn grpc_cli_usage_requires_the_feature_and_rejects_pipe_flags() {
    let output = Command::new(env!("CARGO_BIN_EXE_flex-odbc-test-harness"))
        .arg("--grpc")
        .output()
        .expect("spawn the harness");
    assert!(
        !output.status.success(),
        "--grpc must fail without the feature"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("grpc") && stderr.contains("feature"),
        "the message must name the grpc feature: {stderr}"
    );
}
