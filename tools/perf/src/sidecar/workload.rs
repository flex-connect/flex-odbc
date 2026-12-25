//! The twelve sidecar phases: environment lifecycle, connect, prepare/execute,
//! the per-row `SQLGetData` and bound-fetch variants, catalog, info, wide
//! entrypoints, N independent environments, and the host-side calibration.
//!
//! The workload drives the Java/H2 sample's two customers queries; the
//! perf-owned `--serve` sidecar answers the same queries for the tests.

use flex_odbc::odbc::convert::types::{
    SQL_C_BIT, SQL_C_CHAR, SQL_C_DOUBLE, SQL_C_SLONG, SQL_C_TYPE_TIMESTAMP, SQL_C_WCHAR,
};
use flex_odbc::odbc::{
    SQL_DBMS_NAME, SQL_HANDLE_DBC, SQL_HANDLE_ENV, SQL_NTS, SQLHDBC, SQLHENV, SQLHSTMT, SQLLEN,
    SQLPOINTER, SQLSMALLINT,
};

use crate::local::TimestampStruct;
use crate::mock::client::Transport;
use crate::mock::workload::{
    alloc_dbc, alloc_env, alloc_stmt, check, close_cursor, driver_connect, free_stmt_handle,
    measure, phase_calibrate_cpu, prepare, set_odbc3,
};
use crate::report::PhaseSamples;

/// The twelve sidecar phase names, in report order.
pub const PHASES: [&str; 12] = [
    "sidecar.env.handshake",
    "sidecar.connect",
    "sidecar.prepare",
    "sidecar.execute",
    "sidecar.getdata.row",
    "sidecar.bindcol.row",
    "sidecar.catalog.tables",
    "sidecar.info.dbms",
    "sidecar.wide.exec_direct",
    "sidecar.wide.info",
    "sidecar.env.parallel",
    "sidecar.calibrate.cpu",
];

const SMALL_QUERY: &str = "select customer_id from customers order by customer_id\0";
const ROW_QUERY: &str = "select customer_id, name, country, created_at, credit_limit, active, rating \
from customers order by customer_id\0";

/// The seven C-target buffers and indicators shared by the getdata and
/// bindcol variants.
struct RowBuffers {
    customer_id: [u8; 4],
    name: [u8; 64],
    country: [u8; 64],
    created_at: TimestampStruct,
    credit_limit: [u8; 8],
    active: [u8; 1],
    rating: [u8; 8],
    indicators: [SQLLEN; 7],
}

impl RowBuffers {
    fn new() -> Self {
        Self {
            customer_id: [0; 4],
            name: [0; 64],
            country: [0; 64],
            created_at: TimestampStruct::default(),
            credit_limit: [0; 8],
            active: [0; 1],
            rating: [0; 8],
            indicators: [0; 7],
        }
    }

