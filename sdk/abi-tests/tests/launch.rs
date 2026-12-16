//! ABI: the host-launched sidecar and its idle stop (ADR 0021).
//!
//! The driver key carries `SidecarLaunch`; the DLL spawns the mock itself. The
//! tests observe the child only through its listening endpoint, the launch
//! marker, and the DLL's return codes.
//!
//! Build the driver with `--features test-trust-roots` and the mock first:
//! `cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll`
//! and `cargo build -p flex-odbc-test-harness`, then set `FLEX_ODBC_DLL`.

#![allow(non_snake_case)]

mod common;

use common::*;
use flex_odbc_test_support::{
    DriverConfigFixture, EnvGuard, LAUNCH_ARGS_TEMPLATE, free_loopback_port, launch_args_for,
    port_is_open, wait_for_port,
};

fn mock() -> PathBuf {
    let path = mock_sidecar_path();
    assert!(
        path.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        path.display()
    );
    path
}

/// A launch-mode driver key with the standard mock arguments.
fn launch_fixture() -> DriverConfigFixture {
    DriverConfigFixture::launch_mode(&mock(), LAUNCH_ARGS_TEMPLATE)
}

/// The DLL stays mapped for the test process. The launcher's process-wide idle
/// thread outlives a test's handles, so unloading the module under it faults;
/// a host keeps the driver loaded for its own lifetime.
fn open_library() -> LoadedLibrary {
    LoadedLibrary(std::mem::ManuallyDrop::new(common::library()))
}

struct LoadedLibrary(std::mem::ManuallyDrop<Library>);

impl std::ops::Deref for LoadedLibrary {
    type Target = Library;

    fn deref(&self) -> &Library {
        &self.0
    }
}

fn alloc(library: &Library, kind: i16, parent: SqlHandle) -> (SqlReturn, SqlHandle) {
    let alloc: Symbol<AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let mut handle: SqlHandle = std::ptr::null_mut();
    // SAFETY: the output pointer is writable.
    let return_code = unsafe { alloc(kind, parent, &mut handle) };
    (return_code, handle)
}

fn free(library: &Library, kind: i16, handle: SqlHandle) -> SqlReturn {
    let free: Symbol<FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    // SAFETY: the handle is live for this call.
    unsafe { free(kind, handle) }
}

fn disconnect(library: &Library, dbc: SqlHandle) -> SqlReturn {
    let disconnect: Symbol<DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    // SAFETY: the handle is live.
    unsafe { disconnect(dbc) }
}

fn exec_direct(library: &Library, stmt: SqlHandle, sql: &str) -> SqlReturn {
    let exec: Symbol<ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let mut text = sql.as_bytes().to_vec();
    text.push(0);
    // SAFETY: the statement handle is live and the text is NUL-terminated.
    unsafe { exec(stmt, text.as_mut_ptr(), SQL_NTS_LEN as i32) }
}

fn state(library: &Library, handle_type: i16, handle: SqlHandle) -> String {
    diag_state(library, handle_type, handle)
}

#[test]
fn launch_success_allocates_and_connects() {
    let fixture = launch_fixture();
    let port = fixture.port().expect("launch port");
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    assert!(
        wait_for_port(port, true, Duration::from_secs(15)),
        "the launched endpoint is listening"
    );
    free_pair(&library, &handles);
}

#[test]
fn launch_missing_executable_is_host_only_im001() {
    let missing = {
        let dir = tempfile::tempdir().expect("tempdir");
        dir.path().join("missing.exe")
    };
    let _fixture = DriverConfigFixture::launch_mode(&missing, LAUNCH_ARGS_TEMPLATE);
    let library = open_library();
    let handles = alloc_pair(&library);

    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_ERROR
    );
    assert_eq!(state(&library, SQL_HANDLE_DBC, handles.dbc), "IM001");
    assert_eq!(
        driver_connect(&library, handles.dbc, "DSN=mock;"),
        SQL_ERROR
    );
    assert_eq!(state(&library, SQL_HANDLE_DBC, handles.dbc), "IM001");
    free_pair(&library, &handles);
}

#[test]
fn launch_spawn_failure_is_host_only_im001() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bogus = dir.path().join("not-a-program.txt");
    std::fs::write(&bogus, b"this is not a Windows executable").expect("write the bogus file");
    let _fixture = DriverConfigFixture::launch_mode(&bogus, LAUNCH_ARGS_TEMPLATE);
    let library = open_library();
    let handles = alloc_pair(&library);

    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_ERROR
    );
    assert_eq!(state(&library, SQL_HANDLE_DBC, handles.dbc), "IM001");
    free_pair(&library, &handles);
}

