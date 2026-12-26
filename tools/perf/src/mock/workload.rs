//! The non-scan phases: environment lifecycle, connect, prepare/execute,
//! paging, the two per-row variants, catalog, info, wide entrypoints, and N
//! independent environments.

use std::time::Instant;

use flex_odbc::odbc::convert::types::{
    SQL_C_BIT, SQL_C_CHAR, SQL_C_DOUBLE, SQL_C_SLONG, SQL_C_TYPE_TIMESTAMP, SQL_C_WCHAR,
    SQL_INTEGER,
};
use flex_odbc::odbc::{
    SQL_ATTR_ODBC_VERSION, SQL_CLOSE, SQL_DBMS_NAME, SQL_DRIVER_NOPROMPT, SQL_HANDLE_DBC,
    SQL_HANDLE_ENV, SQL_HANDLE_STMT, SQL_NTS, SQL_NULL_DATA, SQL_OV_ODBC3, SQL_PARAM_INPUT,
    SQL_SUCCESS, SQLCHAR, SQLHANDLE, SQLHDBC, SQLHENV, SQLHSTMT, SQLINTEGER, SQLLEN, SQLPOINTER,
    SQLRETURN, SQLSMALLINT,
};

use super::client::Transport;
use super::result::PAGE_SIZE;
use crate::cli::TransportChoice;
use crate::local::TimestampStruct;
use crate::report::PhaseSamples;

/// The eighteen non-scan phase names, in report order.
pub const PHASES: [&str; 18] = [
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
];

const SMALL_QUERY: &str = "select n from perf_small\0";
const PARAM_QUERY: &str = "select n from perf_small where n = ?\0";
const PAGES_QUERY: &str = "select n from perf_pages\0";
const ROW_QUERY: &str = "select n from perf_row\0";
const SCAN_QUERY: &str = "select n from perf_scan\0";
const COLUMNS200_QUERY: &str = "select * from perf_columns200\0";

pub(crate) fn check(code: SQLRETURN, what: &str) {
    assert_eq!(code, SQL_SUCCESS, "{what} did not return SQL_SUCCESS");
}

pub fn alloc_env(transport: &dyn Transport) -> SQLHENV {
    let mut handle: SQLHANDLE = std::ptr::null_mut();
    check(
        transport.alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut handle),
        "SQLAllocHandle(ENV)",
    );
    handle
}

pub fn set_odbc3(transport: &dyn Transport, env: SQLHENV) {
    check(
        transport.set_env_attr(
            env,
            SQL_ATTR_ODBC_VERSION,
            (SQL_OV_ODBC3 as usize) as SQLPOINTER,
            0,
        ),
        "SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION)",
    );
}

pub fn alloc_dbc(transport: &dyn Transport, env: SQLHENV) -> SQLHDBC {
    let mut handle: SQLHANDLE = std::ptr::null_mut();
    check(
        transport.alloc_handle(SQL_HANDLE_DBC, env, &mut handle),
        "SQLAllocHandle(DBC)",
    );
    handle
}

pub fn driver_connect(transport: &dyn Transport, dbc: SQLHDBC, text: &[u8]) {
    check(
        transport.driver_connect(dbc, text.as_ptr().cast_mut(), SQL_NTS, SQL_DRIVER_NOPROMPT),
        "SQLDriverConnect",
    );
}

/// The NUL-terminated connection text: `DSN=<dsn>;` for `--dm`, `DSN=mock;`
/// for the linked or built DLL.
#[allow(clippy::expect_used)]
// The CLI rejects `--dm` without `--dsn` before the target runs.
pub fn connection_text(choice: &TransportChoice, dsn: Option<&str>) -> Vec<u8> {
    let mut text = match choice {
        TransportChoice::Dm => {
            let dsn = dsn.expect("--dm requires --dsn");
            format!("DSN={dsn};").into_bytes()
        }
        TransportChoice::Library | TransportChoice::Dll(_) => b"DSN=mock;".to_vec(),
    };
    text.push(0);
    text
}

pub(crate) fn alloc_stmt(transport: &dyn Transport, dbc: SQLHDBC) -> SQLHSTMT {
    let mut handle: SQLHANDLE = std::ptr::null_mut();
    check(
        transport.alloc_handle(SQL_HANDLE_STMT, dbc, &mut handle),
        "SQLAllocHandle(STMT)",
    );
    handle
}

pub(crate) fn free_stmt_handle(transport: &dyn Transport, stmt: SQLHSTMT) {
    check(
        transport.free_handle(SQL_HANDLE_STMT, stmt),
        "SQLFreeHandle(STMT)",
    );
}

pub(crate) fn prepare(transport: &dyn Transport, stmt: SQLHSTMT, text: &mut [u8]) {
    check(
        transport.prepare(stmt, text.as_mut_ptr(), i32::from(SQL_NTS)),
        "SQLPrepare",
    );
}

pub(crate) fn close_cursor(transport: &dyn Transport, stmt: SQLHSTMT) {
    check(
        transport.free_stmt(stmt, SQL_CLOSE),
        "SQLFreeStmt(SQL_CLOSE)",
    );
}

/// Run `warmup` unrecorded and `iterations` recorded samples of a timed
/// sequence, with `reset` outside the clock.
pub(crate) fn measure(
    iterations: usize,
    warmup: usize,
    mut reset: impl FnMut(),
    mut timed: impl FnMut(),
) -> Vec<u64> {
    for _ in 0..warmup {
        reset();
        timed();
    }
    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        reset();
        let start = Instant::now();
        timed();
        samples.push(start.elapsed().as_nanos() as u64);
    }
    samples
}

/// Like `measure`, but the timed closure returns the sample's nanosecond value
/// itself (a steady-state window sums several calls).
pub(crate) fn measure_elapsed(
    iterations: usize,
    warmup: usize,
    mut reset: impl FnMut(),
    mut timed: impl FnMut() -> u64,
) -> Vec<u64> {
    for _ in 0..warmup {
        reset();
        timed();
    }
    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        reset();
        samples.push(timed());
    }
    samples
}

