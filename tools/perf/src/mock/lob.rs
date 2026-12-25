//! The two P9 LOB phases. Each variant executes `select lob from perf_lob`
//! once and streams every row with `SQLGetData`; the host's byte-bounded page
//! keeps one page under the 64 MiB transport bound.

use std::time::Instant;

use flex_odbc::odbc::{
    SQL_C_CHAR, SQL_NO_DATA, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQLHDBC, SQLHENV, SQLHSTMT,
    SQLLEN, SQLPOINTER,
};

use super::client::Transport;
use super::result::{LOB_ROW_BYTES, LOB_ROWS};
use super::workload::{
    alloc_dbc, alloc_env, alloc_stmt, check, driver_connect, free_stmt_handle, prepare, set_odbc3,
};
use crate::report::PhaseSamples;

/// The two LOB phase names, in report order.
pub const PHASES: [&str; 2] = ["mock.lob.getdata.page", "mock.lob.getdata.call"];

/// The rows one page sample covers. Twenty 200,000-byte rows are just under
/// the host's 4 MiB page bound, so one sample is one page round trip.
pub const LOB_PAGE_ROWS: usize = 20;

/// The `SQLGetData` target buffer; a 200,000-byte value needs four reads.
pub const LOB_READ_BYTES: usize = 65_536;

const LOB_QUERY: &str = "select lob from perf_lob\0";

fn prepare_lob(transport: &dyn Transport, dbc: SQLHDBC) -> SQLHSTMT {
    let stmt = alloc_stmt(transport, dbc);
    let mut text = LOB_QUERY.as_bytes().to_vec();
    prepare(transport, stmt, &mut text);
    check(transport.execute(stmt), "SQLExecute (perf_lob)");
    stmt
}

/// The `SQLGetData` calls one 200,000-byte value takes: three full
/// `LOB_READ_BYTES - 1` parts and the remainder.
pub fn calls_per_row() -> usize {
    LOB_ROW_BYTES.div_ceil(LOB_READ_BYTES - 1)
}

fn page_count() -> usize {
    LOB_ROWS.div_ceil(LOB_PAGE_ROWS)
}

fn rows_in_page(page: usize) -> usize {
    let first = page * LOB_PAGE_ROWS + 1;
    let remaining = LOB_ROWS.saturating_sub(first - 1);
    remaining.min(LOB_PAGE_ROWS)
}

/// Stream one positioned row's LOB value in `LOB_READ_BYTES` parts. Each
/// data-bearing call is timed into `samples` when it is given; the terminating
/// `SQL_NO_DATA` call is not a sample.
#[allow(clippy::panic)]
// A failed ODBC call aborts the phase run; `capture_panic` turns it into an
// error message and exit 1.
fn read_row(
    transport: &dyn Transport,
    stmt: SQLHSTMT,
    buffer: &mut [u8],
    indicator: &mut SQLLEN,
    mut samples: Option<&mut Vec<u64>>,
) {
    let target: SQLPOINTER = buffer.as_mut_ptr().cast();
    let length = buffer.len() as SQLLEN;
    loop {
        let start = Instant::now();
        let code = transport.get_data(stmt, 1, SQL_C_CHAR, target, length, indicator);
        let elapsed = start.elapsed().as_nanos() as u64;
        match code {
            SQL_SUCCESS | SQL_SUCCESS_WITH_INFO => {
                if let Some(samples) = samples.as_deref_mut() {
                    samples.push(elapsed);
                }
            }
            SQL_NO_DATA => break,
            other => panic!("SQLGetData (perf_lob) returned {other}"),
        }
    }
}

fn fetch_row(transport: &dyn Transport, stmt: SQLHSTMT, what: &str) {
    check(transport.fetch(stmt), what);
}

fn lob_getdata_call(transport: &dyn Transport, dbc: SQLHDBC) -> PhaseSamples {
    let stmt = prepare_lob(transport, dbc);
    let mut buffer = vec![0u8; LOB_READ_BYTES];
    let mut indicator = 0;
    let mut samples = Vec::with_capacity(LOB_ROWS * calls_per_row());
    for _ in 0..LOB_ROWS {
        fetch_row(transport, stmt, "SQLFetch (perf_lob getdata call)");
        read_row(
            transport,
            stmt,
            &mut buffer,
            &mut indicator,
            Some(&mut samples),
        );
    }
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.lob.getdata.call",
        samples,
    }
}

