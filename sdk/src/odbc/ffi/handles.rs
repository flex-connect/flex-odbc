//! Handle allocation and teardown entrypoints.

use flex_odbc_proto::{AllocConnectRequest, FreeEnvRequest, request, response};

use crate::odbc::handles;
use crate::odbc::*;

use super::common::{guard_with_handle, handle_operation};
use super::connection::release_connection;
use super::env::alloc_env;

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLAllocHandle(
    handle_type: SQLSMALLINT,
    input_handle: SQLHANDLE,
    output_handle: *mut SQLHANDLE,
) -> SQLRETURN {
    // When allocation fails, the diagnostic belongs on the parent handle.
    let parent_type = match handle_type {
        SQL_HANDLE_DBC => SQL_HANDLE_ENV,
        SQL_HANDLE_STMT => SQL_HANDLE_DBC,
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
                        env.diags
                            .set("08001", 0, format!("Sidecar communication failed: {error}"));
                        env.shutdown();
                        SQL_ERROR
                    }
                }
            }
            SQL_HANDLE_STMT => {
                let Some(dbc_id) = handles::from_handle(input_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                match handles::alloc_stmt(dbc_id) {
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
                    match dbc.lifecycle.begin_close() {
                        Ok(()) => release_connection(&dbc),
                        Err(handles::CloseError::ChildrenAllocated) => {
                            dbc.diags.set(
                                "HY010",
                                0,
                                "Function sequence error: the connection still has allocated statements",
                            );
                            return SQL_ERROR;
                        }
                        Err(
                            handles::CloseError::AlreadyClosing
                            | handles::CloseError::AlreadyClosed,
                        ) => {
                            dbc.diags.set(
                                "HY010",
                                0,
                                "Function sequence error: the connection is being freed",
                            );
                            return SQL_ERROR;
                        }
                    }
                }
            }
            SQL_HANDLE_ENV => {
                if let Some(env) = handles::get_env(id) {
                    match env.lifecycle.begin_close() {
                        Ok(()) => {
                            // No connection can be allocated after this point,
                            // so the sidecar cannot be left behind a live
                            // environment handle.
                            let _ = env.request(request::Body::FreeEnv(FreeEnvRequest {}));
                            env.shutdown();
                        }
                        Err(handles::CloseError::ChildrenAllocated) => {
                            env.diags.set(
                                "HY010",
                                0,
                                "Function sequence error: the environment still has allocated connections",
                            );
                            return SQL_ERROR;
                        }
                        Err(
                            handles::CloseError::AlreadyClosing
                            | handles::CloseError::AlreadyClosed,
                        ) => {
                            env.diags.set(
                                "HY010",
                                0,
                                "Function sequence error: the environment is being freed",
                            );
                            return SQL_ERROR;
                        }
                    }
                }
            }
            _ => {}
        }

        handles::free(handle_type, handle)
    })
}
