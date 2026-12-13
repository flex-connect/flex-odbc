//! End-to-end acceptance for the `--target mock` benchmark.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::ptr;

use serde_json::Value;

use flex_odbc::ipc::trust_roots::TrustRootsGuard;
use flex_odbc::odbc::convert::types::{
    SQL_C_BIT, SQL_C_CHAR, SQL_C_DOUBLE, SQL_C_SLONG, SQL_C_TYPE_TIMESTAMP, SQL_C_WCHAR,
};
use flex_odbc::odbc::{
    SQL_ATTR_ODBC_VERSION, SQL_DRIVER_NOPROMPT, SQL_HANDLE_DBC, SQL_HANDLE_ENV, SQL_HANDLE_STMT,
    SQL_NTS, SQL_OV_ODBC3, SQL_SUCCESS, SQLHANDLE, SQLLEN, SQLPOINTER, SQLRETURN,
};
use flex_odbc_perf::TimestampStruct;
use flex_odbc_perf::mock::client::{Dll, Linked, Transport};
use flex_odbc_perf::mock::result::QUERY_SCAN;
use flex_odbc_test_support::{DllTrustRootsGuard, DriverConfigFixture, GrpcCommandServer};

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

/// One fetched row's eight C-target buffers and their indicators.
#[derive(Debug, PartialEq)]
struct FetchedRow {
    cells: Vec<Vec<u8>>,
    indicators: Vec<isize>,
}

fn check(code: SQLRETURN, what: &str) {
    assert_eq!(code, SQL_SUCCESS, "{what} did not return SQL_SUCCESS");
}

/// Read the eight all-family columns of the positioned row with the getdata C
/// targets the workload uses.
fn read_row(transport: &dyn Transport, stmt: SQLHANDLE) -> FetchedRow {
    let mut varchar = [0u8; 64];
    let mut wvarchar = [0u8; 64];
    let mut bit = [0u8; 1];
    let mut decimal = [0u8; 8];
    let mut integer = [0u8; 4];
    let mut double = [0u8; 8];
    let mut timestamp = TimestampStruct::default();
    let mut binary = [0u8; 16];
    let mut indicators = [0 as SQLLEN; 8];

    check(
        transport.get_data(
            stmt,
            1,
            SQL_C_CHAR,
            varchar.as_mut_ptr().cast(),
            varchar.len() as SQLLEN,
            &mut indicators[0],
        ),
        "SQLGetData(varchar_col)",
    );
    check(
        transport.get_data(
            stmt,
            2,
            SQL_C_WCHAR,
            wvarchar.as_mut_ptr().cast(),
            wvarchar.len() as SQLLEN,
            &mut indicators[1],
        ),
        "SQLGetData(wvarchar_col)",
    );
    check(
        transport.get_data(
            stmt,
            3,
            SQL_C_BIT,
            bit.as_mut_ptr().cast(),
            1,
            &mut indicators[2],
        ),
        "SQLGetData(bit_col)",
    );
    check(
        transport.get_data(
            stmt,
            4,
            SQL_C_DOUBLE,
            decimal.as_mut_ptr().cast(),
            8,
            &mut indicators[3],
        ),
        "SQLGetData(decimal_col)",
    );
    check(
        transport.get_data(
            stmt,
            5,
            SQL_C_SLONG,
            integer.as_mut_ptr().cast(),
            4,
            &mut indicators[4],
        ),
        "SQLGetData(integer_col)",
    );
    check(
        transport.get_data(
            stmt,
            6,
            SQL_C_DOUBLE,
            double.as_mut_ptr().cast(),
            8,
            &mut indicators[5],
        ),
        "SQLGetData(double_col)",
    );
    check(
        transport.get_data(
            stmt,
            7,
            SQL_C_TYPE_TIMESTAMP,
            ptr::addr_of_mut!(timestamp).cast(),
            16,
            &mut indicators[6],
        ),
        "SQLGetData(timestamp_col)",
    );
    check(
        transport.get_data(
            stmt,
            8,
            SQL_C_CHAR,
            binary.as_mut_ptr().cast(),
            binary.len() as SQLLEN,
            &mut indicators[7],
        ),
        "SQLGetData(binary_col)",
    );

    let mut timestamp_cell = Vec::with_capacity(16);
    timestamp_cell.extend_from_slice(&timestamp.year.to_le_bytes());
    timestamp_cell.extend_from_slice(&timestamp.month.to_le_bytes());
    timestamp_cell.extend_from_slice(&timestamp.day.to_le_bytes());
    timestamp_cell.extend_from_slice(&timestamp.hour.to_le_bytes());
    timestamp_cell.extend_from_slice(&timestamp.minute.to_le_bytes());
    timestamp_cell.extend_from_slice(&timestamp.second.to_le_bytes());
    timestamp_cell.extend_from_slice(&timestamp.fraction.to_le_bytes());

    FetchedRow {
        cells: vec![
            varchar.to_vec(),
            wvarchar.to_vec(),
            bit.to_vec(),
            decimal.to_vec(),
            integer.to_vec(),
            double.to_vec(),
            timestamp_cell,
            binary.to_vec(),
        ],
        indicators: indicators.to_vec(),
    }
}

