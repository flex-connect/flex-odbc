//! Environment entrypoints.

use std::sync::Arc;
use std::time::Duration;

use flex_odbc_proto::{AllocEnvRequest, HelloRequest, SetEnvAttrRequest, request, response};

use crate::config::DriverConfig;
use crate::error::{IpcError, SidecarError};
use crate::ipc::PROTOCOL_VERSION;
use crate::odbc::auth::AuthCapabilities;
use crate::odbc::handles::{self, Environment};
use crate::odbc::*;
use crate::sidecar::Sidecar;

use super::common::{
    guard, guard_with_handle, handle_operation, handle_operation_ref, operation_succeeded,
};

/// The fixed host deadline for the environment's `hello` and `alloc_env`
/// handshake, and for environment-level lifecycle requests that have no DBC
/// attribute yet. No ODBC timeout attribute applies before a DBC exists
/// (ADR 0007 decision 7).
pub(super) const ENV_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);

/// The fixed host deadline for notification-only teardown frees (`free_stmt`,
/// and the `disconnect`/`free_connect` pair sent while freeing a DBC).
///
/// No ODBC attribute applies: the application never observes these replies, and
/// a user-set `SQL_ATTR_CONNECTION_TIMEOUT` of 0 must not make the notification
/// unbounded (ADR 0007 decision 7; architecture finding F1).
pub(super) const TEARDOWN_TIMEOUT: Duration = Duration::from_secs(1);

#[cfg(test)]
thread_local! {
    static ENV_HANDSHAKE_TIMEOUT_OVERRIDE: std::cell::Cell<Option<Duration>> =
        const { std::cell::Cell::new(None) };
}

/// The handshake deadline. A unit test can shorten it so the 30 s constant is
/// not slept through.
pub(super) fn env_handshake_deadline() -> Duration {
    #[cfg(test)]
    if let Some(deadline) = ENV_HANDSHAKE_TIMEOUT_OVERRIDE.with(std::cell::Cell::get) {
        return deadline;
    }
    ENV_HANDSHAKE_TIMEOUT
}

/// Connect the sidecar for an environment and run the handshake and
/// `alloc_env`.
///
/// A configuration discovery failure does not fail the allocation: the
/// environment is returned host-only with the failure stored for the connect
/// entrypoints. A configuration that loaded but cannot be used also returns a
/// host-only environment with a stored `IM001`, including local TLS material
/// and credential defects. A TLS handshake, trust, or hostname failure is an
/// establish-time transport failure and stores `08001`. `alloc_env`
/// rejections are errors with no handle.
pub(super) fn alloc_env(env: &Environment) -> Result<(), String> {
    let loaded = match DriverConfig::load() {
        Ok(loaded) => loaded,
        Err(error) => {
            env.record_config_failure(&error);
            return Ok(());
        }
    };

    let plan = match loaded.config.grpc_client_plan(&loaded.base) {
        Ok(plan) => plan,
        Err(error) => {
            // Local material and credential defects are IM001, not an
            // authentication failure.
            env.record_config_failure(&error);
            return Ok(());
        }
    };
    let sidecar = match Sidecar::connect_grpc(&plan) {
        Ok(sidecar) => sidecar,
        Err(SidecarError::Config(error)) => {
            env.record_config_failure(&error);
            return Ok(());
        }
        Err(error) => {
            // A TLS handshake, trust, or hostname failure is an establish-time
            // transport failure (ADR 0008 §5).
            env.record_config_state("08001", format!("Cannot connect to the sidecar: {error}"));
            return Ok(());
        }
    };
    finish_alloc_env(sidecar, env)
}

/// Why the establish phase failed.
enum EstablishFailure {
    /// The channel, handshake, or first call failed at the transport level.
    Transport(String),
    /// The handshake deadline expired. It follows the establish-time rule
    /// rather than failing the allocation.
    Timeout(String),
    /// The peer reported a per-request server failure. The response is a
    /// `HY000` failure of the establishing call, not a dead channel.
    Server(String),
    /// The sidecar answered `alloc_env` but rejected it.
    Rejected(String),
}

impl EstablishFailure {
    fn from_ipc(context: &str, error: IpcError) -> Self {
        let message = format!("{context}: {error}");
        if matches!(error, IpcError::Timeout { .. }) {
            Self::Timeout(message)
        } else if error.is_server_failure() {
            Self::Server(message)
        } else {
            Self::Transport(message)
        }
    }
}

/// Run the `hello` and `alloc_env` handshake and install the session.
///
/// Any transport-level failure before the session exists leaves a host-only
/// environment with `08001` stored for the connect entrypoints (ADR 0008 §5).
/// A server-reported per-request failure leaves a host-only environment with
/// `HY000`: the channel was intact, but no session was installed. An
/// `alloc_env` rejection is an allocation error with no handle.
fn finish_alloc_env(sidecar: Sidecar, env: &Environment) -> Result<(), String> {
    match run_handshake(&sidecar) {
        Ok(()) => {
            install_sidecar(sidecar, env);
            Ok(())
        }
        Err(EstablishFailure::Transport(message) | EstablishFailure::Timeout(message)) => {
            sidecar.shutdown();
            env.record_config_state("08001", message);
            Ok(())
        }
        Err(EstablishFailure::Server(message)) => {
            // The uninstalled transport is cleaned up; there is no environment
            // session to keep alive.
            sidecar.shutdown();
            env.record_config_state("HY000", message);
            Ok(())
        }
        Err(EstablishFailure::Rejected(message)) => {
            sidecar.shutdown();
            Err(message)
        }
    }
}

fn install_sidecar(sidecar: Sidecar, env: &Environment) {
    *handles::lock(&env.sidecar) = Some(Arc::new(sidecar));
    env.set_next_request_id(2);
}

