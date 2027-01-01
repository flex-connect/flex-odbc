// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: the host records the sidecar's advertised capabilities.
//!
//! `HelloResponse.unimplemented_functions` is an additive version-1 field
//! (ADR 0015 §4/§8). The list is reported from the handshake reply and changes
//! no forwarded SQL. This file pins the empty list on a fresh ENV and a
//! configured list. One test per binary: the mock controls are process-global.

use flex_odbc_test_harness::*;

const MOCK: &str = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");

/// Allocate an environment, read the decoded capability, then free it.
fn read_unimplemented_functions() -> Vec<String> {
    let env = alloc_env();
    let functions = {
        let environment =
            flex_odbc::odbc::handles::get_env(flex_odbc::odbc::handles::EnvId::from(env as usize))
                .expect("environment");
        environment.unimplemented_functions()
    };
    assert_eq!(
        free_handle(SQL_HANDLE_ENV, env),
        SQL_SUCCESS,
        "SQLFreeHandle(ENV)"
    );
    functions
}

/// Allocate an environment, read the decoded `supports_raw_sql` bit, then
/// free it.
fn read_supports_raw_sql() -> bool {
    let env = alloc_env();
    let supports_raw_sql = {
        let environment =
            flex_odbc::odbc::handles::get_env(flex_odbc::odbc::handles::EnvId::from(env as usize))
                .expect("environment");
        environment.capabilities().supports_raw_sql
    };
    assert_eq!(
        free_handle(SQL_HANDLE_ENV, env),
        SQL_SUCCESS,
        "SQLFreeHandle(ENV)"
    );
    supports_raw_sql
}

/// Allocate an environment, read the decoded `supports_type_info` bit, then
/// free it.
fn read_supports_type_info() -> bool {
    let env = alloc_env();
    let supports_type_info = {
        let environment =
            flex_odbc::odbc::handles::get_env(flex_odbc::odbc::handles::EnvId::from(env as usize))
                .expect("environment");
        environment.capabilities().supports_type_info
    };
    assert_eq!(
        free_handle(SQL_HANDLE_ENV, env),
        SQL_SUCCESS,
        "SQLFreeHandle(ENV)"
    );
    supports_type_info
}

#[test]
fn sidecar_capabilities() {
    let config = SidecarConfig::new(std::path::Path::new(MOCK));

    // A fresh environment reports no unimplemented functions.
    assert!(read_unimplemented_functions().is_empty());

    // The control reaches the handshake reply and is recorded.
    config.set_unimplemented_functions(&["SQLColumns", "SQLGetData"]);
    assert_eq!(
        read_unimplemented_functions(),
        vec!["SQLColumns".to_owned(), "SQLGetData".to_owned()]
    );

    // Clearing the list returns it to the empty report.
    config.set_unimplemented_functions(&[]);
    assert!(read_unimplemented_functions().is_empty());

    // `supports_raw_sql` is false by default (proto3 omits field 17), true in
    // the `raw-sql` mode, and false again after clearing the mode.
    assert!(!read_supports_raw_sql());
    config.set_mode("raw-sql");
    assert!(read_supports_raw_sql());
    config.clear_mode();
    assert!(!read_supports_raw_sql());

    // `supports_type_info` is advertised by default (ADR 0026 decision 1) and withheld by
    // `MOCK_SIDECAR_TYPE_INFO=0`.
    assert!(read_supports_type_info());
    config.set_env("MOCK_SIDECAR_TYPE_INFO", "0");
    assert!(!read_supports_type_info());
    config.set_env("MOCK_SIDECAR_TYPE_INFO", "1");
    assert!(read_supports_type_info());
}
