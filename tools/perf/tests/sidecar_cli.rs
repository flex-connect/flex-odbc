//! Usage-error matrix for the `--target sidecar` command line.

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
fn cli_sidecar_matrix() {
    // `--sidecar` is required with `--target sidecar` and forbidden elsewhere.
    assert_usage_error(&["--target", "sidecar", "--library"], "--sidecar");
    assert_usage_error(
        &["--target", "mock", "--library", "--sidecar", "x"],
        "--sidecar",
    );
    assert_usage_error(&["--local", "--sidecar", "x"], "--sidecar");
    assert_usage_error(
        &[
            "--target",
            "sidecar",
            "--library",
            "--sidecar",
            "x",
            "--sidecar",
            "y",
        ],
        "--sidecar",
    );
    assert_usage_error(
        &["--target", "sidecar", "--library", "--sidecar", ""],
        "--sidecar",
    );

    // Exactly one transport, the same rule as `--target mock`.
    assert_usage_error(&["--target", "sidecar", "--sidecar", "x"], "--library");
    assert_usage_error(
        &[
            "--target",
            "sidecar",
            "--sidecar",
            "x",
            "--library",
            "--dll",
            "y.dll",
        ],
        "--dll",
    );

    // `--scan-rows` stays mock-only; `--environments` is valid for sidecar.
    assert_usage_error(
        &[
            "--target",
            "sidecar",
            "--sidecar",
            "x",
            "--library",
            "--scan-rows",
            "5",
        ],
        "--scan-rows",
    );
    assert_usage_error(
        &[
            "--target",
            "sidecar",
            "--sidecar",
            "x",
            "--library",
            "--environments",
            "0",
        ],
        "--environments",
    );

    // Restricted values and missing values.
    assert_usage_error(&["--target", "other", "--library"], "--target");
    assert_usage_error(&["--target"], "--target");

    // Range checks, enforcement, and unknown flags.
    assert_usage_error(&["--local", "--iterations", "0"], "--iterations");
    assert_usage_error(&["--local", "--warmup", "-1"], "--warmup");
    assert_usage_error(&["--local", "--enforce"], "--enforce");
    assert_usage_error(&["--local", "--bogus"], "--bogus");

    // `--help` prints the sidecar usage form and hides the hidden serve mode.
    let help = run(&["--help"]);
    assert_eq!(help.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&help.stdout);
    assert!(stdout.contains("--target sidecar"), "{stdout:?}");
    assert!(stdout.contains("--sidecar"), "{stdout:?}");
    assert!(
        !stdout.contains("--serve"),
        "help hides --serve: {stdout:?}"
    );
}
