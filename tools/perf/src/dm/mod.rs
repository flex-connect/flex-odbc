//! The Driver Manager (`--dm`) transport and the machine-tag facts it adds.
//!
//! The tool loads `odbc32.dll` in its own process and forwards the same ODBC
//! entrypoint subset the workload drives. The registered driver DLL is built
//! with the test trust seam, and the fixture certificate is injected into the
//! module named by `FLEX_ODBC_DLL` before any phase runs.

pub(crate) mod client;
pub(crate) mod registry;

/// The environment variable naming the registered driver DLL.
pub(crate) const DLL_ENV: &str = "FLEX_ODBC_DLL";

/// Require `FLEX_ODBC_DLL` before the run spawns a sidecar child.
pub(crate) fn require_environment_dll() -> Result<(), String> {
    match std::env::var_os(DLL_ENV) {
        Some(value) if !value.is_empty() => Ok(()),
        _ => Err(format!(
            "{DLL_ENV} must name the registered driver DLL for --dm"
        )),
    }
}
