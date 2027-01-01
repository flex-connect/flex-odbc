//! Registry of live handles and allocation/teardown entry points.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::odbc::diag::{DiagSink, SqlState};
use crate::odbc::{
    SQL_ERROR, SQL_HANDLE_DBC, SQL_HANDLE_DESC, SQL_HANDLE_ENV, SQL_HANDLE_STMT,
    SQL_INVALID_HANDLE, SQL_SUCCESS, SQLHANDLE, SQLRETURN, SQLSMALLINT,
};
use crate::sync::RwLockExt;

use super::Descriptor;

use crate::sidecar::{GrpcSidecarConnector, SidecarConnector};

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
    /// Whether this object is the handle type the caller named.
    pub fn matches_type(&self, handle_type: SQLSMALLINT) -> bool {
        matches!(
            (handle_type, self),
            (SQL_HANDLE_ENV, HandleObject::Env(_))
                | (SQL_HANDLE_DBC, HandleObject::Dbc(_))
                | (SQL_HANDLE_STMT, HandleObject::Stmt(_))
                | (SQL_HANDLE_DESC, HandleObject::Desc(_))
        )
    }

    /// The diagnostics of the object this token resolves to.
    pub fn diags(&self) -> &DiagSink {
        match self {
            HandleObject::Env(env) => env.diags(),
            HandleObject::Dbc(dbc) => dbc.diags(),
            HandleObject::Stmt(stmt) => stmt.diags(),
            HandleObject::Desc(desc) => desc.diags(),
        }
    }

    /// Mark the object this token resolves to unusable after a caught panic or
    /// recovered lock poison.
    pub fn poison(&self) {
        match self {
            HandleObject::Env(env) => env.poison(),
            HandleObject::Dbc(dbc) => dbc.poison(),
            HandleObject::Stmt(stmt) => stmt.poison(),
            HandleObject::Desc(desc) => {
                desc.poison_own();
                match desc.parent() {
                    // An implicit descriptor belongs to a statement; poisoning
                    // it poisons the statement and its sibling implicit
                    // descriptors.
                    DescriptorParent::Statement(stmt_id) => {
                        if let Some(stmt) = get_stmt(stmt_id) {
                            stmt.poison();
                        }
                    }
                    // An explicit descriptor belongs to a connection; the
                    // connection and its descriptors share one poison state.
                    DescriptorParent::Connection(dbc) => dbc.poison(),
                }
            }
        }
    }

    /// Whether the object this token resolves to was poisoned.
    pub fn is_poisoned(&self) -> bool {
        match self {
            HandleObject::Env(env) => env.is_poisoned(),
            HandleObject::Dbc(dbc) => dbc.is_poisoned(),
            HandleObject::Stmt(stmt) => stmt.is_poisoned(),
            HandleObject::Desc(desc) => desc.is_poisoned(),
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

type TokenMap<V> = HashMap<usize, V, BuildHasherDefault<TokenHasher>>;
type TokenSet = HashSet<usize, BuildHasherDefault<TokenHasher>>;

/// Live handles and their parent-child links.
///
/// The parent links live under the same lock as the handle table so a parent
/// teardown (child check plus removal) and a child allocation (parent
/// liveness check plus insertion) each happen in one critical section. The
/// per-object child sets (`Environment.connections`, `Connection.statements`,
/// `Connection.descriptors`) remain the child views for other callers and are
/// only updated after the registry lock is released.
#[derive(Default)]
struct Registry {
    handles: TokenMap<HandleObject>,
    parents: TokenMap<usize>,
    children: TokenMap<TokenSet>,
    /// DBC ids whose child sets were torn down by `SQLDisconnect`
    /// (`free_statements`/`free_descriptors`). Cleared when the connection
    /// opens again or the DBC handle is freed.
    closed_dbcs: TokenSet,
}

impl Registry {
    fn insert(&mut self, id: usize, object: HandleObject) {
        self.handles.insert(id, object);
    }

    fn insert_child(&mut self, id: usize, object: HandleObject, parent: usize) {
        self.handles.insert(id, object);
        self.parents.insert(id, parent);
        self.children.entry(parent).or_default().insert(id);
    }

    /// Remove a handle and its parent link. Returns whether the handle was
    /// live.
    fn remove_handle(&mut self, id: usize) -> bool {
        if self.handles.remove(&id).is_none() {
            return false;
        }
        self.closed_dbcs.remove(&id);
        if let Some(parent) = self.parents.remove(&id)
            && let Some(children) = self.children.get_mut(&parent)
        {
            children.remove(&id);
            if children.is_empty() {
                self.children.remove(&parent);
            }
        }
        self.children.remove(&id);
        true
    }

    /// Remove a handle together with every descendant in the parent-child
    /// tree. Returns the removed ids.
    fn remove_subtree(&mut self, id: usize) -> Vec<usize> {
        let mut removed = Vec::new();
        self.remove_subtree_into(id, &mut removed);
        removed
    }

    fn remove_subtree_into(&mut self, id: usize, removed: &mut Vec<usize>) {
        let descendants: Vec<usize> = self
            .children
            .get(&id)
            .map(|children| children.iter().copied().collect())
            .unwrap_or_default();
        for child in descendants {
            self.remove_subtree_into(child, removed);
        }
        if self.remove_handle(id) {
            removed.push(id);
        }
    }

    /// Remove every child of `parent` matching `predicate` together with its
    /// descendants. Returns the removed ids.
    fn remove_matching_children(
        &mut self,
        parent: usize,
        predicate: impl Fn(&HandleObject) -> bool,
    ) -> Vec<usize> {
        let matches: Vec<usize> = self
            .children
            .get(&parent)
            .map(|children| {
                children
                    .iter()
                    .copied()
                    .filter(|child| self.handles.get(child).is_some_and(&predicate))
                    .collect()
            })
            .unwrap_or_default();
        let mut removed = Vec::new();
        for id in matches {
            self.remove_subtree_into(id, &mut removed);
        }
        removed
    }

    fn is_dbc_closed(&self, id: usize) -> bool {
        self.closed_dbcs.contains(&id)
    }

    fn has_children(&self, id: usize) -> bool {
        self.children
            .get(&id)
            .is_some_and(|children| !children.is_empty())
    }

    fn has_child_matching(&self, id: usize, predicate: impl Fn(&HandleObject) -> bool) -> bool {
        self.children.get(&id).is_some_and(|children| {
            children
                .iter()
                .any(|child| self.handles.get(child).is_some_and(&predicate))
        })
    }

    fn is_env_live(&self, id: usize) -> bool {
        matches!(self.handles.get(&id), Some(HandleObject::Env(_)))
    }

    fn is_dbc_live(&self, id: usize) -> bool {
        matches!(self.handles.get(&id), Some(HandleObject::Dbc(_)))
    }
}

static REGISTRY: OnceLock<RwLock<Registry>> = OnceLock::new();
static NEXT_HANDLE: AtomicUsize = AtomicUsize::new(1);

fn registry_read() -> RwLockReadGuard<'static, Registry> {
    REGISTRY
        .get_or_init(|| RwLock::new(Registry::default()))
        .read_recover()
}

fn registry_write() -> RwLockWriteGuard<'static, Registry> {
    REGISTRY
        .get_or_init(|| RwLock::new(Registry::default()))
        .write_recover()
}

