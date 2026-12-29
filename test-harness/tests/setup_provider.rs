// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::expect_used, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: the out-of-process setup provider contract.
//!
//! Every test drives the stub provider binary through `SetupProvider`, so the
//! actual spawn, deadline, bounded read, and response validation run.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use flex_odbc::config::DriverConfig;
use flex_odbc::error::PlatformError;
use flex_odbc::setup_engine::provider::{
    DEFAULT_PROVIDER_TIMEOUT, EnumerationResult, MAX_PROVIDER_RESPONSE_BYTES, ProviderError,
    SETUP_CONTRACT, SetupAction, SetupEnumerateAction, SetupMode, SetupProvider, SetupRequest,
};
use flex_odbc::transport::TransportEndpoint;
use flex_odbc_test_harness::process_exited;

const STUB: &str = env!("CARGO_BIN_EXE_flex-odbc-stub-provider");

fn quoted_stub() -> String {
    // The path may contain spaces, so it must be quoted in the command line.
    format!("\"{STUB}\"")
}

fn provider(mode: &str) -> SetupProvider {
    SetupProvider::from_command(&format!("{} --mode {mode}", quoted_stub()))
        .expect("the stub provider command")
}

fn request() -> SetupRequest {
    SetupRequest::new(
        SetupMode::Configure,
        "flex-odbc",
        serde_json::json!({"version": 1}),
    )
}

fn config_with(provider: Option<&str>) -> DriverConfig {
    DriverConfig {
        protocol_type: "protobuf".to_owned(),
        transport_endpoint: Some(
            TransportEndpoint::parse("https://127.0.0.1:443").expect("valid endpoint"),
        ),
        grpc_auth: Default::default(),
        setup_schema: None,
        setup_provider: provider.map(str::to_owned),
        setup_provider_sha256: None,
        transport_idle_timeout: None,
        transport_max_call: flex_odbc::config::DEFAULT_TRANSPORT_MAX_CALL,
        info_overrides: Vec::new(),
        sidecar_launch_executable: None,
        sidecar_launch_args: None,
        sidecar_launch_timeout: None,
        sidecar_idle_timeout: None,
        sidecar_launch_sha256: None,
        sql_dialect: flex_odbc::odbc::sql_normalize::SqlDialect::Tsql,
        driver_key: String::new(),
        trace_file: None,
        trace_max_bytes: 10 * 1024 * 1024,
    }
}

#[test]
fn command_and_default_timeout() {
    let provider = SetupProvider::from_command(&quoted_stub()).expect("the stub provider");
    assert_eq!(provider.command().program, PathBuf::from(STUB));
    assert_eq!(provider.timeout(), DEFAULT_PROVIDER_TIMEOUT);

    let mut request = request();
    request.contract = "flex-odbc-setup/2".to_owned();
    match provider.invoke(&request) {
        Err(ProviderError::RequestContract { found, expected }) => {
            assert_eq!(found, "flex-odbc-setup/2");
            assert_eq!(expected, SETUP_CONTRACT);
        }
        Err(other) => panic!("expected RequestContract, got {other:?}"),
        Ok(_) => panic!("a wrong request contract must not spawn the provider"),
    }
}

#[test]
fn from_command_requires_an_absolute_program() {
    for raw in [
        r"relative\provider.exe",
        "provider.exe",
        "C:provider.exe",
        r"C:relative\provider.exe",
    ] {
        assert!(
            matches!(
                SetupProvider::from_command(raw),
                Err(ProviderError::Command(
                    PlatformError::ProgramNotAbsolute { .. }
                ))
            ),
            "{raw}"
        );
    }

    let missing = std::env::temp_dir().join("flex-odbc-no-such-setup-provider.exe");
    assert!(!missing.exists());
    assert!(matches!(
        SetupProvider::from_command(&format!("\"{}\"", missing.display())),
        Err(ProviderError::Command(
            PlatformError::ProgramNotFound { .. }
        ))
    ));
}

#[test]
fn from_config_maps_only_a_present_command() {
    assert!(
        SetupProvider::from_config(&config_with(None))
            .expect("no provider")
            .is_none()
    );
    assert!(
        SetupProvider::from_config(&config_with(Some("   ")))
            .expect("blank provider")
            .is_none()
    );

    let provider = SetupProvider::from_config(&config_with(Some(&quoted_stub())))
        .expect("configured provider")
        .expect("some provider");
    assert_eq!(provider.command().program, PathBuf::from(STUB));
}

