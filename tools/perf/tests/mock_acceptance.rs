//! End-to-end acceptance for the `--target mock` benchmark.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

const PHASES: [&str; 16] = [
    "mock.env.handshake",
    "mock.connect",
    "mock.prepare",
    "mock.execute",
    "mock.fetch.page",
    "mock.getdata.small",
    "mock.bindcol.small",
    "mock.catalog.tables",
    "mock.info.dbms",
    "mock.wide.exec_direct",
    "mock.wide.info",
    "mock.env.parallel",
    "mock.scan.getdata.call",
    "mock.scan.getdata.page",
    "mock.scan.bindcol.call",
    "mock.scan.bindcol.page",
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

fn phase<'a>(report: &'a Value, name: &str) -> &'a Value {
    report["phases"]
        .as_array()
        .expect("a phase array")
        .iter()
        .find(|phase| phase["name"] == name)
        .unwrap_or_else(|| panic!("phase {name} is present"))
}

fn assert_metrics(phase: &Value) {
    for metric in ["p50_ns", "p95_ns", "p99_ns", "throughput_per_sec"] {
        let value = phase[metric].as_f64().expect("a numeric metric");
        assert!(value.is_finite() && value >= 0.0, "{metric} = {value}");
    }
}

fn run_mock_scan(directory: &Path, iterations: &str, environments: &str) -> Value {
    let out = directory.join(format!("mock-{iterations}-{environments}.json"));
    let output = run(&[
        "--target",
        "mock",
        "--library",
        "--iterations",
        iterations,
        "--warmup",
        "0",
        "--scan-rows",
        "250",
        "--environments",
        environments,
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "the mock run succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty(), "--out keeps stdout empty");
    read_report(&out)
}

#[test]
fn scan_phase_sample_counts() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let report = run_mock_scan(directory.path(), "2", "2");

    assert_eq!(phase(&report, "mock.scan.getdata.call")["samples"], 2000);
    assert_eq!(phase(&report, "mock.scan.bindcol.call")["samples"], 250);
    assert_eq!(phase(&report, "mock.scan.getdata.page")["samples"], 3);
    assert_eq!(phase(&report, "mock.scan.bindcol.page")["samples"], 3);

    let names = phase_names(&report);
    let scan: Vec<&String> = names
        .iter()
        .filter(|name| name.starts_with("mock.scan."))
        .collect();
    assert_eq!(
        scan,
        [
            "mock.scan.getdata.call",
            "mock.scan.getdata.page",
            "mock.scan.bindcol.call",
            "mock.scan.bindcol.page",
        ]
    );
}

#[test]
fn parallel_environments() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let path = directory.path().to_path_buf();
    let report = run_mock_scan(&path, "2", "2");
    let parallel = phase(&report, "mock.env.parallel");
    assert_eq!(parallel["samples"], 2);
    assert_metrics(parallel);

    // A single environment also succeeds.
    let _ = run_mock_scan(&path, "2", "1");
}

#[test]
fn wide_phases_succeed() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let report = run_mock_scan(directory.path(), "2", "2");
    for name in ["mock.wide.exec_direct", "mock.wide.info"] {
        let entry = phase(&report, name);
        assert!(entry["samples"].as_u64().unwrap_or(0) > 0, "{name}");
        assert_metrics(entry);
    }
}

#[test]
fn mock_report_covers_phases() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let out = directory.path().join("mock.json");
    let output = run(&[
        "--target",
        "mock",
        "--library",
        "--iterations",
        "3",
        "--warmup",
        "1",
        "--scan-rows",
        "250",
        "--environments",
        "2",
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "the mock run succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let report = read_report(&out);
    assert_eq!(report["schema"].as_u64(), Some(1));
    assert_eq!(report["mode"], "mock");
    assert_eq!(report["target"], "mock");
    assert_eq!(report["transport"], "library");
    assert_eq!(report["iterations"].as_u64(), Some(3));
    assert_eq!(report["warmup"].as_u64(), Some(1));
    assert_eq!(report["cargo_profile"], "debug");
    assert_eq!(report["machine_tag"]["target"], "mock");
    assert_eq!(report["machine_tag"]["transport"], "library");
    assert_eq!(phase_names(&report), PHASES, "phase order");

    let scan_names = [
        "mock.scan.getdata.call",
        "mock.scan.getdata.page",
        "mock.scan.bindcol.call",
        "mock.scan.bindcol.page",
    ];
    for name in PHASES {
        let entry = phase(&report, name);
        if !scan_names.contains(&name) {
            assert_eq!(entry["samples"].as_u64(), Some(3), "{name}");
        }
        assert_metrics(entry);
    }
}

#[test]
fn dll_without_trust_seam_is_rejected() {
    let system_root = std::env::var_os("SystemRoot").expect("SystemRoot is set on Windows");
    let mut kernel32 = PathBuf::from(system_root);
    kernel32.push("System32");
    kernel32.push("kernel32.dll");

    let directory = tempfile::tempdir().expect("a temp directory");
    let out = directory.path().join("dll.json");
    let output = run(&[
        "--target",
        "mock",
        "--dll",
        kernel32.to_str().expect("a UTF-8 path"),
        "--iterations",
        "1",
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!out.exists(), "no report is written");
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("test trust seam absent"),
        "stderr names the missing seam: {stderr}"
    );
}

#[test]
#[ignore = "requires FLEX_ODBC_DLL naming a test-trust-roots DLL"]
fn dll_transport_parity() {
    let Some(dll) = std::env::var_os("FLEX_ODBC_DLL") else {
        eprintln!("dll_transport_parity skipped: FLEX_ODBC_DLL is unset");
        return;
    };
    let directory = tempfile::tempdir().expect("a temp directory");

    let library_out = directory.path().join("library.json");
    let library = run(&[
        "--target",
        "mock",
        "--library",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--scan-rows",
        "250",
        "--environments",
        "1",
        "--out",
        library_out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(
        library.status.code(),
        Some(0),
        "library run: {}",
        String::from_utf8_lossy(&library.stderr)
    );

    let dll_out = directory.path().join("dll.json");
    let dll_run = run(&[
        "--target",
        "mock",
        "--dll",
        dll.to_str().expect("a UTF-8 path"),
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--scan-rows",
        "250",
        "--environments",
        "1",
        "--out",
        dll_out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(
        dll_run.status.code(),
        Some(0),
        "dll run: {}",
        String::from_utf8_lossy(&dll_run.stderr)
    );

    let library_report = read_report(&library_out);
    let dll_report = read_report(&dll_out);
    assert_eq!(dll_report["transport"], "dll");
    assert_eq!(phase_names(&library_report), phase_names(&dll_report));
    for name in ["mock.scan.getdata.call", "mock.scan.bindcol.call"] {
        assert_eq!(
            phase(&library_report, name)["samples"],
            phase(&dll_report, name)["samples"],
            "{name}"
        );
    }
}
