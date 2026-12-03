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
    /// Host-local `SQLSetConnectAttr`/`SQLGetConnectAttr` state.
    pub attributes: crate::odbc::attributes::ConnectionAttributes,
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
            attributes: crate::odbc::attributes::ConnectionAttributes::new(),
            diags: DiagSink::new(),
        }
    }
}
