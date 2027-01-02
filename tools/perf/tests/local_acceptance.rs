//! End-to-end acceptance for the `--local` benchmark.

#![allow(clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::process::Command;

use flex_odbc::odbc::convert::types::{SQL_C_CHAR, SQL_C_SLONG};
use flex_odbc::odbc::ffi::{SQLFetch, SQLGetData, SQLGetTypeInfo};
use flex_odbc::odbc::{self, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQLHSTMT, SQLLEN};
use flex_odbc_perf::report::GATE_FLOOR_NS;
use flex_odbc_perf::{Fixture, PHASES};
use serde_json::Value;

fn run(args: &[&str]) -> std::process::Output {
    run_with_env(args, &[("FLEX_ODBC_PERF_NO_WARMUP", Some("1"))])
}

fn run_with_env(args: &[&str], env: &[(&str, Option<&str>)]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_flex-odbc-perf"));
    command
        .args(args)
        .env("FLEX_ODBC_PERF_RETRY_COOLDOWN_MS", "0");
    for (key, value) in env {
        match value {
            Some(value) => {
                command.env(key, value);
            }
            None => {
                command.env_remove(key);
            }
        }
    }
    command.output().expect("the benchmark binary runs")
}

fn fetch(statement: SQLHSTMT) -> i16 {
    // SAFETY: `statement` is a live statement handle held by the fixture.
    unsafe { SQLFetch(statement) }
}

fn get_data(
    statement: SQLHSTMT,
    column: u16,
    target_type: i16,
    target: *mut std::ffi::c_void,
    buffer_length: SQLLEN,
    indicator: *mut SQLLEN,
) -> i16 {
    // SAFETY: the caller passes a buffer of at least `buffer_length` bytes.
    unsafe {
        SQLGetData(
            statement,
            column,
            target_type,
            target,
            buffer_length,
            indicator,
        )
    }
}

fn type_info(statement: SQLHSTMT) -> i16 {
    // SAFETY: `statement` is a live statement handle held by the fixture.
    unsafe { SQLGetTypeInfo(statement, odbc::type_info::SQL_ALL_TYPES) }
}

fn ascii(buffer: &[u8], length: SQLLEN) -> String {
    let length = if length < 0 { 0 } else { length as usize };
    String::from_utf8_lossy(&buffer[..length.min(buffer.len())]).into_owned()
}

fn write_baseline(path: &Path, report: &Value) {
    let text = serde_json::to_string_pretty(report).expect("a baseline serializes");
    fs::write(path, text).expect("the baseline is written");
}

fn read_report(path: &Path) -> Value {
    let text = fs::read_to_string(path).expect("the report is written");
    serde_json::from_str(&text).expect("the report parses")
}