/// Send `hello` and `alloc_env`, classifying a transport failure separately
/// from an `alloc_env` rejection.
fn run_handshake(sidecar: &Sidecar) -> Result<(), EstablishFailure> {
    let deadline = Some(env_handshake_deadline());
    let hello = sidecar.request(
        0,
        request::Body::Hello(HelloRequest {
            min_version: PROTOCOL_VERSION,
            max_version: PROTOCOL_VERSION,
            supports_cancel: true,
            supports_auth_material: true,
            supports_auth_config: true,
            supports_static_cursor: true,
            supports_auth_refresh: true,
        }),
        deadline,
    );
    match hello {
        Ok(response::Body::Hello(hello)) if hello.version == PROTOCOL_VERSION => {
            sidecar.set_supports_cancel(hello.supports_cancel);
            sidecar.set_supports_static_cursor(hello.supports_static_cursor);
            sidecar.set_supports_auth_refresh(hello.supports_auth_refresh);
            sidecar.set_auth_capabilities(AuthCapabilities {
                supports_auth_material: hello.supports_auth_material,
                supports_auth_config: hello.supports_auth_config,
            });
        }
        Ok(response::Body::Hello(hello)) => {
            return Err(EstablishFailure::Transport(format!(
                "sidecar selected unsupported protocol version {}",
                hello.version
            )));
        }
        Ok(_) => {
            return Err(EstablishFailure::Transport(
                "sidecar returned an unexpected handshake response".to_owned(),
            ));
        }
        Err(error) => {
            return Err(EstablishFailure::from_ipc(
                "sidecar handshake failed",
                error,
            ));
        }
    }

    let opened = sidecar.request(1, request::Body::AllocEnv(AllocEnvRequest {}), deadline);
    match opened {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => Ok(()),
        Ok(response::Body::Operation(operation)) => Err(EstablishFailure::Rejected(
            if operation.error_message.is_empty() {
                "the sidecar rejected alloc_env".to_owned()
            } else {
                operation.error_message
            },
        )),
        Ok(_) => Err(EstablishFailure::Transport(
            "sidecar returned an unexpected alloc_env response".to_owned(),
        )),
        Err(error) => Err(EstablishFailure::from_ipc("alloc_env failed", error)),
    }
}