/// The steady-state small phases' row window over `select n from perf_scan`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SteadyWindow {
    /// The rows drained outside the clock before the timed window.
    pub head: usize,
    /// The rows timed in one sample.
    pub rows_timed: usize,
}

impl SteadyWindow {
    /// The 1-based timed rows, `head + 1 ..= head + rows_timed`.
    pub(crate) fn timed_rows(&self) -> std::ops::RangeInclusive<usize> {
        let first = self.head + 1;
        first..=(self.head + self.rows_timed)
    }
}

/// The steady-state window over the first `min(scan_rows, 100)` scan rows:
/// `head = min(50, window - 1)`, `rows_timed = min(50, window - head)`.
pub(crate) fn steady_window(scan_rows: usize) -> SteadyWindow {
    let window = scan_rows.min(100);
    let head = 50.min(window.saturating_sub(1));
    let rows_timed = 50.min(window - head);
    SteadyWindow { head, rows_timed }
}

/// The eight all-family C targets and buffers shared by the getdata and
/// bindcol variants.
pub(crate) struct Buffers {
    varchar: [u8; 64],
    wvarchar: [u8; 64],
    bit: [u8; 1],
    decimal: [u8; 8],
    integer: [u8; 4],
    double: [u8; 8],
    timestamp: TimestampStruct,
    binary: [u8; 16],
    indicators: [SQLLEN; 8],
}

impl Buffers {
    pub(crate) fn new() -> Self {
        Self {
            varchar: [0; 64],
            wvarchar: [0; 64],
            bit: [0; 1],
            decimal: [0; 8],
            integer: [0; 4],
            double: [0; 8],
            timestamp: TimestampStruct::default(),
            binary: [0; 16],
            indicators: [0; 8],
        }
    }

    /// Bind the eight columns once; the bindings survive execute/close.
    pub(crate) fn bind_all(&mut self, transport: &dyn Transport, stmt: SQLHSTMT) {
        let bindings: [(u16, SQLSMALLINT, SQLPOINTER, SQLLEN); 8] = [
            (
                1,
                SQL_C_CHAR,
                self.varchar.as_mut_ptr().cast(),
                self.varchar.len() as SQLLEN,
            ),
            (
                2,
                SQL_C_WCHAR,
                self.wvarchar.as_mut_ptr().cast(),
                self.wvarchar.len() as SQLLEN,
            ),
            (3, SQL_C_BIT, self.bit.as_mut_ptr().cast(), 1),
            (4, SQL_C_DOUBLE, self.decimal.as_mut_ptr().cast(), 8),
            (5, SQL_C_SLONG, self.integer.as_mut_ptr().cast(), 4),
            (6, SQL_C_DOUBLE, self.double.as_mut_ptr().cast(), 8),
            (
                7,
                SQL_C_TYPE_TIMESTAMP,
                (std::ptr::addr_of_mut!(self.timestamp)).cast(),
                16,
            ),
            (8, SQL_C_CHAR, self.binary.as_mut_ptr().cast(), 16),
        ];
        for (index, (column, target, pointer, length)) in bindings.into_iter().enumerate() {
            check(
                transport.bind_col(
                    stmt,
                    column,
                    target,
                    pointer,
                    length,
                    &mut self.indicators[index],
                ),
                "SQLBindCol",
            );
        }
    }

