//! Driver Manager observation of the host's config-failure diagnostic.
//!
//! The script provisions a scratch `FLEX_ODBC_ODBCINST_ROOT` for one shape
//! (`missing` or `unusable`) and runs the harness once per shape. Each run
//! allocates a fresh ENV/DBC pair and calls `SQLConnectW` and
//! `SQLDriverConnectW`; the host returns `SQL_ERROR` with its own `IM002` or
//! `IM001`.
//!
//! The run records the DBC chain and, when it is empty, the ENV chain, where
//! the Driver Manager may hold the driver-init diagnostic. Every record is
//! printed with the handle that posted it, and the observation is classified as
//! `pass-through` (a record carries the host state), `dm-substituted` (records
//! exist without it), or `unobserved` (neither handle has a record).
//! `pass-through` is the expected outcome: the Driver Manager copies the
//! driver's record only when `SQLGetDiagFieldW` answers identifiers 8, 9, 10,
//! and 11, so an `unobserved` chain is a failure. `dm-substituted` remains a
//! printed observation. A connect that does not return `SQL_ERROR`, a
//! diagnostics read error, or a failed alloc/set-attr/free also fails the run.

use flex_odbc::odbc::{
    SQL_ATTR_ODBC_VERSION, SQL_ERROR, SQL_HANDLE_DBC, SQL_HANDLE_ENV, SQL_NO_DATA, SQL_NULL_HANDLE,
    SQL_OV_ODBC3, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQLHANDLE, SQLRETURN, SQLSMALLINT,
};
use flex_odbc_test_support::ODBCINST_ROOT_ENV;

use super::windows::{Cleanup, DriverManager, WideDiagnosticRecord, passed};
use super::{ConfigFailureShape, Outcome, skip};

/// One diagnostic record and the handle it was read from.
struct ObservedRecord {
    handle: &'static str,
    record: WideDiagnosticRecord,
}

/// Diagnostic message buffer in `SQLWCHAR` units.
const DIAG_MESSAGE_UNITS: SQLSMALLINT = 1024;

/// The connect entrypoint observed for each shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entrypoint {
    Connect,
    DriverConnect,
}

impl Entrypoint {
    /// The ODBC entrypoint name, printed and classified per case.
    fn label(self) -> &'static str {
        match self {
            Self::Connect => "SQLConnectW",
            Self::DriverConnect => "SQLDriverConnectW",
        }
    }

    /// The case-name suffix: `connect_w` or `driver_connect_w`.
    fn case_suffix(self) -> &'static str {
        match self {
            Self::Connect => "connect_w",
            Self::DriverConnect => "driver_connect_w",
        }
    }

    /// Call the entrypoint for this case.
    fn call(self, manager: &DriverManager, dbc: SQLHANDLE, dsn: &str) -> SQLRETURN {
        match self {
            Self::Connect => manager.connect_w(dbc, dsn),
            Self::DriverConnect => manager.driver_connect_w(dbc, dsn),
        }
    }
}

/// Observe both connect entrypoints for one provisioned shape.
///
/// `FLEX_ODBC_ODBCINST_ROOT` must be set and non-empty; an unset value would
/// silently observe the healthy `HKLM` key, so this fails before allocating.
pub fn run_config_failure(shape: ConfigFailureShape, dsn: &str) -> Outcome {
    match std::env::var(ODBCINST_ROOT_ENV) {
        Ok(value) if !value.trim().is_empty() => {}
        _ => {
            println!("FAIL  {ODBCINST_ROOT_ENV} must be set and non-empty for --dm-config-failure");
            return Outcome::Failure;
        }
    }

    let manager = match DriverManager::load() {
        Ok(manager) => manager,
        Err(error) => return skip(error),
    };

    let mut passed_all = true;
    for entrypoint in [Entrypoint::Connect, Entrypoint::DriverConnect] {
        passed_all &= observe_case(&manager, shape, dsn, entrypoint);
    }

    if passed_all {
        Outcome::Pass
    } else {
        Outcome::Failure
    }
}

