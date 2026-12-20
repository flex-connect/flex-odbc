//! ABI: the host-launched sidecar and its idle stop (ADR 0021).
//!
//! The driver key carries `SidecarLaunchExecutable`; the DLL chooses a loopback
//! port, spawns the mock itself, and appends `--bind 127.0.0.1:<port>` and
//! `--launch-material-stdin` to the configured launch arguments. The tests
//! observe the child only through the port the mock reports in its bind-port
//! file, the port's listening state, and the DLL's return codes.
//!
//! Build the driver with `--features test-trust-roots` and the mock first:
//! `cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll`
//! and `cargo build -p flex-odbc-test-harness`, then set `FLEX_ODBC_DLL`.

#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;
use flex_odbc_test_support::{
    DriverConfigFixture, EnvGuard, LAUNCH_ARGS_TEMPLATE, bound_ports, port_is_open,
    wait_for_bound_ports, wait_for_port,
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

/// The first port the launched mock reported.
fn first_port(fixture: &DriverConfigFixture) -> u16 {
    wait_for_bound_ports(fixture.bind_port_file(), 1, Duration::from_secs(15))
        .expect("the launched sidecar reports its port")
        .first()
        .copied()
        .expect("one port")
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
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    let ports = wait_for_bound_ports(fixture.bind_port_file(), 1, Duration::from_secs(15))
        .expect("the launched sidecar reports its port");
    assert_eq!(ports.len(), 1);
    assert!(port_is_open(ports[0]), "the launched endpoint is listening");
    free_pair(&library, &handles);
}

#[test]
fn launch_missing_executable_is_host_only_im001() {
    let missing = {
        let dir = tempfile::tempdir().expect("tempdir");
        dir.path().join("missing.exe")
    };
    let fixture = DriverConfigFixture::launch_mode(&missing, LAUNCH_ARGS_TEMPLATE);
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
    assert!(
        bound_ports(fixture.bind_port_file()).is_empty(),
        "no child is launched"
    );
    free_pair(&library, &handles);
}

#[test]
fn launch_spawn_failure_is_host_only_im001() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bogus = dir.path().join("not-a-program.txt");
    std::fs::write(&bogus, b"this is not a Windows executable").expect("write the bogus file");
    let fixture = DriverConfigFixture::launch_mode(&bogus, LAUNCH_ARGS_TEMPLATE);
    let library = open_library();
    let handles = alloc_pair(&library);

    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_ERROR
    );
    assert_eq!(state(&library, SQL_HANDLE_DBC, handles.dbc), "IM001");
    assert!(
        bound_ports(fixture.bind_port_file()).is_empty(),
        "no child is launched"
    );
    free_pair(&library, &handles);
}

/// Whether a process with `pid` is still running, via `tasklist`.
fn process_is_running(pid: u32) -> bool {
    let output = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
        .expect("run tasklist");
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .any(|line| line.contains(&format!("\"{pid}\"")))
}

fn wait_for_process_exit(pid: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if !process_is_running(pid) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn launch_readiness_timeout_fails_allocation() {
    let fixture = launch_fixture();
    // The mock reads the host material, then waits before binding, so the
    // readiness deadline expires with a live child.
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_BIND_DELAY_MS", "10000");
    let pidfile = fixture.dir().join("child.pid");
    env_guard.set("MOCK_SIDECAR_PIDFILE", pidfile.display().to_string());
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
        bound_ports(fixture.bind_port_file()).is_empty(),
        "the child never bound a port"
    );
    let pid: u32 = std::fs::read_to_string(&pidfile)
        .expect("the child wrote its pid")
        .trim()
        .parse()
        .expect("a decimal pid");
    assert!(
        wait_for_process_exit(pid, Duration::from_secs(5)),
        "the child that missed the readiness deadline is terminated"
    );
}