#[test]
fn launch_readiness_timeout_fails_allocation() {
    let fixture = launch_fixture();
    let endpoint = fixture.port().expect("launch port");
    let mut other = free_loopback_port();
    while other == endpoint {
        other = free_loopback_port();
    }
    let args = launch_args_for(
        other,
        fixture.server_certificate().expect("certificate"),
        fixture.server_key().expect("key"),
        fixture.token_path().expect("token"),
        "127.0.0.1",
    );
    fixture.set_launch_args(&args);
    fixture.set_timeouts(1000, 0);
    let library = open_library();

    let started = Instant::now();
    let (return_code, env) = alloc(&library, SQL_HANDLE_ENV, std::ptr::null_mut());
    let elapsed = started.elapsed();
    assert_eq!(return_code, SQL_ERROR);
    assert!(env.is_null(), "no environment handle is returned");
    assert!(elapsed >= Duration::from_millis(1000), "{elapsed:?}");
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
    assert!(
        wait_for_port(other, false, Duration::from_secs(5)),
        "the child that bound the wrong port is terminated"
    );
}

#[test]
fn launch_early_exit_fails_allocation_promptly() {
    let fixture = launch_fixture();
    let port = fixture.port().expect("launch port");
    let missing = fixture.dir().join("missing.pem");
    let args = format!(
        "--tls-cert \"{}\" --tls-key \"{}\" --bind 127.0.0.1:{port} --token-file \"{}\"",
        missing.display(),
        missing.display(),
        fixture.token_path().expect("token").display()
    );
    fixture.set_launch_args(&args);
    fixture.set_timeouts(30_000, 0);
    let library = open_library();

    let started = Instant::now();
    let (return_code, env) = alloc(&library, SQL_HANDLE_ENV, std::ptr::null_mut());
    let elapsed = started.elapsed();
    assert_eq!(return_code, SQL_ERROR);
    assert!(env.is_null(), "no environment handle is returned");
    assert!(
        elapsed < Duration::from_secs(5),
        "the early exit is detected promptly, not after the 30 s deadline: {elapsed:?}"
    );
}

#[test]
fn launch_shared_process_serves_two_environments_once() {
    let windows = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let cmd = windows.join("System32").join("cmd.exe");
    let marker_dir = tempfile::tempdir().expect("tempdir");
    let marker = marker_dir.path().join("launch-marker.txt");
    let fixture = DriverConfigFixture::launch_mode(&cmd, LAUNCH_ARGS_TEMPLATE);
    let port = fixture.port().expect("launch port");
    let flags = launch_args_for(
        port,
        fixture.server_certificate().expect("certificate"),
        fixture.server_key().expect("key"),
        fixture.token_path().expect("token"),
        "127.0.0.1",
    );
    let args = format!(
        "/c echo x >> \"{}\" & \"{}\" {flags}",
        marker.display(),
        mock().display()
    );
    fixture.set_launch_args(&args);

    let library = open_library();
    let first = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, first.dbc, "user", "password"),
        SQL_SUCCESS
    );
    let second = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, second.dbc, "user", "password"),
        SQL_SUCCESS
    );

    let lines = std::fs::read_to_string(&marker)
        .unwrap_or_default()
        .lines()
        .count();
    assert_eq!(lines, 1, "one launched process serves both environments");

    free_pair(&library, &first);
    free_pair(&library, &second);
}

#[test]
fn launch_idle_stop_after_last_disconnect() {
    let fixture = launch_fixture();
    fixture.set_timeouts(10_000, 2000);
    let port = fixture.port().expect("launch port");
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    assert_eq!(disconnect(&library, handles.dbc), SQL_SUCCESS);

    std::thread::sleep(Duration::from_millis(500));
    assert!(
        port_is_open(port),
        "the process is still alive during the idle grace"
    );
    assert!(
        wait_for_port(port, false, Duration::from_secs(15)),
        "the idle stop closes the endpoint"
    );
    free_pair(&library, &handles);
}

