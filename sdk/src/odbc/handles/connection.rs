//! Connection handle.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::odbc::diag::DiagSink;
use crate::odbc::{SQL_COMMIT, SQL_ERROR, SQL_ROLLBACK, SQL_SUCCESS, SQLRETURN, SQLSMALLINT};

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

    /// `SQLEndTran` for a connection scope.
    ///
    /// The host is autocommit-only, so a connected connection has no active
    /// transaction and either valid `CompletionType` is a documented no-op
    /// success. A never-connected or disconnected connection is `08003`; an
    /// invalid completion type is `HY012` and is checked first.
    pub fn end_tran(&self, completion_type: SQLSMALLINT) -> SQLRETURN {
        if completion_type != SQL_COMMIT && completion_type != SQL_ROLLBACK {
            self.diags.set(
                "HY012",
                0,
                format!("Invalid transaction operation code {completion_type}"),
            );
            return SQL_ERROR;
        }
        if !self.connected.load(Ordering::Acquire) {
            self.diags.set("08003", 0, "Connection not open");
            return SQL_ERROR;
        }
        self.diags.clear();
        SQL_SUCCESS
    }
}
