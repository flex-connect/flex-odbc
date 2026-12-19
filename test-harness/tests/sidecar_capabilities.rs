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
}
