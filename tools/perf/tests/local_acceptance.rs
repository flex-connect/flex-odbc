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
    Command::new(env!("CARGO_BIN_EXE_flex-odbc-perf"))
        .args(args)
        .output()
        .expect("the benchmark binary runs")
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

fn phase_names(value: &Value) -> Vec<String> {
    value["phases"]
        .as_array()
        .expect("a phase array")
        .iter()
        .map(|phase| phase["name"].as_str().expect("a phase name").to_owned())
        .collect()
}

#[test]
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
    assert_eq!(report["cargo_profile"], "debug");
    assert_eq!(report["machine_tag"]["os"], "windows");
    assert!(report["machine_tag"]["logical_cores"].as_u64().unwrap_or(0) >= 1);
    assert!(report["machine_tag"]["ram_bytes"].as_u64().unwrap_or(0) > 0);

    assert_eq!(phase_names(&report), PHASES, "phase order");
    for phase in report["phases"].as_array().expect("a phase array") {
        assert_eq!(phase["samples"].as_u64(), Some(3));
        for metric in ["p50_ns", "p95_ns", "p99_ns", "throughput_per_sec"] {
            let value = phase[metric].as_f64().expect("a numeric metric");
            assert!(value.is_finite() && value >= 0.0, "{metric} = {value}");
        }
    }

    // A matching tag with a loose baseline does not regress even when enforced.
    let mut matching = report.clone();
    matching["tolerance_percent"] = Value::from(50.0);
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
        "3",
        "--warmup",
        "1",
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
        "3",
        "--warmup",
        "1",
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
    mismatch["machine_tag"]["cpu"] = Value::from("a different cpu");
    let mismatch_path = directory.path().join("mismatch.json");
    write_baseline(&mismatch_path, &mismatch);
    let mismatch_out = directory.path().join("mismatch-run.json");
    let output = run(&[
        "--local",
        "--iterations",
        "3",
        "--warmup",
        "1",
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
