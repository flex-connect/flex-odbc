//! Handle registry.
//!
//! Handles are opaque, non-zero integer tokens cast to `SQLHANDLE`; they are
//! never dereferenced. An unknown or stale token misses the registry and yields
//! `SQL_INVALID_HANDLE`.
//!
//! Token IDs increase monotonically and are never reused, so a stale handle can
//! never alias a freshly allocated object.

mod channel;
mod connection;
mod env;
mod ids;
mod registry;
mod statement;

pub(crate) use channel::Channel;
pub use connection::Connection;
pub(crate) use env::connect_plan;
pub use env::{ConfigFailure, EnvReady, Environment};
pub(crate) use env::{Session, SessionEstablishError};
pub use ids::{DbcId, DescId, DescriptorParent, EnvId, StmtId, WireConnId, WireStmtId};
pub use registry::{
    HandleObject, alloc_dbc, alloc_desc, alloc_env, alloc_stmt, free, free_descriptors,
    free_statements, from_handle, get, get_dbc, get_desc, get_env, get_stmt, get_stmt_and_dbc,
    live_handles, to_handle,
};
pub use statement::{
    ColumnFilters, ColumnPrivilegeFilters, DataAtExecutionParameter, DataAtExecutionState,
    DataAtExecutionTarget, ForeignKeyFilters, ParamDataOutcome, ParamDataStep, PrimaryKeyFilters,
    ProcedureColumnFilters, ProceduresFilters, RowNumberState, SpecialColumnFilters, Statement,
    StatisticsFilters, TableFilters, TablePrivilegeFilters, UNKNOWN_ROW_COUNT,
};

use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use crate::sync::MutexExt;

/// The fixed host deadline for notification-only teardown frees (`free_stmt`,
/// and the `disconnect`/`free_connect` pair sent while freeing a DBC).
///
/// No ODBC attribute applies: the application never observes these replies, and
/// a user-set `SQL_ATTR_CONNECTION_TIMEOUT` of 0 must not make the notification
/// unbounded (ADR 0007 decision 7; architecture finding F1).
pub(crate) const TEARDOWN_TIMEOUT: Duration = Duration::from_secs(1);

/// Lock a mutex, recovering from poisoning instead of panicking across the FFI
/// boundary.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock_recover()
}