/// Set an environment attribute.
///
/// `SQL_ATTR_ODBC_VERSION` must be set before any connection handle is
/// allocated under the environment. Both `SQL_OV_ODBC2` and `SQL_OV_ODBC3` are
/// accepted so the ODBC 2.x allocation wrappers remain usable.
/// `SQL_OV_ODBC3_80` is above this driver's ODBC 3.5 conformance target and is
/// rejected with `HY024`.
///
/// `SQL_ATTR_OUTPUT_NTS` accepts `SQL_TRUE` and stores no state: the getter
/// always reports `SQL_TRUE`. It is allowed before or after a connection and on
/// a host-only environment because it sends no sidecar frame and touches no
/// sequence-gated value. `SQL_FALSE` is `HYC00`; any other integer is `HY024`.
///
/// `SQL_ATTR_CP_MATCH` is a valid ODBC 3.0 environment attribute the Driver
/// Manager implements, not the driver, so it is `HYC00`. The attribute id is
/// matched before the value: every `ValuePtr` (the defined match modes or a
/// null pointer) is `HYC00` and stores no state. Any other attribute id is
/// `HY092`.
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
                if env.config_failure().is_some() {
                    // There is no sidecar to tell; the environment is host-only
                    // and the connect entrypoints report the stored failure.
                    *handles::lock(&env.odbc_version) = version;
                    return SQL_SUCCESS;
                }
                match env.request(
                    request::Body::SetEnvAttr(SetEnvAttrRequest {
                        attribute,
                        value: i64::from(version),
                    }),
                    Some(env_handshake_deadline()),
                ) {
                    Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
                        *handles::lock(&env.odbc_version) = version;
                        handle_operation_ref(&env.diags, &operation)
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
                        let sql_state = if error.is_server_failure() {
                            "HY000"
                        } else if error.is_auth_failure() {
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
            SQL_ATTR_OUTPUT_NTS => {
                // For this attribute ValuePtr is the integer itself, not a
                // pointer to it. The set is host-local and stores no state: the
                // getter always reports SQL_TRUE, and no connection or sidecar
                // gate applies.
                let requested = value as isize as SQLINTEGER;
                if requested == SQL_TRUE as SQLINTEGER {
                    SQL_SUCCESS
                } else if requested == SQL_FALSE as SQLINTEGER {
                    env.diags.set(
                        "HYC00",
                        0,
                        "Optional feature not implemented: SQL_ATTR_OUTPUT_NTS cannot be SQL_FALSE",
                    );
                    SQL_ERROR
                } else {
                    env.diags.set(
                        "HY024",
                        0,
                        format!("Invalid value {requested} for SQL_ATTR_OUTPUT_NTS"),
                    );
                    SQL_ERROR
                }
            }
            SQL_ATTR_CP_MATCH => {
                // A valid ODBC 3.0 environment attribute implemented by the
                // Driver Manager, not the driver. The id is matched before the
                // value, so any ValuePtr is HYC00 and no state is stored.
                env.diags.set(
                    "HYC00",
                    0,
                    "Optional feature not implemented: SQL_ATTR_CP_MATCH is implemented by the Driver Manager",
                );
                SQL_ERROR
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

/// The fixed `SQL_ATTR_OUTPUT_NTS` value: `SQL_TRUE`, written at 32-bit width.
const OUTPUT_NTS_TRUE: SQLUINTEGER = 1;

/// Get an environment attribute.
///
/// Host-local: reads the stored `SQL_ATTR_ODBC_VERSION` and the fixed
/// `SQL_ATTR_OUTPUT_NTS` value; no sidecar frame is sent. `BufferLength` and
/// `StringLengthPtr` are unused for these integer attributes. A null
/// `ValuePtr` writes nothing and succeeds. `SQL_ATTR_CP_MATCH` is a valid
/// environment attribute implemented by the Driver Manager, so it is
/// `HYC00`; any other id (including the ODBC 3.8
/// `SQL_ATTR_CONNECTION_POOLING`) is `HY092`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLGetEnvAttr(
    environment_handle: SQLHENV,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    _buffer_length: SQLINTEGER,
    _string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_ENV, environment_handle, || {
        let Some(env_id) = handles::from_handle(environment_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(env) = handles::get_env(env_id) else {
            return SQL_INVALID_HANDLE;
        };
        env.diags.clear();

        let value = match attribute {
            SQL_ATTR_ODBC_VERSION => *handles::lock(&env.odbc_version) as SQLUINTEGER,
            SQL_ATTR_OUTPUT_NTS => OUTPUT_NTS_TRUE,
            SQL_ATTR_CP_MATCH => {
                env.diags.set(
                    "HYC00",
                    0,
                    "Optional feature not implemented: SQL_ATTR_CP_MATCH is implemented by the Driver Manager",
                );
                return SQL_ERROR;
            }
            _ => {
                env.diags.set(
                    "HY092",
                    0,
                    format!("Unsupported environment attribute {attribute}"),
                );
                return SQL_ERROR;
            }
        };

        if !value_pointer.is_null() {
            // SAFETY: the caller supplies a writable buffer for an integer
            // environment attribute, written at the documented 32-bit width;
            // an unaligned write tolerates a buffer that is not naturally
            // aligned.
            unsafe {
                value_pointer.cast::<SQLUINTEGER>().write_unaligned(value);
            }
        }
        SQL_SUCCESS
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
    use std::path::{Path, PathBuf};

    use crate::config::test_support::TestDriverKey;
    use crate::config::{REGISTRY_PROTOCOL_TYPE, REGISTRY_TRANSPORT_ENDPOINT};
    use crate::odbc::ffi::allocation::{SQLAllocHandle, SQLFreeHandle};

    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
    use flex_odbc_proto::tonic::codegen::async_trait;
    use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse, Status};
    use flex_odbc_proto::{HelloResponse, OperationResponse, Request, Response};

    use crate::ipc::grpc::test_support::{TestServer, WAIT};
    use crate::odbc::ffi::connection::SQLDriverConnect;
    use crate::odbc::ffi::statement::{SQLExecDirect, SQLSetStmtAttr};
    use crate::test_certs::TlsIdentity;

    fn grpc_key(endpoint: &str) -> TestDriverKey {
        let key = TestDriverKey::new();
        key.set(REGISTRY_TRANSPORT_ENDPOINT, endpoint);
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key
    }

    fn allocate_environment() -> SQLHANDLE {
        let mut handle: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `handle` is writable and the input handle is null.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut handle) },
            SQL_SUCCESS
        );
        assert!(!handle.is_null());
        handle
    }

    fn stored_state(handle: SQLHANDLE) -> Option<crate::odbc::handles::ConfigFailure> {
        let id = handles::from_handle(handle).expect("handle");
        handles::get_env(id).expect("env").config_failure()
    }

    fn free_environment(handle: SQLHANDLE) {
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_ENV, handle) },
            SQL_SUCCESS
        );
    }

    #[test]
    fn alloc_handle_env_missing_config_returns_a_handle() {
        let _key = TestDriverKey::empty();

        let handle = allocate_environment();
        let id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(id).expect("env");
        assert!(handles::lock(&env.sidecar).is_none());
        free_environment(handle);
    }

    #[test]
    fn alloc_handle_env_missing_config_stores_im002() {
        let _key = TestDriverKey::empty();

        let handle = allocate_environment();
        let failure = stored_state(handle).expect("stored failure");
        assert_eq!(failure.sql_state, "IM002");
        assert!(failure.message.contains("flex-odbc"), "{}", failure.message);
        assert!(
            !failure.message.contains("driver.properties"),
            "{}",
            failure.message
        );
        free_environment(handle);
    }

    #[test]
    fn alloc_handle_env_invalid_property_stores_im001() {
        let _key = TestDriverKey::unusable();

        let handle = allocate_environment();
        let failure = stored_state(handle).expect("stored failure");
        assert_eq!(failure.sql_state, "IM001");
        assert!(
            failure.message.contains("transport.endpoint"),
            "{}",
            failure.message
        );
        free_environment(handle);
    }

    #[test]
    fn alloc_handle_env_typed_registry_value_stores_im001() {
        let key = TestDriverKey::new();
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.set_u32(REGISTRY_TRANSPORT_ENDPOINT, 7);

        let handle = allocate_environment();
        let failure = stored_state(handle).expect("stored failure");
        assert_eq!(failure.sql_state, "IM001");
        free_environment(handle);
    }

    #[test]
    fn alloc_handle_env_flex_odbc_config_is_not_a_source() {
        let _key = TestDriverKey::empty();
        let temp = tempfile::tempdir().expect("tempdir");
        let file = temp.path().join("driver.properties");
        std::fs::write(
            &file,
            "protocol.type=protobuf\ntransport.endpoint=https://127.0.0.1:443\n",
        )
        .expect("write driver.properties");

        let previous = std::env::var_os("FLEX_ODBC_CONFIG");
        // SAFETY: the SDK tests run with --test-threads=1.
        unsafe { std::env::set_var("FLEX_ODBC_CONFIG", &file) };
        let handle = allocate_environment();
        // SAFETY: as above.
        unsafe {
            match previous {
                Some(value) => std::env::set_var("FLEX_ODBC_CONFIG", value),
                None => std::env::remove_var("FLEX_ODBC_CONFIG"),
            }
        }

        let failure = stored_state(handle).expect("stored failure");
        assert_eq!(failure.sql_state, "IM002");
        free_environment(handle);
    }

    #[test]
    fn alloc_handle_env_unsupported_protocol_type_stores_im001() {
        let key = TestDriverKey::new();
        key.set(REGISTRY_TRANSPORT_ENDPOINT, "https://127.0.0.1:443");
        key.set(REGISTRY_PROTOCOL_TYPE, "carrier-pigeon");

        let handle = allocate_environment();
        let failure = stored_state(handle).expect("stored failure");
        assert_eq!(failure.sql_state, "IM001");
        assert!(
            failure.message.contains("protocol.type"),
            "{}",
            failure.message
        );
        free_environment(handle);
    }

    #[test]
    fn grpc_config_connect_reports_stored_im001() {
        let _key = grpc_key("https://example.com:443");

        let env_handle = allocate_environment();
        let mut dbc: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `dbc` is writable and the environment handle is live.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_DBC, env_handle, &mut dbc) },
            SQL_SUCCESS
        );
        let mut server = b"mock\0".to_vec();
        // SAFETY: the server name is a valid NUL-terminated buffer and the DBC
        // handle is live; the user name and authentication are null.
        assert_eq!(
            unsafe {
                crate::odbc::ffi::SQLConnect(
                    dbc,
                    server.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
            SQL_ERROR
        );

        let dbc_id = handles::from_handle(dbc).expect("dbc handle");
        let connection = handles::get_dbc(dbc_id).expect("dbc");
        let records = connection.diags.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "IM001");
        assert!(
            records[0].message.contains("TransportTlsCert"),
            "{}",
            records[0].message
        );
        assert!(!connection.connected.load(Ordering::Acquire));
        let env_id = handles::from_handle(env_handle).expect("env handle");
        let env = handles::get_env(env_id).expect("env");
        assert!(handles::lock(&env.sidecar).is_none());

        assert_eq!(unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
        free_environment(env_handle);
    }

    #[test]
    fn alloc_handle_env_mismatched_identity_stores_im001() {
        let temp = tempfile::tempdir().expect("tempdir");
        let cert_identity = TlsIdentity::generate();
        let key_identity = TlsIdentity::generate();
        let cert = write_material(
            temp.path(),
            "client.pem",
            cert_identity.client_cert.as_bytes(),
        );
        let key = write_material(
            temp.path(),
            "client.key",
            key_identity.client_key.as_bytes(),
        );

        let registry_key = grpc_key("https://example.com:443");
        registry_key.set(
            crate::config::REGISTRY_TRANSPORT_TLS_CERT,
            &cert.display().to_string(),
        );
        registry_key.set(
            crate::config::REGISTRY_TRANSPORT_TLS_KEY,
            &key.display().to_string(),
        );

        let env_handle = allocate_environment();
        let env_id = handles::from_handle(env_handle).expect("env handle");
        let env = handles::get_env(env_id).expect("env");
        assert!(handles::lock(&env.sidecar).is_none());
        let failure = stored_state(env_handle).expect("stored failure");
        assert_eq!(failure.sql_state, "IM001");
        assert!(
            failure.message.contains(&cert.display().to_string()),
            "{}",
            failure.message
        );
        assert!(
            failure.message.contains(&key.display().to_string()),
            "{}",
            failure.message
        );

        let mut dbc: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `dbc` is writable and the environment handle is live.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_DBC, env_handle, &mut dbc) },
            SQL_SUCCESS
        );
        let mut server = b"mock\0".to_vec();
        // SAFETY: the server name is a valid NUL-terminated buffer and the DBC
        // handle is live; the user name and authentication are null.
        assert_eq!(
            unsafe {
                crate::odbc::ffi::SQLConnect(
                    dbc,
                    server.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
            SQL_ERROR
        );
        let dbc_id = handles::from_handle(dbc).expect("dbc handle");
        let connection = handles::get_dbc(dbc_id).expect("dbc");
        let records = connection.diags.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "IM001");
        assert_ne!(records[0].state_str(), "08001");
        assert!(!connection.connected.load(Ordering::Acquire));

        assert_eq!(unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
        free_environment(env_handle);
    }

    fn write_material(dir: &Path, name: &str, contents: &[u8]) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, contents).expect("write test material");
        path
    }

    /// A TLS gRPC driver key (server-name override, loopback token file) whose
    /// material lives in `dir`, plus the injected process-wide trust roots the
    /// test needs while it is alive.
    struct GrpcTlsConfig {
        _key: TestDriverKey,
        _roots: crate::ipc::trust_roots::TrustRootsGuard,
    }

    fn grpc_tls_config(dir: &Path, endpoint: &str, identity: &TlsIdentity) -> GrpcTlsConfig {
        let token = write_material(dir, "token", b"env-token\n");
        let key = grpc_key(endpoint);
        key.set(
            crate::config::REGISTRY_TRANSPORT_TLS_SERVER_NAME,
            "localhost",
        );
        key.set(
            crate::config::REGISTRY_TRANSPORT_TOKEN_FILE,
            &token.display().to_string(),
        );
        let roots = crate::ipc::trust_roots::TrustRootsGuard::install(identity.ca_cert.as_bytes())
            .expect("install the test trust roots");
        GrpcTlsConfig {
            _key: key,
            _roots: roots,
        }
    }

    fn wait_for_live(server: &TestServer, expected: usize) {
        let deadline = Instant::now() + WAIT;
        while server.live_connections() != expected && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            server.live_connections(),
            expected,
            "the server should have {expected} live connection(s)"
        );
    }

    struct HandshakeServer {
        free_env: std::sync::Arc<AtomicBool>,
    }

    #[async_trait]
    impl SidecarService for HandshakeServer {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            let request_id = request.request_id;
            let body = match request.body {
                Some(request::Body::Hello(_)) => response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    implementation: "test".to_owned(),
                    supports_cancel: true,
                    supports_auth_material: false,
                    supports_auth_config: false,
                    supports_static_cursor: false,
                    supports_auth_refresh: false,
                }),
                Some(request::Body::FreeEnv(_)) => {
                    self.free_env.store(true, Ordering::SeqCst);
                    response::Body::Operation(OperationResponse {
                        success: true,
                        connection_id: 1,
                        ..Default::default()
                    })
                }
                _ => response::Body::Operation(OperationResponse {
                    success: true,
                    connection_id: 1,
                    ..Default::default()
                }),
            };
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(body),
            }))
        }
    }

    /// Reject `hello` when `reject_hello`, otherwise reject `connect`. Every
    /// other call succeeds.
    struct RejectingServer {
        reject_hello: bool,
    }

    #[async_trait]
    impl SidecarService for RejectingServer {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            let request_id = request.request_id;
            let body = match request.body {
                Some(request::Body::Hello(_)) if self.reject_hello => {
                    return Err(Status::unauthenticated("hello rejected"));
                }
                Some(request::Body::Hello(_)) => response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    implementation: "test".to_owned(),
                    supports_cancel: true,
                    supports_auth_material: false,
                    supports_auth_config: false,
                    supports_static_cursor: false,
                    supports_auth_refresh: false,
                }),
                Some(request::Body::Connect(_)) if !self.reject_hello => {
                    return Err(Status::permission_denied("connect rejected"));
                }
                _ => response::Body::Operation(OperationResponse {
                    success: true,
                    connection_id: 1,
                    ..Default::default()
                }),
            };
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(body),
            }))
        }
    }

    #[test]
    fn grpc_tls_config_connects_and_installs_the_sidecar() {
        let identity = TlsIdentity::generate();
        let free_env = std::sync::Arc::new(AtomicBool::new(false));
        let server = TestServer::start_tls(
            HandshakeServer {
                free_env: std::sync::Arc::clone(&free_env),
            },
            &identity,
            false,
        );

        let temp = tempfile::tempdir().expect("tempdir");
        let _key = grpc_tls_config(temp.path(), server.endpoint(), &identity);

        let handle = allocate_environment();
        let id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(id).expect("env");
        assert!(handles::lock(&env.sidecar).is_some());
        assert!(stored_state(handle).is_none());

        free_environment(handle);
        assert!(
            free_env.load(Ordering::SeqCst),
            "free_env must reach the server"
        );
        wait_for_live(&server, 0);
        assert!(handles::get_env(id).is_none(), "the handle is freed");
    }

    #[test]
    fn rejected_first_call_leaves_a_host_only_env_with_08001() {
        let identity = TlsIdentity::generate();
        let server =
            TestServer::start_tls(RejectingServer { reject_hello: true }, &identity, false);

        let temp = tempfile::tempdir().expect("tempdir");
        let _key = grpc_tls_config(temp.path(), server.endpoint(), &identity);

        let env_handle = allocate_environment();
        let env_id = handles::from_handle(env_handle).expect("handle");
        let env = handles::get_env(env_id).expect("env");
        assert!(
            handles::lock(&env.sidecar).is_none(),
            "no session is installed"
        );
        let failure = stored_state(env_handle).expect("stored failure");
        assert_eq!(failure.sql_state, "08001");
        assert!(
            !failure.message.contains("env-token"),
            "{}",
            failure.message
        );

        let mut dbc: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `dbc` is writable and the environment handle is live.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_DBC, env_handle, &mut dbc) },
            SQL_SUCCESS
        );
        let mut server_name = b"mock\0".to_vec();
        // SAFETY: a valid NUL-terminated server name and a live DBC handle.
        assert_eq!(
            unsafe {
                crate::odbc::ffi::SQLConnect(
                    dbc,
                    server_name.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
            SQL_ERROR
        );
        let dbc_id = handles::from_handle(dbc).expect("dbc handle");
        let connection = handles::get_dbc(dbc_id).expect("dbc");
        assert_eq!(connection.diags.records()[0].state_str(), "08001");

        assert_eq!(unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
        free_environment(env_handle);
    }

    #[test]
    fn mid_session_authentication_rejection_reports_08s01() {
        let identity = TlsIdentity::generate();
        let server = TestServer::start_tls(
            RejectingServer {
                reject_hello: false,
            },
            &identity,
            false,
        );

        let temp = tempfile::tempdir().expect("tempdir");
        let _key = grpc_tls_config(temp.path(), server.endpoint(), &identity);

        let env_handle = allocate_environment();
        let env_id = handles::from_handle(env_handle).expect("handle");
        let env = handles::get_env(env_id).expect("env");
        assert!(handles::lock(&env.sidecar).is_some());

        let mut dbc: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `dbc` is writable and the environment handle is live.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_DBC, env_handle, &mut dbc) },
            SQL_SUCCESS
        );
        let mut server_name = b"mock\0".to_vec();
        // SAFETY: a valid NUL-terminated server name and a live DBC handle.
        assert_eq!(
            unsafe {
                crate::odbc::ffi::SQLConnect(
                    dbc,
                    server_name.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
            SQL_ERROR
        );
        let dbc_id = handles::from_handle(dbc).expect("dbc handle");
        let connection = handles::get_dbc(dbc_id).expect("dbc");
        assert_eq!(connection.diags.records()[0].state_str(), "08S01");
        assert!(
            handles::lock(&env.sidecar).is_none(),
            "the rejected session is shut down"
        );

        let started = Instant::now();
        let mut later: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `later` is writable and the environment handle is live.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_DBC, env_handle, &mut later) },
            SQL_ERROR
        );
        assert!(started.elapsed() < WAIT, "a later call fails fast");

        assert_eq!(unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
        free_environment(env_handle);
    }

    /// Answers every call successfully, but holds the first `exec_direct` for
    /// 1600 ms and reports when that handler finishes. The statement's
    /// `SQL_ATTR_QUERY_TIMEOUT` of one second misses while the handler keeps
    /// running on its blocking task.
    struct DelayedExecServer {
        delayed: AtomicBool,
        completed: std::sync::mpsc::Sender<()>,
    }

    #[async_trait]
    impl SidecarService for DelayedExecServer {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            let request_id = request.request_id;
            let body = match request.body {
                Some(request::Body::Hello(_)) => response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    implementation: "test".to_owned(),
                    supports_cancel: true,
                    supports_auth_material: false,
                    supports_auth_config: false,
                    supports_static_cursor: false,
                    supports_auth_refresh: false,
                }),
                Some(request::Body::ExecDirect(_))
                    if !self.delayed.swap(true, Ordering::SeqCst) =>
                {
                    let completed = self.completed.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        std::thread::sleep(Duration::from_millis(1600));
                        let _ = completed.send(());
                    })
                    .await;
                    response::Body::Operation(OperationResponse {
                        success: true,
                        ..Default::default()
                    })
                }
                _ => response::Body::Operation(OperationResponse {
                    success: true,
                    connection_id: 1,
                    ..Default::default()
                }),
            };
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(body),
            }))
        }
    }

    #[test]
    fn established_timeout_keeps_the_session_alive() {
        let identity = TlsIdentity::generate();
        let (completed_tx, completed_rx) = std::sync::mpsc::channel();
        let server = TestServer::start_tls(
            DelayedExecServer {
                delayed: AtomicBool::new(false),
                completed: completed_tx,
            },
            &identity,
            false,
        );

        let temp = tempfile::tempdir().expect("tempdir");
        let _key = grpc_tls_config(temp.path(), server.endpoint(), &identity);

        let env_handle = allocate_environment();
        let env_id = handles::from_handle(env_handle).expect("handle");
        let env = handles::get_env(env_id).expect("env");

        let mut dbc: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `dbc` is writable and the environment handle is live.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_DBC, env_handle, &mut dbc) },
            SQL_SUCCESS
        );
        let mut input = b"DSN=test;\0".to_vec();
        let mut output = [0u8; 128];
        // SAFETY: the input is NUL-terminated and the output is writable.
        assert_eq!(
            unsafe {
                SQLDriverConnect(
                    dbc,
                    std::ptr::null_mut(),
                    input.as_mut_ptr(),
                    SQL_NTS,
                    output.as_mut_ptr(),
                    output.len() as SQLSMALLINT,
                    std::ptr::null_mut(),
                    SQL_DRIVER_NOPROMPT,
                )
            },
            SQL_SUCCESS,
            "the connection establishes before the delayed call"
        );

        let mut stmt: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `stmt` is writable and `dbc` is a connected handle.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_STMT, dbc, &mut stmt) },
            SQL_SUCCESS
        );

        let mut sql = b"select 1\0".to_vec();
        // SAFETY: the statement is live and one second is a legal value.
        assert_eq!(
            unsafe { SQLSetStmtAttr(stmt, SQL_ATTR_QUERY_TIMEOUT, 1 as SQLPOINTER, 0,) },
            SQL_SUCCESS
        );
        // SAFETY: the statement is live and the text is NUL-terminated.
        assert_eq!(
            unsafe { SQLExecDirect(stmt, sql.as_mut_ptr(), SQL_NTS.into()) },
            SQL_ERROR,
            "the delayed call misses the one-second query deadline"
        );
        let stmt_id = handles::from_handle(stmt).expect("stmt handle");
        let statement = handles::get_stmt(stmt_id).expect("stmt");
        assert_eq!(statement.diags.records()[0].state_str(), "HYT00");

        let sidecar = handles::lock(&env.sidecar)
            .as_ref()
            .cloned()
            .expect("the session survives the timeout");
        assert!(
            !sidecar.session_is_dead(),
            "a per-request timeout must not kill the gRPC session"
        );
        assert_eq!(server.live_connections(), 1, "the channel stays open");

        completed_rx
            .recv_timeout(WAIT)
            .expect("the delayed handler finishes");

        // SAFETY: the statement is live and the text is NUL-terminated.
        assert_eq!(
            unsafe { SQLExecDirect(stmt, sql.as_mut_ptr(), SQL_NTS.into()) },
            SQL_SUCCESS,
            "a later call succeeds on the same session"
        );
        assert_eq!(server.live_connections(), 1);

        assert_eq!(unsafe { SQLFreeHandle(SQL_HANDLE_STMT, stmt) }, SQL_SUCCESS);
        assert_eq!(unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
        free_environment(env_handle);
        wait_for_live(&server, 0);
    }

    #[test]
    fn environment_handshake_timeout_is_thirty_seconds() {
        assert_eq!(ENV_HANDSHAKE_TIMEOUT, Duration::from_secs(30));
        assert_eq!(env_handshake_deadline(), ENV_HANDSHAKE_TIMEOUT);
    }

    #[test]
    fn teardown_timeout_is_one_second() {
        assert_eq!(TEARDOWN_TIMEOUT, Duration::from_secs(1));
    }

    /// Holds every `hello` for an hour; only the host's handshake deadline
    /// ends it.
    struct HungHelloServer;

    #[async_trait]
    impl SidecarService for HungHelloServer {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            if matches!(request.body, Some(request::Body::Hello(_))) {
                tokio::time::sleep(Duration::from_secs(3600)).await;
            }
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id: request.request_id,
                body: Some(response::Body::Operation(OperationResponse {
                    success: true,
                    connection_id: 1,
                    ..Default::default()
                })),
            }))
        }
    }

    #[test]
    fn hung_handshake_gives_host_only_env_and_08001_on_connect() {
        let identity = TlsIdentity::generate();
        let mut server = TestServer::start_tls(HungHelloServer, &identity, false);
        let temp = tempfile::tempdir().expect("tempdir");
        let _key = grpc_tls_config(temp.path(), server.endpoint(), &identity);

        ENV_HANDSHAKE_TIMEOUT_OVERRIDE.with(|cell| cell.set(Some(Duration::from_millis(100))));
        let env_handle = allocate_environment();
        ENV_HANDSHAKE_TIMEOUT_OVERRIDE.with(|cell| cell.set(None));

        let env_id = handles::from_handle(env_handle).expect("handle");
        let env = handles::get_env(env_id).expect("env");
        assert!(
            handles::lock(&env.sidecar).is_none(),
            "a missed handshake leaves a host-only environment"
        );
        assert_eq!(
            stored_state(env_handle).expect("stored failure").sql_state,
            "08001"
        );

        let mut dbc: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `dbc` is writable and the environment handle is live.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_DBC, env_handle, &mut dbc) },
            SQL_SUCCESS
        );
        let mut input = b"DSN=test;\0".to_vec();
        // SAFETY: the input is NUL-terminated and the output is writable.
        assert_eq!(
            unsafe {
                SQLDriverConnect(
                    dbc,
                    std::ptr::null_mut(),
                    input.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    SQL_DRIVER_NOPROMPT,
                )
            },
            SQL_ERROR
        );
        let dbc_id = handles::from_handle(dbc).expect("dbc handle");
        let connection = handles::get_dbc(dbc_id).expect("dbc");
        assert_eq!(connection.diags.records()[0].state_str(), "08001");

        assert_eq!(unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
        free_environment(env_handle);
        server.shutdown();
    }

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

    #[test]
    fn set_env_attr_output_nts_accepts_true_rejects_false_and_other() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env);
        let env_object = handles::get_env(env).expect("env");

        // SAFETY: freshly allocated live handle; ValuePtr is the integer
        // itself, not a pointer to it.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(
                    handle,
                    SQL_ATTR_OUTPUT_NTS,
                    SQL_TRUE as isize as SQLPOINTER,
                    0
                ),
                SQL_SUCCESS
            );
        }
        assert_eq!(get_env_attr(handle, SQL_ATTR_OUTPUT_NTS), (SQL_SUCCESS, 1));

        // SQL_FALSE, including a null ValuePtr (the integer 0), is HYC00.
        // SAFETY: as above.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(
                    handle,
                    SQL_ATTR_OUTPUT_NTS,
                    SQL_FALSE as isize as SQLPOINTER,
                    0
                ),
                SQL_ERROR
            );
        }
        assert_eq!(env_object.diags.records()[0].state_str(), "HYC00");
        // SAFETY: as above; a null ValuePtr is the guarded case under test.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(handle, SQL_ATTR_OUTPUT_NTS, std::ptr::null_mut(), 0),
                SQL_ERROR
            );
        }
        assert_eq!(env_object.diags.records()[0].state_str(), "HYC00");

        // Any other integer is HY024 and stores no state.
        for invalid in [2isize, -1] {
            // SAFETY: as above; ValuePtr is the integer itself.
            unsafe {
                assert_eq!(
                    SQLSetEnvAttr(handle, SQL_ATTR_OUTPUT_NTS, invalid as SQLPOINTER, 0),
                    SQL_ERROR
                );
            }
            assert_eq!(
                env_object.diags.records()[0].state_str(),
                "HY024",
                "value {invalid}"
            );
        }
        assert_eq!(get_env_attr(handle, SQL_ATTR_OUTPUT_NTS), (SQL_SUCCESS, 1));

        // A foreign id stays HY092, checked before the OUTPUT_NTS value.
        // SAFETY: as above.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(handle, 12_345, std::ptr::null_mut(), 0),
                SQL_ERROR
            );
        }
        assert_eq!(env_object.diags.records()[0].state_str(), "HY092");

        // SQL_ATTR_CP_MATCH is a valid ODBC 3.0 attribute the driver does not
        // implement. The id is matched before the value, so the defined match
        // modes and a null ValuePtr are all HYC00 and store no state.
        for value in [
            SQL_CP_STRICT_MATCH as isize as SQLPOINTER,
            SQL_CP_RELAXED_MATCH as isize as SQLPOINTER,
            std::ptr::null_mut(),
        ] {
            // SAFETY: as above; ValuePtr is the integer itself.
            unsafe {
                assert_eq!(
                    SQLSetEnvAttr(handle, SQL_ATTR_CP_MATCH, value, 0),
                    SQL_ERROR
                );
            }
            assert_eq!(env_object.diags.records()[0].state_str(), "HYC00");
        }
        assert_eq!(get_env_attr(handle, SQL_ATTR_CP_MATCH).0, SQL_ERROR);
        assert_eq!(env_object.diags.records()[0].state_str(), "HYC00");

        // The set is allowed after a connection handle is allocated; the
        // ODBC-version gate does not apply to it.
        let dbc = handles::alloc_dbc(env, 1).expect("dbc");
        // SAFETY: the environment handle is live and a DBC is allocated.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(
                    handle,
                    SQL_ATTR_OUTPUT_NTS,
                    SQL_TRUE as isize as SQLPOINTER,
                    0
                ),
                SQL_SUCCESS
            );
        }
        assert_eq!(get_env_attr(handle, SQL_ATTR_OUTPUT_NTS), (SQL_SUCCESS, 1));
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc)),
            SQL_SUCCESS
        );

        // A null, freed, or wrong-type handle is SQL_INVALID_HANDLE.
        // SAFETY: a null handle is never dereferenced.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(
                    std::ptr::null_mut(),
                    SQL_ATTR_OUTPUT_NTS,
                    SQL_TRUE as isize as SQLPOINTER,
                    0
                ),
                SQL_INVALID_HANDLE
            );
        }
        let stale = handles::to_handle(handles::alloc_env());
        assert_eq!(handles::free(SQL_HANDLE_ENV, stale), SQL_SUCCESS);
        // SAFETY: the freed token is never dereferenced.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(
                    stale,
                    SQL_ATTR_OUTPUT_NTS,
                    SQL_TRUE as isize as SQLPOINTER,
                    0
                ),
                SQL_INVALID_HANDLE
            );
        }
        let wrong_type = handles::alloc_dbc(env, 1).expect("dbc");
        // SAFETY: a DBC token is not an environment handle.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(
                    handles::to_handle(wrong_type),
                    SQL_ATTR_OUTPUT_NTS,
                    SQL_TRUE as isize as SQLPOINTER,
                    0
                ),
                SQL_INVALID_HANDLE
            );
        }
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(wrong_type)),
            SQL_SUCCESS
        );
        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);

        // A configuration-failed environment accepts the set with no sidecar.
        let _key = TestDriverKey::empty();
        let host_handle = allocate_environment();
        let host_id = handles::from_handle(host_handle).expect("handle");
        let host_env = handles::get_env(host_id).expect("env");
        assert!(handles::lock(&host_env.sidecar).is_none());
        // SAFETY: the environment handle is live and host-only.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(
                    host_handle,
                    SQL_ATTR_OUTPUT_NTS,
                    SQL_TRUE as isize as SQLPOINTER,
                    0
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                SQLSetEnvAttr(
                    host_handle,
                    SQL_ATTR_OUTPUT_NTS,
                    SQL_FALSE as isize as SQLPOINTER,
                    0
                ),
                SQL_ERROR
            );
        }
        assert_eq!(host_env.diags.records()[0].state_str(), "HYC00");
        free_environment(host_handle);
    }

    #[test]
    fn set_env_attr_version_on_config_failed_env_succeeds_locally() {
        let _key = TestDriverKey::empty();
        let handle = allocate_environment();

        // SAFETY: valid handle and value pointer.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(
                    handle,
                    SQL_ATTR_ODBC_VERSION,
                    SQL_OV_ODBC3 as isize as SQLPOINTER,
                    0
                ),
                SQL_SUCCESS
            );
        }
        let id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(id).expect("env");
        assert_eq!(*handles::lock(&env.odbc_version), SQL_OV_ODBC3);
        assert!(handles::lock(&env.sidecar).is_none());
        free_environment(handle);
    }

    #[test]
    fn set_env_attr_invalid_version_on_config_failed_env_is_hy024() {
        let _key = TestDriverKey::empty();
        let handle = allocate_environment();

        // SAFETY: valid handle; the value is rejected before use.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(handle, SQL_ATTR_ODBC_VERSION, 99isize as SQLPOINTER, 0),
                SQL_ERROR
            );
        }
        let id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(id).expect("env");
        assert_eq!(env.diags.records()[0].state_str(), "HY024");
        free_environment(handle);
    }

    #[test]
    fn set_env_attr_unknown_attribute_on_config_failed_env_is_hy092() {
        let _key = TestDriverKey::empty();
        let handle = allocate_environment();

        // SAFETY: valid handle; the attribute is rejected before use.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(handle, 12_345, std::ptr::null_mut(), 0),
                SQL_ERROR
            );
        }
        let id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(id).expect("env");
        assert_eq!(env.diags.records()[0].state_str(), "HY092");
        free_environment(handle);
    }

    fn get_env_attr(handle: SQLHANDLE, attribute: SQLINTEGER) -> (SQLRETURN, SQLUINTEGER) {
        let mut value: SQLUINTEGER = 0xDEAD_BEEF;
        let mut length: SQLINTEGER = -777;
        // SAFETY: the handle is live and the output buffer is a SQLUINTEGER,
        // the documented width for integer environment attributes.
        let return_code = unsafe {
            SQLGetEnvAttr(
                handle,
                attribute,
                std::ptr::addr_of_mut!(value).cast(),
                std::mem::size_of::<SQLUINTEGER>() as SQLINTEGER,
                &mut length,
            )
        };
        (return_code, value)
    }

    #[test]
    fn get_env_attr_reports_defaults_on_a_fresh_env() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env);

        assert_eq!(
            get_env_attr(handle, SQL_ATTR_ODBC_VERSION),
            (SQL_SUCCESS, SQL_OV_ODBC3 as SQLUINTEGER)
        );
        assert_eq!(get_env_attr(handle, SQL_ATTR_OUTPUT_NTS), (SQL_SUCCESS, 1));

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn get_env_attr_round_trips_the_version_on_a_host_only_env() {
        let _key = TestDriverKey::empty();
        let handle = allocate_environment();

        // SAFETY: valid handle and value pointer.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(
                    handle,
                    SQL_ATTR_ODBC_VERSION,
                    SQL_OV_ODBC2 as isize as SQLPOINTER,
                    0
                ),
                SQL_SUCCESS
            );
        }
        assert_eq!(
            get_env_attr(handle, SQL_ATTR_ODBC_VERSION),
            (SQL_SUCCESS, SQL_OV_ODBC2 as SQLUINTEGER)
        );

        // A rejected set leaves the stored version unchanged.
        // SAFETY: valid handle; the value is rejected before use.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(handle, SQL_ATTR_ODBC_VERSION, 99isize as SQLPOINTER, 0),
                SQL_ERROR
            );
        }
        let id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(id).expect("env");
        assert_eq!(env.diags.records()[0].state_str(), "HY024");
        assert_eq!(
            get_env_attr(handle, SQL_ATTR_ODBC_VERSION),
            (SQL_SUCCESS, SQL_OV_ODBC2 as SQLUINTEGER)
        );

        free_environment(handle);
    }

    #[test]
    fn set_env_attr_odbc3_80_is_rejected_and_keeps_the_previous_version() {
        let _key = TestDriverKey::empty();
        let handle = allocate_environment();

        // SAFETY: valid handle and value pointer.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(
                    handle,
                    SQL_ATTR_ODBC_VERSION,
                    SQL_OV_ODBC2 as isize as SQLPOINTER,
                    0
                ),
                SQL_SUCCESS
            );
        }
        assert_eq!(
            get_env_attr(handle, SQL_ATTR_ODBC_VERSION),
            (SQL_SUCCESS, SQL_OV_ODBC2 as SQLUINTEGER)
        );

        // SAFETY: valid handle; the 3.8 value is rejected before use.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(
                    handle,
                    SQL_ATTR_ODBC_VERSION,
                    SQL_OV_ODBC3_80 as isize as SQLPOINTER,
                    0
                ),
                SQL_ERROR
            );
        }
        let id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(id).expect("env");
        assert_eq!(env.diags.records()[0].state_str(), "HY024");
        assert_eq!(
            get_env_attr(handle, SQL_ATTR_ODBC_VERSION),
            (SQL_SUCCESS, SQL_OV_ODBC2 as SQLUINTEGER)
        );

        // The 3.x path keeps reporting 3, never 380.
        // SAFETY: valid handle and value pointer.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(
                    handle,
                    SQL_ATTR_ODBC_VERSION,
                    SQL_OV_ODBC3 as isize as SQLPOINTER,
                    0
                ),
                SQL_SUCCESS
            );
        }
        assert_eq!(
            get_env_attr(handle, SQL_ATTR_ODBC_VERSION),
            (SQL_SUCCESS, SQL_OV_ODBC3 as SQLUINTEGER)
        );

        free_environment(handle);
    }

    #[test]
    fn get_env_attr_ignores_buffer_length_and_string_length() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env);
        let mut value: SQLUINTEGER = 0;
        let mut length: SQLINTEGER = -777;

        // SAFETY: the handle is live and the output buffer is a SQLUINTEGER.
        unsafe {
            assert_eq!(
                SQLGetEnvAttr(
                    handle,
                    SQL_ATTR_ODBC_VERSION,
                    std::ptr::addr_of_mut!(value).cast(),
                    1,
                    &mut length,
                ),
                SQL_SUCCESS
            );
        }
        assert_eq!(value, SQL_OV_ODBC3 as SQLUINTEGER);
        assert_eq!(length, -777, "StringLengthPtr is unused");

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn get_env_attr_null_value_pointer_succeeds() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env);

        // SAFETY: a null output pointer is the guarded case under test.
        unsafe {
            assert_eq!(
                SQLGetEnvAttr(
                    handle,
                    SQL_ATTR_ODBC_VERSION,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                SQLGetEnvAttr(
                    handle,
                    SQL_ATTR_OUTPUT_NTS,
                    std::ptr::null_mut(),
                    4,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
        }

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn get_env_attr_rejects_cp_match_and_unknown_attributes() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env);
        let env_object = handles::get_env(env).expect("env");

        assert_eq!(get_env_attr(handle, SQL_ATTR_CP_MATCH).0, SQL_ERROR);
        assert_eq!(env_object.diags.records()[0].state_str(), "HYC00");

        // `SQL_ATTR_CONCURRENCY` is 7 in the statement namespace, not an
        // environment attribute.
        for attribute in [
            12_345,
            SQL_ATTR_CONNECTION_POOLING,
            SQL_ATTR_ACCESS_MODE,
            SQL_ATTR_CONCURRENCY,
        ] {
            assert_eq!(get_env_attr(handle, attribute).0, SQL_ERROR);
            assert_eq!(
                env_object.diags.records()[0].state_str(),
                "HY092",
                "attribute {attribute}"
            );
        }

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn get_env_attr_rejects_invalid_handles() {
        // SAFETY: a null handle is never dereferenced.
        assert_eq!(
            get_env_attr(std::ptr::null_mut(), SQL_ATTR_ODBC_VERSION).0,
            SQL_INVALID_HANDLE
        );

        let stale = handles::to_handle(handles::alloc_env());
        assert_eq!(handles::free(SQL_HANDLE_ENV, stale), SQL_SUCCESS);
        assert_eq!(
            get_env_attr(stale, SQL_ATTR_ODBC_VERSION).0,
            SQL_INVALID_HANDLE
        );

        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, 1).expect("dbc");
        assert_eq!(
            get_env_attr(handles::to_handle(dbc), SQL_ATTR_ODBC_VERSION).0,
            SQL_INVALID_HANDLE
        );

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
