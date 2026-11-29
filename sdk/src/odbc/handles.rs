//! Handle registry.
//!
//! Handles are opaque, non-zero integer tokens cast to `SQLHANDLE`; they are
//! never dereferenced. The C++ implementation handed out raw object pointers,
//! which meant that freeing a parent before a child left a dangling pointer and
//! that a bogus handle crashed the host. Here an unknown or stale token simply
//! misses the registry and yields `SQL_INVALID_HANDLE`.
//!
//! Token IDs increase monotonically and are never reused, so a stale handle can
//! never alias a freshly allocated object.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use crate::odbc::diag::DiagSink;
use crate::odbc::{
    SQL_ERROR, SQL_HANDLE_DBC, SQL_HANDLE_ENV, SQL_HANDLE_STMT, SQL_INVALID_HANDLE, SQL_SUCCESS,
    SQLHANDLE, SQLINTEGER, SQLRETURN,
};
use crate::sidecar::Sidecar;

/// Lock a mutex, recovering from poisoning instead of panicking across the FFI
/// boundary.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub struct Environment {
    pub odbc_version: Mutex<SQLINTEGER>,
    /// Connections allocated under this environment.
    pub connections: Mutex<HashSet<usize>>,
    pub diags: DiagSink,
}

impl Environment {
    fn new() -> Self {
        Self {
            odbc_version: Mutex::new(crate::odbc::SQL_OV_ODBC3),
            connections: Mutex::new(HashSet::new()),
            diags: DiagSink::new(),
        }
    }
}

pub struct Connection {
    pub env: usize,
    /// Statements allocated under this connection.
    pub statements: Mutex<HashSet<usize>>,
    /// The sidecar for the current session, if connected. Dropping it kills and
    /// reaps the child process.
    pub sidecar: Mutex<Option<Sidecar>>,
    pub diags: DiagSink,
}

impl Connection {
    fn new(env: usize) -> Self {
        Self {
            env,
            statements: Mutex::new(HashSet::new()),
            sidecar: Mutex::new(None),
            diags: DiagSink::new(),
        }
    }
}

pub struct Statement {
    pub connection: usize,
    pub diags: DiagSink,
}

impl Statement {
    fn new(connection: usize) -> Self {
        Self {
            connection,
            diags: DiagSink::new(),
        }
    }
}

#[derive(Clone)]
pub enum HandleObject {
    Env(Arc<Environment>),
    Dbc(Arc<Connection>),
    Stmt(Arc<Statement>),
}

static REGISTRY: OnceLock<Mutex<HashMap<usize, HandleObject>>> = OnceLock::new();
static NEXT_HANDLE: AtomicUsize = AtomicUsize::new(1);

fn registry() -> MutexGuard<'static, HashMap<usize, HandleObject>> {
    REGISTRY
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn register(object: HandleObject) -> usize {
    let id = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    registry().insert(id, object);
    id
}

/// Look up a handle, returning a clonable view of the object.
///
/// The registry lock is released before the caller does anything with the
/// object, so no I/O or object lock is ever held under the registry lock.
pub fn get(id: usize) -> Option<HandleObject> {
    registry().get(&id).cloned()
}

pub fn get_env(id: usize) -> Option<Arc<Environment>> {
    match get(id)? {
        HandleObject::Env(env) => Some(env),
        _ => None,
    }
}

pub fn get_dbc(id: usize) -> Option<Arc<Connection>> {
    match get(id)? {
        HandleObject::Dbc(dbc) => Some(dbc),
        _ => None,
    }
}

pub fn get_stmt(id: usize) -> Option<Arc<Statement>> {
    match get(id)? {
        HandleObject::Stmt(stmt) => Some(stmt),
        _ => None,
    }
}

/// Convert an opaque token to the pointer the application sees.
pub fn to_handle(id: usize) -> SQLHANDLE {
    id as SQLHANDLE
}

/// Recover a token from an application-supplied handle. Zero is `SQL_NULL_HANDLE`.
pub fn from_handle(handle: SQLHANDLE) -> Option<usize> {
    let raw = handle as usize;
    (raw != 0).then_some(raw)
}

pub fn alloc_env() -> usize {
    register(HandleObject::Env(Arc::new(Environment::new())))
}

