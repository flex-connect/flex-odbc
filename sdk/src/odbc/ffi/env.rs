//! Environment entrypoints.

#[cfg(feature = "grpc")]
use std::path::Path;
use std::sync::Arc;

use flex_odbc_proto::{AllocEnvRequest, HelloRequest, SetEnvAttrRequest, request, response};

use crate::config::{DriverConfig, TransportType};
#[cfg(feature = "grpc")]
use crate::error::SidecarError;
use crate::ipc::PROTOCOL_VERSION;
use crate::odbc::auth::AuthCapabilities;
use crate::odbc::handles::{self, Environment};
use crate::odbc::*;
use crate::platform::CommandSpec;
use crate::sidecar::Sidecar;

use super::common::{guard, guard_with_handle, handle_operation};

/// Spawn or connect the sidecar for an environment and run the handshake and
/// `alloc_env`.
///
/// A configuration discovery failure does not fail the allocation: the
/// environment is returned host-only with the failure stored for the connect
/// entrypoints. A configuration that loaded but cannot be used also returns a
/// host-only environment with a stored `IM001`: an unsupported `protocol.type`,
/// or a `grpc` transport when the `grpc` feature is off. For
/// `grpc`, `protocol.type` is validated first and no command is parsed and no
/// process is spawned. Failures after a valid configuration (command parse,
/// spawn or connect, handshake, `alloc_env`) are errors with no handle.
pub(super) fn alloc_env(env: &Environment) -> Result<(), String> {
    let loaded = match DriverConfig::load() {
        Ok(loaded) => loaded,
        Err(error) => {
            env.record_config_failure(&error);
            return Ok(());
        }
    };
    env.set_config_base(loaded.path.parent().map(std::path::Path::to_path_buf));

    if loaded.config.transport_type == TransportType::Grpc {
        if !loaded.config.protocol_type.eq_ignore_ascii_case("protobuf") {
            env.record_config_state(
                "IM001",
                format!(
                    "Unsupported protocol.type '{}': only 'protobuf' is implemented",
                    loaded.config.protocol_type
                ),
            );
            return Ok(());
        }
        #[cfg(feature = "grpc")]
        {
            let base = loaded.path.parent().unwrap_or_else(|| Path::new(""));
            let plan = match loaded.config.grpc_client_plan(base) {
                Ok(plan) => plan,
                Err(error) => {
                    // Local material and credential defects are IM001, not an
                    // authentication failure.
                    env.record_config_failure(&error);
                    return Ok(());
                }
            };
            let sidecar = match Sidecar::connect_grpc(&plan, loaded.config.ipc_timeout()) {
                Ok(sidecar) => sidecar,
                Err(SidecarError::Config(error)) => {
                    env.record_config_failure(&error);
                    return Ok(());
                }
                Err(error) => {
                    // A TLS handshake, trust, or hostname failure is an
                    // establish-time transport failure (ADR 0008 §5).
                    env.record_config_state(
                        "08001",
                        format!("Cannot connect to the sidecar: {error}"),
                    );
                    return Ok(());
                }
            };
            return finish_alloc_env_grpc(sidecar, env);
        }
        #[cfg(not(feature = "grpc"))]
        {
            env.record_config_state(
                "IM001",
                "Unsupported transport.type 'grpc': not implemented".to_owned(),
            );
            return Ok(());
        }
    }

    if !loaded.config.protocol_type.eq_ignore_ascii_case("protobuf") {
        env.record_config_state(
            "IM001",
            format!(
                "Unsupported protocol.type '{}': only 'protobuf' is implemented",
                loaded.config.protocol_type
            ),
        );
        return Ok(());
    }

    let command = loaded
        .config
        .implementation_cmd
        .as_deref()
        .unwrap_or_default();
    let spec = CommandSpec::parse(command, loaded.path.parent())
        .map_err(|error| format!("Cannot launch the sidecar: {error}"))?;
    let timeout = loaded.config.ipc_timeout();
    let sidecar = Sidecar::spawn(&spec, timeout)
        .map_err(|error| format!("Cannot spawn the sidecar: {error}"))?;

    finish_alloc_env(sidecar, env)
}

