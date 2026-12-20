//! Usage-error matrix and the missing-DLL-environment failure for `--dm`.

#![allow(clippy::expect_used, clippy::panic)]

use std::ffi::OsString;
use std::process::{Command, Output};

use flex_odbc_perf::{Parsed, parse_args};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_flex-odbc-perf"))
        .args(args)
        .output()
        .expect("the benchmark binary runs")
}

fn parse(args: &[&str]) -> Result<Parsed, String> {
    let mut argv = vec![OsString::from("flex-odbc-perf")];
    argv.extend(args.iter().map(OsString::from));
    parse_args(argv)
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
fn cli_dm_matrix() {
    // `--dm` is not a local transport.
    assert_usage_error(&["--local", "--dm", "--dsn", "x"], "--dm");

    // `--dsn` is required with `--dm`, unique, and non-empty.
    assert_usage_error(&["--target", "mock", "--dm"], "--dsn");
    assert_usage_error(
        &["--target", "mock", "--dm", "--dsn", "x", "--dsn", "y"],
        "--dsn",
    );
    assert_usage_error(&["--target", "mock", "--dm", "--dsn", ""], "--dsn");

    // `--dm` is exactly one transport.
    assert_usage_error(
        &["--target", "mock", "--dm", "--dsn", "x", "--library"],
        "--dm",
    );
    assert_usage_error(
        &["--target", "mock", "--dm", "--dsn", "x", "--dll", "p"],
        "--dm",
    );

    // `--dsn` is forbidden without `--dm`.
    assert_usage_error(&["--target", "mock", "--library", "--dsn", "x"], "--dsn");
    assert_usage_error(&["--target", "mock", "--dll", "p", "--dsn", "x"], "--dsn");
    assert_usage_error(&["--target", "mock", "--dsn", "x"], "--dsn");
    assert_usage_error(
        &[
            "--target",
            "sidecar",
            "--sidecar",
            "x",
            "--library",
            "--dsn",
            "x",
        ],
        "--dsn",
    );

    // Valid combinations parse.
    assert!(matches!(
        parse(&["--target", "mock", "--dm", "--dsn", "x", "--scan-rows", "5"]),
        Ok(Parsed::Run(_))
    ));
    assert!(matches!(
        parse(&[
            "--target",
            "sidecar",
            "--sidecar",
            "x",
            "--dm",
            "--dsn",
            "x"
        ]),
        Ok(Parsed::Run(_))
    ));

    // The help text advertises `--dm --dsn` and hides the serve mode.
    let help = run(&["--help"]);
    assert_eq!(help.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&help.stdout);
    assert!(stdout.contains("--dm"), "{stdout:?}");
    assert!(stdout.contains("--dsn"), "{stdout:?}");
    assert!(
        !stdout.contains("--serve"),
        "help hides --serve: {stdout:?}"
    );
}

#[test]
fn dm_missing_dll_env_is_an_error() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    for value in [None, Some("")] {
        let out = directory.path().join("report.json");
        let mut command = Command::new(env!("CARGO_BIN_EXE_flex-odbc-perf"));
        command
            .args([
                "--target",
                "mock",
                "--dm",
                "--dsn",
                "flex-odbc-perf Test",
                "--iterations",
                "1",
                "--warmup",
                "0",
                "--out",
            ])
            .arg(&out);
        match value {
            None => {
                command.env_remove("FLEX_ODBC_DLL");
            }
            Some(value) => {
                command.env("FLEX_ODBC_DLL", value);
            }
        }
        let output = command.output().expect("the benchmark binary runs");
        assert_eq!(output.status.code(), Some(1), "value {value:?}");
        assert!(!out.exists(), "no report is written for value {value:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("FLEX_ODBC_DLL"),
            "stderr {stderr:?} names FLEX_ODBC_DLL for value {value:?}"
        );
    }
}
