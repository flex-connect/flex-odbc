//! Registry of live handles and allocation/teardown entry points.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use crate::odbc::descriptor::Descriptor;
use crate::odbc::diag::DiagSink;
use crate::odbc::{
    SQL_ERROR, SQL_HANDLE_DBC, SQL_HANDLE_DESC, SQL_HANDLE_ENV, SQL_HANDLE_STMT,
    SQL_INVALID_HANDLE, SQL_SUCCESS, SQLHANDLE, SQLRETURN,
};

use super::connection::Connection;
use super::env::Environment;
use super::lock;
use super::statement::Statement;

#[derive(Clone)]
pub enum HandleObject {
    Env(Arc<Environment>),
    Dbc(Arc<Connection>),
    Stmt(Arc<Statement>),
    Desc(Arc<Descriptor>),
}

impl HandleObject {
    /// The diagnostics of the object this token resolves to.
    pub fn diags(&self) -> &DiagSink {
        match self {
            HandleObject::Env(env) => &env.diags,
            HandleObject::Dbc(dbc) => &dbc.diags,
            HandleObject::Stmt(stmt) => &stmt.diags,
            HandleObject::Desc(desc) => &desc.diags,
        }
    }
}

static REGISTRY: OnceLock<Mutex<HashMap<usize, HandleObject>>> = OnceLock::new();
static NEXT_HANDLE: AtomicUsize = AtomicUsize::new(1);

fn registry() -> MutexGuard<'static, HashMap<usize, HandleObject>> {
    REGISTRY
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn register_with(build: impl FnOnce(usize) -> HandleObject) -> usize {
    let id = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    registry().insert(id, build(id));
    id
}

