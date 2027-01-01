//! Driver Manager diagnostics and disconnect/cleanup coverage.
//!
//! Runs on the connection opened by the lifecycle run, after the query
//! coverage: a statement error is triggered, its diagnostic records are walked
//! through `SQLGetDiagRec`/`SQLGetDiagField` in ANSI and wide form, and the
//! disconnect/cleanup sequence is checked. The direct-ABI host rules are the
//! reference; a Driver Manager behavior that differs is a DM-only gap, noted
//! and recorded in `docs/tracking/items/`.

use flex_odbc::odbc::{
    SQL_ERROR, SQL_HANDLE_DBC, SQL_HANDLE_ENV, SQL_HANDLE_STMT, SQL_INVALID_HANDLE, SQL_NO_DATA,
    SQL_NULL_HANDLE, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQLHANDLE, SQLHSTMT, SQLRETURN,
    SQLSMALLINT, SQLUSMALLINT,
};
use flex_odbc::platform::decode_ansi;

use super::query::Failure;
use super::windows::{
    Cleanup, DiagnosticRecord, DriverManager, WideDiagnosticRecord, nul_terminated,
    nul_terminated_units, passed,
};
use crate::query_baselines::QueryCase;

/// Full ANSI message buffer for the record walk.
const MESSAGE_BUFFER_LENGTH: SQLSMALLINT = 1024;
/// Full wide message buffer in `SQLWCHAR` units for the record walk.
const WIDE_MESSAGE_UNITS: SQLSMALLINT = 1024;
/// SQLSTATE buffer: five characters plus the NUL terminator.
const SQLSTATE_BUFFER_LENGTH: SQLSMALLINT = 6;
/// Wide `SQL_DIAG_SQLSTATE` buffer in bytes (six UTF-16 units).
const WIDE_SQLSTATE_BUFFER_BYTES: SQLSMALLINT = 12;
/// Full wide `SQL_DIAG_MESSAGE_TEXT` buffer in bytes.
const WIDE_MESSAGE_BUFFER_BYTES: SQLSMALLINT = 2048;
/// ANSI `SQLGetDiagRec` truncation buffer in bytes.
const ANSI_TRUNCATION_BUFFER_BYTES: SQLSMALLINT = 4;
/// Wide `SQLGetDiagFieldW` truncation buffer in bytes.
const WIDE_TRUNCATION_BUFFER_BYTES: SQLSMALLINT = 8;
/// A negative character-field buffer length.
const NEGATIVE_BUFFER_LENGTH: SQLSMALLINT = -1;

/// `SQLGetDiagField` record identifiers used by the checks.
const SQL_DIAG_NUMBER: SQLSMALLINT = 2;
const SQL_DIAG_SQLSTATE: SQLSMALLINT = 4;
const SQL_DIAG_NATIVE: SQLSMALLINT = 5;
const SQL_DIAG_MESSAGE_TEXT: SQLSMALLINT = 6;
const SQL_DIAG_DYNAMIC_FUNCTION: SQLSMALLINT = 7;
const SQL_DIAG_SUBCLASS_ORIGIN: SQLSMALLINT = 9;
const SQL_DIAG_CONNECTION_NAME: SQLSMALLINT = 10;
const SQL_DIAG_SERVER_NAME: SQLSMALLINT = 11;
const SQL_DIAG_DYNAMIC_FUNCTION_CODE: SQLSMALLINT = 12;
/// An identifier the reference does not define.
const SQL_DIAG_UNKNOWN_IDENTIFIER: SQLSMALLINT = 9999;
/// `SQLGetInfo` information type for the server name.
const SQL_DATA_SOURCE_NAME: SQLUSMALLINT = 2;

/// The trigger: the mocked backend rejects a statement containing `FAIL` with
/// `HY000`.
const MOCK_FAILURE_TRIGGER: &[u8] = b"select * from FAIL";

/// One step of the frozen disconnect/cleanup sequence and its expectation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CleanupExpectation {
    pub step: &'static str,
    pub return_code: SQLRETURN,
    pub sql_state: Option<&'static str>,
    /// The direct-ABI rule this DM result differs from, when it is a DM-only
    /// gap.
    pub direct_abi: Option<&'static str>,
}

/// The checks in the frozen cleanup order. The first disconnect and the
/// closing DBC and ENV frees stay in the lifecycle run.
pub(super) const CLEANUP_EXPECTATIONS: [CleanupExpectation; 4] = [
    CleanupExpectation {
        step: "SQLFreeHandle(ENV) with a live DBC",
        return_code: SQL_ERROR,
        sql_state: Some("HY010"),
        direct_abi: None,
    },
    CleanupExpectation {
        step: "SQLFreeHandle(DBC) while connected with no statements",
        return_code: SQL_ERROR,
        sql_state: Some("HY010"),
        direct_abi: Some("the direct-ABI host frees a connected DBC that has no live children"),
    },
    CleanupExpectation {
        step: "SQLFreeHandle(DBC) while connected",
        return_code: SQL_ERROR,
        sql_state: Some("HY010"),
        direct_abi: None,
    },
    CleanupExpectation {
        step: "second SQLDisconnect",
        return_code: SQL_ERROR,
        sql_state: Some("08003"),
        direct_abi: None,
    },
];

