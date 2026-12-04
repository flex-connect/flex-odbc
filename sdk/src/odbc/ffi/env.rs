//! Environment entrypoints.

use std::sync::Arc;

use flex_odbc_proto::{AllocEnvRequest, HelloRequest, SetEnvAttrRequest, request, response};

use crate::config::DriverConfig;
use crate::ipc::PROTOCOL_VERSION;
use crate::odbc::handles::{self, Environment};
use crate::odbc::*;
use crate::platform::CommandSpec;
use crate::sidecar::Sidecar;

use super::common::{guard, guard_with_handle, handle_operation};

/// Spawn the sidecar for an environment and run the handshake and `alloc_env`.
pub(super) fn alloc_env(env: &Environment) -> Result<(), String> {
    let loaded = DriverConfig::load()
        .map_err(|error| format!("Unable to load the driver configuration: {error}"))?;

    if !loaded.config.ipc_mode.eq_ignore_ascii_case("pipe") {
        return Err(format!(
            "Unsupported ipc.mode '{}': only 'pipe' is implemented",
            loaded.config.ipc_mode
        ));
    }
    if !loaded.config.protocol_type.eq_ignore_ascii_case("protobuf") {
        return Err(format!(
            "Unsupported protocol.type '{}': only 'protobuf' is implemented",
            loaded.config.protocol_type
        ));
    }

    let spec = CommandSpec::parse(&loaded.config.implementation_cmd, loaded.path.parent())
        .map_err(|error| format!("Cannot launch the sidecar: {error}"))?;
    let timeout = loaded.config.ipc_timeout();
    let sidecar = Sidecar::spawn(&spec, timeout)
        .map_err(|error| format!("Cannot spawn the sidecar: {error}"))?;

    let hello = sidecar.request(
        0,
        request::Body::Hello(HelloRequest {
            min_version: PROTOCOL_VERSION,
            max_version: PROTOCOL_VERSION,
            supports_cancel: true,
        }),
    );
    match hello {
        Ok(response::Body::Hello(hello)) if hello.version == PROTOCOL_VERSION => {
            sidecar.set_supports_cancel(hello.supports_cancel);
        }
        Ok(response::Body::Hello(hello)) => {
            sidecar.shutdown();
            return Err(format!(
                "sidecar selected unsupported protocol version {}",
                hello.version
            ));
        }
        Ok(_) => {
            sidecar.shutdown();
            return Err("sidecar returned an unexpected handshake response".to_owned());
        }
        Err(error) => {
            sidecar.shutdown();
            return Err(format!("sidecar handshake failed: {error}"));
        }
    }

    let opened = sidecar.request(1, request::Body::AllocEnv(AllocEnvRequest {}));
    match opened {
        Ok(response::Body::Operation(operation)) if operation.success => {}
        Ok(response::Body::Operation(operation)) => {
            sidecar.shutdown();
            return Err(if operation.error_message.is_empty() {
                "the sidecar rejected alloc_env".to_owned()
            } else {
                operation.error_message
            });
        }
        Ok(_) => {
            sidecar.shutdown();
            return Err("sidecar returned an unexpected alloc_env response".to_owned());
        }
        Err(error) => {
            sidecar.shutdown();
            return Err(format!("alloc_env failed: {error}"));
        }
    }

    *handles::lock(&env.sidecar) = Some(Arc::new(sidecar));
    env.set_next_request_id(2);
    Ok(())
}

/// Set an environment attribute.
///
/// Only `SQL_ATTR_ODBC_VERSION` is implemented; it must be set before any
/// connection handle is allocated under the environment. Both `SQL_OV_ODBC2`
/// and `SQL_OV_ODBC3` are accepted so the ODBC 2.x allocation wrappers remain
/// usable.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLSetEnvAttr(
    environment_handle: SQLHENV,
    attribute: SQLINTEGER,
    value: SQLPOINTER,
    _string_length: SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_ENV, environment_handle, || {
        let Some(env_id) = handles::from_handle(environment_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(env) = handles::get_env(env_id) else {
            return SQL_INVALID_HANDLE;
        };
        env.diags.clear();

        match attribute {
            SQL_ATTR_ODBC_VERSION => {
                // For this attribute ValuePtr is the integer itself, not a
                // pointer to it.
                let version = value as isize as SQLINTEGER;
                if version != SQL_OV_ODBC2 && version != SQL_OV_ODBC3 {
                    env.diags.set(
                        "HY024",
                        0,
                        format!("Invalid value {version} for SQL_ATTR_ODBC_VERSION"),
                    );
                    return SQL_ERROR;
                }
                if !handles::lock(&env.connections).is_empty() {
                    env.diags.set(
                        "HY010",
                        0,
                        "Function sequence error: SQL_ATTR_ODBC_VERSION must be set before allocating connection handles",
                    );
                    return SQL_ERROR;
                }
                match env.request(request::Body::SetEnvAttr(SetEnvAttrRequest {
                    attribute,
                    value: i64::from(version),
                })) {
                    Ok(response::Body::Operation(operation)) if operation.success => {
                        *handles::lock(&env.odbc_version) = version;
                        SQL_SUCCESS
                    }
                    Ok(response::Body::Operation(operation)) => {
                        handle_operation(&env.diags, operation)
                    }
                    Ok(_) => {
                        env.diags.set(
                            "08001",
                            0,
                            "The sidecar returned an unexpected response to set_env_attr",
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
            _ => {
                env.diags.set(
                    "HY092",
                    0,
                    format!("Unsupported environment attribute {attribute}"),
                );
                SQL_ERROR
            }
        }
    })
}

// -------------------------------------------------------------------------
// ODBC 2.x compatibility wrappers
// -------------------------------------------------------------------------

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLAllocEnv(output_handle: *mut SQLHENV) -> SQLRETURN {
    // SAFETY: the application guarantees a null or writable `output_handle`
    // pointer; `SQLAllocHandle` checks it for null before writing.
    guard(|| unsafe {
        super::allocation::SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, output_handle)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLFreeEnv(environment_handle: SQLHENV) -> SQLRETURN {
    // SAFETY: the handle is only used as an opaque token and never dereferenced.
    guard(|| unsafe { super::allocation::SQLFreeHandle(SQL_HANDLE_ENV, environment_handle) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_env_attr_rejects_invalid_values_and_attributes() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env);
        let env_object = handles::get_env(env).expect("env");

        // SAFETY: freshly allocated handle and valid value pointer.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(handle, SQL_ATTR_ODBC_VERSION, 99isize as SQLPOINTER, 0),
                SQL_ERROR
            );
        }
        assert_eq!(env_object.diags.records()[0].state_str(), "HY024");

        // SAFETY: as above.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(handle, 12_345, std::ptr::null_mut(), 0),
                SQL_ERROR
            );
        }
        assert_eq!(env_object.diags.records()[0].state_str(), "HY092");

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn set_env_attr_after_connection_is_a_sequence_error() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, 1).expect("dbc");

        // SAFETY: valid handles and value pointer.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(
                    handles::to_handle(env),
                    SQL_ATTR_ODBC_VERSION,
                    SQL_OV_ODBC3 as isize as SQLPOINTER,
                    0
                ),
                SQL_ERROR
            );
        }
        let env_object = handles::get_env(env).expect("env");
        assert_eq!(env_object.diags.records()[0].state_str(), "HY010");

        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc)),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env)),
            SQL_SUCCESS
        );
    }
}
