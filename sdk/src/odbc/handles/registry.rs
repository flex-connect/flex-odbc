//! Registry of live handles and allocation/teardown entry points.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::odbc::descriptor::Descriptor;
use crate::odbc::diag::{DiagSink, SqlState};
use crate::odbc::{
    SQL_ERROR, SQL_HANDLE_DBC, SQL_HANDLE_DESC, SQL_HANDLE_ENV, SQL_HANDLE_STMT,
    SQL_INVALID_HANDLE, SQL_SUCCESS, SQLHANDLE, SQLRETURN,
};

use super::connection::Connection;
use super::env::Environment;
use super::ids::{DbcId, DescId, DescriptorParent, EnvId, StmtId, WireConnId};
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
            HandleObject::Env(env) => env.diags(),
            HandleObject::Dbc(dbc) => dbc.diags(),
            HandleObject::Stmt(stmt) => stmt.diags(),
            HandleObject::Desc(desc) => &desc.diags,
        }
    }
}

/// A hasher for the monotonic `usize` handle tokens. Every lookup keys on the
/// token itself, so the identity map is the cheapest correct hash and avoids
/// the SipHash cost the read path would otherwise pay per call.
#[derive(Default)]
struct TokenHasher(u64);

impl Hasher for TokenHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        // `usize` keys hash through `write_usize`; this fold keeps the trait
        // implementation total for any other caller.
        for &byte in bytes {
            self.0 = self.0.rotate_left(5) ^ u64::from(byte);
        }
    }

    fn write_usize(&mut self, value: usize) {
        self.0 = value as u64;
    }
}

type Registry = HashMap<usize, HandleObject, BuildHasherDefault<TokenHasher>>;

static REGISTRY: OnceLock<RwLock<Registry>> = OnceLock::new();
static NEXT_HANDLE: AtomicUsize = AtomicUsize::new(1);

fn registry_read() -> RwLockReadGuard<'static, Registry> {
    REGISTRY
        .get_or_init(|| RwLock::new(Registry::default()))
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn registry_write() -> RwLockWriteGuard<'static, Registry> {
    REGISTRY
        .get_or_init(|| RwLock::new(Registry::default()))
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn register_with(build: impl FnOnce(usize) -> HandleObject) -> usize {
    let id = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    registry_write().insert(id, build(id));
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
    registry_read().get(&id).cloned()
}

pub fn get_env(id: EnvId) -> Option<Arc<Environment>> {
    match get(id.get())? {
        HandleObject::Env(env) => Some(env),
        _ => None,
    }
}

pub fn get_dbc(id: DbcId) -> Option<Arc<Connection>> {
    match get(id.get())? {
        HandleObject::Dbc(dbc) => Some(dbc),
        _ => None,
    }
}

pub fn get_stmt(id: StmtId) -> Option<Arc<Statement>> {
    match get(id.get())? {
        HandleObject::Stmt(stmt) => Some(stmt),
        _ => None,
    }
}

/// Resolve a statement token and its connection under one registry lock.
///
/// The read path needs both objects; taking the lock once avoids a second
/// acquisition per `SQLFetch`/`SQLGetData` call. The lock is released before
/// the caller touches either object.
pub fn get_stmt_and_dbc(id: StmtId) -> Option<(Arc<Statement>, Arc<Connection>)> {
    let registry = registry_read();
    let HandleObject::Stmt(stmt) = registry.get(&id.get())? else {
        return None;
    };
    let HandleObject::Dbc(dbc) = registry.get(&stmt.connection().get())? else {
        return None;
    };
    Some((stmt.clone(), dbc.clone()))
}