    /// Bind the seven columns once; the bindings survive execute/close.
    fn bind_all(&mut self, transport: &dyn Transport, stmt: SQLHSTMT) {
        let bindings: [(u16, SQLSMALLINT, SQLPOINTER, SQLLEN); 7] = [
            (
                1,
                SQL_C_SLONG,
                self.customer_id.as_mut_ptr().cast(),
                self.customer_id.len() as SQLLEN,
            ),
            (
                2,
                SQL_C_WCHAR,
                self.name.as_mut_ptr().cast(),
                self.name.len() as SQLLEN,
            ),
            (
                3,
                SQL_C_CHAR,
                self.country.as_mut_ptr().cast(),
                self.country.len() as SQLLEN,
            ),
            (
                4,
                SQL_C_TYPE_TIMESTAMP,
                (std::ptr::addr_of_mut!(self.created_at)).cast(),
                16,
            ),
            (
                5,
                SQL_C_DOUBLE,
                self.credit_limit.as_mut_ptr().cast(),
                self.credit_limit.len() as SQLLEN,
            ),
            (
                6,
                SQL_C_BIT,
                self.active.as_mut_ptr().cast(),
                self.active.len() as SQLLEN,
            ),
            (
                7,
                SQL_C_DOUBLE,
                self.rating.as_mut_ptr().cast(),
                self.rating.len() as SQLLEN,
            ),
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

    /// Read the seven columns of the positioned row with the getdata targets.
    fn read_cells(&mut self, transport: &dyn Transport, stmt: SQLHSTMT) {
        let targets: [(u16, SQLSMALLINT, SQLPOINTER, SQLLEN); 7] = [
            (
                1,
                SQL_C_SLONG,
                self.customer_id.as_mut_ptr().cast(),
                self.customer_id.len() as SQLLEN,
            ),
            (
                2,
                SQL_C_WCHAR,
                self.name.as_mut_ptr().cast(),
                self.name.len() as SQLLEN,
            ),
            (
                3,
                SQL_C_CHAR,
                self.country.as_mut_ptr().cast(),
                self.country.len() as SQLLEN,
            ),
            (
                4,
                SQL_C_TYPE_TIMESTAMP,
                (std::ptr::addr_of_mut!(self.created_at)).cast(),
                16,
            ),
            (
                5,
                SQL_C_DOUBLE,
                self.credit_limit.as_mut_ptr().cast(),
                self.credit_limit.len() as SQLLEN,
            ),
            (
                6,
                SQL_C_BIT,
                self.active.as_mut_ptr().cast(),
                self.active.len() as SQLLEN,
            ),
            (
                7,
                SQL_C_DOUBLE,
                self.rating.as_mut_ptr().cast(),
                self.rating.len() as SQLLEN,
            ),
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
        name: "sidecar.env.handshake",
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
        name: "sidecar.connect",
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
    let mut text = ROW_QUERY.as_bytes().to_vec();
    let samples = measure(
        iterations,
        warmup,
        || {},
        || prepare(transport, stmt, &mut text),
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "sidecar.prepare",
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
    let mut text = ROW_QUERY.as_bytes().to_vec();
    prepare(transport, stmt, &mut text);
    let samples = measure(
        iterations,
        warmup,
        || close_cursor(transport, stmt),
        || check(transport.execute(stmt), "SQLExecute"),
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "sidecar.execute",
        samples,
    }
}

fn phase_getdata_row(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let stmt = alloc_stmt(transport, dbc);
    let mut text = ROW_QUERY.as_bytes().to_vec();
    prepare(transport, stmt, &mut text);
    let mut buffers = RowBuffers::new();
    let samples = measure(
        iterations,
        warmup,
        || {
            close_cursor(transport, stmt);
            check(transport.execute(stmt), "SQLExecute (customers row)");
        },
        || {
            check(transport.fetch(stmt), "SQLFetch (customers row)");
            buffers.read_cells(transport, stmt);
        },
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "sidecar.getdata.row",
        samples,
    }
}

fn phase_bindcol_row(
    transport: &dyn Transport,
    dbc: SQLHDBC,
    iterations: usize,
    warmup: usize,
) -> PhaseSamples {
    let stmt = alloc_stmt(transport, dbc);
    let mut text = ROW_QUERY.as_bytes().to_vec();
    prepare(transport, stmt, &mut text);
    let mut buffers = RowBuffers::new();
    buffers.bind_all(transport, stmt);
    let samples = measure(
        iterations,
        warmup,
        || {
            close_cursor(transport, stmt);
            check(transport.execute(stmt), "SQLExecute (customers row bound)");
        },
        || check(transport.fetch(stmt), "SQLFetch (customers row bound)"),
    );
    free_stmt_handle(transport, stmt);
    PhaseSamples {
        name: "sidecar.bindcol.row",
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
        name: "sidecar.catalog.tables",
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
        name: "sidecar.info.dbms",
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
    let mut text: Vec<u16> = SMALL_QUERY
        .trim_end_matches('\0')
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
        name: "sidecar.wide.exec_direct",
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
        name: "sidecar.wide.info",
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
        name: "sidecar.env.parallel",
        samples,
    }
}

/// Run the twelve phases in report order.
pub fn run(
    transport: &dyn Transport,
    connection_text: &[u8],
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
        phase_getdata_row(transport, dbc, iterations, warmup),
        phase_bindcol_row(transport, dbc, iterations, warmup),
        phase_catalog_tables(transport, dbc, iterations, warmup),
        phase_info_dbms(transport, dbc, iterations, warmup),
        phase_wide_exec_direct(transport, dbc, iterations, warmup),
        phase_wide_info(transport, dbc, iterations, warmup),
        phase_env_parallel(transport, connection_text, iterations, warmup, environments),
        phase_calibrate_cpu("sidecar.calibrate.cpu", iterations, warmup),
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

/// Re-run the named sidecar phases in the given order, each on a fresh
/// environment and connection, and return their fresh samples.
pub(crate) fn rerun(
    names: &[&str],
    transport: &dyn Transport,
    connection_text: &[u8],
    iterations: usize,
    warmup: usize,
    environments: usize,
) -> Result<Vec<PhaseSamples>, String> {
    let mut phases = Vec::with_capacity(names.len());
    for &name in names {
        let phase = match name {
            "sidecar.env.handshake" => phase_handshake(transport, iterations, warmup),
            "sidecar.env.parallel" => {
                phase_env_parallel(transport, connection_text, iterations, warmup, environments)
            }
            "sidecar.calibrate.cpu" => {
                phase_calibrate_cpu("sidecar.calibrate.cpu", iterations, warmup)
            }
            "sidecar.connect" => {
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
                    "sidecar.prepare" => phase_prepare(transport, dbc, iterations, warmup),
                    "sidecar.execute" => phase_execute(transport, dbc, iterations, warmup),
                    "sidecar.getdata.row" => phase_getdata_row(transport, dbc, iterations, warmup),
                    "sidecar.bindcol.row" => phase_bindcol_row(transport, dbc, iterations, warmup),
                    "sidecar.catalog.tables" => {
                        phase_catalog_tables(transport, dbc, iterations, warmup)
                    }
                    "sidecar.info.dbms" => phase_info_dbms(transport, dbc, iterations, warmup),
                    "sidecar.wide.exec_direct" => {
                        phase_wide_exec_direct(transport, dbc, iterations, warmup)
                    }
                    "sidecar.wide.info" => phase_wide_info(transport, dbc, iterations, warmup),
                    other => {
                        teardown(transport, env, dbc, "retry");
                        return Err(format!("unknown sidecar phase {other}"));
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