    /// Read the eight columns of the positioned row with the getdata targets.
    pub(crate) fn read_cells(&mut self, transport: &dyn Transport, stmt: SQLHSTMT) {
        let targets: [(u16, SQLSMALLINT, SQLPOINTER, SQLLEN); 8] = [
            (
                1,
                SQL_C_CHAR,
                self.varchar.as_mut_ptr().cast(),
                self.varchar.len() as SQLLEN,
            ),
            (
                2,
                SQL_C_WCHAR,
                self.wvarchar.as_mut_ptr().cast(),
                self.wvarchar.len() as SQLLEN,
            ),
            (3, SQL_C_BIT, self.bit.as_mut_ptr().cast(), 1),
            (4, SQL_C_DOUBLE, self.decimal.as_mut_ptr().cast(), 8),
            (5, SQL_C_SLONG, self.integer.as_mut_ptr().cast(), 4),
            (6, SQL_C_DOUBLE, self.double.as_mut_ptr().cast(), 8),
            (
                7,
                SQL_C_TYPE_TIMESTAMP,
                (std::ptr::addr_of_mut!(self.timestamp)).cast(),
                16,
            ),
            (8, SQL_C_CHAR, self.binary.as_mut_ptr().cast(), 16),
        ];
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
                "SQLGetData",
            );
        }
    }

    /// Time each of the eight `SQLGetData` calls individually, pushing each
    /// call's elapsed time to `samples` and returning their sum.
    pub(crate) fn timed_getdata(
        &mut self,
        transport: &dyn Transport,
        stmt: SQLHSTMT,
        samples: &mut Vec<u64>,
    ) -> u64 {
        let targets: [(u16, SQLSMALLINT, SQLPOINTER, SQLLEN); 8] = [
            (
                1,
                SQL_C_CHAR,
                self.varchar.as_mut_ptr().cast(),
                self.varchar.len() as SQLLEN,
            ),
            (
                2,
                SQL_C_WCHAR,
                self.wvarchar.as_mut_ptr().cast(),
                self.wvarchar.len() as SQLLEN,
            ),
            (3, SQL_C_BIT, self.bit.as_mut_ptr().cast(), 1),
            (4, SQL_C_DOUBLE, self.decimal.as_mut_ptr().cast(), 8),
            (5, SQL_C_SLONG, self.integer.as_mut_ptr().cast(), 4),
            (6, SQL_C_DOUBLE, self.double.as_mut_ptr().cast(), 8),
            (
                7,
                SQL_C_TYPE_TIMESTAMP,
                (std::ptr::addr_of_mut!(self.timestamp)).cast(),
                16,
            ),
            (8, SQL_C_CHAR, self.binary.as_mut_ptr().cast(), 16),
        ];
        let mut total = 0u64;
        for (index, (column, target, pointer, length)) in targets.into_iter().enumerate() {
            let start = Instant::now();
            let code = transport.get_data(
                stmt,
                column,
                target,
                pointer,
                length,
                &mut self.indicators[index],
            );
            let elapsed = start.elapsed().as_nanos() as u64;
            samples.push(elapsed);
            total += elapsed;
            check(code, "SQLGetData (scan)");
        }
        total
    }

    fn family_target(&mut self, family: usize) -> (SQLSMALLINT, SQLPOINTER, SQLLEN) {
        match family % 8 {
            0 => (
                SQL_C_CHAR,
                self.varchar.as_mut_ptr().cast(),
                self.varchar.len() as SQLLEN,
            ),
            1 => (
                SQL_C_WCHAR,
                self.wvarchar.as_mut_ptr().cast(),
                self.wvarchar.len() as SQLLEN,
            ),
            2 => (SQL_C_BIT, self.bit.as_mut_ptr().cast(), 1),
            3 => (SQL_C_DOUBLE, self.decimal.as_mut_ptr().cast(), 8),
            4 => (SQL_C_SLONG, self.integer.as_mut_ptr().cast(), 4),
            5 => (SQL_C_DOUBLE, self.double.as_mut_ptr().cast(), 8),
            6 => (
                SQL_C_TYPE_TIMESTAMP,
                (std::ptr::addr_of_mut!(self.timestamp)).cast(),
                16,
            ),
            _ => (SQL_C_CHAR, self.binary.as_mut_ptr().cast(), 16),
        }
    }

    /// Read one of `perf_columns200`'s columns with its family's C target.
    pub(crate) fn read_columns200_column(
        &mut self,
        transport: &dyn Transport,
        stmt: SQLHSTMT,
        column: u16,
    ) {
        let family = usize::from((column - 1) % 8);
        let (target, pointer, length) = self.family_target(family);
        check(
            transport.get_data(
                stmt,
                column,
                target,
                pointer,
                length,
                &mut self.indicators[family],
            ),
            "SQLGetData (perf_columns200)",
        );
    }

    /// Read all 200 `perf_columns200` columns with their families' targets.
    pub(crate) fn read_all_columns200(&mut self, transport: &dyn Transport, stmt: SQLHSTMT) {
        for column in 1..=200u16 {
            self.read_columns200_column(transport, stmt, column);
        }
    }
}

/// The five ANSI catalog columns bound by `mock.catalog.tables1000`.
struct CatalogBuffers {
    catalog: [u8; 128],
    schema: [u8; 128],
    table_name: [u8; 128],
    table_type: [u8; 32],
    remarks: [u8; 254],
    indicators: [SQLLEN; 5],
}

impl CatalogBuffers {
    fn new() -> Self {
        Self {
            catalog: [0; 128],
            schema: [0; 128],
            table_name: [0; 128],
            table_type: [0; 32],
            remarks: [0; 254],
            indicators: [0; 5],
        }
    }

    fn bind(&mut self, transport: &dyn Transport, stmt: SQLHSTMT) {
        let columns: [(u16, *mut u8, usize); 5] = [
            (1, self.catalog.as_mut_ptr(), self.catalog.len()),
            (2, self.schema.as_mut_ptr(), self.schema.len()),
            (3, self.table_name.as_mut_ptr(), self.table_name.len()),
            (4, self.table_type.as_mut_ptr(), self.table_type.len()),
            (5, self.remarks.as_mut_ptr(), self.remarks.len()),
        ];
        for (index, (column, pointer, length)) in columns.into_iter().enumerate() {
            check(
                transport.bind_col(
                    stmt,
                    column,
                    SQL_C_CHAR,
                    pointer.cast(),
                    length as SQLLEN,
                    &mut self.indicators[index],
                ),
                "SQLBindCol (catalog)",
            );
        }
    }
}

fn bulk_catalog_tables(transport: &dyn Transport, stmt: SQLHSTMT, schema: &mut [u8]) {
    check(
        transport.tables(
            stmt,
            std::ptr::null_mut(),
            SQL_NTS,
            schema.as_mut_ptr(),
            SQL_NTS,
            std::ptr::null_mut(),
            SQL_NTS,
            std::ptr::null_mut(),
            SQL_NTS,
        ),
        "SQLTables (perf_bulk)",
    );
}