pub fn get_desc(id: DescId) -> Option<Arc<Descriptor>> {
    match get(id.get())? {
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

pub fn alloc_env() -> EnvId {
    EnvId::from(register(HandleObject::Env(Arc::new(Environment::new()))))
}

pub fn alloc_dbc(env_id: EnvId, connection_id: WireConnId) -> Option<DbcId> {
    let env = get_env(env_id)?;
    let id = register(HandleObject::Dbc(Arc::new(Connection::new(
        env_id,
        connection_id,
    ))));
    lock(env.connections()).insert(id);
    Some(DbcId::from(id))
}

pub fn alloc_stmt(dbc_id: DbcId) -> Option<StmtId> {
    let dbc = get_dbc(dbc_id)?;
    let id =
        register_with(|id| HandleObject::Stmt(Arc::new(Statement::new(StmtId::from(id), dbc_id))));
    let stmt = get_stmt(StmtId::from(id))?;
    // The four implicit descriptors share the statement's objects but get their
    // own stable registry tokens, so an application can reach them through
    // SQLGetStmtAttr and SQLGetDescField. They are owned by the statement and
    // are never inserted into the connection's explicit-descriptor set.
    let handles = [
        register(HandleObject::Desc(stmt.ard().clone())),
        register(HandleObject::Desc(stmt.apd().clone())),
        register(HandleObject::Desc(stmt.ird().clone())),
        register(HandleObject::Desc(stmt.ipd().clone())),
    ];
    stmt.set_descriptor_handles(handles);
    lock(dbc.statements()).insert(id);
    Some(StmtId::from(id))
}

pub fn alloc_desc(dbc_id: DbcId) -> Option<DescId> {
    let dbc = get_dbc(dbc_id)?;
    let id = register(HandleObject::Desc(Arc::new(Descriptor::explicit(dbc_id))));
    lock(dbc.descriptors()).insert(id);
    Some(DescId::from(id))
}

/// Drop every statement allocated under a connection.
///
/// `SQLDisconnect` invalidates live statement handles, so the tokens are
/// removed from the registry rather than merely marked closed. The statements
/// lock is released before the registry lock is taken.
pub fn free_statements(dbc_id: DbcId) {
    let Some(dbc) = get_dbc(dbc_id) else {
        return;
    };
    let ids: Vec<usize> = {
        let mut statements = lock(dbc.statements());
        statements.drain().collect()
    };
    let implicit: Vec<usize> = ids
        .iter()
        .filter_map(|id| get_stmt(StmtId::from(*id)))
        .flat_map(|stmt| stmt.descriptor_handles())
        .filter(|handle| *handle != 0)
        .collect();
    let mut registry = registry_write();
    for id in ids {
        registry.remove(&id);
    }
    for handle in implicit {
        registry.remove(&handle);
    }
}

/// Drop every explicit descriptor allocated under a connection, invalidating
/// their tokens. `SQLDisconnect` drops descriptors together with statements.
pub fn free_descriptors(dbc_id: DbcId) {
    let Some(dbc) = get_dbc(dbc_id) else {
        return;
    };
    let ids: Vec<usize> = {
        let mut descriptors = lock(dbc.descriptors());
        descriptors.drain().collect()
    };
    let mut registry = registry_write();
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
            if !lock(env.connections()).is_empty() {
                env.diags().set(
                    SqlState::FunctionSequenceError,
                    0,
                    "Function sequence error: the environment still has allocated connections",
                );
                return SQL_ERROR;
            }
            registry_write().remove(&id);
            SQL_SUCCESS
        }
        (SQL_HANDLE_DBC, HandleObject::Dbc(dbc)) => {
            if !lock(dbc.statements()).is_empty() {
                dbc.diags().set(
                    SqlState::FunctionSequenceError,
                    0,
                    "Function sequence error: the connection still has allocated statements",
                );
                return SQL_ERROR;
            }
            if !lock(dbc.descriptors()).is_empty() {
                dbc.diags().set(
                    SqlState::FunctionSequenceError,
                    0,
                    "Function sequence error: the connection still has allocated descriptors",
                );
                return SQL_ERROR;
            }
            if let Some(env) = get_env(dbc.env()) {
                lock(env.connections()).remove(&id);
            }
            registry_write().remove(&id);
            drop(dbc);
            SQL_SUCCESS
        }
        (SQL_HANDLE_STMT, HandleObject::Stmt(stmt)) => {
            let implicit = stmt.descriptor_handles();
            if let Some(dbc) = get_dbc(stmt.connection()) {
                lock(dbc.statements()).remove(&id);
            }
            {
                let mut registry = registry_write();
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
                    SqlState::InvalidUseOfAutoAllocatedDesc,
                    0,
                    "Invalid use of an automatically allocated descriptor handle",
                );
                return SQL_ERROR;
            }
            // Every statement that associated this descriptor reverts to its
            // implicit ARD/APD before the token disappears. The registry lock is
            // released before each statement's association lock is taken.
            let parent = match desc.parent() {
                DescriptorParent::Connection(dbc_id) => Some(dbc_id),
                DescriptorParent::Statement(_) => None,
            };
            let statement_ids: Vec<usize> = match parent.and_then(get_dbc) {
                Some(dbc) => lock(dbc.statements()).iter().copied().collect(),
                None => Vec::new(),
            };
            for statement_id in statement_ids {
                if let Some(stmt) = get_stmt(StmtId::from(statement_id)) {
                    stmt.dissociate_descriptor(DescId::from(id));
                }
            }
            if let Some(dbc) = parent.and_then(get_dbc) {
                lock(dbc.descriptors()).remove(&id);
            }
            registry_write().remove(&id);
            drop(desc);
            SQL_SUCCESS
        }
        // Valid handle, wrong handle type (or a type with no object).
        _ => SQL_INVALID_HANDLE,
    }
}

