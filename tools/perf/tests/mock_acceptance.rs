//! End-to-end acceptance for the `--target mock` benchmark.

#![allow(clippy::expect_used, clippy::panic)]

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
    SQL_NTS, SQL_NULL_DATA, SQL_OV_ODBC3, SQL_SUCCESS, SQLHANDLE, SQLLEN, SQLPOINTER, SQLRETURN,
    SQLSMALLINT,
};
use flex_odbc_perf::TimestampStruct;
use flex_odbc_perf::mock::client::{Dll, Linked, Transport};
use flex_odbc_perf::mock::result::{QUERY_CONVERT, QUERY_SCAN};
use flex_odbc_test_support::{DllTrustRootsGuard, DriverConfigFixture, GrpcCommandServer};

const PHASES: [&str; 28] = [
    "mock.env.handshake",
    "mock.connect",
    "mock.prepare",
    "mock.execute",
    "mock.execute.param",
    "mock.fetch.page",
    "mock.getdata.small",
    "mock.getdata.small.steady",
    "mock.bindcol.small",
    "mock.bindcol.small.steady",
    "mock.catalog.tables",
    "mock.catalog.tables1000",
    "mock.info.dbms",
    "mock.wide.exec_direct",
    "mock.wide.info",
    "mock.columns200.fetch",
    "mock.env.parallel",
    "mock.calibrate.cpu",
    "mock.convert.query",
    "mock.convert.page",
    "mock.scan.getdata.call",
    "mock.scan.getdata.page100",
    "mock.scan.bindcol.call",
    "mock.scan.bindcol.page100",
    "mock.block.fetch",
    "mock.block.fetch_scroll",
    "mock.lob.getdata.page",
    "mock.lob.getdata.call",
];

// Every mock test passes `--skip-lob` unless it asserts the LOB phases; only
// `convert_phase_sample_counts` keeps them, so the 120 MB LOB workload runs
// once in the suite instead of once per test.
fn run(args: &[&str]) -> Output {
    run_with_env(args, &[])
}

