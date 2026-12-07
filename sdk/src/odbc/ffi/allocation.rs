//! Handle allocation and teardown entrypoints.

use std::sync::atomic::Ordering;

use flex_odbc_proto::{AllocConnectRequest, FreeEnvRequest, request, response};

use crate::odbc::handles;
use crate::odbc::*;

use super::common::{guard_with_handle, handle_operation};
use super::connection::release_connection;
use super::env::alloc_env;
use super::statement::notify_free_stmt;

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLAllocHandle(
    handle_type: SQLSMALLINT,
    input_handle: SQLHANDLE,
    output_handle: *mut SQLHANDLE,
) -> SQLRETURN {
    // When allocation fails, the diagnostic belongs on the parent handle.
    let parent_type = match handle_type {
        SQL_HANDLE_DBC => SQL_HANDLE_ENV,
        SQL_HANDLE_STMT | SQL_HANDLE_DESC => SQL_HANDLE_DBC,
        _ => 0,
    };

    guard_with_handle(parent_type, input_handle, || {
        if output_handle.is_null() {
            return SQL_INVALID_HANDLE;
        }
        // SAFETY: checked non-null above.
        unsafe { *output_handle = SQL_NULL_HANDLE };

        match handle_type {
            SQL_HANDLE_ENV => {
                let env_id = handles::alloc_env();
                let Some(env) = handles::get_env(env_id) else {
                    return SQL_INVALID_HANDLE;
                };
                if let Err(error) = alloc_env(&env) {
                    // Environment allocation has no handle to carry a
                    // diagnostic, so the details go to stderr.
                    eprintln!("flex-odbc: SQLAllocHandle(ENV) failed: {error}");
                    let _ = handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id));
                    return SQL_ERROR;
                }
                // SAFETY: checked non-null above.
                unsafe { *output_handle = handles::to_handle(env_id) };
                SQL_SUCCESS
            }
            SQL_HANDLE_DBC => {
                let Some(env_id) = handles::from_handle(input_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                let Some(env) = handles::get_env(env_id) else {
                    return SQL_INVALID_HANDLE;
                };
                env.diags.clear();
                if env.config_failure().is_some() {
                    // A config-failed environment is host-only; the connection
                    // carries no sidecar id and surfaces the failure on connect.
                    return match handles::alloc_dbc(env_id, 0) {
                        Some(id) => {
                            // SAFETY: checked non-null above.
                            unsafe { *output_handle = handles::to_handle(id) };
                            SQL_SUCCESS
                        }
                        None => SQL_INVALID_HANDLE,
                    };
                }
                match env.request(request::Body::AllocConnect(AllocConnectRequest {})) {
                    Ok(response::Body::Operation(operation)) if operation.success => {
                        if operation.connection_id == 0 {
                            env.diags.set(
                                "08001",
                                0,
                                "The sidecar returned an invalid connection id (0)",
                            );
                            return SQL_ERROR;
                        }
                        match handles::alloc_dbc(env_id, operation.connection_id) {
                            Some(id) => {
                                // SAFETY: checked non-null above.
                                unsafe { *output_handle = handles::to_handle(id) };
                                SQL_SUCCESS
                            }
                            None => SQL_INVALID_HANDLE,
                        }
                    }
                    Ok(response::Body::Operation(operation)) => {
                        handle_operation(&env.diags, operation)
                    }
                    Ok(_) => {
                        env.diags.set(
                            "08001",
                            0,
                            "The sidecar returned an unexpected response to alloc_connect",
                        );
                        SQL_ERROR
                    }
                    Err(error) => {
                        let sql_state = if error.is_auth_failure() {
                            "08S01"
                        } else {
                            "08001"
                        };
                        env.diags.set(
                            sql_state,
                            0,
                            format!("Sidecar communication failed: {error}"),
                        );
                        if !error.transport_applied_fate() {
                            env.shutdown();
                        }
                        SQL_ERROR
                    }
                }
            }
            SQL_HANDLE_STMT | SQL_HANDLE_DESC => {
                let Some(dbc_id) = handles::from_handle(input_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                let Some(dbc) = handles::get_dbc(dbc_id) else {
                    return SQL_INVALID_HANDLE;
                };
                // Diagnostics belong on the parent handle this call operates on.
                dbc.diags.clear();
                if !dbc.connected.load(Ordering::Acquire) {
                    dbc.diags.set("08003", 0, "Connection not open");
                    return SQL_ERROR;
                }
                // Statements and descriptors share the connection's
                // allocation gate and diagnostic behavior.
                let allocated = if handle_type == SQL_HANDLE_STMT {
                    handles::alloc_stmt(dbc_id)
                } else {
                    handles::alloc_desc(dbc_id)
                };
                match allocated {
                    Some(id) => {
                        // SAFETY: checked non-null above.
                        unsafe { *output_handle = handles::to_handle(id) };
                        SQL_SUCCESS
                    }
                    None => SQL_INVALID_HANDLE,
                }
            }
            _ => SQL_ERROR,
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLFreeHandle(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
) -> SQLRETURN {
    guard_with_handle(handle_type, handle, || {
        let Some(id) = handles::from_handle(handle) else {
            return SQL_INVALID_HANDLE;
        };

        match handle_type {
            SQL_HANDLE_DBC => {
                if let Some(dbc) = handles::get_dbc(id) {
                    if !handles::lock(&dbc.statements).is_empty() {
                        dbc.diags.set(
                            "HY010",
                            0,
                            "Function sequence error: the connection still has allocated statements",
                        );
                        return SQL_ERROR;
                    }
                    if !handles::lock(&dbc.descriptors).is_empty() {
                        dbc.diags.set(
                            "HY010",
                            0,
                            "Function sequence error: the connection still has allocated descriptors",
                        );
                        return SQL_ERROR;
                    }
                    release_connection(&dbc);
                }
            }
            SQL_HANDLE_ENV => {
                if let Some(env) = handles::get_env(id) {
                    if !handles::lock(&env.connections).is_empty() {
                        env.diags.set(
                            "HY010",
                            0,
                            "Function sequence error: the environment still has allocated connections",
                        );
                        return SQL_ERROR;
                    }
                    let _ = env.request(request::Body::FreeEnv(FreeEnvRequest {}));
                    env.shutdown();
                }
            }
            SQL_HANDLE_STMT => notify_free_stmt(id),
            _ => {}
        }

        handles::free(handle_type, handle)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    use crate::config::CONFIG_PATH_ENV;

    /// Sets the process-global `FLEX_ODBC_CONFIG` for a test and clears it on
    /// drop, so a panic does not leak it into the next test.
    struct ConfigGuard;

    impl ConfigGuard {
        fn set(path: &Path) -> Self {
            // SAFETY: the SDK tests run with --test-threads=1.
            unsafe { std::env::set_var(CONFIG_PATH_ENV, path) };
            Self
        }
    }

    impl Drop for ConfigGuard {
        fn drop(&mut self) {
            // SAFETY: as above.
            unsafe { std::env::remove_var(CONFIG_PATH_ENV) };
        }
    }

    fn config_failed_environment() -> (tempfile::TempDir, SQLHANDLE) {
        let temp = tempfile::tempdir().expect("tempdir");
        let missing = temp.path().join("missing.properties");
        let _config = ConfigGuard::set(&missing);
        let mut handle: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `handle` is writable and the input handle is null.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut handle) },
            SQL_SUCCESS
        );
        // The guard has cleared `FLEX_ODBC_CONFIG`; the environment keeps the
        // failure it recorded during allocation.
        (temp, handle)
    }

    fn allocate_dbc(env: SQLHANDLE) -> SQLHANDLE {
        let mut handle: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `handle` is writable and `env` is a live environment handle.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_DBC, env, &mut handle) },
            SQL_SUCCESS
        );
        assert!(!handle.is_null());
        handle
    }

    fn env_id(handle: SQLHANDLE) -> usize {
        handles::from_handle(handle).expect("handle")
    }

    #[test]
    fn alloc_handle_dbc_on_config_failed_env_is_host_only() {
        let (_temp, env_handle) = config_failed_environment();
        let dbc_handle = allocate_dbc(env_handle);

        let dbc_id = env_id(dbc_handle);
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        assert_eq!(dbc.connection_id, 0);
        assert!(!dbc.connected.load(Ordering::Acquire));
        let env = handles::get_env(env_id(env_handle)).expect("env");
        assert!(handles::lock(&env.connections).contains(&dbc_id));

        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc_handle) },
            SQL_SUCCESS
        );
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env_handle) },
            SQL_SUCCESS
        );
    }

    #[test]
    fn alloc_handle_stmt_on_config_failed_dbc_is_08003() {
        let (_temp, env_handle) = config_failed_environment();
        let dbc_handle = allocate_dbc(env_handle);

        let mut stmt: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `stmt` is writable and `dbc_handle` is live.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_STMT, dbc_handle, &mut stmt) },
            SQL_ERROR
        );
        assert!(stmt.is_null());
        let dbc = handles::get_dbc(env_id(dbc_handle)).expect("dbc");
        assert_eq!(dbc.diags.records()[0].state_str(), "08003");

        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc_handle) },
            SQL_SUCCESS
        );
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env_handle) },
            SQL_SUCCESS
        );
    }

    #[test]
    fn alloc_handle_desc_on_config_failed_dbc_is_08003() {
        let (_temp, env_handle) = config_failed_environment();
        let dbc_handle = allocate_dbc(env_handle);

        let mut desc: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `desc` is writable and `dbc_handle` is live.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_DESC, dbc_handle, &mut desc) },
            SQL_ERROR
        );
        assert!(desc.is_null());
        let dbc = handles::get_dbc(env_id(dbc_handle)).expect("dbc");
        assert_eq!(dbc.diags.records()[0].state_str(), "08003");

        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc_handle) },
            SQL_SUCCESS
        );
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env_handle) },
            SQL_SUCCESS
        );
    }

    #[test]
    fn free_handle_env_with_live_config_failed_dbc_is_hy010() {
        let (_temp, env_handle) = config_failed_environment();
        let dbc_handle = allocate_dbc(env_handle);

        // SAFETY: both handles are live.
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env_handle) },
            SQL_ERROR
        );
        let env = handles::get_env(env_id(env_handle)).expect("env");
        assert_eq!(env.diags.records()[0].state_str(), "HY010");

        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc_handle) },
            SQL_SUCCESS
        );
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env_handle) },
            SQL_SUCCESS
        );
    }

    #[test]
    fn free_handle_dbc_on_config_failed_env_succeeds_without_sidecar() {
        let (_temp, env_handle) = config_failed_environment();
        let dbc_handle = allocate_dbc(env_handle);

        // SAFETY: both handles are live.
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc_handle) },
            SQL_SUCCESS
        );
        let env = handles::get_env(env_id(env_handle)).expect("env");
        assert!(handles::lock(&env.connections).is_empty());
        assert!(handles::lock(&env.sidecar).is_none());

        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env_handle) },
            SQL_SUCCESS
        );
    }
}
