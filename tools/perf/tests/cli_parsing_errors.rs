//! Usage-error behavior of the `flex-odbc-perf` binary.

#![allow(clippy::expect_used, clippy::panic)]

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_flex-odbc-perf"))
        .args(args)
        .output()
        .expect("the benchmark binary runs")
}

#[test]
fn cli_parsing_errors() {
    let cases: &[(&[&str], &str)] = &[
        (&[], "--local"),
        (&["--local", "--enforce"], "--enforce"),
        (&["--local", "--iterations", "0"], "--iterations"),
        (&["--local", "--warmup", "-1"], "--warmup"),
        (&["--local", "--target", "mock"], "--target"),
        (&["--local", "--dm"], "--dm"),
        (&["--local", "--library"], "--library"),
        (&["--local", "--dll"], "--dll"),
        (&["--local", "--bogus"], "--bogus"),
    ];

    for (args, named) in cases {
        let output = run(args);
        assert_eq!(output.status.code(), Some(2), "args {args:?}");
        assert!(output.stdout.is_empty(), "stdout is empty for {args:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(named),
            "stderr {stderr:?} names {named} for {args:?}"
        );
    }

    let help = run(&["--help"]);
    assert_eq!(help.status.code(), Some(0));
    assert!(!help.stdout.is_empty(), "--help writes the usage line");
    assert!(String::from_utf8_lossy(&help.stdout).contains("--local"));
}