#[test]
fn launch_connected_but_idle_holds_channel_and_process() {
    let fixture = launch_fixture();
    fixture.set("TransportIdleTimeoutMs", "1000");
    fixture.set_timeouts(10_000, 800);
    let port = fixture.port().expect("launch port");
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    std::thread::sleep(Duration::from_millis(2500));
    assert!(port_is_open(port), "the process stays while connected");

    let (return_code, stmt) = alloc(&library, SQL_HANDLE_STMT, handles.dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(
        exec_direct(&library, stmt, "SELECT 1"),
        SQL_SUCCESS,
        "the connection still executes after the channel idle close"
    );
    assert_eq!(free(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

    assert_eq!(disconnect(&library, handles.dbc), SQL_SUCCESS);
    assert!(
        wait_for_port(port, false, Duration::from_secs(15)),
        "the idle stop fires after the last disconnect"
    );
    free_pair(&library, &handles);
}

#[test]
fn launch_relaunch_after_idle_stop_reopens_the_channel() {
    let fixture = launch_fixture();
    fixture.set_timeouts(10_000, 500);
    let port = fixture.port().expect("launch port");
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    assert_eq!(disconnect(&library, handles.dbc), SQL_SUCCESS);
    assert!(
        wait_for_port(port, false, Duration::from_secs(15)),
        "the first child idle-stops"
    );

    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS,
        "the existing connection relaunches the child"
    );
    assert!(
        wait_for_port(port, true, Duration::from_secs(15)),
        "the relaunched endpoint is listening"
    );

    let second = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, second.dbc, "user", "password"),
        SQL_SUCCESS,
        "a second environment shares the relaunched process"
    );

    free_pair(&library, &second);
    free_pair(&library, &handles);
    assert!(
        wait_for_port(port, false, Duration::from_secs(15)),
        "the relaunched child idle-stops after the last environment is freed"
    );
}

#[test]
fn launch_relaunch_missing_executable_is_im001() {
    let dir = tempfile::tempdir().expect("tempdir");
    let executable = dir.path().join("mock-sidecar.exe");
    std::fs::copy(mock(), &executable).expect("copy the mock sidecar");
    let fixture = DriverConfigFixture::launch_mode(&executable, LAUNCH_ARGS_TEMPLATE);
    fixture.set_timeouts(10_000, 500);
    let port = fixture.port().expect("launch port");
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    assert_eq!(disconnect(&library, handles.dbc), SQL_SUCCESS);
    assert!(
        wait_for_port(port, false, Duration::from_secs(15)),
        "the child idle-stops"
    );

    // The executable is no longer startable: the failed relaunch is a local
    // configuration defect, never the establish-time transport 08001.
    std::fs::rename(&executable, dir.path().join("moved.exe")).expect("rename the executable");
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_ERROR
    );
    assert_eq!(state(&library, SQL_HANDLE_DBC, handles.dbc), "IM001");

    free_pair(&library, &handles);
}

#[test]
fn launch_env_free_does_not_stop_the_child() {
    let fixture = launch_fixture();
    fixture.set_timeouts(10_000, 5000);
    let port = fixture.port().expect("launch port");
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    assert_eq!(disconnect(&library, handles.dbc), SQL_SUCCESS);
    assert_eq!(free(&library, SQL_HANDLE_DBC, handles.dbc), SQL_SUCCESS);
    assert_eq!(free(&library, SQL_HANDLE_ENV, handles.env), SQL_SUCCESS);

    std::thread::sleep(Duration::from_millis(200));
    assert!(
        port_is_open(port),
        "freeing the environment does not stop the child"
    );
    assert!(
        wait_for_port(port, false, Duration::from_secs(20)),
        "the idle stop still ends the child"
    );
}

#[test]
fn launch_crash_is_not_respawned_under_the_environment() {
    let fixture = launch_fixture();
    let port = fixture.port().expect("launch port");
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_MODE", "die-after-connect");
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    let (return_code, stmt) = alloc(&library, SQL_HANDLE_STMT, handles.dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(
        exec_direct(&library, stmt, "SELECT 1"),
        SQL_ERROR,
        "the crashed transport fails the call"
    );
    assert_eq!(state(&library, SQL_HANDLE_STMT, stmt), "08S01");
    assert!(
        wait_for_port(port, false, Duration::from_secs(5)),
        "the crashed child is not respawned under the environment"
    );

    // A new environment launches a replacement.
    let (return_code, new_env) = alloc(&library, SQL_HANDLE_ENV, std::ptr::null_mut());
    assert_eq!(return_code, SQL_SUCCESS);
    assert!(!new_env.is_null());
    assert_eq!(free(&library, SQL_HANDLE_ENV, new_env), SQL_SUCCESS);

    assert_eq!(free(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(free(&library, SQL_HANDLE_DBC, handles.dbc), SQL_SUCCESS);
    assert_eq!(free(&library, SQL_HANDLE_ENV, handles.env), SQL_SUCCESS);
}

#[test]
fn launch_zero_idle_timeout_keeps_the_child() {
    let fixture = launch_fixture();
    fixture.set("TransportIdleTimeoutMs", "500");
    fixture.set_timeouts(10_000, 0);
    let port = fixture.port().expect("launch port");
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    assert_eq!(disconnect(&library, handles.dbc), SQL_SUCCESS);
    std::thread::sleep(Duration::from_secs(3));
    assert!(
        port_is_open(port),
        "a zero idle timeout disables the idle stop"
    );
    free_pair(&library, &handles);
}