fn next_handle() -> usize {
    NEXT_HANDLE.fetch_add(1, Ordering::Relaxed)
}

fn register(object: HandleObject) -> usize {
    let id = next_handle();
    registry_write().insert(id, object);
    id
}

/// Look up a handle, returning a clonable view of the object.
///
/// The registry lock is released before the caller does anything with the
/// object, so no I/O or object lock is ever held under the registry lock.
pub fn get(id: usize) -> Option<HandleObject> {
    registry_read().handles.get(&id).cloned()
}

pub fn get_env(id: EnvId) -> Option<Arc<Environment>> {
    match get(id.get())? {
        HandleObject::Env(env) => Some(env),
        _ => None,
    }
}

/// Resolve an environment handle at the FFI boundary.
///
/// An environment has no parent object to traverse from, so the FFI context
/// extractor reaches the handle table through this scoped accessor.
pub(crate) fn env_object(id: EnvId) -> Option<Arc<Environment>> {
    get_env(id)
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

/// Whether a token still names a live handle.
///
/// A `Weak` upgrade races a concurrent free; checking the registry after the
/// upgrade makes the race observable as the same miss `get_*` would return.
pub(crate) fn is_live(id: usize) -> bool {
    registry_read().handles.contains_key(&id)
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
    alloc_env_with_connector(Arc::new(GrpcSidecarConnector))
}

/// Allocate an environment and return both its token and resolved object.
pub(crate) fn alloc_env_object() -> (EnvId, Arc<Environment>) {
    let env = Arc::new(Environment::new());
    let id = register(HandleObject::Env(Arc::clone(&env)));
    (EnvId::from(id), env)
}

pub(crate) fn alloc_env_with_connector(connector: Arc<dyn SidecarConnector>) -> EnvId {
    alloc_env_object_with_connector(connector).0
}

/// Allocate an environment with an injected connector and return both its token
/// and resolved object.
pub(crate) fn alloc_env_object_with_connector(
    connector: Arc<dyn SidecarConnector>,
) -> (EnvId, Arc<Environment>) {
    let env = Arc::new(Environment::with_connector(connector));
    let id = register(HandleObject::Env(Arc::clone(&env)));
    (EnvId::from(id), env)
}

pub fn alloc_dbc(env_id: EnvId, connection_id: WireConnId) -> Option<DbcId> {
    let env = get_env(env_id)?;
    let id = next_handle();
    let dbc = Arc::new(Connection::new_with_session(
        Arc::clone(&env),
        DbcId::from(id),
        connection_id,
        Some(env.default_session()),
    ));
    let inserted = {
        let mut registry = registry_write();
        if registry.is_env_live(env_id.get()) {
            registry.insert_child(id, HandleObject::Dbc(Arc::clone(&dbc)), env_id.get());
            true
        } else {
            false
        }
    };
    if !inserted {
        return None;
    }
    lock(env.connections()).insert(id, Arc::downgrade(&dbc));
    Some(DbcId::from(id))
}

pub fn alloc_stmt(dbc_id: DbcId) -> Option<StmtId> {
    let dbc = get_dbc(dbc_id)?;
    let id = next_handle();
    let stmt = Arc::new(Statement::new(StmtId::from(id), Arc::clone(&dbc)));
    // The four implicit descriptors share the statement's objects but get their
    // own stable registry tokens, so an application can reach them through
    // SQLGetStmtAttr and SQLGetDescField. They are owned by the statement and
    // are never inserted into the connection's explicit-descriptor set.
    let handles = [next_handle(), next_handle(), next_handle(), next_handle()];
    stmt.set_descriptor_handles(handles);
    let descriptors = [
        HandleObject::Desc(stmt.ard().clone()),
        HandleObject::Desc(stmt.apd().clone()),
        HandleObject::Desc(stmt.ird().clone()),
        HandleObject::Desc(stmt.ipd().clone()),
    ];
    let inserted = {
        let mut registry = registry_write();
        if registry.is_dbc_live(dbc_id.get()) && !registry.is_dbc_closed(dbc_id.get()) {
            // The statement and its implicit descriptors enter the registry
            // together; the descriptors are children of the statement, not of
            // the connection, so they do not block a DBC free.
            registry.insert_child(id, HandleObject::Stmt(Arc::clone(&stmt)), dbc_id.get());
            for (handle, object) in handles.into_iter().zip(descriptors) {
                registry.insert_child(handle, object, id);
            }
            true
        } else {
            false
        }
    };
    if !inserted {
        return None;
    }
    lock(dbc.statements()).insert(id, Arc::downgrade(&stmt));
    // A concurrent disconnect teardown may have closed the connection between
    // the registry insert and the object-view insert; roll the losing
    // allocation back so no stale entry remains.
    let lost = {
        let mut registry = registry_write();
        if registry.is_dbc_closed(dbc_id.get()) || !registry.handles.contains_key(&id) {
            registry.remove_subtree(id);
            true
        } else {
            false
        }
    };
    if lost {
        lock(dbc.statements()).remove(&id);
        return None;
    }
    Some(StmtId::from(id))
}

pub fn alloc_desc(dbc_id: DbcId) -> Option<DescId> {
    let dbc = get_dbc(dbc_id)?;
    let id = next_handle();
    let desc = Arc::new(Descriptor::explicit(Arc::clone(&dbc)));
    let inserted = {
        let mut registry = registry_write();
        if registry.is_dbc_live(dbc_id.get()) && !registry.is_dbc_closed(dbc_id.get()) {
            registry.insert_child(id, HandleObject::Desc(desc), dbc_id.get());
            true
        } else {
            false
        }
    };
    if !inserted {
        return None;
    }
    lock(dbc.descriptors()).insert(id);
    // A concurrent disconnect teardown may have closed the connection between
    // the registry insert and the object-view insert; roll the losing
    // allocation back so no stale entry remains.
    let lost = {
        let mut registry = registry_write();
        if registry.is_dbc_closed(dbc_id.get()) || !registry.handles.contains_key(&id) {
            registry.remove_handle(id);
            true
        } else {
            false
        }
    };
    if lost {
        lock(dbc.descriptors()).remove(&id);
        return None;
    }
    Some(DescId::from(id))
}

/// Free an environment identified by its resolved object (test helpers hold
/// the object rather than its token).
pub(crate) fn free_environment_object(env: &Arc<Environment>) -> SQLRETURN {
    let id = registry_read()
        .handles
        .iter()
        .find_map(|(id, object)| match object {
            HandleObject::Env(found) if Arc::ptr_eq(found, env) => Some(*id),
            _ => None,
        });
    match id {
        Some(id) => free(SQL_HANDLE_ENV, to_handle(id)),
        None => SQL_INVALID_HANDLE,
    }
}

/// Drop every statement allocated under a connection.
///
/// `SQLDisconnect` invalidates live statement handles, so the tokens are
/// removed from the registry rather than merely marked closed. The connection
/// is marked closed under the same registry write lock so a concurrent
/// `alloc_stmt`/`alloc_desc` cannot slip a child in during teardown.
///
/// The object child set is cleared *before* the registry lock and then only
/// the ids the registry actually removed are removed from it: a concurrent
/// allocation that inserted into the registry after the clear is caught by
/// `remove_matching_children` and cleaned up here, while one that stays live
/// in the registry keeps its object entry.
pub fn free_statements(dbc_id: DbcId) {
    let Some(dbc) = get_dbc(dbc_id) else {
        return;
    };
    lock(dbc.statements()).clear();
    let removed = {
        let mut registry = registry_write();
        if registry.is_dbc_live(dbc_id.get()) {
            registry.closed_dbcs.insert(dbc_id.get());
        }
        // Removing the registry children directly (with their implicit
        // descriptor descendants) closes the window against a concurrent
        // allocation that inserted into the registry before the object set.
        registry.remove_matching_children(dbc_id.get(), |object| {
            matches!(object, HandleObject::Stmt(_))
        })
    };
    let mut statements = lock(dbc.statements());
    for id in removed {
        statements.remove(&id);
    }
}

/// Drop every explicit descriptor allocated under a connection, invalidating
/// their tokens. `SQLDisconnect` drops descriptors together with statements;
/// the connection is marked closed under the registry write lock like
/// [`free_statements`], and the object child set is synchronized the same way.
pub fn free_descriptors(dbc_id: DbcId) {
    let Some(dbc) = get_dbc(dbc_id) else {
        return;
    };
    lock(dbc.descriptors()).clear();
    let removed = {
        let mut registry = registry_write();
        if registry.is_dbc_live(dbc_id.get()) {
            registry.closed_dbcs.insert(dbc_id.get());
        }
        registry.remove_matching_children(dbc_id.get(), |object| {
            matches!(object, HandleObject::Desc(_))
        })
    };
    let mut descriptors = lock(dbc.descriptors());
    for id in removed {
        descriptors.remove(&id);
    }
}

/// Clear the closed mark on a DBC when the connection opens again, so new
/// statements and descriptors can be allocated under it.
pub(super) fn mark_dbc_open(dbc_id: DbcId) {
    registry_write().closed_dbcs.remove(&dbc_id.get());
}

enum EnvFreeOutcome {
    Missing,
    HasChildren,
    Removed,
}

enum DbcFreeOutcome {
    Missing,
    HasStatements,
    HasDescriptors,
    Removed,
}

/// `SQLFreeHandle` semantics.
///
/// Freeing a parent that still owns children returns `SQL_ERROR` with `HY010`
/// rather than deleting the parent out from under them. Free children first.
///
/// The child check and the parent removal (or the parent liveness check and
/// child insertion in `alloc_*`) happen under the same registry write lock, so
/// a concurrent child allocation cannot slip between them. Object child sets
/// and diagnostics are only touched after the registry lock is released.
pub fn free(handle_type: i16, handle: SQLHANDLE) -> SQLRETURN {
    let Some(id) = from_handle(handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(object) = get(id) else {
        return SQL_INVALID_HANDLE;
    };

    match (handle_type, object) {
        (SQL_HANDLE_ENV, HandleObject::Env(env)) => free_env(id, &env),
        (SQL_HANDLE_DBC, HandleObject::Dbc(dbc)) => free_dbc(id, dbc),
        (SQL_HANDLE_STMT, HandleObject::Stmt(stmt)) => free_stmt(id, stmt),
        (SQL_HANDLE_DESC, HandleObject::Desc(desc)) => free_desc(id, desc),
        // Valid handle, wrong handle type (or a type with no object).
        _ => SQL_INVALID_HANDLE,
    }
}

fn free_env(id: usize, env: &Arc<Environment>) -> SQLRETURN {
    let outcome = {
        let mut registry = registry_write();
        if !registry.handles.contains_key(&id) {
            EnvFreeOutcome::Missing
        } else if registry.has_children(id) {
            EnvFreeOutcome::HasChildren
        } else {
            registry.remove_handle(id);
            EnvFreeOutcome::Removed
        }
    };
    match outcome {
        EnvFreeOutcome::Missing => SQL_INVALID_HANDLE,
        EnvFreeOutcome::HasChildren => {
            env.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: the environment still has allocated connections",
            );
            SQL_ERROR
        }
        EnvFreeOutcome::Removed => SQL_SUCCESS,
    }
}

fn free_dbc(id: usize, dbc: Arc<Connection>) -> SQLRETURN {
    let outcome = {
        let mut registry = registry_write();
        if !registry.handles.contains_key(&id) {
            DbcFreeOutcome::Missing
        } else if registry.has_children(id) {
            if registry.has_child_matching(id, |object| matches!(object, HandleObject::Stmt(_))) {
                DbcFreeOutcome::HasStatements
            } else {
                DbcFreeOutcome::HasDescriptors
            }
        } else {
            registry.remove_handle(id);
            DbcFreeOutcome::Removed
        }
    };
    match outcome {
        DbcFreeOutcome::Missing => SQL_INVALID_HANDLE,
        DbcFreeOutcome::HasStatements => {
            dbc.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: the connection still has allocated statements",
            );
            SQL_ERROR
        }
        DbcFreeOutcome::HasDescriptors => {
            dbc.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: the connection still has allocated descriptors",
            );
            SQL_ERROR
        }
        DbcFreeOutcome::Removed => {
            lock(dbc.env().connections()).remove(&id);
            drop(dbc);
            SQL_SUCCESS
        }
    }
}

