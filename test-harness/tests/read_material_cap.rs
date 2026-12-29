//! Red behavioral fixture for the read-material size cap spec
//! (`docs/test-specs/phase-0/refactor-m9-read-material-cap.md`).
//!
//! These drive `DriverConfig::grpc_client_plan` directly and fail on the
//! current tree: token, cert, and key files strictly over their caps are read
//! whole instead of returning `ConfigError::UnreadableMaterial`. They pass
//! once `read_material` checks `std::fs::metadata(path)?.len()` against the
//! per-material cap before reading.

#![allow(clippy::expect_used)]
#![allow(clippy::panic)]

use std::path::{Path, PathBuf};

use flex_odbc::config::{DEFAULT_TRANSPORT_MAX_CALL, DriverConfig, GrpcAuthKeys};
use flex_odbc::error::ConfigError;
use flex_odbc::odbc::sql_normalize::SqlDialect;
use flex_odbc::transport::TransportEndpoint;
use flex_odbc_test_harness::grpc_conformance::Pki;

/// Token file cap (`TransportTokenFile`).
const TOKEN_FILE_CAP: usize = 64 * 1024;
/// PEM certificate and private-key file cap (`TransportTlsCert`/`Key`).
const PEM_FILE_CAP: usize = 1024 * 1024;

fn grpc_config(auth: GrpcAuthKeys) -> DriverConfig {
    DriverConfig {
        protocol_type: "protobuf".to_owned(),
        transport_endpoint: Some(
            TransportEndpoint::parse("https://example.com").expect("valid endpoint"),
        ),
        grpc_auth: auth,
        setup_schema: None,
        setup_provider: None,
        setup_provider_sha256: None,
        transport_idle_timeout: None,
        transport_max_call: DEFAULT_TRANSPORT_MAX_CALL,
        info_overrides: Vec::new(),
        sidecar_launch_executable: None,
        sidecar_launch_args: None,
        sidecar_launch_timeout: None,
        sidecar_idle_timeout: None,
        sidecar_launch_sha256: None,
        sql_dialect: SqlDialect::Tsql,
        driver_key: String::new(),
        trace_file: None,
        trace_max_bytes: 10 * 1024 * 1024,
    }
}

fn write_material(dir: &Path, name: &str, contents: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, contents).expect("write material");
    path
}

fn padded_to(prefix: &[u8], pad: u8, len: usize) -> Vec<u8> {
    assert!(prefix.len() <= len, "prefix fits within target length");
    let mut bytes = prefix.to_vec();
    bytes.resize(len, pad);
    bytes
}

fn assert_unreadable_material(error: &ConfigError, path: &Path, forbidden: Option<&str>) {
    match error {
        ConfigError::UnreadableMaterial { path: reported, .. } => {
            assert_eq!(reported, path, "the error names the material path");
        }
        other => panic!(
            "expected UnreadableMaterial for {}, got {other:?}",
            path.display()
        ),
    }
    assert_eq!(error.sql_state(), "IM001", "{error}");
    let message = error.to_string();
    assert!(
        message.contains(&path.display().to_string()),
        "the message names the path: {message}"
    );
    if let Some(forbidden) = forbidden {
        assert!(
            !message.contains(forbidden),
            "the message must not echo file contents: {message}"
        );
    }
}

/// A token file strictly over 64 KiB is rejected before reading.
#[test]
fn oversized_token_file_is_rejected() {
    let temp = tempfile::tempdir().expect("tempdir");
    let content = padded_to(b"oversized-token-sentinel", b'a', TOKEN_FILE_CAP + 1);
    let token = write_material(temp.path(), "token", &content);
    let config = grpc_config(GrpcAuthKeys {
        token_file: Some(token.clone()),
        ..GrpcAuthKeys::default()
    });

    let error = config
        .grpc_client_plan(temp.path())
        .expect_err("an over-cap token file is rejected");
    assert_unreadable_material(&error, &token, Some("oversized-token-sentinel"));
}