/// Why the establish phase failed.
enum EstablishFailure {
    /// The channel, handshake, or first call failed at the transport level.
    Transport(String),
    /// The sidecar answered `alloc_env` but rejected it.
    Rejected(String),
}

impl EstablishFailure {
    fn message(self) -> String {
        match self {
            Self::Transport(message) | Self::Rejected(message) => message,
        }
    }
}

/// Run the `hello` and `alloc_env` handshake and install the session.
///
/// Used for the pipe: a handshake or `alloc_env` failure shuts the session
/// down and is reported as an allocation error with no handle.
fn finish_alloc_env(sidecar: Sidecar, env: &Environment) -> Result<(), String> {
    match run_handshake(&sidecar) {
        Ok(()) => {
            install_sidecar(sidecar, env);
            Ok(())
        }
        Err(failure) => {
            sidecar.shutdown();
            Err(failure.message())
        }
    }
}

/// The gRPC establish phase: any transport-level failure before the session
/// exists leaves a host-only environment with `08001` stored for the connect
/// entrypoints (ADR 0008 §5).
#[cfg(feature = "grpc")]
fn finish_alloc_env_grpc(sidecar: Sidecar, env: &Environment) -> Result<(), String> {
    match run_handshake(&sidecar) {
        Ok(()) => {
            install_sidecar(sidecar, env);
            Ok(())
        }
        Err(EstablishFailure::Transport(message)) => {
            sidecar.shutdown();
            env.record_config_state("08001", message);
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
    let hello = sidecar.request(
        0,
        request::Body::Hello(HelloRequest {
            min_version: PROTOCOL_VERSION,
            max_version: PROTOCOL_VERSION,
            supports_cancel: true,
            supports_auth_material: true,
            supports_auth_config: true,
        }),
    );
    match hello {
        Ok(response::Body::Hello(hello)) if hello.version == PROTOCOL_VERSION => {
            sidecar.set_supports_cancel(hello.supports_cancel);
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
            return Err(EstablishFailure::Transport(format!(
                "sidecar handshake failed: {error}"
            )));
        }
    }

    let opened = sidecar.request(1, request::Body::AllocEnv(AllocEnvRequest {}));
    match opened {
        Ok(response::Body::Operation(operation)) if operation.success => Ok(()),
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
        Err(error) => Err(EstablishFailure::Transport(format!(
            "alloc_env failed: {error}"
        ))),
    }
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
                if env.config_failure().is_some() {
                    // There is no sidecar to tell; the environment is host-only
                    // and the connect entrypoints report the stored failure.
                    *handles::lock(&env.odbc_version) = version;
                    return SQL_SUCCESS;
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
    use std::path::{Path, PathBuf};

    use crate::config::CONFIG_PATH_ENV;
    use crate::odbc::ffi::allocation::{SQLAllocHandle, SQLFreeHandle};

    #[cfg(feature = "grpc")]
    use std::sync::atomic::{AtomicBool, Ordering};
    #[cfg(feature = "grpc")]
    use std::time::{Duration, Instant};

    #[cfg(feature = "grpc")]
    use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
    #[cfg(feature = "grpc")]
    use flex_odbc_proto::tonic::codegen::async_trait;
    #[cfg(feature = "grpc")]
    use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse, Status};
    #[cfg(feature = "grpc")]
    use flex_odbc_proto::{HelloResponse, OperationResponse, Request, Response};

    #[cfg(feature = "grpc")]
    use crate::ipc::grpc::test_support::{TestServer, WAIT};
    #[cfg(feature = "grpc")]
    use crate::odbc::ffi::connection::SQLDriverConnect;
    #[cfg(feature = "grpc")]
    use crate::odbc::ffi::statement::SQLExecDirect;
    #[cfg(feature = "grpc")]
    use crate::test_certs::TlsIdentity;

    /// Sets or clears the process-global `FLEX_ODBC_CONFIG` for a test and
    /// restores it on drop, so a panic does not leak it into the next test.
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

    fn write_config(dir: &Path, text: &str) -> PathBuf {
        let path = dir.join("driver.properties");
        std::fs::write(&path, text).expect("write driver.properties");
        path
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
        let temp = tempfile::tempdir().expect("tempdir");
        let missing = temp.path().join("missing.properties");
        let _config = ConfigGuard::set(&missing);

        let handle = allocate_environment();
        let id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(id).expect("env");
        assert!(handles::lock(&env.sidecar).is_none());
        free_environment(handle);
    }

    #[test]
    fn alloc_handle_env_missing_config_stores_im002() {
        let temp = tempfile::tempdir().expect("tempdir");
        let missing = temp.path().join("missing.properties");
        let _config = ConfigGuard::set(&missing);

        let handle = allocate_environment();
        let failure = stored_state(handle).expect("stored failure");
        assert_eq!(failure.sql_state, "IM002");
        assert!(
            failure.message.starts_with("could not read"),
            "{}",
            failure.message
        );
        free_environment(handle);
    }

    #[test]
    fn alloc_handle_env_invalid_property_stores_im001() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = write_config(
            temp.path(),
            "implementation.cmd=sidecar.exe\nipc.mode=pipe\n",
        );
        let _config = ConfigGuard::set(&path);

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
    fn alloc_handle_env_non_not_found_io_stores_im001() {
        let temp = tempfile::tempdir().expect("tempdir");
        // A directory is readable as a path but cannot be read as text.
        let _config = ConfigGuard::set(temp.path());

        let handle = allocate_environment();
        let failure = stored_state(handle).expect("stored failure");
        assert_eq!(failure.sql_state, "IM001");
        free_environment(handle);
    }

    #[test]
    fn alloc_handle_env_unsupported_protocol_type_stores_im001() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = write_config(
            temp.path(),
            "implementation.cmd=sidecar.exe\nprotocol.type=carrier-pigeon\nipc.mode=pipe\n",
        );
        let _config = ConfigGuard::set(&path);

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

    #[cfg(not(feature = "grpc"))]
    #[test]
    fn grpc_config_allocates_host_only_env_with_stored_im001() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = write_config(
            temp.path(),
            "transport.type=grpc\ntransport.endpoint=https://host:443\nprotocol.type=protobuf\n",
        );
        let _config = ConfigGuard::set(&path);

        let handle = allocate_environment();
        let id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(id).expect("env");
        assert!(handles::lock(&env.sidecar).is_none());
        let failure = stored_state(handle).expect("stored failure");
        assert_eq!(failure.sql_state, "IM001");
        assert!(failure.message.contains("grpc"), "{}", failure.message);
        assert!(
            failure.message.contains("not implemented"),
            "{}",
            failure.message
        );
        free_environment(handle);
    }

    #[cfg(not(feature = "grpc"))]
    #[test]
    fn grpc_with_ipc_mode_allocates_host_only_im001() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = write_config(
            temp.path(),
            "transport.type=grpc\ntransport.endpoint=https://host:443\n\
             protocol.type=protobuf\nipc.mode=pipe\n",
        );
        let _config = ConfigGuard::set(&path);

        let handle = allocate_environment();
        let id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(id).expect("env");
        assert!(handles::lock(&env.sidecar).is_none());
        let failure = stored_state(handle).expect("stored failure");
        assert_eq!(failure.sql_state, "IM001");
        assert!(failure.message.contains("grpc"), "{}", failure.message);
        assert!(
            failure.message.contains("not implemented"),
            "{}",
            failure.message
        );
        assert!(!failure.message.contains("ipc.mode"), "{}", failure.message);
        free_environment(handle);
    }

    #[cfg(not(feature = "grpc"))]
    #[test]
    fn grpc_config_connect_reports_stored_im001() {
        use std::sync::atomic::Ordering;

        let temp = tempfile::tempdir().expect("tempdir");
        let path = write_config(
            temp.path(),
            "transport.type=grpc\ntransport.endpoint=https://host:443\nprotocol.type=protobuf\n",
        );
        let _config = ConfigGuard::set(&path);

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
            records[0].message.contains("grpc"),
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
    fn grpc_non_protobuf_protocol_is_rejected_before_grpc_not_implemented() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = write_config(
            temp.path(),
            "transport.type=grpc\ntransport.endpoint=https://host:443\n\
             protocol.type=carrier-pigeon\n",
        );
        let _config = ConfigGuard::set(&path);

        let handle = allocate_environment();
        let failure = stored_state(handle).expect("stored failure");
        assert_eq!(failure.sql_state, "IM001");
        assert!(
            failure.message.contains("protocol.type"),
            "{}",
            failure.message
        );
        assert!(!failure.message.contains("not implemented"));
        free_environment(handle);
    }

    #[cfg(feature = "grpc")]
    fn write_material(dir: &Path, name: &str, contents: &[u8]) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, contents).expect("write test material");
        path
    }

    /// Write a TLS gRPC configuration (CA, server-name override, loopback token
    /// file) beside its `driver.properties`.
    #[cfg(feature = "grpc")]
    fn grpc_tls_config(dir: &Path, endpoint: &str, identity: &TlsIdentity) -> PathBuf {
        grpc_tls_config_with_timeout(dir, endpoint, identity, None)
    }

    /// Like [`grpc_tls_config`], with an optional `ipc.timeout.ms`.
    #[cfg(feature = "grpc")]
    fn grpc_tls_config_with_timeout(
        dir: &Path,
        endpoint: &str,
        identity: &TlsIdentity,
        timeout_ms: Option<u64>,
    ) -> PathBuf {
        let ca = write_material(dir, "ca.pem", identity.ca_cert.as_bytes());
        let token = write_material(dir, "token", b"env-token\n");
        let timeout = timeout_ms
            .map(|timeout_ms| format!("ipc.timeout.ms={timeout_ms}\n"))
            .unwrap_or_default();
        write_config(
            dir,
            &format!(
                "transport.type=grpc\ntransport.endpoint={endpoint}\nprotocol.type=protobuf\n\
                 transport.tls.ca={}\ntransport.tls.server_name=localhost\n\
                 transport.token.file={}\n{timeout}",
                ca.display(),
                token.display()
            ),
        )
    }

    #[cfg(feature = "grpc")]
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

    #[cfg(feature = "grpc")]
    struct HandshakeServer {
        free_env: std::sync::Arc<AtomicBool>,
    }

    #[cfg(feature = "grpc")]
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
    #[cfg(feature = "grpc")]
    struct RejectingServer {
        reject_hello: bool,
    }

    #[cfg(feature = "grpc")]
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

    #[cfg(feature = "grpc")]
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
        let path = grpc_tls_config(temp.path(), server.endpoint(), &identity);
        let _config = ConfigGuard::set(&path);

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

    #[cfg(feature = "grpc")]
    #[test]
    fn rejected_first_call_leaves_a_host_only_env_with_08001() {
        let identity = TlsIdentity::generate();
        let server =
            TestServer::start_tls(RejectingServer { reject_hello: true }, &identity, false);

        let temp = tempfile::tempdir().expect("tempdir");
        let path = grpc_tls_config(temp.path(), server.endpoint(), &identity);
        let _config = ConfigGuard::set(&path);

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

    #[cfg(feature = "grpc")]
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
        let path = grpc_tls_config(temp.path(), server.endpoint(), &identity);
        let _config = ConfigGuard::set(&path);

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
    /// 600 ms and reports when that handler finishes. A host deadline of 200 ms
    /// misses while the handler keeps running on its blocking task.
    #[cfg(feature = "grpc")]
    struct DelayedExecServer {
        delayed: AtomicBool,
        completed: std::sync::mpsc::Sender<()>,
    }

    #[cfg(feature = "grpc")]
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
                }),
                Some(request::Body::ExecDirect(_))
                    if !self.delayed.swap(true, Ordering::SeqCst) =>
                {
                    let completed = self.completed.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        std::thread::sleep(Duration::from_millis(600));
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

    #[cfg(feature = "grpc")]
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
        let path =
            grpc_tls_config_with_timeout(temp.path(), server.endpoint(), &identity, Some(200));
        let _config = ConfigGuard::set(&path);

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
        // SAFETY: the statement is live and the text is NUL-terminated.
        assert_eq!(
            unsafe { SQLExecDirect(stmt, sql.as_mut_ptr(), SQL_NTS.into()) },
            SQL_ERROR,
            "the delayed call misses the 200 ms deadline"
        );
        let stmt_id = handles::from_handle(stmt).expect("stmt handle");
        let statement = handles::get_stmt(stmt_id).expect("stmt");
        assert_eq!(statement.diags.records()[0].state_str(), "08S01");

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
    fn explicit_pipe_transport_spawns_and_round_trips() {
        let temp = tempfile::tempdir().expect("tempdir");
        let mock = mock_sidecar_path();
        let path = write_config(
            temp.path(),
            &format!(
                "transport.type=pipe\nimplementation.cmd=\"{}\"\nprotocol.type=protobuf\n\
                 ipc.mode=pipe\n",
                mock.display()
            ),
        );
        let _config = ConfigGuard::set(&path);

        let handle = allocate_environment();
        let id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(id).expect("env");
        assert!(handles::lock(&env.sidecar).is_some());
        assert!(stored_state(handle).is_none());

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
        free_environment(handle);
    }

    #[test]
    fn alloc_handle_env_spawn_failure_after_valid_config_still_returns_sql_error() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = write_config(
            temp.path(),
            "implementation.cmd=C:\\definitely\\not\\here\\sidecar.exe\n\
             protocol.type=protobuf\nipc.mode=pipe\n",
        );
        let _config = ConfigGuard::set(&path);

        let mut handle: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `handle` is writable; failure leaves it null.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut handle) },
            SQL_ERROR
        );
        assert!(handle.is_null());
    }

    fn mock_sidecar_path() -> PathBuf {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| manifest.join("..").join("target"));
        let name = format!("flex-odbc-mock-sidecar{}", std::env::consts::EXE_SUFFIX);
        for profile in ["debug", "release"] {
            let candidate = target.join(profile).join(&name);
            if candidate.is_file() {
                return candidate;
            }
        }
        panic!(
            "mock sidecar not found under {}; run `cargo build -p flex-odbc-test-harness`",
            target.display()
        );
    }

    #[test]
    fn config_failure_does_not_poison_a_later_env() {
        let temp = tempfile::tempdir().expect("tempdir");
        let missing = temp.path().join("missing.properties");
        {
            let _config = ConfigGuard::set(&missing);
            let failed = allocate_environment();
            let failure = stored_state(failed).expect("stored failure");
            assert_eq!(failure.sql_state, "IM002");

            {
                let mock = mock_sidecar_path();
                let valid = write_config(
                    temp.path(),
                    &format!(
                        "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
                        mock.display()
                    ),
                );
                let _valid_config = ConfigGuard::set(&valid);
                let healthy = allocate_environment();
                let id = handles::from_handle(healthy).expect("handle");
                let env = handles::get_env(id).expect("env");
                assert!(handles::lock(&env.sidecar).is_some());
                assert!(stored_state(healthy).is_none());
                free_environment(healthy);
            }

            let failure = stored_state(failed).expect("stored failure");
            assert_eq!(failure.sql_state, "IM002");
            free_environment(failed);
        }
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
    fn set_env_attr_version_on_config_failed_env_succeeds_locally() {
        let temp = tempfile::tempdir().expect("tempdir");
        let missing = temp.path().join("missing.properties");
        let _config = ConfigGuard::set(&missing);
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
        let temp = tempfile::tempdir().expect("tempdir");
        let missing = temp.path().join("missing.properties");
        let _config = ConfigGuard::set(&missing);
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
        let temp = tempfile::tempdir().expect("tempdir");
        let missing = temp.path().join("missing.properties");
        let _config = ConfigGuard::set(&missing);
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

    #[test]
    fn set_env_attr_version_on_valid_env_still_round_trips() {
        let temp = tempfile::tempdir().expect("tempdir");
        let mock = mock_sidecar_path();
        let path = write_config(
            temp.path(),
            &format!(
                "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
                mock.display()
            ),
        );
        let _config = ConfigGuard::set(&path);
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
        let id = handles::from_handle(handle).expect("handle");
        let env = handles::get_env(id).expect("env");
        assert_eq!(*handles::lock(&env.odbc_version), SQL_OV_ODBC2);
        free_environment(handle);
    }
}