/// Verify the first, paged-boundary, and last rows of the `perf_bulk` catalog.
///
/// # Safety
///
/// `buffers` must point at a live `CatalogBuffers` whose fields were bound to
/// `stmt`. It is a raw pointer so no `&mut` reference is active while the host
/// writes the bound buffers through the addresses `SQLBindCol` stored.
unsafe fn verify_bulk_catalog(
    transport: &dyn Transport,
    stmt: SQLHSTMT,
    buffers: *mut CatalogBuffers,
    schema: &mut [u8],
) {
    // SAFETY: `buffers` points at a live `CatalogBuffers` per the contract above.
    let indicators = unsafe { std::ptr::addr_of!((*buffers).indicators) };
    // SAFETY: as above.
    let table_name = unsafe { std::ptr::addr_of!((*buffers).table_name) };
    // SAFETY: as above.
    let table_type = unsafe { std::ptr::addr_of!((*buffers).table_type) };
    bulk_catalog_tables(transport, stmt, schema);
    for row in 1..=1_000u64 {
        check(transport.fetch(stmt), "SQLFetch (perf_bulk verify)");
        if matches!(row, 1 | 500 | 501 | 1_000) {
            let expected = format!("perf_table_{row:04}");
            // SAFETY: `buffers` points at the live bound buffers; the fetch has
            // returned, so these raw reads observe the host's writes.
            let catalog = unsafe { (*indicators)[0] };
            // SAFETY: as above.
            let schema_indicator = unsafe { (*indicators)[1] };
            // SAFETY: as above.
            let name_length = unsafe { (*indicators)[2] };
            // SAFETY: as above.
            let name = unsafe { &*table_name };
            // SAFETY: as above.
            let type_length = unsafe { (*indicators)[3] };
            // SAFETY: as above.
            let table_type_bytes = unsafe { &*table_type };
            // SAFETY: as above.
            let remarks = unsafe { (*indicators)[4] };
            assert_eq!(catalog, SQL_NULL_DATA, "bulk row {row} TABLE_CAT");
            assert_eq!(
                schema_indicator, SQL_NULL_DATA,
                "bulk row {row} TABLE_SCHEM"
            );
            assert_eq!(
                name_length,
                expected.len() as SQLLEN,
                "bulk row {row} TABLE_NAME length"
            );
            assert_eq!(
                &name[..expected.len()],
                expected.as_bytes(),
                "bulk row {row} TABLE_NAME"
            );
            assert_eq!(
                name[expected.len()],
                0,
                "bulk row {row} TABLE_NAME terminator"
            );
            assert_eq!(type_length, 5, "bulk row {row} TABLE_TYPE length");
            assert_eq!(
                &table_type_bytes[..5],
                b"TABLE",
                "bulk row {row} TABLE_TYPE"
            );
            assert_eq!(
                table_type_bytes[5], 0,
                "bulk row {row} TABLE_TYPE terminator"
            );
            assert_eq!(remarks, SQL_NULL_DATA, "bulk row {row} REMARKS");
        }
    }
    close_cursor(transport, stmt);
}

fn verify_columns200(transport: &dyn Transport, stmt: SQLHSTMT, buffers: &mut Buffers) {
    check(transport.execute(stmt), "SQLExecute (columns200 verify)");
    check(transport.fetch(stmt), "SQLFetch (columns200 verify)");
    for column in 1..=200u16 {
        buffers.read_columns200_column(transport, stmt, column);
        match column {
            1 | 9 => {
                assert_eq!(buffers.indicators[0], 5, "col_{column:03} indicator");
                assert_eq!(&buffers.varchar[..6], b"row-1\0", "col_{column:03}");
            }
            8 | 200 => {
                assert_eq!(buffers.indicators[7], 8, "col_{column:03} indicator");
                assert_eq!(&buffers.binary[..9], b"01000000\0", "col_{column:03}");
            }
            _ => {}
        }
    }
    close_cursor(transport, stmt);
}

fn phase_handshake(transport: &dyn Transport, iterations: usize, warmup: usize) -> PhaseSamples {
    let samples = measure(
        iterations,
        warmup,
        || {},
        || {
            let env = alloc_env(transport);
            check(
                transport.free_handle(SQL_HANDLE_ENV, env),
                "SQLFreeHandle(ENV)",
            );
        },
    );
    PhaseSamples {
        name: "mock.env.handshake",
        samples,
    }
}

fn phase_connect(
    transport: &dyn Transport,
    env: SQLHENV,
    connection_text: &[u8],
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let samples = measure(
        iterations,
        warmup,
        || {},
        || {
            let dbc = alloc_dbc(transport, env);
            driver_connect(transport, dbc, connection_text);
            check(transport.disconnect(dbc), "SQLDisconnect");
            check(
                transport.free_handle(SQL_HANDLE_DBC, dbc),
                "SQLFreeHandle(DBC)",
            );
        },
    );
    PhaseSamples {
        name: "mock.connect",
        samples,
    }
}

fn phase_prepare(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let stmt = alloc_stmt(transport, dbc);
    let mut text = SMALL_QUERY.as_bytes().to_vec();
    let samples = measure(
        iterations,
        warmup,
        || {},
        || prepare(transport, stmt, &mut text),
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.prepare",
        samples,
    }
}

fn phase_execute(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let stmt = alloc_stmt(transport, dbc);
    let mut text = SMALL_QUERY.as_bytes().to_vec();
    prepare(transport, stmt, &mut text);
    let samples = measure(
        iterations,
        warmup,
        || close_cursor(transport, stmt),
        || check(transport.execute(stmt), "SQLExecute"),
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.execute",
        samples,
    }
}

fn phase_execute_param(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let stmt = alloc_stmt(transport, dbc);
    let mut text = PARAM_QUERY.as_bytes().to_vec();
    prepare(transport, stmt, &mut text);
    let mut value: i32 = 1;
    let mut indicator: SQLLEN = 4;
    check(
        transport.bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            (&mut value as *mut i32).cast(),
            4,
            &mut indicator,
        ),
        "SQLBindParameter",
    );
    let samples = measure(
        iterations,
        warmup,
        || close_cursor(transport, stmt),
        || {
            check(
                transport.execute(stmt),
                "SQLExecute (perf_small parameterized)",
            )
        },
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.execute.param",
        samples,
    }
}

fn phase_fetch_page(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let stmt = alloc_stmt(transport, dbc);
    let mut text = PAGES_QUERY.as_bytes().to_vec();
    prepare(transport, stmt, &mut text);
    let samples = measure(
        iterations,
        warmup,
        || {
            close_cursor(transport, stmt);
            check(transport.execute(stmt), "SQLExecute (perf_pages)");
            for _ in 0..PAGE_SIZE {
                check(transport.fetch(stmt), "SQLFetch (drain page 1)");
            }
        },
        || check(transport.fetch(stmt), "SQLFetch (page 2)"),
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.fetch.page",
        samples,
    }
}