/// Number of live handles. Used by tests.
pub fn live_handles() -> usize {
    registry_read().len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alloc_and_free_in_reverse_order() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, WireConnId::new(1)).expect("dbc");
        let stmt = alloc_stmt(dbc).expect("stmt");

        assert_eq!(free(SQL_HANDLE_STMT, to_handle(stmt.get())), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
    }

    #[test]
    fn wrong_type_is_invalid_handle() {
        let env = alloc_env();
        assert_eq!(
            free(SQL_HANDLE_DBC, to_handle(env.get())),
            SQL_INVALID_HANDLE
        );
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
    }

    #[test]
    fn double_free_is_invalid_handle() {
        let env = alloc_env();
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
        assert_eq!(
            free(SQL_HANDLE_ENV, to_handle(env.get())),
            SQL_INVALID_HANDLE
        );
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
        let dbc = alloc_dbc(env, WireConnId::new(1)).expect("dbc");

        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_ERROR);
        let records = get_env(env).expect("env").diags().records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "HY010");

        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
    }

    #[test]
    fn freeing_dbc_with_live_statement_fails() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, WireConnId::new(1)).expect("dbc");
        let stmt = alloc_stmt(dbc).expect("stmt");

        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_ERROR);

        assert_eq!(free(SQL_HANDLE_STMT, to_handle(stmt.get())), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
    }

    #[test]
    fn alloc_with_stale_parent_is_none() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, WireConnId::new(1)).expect("dbc");
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_SUCCESS);
        // A statement cannot be allocated from a freed connection.
        assert!(alloc_stmt(dbc).is_none());
        // A descriptor cannot be allocated from a freed connection either.
        assert!(alloc_desc(dbc).is_none());
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
    }

    #[test]
    fn alloc_and_free_descriptor() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, WireConnId::new(1)).expect("dbc");
        let desc = alloc_desc(dbc).expect("desc");

        assert!(get_desc(desc).is_some());
        assert_eq!(
            get_desc(desc).expect("desc").parent(),
            DescriptorParent::Connection(dbc),
            "the descriptor parent token is the connection"
        );
        assert!(lock(get_dbc(dbc).expect("dbc").descriptors()).contains(&desc.get()));

        assert_eq!(free(SQL_HANDLE_DESC, to_handle(desc.get())), SQL_SUCCESS);
        assert!(get_desc(desc).is_none());
        assert!(lock(get_dbc(dbc).expect("dbc").descriptors()).is_empty());
        assert_eq!(
            free(SQL_HANDLE_DESC, to_handle(desc.get())),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
    }

    #[test]
    fn freeing_dbc_with_live_descriptor_fails() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, WireConnId::new(1)).expect("dbc");
        let desc = alloc_desc(dbc).expect("desc");

        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_ERROR);
        let records = get_dbc(dbc).expect("dbc").diags().records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "HY010");

        assert_eq!(free(SQL_HANDLE_DESC, to_handle(desc.get())), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
    }

    #[test]
    fn free_descriptors_invalidates_tokens_and_unblocks_the_parent() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, WireConnId::new(1)).expect("dbc");
        let desc = alloc_desc(dbc).expect("desc");

        free_descriptors(dbc);

        assert!(get_desc(desc).is_none());
        assert!(lock(get_dbc(dbc).expect("dbc").descriptors()).is_empty());
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
    }

    #[test]
    fn free_statements_invalidates_tokens_and_unblocks_the_parent() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, WireConnId::new(1)).expect("dbc");
        let stmt = alloc_stmt(dbc).expect("stmt");

        free_statements(dbc);

        assert!(get_stmt(stmt).is_none());
        let connection = get_dbc(dbc).expect("dbc");
        assert!(lock(connection.statements()).is_empty());
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
    }

    #[test]
    fn get_stmt_and_dbc_returns_both_objects() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, WireConnId::new(1)).expect("dbc");
        let stmt = alloc_stmt(dbc).expect("stmt");

        let (found_stmt, found_dbc) =
            get_stmt_and_dbc(stmt).expect("the statement and its connection");
        assert_eq!(found_stmt.connection(), dbc);
        assert_eq!(found_dbc.connection_id(), WireConnId::new(1));

        // A DBC token does not resolve to a statement pair, and a stale
        // statement token resolves to nothing.
        assert!(get_stmt_and_dbc(StmtId::from(dbc.get())).is_none());
        free_statements(dbc);
        assert!(get_stmt_and_dbc(stmt).is_none());

        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
    }

    #[test]
    fn concurrent_alloc_free_is_consistent() {
        let env = alloc_env();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(move || {
                    for _ in 0..100 {
                        if let Some(dbc) = alloc_dbc(env, WireConnId::new(1)) {
                            assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_SUCCESS);
                        }
                    }
                });
            }
        });
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
    }
}
