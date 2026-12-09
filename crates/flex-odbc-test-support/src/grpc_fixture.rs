//! The gRPC fixture for the ABI and SDK tiers.
//!
//! Two shapes share the same minted PKI and command-line handling:
//!
//! - [`GrpcForwarder`] is the harness/ABI fixture. It listens on a loopback
//!   TCP port, and for every accepted connection spawns one sidecar child with
//!   the gRPC flags appended, learns the child's port from its
//!   `grpc listening on` stderr line, and proxies bytes so TLS stays
//!   end-to-end. The driver key points at the forwarder.
//! - [`GrpcCommandServer`] is the cross-implementation fixture. It starts the
//!   command once and returns the child's own endpoint, so a JVM or .NET
//!   startup cost is paid once per wave rather than once per connection.
//!
//! Nothing is checked in: every certificate, key, and token is minted under a
//! temporary directory.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Bound on a child's startup, generous enough for a JVM or .NET runtime.
const LISTEN_WAIT: Duration = Duration::from_secs(60);

/// How often the forwarder polls its nonblocking listener.
const ACCEPT_POLL: Duration = Duration::from_millis(5);

static NEXT_TOKEN: AtomicU64 = AtomicU64::new(0);

/// Freshly minted material for one fixture.
struct Material {
    cert_pem: String,
    key_pem: String,
    token: String,
}

impl Material {
    fn generate() -> Self {
        let rcgen::CertifiedKey { cert, signing_key } = rcgen::generate_simple_self_signed(vec![
            "localhost".to_owned(),
            "127.0.0.1".to_owned(),
        ])
        .expect("mint the test certificate");
        let unique = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        Self {
            cert_pem: cert.pem(),
            key_pem: signing_key.serialize_pem(),
            token: format!("grpc-fixture-{}-{unique}", std::process::id()),
        }
    }
}

/// The three files a fixture writes into its temporary directory.
struct Paths {
    cert: PathBuf,
    key: PathBuf,
    token: PathBuf,
}

fn write_material(dir: &Path, material: &Material) -> Result<Paths, String> {
    let cert = dir.join("server.pem");
    let key = dir.join("server-key.pem");
    let token = dir.join("token");
    std::fs::write(&cert, material.cert_pem.as_bytes())
        .map_err(|error| format!("write {}: {error}", cert.display()))?;
    std::fs::write(&key, material.key_pem.as_bytes())
        .map_err(|error| format!("write {}: {error}", key.display()))?;
    std::fs::write(&token, format!("{}\n", material.token).as_bytes())
        .map_err(|error| format!("write {}: {error}", token.display()))?;
    Ok(Paths { cert, key, token })
}

/// Split a Windows command line with the C runtime's rules.
pub fn split_command_line(raw: &str) -> Result<Vec<String>, String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::UI::Shell::CommandLineToArgvW;

    let wide: Vec<u16> = OsStr::new(raw)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut argc: i32 = 0;
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 string.
    let argv = unsafe { CommandLineToArgvW(wide.as_ptr(), &mut argc) };
    if argv.is_null() {
        return Err(format!("could not split the command line {raw:?}"));
    }

    let mut tokens = Vec::with_capacity(argc.max(0) as usize);
    for index in 0..argc.max(0) as usize {
        // SAFETY: `argv` has `argc` valid entries.
        let ptr = unsafe { *argv.add(index) };
        if ptr.is_null() {
            continue;
        }
        let mut len = 0usize;
        // SAFETY: entries are NUL-terminated UTF-16 strings owned by argv.
        while unsafe { *ptr.add(len) } != 0 {
            len += 1;
        }
        // SAFETY: `len` is the length up to the NUL.
        let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
        tokens.push(String::from_utf16_lossy(slice));
    }

    // SAFETY: `argv` came from CommandLineToArgvW and is LocalFree'd once.
    unsafe {
        LocalFree(argv as *mut _);
    }

    if tokens.is_empty() {
        return Err(format!("the command line {raw:?} was empty"));
    }
    Ok(tokens)
}

/// The flags every gRPC fixture appends to a bare sidecar command.
fn grpc_flags(paths: &Paths, bind: &str) -> Vec<String> {
    vec![
        "--tls-cert".to_owned(),
        paths.cert.display().to_string(),
        "--tls-key".to_owned(),
        paths.key.display().to_string(),
        "--bind".to_owned(),
        bind.to_owned(),
        "--token-file".to_owned(),
        paths.token.display().to_string(),
    ]
}

fn spawn_child(command: &str, flags: &[String]) -> Result<Child, String> {
    let mut tokens = split_command_line(command)?;
    let program = tokens.remove(0);
    Command::new(program)
        .args(tokens)
        .args(flags)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("spawn {command:?}: {error}"))
}

