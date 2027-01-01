//! The two PRF015 conversion phases: a full mixed-type fact query read with
//! non-default `SQLGetData` targets, and one page of bound conversion.
//!
//! Both phases allocate their own environment, connection, and statement
//! outside every clock, honor `--iterations`/`--warmup`, and record one sample
//! per iteration with no per-call clocks.

use flex_odbc::odbc::convert::types::{SQL_C_CHAR, SQL_C_DOUBLE, SQL_C_SLONG, SQL_C_WCHAR};
use flex_odbc::odbc::{
    SQL_HANDLE_DBC, SQL_HANDLE_ENV, SQL_NTS, SQLHDBC, SQLHENV, SQLHSTMT, SQLLEN, SQLPOINTER,
    SQLSMALLINT,
};

use super::client::Transport;
use super::result::{PAGE_SIZE, QUERY_CONVERT};
use super::workload::{
    alloc_dbc, alloc_env, alloc_stmt, check, close_cursor, driver_connect, free_stmt_handle,
    measure, prepare, set_odbc3,
};
use crate::report::PhaseSamples;

/// The two conversion phase names, in report order.
pub const PHASES: [&str; 2] = ["mock.convert.query", "mock.convert.page"];

/// One `SQLBindCol`/`SQLGetData` target: column, C type, buffer, length.
type Target = (u16, SQLSMALLINT, SQLPOINTER, SQLLEN);

/// The sixteen PRF015 C-target buffers and their indicators.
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
            promo_id: [0; 4],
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

    fn targets(&mut self) -> [Target; 16] {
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

    /// Bind the sixteen columns once; the bindings survive execute/close.
    fn bind(&mut self, transport: &dyn Transport, stmt: SQLHSTMT) {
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

    /// Read the sixteen columns of the positioned row with the getdata targets.
    fn read(&mut self, transport: &dyn Transport, stmt: SQLHSTMT) {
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
}

fn connect(transport: &dyn Transport, connection_text: &[u8]) -> (SQLHENV, SQLHDBC) {
    let env = alloc_env(transport);
    set_odbc3(transport, env);
    let dbc = alloc_dbc(transport, env);
    driver_connect(transport, dbc, connection_text);
    (env, dbc)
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

fn convert_query(
    transport: &dyn Transport,
    connection_text: &[u8],
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let (env, dbc) = connect(transport, connection_text);
    let stmt = alloc_stmt(transport, dbc);
    let mut query = QUERY_CONVERT.as_bytes().to_vec();
    query.push(0);
    let mut buffers = ConvertBuffers::new();
    let samples = measure(
        iterations,
        warmup,
        || close_cursor(transport, stmt),
        || {
            check(
                transport.exec_direct(stmt, query.as_mut_ptr(), i32::from(SQL_NTS)),
                "SQLExecDirect (perf_convert)",
            );
            for _ in 0..PAGE_SIZE {
                check(transport.fetch(stmt), "SQLFetch (perf_convert)");
                buffers.read(transport, stmt);
            }
        },
    );
    free_stmt_handle(transport, stmt);
    teardown(transport, env, dbc, "convert query");
    PhaseSamples {
        name: "mock.convert.query",
        samples,
    }
}

fn convert_page(
    transport: &dyn Transport,
    connection_text: &[u8],
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let (env, dbc) = connect(transport, connection_text);
    let stmt = alloc_stmt(transport, dbc);
    let mut query = QUERY_CONVERT.as_bytes().to_vec();
    query.push(0);
    prepare(transport, stmt, &mut query);
    let mut buffers = ConvertBuffers::new();
    buffers.bind(transport, stmt);
    let samples = measure(
        iterations,
        warmup,
        || {
            close_cursor(transport, stmt);
            check(transport.execute(stmt), "SQLExecute (perf_convert)");
        },
        || {
            for _ in 0..PAGE_SIZE {
                check(transport.fetch(stmt), "SQLFetch (perf_convert page)");
            }
        },
    );
    free_stmt_handle(transport, stmt);
    teardown(transport, env, dbc, "convert page");
    PhaseSamples {
        name: "mock.convert.page",
        samples,
    }
}

/// Run the two conversion phases in report order on fresh connections.
pub fn run(
    transport: &dyn Transport,
    connection_text: &[u8],
    iterations: usize,
    warmup: usize,
) -> Vec<PhaseSamples> {
    let phases = vec![
        convert_query(transport, connection_text, iterations, warmup),
        convert_page(transport, connection_text, iterations, warmup),
    ];
    debug_assert_eq!(phases.len(), PHASES.len());
    for (phase, expected) in phases.iter().zip(PHASES) {
        debug_assert_eq!(phase.name, expected);
    }
    phases
}

/// Re-run the named conversion phases in the given order on fresh connections.
pub(crate) fn rerun(
    names: &[&str],
    transport: &dyn Transport,
    connection_text: &[u8],
    iterations: usize,
    warmup: usize,
) -> Result<Vec<PhaseSamples>, String> {
    let mut phases = Vec::with_capacity(names.len());
    for &name in names {
        phases.push(match name {
            "mock.convert.query" => convert_query(transport, connection_text, iterations, warmup),
            "mock.convert.page" => convert_page(transport, connection_text, iterations, warmup),
            other => return Err(format!("unknown mock convert phase {other}")),
        });
    }
    Ok(phases)
}

#[cfg(test)]
mod tests {
    use super::PHASES;

    const ALL: [&str; 28] = [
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

    #[test]
    fn convert_phase_names() {
        assert_eq!(PHASES, ["mock.convert.query", "mock.convert.page"]);
        assert_eq!(crate::mock::PHASES.len(), 28);
        assert_eq!(crate::mock::PHASES, ALL);
    }
}
