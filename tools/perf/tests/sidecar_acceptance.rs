//! End-to-end acceptance for the `--target sidecar` benchmark.

#![allow(clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

const PHASES: [&str; 12] = [
    "sidecar.env.handshake",
    "sidecar.connect",
    "sidecar.prepare",
    "sidecar.execute",
    "sidecar.getdata.row",
    "sidecar.bindcol.row",
    "sidecar.catalog.tables",
    "sidecar.info.dbms",
    "sidecar.wide.exec_direct",
    "sidecar.wide.info",
    "sidecar.env.parallel",
    "sidecar.calibrate.cpu",
];

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_flex-odbc-perf"))
        .args(args)
        .output()
        .expect("the benchmark binary runs")
}

fn read_report(path: &Path) -> Value {
    let text = fs::read_to_string(path).expect("the report is written");
    serde_json::from_str(&text).expect("the report parses")
}

fn phase_names(report: &Value) -> Vec<String> {
    report["phases"]
        .as_array()
        .expect("a phase array")
        .iter()
        .map(|phase| phase["name"].as_str().expect("a phase name").to_owned())
        .collect()
}

fn assert_metrics(phase: &Value) {
    for metric in ["p50_ns", "p95_ns", "p99_ns", "throughput_per_sec"] {
        let value = phase[metric].as_f64().expect("a numeric metric");
        assert!(value.is_finite() && value >= 0.0, "{metric} = {value}");
    }
}

#[test]
fn sidecar_report_covers_phases() {
    let exe = env!("CARGO_BIN_EXE_flex-odbc-perf");
    let command = format!("\"{exe}\" --serve");
    let directory = tempfile::tempdir().expect("a temp directory");
    let out = directory.path().join("sidecar.json");

    let output = run(&[
        "--target",
        "sidecar",
        "--sidecar",
        &command,
        "--library",
        "--iterations",
        "3",
        "--warmup",
        "1",
        "--environments",
        "2",
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "the sidecar run succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty(), "--out keeps stdout empty");

    let report = read_report(&out);
    assert_eq!(report["schema"].as_u64(), Some(1));
    assert_eq!(report["mode"], "sidecar");
    assert_eq!(report["target"], "sidecar");
    assert_eq!(report["transport"], "library");
    assert_eq!(report["sidecar"], command.as_str());
    assert_eq!(report["iterations"].as_u64(), Some(3));
    assert_eq!(report["warmup"].as_u64(), Some(1));
    assert_eq!(report["cargo_profile"], "debug");
    assert_eq!(report["machine_tag"]["target"], "sidecar");
    assert_eq!(report["machine_tag"]["transport"], "library");
    assert_eq!(report["machine_tag"]["sidecar"], command.as_str());
    assert_eq!(phase_names(&report), PHASES, "phase order");

    for name in PHASES {
        let entry = report["phases"]
            .as_array()
            .expect("a phase array")
            .iter()
            .find(|phase| phase["name"] == name)
            .unwrap_or_else(|| panic!("phase {name} is present"));
        assert_eq!(entry["samples"].as_u64(), Some(3), "{name}");
        assert_metrics(entry);
    }
    let calibrate = report["phases"]
        .as_array()
        .expect("a phase array")
        .iter()
        .find(|phase| phase["name"] == "sidecar.calibrate.cpu")
        .expect("the calibrator phase is present");
    assert_eq!(calibrate["samples"].as_u64(), Some(3));
    assert_metrics(calibrate);
}

#[test]
fn sidecar_spawn_failure() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let out = directory.path().join("spawn.json");
    let output = run(&[
        "--target",
        "sidecar",
        "--sidecar",
        "definitely-not-a-real-command-xyz --serve",
        "--library",
        "--iterations",
        "1",
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "stdout is empty");
    assert!(!out.exists(), "no report is written");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("definitely-not-a-real-command-xyz") || stderr.contains("spawn"),
        "stderr names the failure: {stderr}"
    );
}
