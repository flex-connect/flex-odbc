//! Environment entrypoints.

use std::sync::Arc;

use flex_odbc_proto::{AllocEnvRequest, HelloRequest, SetEnvAttrRequest, request, response};

use crate::config::{DriverConfig, TransportType};
use crate::ipc::PROTOCOL_VERSION;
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
/// host-only environment with a stored `IM001`: an unsupported `ipc.mode` or
/// `protocol.type`, or a `grpc` transport when the `grpc` feature is off. For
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
            let endpoint = loaded
                .config
                .transport_endpoint
                .as_deref()
                .unwrap_or_default();
            let sidecar = Sidecar::connect_grpc(endpoint, loaded.config.ipc_timeout())
                .map_err(|error| format!("Cannot connect to the sidecar: {error}"))?;
            return finish_alloc_env(sidecar, env);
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

    let ipc_mode = loaded.config.ipc_mode.as_deref().unwrap_or_default();
    if !ipc_mode.eq_ignore_ascii_case("pipe") {
        env.record_config_state(
            "IM001",
            format!("Unsupported ipc.mode '{ipc_mode}': only 'pipe' is implemented"),
        );
        return Ok(());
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

/// Run the `hello` and `alloc_env` handshake and install the session.
///
/// Shared by both transports: a handshake or `alloc_env` failure shuts the
/// session down and is reported as an allocation error with no handle.
fn finish_alloc_env(sidecar: Sidecar, env: &Environment) -> Result<(), String> {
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
    use std::path::{Path, PathBuf};

    use crate::config::CONFIG_PATH_ENV;
    use crate::odbc::ffi::allocation::{SQLAllocHandle, SQLFreeHandle};

    #[cfg(feature = "grpc")]
    use std::sync::atomic::{AtomicBool, Ordering};

    #[cfg(feature = "grpc")]
    use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
    #[cfg(feature = "grpc")]
    use flex_odbc_proto::tonic::codegen::async_trait;
    #[cfg(feature = "grpc")]
    use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse, Status};
    #[cfg(feature = "grpc")]
    use flex_odbc_proto::{HelloResponse, OperationResponse, Request, Response};

    #[cfg(feature = "grpc")]
    use crate::ipc::grpc::test_support::TestServer;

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
    fn alloc_handle_env_unsupported_ipc_mode_stores_im001() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = write_config(
            temp.path(),
            "implementation.cmd=sidecar.exe\nprotocol.type=protobuf\nipc.mode=socket\n",
        );
        let _config = ConfigGuard::set(&path);

        let handle = allocate_environment();
        let failure = stored_state(handle).expect("stored failure");
        assert_eq!(failure.sql_state, "IM001");
        assert!(failure.message.contains("ipc.mode"), "{}", failure.message);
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
                }),
                Some(request::Body::FreeEnv(_)) => {
                    self.free_env.store(true, Ordering::SeqCst);
                    response::Body::Operation(OperationResponse {
                        success: true,
                        ..Default::default()
                    })
                }
                _ => response::Body::Operation(OperationResponse {
                    success: true,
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
    fn grpc_config_connects_and_installs_the_sidecar() {
        let free_env = std::sync::Arc::new(AtomicBool::new(false));
        let server = TestServer::start(HandshakeServer {
            free_env: std::sync::Arc::clone(&free_env),
        });

        let temp = tempfile::tempdir().expect("tempdir");
        let path = write_config(
            temp.path(),
            &format!(
                "transport.type=grpc\ntransport.endpoint={}\nprotocol.type=protobuf\n",
                server.endpoint()
            ),
        );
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
        assert!(handles::get_env(id).is_none(), "the handle is freed");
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
