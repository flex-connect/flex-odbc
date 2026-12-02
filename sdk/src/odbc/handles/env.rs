//! Environment handle.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use flex_odbc_proto::{request, response};

use crate::error::IpcError;
use crate::odbc::SQLINTEGER;
use crate::odbc::diag::DiagSink;
use crate::sidecar::Sidecar;

use super::lock;

pub struct Environment {
    pub odbc_version: Mutex<SQLINTEGER>,
    /// Connections allocated under this environment.
    pub connections: Mutex<HashSet<usize>>,
    /// The sidecar process for this environment, spawned at allocation.
    pub sidecar: Mutex<Option<Sidecar>>,
    pub diags: DiagSink,
    next_request_id: AtomicU64,
}

impl Environment {
    pub(super) fn new() -> Self {
        Self {
            odbc_version: Mutex::new(crate::odbc::SQL_OV_ODBC3),
            connections: Mutex::new(HashSet::new()),
            sidecar: Mutex::new(None),
            diags: DiagSink::new(),
            next_request_id: AtomicU64::new(0),
        }
    }

    /// Continue request numbering after the handshake used ids 0 and 1.
    pub fn set_next_request_id(&self, value: u64) {
        self.next_request_id.store(value, Ordering::Relaxed);
    }

    /// Send one request to this environment's sidecar.
    ///
    /// The sidecar is shared by every connection under the environment, so the
    /// guard is held for the whole round-trip and calls serialize.
    pub fn request(&self, body: request::Body) -> Result<response::Body, IpcError> {
        let mut guard = lock(&self.sidecar);
        let sidecar = guard.as_mut().ok_or(IpcError::Closed)?;
        // Allocate the id under the lock so wire order matches id order.
        let request_id = self.next_request_id.fetch_add(1, Ordering::Relaxed);
        sidecar.request(request_id, body)
    }

    /// Terminate the sidecar, if present. Idempotent.
    pub fn shutdown(&self) {
        if let Some(mut sidecar) = lock(&self.sidecar).take() {
            sidecar.shutdown();
        }
    }
}