/// Wait (bounded) for the child's `grpc listening on <addr>` line.
///
/// The stderr reader keeps draining after the line so the child never blocks
/// on a full pipe.
fn read_listening(child: &mut Child, wait: Duration, label: &str) -> Option<SocketAddr> {
    let stderr = child.stderr.take()?;
    let thread_label = label.to_owned();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("grpc-fixture-stderr".to_owned())
        .spawn(move || {
            let reader = BufReader::new(stderr);
            let mut sent = false;
            let mut seen = Vec::new();
            for line in reader.lines() {
                let Ok(line) = line else { break };
                if sent {
                    continue;
                }
                if let Some(addr) = line
                    .split_once("grpc listening on ")
                    .and_then(|(_, addr)| addr.trim().parse().ok())
                {
                    sent = true;
                    let _ = sender.send(Some(addr));
                } else {
                    seen.push(line);
                }
            }
            if !sent {
                eprintln!(
                    "grpc fixture: {thread_label} exited before its listening line; stderr:\n{}",
                    seen.join("\n")
                );
                let _ = sender.send(None);
            }
        })
        .ok()?;
    match receiver.recv_timeout(wait) {
        Ok(addr) => addr,
        Err(_) => {
            eprintln!("grpc fixture: {label} printed no listening line within {wait:?}");
            None
        }
    }
}

fn kill_pid(pid: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};

    // SAFETY: `pid` came from a live child; the handle is closed below.
    let handle = unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) };
    if !handle.is_null() {
        // SAFETY: the handle grants PROCESS_TERMINATE.
        unsafe {
            TerminateProcess(handle, 1);
            CloseHandle(handle);
        }
    }
}

