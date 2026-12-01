//! Connection handle.

use std::sync::atomic::AtomicBool;

use crate::odbc::diag::DiagSink;

use super::lifecycle::Lifecycle;

pub struct Connection {
    pub env: usize,
    /// Identifier assigned by the sidecar for this connection object.
    pub connection_id: u64,
    /// Statements allocated under this connection.
    pub lifecycle: Lifecycle,
    pub connected: AtomicBool,
    pub diags: DiagSink,
}

impl Connection {
    pub(super) fn new(env: usize, connection_id: u64) -> Self {
        Self {
            env,
            connection_id,
            lifecycle: Lifecycle::new(),
            connected: AtomicBool::new(false),
            diags: DiagSink::new(),
        }
    }
}
