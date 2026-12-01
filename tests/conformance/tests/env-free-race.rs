//! `SQLFreeHandle(ENV)` racing `SQLAllocHandle(DBC)`.
//!
//! A successfully allocated connection implies a live environment and a live
//! sidecar. The test fails if a connection can be allocated after `free_env`
//! has already stopped the sidecar.

use flex_odbc_test_harness::*;

const ROUNDS: usize = 10;
const ALLOCATORS: usize = 3;
const ALLOCATIONS_PER_THREAD: usize = 200;

#[test]
fn environment_teardown_races_connection_allocation() {
    let _config = SidecarConfig::new(&mock_sidecar_path());

    for round in 0..ROUNDS {
        run_round(round);
    }
}

fn run_round(round: usize) {
    let env = alloc_env();
    let address = env as usize;

    std::thread::scope(|scope| {
        for _ in 0..ALLOCATORS {
            scope.spawn(move || {
                let env = address as SQLHENV;
                for _ in 0..ALLOCATIONS_PER_THREAD {
                    let (return_code, dbc) = try_alloc_dbc(env);
                    if return_code != SQL_SUCCESS {
                        assert!(
                            return_code == SQL_INVALID_HANDLE || return_code == SQL_ERROR,
                            "round {round}: unexpected SQLAllocHandle(DBC) return code {return_code}"
                        );
                        // Teardown either reserved the environment or removed it.
                        return;
                    }
                    assert!(!dbc.is_null(), "round {round}: success without a handle");

                    // The connection exists, so teardown cannot have reserved
                    // the environment; the sidecar must still accept operations.
                    let mut input = b"DSN=mock;\0".to_vec();
                    let mut output = [0u8; 64];
                    let (connected, _) = driver_connect(dbc, &mut input, &mut output);
                    let failure = if connected == SQL_SUCCESS {
                        String::new()
                    } else {
                        diagnostics(SQL_HANDLE_DBC, dbc)
                    };
                    // Release the connection before failing so the environment
                    // can still be torn down and the panic can propagate.
                    expect_success(
                        free_handle(SQL_HANDLE_DBC, dbc),
                        "free connection allocated during teardown",
                    );
                    assert_eq!(
                        connected, SQL_SUCCESS,
                        "round {round}: connect failed through a live connection: {failure}"
                    );
                }
            });
        }

        scope.spawn(move || {
            let env = address as SQLHENV;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while std::time::Instant::now() < deadline {
                match free_handle(SQL_HANDLE_ENV, env) {
                    SQL_SUCCESS => return,
                    // Connections are still live; retry once they drain.
                    SQL_ERROR => std::thread::yield_now(),
                    other => panic!("round {round}: SQLFreeHandle(ENV) returned {other}"),
                }
            }
            panic!("round {round}: the environment could not be freed");
        });
    });
}
