//! Conformance test combining the SDK host with this sample sidecar.

use flex_odbc_test_harness::*;

#[test]
fn conformance_rust_sample() {
    let sample = std::path::PathBuf::from(env!("CARGO_BIN_EXE_rust-sidecar"));
    let config = SidecarConfig::new(&sample);

    // The demo sample has no report/pid files, so only the lifecycle is
    // asserted.
    run_ok_path(
        &LibraryDriver,
        &config,
        Expectations {
            report: false,
            pidfile: false,
        },
    );

    // The demo backend rejects connection strings containing FAIL with 28000.
    let env = alloc_env();
    let dbc = alloc_dbc(env);

    let mut input = b"DSN=FAIL;\0".to_vec();
    let mut out = [0u8; 128];
    let (return_code, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "sample failure");

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC after failure");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV after failure");
}
