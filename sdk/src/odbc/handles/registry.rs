//! Registry of live handles and allocation/teardown entry points.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use crate::odbc::{
    SQL_ERROR, SQL_HANDLE_DBC, SQL_HANDLE_ENV, SQL_HANDLE_STMT, SQL_INVALID_HANDLE, SQL_SUCCESS,
    SQLHANDLE, SQLRETURN,
};

use super::connection::Connection;
use super::environment::Environment;
use super::lifecycle::CloseError;
use super::statement::Statement;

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

pub fn alloc_dbc(env_id: usize, connection_id: u64) -> Option<usize> {
    let env = get_env(env_id)?;
    let id = register(HandleObject::Dbc(Arc::new(Connection::new(
        env_id,
        connection_id,
    ))));
    if env.lifecycle.attach(id) {
        Some(id)
    } else {
        // Teardown was reserved between the lookup and the attachment.
        registry().remove(&id);
        None
    }
}

pub fn alloc_stmt(dbc_id: usize) -> Option<usize> {
    let dbc = get_dbc(dbc_id)?;
    let id = register(HandleObject::Stmt(Arc::new(Statement::new(dbc_id))));
    if dbc.lifecycle.attach(id) {
        Some(id)
    } else {
        registry().remove(&id);
        None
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
            match env.lifecycle.begin_close() {
                // The caller already reserved teardown, or is finishing a
                // direct call; both proceed with removal.
                Ok(()) | Err(CloseError::AlreadyClosing) | Err(CloseError::AlreadyClosed) => {}
                Err(CloseError::ChildrenAllocated) => {
                    env.diags.set(
                        "HY010",
                        0,
                        "Function sequence error: the environment still has allocated connections",
                    );
                    return SQL_ERROR;
                }
            }
            env.lifecycle.finish_close();
            registry().remove(&id);
            SQL_SUCCESS
        }
        (SQL_HANDLE_DBC, HandleObject::Dbc(dbc)) => {
            match dbc.lifecycle.begin_close() {
                Ok(()) | Err(CloseError::AlreadyClosing) | Err(CloseError::AlreadyClosed) => {}
                Err(CloseError::ChildrenAllocated) => {
                    dbc.diags.set(
                        "HY010",
                        0,
                        "Function sequence error: the connection still has allocated statements",
                    );
                    return SQL_ERROR;
                }
            }
            if let Some(env) = get_env(dbc.env) {
                env.lifecycle.detach(id);
            }
            dbc.lifecycle.finish_close();
            registry().remove(&id);
            drop(dbc);
            SQL_SUCCESS
        }
        (SQL_HANDLE_STMT, HandleObject::Stmt(stmt)) => {
            if let Some(dbc) = get_dbc(stmt.connection) {
                dbc.lifecycle.detach(id);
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
    use std::sync::Arc;

    use crate::odbc::handles::{CloseError, State};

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

    #[test]
    fn close_is_reserved_and_blocks_new_connections() {
        let env = alloc_env();
        let environment = get_env(env).expect("env");
        let dbc = alloc_dbc(env, 1).expect("dbc");

        assert_eq!(
            environment.lifecycle.begin_close(),
            Err(CloseError::ChildrenAllocated)
        );
        // A failed reservation leaves the environment open.
        let second = alloc_dbc(env, 2).expect("second dbc");
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_SUCCESS);

        assert_eq!(
            environment.lifecycle.begin_close(),
            Err(CloseError::ChildrenAllocated)
        );
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(second)), SQL_SUCCESS);

        assert_eq!(environment.lifecycle.begin_close(), Ok(()));
        assert_eq!(environment.lifecycle.state(), State::Closing);
        assert_eq!(
            environment.lifecycle.begin_close(),
            Err(CloseError::AlreadyClosing)
        );
        assert!(
            alloc_dbc(env, 3).is_none(),
            "a connection was allocated after teardown was reserved"
        );

        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
        assert_eq!(environment.lifecycle.state(), State::Closed);
    }

    #[test]
    fn close_is_reserved_and_blocks_new_statements() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, 1).expect("dbc");
        let connection = get_dbc(dbc).expect("dbc object");
        let stmt = alloc_stmt(dbc).expect("stmt");

        assert_eq!(
            connection.lifecycle.begin_close(),
            Err(CloseError::ChildrenAllocated)
        );
        // A failed reservation leaves the connection open.
        let second = alloc_stmt(dbc).expect("second stmt");
        assert_eq!(free(SQL_HANDLE_STMT, to_handle(stmt)), SQL_SUCCESS);

        assert_eq!(
            connection.lifecycle.begin_close(),
            Err(CloseError::ChildrenAllocated)
        );
        assert_eq!(free(SQL_HANDLE_STMT, to_handle(second)), SQL_SUCCESS);

        assert_eq!(connection.lifecycle.begin_close(), Ok(()));
        assert_eq!(connection.lifecycle.state(), State::Closing);
        assert!(
            alloc_stmt(dbc).is_none(),
            "a statement was allocated after teardown was reserved"
        );

        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_SUCCESS);
        assert_eq!(connection.lifecycle.state(), State::Closed);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
    }

    #[test]
    fn concurrent_alloc_and_close_never_interleave() {
        for _ in 0..50 {
            let env = alloc_env();
            let environment = get_env(env).expect("env");

            std::thread::scope(|scope| {
                for _ in 0..3 {
                    let environment = Arc::clone(&environment);
                    scope.spawn(move || {
                        for _ in 0..200 {
                            let Some(dbc) = alloc_dbc(env, 1) else {
                                // Only a reserved or completed teardown can
                                // reject allocation.
                                assert!(
                                    matches!(
                                        environment.lifecycle.begin_close(),
                                        Err(CloseError::AlreadyClosing | CloseError::AlreadyClosed)
                                    ),
                                    "allocation failed while the environment was still open"
                                );
                                return;
                            };
                            // While this connection is live, teardown cannot be
                            // reserved, so the environment and sidecar stay up.
                            assert_eq!(
                                environment.lifecycle.begin_close(),
                                Err(CloseError::ChildrenAllocated)
                            );
                            assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_SUCCESS);
                        }
                    });
                }

                let environment = Arc::clone(&environment);
                scope.spawn(move || {
                    loop {
                        match environment.lifecycle.begin_close() {
                            Ok(()) => break,
                            Err(CloseError::ChildrenAllocated) => std::hint::spin_loop(),
                            Err(error) => panic!("unexpected close state: {error:?}"),
                        }
                    }
                    assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
                });
            });
        }
    }

    #[test]
    fn concurrent_alloc_stmt_and_close_dbc_never_interleave() {
        for _ in 0..50 {
            let env = alloc_env();
            let dbc = alloc_dbc(env, 1).expect("dbc");
            let connection = get_dbc(dbc).expect("dbc");

            std::thread::scope(|scope| {
                for _ in 0..3 {
                    let connection = Arc::clone(&connection);
                    scope.spawn(move || {
                        for _ in 0..200 {
                            let Some(stmt) = alloc_stmt(dbc) else {
                                assert!(
                                    matches!(
                                        connection.lifecycle.begin_close(),
                                        Err(CloseError::AlreadyClosing | CloseError::AlreadyClosed)
                                    ),
                                    "allocation failed while the connection was still open"
                                );
                                return;
                            };
                            // While this statement is live, teardown cannot be
                            // reserved on the connection.
                            assert_eq!(
                                connection.lifecycle.begin_close(),
                                Err(CloseError::ChildrenAllocated)
                            );
                            assert_eq!(free(SQL_HANDLE_STMT, to_handle(stmt)), SQL_SUCCESS);
                        }
                    });
                }

                let connection = Arc::clone(&connection);
                scope.spawn(move || {
                    loop {
                        match connection.lifecycle.begin_close() {
                            Ok(()) => break,
                            Err(CloseError::ChildrenAllocated) => std::hint::spin_loop(),
                            Err(error) => panic!("unexpected close state: {error:?}"),
                        }
                    }
                    assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc)), SQL_SUCCESS);
                });
            });

            assert_eq!(free(SQL_HANDLE_ENV, to_handle(env)), SQL_SUCCESS);
        }
    }
}