fn run_with_env(args: &[&str], env: &[(&str, Option<&str>)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_flex-odbc-perf"));
    command
        .args(args)
        .env_remove("MOCK_SIDECAR_MODE")
        .env("FLEX_ODBC_PERF_NO_WARMUP", "1")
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
        "--skip-lob",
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

fn run_out(directory: &Path, name: &str, args: &[&str]) -> Value {
    let out = directory.join(name);
    let mut full = args.to_vec();
    full.extend(["--out", out.to_str().expect("a UTF-8 path")]);
    let output = run(&full);
    assert_eq!(
        output.status.code(),
        Some(0),
        "the mock run succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );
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

    check(
        transport.free_handle(SQL_HANDLE_STMT, stmt),
        "SQLFreeHandle(STMT)",
    );
    check(transport.disconnect(dbc), "SQLDisconnect");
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

const NULL_SENTINEL: u8 = 0xA5;

/// One convert row's sixteen C-target buffers and their indicators.
#[derive(Debug, PartialEq)]
struct ConvertRow {
    buffers: Vec<Vec<u8>>,
    indicators: Vec<isize>,
}

/// The sixteen PRF015 buffers from the spec's buffer table.
struct ConvertBuffers {
    order_id: [u8; 8],
    invoice_id: [u8; 24],
    quantity: [u8; 16],
    warehouse_code: [u8; 8],
    unit_price: [u8; 32],
    revenue: [u8; 8],
    promo_id: [u8; 4],
    order_ts: [u8; 32],
    ship_date: [u8; 16],
    delivery_time: [u8; 16],
    status: [u8; 4],
    country: [u8; 16],
    category: [u8; 32],
    notes: [u8; 64],
    payload: [u8; 32],
    tax: [u8; 32],
    indicators: [SQLLEN; 16],
}

impl ConvertBuffers {
    fn new() -> Self {
        Self {
            order_id: [0; 8],
            invoice_id: [0; 24],
            quantity: [0; 16],
            warehouse_code: [0; 8],
            unit_price: [0; 32],
            revenue: [0; 8],
            // Pre-filled so the untouched NULL cell proves itself.
            promo_id: [NULL_SENTINEL; 4],
            order_ts: [0; 32],
            ship_date: [0; 16],
            delivery_time: [0; 16],
            status: [0; 4],
            country: [0; 16],
            category: [0; 32],
            notes: [0; 64],
            payload: [0; 32],
            tax: [0; 32],
            indicators: [0; 16],
        }
    }

    fn targets(&mut self) -> [(u16, SQLSMALLINT, SQLPOINTER, SQLLEN); 16] {
        [
            (1, SQL_C_DOUBLE, self.order_id.as_mut_ptr().cast(), 8),
            (2, SQL_C_CHAR, self.invoice_id.as_mut_ptr().cast(), 24),
            (3, SQL_C_CHAR, self.quantity.as_mut_ptr().cast(), 16),
            (4, SQL_C_DOUBLE, self.warehouse_code.as_mut_ptr().cast(), 8),
            (5, SQL_C_CHAR, self.unit_price.as_mut_ptr().cast(), 32),
            (6, SQL_C_DOUBLE, self.revenue.as_mut_ptr().cast(), 8),
            (7, SQL_C_SLONG, self.promo_id.as_mut_ptr().cast(), 4),
            (8, SQL_C_CHAR, self.order_ts.as_mut_ptr().cast(), 32),
            (9, SQL_C_CHAR, self.ship_date.as_mut_ptr().cast(), 16),
            (10, SQL_C_CHAR, self.delivery_time.as_mut_ptr().cast(), 16),
            (11, SQL_C_SLONG, self.status.as_mut_ptr().cast(), 4),
            (12, SQL_C_WCHAR, self.country.as_mut_ptr().cast(), 16),
            (13, SQL_C_CHAR, self.category.as_mut_ptr().cast(), 32),
            (14, SQL_C_CHAR, self.notes.as_mut_ptr().cast(), 64),
            (15, SQL_C_CHAR, self.payload.as_mut_ptr().cast(), 32),
            (16, SQL_C_CHAR, self.tax.as_mut_ptr().cast(), 32),
        ]
    }

    fn read(&mut self, transport: &dyn Transport, stmt: SQLHANDLE) {
        let targets = self.targets();
        for (index, (column, target, pointer, length)) in targets.into_iter().enumerate() {
            check(
                transport.get_data(
                    stmt,
                    column,
                    target,
                    pointer,
                    length,
                    &mut self.indicators[index],
                ),
                "SQLGetData (perf_convert)",
            );
        }
    }

    fn bind(&mut self, transport: &dyn Transport, stmt: SQLHANDLE) {
        let targets = self.targets();
        for (index, (column, target, pointer, length)) in targets.into_iter().enumerate() {
            check(
                transport.bind_col(
                    stmt,
                    column,
                    target,
                    pointer,
                    length,
                    &mut self.indicators[index],
                ),
                "SQLBindCol (perf_convert)",
            );
        }
    }

    fn snapshot(&self) -> ConvertRow {
        ConvertRow {
            buffers: vec![
                self.order_id.to_vec(),
                self.invoice_id.to_vec(),
                self.quantity.to_vec(),
                self.warehouse_code.to_vec(),
                self.unit_price.to_vec(),
                self.revenue.to_vec(),
                self.promo_id.to_vec(),
                self.order_ts.to_vec(),
                self.ship_date.to_vec(),
                self.delivery_time.to_vec(),
                self.status.to_vec(),
                self.country.to_vec(),
                self.category.to_vec(),
                self.notes.to_vec(),
                self.payload.to_vec(),
                self.tax.to_vec(),
            ],
            indicators: self.indicators.to_vec(),
        }
    }
}

fn assert_convert_cell(row: &ConvertRow, column: usize, expected: &[u8], indicator: isize) {
    assert_eq!(row.indicators[column], indicator, "column {}", column + 1);
    assert_eq!(
        &row.buffers[column][..expected.len()],
        expected,
        "column {} bytes",
        column + 1
    );
}

fn assert_null_cell(row: &ConvertRow, column: usize) {
    assert_eq!(
        row.indicators[column],
        SQL_NULL_DATA,
        "column {} is SQL_NULL_DATA",
        column + 1
    );
    assert_eq!(
        row.buffers[column],
        vec![NULL_SENTINEL; 4],
        "column {} buffer is untouched",
        column + 1
    );
}

fn assert_convert_row_one(row: &ConvertRow) {
    assert_convert_cell(row, 0, &1_000_010.0f64.to_le_bytes(), 8);
    assert_convert_cell(row, 1, b"8020", 4);
    assert_convert_cell(row, 2, b"20", 2);
    assert_convert_cell(row, 3, &0.0f64.to_le_bytes(), 8);
    assert_convert_cell(row, 4, b"12.87", 5);
    assert_convert_cell(row, 5, &(2_500_118.0f64 / 100.0).to_le_bytes(), 8);
    assert_null_cell(row, 6);
    assert_convert_cell(row, 7, b"2024-01-01 08:31:00", 19);
    assert_convert_cell(row, 8, b"2024-01-02", 10);
    assert_convert_cell(row, 9, b"06:00:01", 8);
    assert_convert_cell(row, 10, &10i32.to_le_bytes(), 4);
    assert_convert_cell(row, 11, &[0x55, 0x00, 0x53, 0x00], 4);
    assert_convert_cell(row, 12, b"hardware", 8);
    assert_convert_cell(row, 13, b"note 1", 6);
    assert_convert_cell(row, 14, b"0000000000000001", 16);
    assert_convert_cell(row, 15, b"0.13", 4);
}

fn assert_convert_row_five_hundred(row: &ConvertRow) {
    assert_convert_cell(row, 0, &500_001_507.0f64.to_le_bytes(), 8);
    assert_convert_cell(row, 1, b"3959601", 7);
    assert_convert_cell(row, 2, b"8503", 4);
    assert_convert_cell(row, 3, &3.0f64.to_le_bytes(), 8);
    assert_convert_cell(row, 4, b"197.50", 6);
    assert_convert_cell(row, 5, &(1_250_009_599.0f64 / 100.0).to_le_bytes(), 8);
    assert_null_cell(row, 6);
    assert_convert_cell(row, 7, b"2025-05-14 16:50:00", 19);
    assert_convert_cell(row, 8, b"2025-05-15", 10);
    assert_convert_cell(row, 9, b"06:08:20", 8);
    assert_convert_cell(row, 10, &40i32.to_le_bytes(), 4);
    assert_convert_cell(row, 11, &[0x46, 0x00, 0x52, 0x00], 4);
    assert_convert_cell(row, 12, b"software", 8);
    assert_convert_cell(row, 13, b"note 500", 8);
    assert_convert_cell(row, 14, b"00000000000001F4", 16);
    assert_convert_cell(row, 15, b"65.00", 5);
}

fn open_connection(transport: &dyn Transport) -> (SQLHANDLE, SQLHANDLE) {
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
    (env, dbc)
}

fn alloc_statement(transport: &dyn Transport, dbc: SQLHANDLE) -> SQLHANDLE {
    let mut stmt: SQLHANDLE = ptr::null_mut();
    check(
        transport.alloc_handle(SQL_HANDLE_STMT, dbc, &mut stmt),
        "SQLAllocHandle(STMT)",
    );
    stmt
}

#[test]
fn convert_phase_sample_counts() {
    // This is the only mock acceptance test that runs the LOB phases (600 rows
    // x 200,000 bytes = 120 MB per run), so it deliberately omits `--skip-lob`
    // to keep the two `mock.lob.*` phase names and sample counts covered.
    // Every other mock test passes `--skip-lob` because it does not assert LOB.
    let directory = tempfile::tempdir().expect("a temp directory");
    let out = directory.path().join("convert.json");
    let output = run(&[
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
    assert_eq!(phase_names(&report), PHASES, "28 phases in order");
    for name in ["mock.convert.query", "mock.convert.page"] {
        let entry = phase(&report, name);
        assert_eq!(entry["samples"].as_u64(), Some(1), "{name}");
        assert_metrics(entry);
    }
    for (name, expected) in [
        ("mock.scan.getdata.call", 2000u64),
        ("mock.scan.getdata.page100", 3),
        ("mock.scan.bindcol.call", 250),
        ("mock.scan.bindcol.page100", 3),
        ("mock.lob.getdata.page", 30),
        ("mock.lob.getdata.call", 2400),
    ] {
        assert_eq!(
            phase(&report, name)["samples"].as_u64(),
            Some(expected),
            "{name}"
        );
    }
}

#[test]
fn convert_rows_and_bindcol_parity() {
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

    let _trust = TrustRootsGuard::install(&certificate).expect("install linked trust roots");
    let transport = Linked;
    let (env, dbc) = open_connection(&transport);
    let mut query = format!("{QUERY_CONVERT}\0").into_bytes();

    // The getdata path: fetch all 500 rows and read all 16 columns each row.
    let getdata_stmt = alloc_statement(&transport, dbc);
    check(
        transport.exec_direct(getdata_stmt, query.as_mut_ptr(), i32::from(SQL_NTS)),
        "SQLExecDirect(perf_convert)",
    );
    let mut getdata_buffers = ConvertBuffers::new();
    let mut getdata_rows = Vec::new();
    for index in 1..=500u64 {
        check(transport.fetch(getdata_stmt), "SQLFetch (getdata)");
        getdata_buffers.read(&transport, getdata_stmt);
        if index == 1 || index == 500 {
            getdata_rows.push(getdata_buffers.snapshot());
        }
    }
    check(
        transport.free_handle(SQL_HANDLE_STMT, getdata_stmt),
        "SQLFreeHandle(STMT) getdata",
    );

    // The bound-page path: bind the same 16 targets once, then fetch all 500.
    let bound_stmt = alloc_statement(&transport, dbc);
    check(
        transport.prepare(bound_stmt, query.as_mut_ptr(), i32::from(SQL_NTS)),
        "SQLPrepare(perf_convert)",
    );
    let mut bound_buffers = ConvertBuffers::new();
    bound_buffers.bind(&transport, bound_stmt);
    check(transport.execute(bound_stmt), "SQLExecute(perf_convert)");
    let mut bound_rows = Vec::new();
    for index in 1..=500u64 {
        check(transport.fetch(bound_stmt), "SQLFetch (bound)");
        if index == 1 || index == 500 {
            bound_rows.push(bound_buffers.snapshot());
        }
    }
    check(
        transport.free_handle(SQL_HANDLE_STMT, bound_stmt),
        "SQLFreeHandle(STMT) bound",
    );

    check(transport.disconnect(dbc), "SQLDisconnect");
    check(
        transport.free_handle(SQL_HANDLE_DBC, dbc),
        "SQLFreeHandle(DBC)",
    );
    check(
        transport.free_handle(SQL_HANDLE_ENV, env),
        "SQLFreeHandle(ENV)",
    );

    assert_convert_row_one(&getdata_rows[0]);
    assert_convert_row_five_hundred(&getdata_rows[1]);
    assert_convert_row_one(&bound_rows[0]);
    assert_convert_row_five_hundred(&bound_rows[1]);
    assert_eq!(
        getdata_rows[0], bound_rows[0],
        "row 1 getdata and bindcol parity"
    );
    assert_eq!(
        getdata_rows[1], bound_rows[1],
        "row 500 getdata and bindcol parity"
    );

    drop(fixture);
    drop(server);
}

#[test]
fn scan_phase_sample_counts() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let report = run_mock_scan(directory.path(), "1", "2");

    assert_eq!(phase(&report, "mock.scan.getdata.call")["samples"], 2000);
    assert_eq!(phase(&report, "mock.scan.bindcol.call")["samples"], 250);
    assert_eq!(phase(&report, "mock.scan.getdata.page100")["samples"], 3);
    assert_eq!(phase(&report, "mock.scan.bindcol.page100")["samples"], 3);

    let names = phase_names(&report);
    assert!(
        !names
            .iter()
            .any(|name| name == "mock.scan.getdata.page" || name == "mock.scan.bindcol.page"),
        "no .page scan name"
    );
    let scan: Vec<&String> = names
        .iter()
        .filter(|name| name.starts_with("mock.scan."))
        .collect();
    assert_eq!(
        scan,
        [
            "mock.scan.getdata.call",
            "mock.scan.getdata.page100",
            "mock.scan.bindcol.call",
            "mock.scan.bindcol.page100",
        ]
    );
}

#[test]
fn steady_phase_sample_counts() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let report = run_out(
        directory.path(),
        "steady.json",
        &[
            "--target",
            "mock",
            "--library",
            "--iterations",
            "1",
            "--warmup",
            "0",
            "--scan-rows",
            "100",
            "--environments",
            "2",
            "--skip-lob",
        ],
    );
    for name in ["mock.getdata.small.steady", "mock.bindcol.small.steady"] {
        let entry = phase(&report, name);
        assert_eq!(entry["samples"].as_u64(), Some(1), "{name}");
        assert_metrics(entry);
    }

    for scan_rows in ["50", "1"] {
        let file_name = format!("steady-{scan_rows}.json");
        let report = run_out(
            directory.path(),
            &file_name,
            &[
                "--target",
                "mock",
                "--library",
                "--iterations",
                "1",
                "--warmup",
                "0",
                "--scan-rows",
                scan_rows,
                "--environments",
                "1",
                "--skip-lob",
            ],
        );
        for name in ["mock.getdata.small.steady", "mock.bindcol.small.steady"] {
            assert_eq!(
                phase(&report, name)["samples"].as_u64(),
                Some(1),
                "{name} with scan_rows {scan_rows}"
            );
        }
    }
}

#[test]
fn block_phase_sample_counts() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let report = run_out(
        directory.path(),
        "block.json",
        &[
            "--target",
            "mock",
            "--library",
            "--iterations",
            "1",
            "--warmup",
            "0",
            "--scan-rows",
            "100",
            "--environments",
            "2",
            "--skip-lob",
        ],
    );
    for name in ["mock.block.fetch", "mock.block.fetch_scroll"] {
        let entry = phase(&report, name);
        assert_eq!(entry["samples"].as_u64(), Some(1), "{name}");
        assert_metrics(entry);
    }

    let _ = run_out(
        directory.path(),
        "block-95.json",
        &[
            "--target",
            "mock",
            "--library",
            "--iterations",
            "1",
            "--warmup",
            "0",
            "--scan-rows",
            "95",
            "--environments",
            "1",
            "--skip-lob",
        ],
    );
}

#[test]
fn p9_phase_sample_counts() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let report = run_out(
        directory.path(),
        "p9.json",
        &[
            "--target",
            "mock",
            "--library",
            "--iterations",
            "1",
            "--warmup",
            "0",
            "--scan-rows",
            "100",
            "--environments",
            "2",
            "--skip-lob",
        ],
    );
    for name in [
        "mock.execute.param",
        "mock.catalog.tables1000",
        "mock.columns200.fetch",
    ] {
        let entry = phase(&report, name);
        assert_eq!(entry["samples"].as_u64(), Some(1), "{name}");
        assert_metrics(entry);
    }
}

#[test]
fn ci_smoke_command() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let report = run_out(
        directory.path(),
        "smoke.json",
        &[
            "--target",
            "mock",
            "--library",
            "--iterations",
            "1",
            "--warmup",
            "0",
            "--scan-rows",
            "200",
            "--environments",
            "1",
            "--skip-lob",
        ],
    );
    let names = phase_names(&report);
    assert_eq!(names, PHASES[..26], "26 non-LOB phases in order");
    for name in &PHASES[..26] {
        let entry = phase(&report, name);
        let expected = match *name {
            "mock.scan.getdata.call" => 1600,
            "mock.scan.getdata.page100" => 2,
            "mock.scan.bindcol.call" => 200,
            "mock.scan.bindcol.page100" => 2,
            _ => 1,
        };
        assert_eq!(entry["samples"].as_u64(), Some(expected), "{name}");
        assert_metrics(entry);
    }
    for name in [
        "mock.columns200.fetch",
        "mock.catalog.tables1000",
        "mock.getdata.small.steady",
        "mock.bindcol.small.steady",
        "mock.block.fetch",
        "mock.block.fetch_scroll",
        "mock.execute.param",
    ] {
        assert!(names.iter().any(|present| present == name), "{name}");
    }
}

#[test]
fn skip_lob_omits_the_lob_phases() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let out = directory.path().join("skip-lob.json");
    let output = run(&[
        "--target",
        "mock",
        "--library",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--scan-rows",
        "200",
        "--environments",
        "1",
        "--skip-lob",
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
    let names = phase_names(&report);
    assert_eq!(names.len(), 26, "26 non-LOB phases");
    assert_eq!(names, PHASES[..PHASES.len() - 2]);
    assert!(names.iter().any(|name| name == "mock.calibrate.cpu"));
    assert!(names.iter().any(|name| name == "mock.block.fetch"));
    assert!(!names.iter().any(|name| name.starts_with("mock.lob.")));
}

#[test]
fn parallel_environments() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let path = directory.path().to_path_buf();
    let report = run_mock_scan(&path, "1", "2");
    let parallel = phase(&report, "mock.env.parallel");
    assert_eq!(parallel["samples"], 1);
    assert_metrics(parallel);
    let calibrate = phase(&report, "mock.calibrate.cpu");
    assert_eq!(calibrate["samples"], 1);
    assert_metrics(calibrate);

    // A single environment also succeeds.
    let _ = run_mock_scan(&path, "1", "1");
}

#[test]
fn wide_phases_succeed() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let report = run_mock_scan(directory.path(), "1", "2");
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
    let output = run_with_env(
        &[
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
            "--skip-lob",
            "--out",
            out.to_str().expect("a UTF-8 path"),
        ],
        &[("FLEX_ODBC_PERF_NO_WARMUP", None)],
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "the mock run succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty(), "stdout is empty with --out");

    let report = read_report(&out);
    assert_eq!(report["schema"].as_u64(), Some(1));
    assert_eq!(report["mode"], "mock");
    assert_eq!(report["target"], "mock");
    assert_eq!(report["transport"], "library");
    assert_eq!(report["iterations"].as_u64(), Some(3));
    assert_eq!(report["warmup"].as_u64(), Some(1));
    assert_eq!(report["scan_rows"].as_u64(), Some(250));
    assert_eq!(report["environments"].as_u64(), Some(2));
    assert_eq!(report["mock_mode"], "ok");
    assert_eq!(report["cargo_profile"], "debug");
    assert_eq!(report["machine_tag"]["target"], "mock");
    assert_eq!(report["machine_tag"]["transport"], "library");
    assert_eq!(report["machine_tag"]["iterations"].as_u64(), Some(3));
    assert_eq!(report["machine_tag"]["warmup"].as_u64(), Some(1));
    assert_eq!(report["machine_tag"]["scan_rows"].as_u64(), Some(250));
    assert_eq!(report["machine_tag"]["environments"].as_u64(), Some(2));
    assert_eq!(report["machine_tag"]["mock_mode"], "ok");
    assert!(
        report["machine_tag"]["commit"]
            .as_str()
            .is_some_and(|commit| !commit.is_empty())
    );
    assert!(report["machine_tag"].get("dll_sha256").is_none());
    assert!(report["machine_tag"].get("jar_sha256").is_none());
    assert_eq!(
        phase_names(&report),
        PHASES[..26],
        "26 non-LOB phases in order"
    );

    // The warm-up child's stdout report is discarded and it never writes the
    // `--out` file, so the directory holds exactly the recorded report.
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
    assert_eq!(entries, ["mock.json"], "exactly one report file is written");

    // The scan phases have their own sample counts; every other non-LOB phase
    // runs once per iteration.
    let fixed_count = [
        "mock.scan.getdata.call",
        "mock.scan.getdata.page100",
        "mock.scan.bindcol.call",
        "mock.scan.bindcol.page100",
    ];
    for &name in &PHASES[..26] {
        let entry = phase(&report, name);
        if !fixed_count.contains(&name) {
            assert_eq!(entry["samples"].as_u64(), Some(3), "{name}");
        }
        assert_metrics(entry);
    }
}

#[test]
fn mock_report_carries_workload_and_identity_keys() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let out = directory.path().join("keys.json");
    let args = [
        "--target",
        "mock",
        "--library",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--scan-rows",
        "100",
        "--environments",
        "2",
        "--skip-lob",
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ];
    let output = run(&args);
    assert_eq!(
        output.status.code(),
        Some(0),
        "the mock run succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty(), "--out keeps stdout empty");
    let report = read_report(&out);
    assert_eq!(report["scan_rows"].as_u64(), Some(100));
    assert_eq!(report["environments"].as_u64(), Some(2));
    assert_eq!(report["mock_mode"], "ok");
    let tag = &report["machine_tag"];
    assert!(
        tag["commit"]
            .as_str()
            .is_some_and(|commit| !commit.is_empty())
    );
    for (key, expected) in [
        ("iterations", 1u64),
        ("warmup", 0),
        ("scan_rows", 100),
        ("environments", 2),
    ] {
        assert_eq!(tag[key].as_u64(), Some(expected), "tag {key}");
        assert_eq!(tag[key], report[key], "tag {key} matches the report");
    }
    assert_eq!(tag["mock_mode"], "ok");
    assert_eq!(tag["mock_mode"], report["mock_mode"]);

    // `MOCK_SIDECAR_MODE=bench` is recorded in both the report and the tag.
    let bench_out = directory.path().join("bench.json");
    let bench_args = [
        "--target",
        "mock",
        "--library",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--scan-rows",
        "100",
        "--environments",
        "2",
        "--skip-lob",
        "--out",
        bench_out.to_str().expect("a UTF-8 path"),
    ];
    let output = run_with_env(&bench_args, &[("MOCK_SIDECAR_MODE", Some("bench"))]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "the bench run succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let bench = read_report(&bench_out);
    assert_eq!(bench["mock_mode"], "bench");
    assert_eq!(bench["machine_tag"]["mock_mode"], "bench");
}

#[test]
fn mock_scan_rows_mismatch_is_a_tag_mismatch() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let baseline_out = directory.path().join("baseline.json");
    let output = run(&[
        "--target",
        "mock",
        "--library",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--scan-rows",
        "200",
        "--environments",
        "1",
        "--skip-lob",
        "--out",
        baseline_out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "the baseline run succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let out = directory.path().join("mismatch.json");
    let output = run(&[
        "--target",
        "mock",
        "--library",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--scan-rows",
        "100",
        "--environments",
        "1",
        "--skip-lob",
        "--compare",
        baseline_out.to_str().expect("a UTF-8 path"),
        "--enforce",
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "a tag mismatch never gates: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty(), "--out keeps stdout empty");
    let report = read_report(&out);
    assert_eq!(report["comparison"]["matched"], false);
    assert!(
        report["comparison"]["phases"]
            .as_array()
            .expect("a phase array")
            .is_empty()
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("machine tag mismatch; comparison skipped"),
        "stderr {stderr:?}"
    );
}

#[test]
fn mock_missing_phase_exits_1() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let baseline_out = directory.path().join("baseline.json");
    let args = [
        "--target",
        "mock",
        "--library",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--scan-rows",
        "100",
        "--environments",
        "1",
        "--skip-lob",
    ];
    let mut baseline_args = args.to_vec();
    baseline_args.extend(["--out", baseline_out.to_str().expect("a UTF-8 path")]);
    let output = run(&baseline_args);
    assert_eq!(
        output.status.code(),
        Some(0),
        "the baseline run succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let baseline = read_report(&baseline_out);

    // A baseline missing a non-calibrator phase names the phase and the
    // baseline side.
    let mut missing_baseline = baseline.clone();
    missing_baseline["phases"]
        .as_array_mut()
        .expect("a phase array")
        .retain(|phase| phase["name"] != "mock.connect");
    let missing_baseline_path = directory.path().join("missing-baseline.json");
    fs::write(
        &missing_baseline_path,
        serde_json::to_string_pretty(&missing_baseline).expect("the baseline serializes"),
    )
    .expect("the missing baseline is written");
    let out = directory.path().join("missing-run.json");
    let mut compare_args = args.to_vec();
    compare_args.extend([
        "--compare",
        missing_baseline_path.to_str().expect("a UTF-8 path"),
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ]);
    let output = run(&compare_args);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "stdout is empty");
    assert!(!out.exists(), "no report is written");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("mock.connect"), "stderr {stderr:?}");
    assert!(stderr.contains("baseline"), "stderr {stderr:?}");

    // A baseline phase absent from the run (a full baseline against
    // `--skip-lob`) names the phase and the run side.
    let mut extra = baseline;
    extra["phases"]
        .as_array_mut()
        .expect("a phase array")
        .push(serde_json::json!({
            "name": "mock.lob.getdata.page",
            "samples": 50,
            "p50_ns": 2100000.0,
            "p95_ns": 2400000.0,
            "p99_ns": 2500000.0,
            "throughput_per_sec": 476190.5
        }));
    let extra_path = directory.path().join("extra.json");
    fs::write(
        &extra_path,
        serde_json::to_string_pretty(&extra).expect("the baseline serializes"),
    )
    .expect("the extra baseline is written");
    let out = directory.path().join("extra-run.json");
    let mut compare_args = args.to_vec();
    compare_args.extend([
        "--compare",
        extra_path.to_str().expect("a UTF-8 path"),
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ]);
    let output = run(&compare_args);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "stdout is empty");
    assert!(!out.exists(), "no report is written");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("mock.lob.getdata.page"),
        "stderr {stderr:?}"
    );
    assert!(stderr.contains("run"), "stderr {stderr:?}");
}

#[test]
fn mock_retry_reruns_only_the_regressed_phase() {
    let directory = tempfile::tempdir().expect("a temp directory");
    let baseline_out = directory.path().join("baseline.json");
    let args = [
        "--target",
        "mock",
        "--library",
        "--iterations",
        "1",
        "--warmup",
        "0",
        "--scan-rows",
        "100",
        "--environments",
        "1",
        "--skip-lob",
    ];
    let mut baseline_args = args.to_vec();
    baseline_args.extend(["--out", baseline_out.to_str().expect("a UTF-8 path")]);
    let output = run(&baseline_args);
    assert_eq!(
        output.status.code(),
        Some(0),
        "the baseline run succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let baseline = read_report(&baseline_out);

    // A baseline whose other phases are far above the run never regresses;
    // `mock.connect` at the gate floor regresses on every run. The calibrator
    // keeps its measured p95 so the scale stays near 1.0.
    let mut regressing = baseline.clone();
    for phase in regressing["phases"]
        .as_array_mut()
        .expect("a phase array")
        .iter_mut()
    {
        let name = phase["name"].as_str().expect("a phase name").to_owned();
        let p95 = match name.as_str() {
            "mock.connect" => Value::from(100_000.0),
            "mock.calibrate.cpu" => phase["p95_ns"].clone(),
            _ => Value::from(1.0e12),
        };
        phase["p95_ns"] = p95;
    }
    let regressing_path = directory.path().join("regressing.json");
    fs::write(
        &regressing_path,
        serde_json::to_string_pretty(&regressing).expect("a baseline serializes"),
    )
    .expect("the baseline is written");

    let out = directory.path().join("retry.json");
    let mut compare_args = args.to_vec();
    compare_args.extend([
        "--compare",
        regressing_path.to_str().expect("a UTF-8 path"),
        "--enforce",
        "--out",
        out.to_str().expect("a UTF-8 path"),
    ]);
    let output = run(&compare_args);
    assert_eq!(
        output.status.code(),
        Some(3),
        "the regression still gates after the retries: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = read_report(&out);
    assert_eq!(report["retry"]["attempts"].as_u64(), Some(3));
    assert_eq!(
        report["retry"]["phases"],
        serde_json::json!(["mock.connect"])
    );
    let regressed: Vec<&str> = report["comparison"]["phases"]
        .as_array()
        .expect("a phase array")
        .iter()
        .filter(|phase| phase["regressed"].as_bool() == Some(true))
        .map(|phase| phase["name"].as_str().expect("a phase name"))
        .collect();
    assert_eq!(regressed, ["mock.connect"]);
    assert_eq!(phase(&report, "mock.connect")["samples"].as_u64(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("retried 1 phase(s) in 3 attempt(s): mock.connect"),
        "stderr {stderr:?}"
    );

    // A baseline far above the run never regresses and never retries; the
    // calibrator keeps its measured p95 so the scale stays near 1.0.
    let mut loose = baseline;
    for phase in loose["phases"]
        .as_array_mut()
        .expect("a phase array")
        .iter_mut()
    {
        if phase["name"].as_str() != Some("mock.calibrate.cpu") {
            phase["p95_ns"] = Value::from(1.0e12);
        }
    }
    let loose_path = directory.path().join("loose.json");
    fs::write(
        &loose_path,
        serde_json::to_string_pretty(&loose).expect("a baseline serializes"),
    )
    .expect("the baseline is written");
    let loose_out = directory.path().join("loose-run.json");
    let mut loose_args = args.to_vec();
    loose_args.extend([
        "--compare",
        loose_path.to_str().expect("a UTF-8 path"),
        "--enforce",
        "--out",
        loose_out.to_str().expect("a UTF-8 path"),
    ]);
    let output = run(&loose_args);
    assert_eq!(
        output.status.code(),
        Some(0),
        "a loose baseline does not gate: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = read_report(&loose_out);
    assert!(
        report.get("retry").is_none(),
        "no retry without a regression"
    );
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
    let dll = PathBuf::from(
        std::env::var_os("FLEX_ODBC_DLL").expect("FLEX_ODBC_DLL names the test-trust-roots DLL"),
    );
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
        "--skip-lob",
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
        "--skip-lob",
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
    let expected_digest = {
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(fs::read(&dll).expect("the DLL reads"));
        digest
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    assert_eq!(
        dll_report["machine_tag"]["dll_sha256"].as_str(),
        Some(expected_digest.as_str())
    );
    assert!(library_report["machine_tag"].get("dll_sha256").is_none());
    assert!(dll_report["machine_tag"].get("jar_sha256").is_none());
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
