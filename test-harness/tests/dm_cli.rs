// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used)]
#![allow(clippy::too_many_lines)]

//! Hermetic CLI validation for the opt-in Driver Manager mode.
//!
//! Every case here is a usage error that is rejected while parsing arguments,
//! before `odbc32.dll` is loaded or the registry is consulted.

use std::process::{Command, Output};

const HARNESS: &str = env!("CARGO_BIN_EXE_flex-odbc-test-harness");

fn run(args: &[&str]) -> Output {
    Command::new(HARNESS)
        .args(args)
        .env_remove("FLEX_ODBC_CONFORMANCE_SIDECARS")
        .output()
        .expect("run the harness binary")
}

fn assert_usage_error(output: &Output, expected: &str) {
    assert!(
        !output.status.success(),
        "expected a nonzero exit; stdout was: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(expected),
        "stderr did not contain {expected:?}: {stderr}"
    );
    assert!(
        stderr.contains("Usage:"),
        "stderr did not print the usage text: {stderr}"
    );
}

#[test]
fn dm_requires_a_dsn() {
    assert_usage_error(&run(&["--dm"]), "--dm needs --dsn");
}

#[test]
fn dsn_requires_dm() {
    assert_usage_error(
        &run(&["--dsn", "flex-odbc Test"]),
        "--dsn is only valid with --dm",
    );
}

#[test]
fn dm_conflicts_with_a_driver_mode() {
    assert_usage_error(
        &run(&["--dm", "--dsn", "flex-odbc Test", "--library"]),
        "--dm cannot be combined with --library or --dll",
    );
    assert_usage_error(
        &run(&["--dm", "--dsn", "flex-odbc Test", "--dll", "missing.dll"]),
        "--dm cannot be combined with --library or --dll",
    );
}

#[test]
fn dm_conflicts_with_a_sidecar_command() {
    assert_usage_error(
        &run(&[
            "--dm",
            "--dsn",
            "flex-odbc Test",
            "--sidecar",
            "missing.exe",
        ]),
        "--dm cannot be combined with --sidecar",
    );
}

#[test]
fn dm_conflicts_with_the_golden_tiers() {
    assert_usage_error(
        &run(&["--dm", "--dsn", "flex-odbc Test", "--replay"]),
        "--dm cannot be combined with --replay",
    );
    assert_usage_error(
        &run(&["--dm", "--dsn", "flex-odbc Test", "--queries"]),
        "--dm cannot be combined with --queries",
    );
    assert_usage_error(
        &run(&["--dm", "--dsn", "flex-odbc Test", "--parameters"]),
        "--dm cannot be combined with --parameters",
    );
}

#[test]
fn dm_config_failure_requires_dm() {
    assert_usage_error(
        &run(&["--dm-config-failure", "missing"]),
        "--dm-config-failure requires --dm",
    );
    assert_usage_error(
        &run(&["--dm-config-failure", "unusable", "--library"]),
        "--dm-config-failure requires --dm",
    );
}

#[test]
fn dm_config_failure_requires_a_dsn() {
    assert_usage_error(
        &run(&["--dm", "--dm-config-failure", "missing"]),
        "--dm needs --dsn",
    );
}

#[test]
fn dm_config_failure_rejects_an_unknown_shape() {
    let output = run(&[
        "--dm",
        "--dsn",
        "flex-odbc Test",
        "--dm-config-failure",
        "bogus",
    ]);
    assert_usage_error(&output, "--dm-config-failure needs missing|unusable");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("missing") && stderr.contains("unusable"),
        "stderr did not name both shapes: {stderr}"
    );
}

#[test]
fn dm_config_failure_conflicts_with_every_dm_conflict() {
    assert_usage_error(
        &run(&[
            "--dm",
            "--dsn",
            "flex-odbc Test",
            "--dm-config-failure",
            "missing",
            "--library",
        ]),
        "--dm cannot be combined with --library or --dll",
    );
    assert_usage_error(
        &run(&[
            "--dm",
            "--dsn",
            "flex-odbc Test",
            "--dm-config-failure",
            "missing",
            "--dll",
            "missing.dll",
        ]),
        "--dm cannot be combined with --library or --dll",
    );
    assert_usage_error(
        &run(&[
            "--dm",
            "--dsn",
            "flex-odbc Test",
            "--dm-config-failure",
            "missing",
            "--sidecar",
            "missing.exe",
        ]),
        "--dm cannot be combined with --sidecar",
    );
    assert_usage_error(
        &run(&[
            "--dm",
            "--dsn",
            "flex-odbc Test",
            "--dm-config-failure",
            "missing",
            "--replay",
        ]),
        "--dm cannot be combined with --replay",
    );
    assert_usage_error(
        &run(&[
            "--dm",
            "--dsn",
            "flex-odbc Test",
            "--dm-config-failure",
            "missing",
            "--queries",
        ]),
        "--dm cannot be combined with --queries",
    );
}
