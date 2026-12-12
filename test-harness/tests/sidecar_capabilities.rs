//! SDK conformance: the host records the sidecar's advertised capabilities.
//!
//! `HelloResponse.supports_normalized_sql` and `HelloResponse.unimplemented_functions`
//! are additive version-1 fields (ADR 0017 §1/§5, ADR 0015 §4/§8). A capability
//! is reported from the handshake reply, defaults to absent, and changes no
//! forwarded SQL. The mock's control variables drive both fields; this file
//! pins the default, the advertised, and the cleared values on a fresh ENV each
//! time. One test per binary: the mock controls are process-global.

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

    // Absent capabilities decode to false and an empty list.
    assert_eq!(read_capabilities(), (false, Vec::new()));

    // Both controls reach the handshake reply and are recorded.
    config.set_supports_normalized_sql(true);
    config.set_unimplemented_functions(&["SQLColumns", "SQLGetData"]);
    assert_eq!(
        read_capabilities(),
        (true, vec!["SQLColumns".to_owned(), "SQLGetData".to_owned()])
    );

    // Clearing both controls returns the environment to the default report.
    config.set_supports_normalized_sql(false);
    config.set_unimplemented_functions(&[]);
    assert_eq!(read_capabilities(), (false, Vec::new()));
}