/// Run the diagnostics coverage on the lifecycle's connected DBC.
pub(crate) fn run_diagnostics(
    manager: &DriverManager,
    dbc: SQLHANDLE,
    cases: &[QueryCase],
) -> Result<(), Failure> {
    let stmt = Statement::allocate(manager, dbc)?;
    let handle = stmt.handle;

    let step = "SQLExecDirect(FAIL)";
    let return_code = manager.exec_direct(handle, MOCK_FAILURE_TRIGGER);
    if return_code != SQL_ERROR {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_ERROR, got {return_code}"),
        });
    }

    let (number, driver_record) = walk_records(manager, handle)?;
    println!("PASS  diagnostics (record walk)");

    check_record_fields(manager, dbc, handle, number, driver_record)?;
    println!("PASS  diagnostics (record fields)");

    check_wide(manager, dbc, handle, driver_record)?;
    println!("PASS  diagnostics (wide record and fields)");

    check_truncation(manager, handle, driver_record)?;
    println!("PASS  diagnostics (ANSI and wide truncation)");

    free_statement(stmt, "SQLFreeHandle(STMT, failed)")?;

    check_cleared_by_success(manager, dbc, cases)?;
    println!("PASS  diagnostics (cleared by success)");

    check_null_handle(manager)?;
    println!("PASS  diagnostics (SQL_NULL_HANDLE)");

    Ok(())
}

/// Run the three cleanup checks that need the DBC still connected, in order.
///
/// `cleanup` is the lifecycle teardown: when the DM unexpectedly frees a
/// handle, clear it there so the later `Drop` does not touch a freed handle.
pub(crate) fn run_cleanup(
    manager: &DriverManager,
    dbc: SQLHANDLE,
    env: SQLHANDLE,
    cleanup: &mut Cleanup<'_>,
) -> Result<(), Failure> {
    // 1. Free the ENV while the DBC is live: HY010 and the ENV stays valid.
    let expectation = &CLEANUP_EXPECTATIONS[0];
    let return_code = manager.free_handle(SQL_HANDLE_ENV, env);
    if return_code != SQL_ERROR {
        // The DM freed the ENV; the teardown must not free it again.
        cleanup.env = SQL_NULL_HANDLE;
    }
    check_cleanup(manager, expectation, SQL_HANDLE_ENV, env, return_code)?;
    check_env_header(manager, env)?;
    println!("PASS  cleanup ({})", expectation.step);

    // 2. Free the DBC while connected with no statement: HY010 and the DBC
    // stays valid.
    let expectation = &CLEANUP_EXPECTATIONS[1];
    let return_code = manager.free_handle(SQL_HANDLE_DBC, dbc);
    if return_code != SQL_ERROR {
        // The DBC may be gone; do not touch it again.
        cleanup.dbc = SQL_NULL_HANDLE;
        cleanup.connected = false;
        return Err(cleanup_failure(
            expectation,
            format!("expected SQL_ERROR, got {return_code} (the DM must not free a connected DBC)"),
        ));
    }
    check_cleanup(manager, expectation, SQL_HANDLE_DBC, dbc, return_code)?;
    println!("PASS  cleanup ({})", expectation.step);

    // 3. Free the DBC while a statement is live: HY010 and the DBC stays valid.
    let expectation = &CLEANUP_EXPECTATIONS[2];
    let stmt = Statement::allocate(manager, dbc)?;
    let return_code = manager.free_handle(SQL_HANDLE_DBC, dbc);
    if return_code != SQL_ERROR {
        // The DBC (and its statements) may be gone; do not touch either handle.
        stmt.disarm();
        cleanup.dbc = SQL_NULL_HANDLE;
        cleanup.connected = false;
        return Err(cleanup_failure(
            expectation,
            format!("expected SQL_ERROR, got {return_code} (the DM must not free a connected DBC)"),
        ));
    }
    check_cleanup(manager, expectation, SQL_HANDLE_DBC, dbc, return_code)?;

    free_statement(stmt, "SQLFreeHandle(STMT, cleanup)")?;
    println!("PASS  cleanup ({})", expectation.step);

    Ok(())
}

/// Run the second `SQLDisconnect` check after the lifecycle's first one.
pub(crate) fn run_second_disconnect(
    manager: &DriverManager,
    dbc: SQLHANDLE,
) -> Result<(), Failure> {
    let expectation = &CLEANUP_EXPECTATIONS[3];
    let return_code = manager.disconnect(dbc);
    check_cleanup(manager, expectation, SQL_HANDLE_DBC, dbc, return_code)?;
    println!("PASS  cleanup ({})", expectation.step);
    Ok(())
}

