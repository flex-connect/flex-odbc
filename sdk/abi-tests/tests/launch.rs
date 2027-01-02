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

/// Copy `cmd.exe` into a fresh temp directory so its DACL passes the launch
/// check. The caller keeps the returned directory alive for the test.
fn copy_cmd() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().expect("tempdir");
    let source = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("System32")
        .join("cmd.exe");
    let target = long_temp_path(temp.path()).join("cmd.exe");
    std::fs::copy(source, &target).expect("copy cmd.exe");
    (temp, target)
}

/// Kill and reap a helper process when a test exits or panics.
struct HelperGuard(Option<std::process::Child>);

impl HelperGuard {
    fn new(child: std::process::Child) -> Self {
        Self(Some(child))
    }

    fn wait_for_exit(&mut self, timeout: Duration) -> Option<std::process::ExitStatus> {
        let deadline = Instant::now() + timeout;
        loop {
            let status = {
                let child = self.0.as_mut()?;
                child.try_wait().expect("poll the helper")
            };
            if let Some(status) = status {
                self.0 = None;
                return Some(status);
            }
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for HelperGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            drop(child.kill());
            drop(child.wait());
        }
    }
}

/// The environment variable naming the stderr-flood helper's ready file.
const FLOOD_READY_ENV: &str = "FLEX_ODBC_FLOOD_READY_FILE";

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

fn sha256_hex(path: &Path) -> String {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).expect("read the file to hash");
    let digest = Sha256::digest(&bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn launch_sha256_pin_matches_the_mock_and_connects() {
    let fixture = launch_fixture();
    fixture.set("SidecarLaunchSha256", &sha256_hex(&mock()));
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS,
        "a matching executable SHA-256 pin connects"
    );
    let ports = wait_for_bound_ports(fixture.bind_port_file(), 1, Duration::from_secs(15))
        .expect("the launched sidecar reports its port");
    assert!(port_is_open(ports[0]), "the launched endpoint is listening");
    free_pair(&library, &handles);
}

