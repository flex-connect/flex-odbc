//! The four scan phases and the two block-cursor phases. Each scan variant
//! executes `select n from perf_scan` once; the scan ignores `--iterations`
//! and `--warmup`. The block phases are non-scan and honor both.

use std::time::Instant;

use flex_odbc::odbc::convert::types::{
    SQL_C_BIT, SQL_C_CHAR, SQL_C_DOUBLE, SQL_C_SLONG, SQL_C_TYPE_TIMESTAMP, SQL_C_WCHAR,
};
use flex_odbc::odbc::{
    SQL_ATTR_ROW_ARRAY_SIZE, SQL_ATTR_ROW_BIND_TYPE, SQL_ATTR_ROW_STATUS_PTR,
    SQL_ATTR_ROWS_FETCHED_PTR, SQL_BIND_BY_COLUMN, SQL_FETCH_NEXT, SQL_ROW_NOROW, SQL_ROW_SUCCESS,
    SQLHDBC, SQLHENV, SQLHSTMT, SQLLEN, SQLPOINTER, SQLSMALLINT, SQLULEN, SQLUSMALLINT,
};

use super::client::Transport;
use super::result::SCAN_PAGE_ROWS;
use super::workload::{
    Buffers, alloc_dbc, alloc_env, alloc_stmt, check, driver_connect, free_stmt_handle, measure,
    prepare, set_odbc3,
};
use crate::local::TimestampStruct;
use crate::report::PhaseSamples;

/// The six scan and block phase names, in report order.
pub const PHASES: [&str; 6] = [
    "mock.scan.getdata.call",
    "mock.scan.getdata.page100",
    "mock.scan.bindcol.call",
    "mock.scan.bindcol.page100",
    "mock.block.fetch",
    "mock.block.fetch_scroll",
];

const SCAN_QUERY: &str = "select n from perf_scan\0";
const BLOCK_ROWSET: usize = 10;
const BLOCK_ROWS: usize = 100;

fn prepare_scan(transport: &dyn Transport, dbc: SQLHDBC) -> SQLHSTMT {
    let stmt = alloc_stmt(transport, dbc);
    let mut text = SCAN_QUERY.as_bytes().to_vec();
    prepare(transport, stmt, &mut text);
    check(transport.execute(stmt), "SQLExecute (perf_scan)");
    stmt
}

fn page_count(scan_rows: usize) -> usize {
    scan_rows.div_ceil(SCAN_PAGE_ROWS)
}

fn rows_in_page(page: usize, scan_rows: usize) -> usize {
    let first = page * SCAN_PAGE_ROWS + 1;
    let remaining = scan_rows.saturating_sub(first - 1);
    remaining.min(SCAN_PAGE_ROWS)
}

fn block_calls(scan_rows: usize) -> usize {
    scan_rows.min(BLOCK_ROWS).div_ceil(BLOCK_ROWSET)
}

fn scan_getdata_call(transport: &dyn Transport, dbc: SQLHDBC, scan_rows: usize) -> PhaseSamples {
    let stmt = prepare_scan(transport, dbc);
    let mut buffers = Buffers::new();
    let mut samples = Vec::with_capacity(scan_rows.saturating_mul(8));
    for _ in 0..scan_rows {
        check(transport.fetch(stmt), "SQLFetch (scan getdata)");
        buffers.timed_getdata(transport, stmt, &mut samples);
    }
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.scan.getdata.call",
        samples,
    }
}

fn scan_getdata_page100(transport: &dyn Transport, dbc: SQLHDBC, scan_rows: usize) -> PhaseSamples {
    let stmt = prepare_scan(transport, dbc);
    let mut buffers = Buffers::new();
    let pages = page_count(scan_rows);
    let mut samples = Vec::with_capacity(pages);
    for page in 0..pages {
        let mut elapsed = 0u64;
        for _ in 0..rows_in_page(page, scan_rows) {
            // The advancing fetch runs outside the clock.
            check(transport.fetch(stmt), "SQLFetch (scan getdata page100)");
            let start = Instant::now();
            buffers.read_cells(transport, stmt);
            elapsed += start.elapsed().as_nanos() as u64;
        }
        samples.push(elapsed);
    }
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.scan.getdata.page100",
        samples,
    }
}