/// Walk every diagnostic record and select the driver record.
///
/// Returns the record count and the 1-based driver record index.
fn walk_records(
    manager: &DriverManager,
    handle: SQLHSTMT,
) -> Result<(usize, SQLSMALLINT), Failure> {
    let step = "SQLGetDiagField(SQL_DIAG_NUMBER)";
    let (return_code, number) =
        manager.get_diag_field_count(SQL_HANDLE_STMT, handle, 0, SQL_DIAG_NUMBER);
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    let number = usize::try_from(number)
        .ok()
        .filter(|number| *number >= 1)
        .ok_or_else(|| Failure {
            step: step.to_owned(),
            detail: format!("expected at least one record, got {number}"),
        })?;

    let step = "SQLGetDiagField(SQL_DIAG_RETURNCODE)";
    let (return_code, last) = manager.get_diag_field_return_code(SQL_HANDLE_STMT, handle, 0);
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    if last != SQL_ERROR {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_ERROR, got {last}"),
        });
    }

    let mut records = Vec::with_capacity(number);
    for index in 1..=number {
        let rec_number = SQLSMALLINT::try_from(index).unwrap_or(SQLSMALLINT::MAX);
        let step = format!("SQLGetDiagRec({rec_number})");
        let (return_code, record, _) =
            manager.get_diag_rec(SQL_HANDLE_STMT, handle, rec_number, MESSAGE_BUFFER_LENGTH);
        let Some(record) = record.filter(|_| return_code == SQL_SUCCESS) else {
            return Err(failure_from_diagnostic(
                manager,
                &step,
                SQL_HANDLE_STMT,
                handle,
                return_code,
            ));
        };
        records.push(record);
    }

    let index = driver_record_index(&records).ok_or_else(|| Failure {
        step: "SQLGetDiagRec(driver record)".to_owned(),
        detail: format!("no HY000/native 0 record with a message among {records:?}"),
    })?;
    let driver_record = SQLSMALLINT::try_from(index).unwrap_or(SQLSMALLINT::MAX);
    Ok((number, driver_record))
}

/// Header bounds and the record fields of the selected driver record.
fn check_record_fields(
    manager: &DriverManager,
    dbc: SQLHANDLE,
    handle: SQLHSTMT,
    number: usize,
    driver_record: SQLSMALLINT,
) -> Result<(), Failure> {
    let step = "SQLGetDiagRec(RecNumber 0)";
    let (return_code, _, _) =
        manager.get_diag_rec(SQL_HANDLE_STMT, handle, 0, MESSAGE_BUFFER_LENGTH);
    if return_code != SQL_ERROR {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_ERROR, got {return_code}"),
        });
    }

    let past_end = SQLSMALLINT::try_from(number + 1).unwrap_or(SQLSMALLINT::MAX);
    let step = "SQLGetDiagRec(past end)";
    let (return_code, _, _) =
        manager.get_diag_rec(SQL_HANDLE_STMT, handle, past_end, MESSAGE_BUFFER_LENGTH);
    if return_code != SQL_NO_DATA {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_NO_DATA, got {return_code}"),
        });
    }

    let step = "SQLGetDiagField(SQL_DIAG_SQLSTATE)";
    let (return_code, state, length) = manager.get_diag_field_character(
        SQL_HANDLE_STMT,
        handle,
        driver_record,
        SQL_DIAG_SQLSTATE,
        SQLSTATE_BUFFER_LENGTH,
    );
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    let state = decode_ansi(nul_terminated(&state));
    if state != "HY000" {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected HY000, got {state:?}"),
        });
    }
    if length != 5 {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected 5 SQLSTATE bytes, got {length}"),
        });
    }

    let step = "SQLGetDiagField(SQL_DIAG_NATIVE)";
    let (return_code, native) =
        manager.get_diag_field_count(SQL_HANDLE_STMT, handle, driver_record, SQL_DIAG_NATIVE);
    expect_pass(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    if native != 0 {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected native error 0, got {native}"),
        });
    }

    let step = "SQLGetDiagField(SQL_DIAG_MESSAGE_TEXT)";
    let (return_code, message, length) = manager.get_diag_field_character(
        SQL_HANDLE_STMT,
        handle,
        driver_record,
        SQL_DIAG_MESSAGE_TEXT,
        MESSAGE_BUFFER_LENGTH,
    );
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    if length <= 0 {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected a positive message length, got {length}"),
        });
    }
    if decode_ansi(nul_terminated(&message)).is_empty() {
        return Err(Failure {
            step: step.to_owned(),
            detail: "expected a non-empty message".to_owned(),
        });
    }

    let step = "SQLGetDiagField(past end)";
    let (return_code, _, _) = manager.get_diag_field_character(
        SQL_HANDLE_STMT,
        handle,
        past_end,
        SQL_DIAG_SQLSTATE,
        SQLSTATE_BUFFER_LENGTH,
    );
    if return_code != SQL_NO_DATA {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_NO_DATA, got {return_code}"),
        });
    }

    let step = "SQLGetDiagField(unknown identifier)";
    let (return_code, _) = manager.get_diag_field_count(
        SQL_HANDLE_STMT,
        handle,
        driver_record,
        SQL_DIAG_UNKNOWN_IDENTIFIER,
    );
    if return_code != SQL_ERROR {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_ERROR, got {return_code}"),
        });
    }

    let step = "SQLGetDiagField(negative BufferLength)";
    let (return_code, _, _) = manager.get_diag_field_character(
        SQL_HANDLE_STMT,
        handle,
        driver_record,
        SQL_DIAG_MESSAGE_TEXT,
        NEGATIVE_BUFFER_LENGTH,
    );
    if return_code != SQL_ERROR {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_ERROR, got {return_code}"),
        });
    }

    // HY000 is not in the reference's subclass-origin list.
    let step = "SQLGetDiagField(SQL_DIAG_SUBCLASS_ORIGIN)";
    let (return_code, origin, length) = manager.get_diag_field_character(
        SQL_HANDLE_STMT,
        handle,
        driver_record,
        SQL_DIAG_SUBCLASS_ORIGIN,
        MESSAGE_BUFFER_LENGTH,
    );
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    let origin = decode_ansi(nul_terminated(&origin));
    if origin != "ISO 9075" {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected ISO 9075 for HY000, got {origin:?}"),
        });
    }
    if length != 8 {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected 8 subclass-origin bytes, got {length}"),
        });
    }

    let step = "SQLGetDiagField(SQL_DIAG_CONNECTION_NAME)";
    let (return_code, connection_name, length) = manager.get_diag_field_character(
        SQL_HANDLE_STMT,
        handle,
        driver_record,
        SQL_DIAG_CONNECTION_NAME,
        MESSAGE_BUFFER_LENGTH,
    );
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    let connection_name = decode_ansi(nul_terminated(&connection_name));
    if connection_name.is_empty() || length <= 0 {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!(
                "expected a non-empty connection name, got {connection_name:?} ({length} bytes)"
            ),
        });
    }

    let step = "SQLGetDiagField(SQL_DIAG_SERVER_NAME)";
    let (return_code, server_name, length) = manager.get_diag_field_character(
        SQL_HANDLE_STMT,
        handle,
        driver_record,
        SQL_DIAG_SERVER_NAME,
        MESSAGE_BUFFER_LENGTH,
    );
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    let server_name = decode_ansi(nul_terminated(&server_name));
    let info_server_name = expected_server_name(manager, dbc)?;
    if server_name != info_server_name {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!(
                "expected SQL_DIAG_SERVER_NAME {info_server_name:?} to match SQLGetInfo(SQL_DATA_SOURCE_NAME), got {server_name:?}"
            ),
        });
    }
    if length != SQLSMALLINT::try_from(server_name.len()).unwrap_or(SQLSMALLINT::MAX) {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!(
                "expected {} server-name bytes, got {length}",
                server_name.len()
            ),
        });
    }

    let step = "SQLGetDiagField(SQL_DIAG_DYNAMIC_FUNCTION)";
    let (return_code, dynamic_function, length) = manager.get_diag_field_character(
        SQL_HANDLE_STMT,
        handle,
        0,
        SQL_DIAG_DYNAMIC_FUNCTION,
        MESSAGE_BUFFER_LENGTH,
    );
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    if !nul_terminated(&dynamic_function).is_empty() || length != 0 {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!(
                "expected the Unknown empty dynamic function, got {:?} ({length} bytes)",
                decode_ansi(nul_terminated(&dynamic_function))
            ),
        });
    }

    let step = "SQLGetDiagField(SQL_DIAG_DYNAMIC_FUNCTION_CODE)";
    let (return_code, code) =
        manager.get_diag_field_count(SQL_HANDLE_STMT, handle, 0, SQL_DIAG_DYNAMIC_FUNCTION_CODE);
    expect_pass(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    if code != 0 {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_DIAG_UNKNOWN_STATEMENT 0, got {code}"),
        });
    }

    Ok(())
}

