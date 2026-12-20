//! Usage-error matrix for the `--target mock` command line.

#![allow(clippy::expect_used, clippy::panic)]

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_flex-odbc-perf"))
        .args(args)
        .output()
        .expect("the benchmark binary runs")
}

fn assert_usage_error(args: &[&str], named: &str) {
    let output = run(args);
    assert_eq!(output.status.code(), Some(2), "args {args:?}");
    assert!(output.stdout.is_empty(), "stdout is empty for {args:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(named),
        "stderr {stderr:?} names {named} for {args:?}"
    );
}

#[test]
fn cli_mock_matrix() {
    // Neither transport, then both transports.
    assert_usage_error(&["--target", "mock"], "--library");
    assert_usage_error(&["--target", "mock"], "--dll");
    assert_usage_error(
        &["--target", "mock", "--library", "--dll", "x.dll"],
        "--dll",
    );

    // Mode and transport exclusions.
    assert_usage_error(&["--local", "--target", "mock"], "--target");
    assert_usage_error(&["--local", "--library"], "--library");
    assert_usage_error(&["--local", "--dll", "x.dll"], "--dll");

    // Mock-only flags with `--local`.
    assert_usage_error(&["--local", "--scan-rows", "5"], "--scan-rows");
    assert_usage_error(&["--local", "--environments", "2"], "--environments");
    assert_usage_error(&["--local", "--skip-lob"], "--skip-lob");

    // `--skip-lob` is mock-only.
    assert_usage_error(
        &[
            "--target",
            "sidecar",
            "--sidecar",
            "x",
            "--library",
            "--skip-lob",
        ],
        "--skip-lob",
    );

    // Restricted values.
    assert_usage_error(&["--target", "other"], "--target");
    assert_usage_error(&["--local", "--dm"], "--dm");

    // Range checks.
    assert_usage_error(
        &["--target", "mock", "--library", "--scan-rows", "0"],
        "--scan-rows",
    );
    assert_usage_error(
        &["--target", "mock", "--library", "--environments", "0"],
        "--environments",
    );
    assert_usage_error(
        &["--target", "mock", "--library", "--iterations", "0"],
        "--iterations",
    );
    assert_usage_error(
        &["--target", "mock", "--library", "--warmup", "-1"],
        "--warmup",
    );

    // Duplicates.
    assert_usage_error(
        &["--target", "mock", "--target", "mock", "--library"],
        "--target",
    );
    assert_usage_error(&["--target", "mock", "--library", "--library"], "--library");
    assert_usage_error(
        &[
            "--target",
            "mock",
            "--library",
            "--scan-rows",
            "5",
            "--scan-rows",
            "5",
        ],
        "--scan-rows",
    );
    assert_usage_error(
        &["--target", "mock", "--library", "--skip-lob", "--skip-lob"],
        "--skip-lob",
    );

    // Enforcement requires a baseline; unknown flags are named.
    assert_usage_error(&["--local", "--enforce"], "--enforce");
    assert_usage_error(&["--local", "--bogus"], "--bogus");

    // `--help` prints the benchmark usage and hides the hidden serve mode.
    let help = run(&["--help"]);
    assert_eq!(help.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&help.stdout);
    assert!(stdout.contains("--local"), "{stdout:?}");
    assert!(stdout.contains("--target mock"), "{stdout:?}");
    assert!(
        !stdout.contains("--serve"),
        "help hides --serve: {stdout:?}"
    );
}