pub fn alloc_dbc(env_id: usize) -> Option<usize> {
    let env = get_env(env_id)?;
    let id = register(HandleObject::Dbc(Arc::new(Connection::new(env_id))));
    lock(&env.connections).insert(id);
    Some(id)
}

pub fn alloc_stmt(dbc_id: usize) -> Option<usize> {
    let dbc = get_dbc(dbc_id)?;
    let id = register(HandleObject::Stmt(Arc::new(Statement::new(dbc_id))));
    lock(&dbc.statements).insert(id);
    Some(id)
}

/// `SQLFreeHandle` semantics.
///
/// Freeing a parent that still owns children returns `SQL_ERROR` with `HY010`
/// rather than deleting the parent out from under live children (the C++ did
/// the latter, leaving dangling pointers). Free children first.
pub fn free(handle_type: i16, handle: SQLHANDLE) -> SQLRETURN {
    let Some(id) = from_handle(handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(object) = get(id) else {
        return SQL_INVALID_HANDLE;
    };

    match (handle_type, object) {
        (SQL_HANDLE_ENV, HandleObject::Env(env)) => {
            if !lock(&env.connections).is_empty() {
                env.diags.set(
                    "HY010",
                    0,
                    "Function sequence error: the environment still has allocated connections",
                );
                return SQL_ERROR;
            }
            registry().remove(&id);
            SQL_SUCCESS
        }
        (SQL_HANDLE_DBC, HandleObject::Dbc(dbc)) => {
            if !lock(&dbc.statements).is_empty() {
                dbc.diags.set(
                    "HY010",
                    0,
                    "Function sequence error: the connection still has allocated statements",
                );
                return SQL_ERROR;
            }
            if let Some(env) = get_env(dbc.env) {
                lock(&env.connections).remove(&id);
            }
            // Dropping the last Arc runs Sidecar::drop, killing the child.
            registry().remove(&id);
            drop(dbc);
            SQL_SUCCESS
        }
        (SQL_HANDLE_STMT, HandleObject::Stmt(stmt)) => {
            if let Some(dbc) = get_dbc(stmt.connection) {
                lock(&dbc.statements).remove(&id);
            }
            registry().remove(&id);
            drop(stmt);
            SQL_SUCCESS
        }
        // Valid handle, wrong handle type (or a type with no object).
        _ => SQL_INVALID_HANDLE,
    }
}

/// Number of live handles. Used by tests.
pub fn live_handles() -> usize {
    registry().len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alloc_and_free_in_reverse_order() {
        let env = alloc_env();
        let dbc = alloc_dbc(env).expect("dbc");
        let stmt = alloc_stmt(dbc).expect("stmt");

        assert_eq!(free(SQL_HANDLE_STMT, to_handle(stmt)), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
    }

    #[test]
    fn wrong_type_is_invalid_handle() {
        let env = alloc_env();
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(env)), SQL_INVALID_HANDLE);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
    }

    #[test]
    fn double_free_is_invalid_handle() {
        let env = alloc_env();
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_INVALID_HANDLE);
    }

    #[test]
    fn null_and_bogus_handles_are_invalid() {
        assert_eq!(
            free(SQL_HANDLE_ENV, std::ptr::null_mut()),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            free(SQL_HANDLE_ENV, 0xDEAD_BEEF_usize as SQLHANDLE),
            SQL_INVALID_HANDLE
        );
    }

    #[test]
    fn freeing_env_with_live_connection_fails() {
        let env = alloc_env();
        let dbc = alloc_dbc(env).expect("dbc");

        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_ERROR);
        let records = get_env(env).expect("env").diags.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "HY010");

        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
    }

    #[test]
    fn freeing_dbc_with_live_statement_fails() {
        let env = alloc_env();
        let dbc = alloc_dbc(env).expect("dbc");
        let stmt = alloc_stmt(dbc).expect("stmt");

        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_ERROR);

        assert_eq!(free(SQL_HANDLE_STMT, to_handle(stmt)), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
    }

    #[test]
    fn alloc_with_wrong_parent_is_none() {
        let env = alloc_env();
        // A statement cannot be allocated from an environment.
        assert!(alloc_stmt(env).is_none());
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
    }

    #[test]
    fn concurrent_alloc_free_is_consistent() {
        let env = alloc_env();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(move || {
                    for _ in 0..100 {
                        if let Some(dbc) = alloc_dbc(env) {
                            assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_SUCCESS);
                        }
                    }
                });
            }
        });
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
    }
}