/// Execute `select n from perf_scan` and fetch the deterministic 1..=250 page
/// set through `transport`.
fn fetch_scan_rows(transport: &dyn Transport) -> Vec<FetchedRow> {
    let mut env: SQLHANDLE = ptr::null_mut();
    check(
        transport.alloc_handle(SQL_HANDLE_ENV, ptr::null_mut(), &mut env),
        "SQLAllocHandle(ENV)",
    );
    check(
        transport.set_env_attr(
            env,
            SQL_ATTR_ODBC_VERSION,
            (SQL_OV_ODBC3 as usize) as SQLPOINTER,
            0,
        ),
        "SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION)",
    );
    let mut dbc: SQLHANDLE = ptr::null_mut();
    check(
        transport.alloc_handle(SQL_HANDLE_DBC, env, &mut dbc),
        "SQLAllocHandle(DBC)",
    );
    let mut dsn = b"DSN=mock;\0".to_vec();
    check(
        transport.driver_connect(dbc, dsn.as_mut_ptr(), SQL_NTS, SQL_DRIVER_NOPROMPT),
        "SQLDriverConnect",
    );
    let mut stmt: SQLHANDLE = ptr::null_mut();
    check(
        transport.alloc_handle(SQL_HANDLE_STMT, dbc, &mut stmt),
        "SQLAllocHandle(STMT)",
    );
    let mut query = format!("{QUERY_SCAN}\0").into_bytes();
    check(
        transport.exec_direct(stmt, query.as_mut_ptr(), i32::from(SQL_NTS)),
        "SQLExecDirect",
    );

    let rows = (1..=250)
        .map(|_| {
            check(transport.fetch(stmt), "SQLFetch");
            read_row(transport, stmt)
        })
        .collect();

    check(transport.disconnect(dbc), "SQLDisconnect");
    check(
        transport.free_handle(SQL_HANDLE_STMT, stmt),
        "SQLFreeHandle(STMT)",
    );
    check(
        transport.free_handle(SQL_HANDLE_DBC, dbc),
        "SQLFreeHandle(DBC)",
    );
    check(
        transport.free_handle(SQL_HANDLE_ENV, env),
        "SQLFreeHandle(ENV)",
    );
    rows
}

/// Anchor the parity rows to the deterministic table for rows 1 and 250.
fn assert_deterministic_anchor(rows: &[FetchedRow]) {
    assert_eq!(rows.len(), 250);
    assert_eq!(&rows[0].cells[0][..6], b"row-1\0");
    let integer: [u8; 4] = rows[0].cells[4]
        .as_slice()
        .try_into()
        .expect("a 4-byte integer");
    assert_eq!(i32::from_le_bytes(integer), 1);
    assert_eq!(&rows[249].cells[0][..8], b"row-250\0");
    let integer: [u8; 4] = rows[249].cells[4]
        .as_slice()
        .try_into()
        .expect("a 4-byte integer");
    assert_eq!(i32::from_le_bytes(integer), 250);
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
    let dll = PathBuf::from(dll);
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

    // Drive both transports in-process against one sidecar and compare the
    // deterministic rows themselves, not just the phase report.
    let exe = env!("CARGO_BIN_EXE_flex-odbc-perf");
    let server =
        GrpcCommandServer::start(&format!("\"{exe}\" --serve")).expect("start the perf sidecar");
    let certificate = fs::read(server.ca_path()).expect("read the fixture certificate");
    let fixture = DriverConfigFixture::new();
    fixture.set("ProtocolType", "protobuf");
    fixture.set("TransportEndpoint", &server.endpoint());
    fixture.set("TransportTlsServerName", "localhost");
    fixture.set(
        "TransportTokenFile",
        &server.token_path().display().to_string(),
    );

    let library_rows = {
        let _trust = TrustRootsGuard::install(&certificate).expect("install linked trust roots");
        fetch_scan_rows(&Linked)
    };
    let dll_rows = {
        let _trust =
            DllTrustRootsGuard::install_for(&dll, &certificate).expect("install DLL trust roots");
        let transport = Dll::load(&dll).expect("load the driver DLL");
        fetch_scan_rows(&transport)
    };
    assert_deterministic_anchor(&library_rows);
    assert_deterministic_anchor(&dll_rows);
    assert_eq!(
        library_rows, dll_rows,
        "the two transports return identical deterministic rows"
    );

    drop(fixture);
    drop(server);
}