fn lob_getdata_page(transport: &dyn Transport, dbc: SQLHDBC) -> PhaseSamples {
    let stmt = prepare_lob(transport, dbc);
    let mut buffer = vec![0u8; LOB_READ_BYTES];
    let mut indicator = 0;
    let mut samples = Vec::with_capacity(page_count());
    for page in 0..page_count() {
        let start = Instant::now();
        for _ in 0..rows_in_page(page) {
            fetch_row(transport, stmt, "SQLFetch (perf_lob getdata page)");
            read_row(transport, stmt, &mut buffer, &mut indicator, None);
        }
        samples.push(start.elapsed().as_nanos() as u64);
    }
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "mock.lob.getdata.page",
        samples,
    }
}

/// Run the two LOB phases in report order on a fresh connection.
pub fn run(transport: &dyn Transport, connection_text: &[u8]) -> Vec<PhaseSamples> {
    let env = alloc_env(transport);
    set_odbc3(transport, env);
    let dbc = alloc_dbc(transport, env);
    driver_connect(transport, dbc, connection_text);

    let phases = vec![
        lob_getdata_page(transport, dbc),
        lob_getdata_call(transport, dbc),
    ];

    check(transport.disconnect(dbc), "SQLDisconnect (perf_lob)");
    check(
        transport.free_handle(flex_odbc::odbc::SQL_HANDLE_DBC, dbc),
        "SQLFreeHandle(DBC) (perf_lob)",
    );
    check(
        transport.free_handle(flex_odbc::odbc::SQL_HANDLE_ENV, env),
        "SQLFreeHandle(ENV) (perf_lob)",
    );

    debug_assert_eq!(phases.len(), PHASES.len());
    for (phase, expected) in phases.iter().zip(PHASES) {
        debug_assert_eq!(phase.name, expected);
    }
    phases
}

/// Re-run the named LOB phases in the given order, each on a fresh connection.
pub(crate) fn rerun(
    names: &[&str],
    transport: &dyn Transport,
    connection_text: &[u8],
) -> Result<Vec<PhaseSamples>, String> {
    let mut phases = Vec::with_capacity(names.len());
    for &name in names {
        let env = alloc_env(transport);
        set_odbc3(transport, env);
        let dbc = alloc_dbc(transport, env);
        driver_connect(transport, dbc, connection_text);
        let phase = match name {
            "mock.lob.getdata.page" => lob_getdata_page(transport, dbc),
            "mock.lob.getdata.call" => lob_getdata_call(transport, dbc),
            other => {
                teardown(transport, env, dbc, "retry lob");
                return Err(format!("unknown mock lob phase {other}"));
            }
        };
        teardown(transport, env, dbc, "retry lob");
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

/// The expected sample counts: one per page, and one per data-bearing
/// `SQLGetData` call.
pub fn expected_counts() -> [usize; 2] {
    [page_count(), LOB_ROWS * calls_per_row()]
}

#[cfg(test)]
mod tests {
    use super::{LOB_PAGE_ROWS, LOB_READ_BYTES, calls_per_row, expected_counts, rows_in_page};
    use crate::mock::result::{LOB_ROW_BYTES, LOB_ROWS};

    #[test]
    fn counts_match_the_spec() {
        assert_eq!(LOB_ROW_BYTES, 200_000);
        const { assert!(LOB_ROWS >= 600, "the spec requires at least 600 rows") };
        assert_eq!(calls_per_row(), 4);
        assert_eq!(expected_counts(), [30, 2_400]);
        assert_eq!(LOB_READ_BYTES - 1, 65_535);
    }

    #[test]
    fn the_last_page_is_bounded_by_the_rows_left() {
        assert_eq!(rows_in_page(0), LOB_PAGE_ROWS);
        assert_eq!(rows_in_page(29), 20);
        assert_eq!(rows_in_page(30), 0);
    }
}