/// The server name `SQLGetInfo(SQL_DATA_SOURCE_NAME)` reports for `dbc`.
fn expected_server_name(manager: &DriverManager, dbc: SQLHANDLE) -> Result<String, Failure> {
    let step = "SQLGetInfo(SQL_DATA_SOURCE_NAME)";
    let mut buffer = [0u8; 256];
    let mut length: SQLSMALLINT = 0;
    let return_code = manager.get_info(dbc, SQL_DATA_SOURCE_NAME, &mut buffer, &mut length);
    if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_SUCCESS, got {return_code}"),
        });
    }
    Ok(decode_ansi(nul_terminated(&buffer)))
}

/// The wide record and wide record fields of the driver record.
fn check_wide(
    manager: &DriverManager,
    dbc: SQLHANDLE,
    handle: SQLHSTMT,
    driver_record: SQLSMALLINT,
) -> Result<(), Failure> {
    let step = "SQLGetDiagRecW(driver record)";
    let (return_code, record) =
        manager.get_diag_rec_w(SQL_HANDLE_STMT, handle, driver_record, WIDE_MESSAGE_UNITS);
    let Some(record) = record.filter(|_| return_code == SQL_SUCCESS) else {
        return Err(failure_from_diagnostic(
            manager,
            step,
            SQL_HANDLE_STMT,
            handle,
            return_code,
        ));
    };
    check_wide_record(step, &record)?;

    let step = "SQLGetDiagFieldW(SQL_DIAG_SQLSTATE)";
    let (return_code, state, length) = manager.get_diag_field_character_w(
        SQL_HANDLE_STMT,
        handle,
        driver_record,
        SQL_DIAG_SQLSTATE,
        WIDE_SQLSTATE_BUFFER_BYTES,
    );
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    let state = String::from_utf16_lossy(nul_terminated_units(&state));
    if state != "HY000" {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected HY000, got {state:?}"),
        });
    }
    if length != 10 {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected 10 SQLSTATE bytes, got {length}"),
        });
    }

    let step = "SQLGetDiagFieldW(SQL_DIAG_MESSAGE_TEXT)";
    let (return_code, message, length) = manager.get_diag_field_character_w(
        SQL_HANDLE_STMT,
        handle,
        driver_record,
        SQL_DIAG_MESSAGE_TEXT,
        WIDE_MESSAGE_BUFFER_BYTES,
    );
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    if length <= 0 {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected a positive message length, got {length}"),
        });
    }
    if String::from_utf16_lossy(nul_terminated_units(&message)).is_empty() {
        return Err(Failure {
            step: step.to_owned(),
            detail: "expected a non-empty message".to_owned(),
        });
    }

    // HY000 is not in the reference's subclass-origin list.
    let step = "SQLGetDiagFieldW(SQL_DIAG_SUBCLASS_ORIGIN)";
    let (return_code, origin, length) = manager.get_diag_field_character_w(
        SQL_HANDLE_STMT,
        handle,
        driver_record,
        SQL_DIAG_SUBCLASS_ORIGIN,
        WIDE_MESSAGE_BUFFER_BYTES,
    );
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    let origin = String::from_utf16_lossy(nul_terminated_units(&origin));
    if origin != "ISO 9075" {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected ISO 9075 for HY000, got {origin:?}"),
        });
    }
    if length != 16 {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected 16 subclass-origin bytes, got {length}"),
        });
    }

    let step = "SQLGetDiagFieldW(SQL_DIAG_CONNECTION_NAME)";
    let (return_code, connection_name, length) = manager.get_diag_field_character_w(
        SQL_HANDLE_STMT,
        handle,
        driver_record,
        SQL_DIAG_CONNECTION_NAME,
        WIDE_MESSAGE_BUFFER_BYTES,
    );
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    let connection_name = String::from_utf16_lossy(nul_terminated_units(&connection_name));
    if connection_name.is_empty() || length <= 0 {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!(
                "expected a non-empty connection name, got {connection_name:?} ({length} bytes)"
            ),
        });
    }

    let step = "SQLGetDiagFieldW(SQL_DIAG_SERVER_NAME)";
    let (return_code, server_name, length) = manager.get_diag_field_character_w(
        SQL_HANDLE_STMT,
        handle,
        driver_record,
        SQL_DIAG_SERVER_NAME,
        WIDE_MESSAGE_BUFFER_BYTES,
    );
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    let server_name = String::from_utf16_lossy(nul_terminated_units(&server_name));
    let info_server_name = expected_server_name(manager, dbc)?;
    if server_name != info_server_name {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!(
                "expected SQL_DIAG_SERVER_NAME {info_server_name:?} to match SQLGetInfo(SQL_DATA_SOURCE_NAME), got {server_name:?}"
            ),
        });
    }
    if length != SQLSMALLINT::try_from(server_name.len() * 2).unwrap_or(SQLSMALLINT::MAX) {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!(
                "expected {} server-name bytes, got {length}",
                server_name.len() * 2
            ),
        });
    }

    let step = "SQLGetDiagFieldW(SQL_DIAG_DYNAMIC_FUNCTION)";
    let (return_code, dynamic_function, length) = manager.get_diag_field_character_w(
        SQL_HANDLE_STMT,
        handle,
        0,
        SQL_DIAG_DYNAMIC_FUNCTION,
        WIDE_MESSAGE_BUFFER_BYTES,
    );
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    if !nul_terminated_units(&dynamic_function).is_empty() || length != 0 {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!(
                "expected the Unknown empty dynamic function, got {:?} ({length} bytes)",
                String::from_utf16_lossy(nul_terminated_units(&dynamic_function))
            ),
        });
    }

    let step = "SQLGetDiagFieldW(SQL_DIAG_DYNAMIC_FUNCTION_CODE)";
    let (return_code, code) =
        manager.get_diag_field_count_w(SQL_HANDLE_STMT, handle, 0, SQL_DIAG_DYNAMIC_FUNCTION_CODE);
    expect_pass(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    if code != 0 {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_DIAG_UNKNOWN_STATEMENT 0, got {code}"),
        });
    }

    Ok(())
}

