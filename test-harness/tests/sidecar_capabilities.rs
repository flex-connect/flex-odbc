//! SDK conformance: the host records the sidecar's advertised capabilities.
//!
//! `HelloResponse.supports_normalized_sql` and `HelloResponse.unimplemented_functions`
//! are additive version-1 fields (ADR 0017 §1/§5, ADR 0015 §4/§8). A capability
//! is reported from the handshake reply and changes no forwarded SQL. The mock
//! advertises normalized SQL by default, with a control variable for the
//! advertised and explicit-false values; this file pins those and the empty
//! function list on a fresh ENV each time. One test per binary: the mock
//! controls are process-global.

use flex_odbc_test_harness::*;

const MOCK: &str = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");

/// Allocate an environment, read the two decoded capabilities, then free it.
fn read_capabilities() -> (bool, Vec<String>) {
    let env = alloc_env();
    let capabilities = {
        let environment = flex_odbc::odbc::handles::get_env(env as usize).expect("environment");
        (
            environment.supports_normalized_sql(),
            environment.unimplemented_functions(),
        )
    };
    assert_eq!(
        free_handle(SQL_HANDLE_ENV, env),
        SQL_SUCCESS,
        "SQLFreeHandle(ENV)"
    );
    capabilities
}

#[test]
fn sidecar_capabilities() {
    let config = SidecarConfig::new(std::path::Path::new(MOCK));

    // The mock advertises normalized SQL by default; the wire-default (absent)
    // branch is covered by the in-process `SqlDialect::Absent` stub.
    assert_eq!(read_capabilities(), (true, Vec::new()));

    // Both controls reach the handshake reply and are recorded.
    config.set_supports_normalized_sql(true);
    config.set_unimplemented_functions(&["SQLColumns", "SQLGetData"]);
    assert_eq!(
        read_capabilities(),
        (true, vec!["SQLColumns".to_owned(), "SQLGetData".to_owned()])
    );

    // An explicit false advertises false; clearing the unimplemented list
    // returns it to the empty report.
    config.set_supports_normalized_sql(false);
    config.set_unimplemented_functions(&[]);
    assert_eq!(read_capabilities(), (false, Vec::new()));
}