fn phase_getdata_small(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let stmt = alloc_stmt(transport, dbc);
    let mut text = ROW_QUERY.as_bytes().to_vec();
    prepare(transport, stmt, &mut text);
    let mut buffers = Buffers::new();
    let samples = measure(
        iterations,
        warmup,
        || {
            close_cursor(transport, stmt);
            check(transport.execute(stmt), "SQLExecute (perf_row)");
        },
        || {
            check(transport.fetch(stmt), "SQLFetch (perf_row)");
            buffers.read_cells(transport, stmt);
        },
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.getdata.small",
        samples,
    }
}

fn phase_getdata_small_steady(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    scan_rows: usize,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let stmt = alloc_stmt(transport, dbc);
    let mut text = SCAN_QUERY.as_bytes().to_vec();
    prepare(transport, stmt, &mut text);
    let mut buffers = Buffers::new();
    let window = steady_window(scan_rows);
    let mut sample = || -> u64 {
        close_cursor(transport, stmt);
        check(transport.execute(stmt), "SQLExecute (perf_scan steady)");
        for _ in 0..window.head {
            check(transport.fetch(stmt), "SQLFetch (steady head)");
            buffers.read_cells(transport, stmt);
        }
        let mut elapsed = 0u64;
        for _ in window.timed_rows() {
            check(transport.fetch(stmt), "SQLFetch (steady timed)");
            let start = Instant::now();
            buffers.read_cells(transport, stmt);
            elapsed += start.elapsed().as_nanos() as u64;
        }
        elapsed
    };
    for _ in 0..warmup {
        sample();
    }
    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        samples.push(sample());
    }
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.getdata.small.steady",
        samples,
    }
}

fn phase_bindcol_small(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let stmt = alloc_stmt(transport, dbc);
    let mut text = ROW_QUERY.as_bytes().to_vec();
    prepare(transport, stmt, &mut text);
    let mut buffers = Buffers::new();
    buffers.bind_all(transport, stmt);
    let samples = measure(
        iterations,
        warmup,
        || {
            close_cursor(transport, stmt);
            check(transport.execute(stmt), "SQLExecute (perf_row bound)");
        },
        || check(transport.fetch(stmt), "SQLFetch (perf_row bound)"),
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.bindcol.small",
        samples,
    }
}

fn phase_bindcol_small_steady(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    scan_rows: usize,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let stmt = alloc_stmt(transport, dbc);
    let mut text = SCAN_QUERY.as_bytes().to_vec();
    prepare(transport, stmt, &mut text);
    let mut buffers = Buffers::new();
    buffers.bind_all(transport, stmt);
    let window = steady_window(scan_rows);
    let samples = measure_elapsed(
        iterations,
        warmup,
        || {
            close_cursor(transport, stmt);
            check(
                transport.execute(stmt),
                "SQLExecute (perf_scan bound steady)",
            );
            for _ in 0..window.head {
                check(transport.fetch(stmt), "SQLFetch (bound steady head)");
            }
        },
        || {
            let mut elapsed = 0u64;
            for _ in window.timed_rows() {
                let start = Instant::now();
                let code = transport.fetch(stmt);
                elapsed += start.elapsed().as_nanos() as u64;
                check(code, "SQLFetch (bound steady timed)");
            }
            elapsed
        },
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.bindcol.small.steady",
        samples,
    }
}