/// ANSI and wide truncation of the driver record's message.
fn check_truncation(
    manager: &DriverManager,
    handle: SQLHSTMT,
    driver_record: SQLSMALLINT,
) -> Result<(), Failure> {
    let step = "SQLGetDiagRec(ANSI truncation)";
    let (return_code, record, text_length) = manager.get_diag_rec(
        SQL_HANDLE_STMT,
        handle,
        driver_record,
        ANSI_TRUNCATION_BUFFER_BYTES,
    );
    if return_code != SQL_SUCCESS_WITH_INFO {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_SUCCESS_WITH_INFO, got {return_code}"),
        });
    }
    let Some(record) = record else {
        return Err(Failure {
            step: step.to_owned(),
            detail: "no record on a warning".to_owned(),
        });
    };
    if let Some(problem) = ansi_truncation_problem(
        usize::try_from(ANSI_TRUNCATION_BUFFER_BYTES).unwrap_or(0),
        text_length,
        record.message.as_bytes(),
    ) {
        return Err(Failure {
            step: step.to_owned(),
            detail: problem,
        });
    }

    let step = "SQLGetDiagFieldW(wide truncation)";
    let (return_code, buffer, string_length) = manager.get_diag_field_character_w(
        SQL_HANDLE_STMT,
        handle,
        driver_record,
        SQL_DIAG_MESSAGE_TEXT,
        WIDE_TRUNCATION_BUFFER_BYTES,
    );
    if return_code != SQL_SUCCESS_WITH_INFO {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_SUCCESS_WITH_INFO, got {return_code}"),
        });
    }
    let copied = nul_terminated_units(&buffer);
    if let Some(problem) = wide_truncation_problem(
        usize::try_from(WIDE_TRUNCATION_BUFFER_BYTES).unwrap_or(0),
        string_length,
        copied,
    ) {
        return Err(Failure {
            step: step.to_owned(),
            detail: problem,
        });
    }

    Ok(())
}