#[test]
fn launch_sha256_mismatch_is_host_only_im001_without_a_child() {
    let fixture = launch_fixture();
    fixture.set("SidecarLaunchSha256", &"0".repeat(64));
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
fn launch_sha256_malformed_is_host_only_im001_without_a_child() {
    let library = open_library();
    let malformed = [
        "not-a-sha256".to_owned(),
        "0".repeat(63),
        "0".repeat(65),
        "g".repeat(64),
    ];
    for raw in &malformed {
        let fixture = launch_fixture();
        fixture.set("SidecarLaunchSha256", raw);
        let handles = alloc_pair(&library);

        assert_eq!(
            sql_connect(&library, handles.dbc, "user", "password"),
            SQL_ERROR,
            "{raw:?}"
        );
        assert_eq!(
            state(&library, SQL_HANDLE_DBC, handles.dbc),
            "IM001",
            "{raw:?}"
        );
        assert!(
            bound_ports(fixture.bind_port_file()).is_empty(),
            "no child is launched for {raw:?}"
        );
        free_pair(&library, &handles);
    }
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
        long_temp_path(dir.path()).join("missing.exe")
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
    let bogus = long_temp_path(dir.path()).join("not-a-program.txt");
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

/// The environment variable naming the helper's ready file.
const HOST_EXIT_READY_ENV: &str = "FLEX_ODBC_HOST_EXIT_READY_FILE";
/// The environment variable naming the helper's stop file.
const HOST_EXIT_STOP_ENV: &str = "FLEX_ODBC_HOST_EXIT_STOP_FILE";

/// A launch-mode fixture plus the helper's ready/stop/pid paths.
struct HostExitSetup {
    fixture: DriverConfigFixture,
    _env: EnvGuard,
    ready: PathBuf,
    stop: PathBuf,
    pidfile: PathBuf,
}

fn host_exit_setup() -> HostExitSetup {
    let fixture = launch_fixture();
    // The idle stop must not be the cause of the sidecar's exit.
    fixture.set_timeouts(10_000, 0);
    let env = EnvGuard::new();
    let pidfile = fixture.dir().join("sidecar.pid");
    let ready = fixture.dir().join("helper.ready");
    let stop = fixture.dir().join("helper.stop");
    env.set("MOCK_SIDECAR_PIDFILE", pidfile.display().to_string());
    env.set(HOST_EXIT_READY_ENV, ready.display().to_string());
    env.set(HOST_EXIT_STOP_ENV, stop.display().to_string());
    HostExitSetup {
        fixture,
        _env: env,
        ready,
        stop,
        pidfile,
    }
}

/// Spawn the same ABI test binary re-exec'd as the `host_exit_helper` test.
fn spawn_host_exit_helper() -> std::process::Child {
    let executable = std::env::current_exe().expect("the ABI test executable");
    std::process::Command::new(executable)
        .args(["--ignored", "--exact", "host_exit_helper"])
        .spawn()
        .expect("spawn the host-exit helper")
}

/// Kills and reaps the helper and best-effort terminates the sidecar if a test
/// fails before either has exited, so a regression cannot leak a process.
struct HostExitGuard {
    child: Option<std::process::Child>,
    pidfile: PathBuf,
    sidecar_pid: Option<u32>,
}

impl HostExitGuard {
    fn new(child: std::process::Child, pidfile: PathBuf) -> Self {
        Self {
            child: Some(child),
            pidfile,
            sidecar_pid: None,
        }
    }

    fn set_sidecar_pid(&mut self, pid: u32) {
        self.sidecar_pid = Some(pid);
    }

    fn wait_for_ready(&mut self, ready: &Path, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        loop {
            if ready.exists() {
                return;
            }
            let status = {
                let child = self.child.as_mut().expect("the helper is still owned");
                child.try_wait().expect("poll the helper")
            };
            if let Some(status) = status {
                self.child = None;
                panic!("the helper exited before readiness: {status:?}");
            }
            if Instant::now() >= deadline {
                panic!("the helper did not become ready within {timeout:?}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_for_exit(&mut self, timeout: Duration) -> std::process::ExitStatus {
        let deadline = Instant::now() + timeout;
        loop {
            let status = {
                let child = self.child.as_mut().expect("the helper is still owned");
                child.try_wait().expect("poll the helper")
            };
            if let Some(status) = status {
                self.child = None;
                return status;
            }
            if Instant::now() >= deadline {
                panic!("the helper did not exit within {timeout:?}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn terminate(&mut self) -> std::process::ExitStatus {
        let mut child = self.child.take().expect("the helper is still owned");
        drop(child.kill());
        child.wait().expect("reap the helper")
    }
}

impl Drop for HostExitGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            drop(child.kill());
            drop(child.wait());
        }
        let pid = self.sidecar_pid.or_else(|| {
            std::fs::read_to_string(&self.pidfile)
                .ok()
                .and_then(|text| text.trim().parse().ok())
        });
        if let Some(pid) = pid
            && process_is_running(pid)
        {
            drop(
                std::process::Command::new("taskkill")
                    .args(["/F", "/PID", &pid.to_string()])
                    .output(),
            );
        }
    }
}

fn read_sidecar_pid(pidfile: &Path) -> u32 {
    std::fs::read_to_string(pidfile)
        .expect("the mock wrote its pid")
        .trim()
        .parse()
        .expect("a decimal pid")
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
    let trace = fixture.dir().join("trace.txt");
    env_guard.set("FLEX_ODBC_TRACE_FILE", trace.display().to_string());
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
    let trace_text = std::fs::read_to_string(&trace).expect("the host wrote the trace file");
    let lines: Vec<&str> = trace_text
        .lines()
        .filter(|line| line.contains("flex-odbc: launched sidecar failed:"))
        .collect();
    assert_eq!(lines.len(), 1, "one launch failure line: {trace_text}");
    let line = lines[0];
    assert!(
        line.contains(&format!("executable={}", mock().display())),
        "{line}"
    );
    assert!(
        line.contains(&format!(
            "args=--bind-port-file \"{}\"",
            fixture.bind_port_file().display()
        )),
        "{line}"
    );
    assert!(line.contains("exit code=unknown"), "{line}");
    assert!(line.contains("stderr=(empty)"), "{line}");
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
    // Three attempts can each spend up to the 2 s stderr drain, so the bound
    // stays well under the 30 s deadline while tolerating parallel test load.
    assert!(
        elapsed < Duration::from_secs(15),
        "the early exit is detected promptly, not after the 30 s deadline: {elapsed:?}"
    );
    assert!(
        bound_ports(fixture.bind_port_file()).is_empty(),
        "the child never bound a port"
    );
}

#[test]
fn launch_early_exit_diagnostic_reports_exit_code_and_stderr_marker() {
    let (_temp, cmd) = copy_cmd();
    let args = "/c more >nul & echo LAUNCH_STDERR_MARKER 1>&2 & exit /b 7 & rem";
    let fixture = DriverConfigFixture::launch_mode(&cmd, args);
    fixture.set_timeouts(30_000, 0);
    let env_guard = EnvGuard::new();
    let trace = fixture.dir().join("trace.txt");
    env_guard.set("FLEX_ODBC_TRACE_FILE", trace.display().to_string());
    let library = open_library();

    let started = Instant::now();
    let (return_code, env) = alloc(&library, SQL_HANDLE_ENV, std::ptr::null_mut());
    let elapsed = started.elapsed();
    assert_eq!(return_code, SQL_ERROR);
    assert!(env.is_null(), "no environment handle is returned");
    // Three attempts can each spend up to the 2 s stderr drain, so the bound
    // stays well under the 30 s deadline while tolerating parallel test load.
    assert!(
        elapsed < Duration::from_secs(15),
        "the early exit is reported promptly: {elapsed:?}"
    );
    assert!(
        bound_ports(fixture.bind_port_file()).is_empty(),
        "the child never bound a port"
    );

    let trace_text = std::fs::read_to_string(&trace).expect("the host wrote the trace file");
    let lines: Vec<&str> = trace_text
        .lines()
        .filter(|line| line.contains("flex-odbc: launched sidecar failed:"))
        .collect();
    assert_eq!(lines.len(), 3, "one line per attempt: {trace_text}");
    for line in &lines {
        assert!(
            line.contains(&format!("executable={}", cmd.display())),
            "{line}"
        );
        assert!(line.contains(&format!("args={args}")), "{line}");
        assert!(line.contains("exit code=7"), "{line}");
        let tail = line
            .split_once("stderr=")
            .map(|(_, tail)| tail)
            .expect("the line carries the captured stderr tail");
        assert!(tail.contains("LAUNCH_STDERR_MARKER"), "{line}");
    }
    let marker = "flex-odbc: SQLAllocHandle(ENV) failed: the launched sidecar did not become ready after 3 attempts (exit code 7); stderr:";
    let start = trace_text
        .find(marker)
        .unwrap_or_else(|| panic!("the allocation failure line is present: {trace_text}"));
    assert!(
        trace_text[start..].contains("LAUNCH_STDERR_MARKER"),
        "the allocation failure carries the captured marker: {trace_text}"
    );
}

#[test]
fn launch_echoed_launch_material_is_redacted_in_the_diagnostic() {
    let (_temp, cmd) = copy_cmd();
    // `cmd` returns the last command's code; `exit /b 7` after the echo keeps
    // the configured exit code while swallowing the host-appended arguments.
    let args = r#"/c powershell -NoProfile -NonInteractive -Command "$s=[Console]::OpenStandardInput();$e=[Console]::OpenStandardError();$s.CopyTo($e);exit 7" & exit /b 7"#;
    let fixture = DriverConfigFixture::launch_mode(&cmd, args);
    // 30 s covers three slow powershell spawns under parallel load.
    fixture.set_timeouts(30_000, 0);
    let env_guard = EnvGuard::new();
    let trace = fixture.dir().join("trace.txt");
    env_guard.set("FLEX_ODBC_TRACE_FILE", trace.display().to_string());
    let library = open_library();

    let started = Instant::now();
    let (return_code, env) = alloc(&library, SQL_HANDLE_ENV, std::ptr::null_mut());
    let elapsed = started.elapsed();
    assert_eq!(return_code, SQL_ERROR);
    assert!(env.is_null(), "no environment handle is returned");
    assert!(
        elapsed < Duration::from_secs(50),
        "the echoed-material exit is reported promptly: {elapsed:?}"
    );

    let trace_text = std::fs::read_to_string(&trace).expect("the host wrote the trace file");
    for expected in [
        "[redacted-token]",
        "[redacted-pem]",
        "exit code 7",
        "SQLAllocHandle(ENV) failed:",
    ] {
        assert!(
            trace_text.contains(expected),
            "missing {expected:?}: {trace_text}"
        );
    }
    for forbidden in ["-----BEGIN", "-----END", "CERTIFICATE", "PRIVATE KEY"] {
        assert!(
            !trace_text.contains(forbidden),
            "leaked {forbidden:?}: {trace_text}"
        );
    }
}

#[test]
fn launch_stderr_flood_does_not_deadlock_readiness() {
    let (_temp, cmd) = copy_cmd();
    let args = format!(
        r#"/c echo FLOOD_START 1>&2 & (for /L %i in (1,1,1500) do @echo XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX 1>&2) & "{}" --bind-port-file "{{port_file}}" --exit-on-free-env"#,
        mock().display()
    );
    let fixture = DriverConfigFixture::launch_mode(&cmd, &args);
    fixture.set_timeouts(20_000, 0);
    let env_guard = EnvGuard::new();
    let ready = fixture.dir().join("helper.ready");
    let host_stderr = fixture.dir().join("host-stderr.txt");
    env_guard.set(FLOOD_READY_ENV, ready.display().to_string());

    let stderr_file = std::fs::File::create(&host_stderr).expect("create the host stderr file");
    let helper =
        std::process::Command::new(std::env::current_exe().expect("the ABI test executable"))
            .args(["--ignored", "--exact", "stderr_flood_helper"])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::from(stderr_file))
            .spawn()
            .expect("spawn the flood helper");
    let mut guard = HelperGuard::new(helper);
    let status = guard.wait_for_exit(Duration::from_secs(100));
    assert!(status.is_some(), "the helper did not time out");
    let status = status.expect("the helper exited");
    assert!(
        status.success(),
        "the helper exits successfully: {status:?}"
    );
    assert!(ready.exists(), "the helper wrote its ready file");
    let ports = bound_ports(fixture.bind_port_file());
    assert_eq!(ports.len(), 1, "the mock bound exactly one port: {ports:?}");
    let mirrored = std::fs::read_to_string(&host_stderr).expect("read the host stderr file");
    assert!(
        !mirrored.is_empty(),
        "the mirror wrote to the host stderr file"
    );
    assert!(
        mirrored.contains("FLOOD_START"),
        "the mirror captured the start of the flood"
    );
}

#[test]
#[ignore = "re-exec'd by the stderr-flood test"]
fn stderr_flood_helper() {
    let Some(ready) = std::env::var_os(FLOOD_READY_ENV) else {
        return;
    };
    let library = open_library();
    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS,
        "the helper connects to the launched mock"
    );
    std::fs::write(&ready, b"ready").expect("write the ready file");
    free_pair(&library, &handles);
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
    fixture.set_timeouts(10_000, 1500);
    let library = open_library();

    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS
    );
    let port = first_port(&fixture);
    assert_eq!(disconnect(&library, handles.dbc), SQL_SUCCESS);

    std::thread::sleep(Duration::from_millis(400));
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
    std::thread::sleep(Duration::from_millis(1600));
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
    let root = long_temp_path(dir.path());
    let executable = root.join("mock-sidecar.exe");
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
    std::fs::rename(&executable, root.join("moved.exe")).expect("rename the executable");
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
    fixture.set_timeouts(10_000, 1500);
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
    std::thread::sleep(Duration::from_secs(1));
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
    env_guard.remove("FLEX_ODBC_OAUTH_CACHE_ROOT");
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

#[test]
fn launch_host_exit_kills_the_sidecar() {
    let setup = host_exit_setup();
    let mut guard = HostExitGuard::new(spawn_host_exit_helper(), setup.pidfile.clone());
    guard.wait_for_ready(&setup.ready, Duration::from_secs(15));
    let pid = read_sidecar_pid(&setup.pidfile);
    guard.set_sidecar_pid(pid);
    let port = first_port(&setup.fixture);
    assert!(
        process_is_running(pid),
        "the sidecar is alive before the host exits"
    );
    assert!(
        port_is_open(port),
        "the sidecar endpoint is open before the host exits"
    );

    std::fs::write(&setup.stop, b"stop").expect("create the stop file");
    let status = guard.wait_for_exit(Duration::from_secs(10));
    assert!(status.success(), "the helper exits normally: {status:?}");

    assert!(
        wait_for_process_exit(pid, Duration::from_secs(15)),
        "the sidecar exits within 15 s of the host's normal exit"
    );
    assert!(
        wait_for_port(port, false, Duration::from_secs(15)),
        "the sidecar port closes within 15 s of the host's normal exit"
    );
}

#[test]
fn launch_host_terminate_kills_the_sidecar() {
    let setup = host_exit_setup();
    let mut guard = HostExitGuard::new(spawn_host_exit_helper(), setup.pidfile.clone());
    guard.wait_for_ready(&setup.ready, Duration::from_secs(15));
    let pid = read_sidecar_pid(&setup.pidfile);
    guard.set_sidecar_pid(pid);
    let port = first_port(&setup.fixture);
    assert!(
        process_is_running(pid),
        "the sidecar is alive before the host is terminated"
    );
    assert!(
        port_is_open(port),
        "the sidecar endpoint is open before the host is terminated"
    );

    let status = guard.terminate();
    assert!(
        !status.success(),
        "the helper is terminated, not exited normally: {status:?}"
    );

    assert!(
        wait_for_process_exit(pid, Duration::from_secs(15)),
        "the sidecar exits within 15 s of the host's TerminateProcess"
    );
    assert!(
        wait_for_port(port, false, Duration::from_secs(15)),
        "the sidecar port closes within 15 s of the host's TerminateProcess"
    );
}

#[test]
#[ignore = "re-exec'd by the host-exit tests"]
fn host_exit_helper() {
    let Some(ready) = std::env::var_os(HOST_EXIT_READY_ENV) else {
        return;
    };
    let stop =
        std::env::var_os(HOST_EXIT_STOP_ENV).expect("the stop file is set with the ready file");
    let library = open_library();
    let handles = alloc_pair(&library);
    assert_eq!(
        sql_connect(&library, handles.dbc, "user", "password"),
        SQL_SUCCESS,
        "the helper connects to the launched mock"
    );
    std::fs::write(&ready, b"ready").expect("write the ready file");
    let deadline = Instant::now() + Duration::from_secs(60);
    while !Path::new(&stop).exists() {
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // Return without freeing the handles: the process exit is the host exit.
}