fn run_local_baseline(directory: &Path, name: &str) -> (Value, std::path::PathBuf) {
    let out = directory.join(name);
    let output = run(&[
        "--local",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "the local run succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = read_report(&out);
    (report, out)
}

fn phase_names(value: &Value) -> Vec<String> {
    value["phases"]
        .as_array()
        .expect("a phase array")
        .iter()
        .map(|phase| phase["name"].as_str().expect("a phase name").to_owned())
        .collect()
}

#[test]
#[allow(clippy::too_many_lines)]
fn local_report_covers_phases() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let out = directory.path().join("local.json");

    let output = run(&[
        "--local",
        "--iterations",
        "3",
        "--warmup",
        "1",
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(0), "the run succeeds");
    assert!(output.stdout.is_empty(), "--out keeps stdout empty");

    let text = fs::read_to_string(&out).expect("the report is written");
    let report: Value = serde_json::from_str(&text).expect("the report parses");
    assert_eq!(report["schema"].as_u64(), Some(1));
    assert_eq!(report["mode"], "local");
    assert_eq!(report["iterations"].as_u64(), Some(3));
    assert_eq!(report["warmup"].as_u64(), Some(1));
    assert_eq!(report["scan_rows"].as_u64(), Some(1_000_000));
    assert_eq!(report["environments"].as_u64(), Some(4));
    assert_eq!(report["mock_mode"], "none");
    assert_eq!(report["cargo_profile"], "debug");
    assert_eq!(report["machine_tag"]["os"], "windows");
    assert!(report["machine_tag"]["logical_cores"].as_u64().unwrap_or(0) >= 1);
    assert!(report["machine_tag"]["ram_bytes"].as_u64().unwrap_or(0) > 0);
    assert_eq!(report["machine_tag"]["iterations"].as_u64(), Some(3));
    assert_eq!(report["machine_tag"]["warmup"].as_u64(), Some(1));
    assert_eq!(report["machine_tag"]["scan_rows"].as_u64(), Some(1_000_000));
    assert_eq!(report["machine_tag"]["environments"].as_u64(), Some(4));
    assert_eq!(report["machine_tag"]["mock_mode"], "none");
    assert!(
        report["machine_tag"]["commit"]
            .as_str()
            .is_some_and(|commit| !commit.is_empty())
    );
    for key in ["dll_sha256", "jar_sha256"] {
        assert!(
            report["machine_tag"].get(key).is_none(),
            "local tag has {key}"
        );
    }

    assert_eq!(phase_names(&report), PHASES, "phase order");
    for phase in report["phases"].as_array().expect("a phase array") {
        assert_eq!(phase["samples"].as_u64(), Some(3));
        for metric in ["p50_ns", "p95_ns", "p99_ns", "throughput_per_sec"] {
            let value = phase[metric].as_f64().expect("a numeric metric");
            assert!(value.is_finite() && value >= 0.0, "{metric} = {value}");
        }
    }

    // A matching tag with a loose baseline does not regress even when enforced.
    // The comparison runs use one iteration and no warm-up, so the baseline
    // tag matches those runs.
    let mut matching = report.clone();
    matching["tolerance_percent"] = Value::from(50.0);
    matching["machine_tag"]["iterations"] = Value::from(1);
    matching["machine_tag"]["warmup"] = Value::from(0);
    for phase in matching["phases"]
        .as_array_mut()
        .expect("a phase array")
        .iter_mut()
    {
        phase["p95_ns"] = Value::from(1.0e12);
    }
    let matching_path = directory.path().join("matching.json");
    write_baseline(&matching_path, &matching);
    let matching_out = directory.path().join("matching-run.json");
    let output = run(&[
        "--local",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--out",
        matching_out.to_str().expect("a UTF-8 path"),
        "--compare",
        matching_path.to_str().expect("a UTF-8 path"),
        "--enforce",
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "a matching tag does not gate"
    );

    // A negative tolerance with a baseline at the gate floor regresses every
    // phase: the baseline is gated and any delta exceeds the tolerance, even
    // on a runner whose measured p95s are all below the floor.
    let mut regression = report;
    regression["tolerance_percent"] = Value::from(-1000.0);
    regression["machine_tag"]["iterations"] = Value::from(1);
    regression["machine_tag"]["warmup"] = Value::from(0);
    for phase in regression["phases"]
        .as_array_mut()
        .expect("a phase array")
        .iter_mut()
    {
        phase["p95_ns"] = Value::from(GATE_FLOOR_NS);
    }
    let regression_path = directory.path().join("regression.json");
    write_baseline(&regression_path, &regression);
    let regression_out = directory.path().join("regression-run.json");
    let output = run(&[
        "--local",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--out",
        regression_out.to_str().expect("a UTF-8 path"),
        "--compare",
        regression_path.to_str().expect("a UTF-8 path"),
        "--enforce",
    ]);
    assert_eq!(
        output.status.code(),
        Some(3),
        "an enforced regression exits 3"
    );

    // One changed machine-tag field is a reported mismatch, never a gate.
    let mut mismatch = matching.clone();
    mismatch["machine_tag"]["rustc"] = Value::from("rustc other");
    let mismatch_path = directory.path().join("mismatch.json");
    write_baseline(&mismatch_path, &mismatch);
    let mismatch_out = directory.path().join("mismatch-run.json");
    let output = run(&[
        "--local",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--out",
        mismatch_out.to_str().expect("a UTF-8 path"),
        "--compare",
        mismatch_path.to_str().expect("a UTF-8 path"),
        "--enforce",
    ]);
    assert_eq!(output.status.code(), Some(0), "a mismatch never gates");

    let text = fs::read_to_string(&mismatch_out).expect("the mismatch report is written");
    let mismatch_report: Value = serde_json::from_str(&text).expect("the report parses");
    assert_eq!(mismatch_report["comparison"]["matched"], false);
    assert_eq!(
        mismatch_report["comparison"]["phases"]
            .as_array()
            .expect("a phase array")
            .len(),
        0
    );
}

#[test]
fn local_retry_reruns_only_the_regressed_phase() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let (baseline, _) = run_local_baseline(directory.path(), "baseline.json");

    // A zero tolerance makes any positive delta regress; only `local.info` is
    // at the gate floor, so only it regresses.
    let mut regressing = baseline;
    regressing["tolerance_percent"] = Value::from(0.0);
    for phase in regressing["phases"]
        .as_array_mut()
        .expect("a phase array")
        .iter_mut()
    {
        phase["p95_ns"] = if phase["name"] == "local.info" {
            Value::from(GATE_FLOOR_NS)
        } else {
            Value::from(1.0e12)
        };
    }
    let regressing_path = directory.path().join("regressing.json");
    write_baseline(&regressing_path, &regressing);
    let out = directory.path().join("retry.json");
    let output = run(&[
        "--local",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--out",
        out.to_str().expect("a UTF-8 path"),
        "--compare",
        regressing_path.to_str().expect("a UTF-8 path"),
        "--enforce",
    ]);
    assert_eq!(
        output.status.code(),
        Some(3),
        "the regression still gates after the retries: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = read_report(&out);
    assert_eq!(report["retry"]["attempts"].as_u64(), Some(3));
    assert_eq!(report["retry"]["phases"], serde_json::json!(["local.info"]));
    let regressed: Vec<&str> = report["comparison"]["phases"]
        .as_array()
        .expect("a phase array")
        .iter()
        .filter(|phase| phase["regressed"].as_bool() == Some(true))
        .map(|phase| phase["name"].as_str().expect("a phase name"))
        .collect();
    assert_eq!(regressed, ["local.info"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("retried 1 phase(s) in 3 attempt(s): local.info"),
        "stderr {stderr:?}"
    );
}

#[test]
fn local_fixture_sanity() {
    let fixture = Fixture::new();

    // Row 0: the normal value of the character family.
    let statement = fixture.new_statement();
    assert_eq!(fetch(statement), SQL_SUCCESS);
    let mut buffer = [0u8; 64];
    let mut indicator: SQLLEN = 0;
    let code = get_data(
        statement,
        1,
        SQL_C_CHAR,
        buffer.as_mut_ptr().cast(),
        64,
        &mut indicator,
    );
    assert_eq!(code, SQL_SUCCESS);
    assert_eq!(ascii(&buffer, indicator), "Alice");

    // Row 1: NULL integer reports SQL_NULL_DATA.
    assert_eq!(fetch(statement), SQL_SUCCESS);
    let mut integer: i32 = 0;
    let mut indicator: SQLLEN = 0;
    let code = get_data(
        statement,
        6,
        SQL_C_SLONG,
        (&mut integer as *mut i32).cast(),
        4,
        &mut indicator,
    );
    assert_eq!(code, SQL_SUCCESS);
    assert_eq!(indicator, odbc::SQL_NULL_DATA);

    // Row 2: the empty string reports a zero indicator.
    assert_eq!(fetch(statement), SQL_SUCCESS);
    let mut indicator: SQLLEN = 0;
    let code = get_data(
        statement,
        1,
        SQL_C_CHAR,
        buffer.as_mut_ptr().cast(),
        64,
        &mut indicator,
    );
    assert_eq!(code, SQL_SUCCESS);
    assert_eq!(indicator, 0);

    // Row 3: the long cell takes 43 part-reads of seven bytes and reassembles.
    assert_eq!(fetch(statement), SQL_SUCCESS);
    let mut part = [0u8; 8];
    let mut reassembled = Vec::new();
    let mut calls = 0usize;
    let mut indicator: SQLLEN = 0;
    loop {
        let code = get_data(
            statement,
            1,
            SQL_C_CHAR,
            part.as_mut_ptr().cast(),
            8,
            &mut indicator,
        );
        calls += 1;
        let copied = (indicator.max(0) as usize).min(7);
        reassembled.extend_from_slice(&part[..copied]);
        if code == SQL_SUCCESS {
            break;
        }
        assert_eq!(code, SQL_SUCCESS_WITH_INFO, "part read {calls}");
        assert!(calls < 100, "the part read terminates");
    }
    assert_eq!(calls, 43);
    assert_eq!(reassembled.len(), 300);
    assert!(reassembled.iter().all(|byte| *byte == b'x'));

    // The type catalog installs seven rows.
    let catalog = fixture.new_statement();
    fixture.clear_cursor(catalog);
    assert_eq!(type_info(catalog), SQL_SUCCESS);
    for row in 0..7 {
        assert_eq!(fetch(catalog), SQL_SUCCESS, "catalog row {row}");
    }

    fixture.release_statement(catalog);
    fixture.release_statement(statement);
}

#[test]
fn report_carries_workload_and_identity_keys() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let out = directory.path().join("keys.json");
    let output = run(&[
        "--local",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "the local run succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty(), "--out keeps stdout empty");
    let report = read_report(&out);
    assert_eq!(report["iterations"].as_u64(), Some(1));
    assert_eq!(report["warmup"].as_u64(), Some(0));
    assert_eq!(report["scan_rows"].as_u64(), Some(1_000_000));
    assert_eq!(report["environments"].as_u64(), Some(4));
    assert_eq!(report["mock_mode"], "none");
    let tag = &report["machine_tag"];
    let commit = tag["commit"].as_str().expect("the tag carries a commit");
    assert!(!commit.is_empty());
    for (key, expected) in [
        ("iterations", 1u64),
        ("warmup", 0),
        ("scan_rows", 1_000_000),
        ("environments", 4),
    ] {
        assert_eq!(tag[key].as_u64(), Some(expected), "tag {key}");
        assert_eq!(tag[key], report[key], "tag {key} matches the report");
    }
    assert_eq!(tag["mock_mode"], "none");
    assert_eq!(tag["mock_mode"], report["mock_mode"]);
    assert!(tag.get("dll_sha256").is_none());
    assert!(tag.get("jar_sha256").is_none());
}

#[test]
fn identity_keys_mismatch_is_not_a_tag_mismatch() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let (mut baseline, _) = run_local_baseline(directory.path(), "baseline.json");
    baseline["tolerance_percent"] = Value::from(50.0);
    for phase in baseline["phases"]
        .as_array_mut()
        .expect("a phase array")
        .iter_mut()
    {
        phase["p95_ns"] = Value::from(1.0e12);
    }
    baseline["machine_tag"]["commit"] = Value::from("fedcba9876543210fedcba9876543210fedcba98");
    baseline["machine_tag"]["cpu"] = Value::from("a different cpu");
    baseline["machine_tag"]["dll_sha256"] = Value::from("ab".repeat(32));
    baseline["machine_tag"]["jar_sha256"] = Value::from("cd".repeat(32));
    let baseline_path = directory.path().join("identity-mismatch.json");
    write_baseline(&baseline_path, &baseline);
    let out = directory.path().join("mismatch-run.json");
    let output = run(&[
        "--local",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--compare",
        baseline_path.to_str().expect("a UTF-8 path"),
        "--enforce",
        "--require-match",
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "an identity-key difference does not gate: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty(), "--out keeps stdout empty");
    let report = read_report(&out);
    assert_eq!(
        report["comparison"]["matched"], true,
        "commit, cpu, dll_sha256, and jar_sha256 are ignored in every comparison"
    );
    assert_eq!(
        report["comparison"]["phases"]
            .as_array()
            .expect("a phase array")
            .len(),
        PHASES.len()
    );

    // A real non-identity tag mismatch still exits 4 under --require-match.
    let mut real_mismatch = baseline;
    real_mismatch["machine_tag"]["rustc"] = Value::from("rustc other");
    let real_path = directory.path().join("real-mismatch.json");
    write_baseline(&real_path, &real_mismatch);
    let real_out = directory.path().join("real-mismatch-run.json");
    let output = run(&[
        "--local",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--compare",
        real_path.to_str().expect("a UTF-8 path"),
        "--enforce",
        "--require-match",
        "--out",
        real_out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(4),
        "a real tag mismatch exits 4 under --require-match: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn missing_phase_exits_1() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let (baseline, _) = run_local_baseline(directory.path(), "baseline.json");

    // A current phase absent from the baseline is a runtime error naming the
    // phase and the baseline side, with no report written.
    let mut removed = baseline.clone();
    let phases = removed["phases"].as_array_mut().expect("a phase array");
    let removed_name = phases.last().expect("a phase")["name"]
        .as_str()
        .expect("a phase name")
        .to_owned();
    phases.pop();
    let removed_path = directory.path().join("removed.json");
    write_baseline(&removed_path, &removed);
    let out = directory.path().join("removed-run.json");
    let output = run(&[
        "--local",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--compare",
        removed_path.to_str().expect("a UTF-8 path"),
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "stdout is empty");
    assert!(!out.exists(), "no report is written");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(&removed_name), "stderr {stderr:?}");
    assert!(stderr.contains("baseline"), "stderr {stderr:?}");

    // A baseline phase absent from the run names the phase and the run side.
    let mut extra = baseline;
    extra["phases"]
        .as_array_mut()
        .expect("a phase array")
        .push(serde_json::json!({
            "name": "local.fake.phase",
            "samples": 1,
            "p50_ns": 100000.0,
            "p95_ns": 100000.0,
            "p99_ns": 100000.0,
            "throughput_per_sec": 1.0
        }));
    let extra_path = directory.path().join("extra.json");
    write_baseline(&extra_path, &extra);
    let out = directory.path().join("extra-run.json");
    let output = run(&[
        "--local",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--compare",
        extra_path.to_str().expect("a UTF-8 path"),
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "stdout is empty");
    assert!(!out.exists(), "no report is written");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("local.fake.phase"), "stderr {stderr:?}");
    assert!(stderr.contains("run"), "stderr {stderr:?}");
}

#[test]
fn out_written_once_with_warmup() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let out = directory.path().join("once.json");
    let output = run_with_env(
        &[
            "--local",
            "--iterations",
            "1",
            "--warmup",
            "0",
            "--out",
            out.to_str().expect("a UTF-8 path"),
        ],
        &[("FLEX_ODBC_PERF_NO_WARMUP", None)],
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "the run succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty(), "--out keeps stdout empty");
    let entries: Vec<String> = fs::read_dir(directory.path())
        .expect("the temp directory lists")
        .map(|entry| {
            entry
                .expect("a directory entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(entries, ["once.json"], "exactly one report file is written");
    let report = read_report(&out);
    assert_eq!(report["mode"], "local");
    assert_eq!(report["iterations"].as_u64(), Some(1));
}
