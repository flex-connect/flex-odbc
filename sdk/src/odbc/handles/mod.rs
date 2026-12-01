//! Handle registry.
//!
//! Handles are opaque, non-zero integer tokens cast to `SQLHANDLE`; they are
//! never dereferenced. An unknown or stale token misses the registry and yields
//! `SQL_INVALID_HANDLE`.
//!
//! Token IDs increase monotonically and are never reused, so a stale handle can
//! never alias a freshly allocated object.

mod connection;
mod environment;
mod lifecycle;
mod registry;
mod statement;

pub use connection::Connection;
pub use environment::Environment;
pub use lifecycle::{CloseError, Lifecycle, State};
pub use registry::{
    HandleObject, alloc_dbc, alloc_env, alloc_stmt, free, from_handle, get, get_dbc, get_env,
    get_stmt, live_handles, to_handle,
};
pub use statement::Statement;

use std::sync::{Mutex, MutexGuard};

/// Lock a mutex, recovering from poisoning instead of panicking across the FFI
/// boundary.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
