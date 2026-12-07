//! Connection handle.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use crate::odbc::diag::DiagSink;

pub struct Connection {
    pub env: usize,
    /// Identifier assigned by the sidecar for this connection object.
    pub connection_id: u64,
    /// Statements allocated under this connection.
    pub statements: Mutex<HashSet<usize>>,
    /// Explicit descriptors allocated under this connection.
    pub descriptors: Mutex<HashSet<usize>>,
    pub connected: AtomicBool,
    /// Set on the first successful connect and never cleared. The Windows DM
    /// probes host-owned `SQLGetInfo` values on an allocated-but-unconnected
    /// DBC; after a later disconnect the reference's `08003` still applies.
    pub ever_connected: AtomicBool,
    /// Host-local `SQLSetConnectAttr`/`SQLGetConnectAttr` state.
    pub attributes: crate::odbc::attributes::ConnectionAttributes,
    /// Serializes `SQLSetCursorName`'s connection-wide duplicate check and
    /// store, so two concurrent sets cannot both win. It is taken before the
    /// statement-id snapshot and any sibling statement lock; see
    /// [`super::Statement::set_cursor_name`].
    pub cursor_name_lock: Mutex<()>,
    pub diags: DiagSink,
}

impl Connection {
    pub(super) fn new(env: usize, connection_id: u64) -> Self {
        Self {
            env,
            connection_id,
            statements: Mutex::new(HashSet::new()),
            descriptors: Mutex::new(HashSet::new()),
            connected: AtomicBool::new(false),
            ever_connected: AtomicBool::new(false),
            attributes: crate::odbc::attributes::ConnectionAttributes::new(),
            cursor_name_lock: Mutex::new(()),
            diags: DiagSink::new(),
        }
    }
}