/// A successful execute clears the statement's diagnostic records.
fn check_cleared_by_success(
    manager: &DriverManager,
    dbc: SQLHANDLE,
    cases: &[QueryCase],
) -> Result<(), Failure> {
    let case = cases.first().ok_or_else(|| Failure {
        step: "diagnostics (cleared by success)".to_owned(),
        detail: "no query cases".to_owned(),
    })?;
    let stmt = Statement::allocate(manager, dbc)?;
    let handle = stmt.handle;

    let step = format!("SQLExecDirect({})", case.name);
    expect_success(
        manager,
        &step,
        SQL_HANDLE_STMT,
        handle,
        manager.exec_direct(handle, case.sql.as_bytes()),
    )?;

    let step = "SQLGetDiagField(SQL_DIAG_NUMBER, success)";
    let (return_code, number) =
        manager.get_diag_field_count(SQL_HANDLE_STMT, handle, 0, SQL_DIAG_NUMBER);
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    if number != 0 {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected 0 records, got {number}"),
        });
    }

    let step = "SQLGetDiagField(SQL_DIAG_RETURNCODE, success)";
    let (return_code, last) = manager.get_diag_field_return_code(SQL_HANDLE_STMT, handle, 0);
    expect_success(manager, step, SQL_HANDLE_STMT, handle, return_code)?;
    if last != SQL_SUCCESS {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_SUCCESS, got {last}"),
        });
    }

    let step = "SQLCloseCursor";
    expect_pass(
        manager,
        step,
        SQL_HANDLE_STMT,
        handle,
        manager.close_cursor(handle),
    )?;

    free_statement(stmt, "SQLFreeHandle(STMT, success)")
}

/// `SQLGetDiagRec` and `SQLGetDiagField` reject a null handle.
fn check_null_handle(manager: &DriverManager) -> Result<(), Failure> {
    let step = "SQLGetDiagRec(SQL_NULL_HANDLE)";
    let (return_code, _, _) =
        manager.get_diag_rec(SQL_HANDLE_DBC, SQL_NULL_HANDLE, 1, MESSAGE_BUFFER_LENGTH);
    if return_code != SQL_INVALID_HANDLE {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_INVALID_HANDLE, got {return_code}"),
        });
    }

    let step = "SQLGetDiagField(SQL_NULL_HANDLE)";
    let (return_code, _) =
        manager.get_diag_field_count(SQL_HANDLE_DBC, SQL_NULL_HANDLE, 0, SQL_DIAG_NUMBER);
    if return_code != SQL_INVALID_HANDLE {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_INVALID_HANDLE, got {return_code}"),
        });
    }

    Ok(())
}

/// Check the ENV header after the failed free: at least one record and the
/// recorded return code `SQL_ERROR`.
fn check_env_header(manager: &DriverManager, env: SQLHANDLE) -> Result<(), Failure> {
    let step = "SQLGetDiagField(ENV, SQL_DIAG_NUMBER)";
    let (return_code, number) =
        manager.get_diag_field_count(SQL_HANDLE_ENV, env, 0, SQL_DIAG_NUMBER);
    expect_success(manager, step, SQL_HANDLE_ENV, env, return_code)?;
    if number < 1 {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected at least one record, got {number}"),
        });
    }

    let step = "SQLGetDiagField(ENV, SQL_DIAG_RETURNCODE)";
    let (return_code, last) = manager.get_diag_field_return_code(SQL_HANDLE_ENV, env, 0);
    expect_success(manager, step, SQL_HANDLE_ENV, env, return_code)?;
    if last != SQL_ERROR {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected SQL_ERROR, got {last}"),
        });
    }

    Ok(())
}

/// Check one cleanup expectation's return code and first SQLSTATE.
fn check_cleanup(
    manager: &DriverManager,
    expectation: &CleanupExpectation,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    return_code: SQLRETURN,
) -> Result<(), Failure> {
    if return_code != expectation.return_code {
        return Err(cleanup_failure(
            expectation,
            format!(
                "expected return code {}, got {return_code}",
                expectation.return_code
            ),
        ));
    }
    let state = manager
        .diagnostics(handle_type, handle)
        .into_iter()
        .next()
        .map(|record| record.sql_state);
    match cleanup_problem(expectation, return_code, state.as_deref()) {
        None => {
            if let Some(note) = expectation.direct_abi {
                println!(
                    "NOTE {}: observed SQLSTATE {}; {note}",
                    expectation.step,
                    state.as_deref().unwrap_or("none")
                );
            }
            Ok(())
        }
        Some(problem) => Err(cleanup_failure(expectation, problem)),
    }
}