/// Run one case with a fresh ENV/DBC pair.
fn observe_case(
    manager: &DriverManager,
    shape: ConfigFailureShape,
    dsn: &str,
    entrypoint: Entrypoint,
) -> bool {
    let case = format!("dm_config_{}_{}", shape.name(), entrypoint.case_suffix());
    let mut cleanup = Cleanup::new(manager);

    let (return_code, env) = manager.alloc_handle(SQL_HANDLE_ENV, SQL_NULL_HANDLE);
    cleanup.env = env;
    if !passed(return_code) {
        return fail_step(
            manager,
            &case,
            "SQLAllocHandle(ENV)",
            return_code,
            SQL_HANDLE_ENV,
            env,
        );
    }

    let return_code = manager.set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3);
    if !passed(return_code) {
        return fail_step(
            manager,
            &case,
            "SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3)",
            return_code,
            SQL_HANDLE_ENV,
            env,
        );
    }

    let (return_code, dbc) = manager.alloc_handle(SQL_HANDLE_DBC, env);
    cleanup.dbc = dbc;
    if !passed(return_code) {
        return fail_step(
            manager,
            &case,
            "SQLAllocHandle(DBC)",
            return_code,
            SQL_HANDLE_ENV,
            env,
        );
    }

    let return_code = entrypoint.call(manager, dbc, dsn);
    if return_code != SQL_ERROR {
        println!(
            "FAIL  {case}: {} returned {return_code}, expected SQL_ERROR",
            entrypoint.label()
        );
        return false;
    }

    let dbc_records = match read_diagnostics(manager, &case, "DBC", SQL_HANDLE_DBC, dbc) {
        Ok(records) => records,
        Err(()) => return false,
    };
    let mut observations: Vec<ObservedRecord> = dbc_records
        .into_iter()
        .map(|record| ObservedRecord {
            handle: "DBC",
            record,
        })
        .collect();

    // The Driver Manager may hold the driver-init failure on the ENV handle
    // rather than the DBC; read that chain when the DBC has none.
    if observations.is_empty() {
        match read_diagnostics(manager, &case, "ENV", SQL_HANDLE_ENV, env) {
            Ok(records) => observations.extend(records.into_iter().map(|record| ObservedRecord {
                handle: "ENV",
                record,
            })),
            Err(()) => return false,
        }
    }

    let expected = shape.expected_host_state();
    let classification = if observations.is_empty() {
        "unobserved"
    } else if observations
        .iter()
        .any(|observed| observed.record.sql_state == expected)
    {
        "pass-through"
    } else {
        "dm-substituted"
    };

    for (index, observed) in observations.iter().enumerate() {
        println!(
            "  record {} ({}): SQLSTATE={} native={} message={}",
            index + 1,
            observed.handle,
            observed.record.sql_state,
            observed.record.native_error,
            observed.record.message
        );
    }
    println!(
        "SUMMARY shape={} entrypoint={} expected={} records={} classification={}",
        shape.name(),
        entrypoint.label(),
        expected,
        observations.len(),
        classification
    );
    let observed = classification != "unobserved";
    if !observed {
        println!(
            "FAIL  {case}: no diagnostic record observed through odbc32.dll; expected {expected}"
        );
    }

    // The connection never opened, so teardown is DBC then ENV; no
    // SQLDisconnect.
    let return_code = manager.free_handle(SQL_HANDLE_DBC, dbc);
    if !passed(return_code) {
        return fail_step(
            manager,
            &case,
            "SQLFreeHandle(DBC)",
            return_code,
            SQL_HANDLE_DBC,
            dbc,
        );
    }
    cleanup.dbc = SQL_NULL_HANDLE;

    let return_code = manager.free_handle(SQL_HANDLE_ENV, env);
    if !passed(return_code) {
        return fail_step(
            manager,
            &case,
            "SQLFreeHandle(ENV)",
            return_code,
            SQL_HANDLE_ENV,
            env,
        );
    }
    cleanup.env = SQL_NULL_HANDLE;

    if !observed {
        return false;
    }
    println!("PASS  {case}");
    true
}

/// Read `SQLGetDiagRecW` records 1, 2, ... until `SQL_NO_DATA`.
fn read_diagnostics(
    manager: &DriverManager,
    case: &str,
    handle_label: &str,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
) -> Result<Vec<WideDiagnosticRecord>, ()> {
    let mut records = Vec::new();
    let mut number: SQLSMALLINT = 1;
    loop {
        let (return_code, record) =
            manager.get_diag_rec_w(handle_type, handle, number, DIAG_MESSAGE_UNITS);
        match return_code {
            SQL_SUCCESS | SQL_SUCCESS_WITH_INFO => match record {
                Some(record) => {
                    records.push(record);
                    number += 1;
                }
                None => {
                    println!(
                        "FAIL  {case}: SQLGetDiagRecW({handle_label}, {number}) passed without a record"
                    );
                    return Err(());
                }
            },
            SQL_NO_DATA => return Ok(records),
            other => {
                println!("FAIL  {case}: SQLGetDiagRecW({handle_label}, {number}) returned {other}");
                return Err(());
            }
        }
    }
}

/// Print a failed step, with the handle's first diagnostic record when there
/// is one.
fn fail_step(
    manager: &DriverManager,
    case: &str,
    step: &str,
    return_code: SQLRETURN,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
) -> bool {
    let record = manager
        .get_diag_rec_w(handle_type, handle, 1, DIAG_MESSAGE_UNITS)
        .1;
    match record {
        Some(record) => println!(
            "FAIL  {case} {step}: {} {} (return code {return_code})",
            record.sql_state, record.message
        ),
        None => println!("FAIL  {case} {step}: return code {return_code}"),
    }
    false
}
