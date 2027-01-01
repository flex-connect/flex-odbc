//! Statement-level asynchronous execution.
//!
//! An async-capable entrypoint runs its synchronous prepare step (validation
//! and argument materialization) on the caller's thread, then hands a typed
//! command to [`run_or_start`]. When async is enabled and no operation is in
//! flight, a worker thread runs the command's request step to completion. The
//! worker takes the existing per-environment data round-trip slot and
//! publishes the existing in-flight record, so cancellation and deadlines are
//! unchanged. When no worker starts, the request step runs synchronously on
//! the caller's thread.
//!
//! The statement holds the in-flight record (original function and final
//! return code); every handled entrypoint checks this gate before its body.

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use crate::odbc::diag::SqlState;
use crate::odbc::handles::{self, AsyncPoll, HandleObject};
use crate::odbc::*;

pub(crate) use crate::odbc::entry_function::EntryFunction;

thread_local! {
    /// Whether the current thread is running an async worker body.
    static WORKER: Cell<bool> = const { Cell::new(false) };
    /// The currently traced ODBC entrypoint.
    static CURRENT_FUNCTION: RefCell<Option<EntryFunction>> = const { RefCell::new(None) };
}

/// Restores the previous entrypoint when a traced call returns.
pub(crate) struct FunctionScope(Option<EntryFunction>);

impl Drop for FunctionScope {
    fn drop(&mut self) {
        CURRENT_FUNCTION.with(|current| *current.borrow_mut() = self.0);
    }
}

/// Record the entrypoint currently executing on this thread.
pub(crate) fn enter_function(function: EntryFunction) -> FunctionScope {
    let previous = CURRENT_FUNCTION.with(|current| current.replace(Some(function)));
    FunctionScope(previous)
}

/// The entrypoint currently executing on this thread.
pub(crate) fn current_function() -> Option<EntryFunction> {
    CURRENT_FUNCTION.with(|current| *current.borrow())
}

/// Whether the current thread is an async worker.
pub(crate) fn in_worker() -> bool {
    WORKER.with(|worker| worker.get())
}

struct WorkerGuard;

impl WorkerGuard {
    fn enter() -> Self {
        WORKER.with(|worker| worker.set(true));
        Self
    }
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        WORKER.with(|worker| worker.set(false));
    }
}

/// Whether an async operation can start for this statement.
pub(crate) fn should_start(stmt: &handles::Statement, dbc: &handles::Connection) -> bool {
    !in_worker()
        && stmt
            .attributes()
            .async_enabled(dbc.attributes().async_enable())
        && !stmt.has_async_in_flight()
}

/// Start an async worker for `stmt` and return `SQL_STILL_EXECUTING`.
pub(crate) fn start_worker<F>(
    stmt: &Arc<handles::Statement>,
    function: EntryFunction,
    body: F,
) -> SQLRETURN
where
    F: FnOnce() -> SQLRETURN + Send + 'static,
{
    if !stmt.begin_async(function) {
        stmt.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: an asynchronous operation is already in flight",
        );
        return SQL_ERROR;
    }
    if crate::platform::pin_module(crate::platform::PinSite::AsyncWorker).is_err() {
        stmt.clear_async();
        stmt.diags().set(
            SqlState::GeneralError,
            0,
            "Internal error: the asynchronous worker could not be started",
        );
        return SQL_ERROR;
    }
    let worker_stmt = Arc::clone(stmt);
    let spawn = std::thread::Builder::new()
        .name("flex-odbc-async".to_owned())
        .spawn(move || {
            let _worker = WorkerGuard::enter();
            let _ = crate::sync::take_poison_recovered();
            // `F` is not bounded `UnwindSafe`; the statement is poisoned when a
            // panic escapes the body, so no broken state is reused.
            let return_code = match catch_unwind(AssertUnwindSafe(body)) {
                Ok(return_code) => {
                    if crate::sync::take_poison_recovered() {
                        worker_stmt.poison();
                        worker_stmt.diags().set(
                            SqlState::GeneralError,
                            0,
                            "Internal error: a handle lock was poisoned by a caught panic",
                        );
                        SQL_ERROR
                    } else {
                        return_code
                    }
                }
                Err(_) => {
                    worker_stmt.poison();
                    worker_stmt.diags().set(
                        SqlState::GeneralError,
                        0,
                        "Internal error: a panic was caught at the ODBC boundary",
                    );
                    SQL_ERROR
                }
            };
            worker_stmt.finish_async(return_code);
        });
    if spawn.is_err() {
        stmt.clear_async();
        stmt.diags().set(
            SqlState::GeneralError,
            0,
            "Internal error: the asynchronous worker could not be started",
        );
        return SQL_ERROR;
    }
    SQL_STILL_EXECUTING
}