fn kill_child(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn forget_pid(children: &Mutex<Vec<u32>>, pid: u32) {
    children
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .retain(|tracked| *tracked != pid);
}

fn remember_pid(children: &Mutex<Vec<u32>>, pid: u32) {
    children
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(pid);
}

/// Copies one direction until EOF or an error.
fn pump(mut from: TcpStream, mut to: TcpStream) {
    let mut buffer = [0u8; 16 * 1024];
    loop {
        match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                if to.write_all(&buffer[..count]).is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}

/// Proxy one channel until either direction ends, then reap the child.
///
/// The child is reaped *before* the client's write half is shut down, so the
/// host's pending call fails only after the process is gone. That is what makes
/// `process_exited` true when `SQLFreeHandle(ENV)` returns.
fn proxy(client: TcpStream, server: TcpStream, child: &mut Child) {
    let (Ok(client_read), Ok(client_write), Ok(server_read), Ok(server_write)) = (
        client.try_clone(),
        client.try_clone(),
        server.try_clone(),
        server.try_clone(),
    ) else {
        return;
    };
    let (done, finished) = std::sync::mpsc::channel();

    let first = done.clone();
    let client_to_server = std::thread::spawn(move || {
        pump(client_read, server_write);
        let _ = first.send(());
    });
    let server_to_client = std::thread::spawn(move || {
        pump(server_read, client_write);
        let _ = done.send(());
    });

    // Either direction ending ends the channel.
    let _ = finished.recv();
    kill_child(child);
    let _ = client.shutdown(Shutdown::Write);
    let _ = client.shutdown(Shutdown::Read);
    let _ = server.shutdown(Shutdown::Both);
    let _ = client_to_server.join();
    let _ = server_to_client.join();
    // Keep the original streams alive until both directions have finished.
    drop(client);
    drop(server);
}

/// A loopback byte proxy that spawns one gRPC sidecar child per connection.
pub struct GrpcForwarder {
    port: u16,
    ca_path: PathBuf,
    token_path: PathBuf,
    stop: Arc<AtomicBool>,
    children: Arc<Mutex<Vec<u32>>>,
    accept: Option<std::thread::JoinHandle<()>>,
}

impl GrpcForwarder {
    /// Bind the forwarder and start accepting. `command` is a bare executable
    /// or runtime + executable; the gRPC flags are appended. When
    /// `exit_on_free_env` is true the mock-only flag is appended so each child
    /// exits after `free_env`.
    pub fn start(command: &str, dir: &Path, exit_on_free_env: bool) -> Result<Self, String> {
        let material = Material::generate();
        let paths = write_material(dir, &material)?;
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|error| format!("bind the gRPC forwarder: {error}"))?;
        let port = listener
            .local_addr()
            .map_err(|error| format!("read the forwarder address: {error}"))?
            .port();
        listener
            .set_nonblocking(true)
            .map_err(|error| format!("make the forwarder listener nonblocking: {error}"))?;

        let stop = Arc::new(AtomicBool::new(false));
        let children = Arc::new(Mutex::new(Vec::new()));
        let command = command.to_owned();
        let accept_stop = Arc::clone(&stop);
        let accept_children = Arc::clone(&children);
        let ca_path = paths.cert.clone();
        let cert = paths.cert;
        let key = paths.key;
        let token = paths.token.clone();
        let accept_token = token.clone();
        let accept = std::thread::Builder::new()
            .name("grpc-fixture-forwarder".to_owned())
            .spawn(move || {
                accept_loop(
                    listener,
                    command,
                    cert,
                    key,
                    accept_token,
                    exit_on_free_env,
                    accept_stop,
                    accept_children,
                );
            })
            .map_err(|error| format!("spawn the forwarder thread: {error}"))?;

        Ok(Self {
            port,
            ca_path,
            token_path: token,
            stop,
            children,
            accept: Some(accept),
        })
    }

    /// The port the driver's `TransportEndpoint` names.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The server certificate the host trusts.
    pub fn ca_path(&self) -> &Path {
        &self.ca_path
    }

    /// The bearer token file the host presents.
    pub fn token_path(&self) -> &Path {
        &self.token_path
    }
}

impl Drop for GrpcForwarder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Kill every child so its socket closes and the handlers unblock.
        let pids: Vec<u32> = self
            .children
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        for pid in pids {
            kill_pid(pid);
        }
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn accept_loop(
    listener: TcpListener,
    command: String,
    cert: PathBuf,
    key: PathBuf,
    token: PathBuf,
    exit_on_free_env: bool,
    stop: Arc<AtomicBool>,
    children: Arc<Mutex<Vec<u32>>>,
) {
    let mut handlers = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((client, _)) => {
                let command = command.clone();
                let cert = cert.clone();
                let key = key.clone();
                let token = token.clone();
                let stop = Arc::clone(&stop);
                let children = Arc::clone(&children);
                handlers.push(std::thread::spawn(move || {
                    handle_connection(
                        client,
                        &command,
                        &cert,
                        &key,
                        &token,
                        exit_on_free_env,
                        &stop,
                        &children,
                    );
                }));
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(ACCEPT_POLL);
            }
            Err(_) => break,
        }
    }
    for handler in handlers {
        let _ = handler.join();
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_connection(
    client: TcpStream,
    command: &str,
    cert: &Path,
    key: &Path,
    token: &Path,
    exit_on_free_env: bool,
    stop: &AtomicBool,
    children: &Mutex<Vec<u32>>,
) {
    // The listener is nonblocking; the accepted socket must not inherit that
    // state or the byte pumps would end on the first `WouldBlock`.
    if let Err(error) = client.set_nonblocking(false) {
        eprintln!("grpc fixture: could not make the accepted socket blocking: {error}");
        return;
    }
    let paths = Paths {
        cert: cert.to_path_buf(),
        key: key.to_path_buf(),
        token: token.to_path_buf(),
    };
    let mut flags = grpc_flags(&paths, "127.0.0.1:0");
    // The forwarder routes one connection to one child; only a mock child is
    // told to exit after `free_env` so the harness pid assertions observe it.
    // The start-once command server omits this flag to survive later
    // environments, and real samples reject it.
    if exit_on_free_env {
        flags.push("--exit-on-free-env".to_owned());
    }
    let mut child = match spawn_child(command, &flags) {
        Ok(child) => child,
        Err(error) => {
            eprintln!("grpc fixture: {error}");
            return;
        }
    };
    let pid = child.id();
    remember_pid(children, pid);

    let addr = match read_listening(&mut child, LISTEN_WAIT, command) {
        Some(addr) => addr,
        None => {
            kill_child(&mut child);
            forget_pid(children, pid);
            return;
        }
    };
    if stop.load(Ordering::SeqCst) {
        kill_child(&mut child);
        forget_pid(children, pid);
        return;
    }
    let server = match TcpStream::connect(addr) {
        Ok(server) => server,
        Err(error) => {
            eprintln!("grpc fixture: connect to child {addr} failed: {error}");
            kill_child(&mut child);
            forget_pid(children, pid);
            return;
        }
    };

    proxy(client, server, &mut child);
    forget_pid(children, pid);
}

/// A command started once as a gRPC server, for the cross-implementation tier.
///
/// One process serves every connection, so a JVM or .NET startup cannot race
/// the host's connect timeout.
pub struct GrpcCommandServer {
    // Declared first so the child is reaped before its material disappears.
    child: Option<Child>,
    _dir: tempfile::TempDir,
    addr: SocketAddr,
    ca_path: PathBuf,
    token_path: PathBuf,
}

impl GrpcCommandServer {
    /// Mint material, start `command` with the gRPC flags, and wait for its
    /// listening line.
    pub fn start(command: &str) -> Result<Self, String> {
        let dir = tempfile::tempdir().map_err(|error| format!("tempdir: {error}"))?;
        let material = Material::generate();
        let paths = write_material(dir.path(), &material)?;
        let flags = grpc_flags(&paths, "127.0.0.1:0");
        let mut child = spawn_child(command, &flags)?;
        let addr = match read_listening(&mut child, LISTEN_WAIT, command) {
            Some(addr) => addr,
            None => {
                kill_child(&mut child);
                return Err(format!("{command} did not print a grpc listening line"));
            }
        };
        Ok(Self {
            child: Some(child),
            _dir: dir,
            addr,
            ca_path: paths.cert,
            token_path: paths.token,
        })
    }

    /// The `https://127.0.0.1:<port>` endpoint the driver connects to.
    pub fn endpoint(&self) -> String {
        format!("https://127.0.0.1:{}", self.addr.port())
    }

    /// The server certificate the host trusts.
    pub fn ca_path(&self) -> &Path {
        &self.ca_path
    }

    /// The bearer token file the host presents.
    pub fn token_path(&self) -> &Path {
        &self.token_path
    }
}

impl Drop for GrpcCommandServer {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            kill_child(&mut child);
        }
    }
}