fn scan_bindcol_call(transport: &dyn Transport, dbc: SQLHDBC, scan_rows: usize) -> PhaseSamples {
    let stmt = prepare_scan(transport, dbc);
    let mut buffers = Buffers::new();
    buffers.bind_all(transport, stmt);
    let mut samples = Vec::with_capacity(scan_rows);
    for _ in 0..scan_rows {
        let start = Instant::now();
        let code = transport.fetch(stmt);
        samples.push(start.elapsed().as_nanos() as u64);
        check(code, "SQLFetch (scan bindcol)");
    }
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.scan.bindcol.call",
        samples,
    }
}

fn scan_bindcol_page100(transport: &dyn Transport, dbc: SQLHDBC, scan_rows: usize) -> PhaseSamples {
    let stmt = prepare_scan(transport, dbc);
    let mut buffers = Buffers::new();
    buffers.bind_all(transport, stmt);
    let pages = page_count(scan_rows);
    let mut samples = Vec::with_capacity(pages);
    for page in 0..pages {
        let start = Instant::now();
        for _ in 0..rows_in_page(page, scan_rows) {
            check(transport.fetch(stmt), "SQLFetch (scan bindcol page100)");
        }
        samples.push(start.elapsed().as_nanos() as u64);
    }
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.scan.bindcol.page100",
        samples,
    }
}

/// The column-wise array buffers for the block-cursor phases.
struct BlockBuffers {
    varchar: [[u8; 64]; BLOCK_ROWSET],
    wvarchar: [[u8; 64]; BLOCK_ROWSET],
    bit: [u8; BLOCK_ROWSET],
    decimal: [[u8; 8]; BLOCK_ROWSET],
    integer: [[u8; 4]; BLOCK_ROWSET],
    double: [[u8; 8]; BLOCK_ROWSET],
    timestamp: [TimestampStruct; BLOCK_ROWSET],
    binary: [[u8; 16]; BLOCK_ROWSET],
    indicators: [[SQLLEN; BLOCK_ROWSET]; 8],
    status: [SQLUSMALLINT; BLOCK_ROWSET],
    rows_fetched: SQLULEN,
}

impl BlockBuffers {
    fn new() -> Self {
        Self {
            varchar: [[0; 64]; BLOCK_ROWSET],
            wvarchar: [[0; 64]; BLOCK_ROWSET],
            bit: [0; BLOCK_ROWSET],
            decimal: [[0; 8]; BLOCK_ROWSET],
            integer: [[0; 4]; BLOCK_ROWSET],
            double: [[0; 8]; BLOCK_ROWSET],
            timestamp: std::array::from_fn(|_| TimestampStruct::default()),
            binary: [[0; 16]; BLOCK_ROWSET],
            indicators: [[0; BLOCK_ROWSET]; 8],
            status: [0; BLOCK_ROWSET],
            rows_fetched: 0,
        }
    }

    /// Set the block attributes and bind the eight columns column-wise.
    fn configure(&mut self, transport: &dyn Transport, stmt: SQLHSTMT) {
        check(
            transport.set_stmt_attr(
                stmt,
                SQL_ATTR_ROW_BIND_TYPE,
                SQL_BIND_BY_COLUMN as SQLPOINTER,
                0,
            ),
            "SQLSetStmtAttr(SQL_ATTR_ROW_BIND_TYPE)",
        );
        check(
            transport.set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, BLOCK_ROWSET as SQLPOINTER, 0),
            "SQLSetStmtAttr(SQL_ATTR_ROW_ARRAY_SIZE)",
        );
        check(
            transport.set_stmt_attr(
                stmt,
                SQL_ATTR_ROW_STATUS_PTR,
                self.status.as_mut_ptr().cast(),
                0,
            ),
            "SQLSetStmtAttr(SQL_ATTR_ROW_STATUS_PTR)",
        );
        check(
            transport.set_stmt_attr(
                stmt,
                SQL_ATTR_ROWS_FETCHED_PTR,
                std::ptr::addr_of_mut!(self.rows_fetched).cast(),
                0,
            ),
            "SQLSetStmtAttr(SQL_ATTR_ROWS_FETCHED_PTR)",
        );