fn free_stmt(id: usize, stmt: Arc<Statement>) -> SQLRETURN {
    let implicit = stmt.descriptor_handles();
    lock(stmt.connection().statements()).remove(&id);
    let removed = {
        let mut registry = registry_write();
        if registry.handles.contains_key(&id) {
            for handle in implicit {
                if handle != 0 {
                    registry.remove_handle(handle);
                }
            }
            registry.remove_handle(id);
            true
        } else {
            false
        }
    };
    if !removed {
        return SQL_INVALID_HANDLE;
    }
    drop(stmt);
    SQL_SUCCESS
}

fn free_desc(id: usize, desc: Arc<Descriptor>) -> SQLRETURN {
    // An implicit descriptor is owned by its statement; freeing it through
    // SQLFreeHandle is invalid use of an automatically allocated handle, and it
    // stays live.
    if desc.kind().is_some() {
        desc.diags().set(
            SqlState::InvalidUseOfAutoAllocatedDesc,
            0,
            "Invalid use of an automatically allocated descriptor handle",
        );
        return SQL_ERROR;
    }
    // Every statement that associated this descriptor reverts to its implicit
    // ARD/APD before the token disappears. The registry lock is released before
    // each statement's association lock is taken.
    let parent = match desc.parent() {
        DescriptorParent::Connection(dbc) => Some(dbc),
        DescriptorParent::Statement(_) => None,
    };
    if let Some(dbc) = &parent {
        let siblings: Vec<std::sync::Weak<Statement>> =
            lock(dbc.statements()).values().cloned().collect();
        for weak in siblings {
            if let Some(stmt) = weak.upgrade() {
                stmt.dissociate_descriptor(DescId::from(id));
            }
        }
        lock(dbc.descriptors()).remove(&id);
    }
    let removed = registry_write().remove_handle(id);
    if !removed {
        return SQL_INVALID_HANDLE;
    }
    drop(desc);
    SQL_SUCCESS
}