/// Run a prepared command's request step on an async worker when one can
/// start, otherwise synchronously on the caller's thread.
pub(crate) fn run_or_start<C, F>(
    function: EntryFunction,
    stmt: &Arc<handles::Statement>,
    command: C,
    request: F,
) -> SQLRETURN
where
    C: Send + 'static,
    F: FnOnce(C) -> SQLRETURN + Send + 'static,
{
    if should_start(stmt, stmt.connection()) {
        start_worker(stmt, function, move || request(command))
    } else {
        request(command)
    }
}

fn is_allowed_function(function: Option<EntryFunction>) -> bool {
    matches!(
        function,
        Some(
            EntryFunction::SqlCompleteAsync
                | EntryFunction::SqlCancel
                | EntryFunction::SqlCancelHandle
                | EntryFunction::SqlGetDiagField
                | EntryFunction::SqlGetDiagFieldW
                | EntryFunction::SqlGetDiagRec
                | EntryFunction::SqlGetDiagRecW
                | EntryFunction::SqlAllocHandle
                | EntryFunction::SqlGetEnvAttr
                | EntryFunction::SqlGetConnectAttr
                | EntryFunction::SqlGetConnectAttrW
                | EntryFunction::SqlGetInfo
                | EntryFunction::SqlGetInfoW
                | EntryFunction::SqlGetFunctions
                | EntryFunction::SqlDataSources
                | EntryFunction::SqlDataSourcesW
                | EntryFunction::SqlDrivers
                | EntryFunction::SqlDriversW
                | EntryFunction::SqlNativeSql
                | EntryFunction::SqlNativeSqlW
        )
    )
}

fn block_statement(stmt: &handles::Statement) -> SQLRETURN {
    stmt.diags().set(
        SqlState::FunctionSequenceError,
        0,
        "Function sequence error: an asynchronous operation is in flight",
    );
    SQL_ERROR
}

fn block_connection(dbc: &handles::Connection) -> SQLRETURN {
    dbc.diags().set(
        SqlState::FunctionSequenceError,
        0,
        "Function sequence error: an asynchronous operation is in flight",
    );
    SQL_ERROR
}

/// Enforce the in-flight gate/poll for a handled entrypoint. Returns `Some`
/// when the handle's call is answered by the async machinery instead of the
/// entrypoint body.
pub(crate) fn gate_and_poll(
    handle_type: SQLSMALLINT,
    object: Option<&HandleObject>,
) -> Option<SQLRETURN> {
    if in_worker() {
        return None;
    }
    let function = current_function();
    match (handle_type, object?) {
        (SQL_HANDLE_STMT, HandleObject::Stmt(stmt)) => {
            if let Some(tag) = stmt.async_tag() {
                // `Other` is the unmapped sentinel; it must never match a
                // caller, or any unmapped entrypoint would poll instead of
                // being blocked by the in-flight gate.
                if tag != EntryFunction::Other && function == Some(tag) {
                    return Some(match stmt.poll_async() {
                        AsyncPoll::Running => SQL_STILL_EXECUTING,
                        AsyncPoll::Done(return_code) => return_code,
                        AsyncPoll::None => return None,
                    });
                }
                if is_allowed_function(function) {
                    return None;
                }
                return Some(block_statement(stmt));
            }
            if stmt.connection().has_async_in_flight() {
                if is_allowed_function(function) {
                    return None;
                }
                return Some(block_statement(stmt));
            }
            None
        }
        (SQL_HANDLE_DBC, HandleObject::Dbc(dbc)) => {
            if dbc.has_async_in_flight() {
                if is_allowed_function(function) {
                    return None;
                }
                return Some(block_connection(dbc));
            }
            None
        }
        _ => None,
    }
}