        let bindings: [(u16, SQLSMALLINT, SQLPOINTER, SQLLEN); 8] = [
            (1, SQL_C_CHAR, self.varchar.as_mut_ptr().cast(), 64),
            (2, SQL_C_WCHAR, self.wvarchar.as_mut_ptr().cast(), 64),
            (3, SQL_C_BIT, self.bit.as_mut_ptr().cast(), 1),
            (4, SQL_C_DOUBLE, self.decimal.as_mut_ptr().cast(), 8),
            (5, SQL_C_SLONG, self.integer.as_mut_ptr().cast(), 4),
            (6, SQL_C_DOUBLE, self.double.as_mut_ptr().cast(), 8),
            (
                7,
                SQL_C_TYPE_TIMESTAMP,
                self.timestamp.as_mut_ptr().cast(),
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
                    self.indicators[index].as_mut_ptr(),
                ),
                "SQLBindCol (block)",
            );
        }
    }
}

fn block_phase(
    name: &'static str,
    scroll: bool,
    transport: &dyn Transport,
    dbc: SQLHDBC,
    scan_rows: usize,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let stmt = alloc_stmt(transport, dbc);
    let mut buffers = BlockBuffers::new();
    buffers.configure(transport, stmt);
    let rows = scan_rows.min(BLOCK_ROWS);
    let mut text = SCAN_QUERY.as_bytes().to_vec();
    prepare(transport, stmt, &mut text);
    let calls = block_calls(scan_rows);
    // Read the bound outputs through a raw pointer so no Rust reference is
    // active while the host writes the addresses `SQLBindCol` and the rowset
    // attributes stored.
    let buffers_ptr = std::ptr::addr_of_mut!(buffers);
    let samples = measure(
        iterations,
        warmup,
        || {
            check(
                transport.free_stmt(stmt, flex_odbc::odbc::SQL_CLOSE),
                "SQLFreeStmt(SQL_CLOSE) (block)",
            );
            check(transport.execute(stmt), "SQLExecute (block)");
        },
        || {
            for call in 0..calls {
                let code = if scroll {
                    transport.fetch_scroll(stmt, SQL_FETCH_NEXT, 0)
                } else {
                    transport.fetch(stmt)
                };
                check(code, name);
                let valid = rows.saturating_sub(call * BLOCK_ROWSET).min(BLOCK_ROWSET);
                // SAFETY: `buffers_ptr` points at the live bound buffers and
                // the fetch has returned before these raw reads.
                let rows_fetched = unsafe { (*buffers_ptr).rows_fetched };
                assert_eq!(rows_fetched, valid, "{name} rows fetched");
                for index in 0..BLOCK_ROWSET {
                    // SAFETY: as above.
                    let status = unsafe { std::ptr::addr_of!((*buffers_ptr).status[index]).read() };
                    let expected = if index < valid {
                        SQL_ROW_SUCCESS
                    } else {
                        SQL_ROW_NOROW
                    };
                    assert_eq!(status, expected, "{name} status {index}");
                }
                if call == 0 {
                    // SAFETY: as above.
                    let indicator =
                        unsafe { std::ptr::addr_of!((*buffers_ptr).indicators[4][0]).read() };
                    // SAFETY: as above.
                    let integer = unsafe { std::ptr::addr_of!((*buffers_ptr).integer[0]).read() };
                    assert_eq!(indicator, 4, "{name} integer indicator");
                    assert_eq!(i32::from_ne_bytes(integer), 1, "{name} integer row 1");
                }
            }
        },
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples { name, samples }
}

/// Run the four scan phases and two block phases in report order on a fresh
/// connection.
pub fn run(
    transport: &dyn Transport,
    connection_text: &[u8],
    scan_rows: usize,
    iterations: usize,
    warmup: usize,
) -> Vec<PhaseSamples> {
    let env = alloc_env(transport);
    set_odbc3(transport, env);
    let dbc = alloc_dbc(transport, env);
    driver_connect(transport, dbc, connection_text);

    let phases = vec![
        scan_getdata_call(transport, dbc, scan_rows),
        scan_getdata_page100(transport, dbc, scan_rows),
        scan_bindcol_call(transport, dbc, scan_rows),
        scan_bindcol_page100(transport, dbc, scan_rows),
        block_phase(
            "mock.block.fetch",
            false,
            transport,
            dbc,
            scan_rows,
            iterations,
            warmup,
        ),
        block_phase(
            "mock.block.fetch_scroll",
            true,
            transport,
            dbc,
            scan_rows,
            iterations,
            warmup,
        ),
    ];

    check(transport.disconnect(dbc), "SQLDisconnect (scan)");
    check(
        transport.free_handle(flex_odbc::odbc::SQL_HANDLE_DBC, dbc),
        "SQLFreeHandle(DBC) (scan)",
    );
    check(
        transport.free_handle(flex_odbc::odbc::SQL_HANDLE_ENV, env),
        "SQLFreeHandle(ENV) (scan)",
    );

    debug_assert_eq!(phases.len(), PHASES.len());
    for (phase, expected) in phases.iter().zip(PHASES) {
        debug_assert_eq!(phase.name, expected);
    }
    phases
}

/// Re-run the named scan and block phases in the given order, each on a fresh
/// connection.
pub(crate) fn rerun(
    names: &[&str],
    transport: &dyn Transport,
    connection_text: &[u8],
    scan_rows: usize,
    iterations: usize,
    warmup: usize,
) -> Result<Vec<PhaseSamples>, String> {
    let mut phases = Vec::with_capacity(names.len());
    for &name in names {
        let env = alloc_env(transport);
        set_odbc3(transport, env);
        let dbc = alloc_dbc(transport, env);
        driver_connect(transport, dbc, connection_text);
        let phase = match name {
            "mock.scan.getdata.call" => scan_getdata_call(transport, dbc, scan_rows),
            "mock.scan.getdata.page100" => scan_getdata_page100(transport, dbc, scan_rows),
            "mock.scan.bindcol.call" => scan_bindcol_call(transport, dbc, scan_rows),
            "mock.scan.bindcol.page100" => scan_bindcol_page100(transport, dbc, scan_rows),
            "mock.block.fetch" => block_phase(
                "mock.block.fetch",
                false,
                transport,
                dbc,
                scan_rows,
                iterations,
                warmup,
            ),
            "mock.block.fetch_scroll" => block_phase(
                "mock.block.fetch_scroll",
                true,
                transport,
                dbc,
                scan_rows,
                iterations,
                warmup,
            ),
            other => {
                teardown(transport, env, dbc, "retry scan");
                return Err(format!("unknown mock scan phase {other}"));
            }
        };
        teardown(transport, env, dbc, "retry scan");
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
        transport.free_handle(flex_odbc::odbc::SQL_HANDLE_DBC, dbc),
        &format!("SQLFreeHandle(DBC) ({what})"),
    );
    check(
        transport.free_handle(flex_odbc::odbc::SQL_HANDLE_ENV, env),
        &format!("SQLFreeHandle(ENV) ({what})"),
    );
}

/// The expected sample counts for a scan of `scan_rows` rows.
pub fn expected_counts(scan_rows: usize) -> [usize; 4] {
    let pages = page_count(scan_rows);
    [scan_rows * 8, pages, scan_rows, pages]
}

#[cfg(test)]
mod tests {
    use super::{block_calls, expected_counts, rows_in_page};

    #[test]
    fn counts_match_the_spec() {
        assert_eq!(expected_counts(250), [2000, 3, 250, 3]);
        assert_eq!(expected_counts(1), [8, 1, 1, 1]);
        assert_eq!(expected_counts(100), [800, 1, 100, 1]);
    }

    #[test]
    fn last_page_is_short() {
        assert_eq!(rows_in_page(0, 250), 100);
        assert_eq!(rows_in_page(1, 250), 100);
        assert_eq!(rows_in_page(2, 250), 50);
        assert_eq!(rows_in_page(0, 1), 1);
    }

    #[test]
    fn block_calls_cover_the_window() {
        assert_eq!(block_calls(250), 10);
        assert_eq!(block_calls(100), 10);
        assert_eq!(block_calls(95), 10);
        assert_eq!(block_calls(1), 1);
    }
}