/// Number of live handles. Used by tests.
#[cfg(test)]
pub(crate) fn live_handles() -> usize {
    registry_read().handles.len()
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
            get_desc(desc).expect("desc").parent().connection(),
            Some(dbc),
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

    #[test]
    fn parent_links_track_and_clean_up_children() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, WireConnId::new(1)).expect("dbc");
        {
            let registry = registry_read();
            assert_eq!(registry.parents.get(&dbc.get()), Some(&env.get()));
            assert!(
                registry
                    .children
                    .get(&env.get())
                    .is_some_and(|children| children.contains(&dbc.get()))
            );
        }

        let stmt = alloc_stmt(dbc).expect("stmt");
        let implicit = get_stmt(stmt).expect("stmt object").descriptor_handles();
        let desc = alloc_desc(dbc).expect("desc");
        {
            let registry = registry_read();
            assert_eq!(registry.parents.get(&stmt.get()), Some(&dbc.get()));
            assert_eq!(registry.parents.get(&desc.get()), Some(&dbc.get()));
            let dbc_children = registry.children.get(&dbc.get()).expect("dbc children");
            assert!(dbc_children.contains(&stmt.get()));
            assert!(dbc_children.contains(&desc.get()));
            for handle in implicit {
                assert_eq!(registry.parents.get(&handle), Some(&stmt.get()));
                let stmt_children = registry.children.get(&stmt.get()).expect("stmt children");
                assert!(stmt_children.contains(&handle));
                assert!(!dbc_children.contains(&handle));
            }
        }

        assert_eq!(free(SQL_HANDLE_DESC, to_handle(desc.get())), SQL_SUCCESS);
        {
            let registry = registry_read();
            assert!(!registry.parents.contains_key(&desc.get()));
            assert!(
                !registry
                    .children
                    .get(&dbc.get())
                    .is_some_and(|children| children.contains(&desc.get()))
            );
        }

        assert_eq!(free(SQL_HANDLE_STMT, to_handle(stmt.get())), SQL_SUCCESS);
        {
            let registry = registry_read();
            for handle in implicit {
                assert!(!registry.handles.contains_key(&handle));
                assert!(!registry.parents.contains_key(&handle));
            }
            assert!(!registry.parents.contains_key(&stmt.get()));
            assert!(
                !registry
                    .children
                    .get(&dbc.get())
                    .is_some_and(|children| children.contains(&stmt.get()))
            );
        }

        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_SUCCESS);
        {
            let registry = registry_read();
            assert!(!registry.parents.contains_key(&dbc.get()));
            assert!(!registry.has_children(env.get()));
        }
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
    }

    #[test]
    fn free_statements_and_descriptors_clean_parent_links() {
        let env = alloc_env();
        let dbc = alloc_dbc(env, WireConnId::new(1)).expect("dbc");
        let stmt = alloc_stmt(dbc).expect("stmt");
        let implicit = get_stmt(stmt).expect("stmt object").descriptor_handles();
        let desc = alloc_desc(dbc).expect("desc");

        free_statements(dbc);
        {
            let registry = registry_read();
            assert!(!registry.handles.contains_key(&stmt.get()));
            assert!(!registry.parents.contains_key(&stmt.get()));
            assert!(!registry.children.contains_key(&stmt.get()));
            for handle in implicit {
                assert!(!registry.handles.contains_key(&handle));
                assert!(!registry.parents.contains_key(&handle));
            }
            assert_eq!(registry.parents.get(&desc.get()), Some(&dbc.get()));
        }

        free_descriptors(dbc);
        {
            let registry = registry_read();
            assert!(!registry.handles.contains_key(&desc.get()));
            assert!(!registry.parents.contains_key(&desc.get()));
            assert!(!registry.has_children(dbc.get()));
        }

        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
    }

    #[test]
    fn parent_free_diagnostics_report_the_live_child_kind() {
        let env = alloc_env();
        let env_obj = get_env(env).expect("env");
        let dbc = alloc_dbc(env, WireConnId::new(1)).expect("dbc");
        let dbc_obj = get_dbc(dbc).expect("dbc");
        let stmt = alloc_stmt(dbc).expect("stmt");

        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_ERROR);
        assert_eq!(
            env_obj.diags().records().last().expect("env diag").message,
            "Function sequence error: the environment still has allocated connections"
        );
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_ERROR);
        assert_eq!(
            dbc_obj.diags().records().last().expect("dbc diag").message,
            "Function sequence error: the connection still has allocated statements"
        );

        assert_eq!(free(SQL_HANDLE_STMT, to_handle(stmt.get())), SQL_SUCCESS);
        let desc = alloc_desc(dbc).expect("desc");
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_ERROR);
        let records = dbc_obj.diags().records();
        let last = records.last().expect("dbc diag");
        assert_eq!(last.state_str(), "HY010");
        assert_eq!(
            last.message,
            "Function sequence error: the connection still has allocated descriptors"
        );

        assert_eq!(free(SQL_HANDLE_DESC, to_handle(desc.get())), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
    }

    #[test]
    fn concurrent_child_alloc_racing_env_free_is_atomic() {
        for _ in 0..4 {
            let env = alloc_env();
            std::thread::scope(|scope| {
                for _ in 0..4 {
                    scope.spawn(move || {
                        for _ in 0..100 {
                            if let Some(dbc) = alloc_dbc(env, WireConnId::new(1)) {
                                // A successful allocation means the parent was
                                // live, so the child is reachable and freeable.
                                assert!(get_dbc(dbc).is_some());
                                assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_SUCCESS);
                            }
                        }
                    });
                }
                scope.spawn(move || {
                    loop {
                        match free(SQL_HANDLE_ENV, to_handle(env.get())) {
                            SQL_SUCCESS => break,
                            SQL_ERROR => {
                                let env_obj = get_env(env).expect("live env on HY010");
                                let records = env_obj.diags().records();
                                assert_eq!(records.last().expect("env diag").state_str(), "HY010");
                                std::thread::yield_now();
                            }
                            other => panic!("unexpected free(ENV) return {other}"),
                        }
                    }
                });
            });
            // No child is left under the freed parent.
            assert!(get_env(env).is_none());
            assert!(alloc_dbc(env, WireConnId::new(1)).is_none());
        }
    }

    #[test]
    fn concurrent_child_alloc_racing_dbc_free_is_atomic() {
        for _ in 0..4 {
            let env = alloc_env();
            let dbc = alloc_dbc(env, WireConnId::new(1)).expect("dbc");
            std::thread::scope(|scope| {
                for worker in 0..4 {
                    scope.spawn(move || {
                        for _ in 0..100 {
                            if worker % 2 == 0 {
                                if let Some(stmt) = alloc_stmt(dbc) {
                                    assert!(get_stmt(stmt).is_some());
                                    assert_eq!(
                                        free(SQL_HANDLE_STMT, to_handle(stmt.get())),
                                        SQL_SUCCESS
                                    );
                                }
                            } else if let Some(desc) = alloc_desc(dbc) {
                                assert!(get_desc(desc).is_some());
                                assert_eq!(
                                    free(SQL_HANDLE_DESC, to_handle(desc.get())),
                                    SQL_SUCCESS
                                );
                            }
                        }
                    });
                }
                scope.spawn(move || {
                    loop {
                        match free(SQL_HANDLE_DBC, to_handle(dbc.get())) {
                            SQL_SUCCESS => break,
                            SQL_ERROR => {
                                let dbc_obj = get_dbc(dbc).expect("live dbc on HY010");
                                let records = dbc_obj.diags().records();
                                assert_eq!(records.last().expect("dbc diag").state_str(), "HY010");
                                std::thread::yield_now();
                            }
                            other => panic!("unexpected free(DBC) return {other}"),
                        }
                    }
                });
            });
            // No child is left under the freed connection.
            assert!(get_dbc(dbc).is_none());
            assert!(alloc_stmt(dbc).is_none());
            assert!(alloc_desc(dbc).is_none());
            assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
        }
    }

    #[test]
    fn concurrent_disconnect_teardown_and_child_alloc_leaves_no_child() {
        for _ in 0..4 {
            let env = alloc_env();
            let dbc = alloc_dbc(env, WireConnId::new(1)).expect("dbc");
            let dbc_obj = get_dbc(dbc).expect("dbc");
            dbc_obj.mark_connected();
            std::thread::scope(|scope| {
                for worker in 0..4 {
                    scope.spawn(move || {
                        for _ in 0..100 {
                            if worker % 2 == 0 {
                                let _ = alloc_stmt(dbc);
                            } else {
                                let _ = alloc_desc(dbc);
                            }
                        }
                    });
                }
                let dbc_obj = Arc::clone(&dbc_obj);
                scope.spawn(move || {
                    for _ in 0..100 {
                        free_statements(dbc);
                        free_descriptors(dbc);
                        dbc_obj.mark_connected();
                    }
                });
            });

            // Every child still live in the registry is present in the object
            // child sets, and vice versa.
            let (registry_stmts, registry_descs) = {
                let registry = registry_read();
                let mut stmts = Vec::new();
                let mut descs = Vec::new();
                if let Some(children) = registry.children.get(&dbc.get()) {
                    for child in children {
                        match registry.handles.get(child) {
                            Some(HandleObject::Stmt(_)) => stmts.push(*child),
                            Some(HandleObject::Desc(_)) => descs.push(*child),
                            _ => {}
                        }
                    }
                }
                (stmts, descs)
            };
            let object_stmts: Vec<usize> = lock(dbc_obj.statements()).keys().copied().collect();
            let object_descs: Vec<usize> = lock(dbc_obj.descriptors()).iter().copied().collect();
            let mut registry_stmts = registry_stmts;
            let mut registry_descs = registry_descs;
            let mut object_stmts = object_stmts;
            let mut object_descs = object_descs;
            registry_stmts.sort_unstable();
            registry_descs.sort_unstable();
            object_stmts.sort_unstable();
            object_descs.sort_unstable();
            assert_eq!(
                registry_stmts, object_stmts,
                "live registry statements must match the connection's statement set"
            );
            assert_eq!(
                registry_descs, object_descs,
                "live registry descriptors must match the connection's descriptor set"
            );

            // Final teardown closes the connection's child sets.
            free_statements(dbc);
            free_descriptors(dbc);
            assert!(alloc_stmt(dbc).is_none());
            assert!(alloc_desc(dbc).is_none());
            {
                let registry = registry_read();
                assert!(!registry.has_children(dbc.get()));
                assert!(registry.is_dbc_closed(dbc.get()));
            }
            {
                let connection = get_dbc(dbc).expect("dbc");
                assert!(lock(connection.statements()).is_empty());
                assert!(lock(connection.descriptors()).is_empty());
            }

            // Reopening the connection allows new children again.
            get_dbc(dbc).expect("dbc").mark_connected();
            let stmt = alloc_stmt(dbc).expect("stmt after reopen");
            let desc = alloc_desc(dbc).expect("desc after reopen");
            assert!(get_stmt(stmt).is_some());
            assert!(get_desc(desc).is_some());
            free_statements(dbc);
            free_descriptors(dbc);
            assert_eq!(free(SQL_HANDLE_DBC, to_handle(dbc.get())), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, to_handle(env.get())), SQL_SUCCESS);
        }
    }

    fn concurrent_double_free(handle_type: i16, handle: SQLHANDLE) {
        let barrier = std::sync::Barrier::new(2);
        let raw = handle as usize;
        let results: Vec<SQLRETURN> = std::thread::scope(|scope| {
            let mut joins = Vec::new();
            for _ in 0..2 {
                let barrier = &barrier;
                joins.push(scope.spawn(move || {
                    barrier.wait();
                    free(handle_type, raw as SQLHANDLE)
                }));
            }
            joins
                .into_iter()
                .map(|join| join.join().expect("thread"))
                .collect()
        });
        let successes = results.iter().filter(|&&r| r == SQL_SUCCESS).count();
        let invalids = results.iter().filter(|&&r| r == SQL_INVALID_HANDLE).count();
        assert_eq!(results.len(), 2);
        assert_eq!(successes, 1, "exactly one free succeeds: {results:?}");
        assert_eq!(invalids, 1, "the loser is invalid handle: {results:?}");
    }

    #[test]
    fn concurrent_double_free_has_one_winner_for_every_handle_kind() {
        for _ in 0..8 {
            let env = alloc_env();
            let dbc = alloc_dbc(env, WireConnId::new(1)).expect("dbc");
            let stmt = alloc_stmt(dbc).expect("stmt");
            let desc = alloc_desc(dbc).expect("desc");

            concurrent_double_free(SQL_HANDLE_DESC, to_handle(desc.get()));
            concurrent_double_free(SQL_HANDLE_STMT, to_handle(stmt.get()));
            concurrent_double_free(SQL_HANDLE_DBC, to_handle(dbc.get()));
            concurrent_double_free(SQL_HANDLE_ENV, to_handle(env.get()));
        }
    }
}