#[test]
fn ok_round_trip_returns_dsn_and_values() {
    let mut request = request();
    request.dsn = Some("My DSN".to_owned());
    request
        .values
        .insert("Server".to_owned(), "localhost".to_owned());

    let response = provider("ok").invoke(&request).expect("invoke");
    assert_eq!(response.contract, SETUP_CONTRACT);
    assert_eq!(response.action, SetupAction::Ok);
    assert_eq!(response.dsn.as_deref(), Some("My DSN"));
    assert_eq!(
        response.values.get("Server").map(String::as_str),
        Some("localhost")
    );
    assert!(response.diagnostics.is_empty());
}

#[test]
fn cancel_returns_the_cancel_action() {
    let response = provider("cancel").invoke(&request()).expect("invoke");
    assert_eq!(response.action, SetupAction::Cancel);
}

#[test]
fn malformed_shapes_are_classified() {
    assert!(matches!(
        provider("malformed").invoke(&request()),
        Err(ProviderError::Malformed(_))
    ));
    assert!(matches!(
        provider("empty").invoke(&request()),
        Err(ProviderError::Malformed(_))
    ));
    match provider("wrong-contract").invoke(&request()) {
        Err(ProviderError::Contract { found }) => assert_eq!(found, "flex-odbc-setup/2"),
        Err(other) => panic!("expected Contract, got {other:?}"),
        Ok(_) => panic!("a wrong response contract must be rejected"),
    }
    assert!(matches!(
        provider("unknown-action").invoke(&request()),
        Err(ProviderError::Malformed(_))
    ));
}

#[test]
fn a_nonzero_exit_is_reported_with_its_code() {
    match provider("exit-3").invoke(&request()) {
        Err(ProviderError::Exit { code }) => assert_eq!(code, Some(3)),
        Err(other) => panic!("expected Exit, got {other:?}"),
        Ok(_) => panic!("a nonzero exit must fail the invocation"),
    }
}

#[test]
fn an_oversize_response_is_rejected_without_buffering_it_all() {
    let started = Instant::now();
    match provider("oversize").invoke(&request()) {
        Err(ProviderError::ResponseTooLarge { limit }) => {
            assert_eq!(limit, MAX_PROVIDER_RESPONSE_BYTES);
        }
        Err(other) => panic!("expected ResponseTooLarge, got {other:?}"),
        Ok(_) => panic!("an oversize response must fail the invocation"),
    }
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_silent_provider_times_out_on_the_deadline() {
    let started = Instant::now();
    let error = provider("slow")
        .with_timeout(Duration::from_millis(200))
        .invoke(&request())
        .expect_err("the deadline must fire");
    assert!(matches!(error, ProviderError::Timeout), "got {error:?}");
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn stderr_is_not_parsed_as_the_response() {
    let response = provider("stderr").invoke(&request()).expect("invoke");
    assert_eq!(response.action, SetupAction::Ok);
    assert_eq!(response.contract, SETUP_CONTRACT);
}

fn helper_provider(mode: &str, pid_file: &Path, timeout: Duration) -> SetupProvider {
    let raw = format!(
        "{} --mode {mode} --pid-file \"{}\"",
        quoted_stub(),
        pid_file.display()
    );
    SetupProvider::from_command(&raw)
        .expect("the helper stub provider command")
        .with_timeout(timeout)
}

fn wait_for(deadline: Duration, mut done: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    loop {
        if done() {
            return true;
        }
        if started.elapsed() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn read_pids(path: &Path, deadline: Duration) -> (u32, u32) {
    let started = Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(path) {
            let pids: Vec<u32> = text
                .lines()
                .filter_map(|line| line.trim().parse::<u32>().ok())
                .collect();
            if pids.len() == 2 {
                return (pids[0], pids[1]);
            }
        }
        assert!(
            started.elapsed() < deadline,
            "the stub did not write the provider and helper pids to {}",
            path.display()
        );
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(windows)]
fn process_thread_count() -> usize {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;

    // SAFETY: a snapshot of every thread; the handle is closed below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return 0;
    }
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
    // SAFETY: no arguments to check.
    let pid = unsafe { GetCurrentProcessId() };
    let mut count = 0;
    // SAFETY: `entry` carries the size Thread32First requires.
    let mut present = unsafe { Thread32First(snapshot, &mut entry) } != 0;
    while present {
        if entry.th32OwnerProcessID == pid {
            count += 1;
        }
        // SAFETY: `snapshot` is live and `entry` was initialized above.
        present = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
    }
    // SAFETY: `snapshot` came from CreateToolhelp32Snapshot and is owned here.
    unsafe { CloseHandle(snapshot) };
    count
}

#[cfg(not(windows))]
fn process_thread_count() -> usize {
    0
}

#[test]
fn a_timeout_kills_the_inherited_stdout_helper_and_joins_the_reader() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let pid_file = directory.path().join("provider.pids");
    let baseline_threads = process_thread_count();

    let provider = helper_provider("helper-hold", &pid_file, Duration::from_secs(2));
    let (result_tx, result_rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        drop(result_tx.send(provider.invoke(&request())));
    });

    let result = result_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("invoke must return on the deadline; a leaked reader blocks it");
    let error = result.expect_err("the silent provider must time out");
    assert!(matches!(error, ProviderError::Timeout), "got {error:?}");
    worker.join().expect("the invoke thread");

    let (provider_pid, helper_pid) = read_pids(&pid_file, Duration::from_secs(5));
    assert!(
        wait_for(Duration::from_secs(5), || process_exited(provider_pid)
            && process_exited(helper_pid)),
        "the helper inherited stdout and survived the timeout: provider {provider_pid} \
         exited={}, helper {helper_pid} exited={}",
        process_exited(provider_pid),
        process_exited(helper_pid)
    );
    assert!(
        wait_for(Duration::from_secs(5), || {
            process_thread_count() <= baseline_threads
        }),
        "the provider reader thread was leaked: {} threads remain, baseline {baseline_threads}",
        process_thread_count()
    );
}

#[test]
fn an_oversize_response_kills_the_inherited_stdout_helper_and_joins_the_reader() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let pid_file = directory.path().join("provider.pids");
    let baseline_threads = process_thread_count();

    let provider = helper_provider("helper-oversize", &pid_file, Duration::from_secs(10));
    let (result_tx, result_rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        drop(result_tx.send(provider.invoke(&request())));
    });

    let result = result_rx
        .recv_timeout(Duration::from_secs(15))
        .expect("invoke must return at the response cap; a leaked reader blocks it");
    match result.expect_err("an oversize response must fail the invocation") {
        ProviderError::ResponseTooLarge { limit } => assert_eq!(limit, MAX_PROVIDER_RESPONSE_BYTES),
        other => panic!("expected ResponseTooLarge, got {other:?}"),
    }
    worker.join().expect("the invoke thread");

    let (provider_pid, helper_pid) = read_pids(&pid_file, Duration::from_secs(5));
    assert!(
        wait_for(Duration::from_secs(5), || process_exited(provider_pid)
            && process_exited(helper_pid)),
        "the helper inherited stdout and survived the oversize failure: provider \
         {provider_pid} exited={}, helper {helper_pid} exited={}",
        process_exited(provider_pid),
        process_exited(helper_pid)
    );
    assert!(
        wait_for(Duration::from_secs(5), || {
            process_thread_count() <= baseline_threads
        }),
        "the provider reader thread was leaked: {} threads remain, baseline {baseline_threads}",
        process_thread_count()
    );
}

