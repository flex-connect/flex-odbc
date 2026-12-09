//! Test-only helpers shared by the flex-odbc ABI and harness tests.

use std::cell::RefCell;
use std::ffi::{OsStr, OsString};

#[cfg(windows)]
mod driver_config;
#[cfg(windows)]
pub use driver_config::{
    DRIVER_NAME, DriverConfigFixture, ODBCINI_ROOT_ENV, ODBCINST_ROOT_ENV, registry_value_name,
};

#[cfg(all(windows, feature = "grpc"))]
mod grpc_fixture;
#[cfg(all(windows, feature = "grpc"))]
pub use grpc_fixture::{GrpcCommandServer, GrpcForwarder, split_command_line};

/// Selects the fixture transport for the process.
pub const TEST_TRANSPORT_ENV: &str = "FLEX_ODBC_TEST_TRANSPORT";

/// The transport a fixture should use, read from [`TEST_TRANSPORT_ENV`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestTransport {
    /// The sidecar command is written as `SidecarCommand` and spawned by the
    /// host over the pipe.
    Pipe,
    /// The fixture mints TLS material and proxies to a per-connection gRPC
    /// child.
    Grpc,
}

/// Read the transport selection.
///
/// Unset or `pipe` selects the pipe; `grpc` selects the gRPC fixture. Any
/// other value is an error, never a silent pipe fallback.
pub fn test_transport() -> TestTransport {
    match std::env::var_os(TEST_TRANSPORT_ENV) {
        None => TestTransport::Pipe,
        Some(value) if value == OsStr::new("pipe") => TestTransport::Pipe,
        Some(value) if value == OsStr::new("grpc") => TestTransport::Grpc,
        Some(value) => panic!(
            "{TEST_TRANSPORT_ENV}={:?} is not supported; use `pipe` or `grpc`",
            value.to_string_lossy()
        ),
    }
}

/// Whether the selected fixture transport is the pipe.
///
/// Pipe-only tests call this to skip their pipe-framing assertions under the
/// gRPC fixture.
pub fn uses_pipe_transport() -> bool {
    test_transport() == TestTransport::Pipe
}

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
