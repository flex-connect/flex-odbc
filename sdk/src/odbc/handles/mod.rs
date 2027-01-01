//! Handle registry and parent-child handle relationships.
//!
//! Handles are opaque, non-zero integer tokens cast to `SQLHANDLE`; they are
//! never dereferenced. An unknown or stale token misses the registry and yields
//! `SQL_INVALID_HANDLE`.
//!
//! Token IDs increase monotonically and are never reused, so a stale handle can
//! never alias a freshly allocated object.
//!
//! A connection holds an explicit `parent` reference to its `Environment` and a
//! statement holds one to its `Connection`, so domain code traverses the parent
//! chain without another registry look-up. Parents track their children through
//! `Weak` maps (`Environment.connections`, `Connection.statements`): an upgrade
//! observes a concurrent free, and freeing a child removes its token from the
//! parent map before the registry entry is dropped.

mod channel;
mod connection;
mod descriptor;
mod env;
mod env_refresh;
mod finish;
mod ids;
mod info;
mod poison;
mod registry;
mod statement;

pub use connection::Connection;
pub use descriptor::Descriptor;
pub(crate) use descriptor::{
    ard_interval_precision, ard_interval_precisions, set_param_bind_offset_ptr,
    set_param_bind_type, set_param_operation_ptr, set_param_processed_ptr, set_param_set_size,
    set_param_status_ptr, set_row_array_size, set_row_bind_offset_ptr, set_row_bind_type,
    set_row_operation_ptr, set_row_status_ptr, set_rows_fetched_ptr,
};
pub use env::{ConfigFailure, EnvReady, Environment};
pub(crate) use env::{Session, SessionEstablishError};
pub(crate) use finish::finish_dbc;
pub(crate) use finish::{finish, finish_session};
pub(crate) use ids::DescriptorParent;
pub use ids::{DbcId, DescId, EnvId, StmtId, WireConnId, WireStmtId};
pub(crate) use info::{post_info_error, txn_capable_value};
#[cfg(test)]
pub(crate) use registry::alloc_env_with_connector;
#[cfg(test)]
pub(crate) use registry::live_handles;
pub use registry::{
    HandleObject, alloc_dbc, alloc_desc, alloc_env, alloc_stmt, free, free_descriptors,
    free_statements, from_handle, get, get_dbc, get_desc, get_env, get_stmt, to_handle,
};
pub(crate) use registry::{alloc_env_object, env_object, free_environment_object, is_live};
pub(crate) use statement::AsyncPoll;
pub use statement::{
    ColumnDaeCompletion, ColumnDaeValues, ColumnFilters, ColumnPrivilegeFilters,
    DataAtExecutionColumn, DataAtExecutionParameter, DataAtExecutionState, DataAtExecutionTarget,
    ForeignKeyFilters, ParamDataOutcome, ParamDataStep, PrimaryKeyFilters, ProcedureColumnFilters,
    ProceduresFilters, RowNumberState, SpecialColumnFilters, Statement, StatisticsFilters,
    StreamedOrdinal, StreamedParamDataStep, StreamedParameter, StreamedSet, TableFilters,
    TablePrivilegeFilters, UNKNOWN_ROW_COUNT,
};

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use crate::sync::MutexExt;

/// Whether a handle is unusable after a caught panic or a recovered lock
/// poison (FFI009-assert-unwind-safe-poison-locks).
#[derive(Default)]
pub(crate) struct PoisonFlag(AtomicBool);

impl PoisonFlag {
    /// Mark the handle poisoned.
    pub(crate) fn poison(&self) {
        self.0.store(true, Ordering::Release);
    }

    /// Whether the handle has been poisoned.
    pub(crate) fn is_poisoned(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// The fixed host deadline for notification-only teardown frees (`free_stmt`,
/// and the `disconnect`/`free_connect` pair sent while freeing a DBC).
///
/// No ODBC attribute applies: the application never observes these replies, and
/// a user-set `SQL_ATTR_CONNECTION_TIMEOUT` of 0 must not make the notification
/// unbounded (ADR 0044 decision 1; architecture finding ARC001).
pub(crate) const TEARDOWN_TIMEOUT: Duration = Duration::from_secs(1);

/// Lock a mutex, recovering from poisoning instead of panicking across the FFI
/// boundary. Recovery is reported to the FFI firewall so the handle is
/// poisoned instead of reused.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock_recover()
}