fn phase_catalog_tables(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let stmt = alloc_stmt(transport, dbc);
    let samples = measure(
        iterations,
        warmup,
        || close_cursor(transport, stmt),
        || {
            check(
                transport.tables(
                    stmt,
                    std::ptr::null_mut(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    SQL_NTS,
                ),
                "SQLTables",
            );
            check(transport.fetch(stmt), "SQLFetch (catalog)");
        },
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.catalog.tables",
        samples,
    }
}

fn phase_catalog_tables1000(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let stmt = alloc_stmt(transport, dbc);
    let mut buffers = CatalogBuffers::new();
    buffers.bind(transport, stmt);
    let mut schema = b"perf_bulk\0".to_vec();
    // SAFETY: `buffers` stays live and unmoved until after verification.
    unsafe {
        verify_bulk_catalog(
            transport,
            stmt,
            std::ptr::addr_of_mut!(buffers),
            &mut schema,
        )
    };
    let samples = measure(
        iterations,
        warmup,
        || close_cursor(transport, stmt),
        || {
            bulk_catalog_tables(transport, stmt, &mut schema);
            for _ in 0..1_000 {
                check(transport.fetch(stmt), "SQLFetch (perf_bulk)");
            }
        },
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.catalog.tables1000",
        samples,
    }
}

fn phase_info_dbms(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let mut buffer = [0u8; 256];
    let mut length: SQLSMALLINT = 0;
    let samples = measure(
        iterations,
        warmup,
        || {},
        || {
            check(
                transport.get_info(
                    dbc,
                    SQL_DBMS_NAME,
                    buffer.as_mut_ptr().cast(),
                    256,
                    &mut length,
                ),
                "SQLGetInfo(SQL_DBMS_NAME)",
            );
        },
    );
    PhaseSamples {
        name: "mock.info.dbms",
        samples,
    }
}

fn phase_wide_exec_direct(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let stmt = alloc_stmt(transport, dbc);
    let mut text: Vec<u16> = "select n from perf_small"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let samples = measure(
        iterations,
        warmup,
        || close_cursor(transport, stmt),
        || {
            check(
                transport.exec_direct_w(stmt, text.as_mut_ptr(), i32::from(SQL_NTS)),
                "SQLExecDirectW",
            );
        },
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.wide.exec_direct",
        samples,
    }
}

fn phase_wide_info(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let mut buffer = [0u16; 128];
    let mut length: SQLSMALLINT = 0;
    let samples = measure(
        iterations,
        warmup,
        || {},
        || {
            check(
                transport.get_info_w(
                    dbc,
                    SQL_DBMS_NAME,
                    buffer.as_mut_ptr().cast(),
                    256,
                    &mut length,
                ),
                "SQLGetInfoW(SQL_DBMS_NAME)",
            );
        },
    );
    PhaseSamples {
        name: "mock.wide.info",
        samples,
    }
}

fn phase_columns200_fetch(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let stmt = alloc_stmt(transport, dbc);
    let mut text = COLUMNS200_QUERY.as_bytes().to_vec();
    prepare(transport, stmt, &mut text);
    let mut buffers = Buffers::new();
    verify_columns200(transport, stmt, &mut buffers);
    let samples = measure(
        iterations,
        warmup,
        || {
            close_cursor(transport, stmt);
            check(transport.execute(stmt), "SQLExecute (perf_columns200)");
        },
        || {
            check(transport.fetch(stmt), "SQLFetch (perf_columns200)");
            buffers.read_all_columns200(transport, stmt);
        },
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.columns200.fetch",
        samples,
    }
}

fn one_env_cycle(transport: &dyn Transport, connection_text: &[u8]) {
    let env = alloc_env(transport);
    set_odbc3(transport, env);
    let dbc = alloc_dbc(transport, env);
    driver_connect(transport, dbc, connection_text);
    check(transport.disconnect(dbc), "SQLDisconnect (parallel)");
    check(
        transport.free_handle(SQL_HANDLE_DBC, dbc),
        "SQLFreeHandle(DBC) (parallel)",
    );
    check(
        transport.free_handle(SQL_HANDLE_ENV, env),
        "SQLFreeHandle(ENV) (parallel)",
    );
}

fn phase_env_parallel(
    transport: &dyn Transport,
    connection_text: &[u8],
    iterations: usize,
    warmup: usize,
    environments: usize,
) -> PhaseSamples {
    let samples = measure(
        iterations,
        warmup,
        || {},
        || {
            std::thread::scope(|scope| {
                let mut handles = Vec::with_capacity(environments);
                for _ in 0..environments {
                    handles.push(scope.spawn(|| one_env_cycle(transport, connection_text)));
                }
                for handle in handles {
                    if let Err(payload) = handle.join() {
                        // Re-raise the worker's own panic so its message names
                        // the failed call rather than the join wrapper.
                        std::panic::resume_unwind(payload);
                    }
                }
            });
        },
    );
    PhaseSamples {
        name: "mock.env.parallel",
        samples,
    }
}

/// Fixed host-side CPU work for the calibration phase: a deterministic
/// xorshift64 loop with no driver call, no I/O, and no allocation.
fn cpu_work() {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    for _ in 0..CPU_WORK_ITERATIONS {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state = std::hint::black_box(state);
    }
    std::hint::black_box(state);
}

/// The fixed iteration count that lands the calibration phase's p95 in the
/// millisecond range, comparable to `env.parallel`.
const CPU_WORK_ITERATIONS: u64 = 1_000_000;

/// The host-side calibration phase: fixed CPU work in the benchmark process,
/// measured with the same `measure` helper as every other phase.
pub(crate) fn phase_calibrate_cpu(
    name: &'static str,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let samples = measure(iterations, warmup, || {}, cpu_work);
    PhaseSamples { name, samples }
}

/// Run the non-scan phases in report order.
pub fn run(
    transport: &dyn Transport,
    connection_text: &[u8],
    scan_rows: usize,
    iterations: usize,
    warmup: usize,
    environments: usize,
) -> Vec<PhaseSamples> {
    let handshake = phase_handshake(transport, iterations, warmup);

    let shared_env = alloc_env(transport);
    set_odbc3(transport, shared_env);
    let dbc = alloc_dbc(transport, shared_env);
    driver_connect(transport, dbc, connection_text);

    let phases = vec![
        handshake,
        phase_connect(transport, shared_env, connection_text, iterations, warmup),
        phase_prepare(transport, dbc, iterations, warmup),
        phase_execute(transport, dbc, iterations, warmup),
        phase_execute_param(transport, dbc, iterations, warmup),
        phase_fetch_page(transport, dbc, iterations, warmup),
        phase_getdata_small(transport, dbc, iterations, warmup),
        phase_getdata_small_steady(transport, dbc, scan_rows, iterations, warmup),
        phase_bindcol_small(transport, dbc, iterations, warmup),
        phase_bindcol_small_steady(transport, dbc, scan_rows, iterations, warmup),
        phase_catalog_tables(transport, dbc, iterations, warmup),
        phase_catalog_tables1000(transport, dbc, iterations, warmup),
        phase_info_dbms(transport, dbc, iterations, warmup),
        phase_wide_exec_direct(transport, dbc, iterations, warmup),
        phase_wide_info(transport, dbc, iterations, warmup),
        phase_columns200_fetch(transport, dbc, iterations, warmup),
        phase_env_parallel(transport, connection_text, iterations, warmup, environments),
        phase_calibrate_cpu("mock.calibrate.cpu", iterations, warmup),
    ];

    check(transport.disconnect(dbc), "SQLDisconnect (shared)");
    check(
        transport.free_handle(SQL_HANDLE_DBC, dbc),
        "SQLFreeHandle(DBC) (shared)",
    );
    check(
        transport.free_handle(SQL_HANDLE_ENV, shared_env),
        "SQLFreeHandle(ENV) (shared)",
    );

    debug_assert_eq!(phases.len(), PHASES.len());
    for (phase, expected) in phases.iter().zip(PHASES) {
        debug_assert_eq!(phase.name, expected);
    }
    phases
}

/// Re-run the named non-scan phases in the given order, each on a fresh
/// environment and connection, and return their fresh samples.
pub(crate) fn rerun(
    names: &[&str],
    transport: &dyn Transport,
    connection_text: &[u8],
    scan_rows: usize,
    iterations: usize,
    warmup: usize,
    environments: usize,
) -> Result<Vec<PhaseSamples>, String> {
    let mut phases = Vec::with_capacity(names.len());
    for &name in names {
        let phase = match name {
            "mock.env.handshake" => phase_handshake(transport, iterations, warmup),
            "mock.env.parallel" => {
                phase_env_parallel(transport, connection_text, iterations, warmup, environments)
            }
            "mock.calibrate.cpu" => phase_calibrate_cpu("mock.calibrate.cpu", iterations, warmup),
            "mock.connect" => {
                let env = alloc_env(transport);
                set_odbc3(transport, env);
                let phase = phase_connect(transport, env, connection_text, iterations, warmup);
                check(
                    transport.free_handle(SQL_HANDLE_ENV, env),
                    "SQLFreeHandle(ENV) (retry)",
                );
                phase
            }
            _ => {
                let env = alloc_env(transport);
                set_odbc3(transport, env);
                let dbc = alloc_dbc(transport, env);
                driver_connect(transport, dbc, connection_text);
                let phase = match name {
                    "mock.prepare" => phase_prepare(transport, dbc, iterations, warmup),
                    "mock.execute" => phase_execute(transport, dbc, iterations, warmup),
                    "mock.execute.param" => phase_execute_param(transport, dbc, iterations, warmup),
                    "mock.fetch.page" => phase_fetch_page(transport, dbc, iterations, warmup),
                    "mock.getdata.small" => phase_getdata_small(transport, dbc, iterations, warmup),
                    "mock.getdata.small.steady" => {
                        phase_getdata_small_steady(transport, dbc, scan_rows, iterations, warmup)
                    }
                    "mock.bindcol.small" => phase_bindcol_small(transport, dbc, iterations, warmup),
                    "mock.bindcol.small.steady" => {
                        phase_bindcol_small_steady(transport, dbc, scan_rows, iterations, warmup)
                    }
                    "mock.catalog.tables" => {
                        phase_catalog_tables(transport, dbc, iterations, warmup)
                    }
                    "mock.catalog.tables1000" => {
                        phase_catalog_tables1000(transport, dbc, iterations, warmup)
                    }
                    "mock.info.dbms" => phase_info_dbms(transport, dbc, iterations, warmup),
                    "mock.wide.exec_direct" => {
                        phase_wide_exec_direct(transport, dbc, iterations, warmup)
                    }
                    "mock.wide.info" => phase_wide_info(transport, dbc, iterations, warmup),
                    "mock.columns200.fetch" => {
                        phase_columns200_fetch(transport, dbc, iterations, warmup)
                    }
                    other => {
                        teardown(transport, env, dbc, "retry");
                        return Err(format!("unknown mock workload phase {other}"));
                    }
                };
                teardown(transport, env, dbc, "retry");
                phase
            }
        };
        phases.push(phase);
    }
    Ok(phases)
}

fn teardown(transport: &dyn Transport, env: SQLHENV, dbc: SQLHDBC, what: &str) {
    check(
        transport.disconnect(dbc),
        &format!("SQLDisconnect ({what})"),
    );
    check(
        transport.free_handle(SQL_HANDLE_DBC, dbc),
        &format!("SQLFreeHandle(DBC) ({what})"),
    );
    check(
        transport.free_handle(SQL_HANDLE_ENV, env),
        &format!("SQLFreeHandle(ENV) ({what})"),
    );
}

/// The unused type aliases keep the transport signatures self-documenting.
const _: fn(SQLCHAR) = |_| {};
const _: fn(SQLINTEGER) = |_| {};
const _: fn(SQLLEN) = |_| {};

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Mutex;

    use flex_odbc::odbc::{SQLUSMALLINT, SQLWCHAR};

    use super::*;

    /// Records the one `SQLDriverConnect` call the workload makes.
    #[derive(Default)]
    struct Recorder(Mutex<(Vec<u8>, SQLSMALLINT, SQLUSMALLINT)>);

    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    impl Transport for Recorder {
        fn driver_connect(
            &self,
            _dbc: SQLHDBC,
            text: *mut SQLCHAR,
            length: SQLSMALLINT,
            completion: SQLUSMALLINT,
        ) -> SQLRETURN {
            let mut units = 0usize;
            // SAFETY: `driver_connect` passes a NUL-terminated text buffer.
            while unsafe { *text.add(units) } != 0 {
                units += 1;
            }
            // SAFETY: the text buffer holds `units` bytes plus the terminator.
            let bytes = unsafe { std::slice::from_raw_parts(text, units + 1) }.to_vec();
            *self.0.lock().expect("the recorder lock") = (bytes, length, completion);
            SQL_SUCCESS
        }

        fn alloc_handle(
            &self,
            _handle_type: SQLSMALLINT,
            _input_handle: SQLHANDLE,
            _output_handle: *mut SQLHANDLE,
        ) -> SQLRETURN {
            unimplemented!()
        }
        fn free_handle(&self, _handle_type: SQLSMALLINT, _handle: SQLHANDLE) -> SQLRETURN {
            unimplemented!()
        }
        fn set_env_attr(
            &self,
            _env: SQLHENV,
            _attribute: SQLINTEGER,
            _value: SQLPOINTER,
            _string_length: SQLINTEGER,
        ) -> SQLRETURN {
            unimplemented!()
        }
        fn disconnect(&self, _dbc: SQLHDBC) -> SQLRETURN {
            unimplemented!()
        }
        fn prepare(&self, _stmt: SQLHSTMT, _text: *mut SQLCHAR, _length: SQLINTEGER) -> SQLRETURN {
            unimplemented!()
        }
        fn execute(&self, _stmt: SQLHSTMT) -> SQLRETURN {
            unimplemented!()
        }
        fn exec_direct(
            &self,
            _stmt: SQLHSTMT,
            _text: *mut SQLCHAR,
            _length: SQLINTEGER,
        ) -> SQLRETURN {
            unimplemented!()
        }
        fn exec_direct_w(
            &self,
            _stmt: SQLHSTMT,
            _text: *mut SQLWCHAR,
            _length: SQLINTEGER,
        ) -> SQLRETURN {
            unimplemented!()
        }
        fn fetch(&self, _stmt: SQLHSTMT) -> SQLRETURN {
            unimplemented!()
        }
        fn fetch_scroll(
            &self,
            _stmt: SQLHSTMT,
            _fetch_orientation: SQLSMALLINT,
            _fetch_offset: SQLLEN,
        ) -> SQLRETURN {
            unimplemented!()
        }
        fn set_stmt_attr(
            &self,
            _stmt: SQLHSTMT,
            _attribute: SQLINTEGER,
            _value: SQLPOINTER,
            _string_length: SQLINTEGER,
        ) -> SQLRETURN {
            unimplemented!()
        }
        #[allow(clippy::too_many_arguments)]
        fn bind_parameter(
            &self,
            _stmt: SQLHSTMT,
            _parameter_number: SQLUSMALLINT,
            _input_output_type: SQLSMALLINT,
            _value_type: SQLSMALLINT,
            _parameter_type: SQLSMALLINT,
            _column_size: flex_odbc::odbc::SQLULEN,
            _decimal_digits: SQLSMALLINT,
            _parameter_value: SQLPOINTER,
            _buffer_length: SQLLEN,
            _indicator: *mut SQLLEN,
        ) -> SQLRETURN {
            unimplemented!()
        }
        fn get_data(
            &self,
            _stmt: SQLHSTMT,
            _column: SQLUSMALLINT,
            _target_type: SQLSMALLINT,
            _target: SQLPOINTER,
            _buffer_length: SQLLEN,
            _indicator: *mut SQLLEN,
        ) -> SQLRETURN {
            unimplemented!()
        }
        fn bind_col(
            &self,
            _stmt: SQLHSTMT,
            _column: SQLUSMALLINT,
            _target_type: SQLSMALLINT,
            _target: SQLPOINTER,
            _buffer_length: SQLLEN,
            _indicator: *mut SQLLEN,
        ) -> SQLRETURN {
            unimplemented!()
        }
        fn tables(
            &self,
            _stmt: SQLHSTMT,
            _catalog: *mut SQLCHAR,
            _length1: SQLSMALLINT,
            _schema: *mut SQLCHAR,
            _length2: SQLSMALLINT,
            _table: *mut SQLCHAR,
            _length3: SQLSMALLINT,
            _table_type: *mut SQLCHAR,
            _length4: SQLSMALLINT,
        ) -> SQLRETURN {
            unimplemented!()
        }
        fn get_info(
            &self,
            _dbc: SQLHDBC,
            _info_type: SQLUSMALLINT,
            _value: SQLPOINTER,
            _buffer_length: SQLSMALLINT,
            _string_length: *mut SQLSMALLINT,
        ) -> SQLRETURN {
            unimplemented!()
        }
        fn get_info_w(
            &self,
            _dbc: SQLHDBC,
            _info_type: SQLUSMALLINT,
            _value: SQLPOINTER,
            _buffer_length: SQLSMALLINT,
            _string_length: *mut SQLSMALLINT,
        ) -> SQLRETURN {
            unimplemented!()
        }
        fn free_stmt(&self, _stmt: SQLHSTMT, _option: SQLUSMALLINT) -> SQLRETURN {
            unimplemented!()
        }
    }

    #[test]
    fn dm_connection_text() {
        assert_eq!(
            connection_text(&TransportChoice::Dm, Some("flex-odbc-perf Test")).as_slice(),
            b"DSN=flex-odbc-perf Test;\0"
        );
        assert_eq!(
            connection_text(&TransportChoice::Library, None).as_slice(),
            b"DSN=mock;\0"
        );
        assert_eq!(
            connection_text(&TransportChoice::Dll(PathBuf::from("driver.dll")), None).as_slice(),
            b"DSN=mock;\0"
        );

        // The phase tables and their order: 18 workload phases, 28 mock
        // phases, and the unchanged 12 sidecar phases.
        assert_eq!(PHASES.len(), 18);
        assert_eq!(crate::mock::PHASES.len(), 28);
        assert_eq!(crate::sidecar::PHASES.len(), 12);

        let recorder = Recorder::default();
        let text = connection_text(&TransportChoice::Dm, Some("perf"));
        driver_connect(&recorder, std::ptr::null_mut(), &text);
        let recorded = recorder.0.lock().expect("the recorder lock");
        let (ref bytes, length, completion) = *recorded;
        assert_eq!(bytes.as_slice(), b"DSN=perf;\0");
        assert_eq!(length, SQL_NTS);
        assert_eq!(completion, SQL_DRIVER_NOPROMPT);
    }

    #[test]
    fn steady_state_window_math() {
        for scan_rows in [100, 250, 1_000_000] {
            let window = steady_window(scan_rows);
            assert_eq!(window.head, 50);
            assert_eq!(window.rows_timed, 50);
            assert_eq!(window.timed_rows(), 51..=100);
        }

        let window = steady_window(50);
        assert_eq!(window.head, 49);
        assert_eq!(window.rows_timed, 1);
        assert_eq!(window.timed_rows(), 50..=50);

        let window = steady_window(10);
        assert_eq!(window.head, 9);
        assert_eq!(window.rows_timed, 1);
        assert_eq!(window.timed_rows(), 10..=10);

        let window = steady_window(1);
        assert_eq!(window.head, 0);
        assert_eq!(window.rows_timed, 1);
        assert_eq!(window.timed_rows(), 1..=1);

        for scan_rows in 1..=1_000 {
            assert!(steady_window(scan_rows).rows_timed >= 1);
        }
    }
}