/// Print the DM-only-gap note when the expectation names one, then build the
/// failure.
fn cleanup_failure(expectation: &CleanupExpectation, detail: String) -> Failure {
    if let Some(note) = expectation.direct_abi {
        println!("NOTE {}: {detail}; {note}", expectation.step);
    }
    Failure {
        step: expectation.step.to_owned(),
        detail,
    }
}

/// Free a statement without reading diagnostics from the freed handle.
fn free_statement(stmt: Statement<'_>, step: &str) -> Result<(), Failure> {
    let return_code = stmt.free();
    if passed(return_code) {
        Ok(())
    } else {
        Err(Failure {
            step: step.to_owned(),
            detail: format!("return code {return_code}"),
        })
    }
}

fn expect_pass(
    manager: &DriverManager,
    step: &str,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    return_code: SQLRETURN,
) -> Result<(), Failure> {
    if passed(return_code) {
        Ok(())
    } else {
        Err(failure_from_diagnostic(
            manager,
            step,
            handle_type,
            handle,
            return_code,
        ))
    }
}

/// Require `SQL_SUCCESS` exactly: a full-buffer call must not warn.
fn expect_success(
    manager: &DriverManager,
    step: &str,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    return_code: SQLRETURN,
) -> Result<(), Failure> {
    if return_code == SQL_SUCCESS {
        Ok(())
    } else {
        Err(failure_from_diagnostic(
            manager,
            step,
            handle_type,
            handle,
            return_code,
        ))
    }
}

fn failure_from_diagnostic(
    manager: &DriverManager,
    step: &str,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    return_code: SQLRETURN,
) -> Failure {
    let detail = match manager.diagnostics(handle_type, handle).into_iter().next() {
        Some(record) => format!("{} {}", record.sql_state, record.message),
        None => format!("no diagnostic (return code {return_code})"),
    };
    Failure {
        step: step.to_owned(),
        detail,
    }
}

/// A statement handle freed when the scenario ends, including on failure.
struct Statement<'a> {
    manager: &'a DriverManager,
    handle: SQLHSTMT,
    live: bool,
}

impl<'a> Statement<'a> {
    fn allocate(manager: &'a DriverManager, dbc: SQLHANDLE) -> Result<Self, Failure> {
        let (return_code, handle) = manager.alloc_handle(SQL_HANDLE_STMT, dbc);
        if !passed(return_code) {
            return Err(failure_from_diagnostic(
                manager,
                "SQLAllocHandle(STMT)",
                SQL_HANDLE_DBC,
                dbc,
                return_code,
            ));
        }
        Ok(Self {
            manager,
            handle,
            live: true,
        })
    }

    /// Free the handle now; the drop becomes a no-op.
    fn free(mut self) -> SQLRETURN {
        self.live = false;
        self.manager.free_handle(SQL_HANDLE_STMT, self.handle)
    }

    /// Leave the handle alone because its parent may have been freed.
    fn disarm(mut self) {
        self.live = false;
    }
}

impl Drop for Statement<'_> {
    fn drop(&mut self) {
        if self.live {
            let _ = self.manager.free_handle(SQL_HANDLE_STMT, self.handle);
        }
    }
}

/// 1-based index of the first driver record: `HY000`, native error 0, and a
/// non-empty message.
pub(super) fn driver_record_index(records: &[DiagnosticRecord]) -> Option<usize> {
    records
        .iter()
        .position(|record| {
            record.sql_state == "HY000" && record.native_error == 0 && !record.message.is_empty()
        })
        .map(|index| index + 1)
}

/// Check a wide record's SQLSTATE, message, and `TextLengthPtr`.
fn check_wide_record(step: &str, record: &WideDiagnosticRecord) -> Result<(), Failure> {
    if record.sql_state != "HY000" {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!("expected HY000, got {:?}", record.sql_state),
        });
    }
    if record.message.is_empty() {
        return Err(Failure {
            step: step.to_owned(),
            detail: "expected a non-empty message".to_owned(),
        });
    }
    let units = record.message.encode_utf16().count();
    if usize::try_from(record.text_length).ok() != Some(units) {
        return Err(Failure {
            step: step.to_owned(),
            detail: format!(
                "expected {units} message units, got TextLengthPtr {}",
                record.text_length
            ),
        });
    }
    Ok(())
}

/// Check an ANSI `SQLGetDiagRec` truncation result: `TextLengthPtr` exceeds
/// the kept text and the buffer holds at most `buffer_length - 1` bytes. The
/// text itself is not compared because the Driver Manager may prefix or
/// reorder records.
pub(super) fn ansi_truncation_problem(
    buffer_length: usize,
    text_length: SQLSMALLINT,
    copied: &[u8],
) -> Option<String> {
    let keep = buffer_length.saturating_sub(1);
    let length = usize::try_from(text_length).ok();
    if length.is_none_or(|length| length <= keep) {
        return Some(format!(
            "expected a text length above {keep}, got {text_length}"
        ));
    }
    if copied.len() > keep {
        return Some(format!(
            "expected at most {keep} bytes before the NUL, got {copied:?}"
        ));
    }
    None
}

