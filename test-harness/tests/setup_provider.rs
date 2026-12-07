//! SDK conformance: the out-of-process setup provider contract.
//!
//! Every test drives the stub provider binary through `SetupProvider`, so the
//! actual spawn, deadline, bounded read, and response validation run.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use flex_odbc::config::{DriverConfig, TransportType};
use flex_odbc::error::PlatformError;
use flex_odbc::setup::provider::{
    DEFAULT_PROVIDER_TIMEOUT, MAX_PROVIDER_RESPONSE_BYTES, ProviderError, SETUP_CONTRACT,
    SetupAction, SetupMode, SetupProvider, SetupRequest,
};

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
        transport_type: TransportType::Pipe,
        implementation_cmd: Some(String::new()),
        protocol_type: "protobuf".to_owned(),
        ipc_mode: Some("pipe".to_owned()),
        transport_endpoint: None,
        ipc_timeout_ms: 30_000,
        setup_schema: None,
        setup_provider: provider.map(str::to_owned),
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
