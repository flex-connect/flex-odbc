//! Statement-level asynchronous execution.
//!
//! An async-capable entrypoint runs its normal synchronous body until the
//! first sidecar request would be sent. A probe panic at that point unwinds
//! the body (dropping its locks and guards), and the host starts a worker
//! thread that reruns the same body to completion. The worker takes the
//! existing per-environment data round-trip slot and publishes the existing
//! in-flight record, so cancellation and deadlines are unchanged.
//!
//! The statement holds the in-flight record (original function and final
//! return code); every handled entrypoint checks this gate before its body.

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Arc;

use crate::odbc::diag::SqlState;
use crate::odbc::handles::{self, AsyncPoll, HandleObject};
use crate::odbc::*;

/// Payload of the probe unwind when the body first needs the sidecar.
pub(crate) struct AsyncProbe;

thread_local! {
    /// Whether the current thread is probing for an async request.
    static PROBE: Cell<bool> = const { Cell::new(false) };
    /// Whether the current thread is running an async worker body.
    static WORKER: Cell<bool> = const { Cell::new(false) };
    /// The currently traced ODBC entrypoint name.
    static CURRENT_FUNCTION: RefCell<Option<&'static str>> = const { RefCell::new(None) };
}

/// Restores the previous entrypoint name when a traced call returns.
pub(crate) struct FunctionScope(Option<&'static str>);

impl Drop for FunctionScope {
    fn drop(&mut self) {
        CURRENT_FUNCTION.with(|current| *current.borrow_mut() = self.0);
    }
}

/// Record the entrypoint currently executing on this thread.
pub(crate) fn enter_function(function: &'static str) -> FunctionScope {
    let previous = CURRENT_FUNCTION.with(|current| current.replace(Some(function)));
    FunctionScope(previous)
}

/// The entrypoint currently executing on this thread.
pub(crate) fn current_function() -> Option<&'static str> {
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

/// Called by every sidecar request send path. During an async probe it
/// unwinds the synchronous body before the request is built or sent.
pub(crate) fn probe_check() {
    if !in_worker() && PROBE.with(|probe| probe.get()) {
        resume_unwind(Box::new(AsyncProbe));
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
    function: &'static str,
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
            let return_code = match catch_unwind(AssertUnwindSafe(body)) {
                Ok(return_code) => return_code,
                Err(_) => {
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

/// Run an async-capable entrypoint body: probe for the first request, and if
/// one is needed start a worker that reruns the same body to completion.
pub(crate) fn run_async_capable<F>(
    function: &'static str,
    stmt: Option<Arc<handles::Statement>>,
    body: F,
) -> SQLRETURN
where
    F: Fn() -> SQLRETURN + Send + 'static,
{
    if in_worker() {
        return body();
    }
    let Some(stmt) = stmt else {
        return body();
    };
    let dbc = Arc::clone(stmt.connection());
    if !should_start(&stmt, &dbc) {
        return body();
    }
    PROBE.with(|probe| probe.set(true));
    let outcome = catch_unwind(AssertUnwindSafe(&body));
    PROBE.with(|probe| probe.set(false));
    match outcome {
        Ok(return_code) => return_code,
        Err(payload) if payload.is::<AsyncProbe>() => start_worker(&stmt, function, body),
        Err(payload) => resume_unwind(payload),
    }
}

fn is_allowed_function(function: Option<&'static str>) -> bool {
    matches!(
        function,
        Some(
            "SQLCompleteAsync"
                | "SQLCancel"
                | "SQLCancelHandle"
                | "SQLGetDiagField"
                | "SQLGetDiagFieldW"
                | "SQLGetDiagRec"
                | "SQLGetDiagRecW"
                | "SQLAllocHandle"
                | "SQLGetEnvAttr"
                | "SQLGetConnectAttr"
                | "SQLGetConnectAttrW"
                | "SQLGetInfo"
                | "SQLGetInfoW"
                | "SQLGetFunctions"
                | "SQLDataSources"
                | "SQLDataSourcesW"
                | "SQLDrivers"
                | "SQLDriversW"
                | "SQLNativeSql"
                | "SQLNativeSqlW"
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
                if function == Some(tag) {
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
    use std::time::{Duration, Instant};

    use super::*;
    use crate::odbc::handles::{AsyncPoll, Connection, Statement, StmtId};

    #[test]
    fn start_worker_pins_the_module_before_spawning() {
        let stmt = Arc::new(Statement::new(StmtId::from(1), Connection::for_test(2)));
        let return_code = start_worker(&stmt, "SQLExecDirect", || SQL_SUCCESS);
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

    #[test]
    fn start_worker_keeps_the_in_flight_gate_before_pinning() {
        let stmt = Arc::new(Statement::new(StmtId::from(1), Connection::for_test(2)));
        assert!(stmt.begin_async("SQLExecDirect"));
        let return_code = start_worker(&stmt, "SQLExecDirect", || SQL_SUCCESS);
        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(stmt.async_tag(), Some("SQLExecDirect"));
        assert_eq!(stmt.poll_async(), AsyncPoll::Running);
        stmt.clear_async();
    }
}
