//! A throwaway `HKCU` ODBCINST.INI base and ODBC.INI root for tests.
//!
//! The fixture creates a unique `HKCU\SOFTWARE\FlexOdbcTests\...` tree with a
//! `flex-odbc` driver subkey, points `FLEX_ODBC_ODBCINST_ROOT` at it, and points
//! `FLEX_ODBC_ODBCINI_ROOT` at a fresh empty sibling root so connect-time DSN
//! resolution never reads the machine's real ODBC.INI. It holds a process-wide
//! lock, and deletes both trees and restores the environment on drop. It needs
//! no elevation and mirrors the SDK's test-only overrides.

use std::cell::Cell;
use std::ffi::OsStr;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WOW64_64KEY, KEY_WRITE, REG_DWORD, REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteKeyExW, RegDeleteTreeW, RegQueryValueExW, RegSetValueExW,
};

use crate::EnvGuard;
use crate::grpc_fixture::GrpcForwarder;
use crate::test_trust::{DLL_ENV, DllTrustRootsGuard};

/// The test/deployment registry-base override, relative to `HKCU`.
pub const ODBCINST_ROOT_ENV: &str = "FLEX_ODBC_ODBCINST_ROOT";

/// The test/deployment ODBC.INI root override, relative to `HKCU`.
pub const ODBCINI_ROOT_ENV: &str = "FLEX_ODBC_ODBCINI_ROOT";

/// The registered driver name.
pub const DRIVER_NAME: &str = "flex-odbc";

const TEST_ROOT: &str = r"SOFTWARE\FlexOdbcTests";

/// Serializes every fixture in this process. Tests run with
/// `--test-threads=1`, and this lock keeps a binary that does not honor that
/// flag from racing the process-global environment.
static LOCK: Mutex<()> = Mutex::new(());

thread_local! {
    /// How many fixtures this thread holds. Only the outermost one holds
    /// `LOCK`, so a test that keeps two fixtures alive on one thread does not
    /// deadlock; the environment stays last-fixture-wins.
    static LOCK_DEPTH: Cell<usize> = const { Cell::new(0) };
}

/// Take `LOCK` for the outermost live fixture on this thread, and count a
/// nested fixture without blocking.
fn acquire_lock() -> Option<MutexGuard<'static, ()>> {
    LOCK_DEPTH.with(|depth| {
        let held = depth.get();
        depth.set(held + 1);
        if held == 0 {
            Some(LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
        } else {
            None
        }
    })
}

/// A writable registry key, closed on drop.
struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the handle came from `RegCreateKeyExW` and is closed once.
        unsafe { RegCloseKey(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Create `path` under `HKEY_CURRENT_USER`, one component at a time, and return
/// the leaf key open for reading and writing.
fn create_key(path: &str) -> Result<Key, WIN32_ERROR> {
    let mut current = HKEY_CURRENT_USER;
    let mut leaf: Option<Key> = None;
    for component in path.split('\\').filter(|component| !component.is_empty()) {
        let component = wide(component);
        let mut key: HKEY = std::ptr::null_mut();
        let mut disposition = 0u32;
        // SAFETY: `component` is NUL-terminated, the class and security
        // pointers are null, and `key`/`disposition` are writable.
        let status = unsafe {
            RegCreateKeyExW(
                current,
                component.as_ptr(),
                0,
                std::ptr::null(),
                0,
                KEY_READ | KEY_WRITE | KEY_WOW64_64KEY,
                std::ptr::null(),
                &mut key,
                &mut disposition,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(status);
        }
        leaf = Some(Key(key));
        current = key;
    }
    leaf.ok_or(ERROR_FILE_NOT_FOUND)
}

fn set_value(key: &Key, name: &str, kind: u32, data: &[u8]) -> Result<(), WIN32_ERROR> {
    let name = wide(name);
    // SAFETY: `name` is NUL-terminated and `data` is a buffer of `data.len()`.
    let status = unsafe {
        RegSetValueExW(
            key.0,
            name.as_ptr(),
            0,
            kind,
            data.as_ptr(),
            data.len() as u32,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(status)
    }
}

fn delete_tree(path: &str) {
    let path = wide(path);
    // SAFETY: `path` is NUL-terminated and the hive is valid.
    let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, path.as_ptr()) };
    if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
        // SAFETY: as above; the leaf no longer has subkeys.
        unsafe { RegDeleteKeyExW(HKEY_CURRENT_USER, path.as_ptr(), KEY_WOW64_64KEY, 0) };
    }
}

/// Map a former property key to its registry value name.
pub fn registry_value_name(property: &str) -> Option<&'static str> {
    Some(match property {
        "implementation.cmd" => "SidecarCommand",
        "protocol.type" => "ProtocolType",
        "transport.type" => "TransportType",
        "transport.endpoint" => "TransportEndpoint",
        "transport.tls.cert" => "TransportTlsCert",
        "transport.tls.key" => "TransportTlsKey",
        "transport.tls.server_name" => "TransportTlsServerName",
        "transport.token.file" => "TransportTokenFile",
        "setup.schema" => "SetupSchema",
        "setup.provider" => "SetupProvider",
        "sidecar.launch_executable" => "SidecarLaunchExecutable",
        "sidecar.launch_args" => "SidecarLaunchArgs",
        "sidecar.launch_timeout_ms" => "SidecarLaunchTimeoutMs",
        "sidecar.idle_timeout_ms" => "SidecarIdleTimeoutMs",
        _ => return None,
    })
}