/// Whether this connection currently has an async operation in flight, for
/// entrypoints that need an argument-dependent slot check (SQLGetInfo).
pub(crate) fn connection_has_async_in_flight(dbc: &handles::Connection) -> bool {
    !in_worker() && dbc.has_async_in_flight()
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::odbc::handles::{AsyncPoll, Connection, Statement, StmtId};
    use crate::sync::MutexExt;

    #[test]
    fn start_worker_pins_the_module_before_spawning() {
        let stmt = Arc::new(Statement::new(StmtId::from(1), Connection::for_test(2)));
        let return_code = start_worker(&stmt, EntryFunction::SqlExecDirect, || SQL_SUCCESS);
        assert_eq!(return_code, SQL_STILL_EXECUTING);
        assert!(
            crate::platform::pinned_sites() & (1 << crate::platform::PinSite::AsyncWorker as u32)
                != 0,
            "start_worker pins the module before spawning the async worker"
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match stmt.poll_async() {
                AsyncPoll::Done(SQL_SUCCESS) => break,
                AsyncPoll::Running => {
                    assert!(Instant::now() < deadline, "the async worker did not finish");
                    std::thread::sleep(Duration::from_millis(5));
                }
                other => panic!("unexpected async poll result: {other:?}"),
            }
        }
    }

    fn wait_for_worker(stmt: &Statement) -> SQLRETURN {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match stmt.poll_async() {
                AsyncPoll::Done(return_code) => return return_code,
                AsyncPoll::Running => {
                    assert!(Instant::now() < deadline, "the async worker did not finish");
                    std::thread::sleep(Duration::from_millis(5));
                }
                other => panic!("unexpected async poll result: {other:?}"),
            }
        }
    }

    #[test]
    fn async_worker_panic_poisons_the_statement_and_records_hy000() {
        let stmt = Arc::new(Statement::new(StmtId::from(1), Connection::for_test(2)));
        let return_code = start_worker(&stmt, EntryFunction::SqlExecDirect, || panic!("boom"));
        assert_eq!(return_code, SQL_STILL_EXECUTING);

        assert_eq!(wait_for_worker(&stmt), SQL_ERROR);
        assert!(stmt.is_poisoned());
        let records = stmt.diags().records();
        let record = records.last().expect("HY000 diagnostic");
        assert_eq!(record.state_str(), "HY000");
        assert_eq!(
            record.message,
            "Internal error: a panic was caught at the ODBC boundary"
        );
    }

    #[test]
    fn async_worker_recovered_lock_poison_poisons_the_statement_and_records_hy000() {
        let stmt = Arc::new(Statement::new(StmtId::from(1), Connection::for_test(2)));
        let mutex = Arc::new(Mutex::new(0));
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe({
                let mutex = Arc::clone(&mutex);
                move || {
                    let _guard = mutex.lock_recover();
                    panic!("poison the lock");
                }
            }))
            .is_err()
        );
        let _ = crate::sync::take_poison_recovered();
        let worker_mutex = Arc::clone(&mutex);
        let return_code = start_worker(&stmt, EntryFunction::SqlExecDirect, move || {
            let _ = *worker_mutex.lock_recover();
            SQL_SUCCESS
        });
        assert_eq!(return_code, SQL_STILL_EXECUTING);

        assert_eq!(wait_for_worker(&stmt), SQL_ERROR);
        assert!(stmt.is_poisoned());
        let records = stmt.diags().records();
        let record = records.last().expect("HY000 diagnostic");
        assert_eq!(record.state_str(), "HY000");
        assert_eq!(
            record.message,
            "Internal error: a handle lock was poisoned by a caught panic"
        );
    }

    #[test]
    fn start_worker_keeps_the_in_flight_gate_before_pinning() {
        let stmt = Arc::new(Statement::new(StmtId::from(1), Connection::for_test(2)));
        assert!(stmt.begin_async(EntryFunction::SqlExecDirect));
        let return_code = start_worker(&stmt, EntryFunction::SqlExecDirect, || SQL_SUCCESS);
        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(stmt.async_tag(), Some(EntryFunction::SqlExecDirect));
        assert_eq!(stmt.poll_async(), AsyncPoll::Running);
        stmt.clear_async();
    }

    #[test]
    fn entry_function_maps_names_and_the_allowed_set() {
        let async_capable = [
            ("SQLExecDirect", EntryFunction::SqlExecDirect),
            ("SQLExecDirectW", EntryFunction::SqlExecDirectW),
            ("SQLPrepare", EntryFunction::SqlPrepare),
            ("SQLPrepareW", EntryFunction::SqlPrepareW),
            ("SQLExecute", EntryFunction::SqlExecute),
            ("SQLMoreResults", EntryFunction::SqlMoreResults),
            ("SQLDescribeParam", EntryFunction::SqlDescribeParam),
            ("SQLFetch", EntryFunction::SqlFetch),
            ("SQLFetchScroll", EntryFunction::SqlFetchScroll),
            ("SQLTables", EntryFunction::SqlTables),
            ("SQLTablesW", EntryFunction::SqlTablesW),
            ("SQLColumns", EntryFunction::SqlColumns),
            ("SQLColumnsW", EntryFunction::SqlColumnsW),
            ("SQLPrimaryKeys", EntryFunction::SqlPrimaryKeys),
            ("SQLPrimaryKeysW", EntryFunction::SqlPrimaryKeysW),
            ("SQLStatistics", EntryFunction::SqlStatistics),
            ("SQLStatisticsW", EntryFunction::SqlStatisticsW),
            ("SQLSpecialColumns", EntryFunction::SqlSpecialColumns),
            ("SQLSpecialColumnsW", EntryFunction::SqlSpecialColumnsW),
            ("SQLForeignKeys", EntryFunction::SqlForeignKeys),
            ("SQLForeignKeysW", EntryFunction::SqlForeignKeysW),
            ("SQLProcedures", EntryFunction::SqlProcedures),
            ("SQLProceduresW", EntryFunction::SqlProceduresW),
            ("SQLTablePrivileges", EntryFunction::SqlTablePrivileges),
            ("SQLTablePrivilegesW", EntryFunction::SqlTablePrivilegesW),
            ("SQLColumnPrivileges", EntryFunction::SqlColumnPrivileges),
            ("SQLColumnPrivilegesW", EntryFunction::SqlColumnPrivilegesW),
            ("SQLProcedureColumns", EntryFunction::SqlProcedureColumns),
            ("SQLProcedureColumnsW", EntryFunction::SqlProcedureColumnsW),
        ];
        for (name, expected) in async_capable {
            assert_eq!(EntryFunction::from_name(name), expected, "{name}");
            assert!(
                !is_allowed_function(Some(expected)),
                "{name} is not allowed while an operation is in flight"
            );
        }

        let allowed = [
            ("SQLCompleteAsync", EntryFunction::SqlCompleteAsync),
            ("SQLCancel", EntryFunction::SqlCancel),
            ("SQLCancelHandle", EntryFunction::SqlCancelHandle),
            ("SQLGetDiagField", EntryFunction::SqlGetDiagField),
            ("SQLGetDiagFieldW", EntryFunction::SqlGetDiagFieldW),
            ("SQLGetDiagRec", EntryFunction::SqlGetDiagRec),
            ("SQLGetDiagRecW", EntryFunction::SqlGetDiagRecW),
            ("SQLAllocHandle", EntryFunction::SqlAllocHandle),
            ("SQLGetEnvAttr", EntryFunction::SqlGetEnvAttr),
            ("SQLGetConnectAttr", EntryFunction::SqlGetConnectAttr),
            ("SQLGetConnectAttrW", EntryFunction::SqlGetConnectAttrW),
            ("SQLGetInfo", EntryFunction::SqlGetInfo),
            ("SQLGetInfoW", EntryFunction::SqlGetInfoW),
            ("SQLGetFunctions", EntryFunction::SqlGetFunctions),
            ("SQLDataSources", EntryFunction::SqlDataSources),
            ("SQLDataSourcesW", EntryFunction::SqlDataSourcesW),
            ("SQLDrivers", EntryFunction::SqlDrivers),
            ("SQLDriversW", EntryFunction::SqlDriversW),
            ("SQLNativeSql", EntryFunction::SqlNativeSql),
            ("SQLNativeSqlW", EntryFunction::SqlNativeSqlW),
        ];
        for (name, expected) in allowed {
            assert_eq!(EntryFunction::from_name(name), expected, "{name}");
            assert!(
                is_allowed_function(Some(expected)),
                "{name} is allowed while an operation is in flight"
            );
        }

        assert_eq!(
            EntryFunction::from_name("SQLExtendedFetch"),
            EntryFunction::Other
        );
        assert!(!is_allowed_function(None));
        assert!(!is_allowed_function(Some(EntryFunction::Other)));
    }
}