fn register(object: HandleObject) -> usize {
    register_with(|_| object)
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

/// Resolve a statement token and its connection under one registry lock.
///
/// The read path needs both objects; taking the lock once avoids a second
/// acquisition per `SQLFetch`/`SQLGetData` call. The lock is released before
/// the caller touches either object.
#[allow(dead_code)] // the read path wires this; the fixture test calls it first.
pub fn get_stmt_and_dbc(_id: usize) -> Option<(Arc<Statement>, Arc<Connection>)> {
    unimplemented!(
        "the read path resolves the statement and its connection under one registry lock"
    )
}

pub fn get_desc(id: usize) -> Option<Arc<Descriptor>> {
    match get(id)? {
        HandleObject::Desc(desc) => Some(desc),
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

pub fn alloc_dbc(env_id: usize, connection_id: u64) -> Option<usize> {
    let env = get_env(env_id)?;
    let id = register(HandleObject::Dbc(Arc::new(Connection::new(
        env_id,
        connection_id,
    ))));
    lock(&env.connections).insert(id);
    Some(id)
}

pub fn alloc_stmt(dbc_id: usize) -> Option<usize> {
    let dbc = get_dbc(dbc_id)?;
    let id = register_with(|id| HandleObject::Stmt(Arc::new(Statement::new(id, dbc_id))));
    let stmt = get_stmt(id)?;
    // The four implicit descriptors share the statement's objects but get their
    // own stable registry tokens, so an application can reach them through
    // SQLGetStmtAttr and SQLGetDescField. They are owned by the statement and
    // are never inserted into the connection's explicit-descriptor set.
    let handles = [
        register(HandleObject::Desc(stmt.ard.clone())),
        register(HandleObject::Desc(stmt.apd.clone())),
        register(HandleObject::Desc(stmt.ird.clone())),
        register(HandleObject::Desc(stmt.ipd.clone())),
    ];
    stmt.set_descriptor_handles(handles);
    lock(&dbc.statements).insert(id);
    Some(id)
}

pub fn alloc_desc(dbc_id: usize) -> Option<usize> {
    let dbc = get_dbc(dbc_id)?;
    let id = register(HandleObject::Desc(Arc::new(Descriptor::explicit(dbc_id))));
    lock(&dbc.descriptors).insert(id);
    Some(id)
}

/// Drop every statement allocated under a connection.
///
/// `SQLDisconnect` invalidates live statement handles, so the tokens are
/// removed from the registry rather than merely marked closed. The statements
/// lock is released before the registry lock is taken.
pub fn free_statements(dbc_id: usize) {
    let Some(dbc) = get_dbc(dbc_id) else {
        return;
    };
    let ids: Vec<usize> = {
        let mut statements = lock(&dbc.statements);
        statements.drain().collect()
    };
    let implicit: Vec<usize> = ids
        .iter()
        .filter_map(|id| get_stmt(*id))
        .flat_map(|stmt| stmt.descriptor_handles())
        .filter(|handle| *handle != 0)
        .collect();
    let mut registry = registry();
    for id in ids {
        registry.remove(&id);
    }
    for handle in implicit {
        registry.remove(&handle);
    }
}

/// Drop every explicit descriptor allocated under a connection, invalidating
/// their tokens. `SQLDisconnect` drops descriptors together with statements.
pub fn free_descriptors(dbc_id: usize) {
    let Some(dbc) = get_dbc(dbc_id) else {
        return;
    };
    let ids: Vec<usize> = {
        let mut descriptors = lock(&dbc.descriptors);
        descriptors.drain().collect()
    };
    let mut registry = registry();
    for id in ids {
        registry.remove(&id);
    }
}

/// `SQLFreeHandle` semantics.
///
/// Freeing a parent that still owns children returns `SQL_ERROR` with `HY010`
/// rather than deleting the parent out from under them. Free children first.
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
            if !lock(&dbc.descriptors).is_empty() {
                dbc.diags.set(
                    "HY010",
                    0,
                    "Function sequence error: the connection still has allocated descriptors",
                );
                return SQL_ERROR;
            }
            if let Some(env) = get_env(dbc.env) {
                lock(&env.connections).remove(&id);
            }
            registry().remove(&id);
            drop(dbc);
            SQL_SUCCESS
        }
        (SQL_HANDLE_STMT, HandleObject::Stmt(stmt)) => {
            let implicit = stmt.descriptor_handles();
            if let Some(dbc) = get_dbc(stmt.connection) {
                lock(&dbc.statements).remove(&id);
            }
            {
                let mut registry = registry();
                registry.remove(&id);
                for handle in implicit {
                    if handle != 0 {
                        registry.remove(&handle);
                    }
                }
            }
            drop(stmt);
            SQL_SUCCESS
        }
        (SQL_HANDLE_DESC, HandleObject::Desc(desc)) => {
            // An implicit descriptor is owned by its statement; freeing it
            // through SQLFreeHandle is invalid use of an automatically
            // allocated handle, and it stays live.
            if desc.kind().is_some() {
                desc.diags.set(
                    "HY017",
                    0,
                    "Invalid use of an automatically allocated descriptor handle",
                );
                return SQL_ERROR;
            }
            // Every statement that associated this descriptor reverts to its
            // implicit ARD/APD before the token disappears. The registry lock is
            // released before each statement's association lock is taken.
            let parent = desc.parent();
            let statement_ids: Vec<usize> = match get_dbc(parent) {
                Some(dbc) => lock(&dbc.statements).iter().copied().collect(),
                None => Vec::new(),
            };
            for statement_id in statement_ids {
                if let Some(stmt) = get_stmt(statement_id) {
                    stmt.dissociate_descriptor(id);
                }
            }
            if let Some(dbc) = get_dbc(parent) {
                lock(&dbc.descriptors).remove(&id);
            }
            registry().remove(&id);
            drop(desc);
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
        let dbc = alloc_dbc(env, 1).expect("dbc");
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
        let dbc = alloc_dbc(env, 1).expect("dbc");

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
        let dbc = alloc_dbc(env, 1).expect("dbc");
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
        // A descriptor cannot be allocated from an environment either.
        assert!(alloc_desc(env).is_none());
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
    }

    #[test]
    fn alloc_and_free_descriptor() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, 1).expect("dbc");
        let desc = alloc_desc(dbc).expect("desc");

        assert!(get_desc(desc).is_some());
        assert_eq!(
            get_desc(desc).expect("desc").parent(),
            dbc,
            "the descriptor parent token is the connection"
        );
        assert!(lock(&get_dbc(dbc).expect("dbc").descriptors).contains(&desc));

        assert_eq!(free(SQL_HANDLE_DESC, to_handle(desc)), SQL_SUCCESS);
        assert!(get_desc(desc).is_none());
        assert!(lock(&get_dbc(dbc).expect("dbc").descriptors).is_empty());
        assert_eq!(free(SQL_HANDLE_DESC, to_handle(desc)), SQL_INVALID_HANDLE);

        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
    }

    #[test]
    fn freeing_dbc_with_live_descriptor_fails() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, 1).expect("dbc");
        let desc = alloc_desc(dbc).expect("desc");

        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_ERROR);
        let records = get_dbc(dbc).expect("dbc").diags.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "HY010");

        assert_eq!(free(SQL_HANDLE_DESC, to_handle(desc)), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
    }

    #[test]
    fn free_descriptors_invalidates_tokens_and_unblocks_the_parent() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, 1).expect("dbc");
        let desc = alloc_desc(dbc).expect("desc");

        free_descriptors(dbc);

        assert!(get_desc(desc).is_none());
        assert!(lock(&get_dbc(dbc).expect("dbc").descriptors).is_empty());
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
    }

    #[test]
    fn free_statements_invalidates_tokens_and_unblocks_the_parent() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, 1).expect("dbc");
        let stmt = alloc_stmt(dbc).expect("stmt");

        free_statements(dbc);

        assert!(get_stmt(stmt).is_none());
        let connection = get_dbc(dbc).expect("dbc");
        assert!(lock(&connection.statements).is_empty());
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
    }

    #[test]
    fn get_stmt_and_dbc_returns_both_objects() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, 1).expect("dbc");
        let stmt = alloc_stmt(dbc).expect("stmt");

        let (found_stmt, found_dbc) =
            get_stmt_and_dbc(stmt).expect("the statement and its connection");
        assert_eq!(found_stmt.connection, dbc);
        assert_eq!(found_dbc.connection_id(), 1);

        // A DBC token does not resolve to a statement pair, and a stale
        // statement token resolves to nothing.
        assert!(get_stmt_and_dbc(dbc).is_none());
        free_statements(dbc);
        assert!(get_stmt_and_dbc(stmt).is_none());

        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
    }

    #[test]
    fn concurrent_alloc_free_is_consistent() {
        let env = alloc_env();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(move || {
                    for _ in 0..100 {
                        if let Some(dbc) = alloc_dbc(env, 1) {
                            assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_SUCCESS);
                        }
                    }
                });
            }
        });
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
    }
}