/// A certificate PEM strictly over 1 MiB is rejected before reading.
#[test]
fn oversized_cert_file_is_rejected() {
    let temp = tempfile::tempdir().expect("tempdir");
    let pki = Pki::generate();
    let key = write_material(temp.path(), "client.key", pki.client_key.as_bytes());
    let mut content = format!("{}\n# oversized-cert-sentinel\n", pki.client_cert).into_bytes();
    content.resize(PEM_FILE_CAP + 1, b' ');
    let cert = write_material(temp.path(), "client.pem", &content);
    let config = grpc_config(GrpcAuthKeys {
        cert: Some(cert.clone()),
        key: Some(key),
        ..GrpcAuthKeys::default()
    });

    let error = config
        .grpc_client_plan(temp.path())
        .expect_err("an over-cap certificate file is rejected");
    assert_unreadable_material(&error, &cert, Some("oversized-cert-sentinel"));
}

/// A private-key PEM strictly over 1 MiB is rejected before reading.
#[test]
fn oversized_key_file_is_rejected() {
    let temp = tempfile::tempdir().expect("tempdir");
    let pki = Pki::generate();
    let cert = write_material(temp.path(), "client.pem", pki.client_cert.as_bytes());
    let mut content = format!("{}\n# oversized-key-sentinel\n", pki.client_key).into_bytes();
    content.resize(PEM_FILE_CAP + 1, b' ');
    let key = write_material(temp.path(), "client.key", &content);
    let config = grpc_config(GrpcAuthKeys {
        cert: Some(cert),
        key: Some(key.clone()),
        ..GrpcAuthKeys::default()
    });

    let error = config
        .grpc_client_plan(temp.path())
        .expect_err("an over-cap key file is rejected");
    assert_unreadable_material(&error, &key, Some("oversized-key-sentinel"));
}

/// A token file exactly at 64 KiB is accepted (strict `>` boundary).
#[test]
fn token_file_at_cap_is_accepted() {
    let temp = tempfile::tempdir().expect("tempdir");
    let content = vec![b'a'; TOKEN_FILE_CAP];
    let token = write_material(temp.path(), "token", &content);
    let config = grpc_config(GrpcAuthKeys {
        token_file: Some(token),
        ..GrpcAuthKeys::default()
    });

    config
        .grpc_client_plan(temp.path())
        .expect("a token file at the cap is accepted");
}

/// Valid cert/key PEM files exactly at 1 MiB are accepted (strict `>`
/// boundary).
#[test]
fn pem_material_at_cap_is_accepted() {
    let temp = tempfile::tempdir().expect("tempdir");
    let pki = Pki::generate();
    let cert_bytes = padded_to(pki.client_cert.as_bytes(), b' ', PEM_FILE_CAP);
    let key_bytes = padded_to(pki.client_key.as_bytes(), b' ', PEM_FILE_CAP);
    let cert = write_material(temp.path(), "client.pem", &cert_bytes);
    let key = write_material(temp.path(), "client.key", &key_bytes);
    let config = grpc_config(GrpcAuthKeys {
        cert: Some(cert),
        key: Some(key),
        ..GrpcAuthKeys::default()
    });

    config
        .grpc_client_plan(temp.path())
        .expect("cert/key PEM files at the cap are accepted");
}

/// A metadata failure keeps mapping to `UnreadableMaterial`.
#[test]
fn missing_material_maps_to_unreadable_material() {
    let temp = tempfile::tempdir().expect("tempdir");
    let missing_token = temp.path().join("missing-token");
    let token_config = grpc_config(GrpcAuthKeys {
        token_file: Some(missing_token.clone()),
        ..GrpcAuthKeys::default()
    });
    let error = token_config
        .grpc_client_plan(temp.path())
        .expect_err("a missing token file is unreadable");
    assert_unreadable_material(&error, &missing_token, None);

    let missing_cert = temp.path().join("missing-client.pem");
    let pki = Pki::generate();
    let key = write_material(temp.path(), "client.key", pki.client_key.as_bytes());
    let cert_config = grpc_config(GrpcAuthKeys {
        cert: Some(missing_cert.clone()),
        key: Some(key),
        ..GrpcAuthKeys::default()
    });
    let error = cert_config
        .grpc_client_plan(temp.path())
        .expect_err("a missing certificate file is unreadable");
    assert_unreadable_material(&error, &missing_cert, None);
}