#[test]
fn launch_early_exit_fails_allocation_promptly() {
    let fixture = launch_fixture();
    // The mock reads and accepts the host material, then exits before binding.
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_MODE", "close");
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
    assert!(
        bound_ports(fixture.bind_port_file()).is_empty(),
        "the child never bound a port"
    );
}

#[test]
fn launch_shared_process_serves_two_environments_once() {
    let fixture = launch_fixture();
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

    let ports = wait_for_bound_ports(fixture.bind_port_file(), 1, Duration::from_secs(15))
        .expect("the launched sidecar reports its port");
    assert_eq!(
        ports.len(),
        1,
        "one launched process serves both environments"
    );
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        bound_ports(fixture.bind_port_file()).len(),
        1,
        "a second environment does not spawn another process"
    );

    free_pair(&library, &first);
    free_pair(&library, &second);
}

#[test]
fn launch_idle_stop_after_last_disconnect() {
    let fixture = launch_fixture();
    fixture.set_timeouts(10_000, 2000);
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    let port = first_port(&fixture);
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
fn launch_connected_but_idle_holds_the_process() {
    let fixture = launch_fixture();
    // `TransportIdleTimeoutMs` is unread in launch mode: the process idle stop
    // bounds the child instead of the channel idle close.
    fixture.set_timeouts(10_000, 800);
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    let port = first_port(&fixture);
    std::thread::sleep(Duration::from_millis(2500));
    assert!(port_is_open(port), "the process stays while connected");

    let (return_code, stmt) = alloc(&library, SQL_HANDLE_STMT, handles.dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(
        exec_direct(&library, stmt, "SELECT 1"),
        SQL_SUCCESS,
        "the connection still executes while the process is held"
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
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    let first = first_port(&fixture);
    assert_eq!(disconnect(&library, handles.dbc), SQL_SUCCESS);
    assert!(
        wait_for_port(first, false, Duration::from_secs(15)),
        "the first child idle-stops"
    );

    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS,
        "the existing connection relaunches the child"
    );
    let ports = wait_for_bound_ports(fixture.bind_port_file(), 2, Duration::from_secs(15))
        .expect("the relaunch reports a new port");
    assert_eq!(ports.len(), 2);
    assert_ne!(ports[0], ports[1], "a relaunch chooses a new port");
    assert!(
        port_is_open(ports[1]),
        "the relaunched endpoint is listening"
    );

    let second = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, second.dbc, "user", "password"),
        SQL_SUCCESS,
        "a second environment shares the relaunched process"
    );
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        bound_ports(fixture.bind_port_file()).len(),
        2,
        "the second environment does not spawn a third child"
    );

    free_pair(&library, &second);
    free_pair(&library, &handles);
    assert!(
        wait_for_port(ports[1], false, Duration::from_secs(15)),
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
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    let port = first_port(&fixture);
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
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    let port = first_port(&fixture);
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
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_MODE", "die-after-connect");
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    let first = first_port(&fixture);
    let (return_code, stmt) = alloc(&library, SQL_HANDLE_STMT, handles.dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(
        exec_direct(&library, stmt, "SELECT 1"),
        SQL_ERROR,
        "the crashed transport fails the call"
    );
    assert_eq!(state(&library, SQL_HANDLE_STMT, stmt), "08S01");
    assert!(
        wait_for_port(first, false, Duration::from_secs(5)),
        "the crashed child is not respawned under the environment"
    );

    // A new environment launches a replacement on a new port.
    let (return_code, new_env) = alloc(&library, SQL_HANDLE_ENV, std::ptr::null_mut());
    assert_eq!(return_code, SQL_SUCCESS);
    assert!(!new_env.is_null());
    let ports = wait_for_bound_ports(fixture.bind_port_file(), 2, Duration::from_secs(15))
        .expect("the new environment launches a replacement");
    assert_ne!(ports[0], ports[1], "the replacement chooses a new port");
    assert_eq!(free(&library, SQL_HANDLE_ENV, new_env), SQL_SUCCESS);

    assert_eq!(free(&library, SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(free(&library, SQL_HANDLE_DBC, handles.dbc), SQL_SUCCESS);
    assert_eq!(free(&library, SQL_HANDLE_ENV, handles.env), SQL_SUCCESS);
}

#[test]
fn launch_zero_idle_timeout_keeps_the_child() {
    let fixture = launch_fixture();
    fixture.set_timeouts(10_000, 0);
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    let port = first_port(&fixture);
    assert_eq!(disconnect(&library, handles.dbc), SQL_SUCCESS);
    std::thread::sleep(Duration::from_secs(3));
    assert!(
        port_is_open(port),
        "a zero idle timeout disables the idle stop"
    );
    free_pair(&library, &handles);
}

#[test]
fn launch_ignores_operator_transport_configuration() {
    let fixture = launch_fixture();
    // Launch mode reads none of these values, so even unusable ones must not
    // fail the load or the connect.
    fixture.set("TransportEndpoint", "not an endpoint");
    fixture.set("TransportTlsServerName", "not a valid name!");
    fixture.set("TransportTlsCert", r"C:\missing\client.pem");
    fixture.set("TransportTlsKey", r"C:\missing\client.key");
    fixture.set("TransportTokenFile", r"C:\missing\token");
    fixture.set("TransportIdleTimeoutMs", "not-a-number");
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS,
        "the launch key ignores every operator transport value"
    );
    let ports = wait_for_bound_ports(fixture.bind_port_file(), 1, Duration::from_secs(15))
        .expect("the launched sidecar reports its port");
    assert!(port_is_open(ports[0]), "the chosen port is dialed");
    free_pair(&library, &handles);
}

#[test]
fn launch_success_leaves_no_material_file() {
    let fixture = launch_fixture();
    // A fresh `LOCALAPPDATA` proves the host creates no state directory.
    let local = tempfile::tempdir().expect("tempdir");
    let env_guard = EnvGuard::new();
    env_guard.set("LOCALAPPDATA", local.path().display().to_string());
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    wait_for_bound_ports(fixture.bind_port_file(), 1, Duration::from_secs(15))
        .expect("the launched sidecar reports its port");

    // The fixture owns only the bind-port file; the host mints the material in
    // memory and writes no file.
    let mut names: Vec<String> = std::fs::read_dir(fixture.dir())
        .expect("list the fixture directory")
        .map(|entry| {
            entry
                .expect("directory entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec!["bound-ports.txt".to_owned()],
        "no material file is written to the fixture directory"
    );
    assert!(
        std::fs::read_dir(local.path())
            .expect("list the state directory")
            .next()
            .is_none(),
        "the host creates no state directory"
    );

    free_pair(&library, &handles);
}

#[test]
fn launch_impostor_listener_is_rejected_without_fallback() {
    let fixture = launch_fixture();
    fixture.set_timeouts(20_000, 0);
    // The mock serves a freshly minted certificate instead of the host's
    // material, so the host's pin rejects every attempt.
    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_IGNORE_LAUNCH_MATERIAL", "1");
    let library = open_library();

    let started = Instant::now();
    let (return_code, env) = alloc(&library, SQL_HANDLE_ENV, std::ptr::null_mut());
    let elapsed = started.elapsed();
    assert_eq!(
        return_code, SQL_ERROR,
        "the pinned handshake never succeeds"
    );
    assert!(env.is_null(), "no environment handle is returned");
    assert!(
        elapsed < Duration::from_secs(30),
        "the attempt cap bounds the failure: {elapsed:?}"
    );

    // A pin mismatch is a failed attempt: the host respawns on a new port
    // rather than accepting the impostor or falling back to the system store.
    let ports = wait_for_bound_ports(fixture.bind_port_file(), 2, Duration::from_secs(15))
        .expect("the host respawned after the pin mismatch");
    assert!(ports.len() >= 2, "{ports:?}");
    for port in &ports {
        assert!(
            wait_for_port(*port, false, Duration::from_secs(10)),
            "the rejected child {port} is terminated"
        );
    }
}
