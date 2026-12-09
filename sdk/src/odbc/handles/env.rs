//! Environment handle.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flex_odbc_proto::{request, response};

use crate::error::{ConfigError, IpcError};
use crate::odbc::auth::AuthCapabilities;
use crate::odbc::diag::DiagSink;
use crate::odbc::{
    SQL_COMMIT, SQL_ERROR, SQL_ROLLBACK, SQL_SUCCESS, SQLINTEGER, SQLRETURN, SQLSMALLINT,
};
use crate::sidecar::{CancelOutcome, CancelTarget, Sidecar};

use super::lock;

/// A driver-configuration failure discovered while allocating an environment.
///
/// The environment handle is still returned `SQL_SUCCESS`; the failure is
/// surfaced by the connect entrypoints on the connection handle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigFailure {
    pub sql_state: &'static str,
    pub message: String,
}

pub struct Environment {
    pub odbc_version: Mutex<SQLINTEGER>,
    /// Connections allocated under this environment.
    pub connections: Mutex<HashSet<usize>>,
    /// The sidecar process for this environment, spawned at allocation.
    ///
    /// Cloned out of the mutex before a round trip so the lock is never held
    /// across the wait (ADR 0002 decision 3).
    pub sidecar: Mutex<Option<Arc<Sidecar>>>,
    /// The configuration failure that prevented spawning a sidecar, if any.
    /// A failed environment is host-only and every connect reports this.
    config_failure: Mutex<Option<ConfigFailure>>,
    /// The base directory the configuration loader resolved (the DLL
    /// directory). Relative auth secret paths resolve against it (ADR 0009 §2).
    config_base: Mutex<Option<PathBuf>>,
    pub diags: DiagSink,
    next_request_id: AtomicU64,
}

impl Environment {
    pub(super) fn new() -> Self {
        Self {
            odbc_version: Mutex::new(crate::odbc::SQL_OV_ODBC3),
            connections: Mutex::new(HashSet::new()),
            sidecar: Mutex::new(None),
            config_failure: Mutex::new(None),
            config_base: Mutex::new(None),
            diags: DiagSink::new(),
            next_request_id: AtomicU64::new(0),
        }
    }

    /// Record a configuration discovery failure and its classified SQLSTATE.
    pub fn record_config_failure(&self, error: &ConfigError) {
        *lock(&self.config_failure) = Some(ConfigFailure {
            sql_state: error.sql_state(),
            message: error.to_string(),
        });
    }

    /// Record a configuration that loaded but cannot be used (`IM001`).
    pub fn record_config_state(&self, sql_state: &'static str, message: String) {
        *lock(&self.config_failure) = Some(ConfigFailure { sql_state, message });
    }

    /// The stored configuration failure, if discovery failed.
    pub fn config_failure(&self) -> Option<ConfigFailure> {
        lock(&self.config_failure).clone()
    }

    /// Record the base directory the loader resolved.
    pub fn set_config_base(&self, base: Option<PathBuf>) {
        *lock(&self.config_base) = base;
    }

    /// The directory relative auth secret paths resolve against.
    pub fn config_base(&self) -> Option<PathBuf> {
        lock(&self.config_base).clone()
    }

    /// The sidecar's advertised auth capabilities, or neither bit when the
    /// environment is host-only.
    pub fn auth_capabilities(&self) -> AuthCapabilities {
        lock(&self.sidecar)
            .as_ref()
            .map(|sidecar| sidecar.auth_capabilities())
            .unwrap_or_default()
    }

    /// Whether the connected sidecar advertised a static cursor. A host-only
    /// environment has no sidecar and reports false.
    pub fn supports_static_cursor(&self) -> bool {
        lock(&self.sidecar)
            .as_ref()
            .is_some_and(|sidecar| sidecar.supports_static_cursor())
    }

    /// Continue request numbering after the handshake used ids 0 and 1.
    pub fn set_next_request_id(&self, value: u64) {
        self.next_request_id.store(value, Ordering::Relaxed);
    }

    /// Send one request to this environment's sidecar under `deadline`.
    ///
    /// The sidecar handle is cloned and the environment lock released before
    /// the round trip; the sidecar's own round-trip slot preserves one data
    /// request at a time. `None` waits without a deadline.
    pub fn request(
        &self,
        body: request::Body,
        deadline: Option<Duration>,
    ) -> Result<response::Body, IpcError> {
        let sidecar = lock(&self.sidecar)
            .as_ref()
            .cloned()
            .ok_or(IpcError::Closed)?;
        let request_id = self.next_request_id.fetch_add(1, Ordering::Relaxed);
        sidecar.request(request_id, body, deadline)
    }

    /// Send a cancel frame for the in-flight request `target` names.
    ///
    /// This does not take the sidecar's round-trip slot: cancellation is
    /// out-of-band control (ADR 0002 decision 4). With no sidecar nothing can
    /// be in flight, so the outcome is [`CancelOutcome::NoOperation`].
    pub fn cancel(&self, target: CancelTarget) -> CancelOutcome {
        let Some(sidecar) = lock(&self.sidecar).as_ref().cloned() else {
            return CancelOutcome::NoOperation;
        };
        let request_id = self.next_request_id.fetch_add(1, Ordering::Relaxed);
        sidecar.cancel(request_id, target)
    }

    /// Terminate the sidecar, if present. Idempotent.
    pub fn shutdown(&self) {
        let sidecar = lock(&self.sidecar).take();
        if let Some(sidecar) = sidecar {
            sidecar.shutdown();
        }
    }

    /// `SQLEndTran` for an environment scope.
    ///
    /// The host keeps no active transaction on any connection, so a valid
    /// `CompletionType` is a host-local no-op that succeeds, whether the
    /// environment has no connections, unconnected ones, connected ones, or a
    /// stored configuration failure. An invalid completion type is `HY012` on
    /// this environment.
    pub fn end_tran(&self, completion_type: SQLSMALLINT) -> SQLRETURN {
        if completion_type != SQL_COMMIT && completion_type != SQL_ROLLBACK {
            self.diags.set(
                "HY012",
                0,
                format!("Invalid transaction operation code {completion_type}"),
            );
            return SQL_ERROR;
        }
        self.diags.clear();
        SQL_SUCCESS
    }
}