#[test]
fn enumerate_action_parses_with_its_scope() {
    let response = provider("enumerate-databases")
        .invoke(&request())
        .expect("invoke");

    assert_eq!(response.contract, SETUP_CONTRACT);
    assert_eq!(response.action, SetupAction::Enumerate);
    assert_eq!(
        response.enumeration,
        Some(SetupEnumerateAction {
            scope: "databases".to_owned()
        })
    );
    assert!(response.diagnostics.is_empty());
}

#[test]
fn an_ok_response_has_no_enumeration() {
    let response = provider("ok").invoke(&request()).expect("invoke");

    assert_eq!(response.action, SetupAction::Ok);
    assert_eq!(response.enumeration, None);
}

#[test]
fn a_request_without_enumeration_serializes_a_null_field() {
    let json = serde_json::to_value(request()).expect("serialize the request");

    assert_eq!(json["enumeration"], serde_json::Value::Null);
}

#[test]
fn enumerate_re_invocation_echoes_the_received_result() {
    let mut request = request();
    request.enumeration = Some(EnumerationResult {
        supported: true,
        scope: "databases".to_owned(),
        names: vec!["Sales".to_owned(), "Warehouse".to_owned()],
        truncated: false,
        diagnostics: Vec::new(),
    });

    let response = provider("enumerate-databases")
        .invoke(&request)
        .expect("invoke");

    assert_eq!(response.action, SetupAction::Ok);
    assert_eq!(response.diagnostics.len(), 1);
    let echoed: serde_json::Value =
        serde_json::from_str(&response.diagnostics[0].message).expect("the echo diagnosis");
    assert_eq!(echoed["supported"], true);
    assert_eq!(echoed["scope"], "databases");
    assert_eq!(echoed["names"], serde_json::json!(["Sales", "Warehouse"]));
    assert_eq!(echoed["truncated"], false);
}
