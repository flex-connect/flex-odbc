//! Test-only helpers shared by the flex-odbc ABI and harness tests.

// This crate is test-only fixture support: its helpers panic on setup failure
// by design, and it has no non-test consumers. Remove when the crate gains
// production callers that can propagate errors.
#![allow(clippy::expect_used, clippy::panic)]

use std::cell::RefCell;
use std::ffi::{OsStr, OsString};

#[cfg(windows)]
mod driver_config;
#[cfg(windows)]
pub use driver_config::{
    DRIVER_NAME, DriverConfigFixture, DriverKey, LAUNCH_ARGS_TEMPLATE, ODBCINI_ROOT_ENV,
    ODBCINST_ROOT_ENV, bound_ports, free_loopback_port, launch_args_for, port_is_open,
    registry_value_name, wait_for_bound_ports, wait_for_port,
};

#[cfg(windows)]
mod grpc_fixture;
#[cfg(windows)]
pub use grpc_fixture::{
    GrpcCommandServer, GrpcForwarder, STDERR_TAIL_CAP, StderrTail, read_capped_line,
    split_command_line,
};

#[cfg(windows)]
mod test_trust;
#[cfg(windows)]
pub use test_trust::DllTrustRootsGuard;

/// Saves the prior value of each environment variable on its first mutation
/// and restores every saved variable in reverse order when dropped.
///
/// A panic inside a test body still runs `Drop`, so a failed assertion cannot
/// leak process-global environment into a later test.
pub struct EnvGuard {
    saved: RefCell<Vec<(&'static str, Option<OsString>)>>,
}

impl EnvGuard {
    pub fn new() -> Self {
        Self {
            saved: RefCell::new(Vec::new()),
        }
    }

    /// Record `key`'s prior value once, before the first mutation.
    fn save(&self, key: &'static str) {
        let mut saved = self.saved.borrow_mut();
        if !saved.iter().any(|(saved_key, _)| *saved_key == key) {
            saved.push((key, std::env::var_os(key)));
        }
    }

    /// Set `key`, saving its prior value if this guard has not touched it.
    pub fn set(&self, key: &'static str, value: impl AsRef<OsStr>) {
        self.save(key);
        // SAFETY: tests that share a variable run serially (--test-threads=1),
        // so no other thread reads or writes the process environment.
        unsafe { std::env::set_var(key, value) };
    }

    /// Remove `key`, saving its prior value if this guard has not touched it.
    pub fn remove(&self, key: &'static str) {
        self.save(key);
        // SAFETY: as in `set`.
        unsafe { std::env::remove_var(key) };
    }
}

impl Default for EnvGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (key, value) in self.saved.get_mut().drain(..).rev() {
            // SAFETY: as in `set`.
            unsafe {
                match value {
                    Some(value) => std::env::set_var(key, value),
                    None => std::env::remove_var(key),
                }
            }
        }
    }
}
