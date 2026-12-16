//! The four scan phases. Each variant executes `select n from perf_scan`
//! once; the scan ignores `--iterations` and `--warmup`.

use std::time::Instant;

use flex_odbc::odbc::{SQLHDBC, SQLHSTMT};

use super::client::Transport;
use super::result::SCAN_PAGE_ROWS;
use super::workload::{
    Buffers, alloc_dbc, alloc_env, alloc_stmt, check, driver_connect, free_stmt_handle, prepare,
    set_odbc3,
};
use crate::report::PhaseSamples;

/// The four scan phase names, in report order.
pub const PHASES: [&str; 4] = [
    "mock.scan.getdata.call",
    "mock.scan.getdata.page",
    "mock.scan.bindcol.call",
    "mock.scan.bindcol.page",
];

const SCAN_QUERY: &str = "select n from perf_scan\0";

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

fn scan_getdata_page(transport: &dyn Transport, dbc: SQLHDBC, scan_rows: usize) -> PhaseSamples {
    let stmt = prepare_scan(transport, dbc);
    let mut buffers = Buffers::new();
    let pages = page_count(scan_rows);
    let mut samples = Vec::with_capacity(pages);
    for page in 0..pages {
        let start = Instant::now();
        for _ in 0..rows_in_page(page, scan_rows) {
            check(transport.fetch(stmt), "SQLFetch (scan getdata page)");
            buffers.read_cells(transport, stmt);
        }
        samples.push(start.elapsed().as_nanos() as u64);
    }
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.scan.getdata.page",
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

fn scan_bindcol_page(transport: &dyn Transport, dbc: SQLHDBC, scan_rows: usize) -> PhaseSamples {
    let stmt = prepare_scan(transport, dbc);
    let mut buffers = Buffers::new();
    buffers.bind_all(transport, stmt);
    let pages = page_count(scan_rows);
    let mut samples = Vec::with_capacity(pages);
    for page in 0..pages {
        let start = Instant::now();
        for _ in 0..rows_in_page(page, scan_rows) {
            check(transport.fetch(stmt), "SQLFetch (scan bindcol page)");
        }
        samples.push(start.elapsed().as_nanos() as u64);
    }
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.scan.bindcol.page",
        samples,
    }
}

/// Run the four scan phases in report order on a fresh connection.
pub fn run(
    transport: &dyn Transport,
    connection_text: &[u8],
    scan_rows: usize,
) -> Vec<PhaseSamples> {
    let env = alloc_env(transport);
    set_odbc3(transport, env);
    let dbc = alloc_dbc(transport, env);
    driver_connect(transport, dbc, connection_text);

    let phases = vec![
        scan_getdata_call(transport, dbc, scan_rows),
        scan_getdata_page(transport, dbc, scan_rows),
        scan_bindcol_call(transport, dbc, scan_rows),
        scan_bindcol_page(transport, dbc, scan_rows),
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

/// The expected sample counts for a scan of `scan_rows` rows.
pub fn expected_counts(scan_rows: usize) -> [usize; 4] {
    let pages = page_count(scan_rows);
    [scan_rows * 8, pages, scan_rows, pages]
}

#[cfg(test)]
mod tests {
    use super::{expected_counts, rows_in_page};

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
}