/// Check a wide `SQLGetDiagFieldW` truncation result: `StringLengthPtr`
/// exceeds the kept text and the buffer holds at most `(buffer_bytes - 2) / 2`
/// units. The text itself is not compared because the Driver Manager may
/// prefix or reorder records.
pub(super) fn wide_truncation_problem(
    buffer_bytes: usize,
    string_length: SQLSMALLINT,
    copied: &[u16],
) -> Option<String> {
    let keep_bytes = buffer_bytes.saturating_sub(2);
    let keep_units = keep_bytes / 2;
    let length = usize::try_from(string_length).ok();
    if length.is_none_or(|length| length <= keep_bytes) {
        return Some(format!(
            "expected a string length above {keep_bytes} bytes, got {string_length}"
        ));
    }
    if copied.len() > keep_units {
        return Some(format!(
            "expected at most {keep_units} units before the NUL, got {copied:?}"
        ));
    }
    None
}

/// Check a cleanup expectation against an observed return code and SQLSTATE.
pub(super) fn cleanup_problem(
    expectation: &CleanupExpectation,
    return_code: SQLRETURN,
    sql_state: Option<&str>,
) -> Option<String> {
    if return_code != expectation.return_code {
        return Some(format!(
            "expected return code {}, got {return_code}",
            expectation.return_code
        ));
    }
    if let Some(expected) = expectation.sql_state
        && sql_state != Some(expected)
    {
        return Some(format!("expected SQLSTATE {expected}, got {sql_state:?}"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(state: &str, native_error: i32, message: &str) -> DiagnosticRecord {
        DiagnosticRecord {
            sql_state: state.to_owned(),
            native_error,
            message: message.to_owned(),
        }
    }

    #[test]
    fn driver_record_is_the_first_hy000_native_zero_record_with_a_message() {
        let records = [
            record("01000", 0, "DM prefix"),
            record("HY000", 7, "wrong native"),
            record("HY000", 0, ""),
            record("HY000", 0, "unknown query"),
            record("HY000", 0, "later driver record"),
        ];
        assert_eq!(driver_record_index(&records), Some(4));
        assert_eq!(driver_record_index(&records[..3]), None);
        assert_eq!(driver_record_index(&[]), None);
    }

    #[test]
    fn ansi_truncation_requires_an_excess_length_and_a_short_buffer() {
        assert_eq!(ansi_truncation_problem(4, 13, b"unk"), None);
        assert!(ansi_truncation_problem(4, 13, b"unknown").is_some());
        assert!(ansi_truncation_problem(4, 3, b"unk").is_some());
        assert!(ansi_truncation_problem(4, -1, b"unk").is_some());
        assert!(ansi_truncation_problem(4, 13, b"").is_none());
    }

    #[test]
    fn wide_truncation_counts_bytes_and_whole_units() {
        let copied: Vec<u16> = "unknown query".encode_utf16().take(3).collect();
        assert_eq!(wide_truncation_problem(8, 26, &copied), None);
        assert!(wide_truncation_problem(8, 6, &copied).is_some());
        assert!(wide_truncation_problem(8, 26, &[b'x' as u16; 4]).is_some());
        assert!(wide_truncation_problem(8, 26, &[]).is_none());
    }

    #[test]
    fn cleanup_table_pins_the_frozen_order_and_expectations() {
        assert_eq!(CLEANUP_EXPECTATIONS.len(), 4);
        assert_eq!(
            CLEANUP_EXPECTATIONS[0].step,
            "SQLFreeHandle(ENV) with a live DBC"
        );
        assert_eq!(CLEANUP_EXPECTATIONS[0].sql_state, Some("HY010"));
        assert_eq!(
            CLEANUP_EXPECTATIONS[1].step,
            "SQLFreeHandle(DBC) while connected with no statements"
        );
        assert_eq!(CLEANUP_EXPECTATIONS[1].sql_state, Some("HY010"));
        assert!(CLEANUP_EXPECTATIONS[1].direct_abi.is_some());
        assert_eq!(
            CLEANUP_EXPECTATIONS[2].step,
            "SQLFreeHandle(DBC) while connected"
        );
        assert_eq!(CLEANUP_EXPECTATIONS[2].sql_state, Some("HY010"));
        assert!(CLEANUP_EXPECTATIONS[2].direct_abi.is_none());
        assert_eq!(CLEANUP_EXPECTATIONS[3].step, "second SQLDisconnect");
        assert_eq!(CLEANUP_EXPECTATIONS[3].sql_state, Some("08003"));

        for expectation in &CLEANUP_EXPECTATIONS {
            let state = expectation.sql_state;
            assert_eq!(cleanup_problem(expectation, SQL_ERROR, state), None);
        }
        assert!(cleanup_problem(&CLEANUP_EXPECTATIONS[0], SQL_SUCCESS, None).is_some());
        assert!(cleanup_problem(&CLEANUP_EXPECTATIONS[1], SQL_ERROR, Some("08003")).is_some());
        assert!(cleanup_problem(&CLEANUP_EXPECTATIONS[2], SQL_ERROR, Some("08003")).is_some());
    }
}