/// The launch-argument template: the fixture substitutes `{port_file}` and the
/// host appends `--bind 127.0.0.1:<port>` and `--launch-material-stdin`. The
/// template names no bind address and no material file: the host owns the
/// loopback port and mints the material.
pub const LAUNCH_ARGS_TEMPLATE: &str = "--bind-port-file \"{port_file}\"";

/// A free loopback TCP port: bind `127.0.0.1:0`, read the port, and release it.
pub fn free_loopback_port() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind a free loopback port");
    listener
        .local_addr()
        .expect("read the loopback port")
        .port()
}

/// A sidecar launch-argument string for the mock, with the port-file path
/// quoted. The host appends `--bind 127.0.0.1:<port>` and
/// `--launch-material-stdin`; the template names no bind address and no
/// material file.
pub fn launch_args_for(port_file: &Path) -> String {
    format!("--bind-port-file \"{}\"", port_file.display())
}

/// Parse the complete non-empty lines of a bind-port file as decimal ports.
pub fn bound_ports(path: &Path) -> Vec<u16> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect()
}

/// Poll until `path` holds at least `count` port lines, bounded by `timeout`.
pub fn wait_for_bound_ports(path: &Path, count: usize, timeout: Duration) -> Option<Vec<u16>> {
    let deadline = Instant::now() + timeout;
    loop {
        let ports = bound_ports(path);
        if ports.len() >= count {
            return Some(ports);
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Whether the loopback endpoint accepts a TCP connection.
pub fn port_is_open(port: u16) -> bool {
    TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(200),
    )
    .is_ok()
}

/// Poll until the endpoint's listening state is `open`, bounded by `timeout`.
pub fn wait_for_port(port: u16, open: bool, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if port_is_open(port) == open {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn substitute_launch_args(template: &str, port_file: &Path) -> String {
    template.replace("{port_file}", &port_file.display().to_string())
}

/// The launch-mode fixture state. The host mints the material at each spawn,
/// so the fixture owns only the port file. It starts no child.
struct LaunchFixture {
    bind_port_file: PathBuf,
}

/// A writable second driver key under a [`DriverConfigFixture`]'s base.
pub struct DriverKey {
    key: Key,
}

impl DriverKey {
    /// Write a `REG_SZ` value under this driver key.
    pub fn set(&self, name: &str, value: &str) {
        let data: Vec<u8> = OsStr::new(value)
            .encode_wide()
            .chain(std::iter::once(0))
            .flat_map(u16::to_le_bytes)
            .collect();
        set_value(&self.key, name, REG_SZ, &data)
            .unwrap_or_else(|code| panic!("write registry value {name}: Windows error {code}"));
    }

    /// Write a `REG_DWORD` value under this driver key.
    pub fn set_u32(&self, name: &str, value: u32) {
        set_value(&self.key, name, REG_DWORD, &value.to_le_bytes())
            .unwrap_or_else(|code| panic!("write registry value {name}: Windows error {code}"));
    }

    /// Write a former dotted property key by its registry value name.
    pub fn set_property(&self, property: &str, value: &str) {
        let name = registry_value_name(property)
            .unwrap_or_else(|| panic!("unknown former property key {property}"));
        self.set(name, value);
    }
}

/// A temporary driver key plus its environment and lock guard.
pub struct DriverConfigFixture {
    // Declared first so the environment is restored before the lock releases.
    _env: EnvGuard,
    _lock: Option<MutexGuard<'static, ()>>,
    base: String,
    ini_base: String,
    key: Option<Key>,
    // Dropped before `dir`, so every spawned child is reaped before its
    // certificate and token files disappear.
    grpc: Option<GrpcForwarder>,
    // Launch-mode material; no child is started by the fixture.
    launch: Option<LaunchFixture>,
    // Cleared when the fixture drops; the test DLL keeps the process-global
    // roots only while the fixture is alive.
    trust_roots: Option<DllTrustRootsGuard>,
    dir: tempfile::TempDir,
}

impl DriverConfigFixture {
    /// A base with a writable `flex-odbc` driver subkey and no values.
    pub fn new() -> Self {
        Self::create(true)
    }

    /// A base with no `flex-odbc` driver subkey.
    pub fn empty() -> Self {
        Self::create(false)
    }

    /// A key that loads but is unusable: a plaintext endpoint, no TLS.
    pub fn unusable() -> Self {
        let fixture = Self::new();
        fixture.set("ProtocolType", "protobuf");
        fixture.set("TransportEndpoint", "http://127.0.0.1:1");
        fixture
    }

    /// A base whose `flex-odbc` key runs the quoted `command` path over gRPC.
    ///
    /// This is the mock form the ABI tests use, so the child receives the
    /// mock-only `--exit-on-free-env` flag.
    pub fn with_sidecar(command: &Path) -> Self {
        Self::with_mock_sidecar_command(&format!("\"{}\"", command.display()))
    }

    /// A base whose `flex-odbc` key runs the full mock `command` line over
    /// gRPC, with the mock-only `--exit-on-free-env` flag.
    pub fn with_mock_sidecar_command(command: &str) -> Self {
        Self::start_forwarder(command, true)
    }

    /// A base whose `flex-odbc` key runs the full `command` line over gRPC.
    ///
    /// A forwarder is started in-process and its endpoint and TLS material are
    /// written to the driver key. `command` may name a real sample, so no
    /// mock-only flag is appended.
    pub fn with_sidecar_command(command: &str) -> Self {
        Self::start_forwarder(command, false)
    }

    fn start_forwarder(command: &str, exit_on_free_env: bool) -> Self {
        let mut fixture = Self::new();
        let forwarder = GrpcForwarder::start(command, fixture.dir(), exit_on_free_env)
            .unwrap_or_else(|error| panic!("gRPC fixture for {command}: {error}"));
        let trust_roots = match std::env::var_os(DLL_ENV) {
            Some(_) => {
                let pem = std::fs::read(forwarder.ca_path())
                    .unwrap_or_else(|error| panic!("read the fixture certificate: {error}"));
                Some(
                    DllTrustRootsGuard::for_environment(&pem)
                        .unwrap_or_else(|error| panic!("gRPC fixture for {command}: {error}")),
                )
            }
            None => None,
        };
        fixture.set("ProtocolType", "protobuf");
        fixture.set(
            "TransportEndpoint",
            &format!("https://127.0.0.1:{}", forwarder.port()),
        );
        fixture.set("TransportTlsServerName", "localhost");
        fixture.set(
            "TransportTokenFile",
            &forwarder.token_path().display().to_string(),
        );
        fixture.grpc = Some(forwarder);
        fixture.trust_roots = trust_roots;
        fixture
    }

    /// A base whose `flex-odbc` key launches `executable` on demand.
    ///
    /// The host mints the authentication material at each spawn, so the fixture
    /// writes only `ProtocolType` and the launch values: no `TransportEndpoint`,
    /// no TLS value, no token file, no trust root, and no state directory.
    /// `launch_args` may contain `{port_file}`; the fixture substitutes it and
    /// the host appends `--bind 127.0.0.1:<port>` and
    /// `--launch-material-stdin`. It starts no child: the host chooses the port
    /// and spawns at environment allocation.
    pub fn launch_mode(executable: &Path, launch_args: &str) -> Self {
        let mut fixture = Self::new();
        let bind_port_file = fixture.dir().join("bound-ports.txt");
        std::fs::File::create(&bind_port_file).expect("create the bind-port file");
        let args = substitute_launch_args(launch_args, &bind_port_file);
        fixture.set("ProtocolType", "protobuf");
        fixture.set("SidecarLaunchExecutable", &executable.display().to_string());
        fixture.set("SidecarLaunchArgs", &args);
        fixture.set("SidecarLaunchTimeoutMs", "10000");
        fixture.set("SidecarIdleTimeoutMs", "300000");
        fixture.launch = Some(LaunchFixture { bind_port_file });
        fixture
    }

    fn create(create_driver: bool) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};

        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let lock = acquire_lock();
        let index = NEXT.fetch_add(1, Ordering::Relaxed);
        let base = format!(r"{}\fixture-{}-{}", TEST_ROOT, std::process::id(), index);
        let ini_base = format!(
            r"{}\fixture-{}-{}-ini",
            TEST_ROOT,
            std::process::id(),
            index
        );
        let env = EnvGuard::new();
        env.set(ODBCINST_ROOT_ENV, &base);
        env.set(ODBCINI_ROOT_ENV, &ini_base);
        create_key(&ini_base).expect("create the HKCU test ODBC.INI root");

        let key = if create_driver {
            Some(
                create_key(&format!(r"{}\{}", base, DRIVER_NAME))
                    .expect("create the HKCU test driver key"),
            )
        } else {
            create_key(&base).expect("create the HKCU test base");
            None
        };
        let dir = tempfile::tempdir().expect("tempdir");

        Self {
            _env: env,
            _lock: lock,
            base,
            ini_base,
            key,
            grpc: None,
            launch: None,
            trust_roots: None,
            dir,
        }
    }

    /// Create and return a second driver key `name` under the fixture base.
    pub fn add_driver_key(&self, name: &str) -> DriverKey {
        let key = create_key(&format!(r"{}\{}", self.base, name)).unwrap_or_else(|code| {
            panic!("create the HKCU second driver key {name}: error {code}")
        });
        DriverKey { key }
    }

    /// Write a `REG_SZ` value under the driver key.
    pub fn set(&self, name: &str, value: &str) {
        let key = self.key.as_ref().expect("the fixture driver key is open");
        let data: Vec<u8> = OsStr::new(value)
            .encode_wide()
            .chain(std::iter::once(0))
            .flat_map(u16::to_le_bytes)
            .collect();
        set_value(key, name, REG_SZ, &data)
            .unwrap_or_else(|code| panic!("write registry value {name}: Windows error {code}"));
    }

    /// Write a `REG_DWORD` value under the driver key.
    pub fn set_u32(&self, name: &str, value: u32) {
        let key = self.key.as_ref().expect("the fixture driver key is open");
        set_value(key, name, REG_DWORD, &value.to_le_bytes())
            .unwrap_or_else(|code| panic!("write registry value {name}: Windows error {code}"));
    }

    /// Write a former dotted property key by its registry value name.
    pub fn set_property(&self, property: &str, value: &str) {
        let name = registry_value_name(property)
            .unwrap_or_else(|| panic!("unknown former property key {property}"));
        self.set(name, value);
    }

    /// Read a `REG_SZ` value under the driver key, or `None` when absent.
    pub fn get(&self, name: &str) -> Option<String> {
        let key = self.key.as_ref().expect("the fixture driver key is open");
        let name = wide(name);
        let mut kind = 0u32;
        let mut bytes = 0u32;
        // SAFETY: `name` is NUL-terminated and both size out-parameters are
        // writable. A null data pointer asks only for the size.
        let status = unsafe {
            RegQueryValueExW(
                key.0,
                name.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                std::ptr::null_mut(),
                &mut bytes,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let mut data = vec![0u8; bytes as usize];
        // SAFETY: `data` has `bytes` writable bytes and the name is unchanged.
        let status = unsafe {
            RegQueryValueExW(
                key.0,
                name.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                data.as_mut_ptr(),
                &mut bytes,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        data.truncate(bytes as usize);
        if kind != REG_SZ {
            return None;
        }
        let units: Vec<u16> = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .collect();
        let text = String::from_utf16_lossy(&units);
        Some(text.trim_end_matches('\0').to_owned())
    }

    /// A directory the test may use for setup schemas and material files.
    pub fn dir(&self) -> &Path {
        self.dir.path()
    }

    /// The server certificate (PEM) the fixture's in-process forwarder
    /// presents, when this fixture started one. A launch-mode fixture has no
    /// material file: the host mints the certificate and pins it.
    ///
    /// An in-process driver trusts it through the SDK's test seam; a separate
    /// DLL gets it through [`DllTrustRootsGuard`].
    pub fn server_certificate(&self) -> Option<&Path> {
        self.grpc.as_ref().map(GrpcForwarder::ca_path)
    }

    /// The file the launched mock appends its bound port to.
    pub fn bind_port_file(&self) -> &Path {
        &self
            .launch
            .as_ref()
            .expect("the fixture is in launch mode")
            .bind_port_file
    }

    /// Write the launch and idle timeouts, in milliseconds.
    pub fn set_timeouts(&self, launch_ms: u32, idle_ms: u32) {
        self.set("SidecarLaunchTimeoutMs", &launch_ms.to_string());
        self.set("SidecarIdleTimeoutMs", &idle_ms.to_string());
    }

    /// Replace `SidecarLaunchArgs`.
    pub fn set_launch_args(&self, args: &str) {
        self.set("SidecarLaunchArgs", args);
    }

    /// The bounded stderr tail captured from every child this fixture's
    /// forwarder spawned, or `None` when it started no forwarder.
    pub fn stderr_tail(&self) -> Option<String> {
        self.grpc.as_ref().map(GrpcForwarder::stderr_tail)
    }

    /// The registry path relative to `HKCU`.
    pub fn base(&self) -> &str {
        &self.base
    }
}

impl Default for DriverConfigFixture {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for DriverConfigFixture {
    fn drop(&mut self) {
        self.key.take();
        delete_tree(&self.base);
        delete_tree(&self.ini_base);
        LOCK_DEPTH.with(|depth| depth.set(depth.get().saturating_sub(1)));
    }
}
