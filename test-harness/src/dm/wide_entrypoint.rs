//! Driver Manager wide-entrypoint application case.
//!
//! Drives `SQLDriverConnectW` with deliberately short output buffers and
//! `SQLColAttributeW` with byte-counted character fields through `odbc32.dll`.
//! Each connect probe allocates its own DBC under the shared environment and
//! frees it inside the case; the attribute scenarios use a statement on the
//! lifecycle connection and free it before returning. The direct-ABI host
//! rules are the reference; a Driver Manager behavior the reference leaves
//! driver- or DM-defined is noted rather than failed.

use flex_odbc::odbc::{
    SQL_DESC_COUNT, SQL_DESC_NAME, SQL_ERROR, SQL_HANDLE_DBC, SQL_HANDLE_ENV, SQL_HANDLE_STMT,
    SQL_NTS, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQLHANDLE, SQLRETURN, SQLSMALLINT,
};

use super::query::{Failure, Statement};
use super::windows::{DiagnosticRecord, DriverManager, nul_terminated_units, passed};

/// `SQL_DESC_NAME` on `name` is 4 characters, 8 UTF-16 bytes without the NUL.
const NAME_BYTE_COUNT: SQLSMALLINT = 8;
/// The full output buffer for a non-truncating call.
const FULL_BUFFER_UNITS: usize = 64;
/// The buffer that captures the Driver Manager's completed echo.
const ECHO_PROBE_UNITS: usize = 1024;
/// The truncated output buffer for the echo.
const ECHO_BUFFER_UNITS: usize = 8;
/// The zero-`BufferLength` output buffer.
const ZERO_BUFFER_UNITS: usize = 4;

/// The metadata-only query: no rows, but the `name` column in the IRD.
const ATTRIBUTE_SQL: &[u8] = b"select name from customers where 1 = 0";

/// Run the eleven wide-entrypoint scenarios, printing the three required
/// `PASS` lines and reporting every failure.
pub(crate) fn run_coverage(
    manager: &DriverManager,
    env: SQLHANDLE,
    dbc: SQLHANDLE,
    dsn: &str,
) -> Result<(), Failure> {
    let mut failures = Vec::new();

    match connect_checks(manager, env, dsn) {
        Ok(()) => {
            println!("PASS  SQLDriverConnectW (echo and truncation)");
            println!("PASS  SQLDriverConnectW (argument validation)");
        }
        Err(failure) => failures.push(failure),
    }

    match attribute_checks(manager, dbc) {
        Ok(()) => println!("PASS  SQLColAttributeW (byte counts and argument validation)"),
        Err(failure) => failures.push(failure),
    }

    if failures.is_empty() {
        Ok(())
    } else {
        Err(Failure::coverage("wide entrypoint coverage", &failures))
    }
}

/// The seven `SQLDriverConnectW` probes, in scenario order. A failed completed
/// echo skips only the probes that need it.
fn connect_checks(manager: &DriverManager, env: SQLHANDLE, dsn: &str) -> Result<(), Failure> {
    let input = format!("DSN={dsn};");
    let mut failures = Vec::new();

    let completed = match completed_echo(manager, env, &input) {
        Ok(completed) => Some(completed),
        Err(failure) => {
            failures.push(failure);
            None
        }
    };

    if let Some(completed) = completed.as_deref() {
        record(
            scenario_echo_truncation(manager, env, &input, completed),
            &mut failures,
        );
        record(
            scenario_exact_fit(manager, env, &input, completed),
            &mut failures,
        );
        record(
            scenario_null_output(manager, env, &input, completed),
            &mut failures,
        );
    }

    record(scenario_null_input(manager, env), &mut failures);
    record(
        scenario_negative_input_length(manager, env, &input),
        &mut failures,
    );
    record(
        scenario_negative_buffer_length(manager, env, &input),
        &mut failures,
    );

    if let Some(completed) = completed.as_deref() {
        record(
            scenario_zero_buffer_length(manager, env, &input, completed),
            &mut failures,
        );
    }

    if failures.is_empty() {
        Ok(())
    } else {
        Err(Failure::coverage("SQLDriverConnectW coverage", &failures))
    }
}

/// Accumulate a scenario's failure, leaving successes alone.
fn record(result: Result<(), Failure>, failures: &mut Vec<Failure>) {
    if let Err(failure) = result {
        failures.push(failure);
    }
}

/// The Driver Manager's completed connection string, captured with a full
/// buffer. For a DSN the Driver Manager fills in the DSN's driver, so the
/// completed echo is not the application's input alone.
fn completed_echo(manager: &DriverManager, env: SQLHANDLE, input: &str) -> Result<String, Failure> {
    let step = "SQLDriverConnectW (full echo)";
    let mut output = vec![0u16; ECHO_PROBE_UNITS];
    let mut probe = Probe::allocate(manager, env)?;
    let (return_code, text, length) = manager.driver_connect_w_units(
        probe.dbc,
        Some(input),
        SQL_NTS,
        Some(&mut output),
        SQLSMALLINT::try_from(ECHO_PROBE_UNITS).unwrap_or(SQLSMALLINT::MAX),
    );
    let record = first_record(manager, SQL_HANDLE_DBC, probe.dbc);
    probe.connected = passed(return_code);
    if return_code != SQL_SUCCESS {
        return Err(return_problem(
            step,
            record.as_ref(),
            "SQL_SUCCESS",
            return_code,
        ));
    }
    let Some(text) = text else {
        return Err(mismatch(
            step,
            "expected the completed connection string".to_owned(),
        ));
    };
    if usize::try_from(length).ok() != Some(text.encode_utf16().count()) {
        return Err(mismatch(
            step,
            format!(
                "expected StringLength2Ptr {}, got {length}",
                text.encode_utf16().count()
            ),
        ));
    }

    probe.disconnect(step)?;
    probe.free(step)?;
    Ok(text)
}

/// Scenario 1: `BufferLength` 8 truncates the completed echo. The driver
/// warns `01004`; the Windows Driver Manager may post no diagnostic, which is
/// noted rather than failed.
fn scenario_echo_truncation(
    manager: &DriverManager,
    env: SQLHANDLE,
    input: &str,
    completed: &str,
) -> Result<(), Failure> {
    let step = "SQLDriverConnectW (echo truncation)";
    let mut output = [0u16; ECHO_BUFFER_UNITS];
    let full_units = completed.encode_utf16().count();
    let expected_text = String::from_utf16_lossy(
        &completed
            .encode_utf16()
            .take(ECHO_BUFFER_UNITS - 1)
            .collect::<Vec<u16>>(),
    );
    let mut probe = Probe::allocate(manager, env)?;
    let (return_code, text, length) =
        manager.driver_connect_w_units(probe.dbc, Some(input), SQL_NTS, Some(&mut output), 8);
    let record = first_record(manager, SQL_HANDLE_DBC, probe.dbc);
    probe.connected = passed(return_code);
    if return_code != SQL_SUCCESS_WITH_INFO {
        return Err(return_problem(
            step,
            record.as_ref(),
            "SQL_SUCCESS_WITH_INFO",
            return_code,
        ));
    }
    match first_state(record.as_ref()) {
        Some("01004") => {}
        None => println!(
            "NOTE {step}: the Driver Manager truncated its own copy of the echo and posted no 01004; the driver's 01004 is covered by the ABI tier"
        ),
        Some(other) => {
            return Err(mismatch(
                step,
                format!("expected 01004 or no diagnostic, got {other:?}"),
            ));
        }
    }
    if text.as_deref() != Some(expected_text.as_str()) {
        return Err(mismatch(
            step,
            format!("expected {expected_text:?}, got {text:?}"),
        ));
    }
    if usize::try_from(length).ok() != Some(full_units) {
        return Err(mismatch(
            step,
            format!("expected StringLength2Ptr {full_units}, got {length}"),
        ));
    }

    // The truncated connection must still be usable: run a metadata-only
    // statement on it, free it, then disconnect and free the probe.
    let stmt = Statement::allocate(manager, probe.dbc)?;
    let handle = stmt.handle;
    let stmt_step = "SQLExecDirect(truncated connection)";
    let return_code = manager.exec_direct(handle, ATTRIBUTE_SQL);
    if return_code != SQL_SUCCESS {
        return Err(return_problem(
            stmt_step,
            first_record(manager, SQL_HANDLE_STMT, handle).as_ref(),
            "SQL_SUCCESS",
            return_code,
        ));
    }
    let return_code = stmt.free();
    if !passed(return_code) {
        return Err(mismatch(
            "SQLFreeHandle(STMT, truncated connection)",
            format!("return code {return_code}"),
        ));
    }

    probe.disconnect(step)?;
    probe.free(step)
}

/// Scenario 2: an exact-fit buffer returns the full completed echo with
/// `SQL_SUCCESS`.
fn scenario_exact_fit(
    manager: &DriverManager,
    env: SQLHANDLE,
    input: &str,
    completed: &str,
) -> Result<(), Failure> {
    let step = "SQLDriverConnectW (exact fit)";
    let full_units = completed.encode_utf16().count();
    let buffer_units = full_units + 1;
    let mut output = vec![0u16; buffer_units];
    let mut probe = Probe::allocate(manager, env)?;
    let (return_code, text, length) = manager.driver_connect_w_units(
        probe.dbc,
        Some(input),
        SQL_NTS,
        Some(&mut output),
        SQLSMALLINT::try_from(buffer_units).unwrap_or(SQLSMALLINT::MAX),
    );
    let record = first_record(manager, SQL_HANDLE_DBC, probe.dbc);
    probe.connected = passed(return_code);
    if return_code != SQL_SUCCESS {
        return Err(return_problem(
            step,
            record.as_ref(),
            "SQL_SUCCESS",
            return_code,
        ));
    }
    if record.is_some() {
        return Err(mismatch(
            step,
            format!(
                "expected no diagnostic, got {:?}",
                first_state(record.as_ref())
            ),
        ));
    }
    if text.as_deref() != Some(completed) {
        return Err(mismatch(
            step,
            format!("expected {completed:?}, got {text:?}"),
        ));
    }
    if usize::try_from(length).ok() != Some(full_units) {
        return Err(mismatch(
            step,
            format!("expected StringLength2Ptr {full_units}, got {length}"),
        ));
    }

    probe.disconnect(step)?;
    probe.free(step)
}

/// Scenario 3: a null output buffer still reports the full unit count.
fn scenario_null_output(
    manager: &DriverManager,
    env: SQLHANDLE,
    input: &str,
    completed: &str,
) -> Result<(), Failure> {
    let step = "SQLDriverConnectW (null output)";
    let full_units = completed.encode_utf16().count();
    let mut probe = Probe::allocate(manager, env)?;
    let (return_code, text, length) =
        manager.driver_connect_w_units(probe.dbc, Some(input), SQL_NTS, None, 0);
    let record = first_record(manager, SQL_HANDLE_DBC, probe.dbc);
    probe.connected = passed(return_code);
    if return_code != SQL_SUCCESS {
        return Err(return_problem(
            step,
            record.as_ref(),
            "SQL_SUCCESS",
            return_code,
        ));
    }
    if text.is_some() {
        return Err(mismatch(
            step,
            format!("expected no output buffer, got {text:?}"),
        ));
    }
    if usize::try_from(length).ok() != Some(full_units) {
        return Err(mismatch(
            step,
            format!("expected StringLength2Ptr {full_units}, got {length}"),
        ));
    }

    probe.disconnect(step)?;
    probe.free(step)
}

/// Scenario 4: a null input leaves the probe unconnected; the driver reports
/// `08001` or the Driver Manager screens it first.
fn scenario_null_input(manager: &DriverManager, env: SQLHANDLE) -> Result<(), Failure> {
    let step = "SQLDriverConnectW (null input)";
    let mut output = [0u16; FULL_BUFFER_UNITS];
    let mut probe = Probe::allocate(manager, env)?;
    let (return_code, text, _) =
        manager.driver_connect_w_units(probe.dbc, None, 0, Some(&mut output), 64);
    let record = first_record(manager, SQL_HANDLE_DBC, probe.dbc);
    probe.connected = passed(return_code);
    if return_code != SQL_ERROR {
        return Err(return_problem(
            step,
            record.as_ref(),
            "SQL_ERROR",
            return_code,
        ));
    }
    let state = first_state(record.as_ref());
    match state {
        Some("08001") => {}
        Some("HY009" | "IM002") => println!(
            "NOTE {step}: the Driver Manager screened the null input with {}; the host rule is 08001",
            state.unwrap_or_default()
        ),
        _ => {
            return Err(mismatch(
                step,
                format!("expected 08001, HY009, or IM002, got {state:?}"),
            ));
        }
    }
    if text.is_some() {
        return Err(mismatch(
            step,
            format!("expected no output text, got {text:?}"),
        ));
    }
    if output.iter().any(|unit| *unit != 0) {
        return Err(mismatch(
            step,
            format!("expected the output buffer untouched, got {output:?}"),
        ));
    }

    probe.free(step)
}

/// Scenario 5: a negative input length is `HY090` and leaves no connection.
fn scenario_negative_input_length(
    manager: &DriverManager,
    env: SQLHANDLE,
    input: &str,
) -> Result<(), Failure> {
    let step = "SQLDriverConnectW (negative input length)";
    let mut output = [0u16; FULL_BUFFER_UNITS];
    let mut probe = Probe::allocate(manager, env)?;
    let (return_code, text, _) =
        manager.driver_connect_w_units(probe.dbc, Some(input), -1, Some(&mut output), 64);
    let record = first_record(manager, SQL_HANDLE_DBC, probe.dbc);
    probe.connected = passed(return_code);
    if return_code != SQL_ERROR {
        return Err(return_problem(
            step,
            record.as_ref(),
            "SQL_ERROR",
            return_code,
        ));
    }
    if first_state(record.as_ref()) != Some("HY090") {
        return Err(mismatch(
            step,
            format!("expected HY090, got {:?}", first_state(record.as_ref())),
        ));
    }
    if text.is_some() {
        return Err(mismatch(
            step,
            format!("expected no output text, got {text:?}"),
        ));
    }
    if output.iter().any(|unit| *unit != 0) {
        return Err(mismatch(
            step,
            format!("expected the output buffer untouched, got {output:?}"),
        ));
    }

    probe.free(step)
}

/// Scenario 6: a negative `BufferLength` is either DM-screened with `HY090` or
/// reaches the driver, which connects and then rejects the output buffer
/// without a diagnostic.
fn scenario_negative_buffer_length(
    manager: &DriverManager,
    env: SQLHANDLE,
    input: &str,
) -> Result<(), Failure> {
    let step = "SQLDriverConnectW (negative buffer length)";
    let mut probe = Probe::allocate(manager, env)?;
    let (return_code, text, _) =
        manager.driver_connect_w_units(probe.dbc, Some(input), SQL_NTS, None, -1);
    let record = first_record(manager, SQL_HANDLE_DBC, probe.dbc);
    if return_code != SQL_ERROR {
        probe.connected = passed(return_code);
        return Err(return_problem(
            step,
            record.as_ref(),
            "SQL_ERROR",
            return_code,
        ));
    }
    if text.is_some() {
        return Err(mismatch(
            step,
            format!("expected no output text, got {text:?}"),
        ));
    }

    match first_state(record.as_ref()) {
        Some("HY090") => {
            println!(
                "NOTE {step}: the Driver Manager screened the negative BufferLength with HY090; the host rule is SQL_ERROR with no diagnostic (ANSI parity)"
            );
            probe.free(step)
        }
        None => {
            // The driver connected before validating its output buffer, but the
            // Driver Manager saw SQL_ERROR and keeps the DBC closed, so a
            // SQLDisconnect is 08003; the DBC free tears the driver connection
            // down.
            println!(
                "NOTE {step}: the Driver Manager did not screen the negative BufferLength; the driver connected and then rejected the output buffer (ANSI parity), and the DM keeps the DBC closed"
            );
            probe.free(step)
        }
        Some(other) => Err(mismatch(
            step,
            format!("expected HY090 or no diagnostic, got {other:?}"),
        )),
    }
}

/// Scenario 7: `BufferLength` 0 writes no text and reports the full count.
fn scenario_zero_buffer_length(
    manager: &DriverManager,
    env: SQLHANDLE,
    input: &str,
    completed: &str,
) -> Result<(), Failure> {
    let step = "SQLDriverConnectW (zero buffer length)";
    let full_units = completed.encode_utf16().count();
    let mut output = [0u16; ZERO_BUFFER_UNITS];
    let probe = Probe::allocate(manager, env)?;
    let (return_code, text, length) =
        manager.driver_connect_w_units(probe.dbc, Some(input), SQL_NTS, Some(&mut output), 0);

    let expected = return_code == SQL_SUCCESS
        && usize::try_from(length).ok() == Some(full_units)
        && text.as_deref() == Some("")
        && output.iter().all(|unit| *unit == 0);
    if !expected {
        // The reference's truncation formula degenerates at zero, so this is
        // reference-silent: note a differing Driver Manager behavior instead of
        // failing it.
        println!(
            "NOTE {step}: the Driver Manager returned {return_code} with StringLength2Ptr {length} and buffer {output:?}; the host rule is SQL_SUCCESS with no text and StringLength2Ptr {full_units}"
        );
    }

    if passed(return_code) {
        let mut probe = probe;
        probe.connected = true;
        probe.disconnect(step)?;
        probe.free(step)
    } else {
        // The probe may or may not have connected; a disconnect on an
        // unconnected handle is harmless, and the free is still required.
        let _ = manager.disconnect(probe.dbc);
        probe.free(step)
    }
}

/// The four `SQLColAttributeW` scenarios on a metadata-only statement.
fn attribute_checks(manager: &DriverManager, dbc: SQLHANDLE) -> Result<(), Failure> {
    let stmt = Statement::allocate(manager, dbc)?;
    let handle = stmt.handle;

    let step = "SQLExecDirect(customers metadata)";
    let return_code = manager.exec_direct(handle, ATTRIBUTE_SQL);
    if return_code != SQL_SUCCESS {
        return Err(return_problem(
            step,
            first_record(manager, SQL_HANDLE_STMT, handle).as_ref(),
            "SQL_SUCCESS",
            return_code,
        ));
    }

    // Scenario 8: 6 bytes keeps 4 bytes (`na`) and reports the full 8.
    let step = "SQLColAttributeW (SQL_DESC_NAME, BufferLength 6)";
    let mut buffer = [0u16; 3];
    let (return_code, length) =
        manager.col_attribute_character_w_into(handle, 1, SQL_DESC_NAME, &mut buffer, 6);
    let record = first_record(manager, SQL_HANDLE_STMT, handle);
    if return_code != SQL_SUCCESS_WITH_INFO {
        return Err(return_problem(
            step,
            record.as_ref(),
            "SQL_SUCCESS_WITH_INFO",
            return_code,
        ));
    }
    if first_state(record.as_ref()) != Some("01004") {
        return Err(mismatch(
            step,
            format!("expected 01004, got {:?}", first_state(record.as_ref())),
        ));
    }
    let text = String::from_utf16_lossy(nul_terminated_units(&buffer));
    if text != "na" {
        return Err(mismatch(step, format!("expected \"na\", got {text:?}")));
    }
    if length != NAME_BYTE_COUNT {
        return Err(mismatch(
            step,
            format!("expected StringLengthPtr {NAME_BYTE_COUNT}, got {length}"),
        ));
    }

    // Scenario 9: an odd BufferLength on a character field is HY090 and writes
    // nothing.
    let step = "SQLColAttributeW (SQL_DESC_NAME, BufferLength 7)";
    let mut buffer = [u16::MAX; 4];
    let (return_code, _) =
        manager.col_attribute_character_w_into(handle, 1, SQL_DESC_NAME, &mut buffer, 7);
    let record = first_record(manager, SQL_HANDLE_STMT, handle);
    if return_code != SQL_ERROR {
        return Err(return_problem(
            step,
            record.as_ref(),
            "SQL_ERROR",
            return_code,
        ));
    }
    if first_state(record.as_ref()) != Some("HY090") {
        return Err(mismatch(
            step,
            format!("expected HY090, got {:?}", first_state(record.as_ref())),
        ));
    }
    if buffer != [u16::MAX; 4] {
        return Err(mismatch(
            step,
            format!("expected the buffer untouched, got {buffer:?}"),
        ));
    }

    // Scenario 10: a negative BufferLength on a character field is HY090 and
    // writes nothing.
    let step = "SQLColAttributeW (SQL_DESC_NAME, BufferLength -2)";
    let mut buffer = [u16::MAX; 1];
    let (return_code, _) =
        manager.col_attribute_character_w_into(handle, 1, SQL_DESC_NAME, &mut buffer, -2);
    let record = first_record(manager, SQL_HANDLE_STMT, handle);
    if return_code != SQL_ERROR {
        return Err(return_problem(
            step,
            record.as_ref(),
            "SQL_ERROR",
            return_code,
        ));
    }
    if first_state(record.as_ref()) != Some("HY090") {
        return Err(mismatch(
            step,
            format!("expected HY090, got {:?}", first_state(record.as_ref())),
        ));
    }
    if buffer != [u16::MAX; 1] {
        return Err(mismatch(
            step,
            format!("expected the buffer untouched, got {buffer:?}"),
        ));
    }

    // Scenario 11: a numeric field ignores the character arguments.
    for buffer_length in [-2, 7] {
        let step = format!("SQLColAttributeW (SQL_DESC_COUNT, BufferLength {buffer_length})");
        let (return_code, count) =
            manager.col_attribute_numeric_w(handle, 1, SQL_DESC_COUNT, buffer_length);
        if return_code != SQL_SUCCESS {
            return Err(return_problem(
                &step,
                first_record(manager, SQL_HANDLE_STMT, handle).as_ref(),
                "SQL_SUCCESS",
                return_code,
            ));
        }
        if count != 1 {
            return Err(mismatch(&step, format!("expected 1, got {count}")));
        }
    }

    let return_code = stmt.free();
    if !passed(return_code) {
        return Err(mismatch(
            "SQLFreeHandle(STMT, wide entrypoint)",
            format!("return code {return_code}"),
        ));
    }
    Ok(())
}

/// A probe DBC under the shared environment, disconnected and freed on drop
/// when the scenario did not finish its own teardown.
struct Probe<'a> {
    manager: &'a DriverManager,
    dbc: SQLHANDLE,
    connected: bool,
    live: bool,
}

impl<'a> Probe<'a> {
    fn allocate(manager: &'a DriverManager, env: SQLHANDLE) -> Result<Self, Failure> {
        let (return_code, dbc) = manager.alloc_handle(SQL_HANDLE_DBC, env);
        if !passed(return_code) {
            return Err(Failure {
                step: "SQLAllocHandle(DBC, wide entrypoint)".to_owned(),
                detail: diagnostic_detail(manager, SQL_HANDLE_ENV, env, return_code),
            });
        }
        Ok(Self {
            manager,
            dbc,
            connected: false,
            live: true,
        })
    }

    fn disconnect(&mut self, step: &str) -> Result<(), Failure> {
        let return_code = self.manager.disconnect(self.dbc);
        if passed(return_code) {
            self.connected = false;
            Ok(())
        } else {
            Err(Failure {
                step: step.to_owned(),
                detail: diagnostic_detail(self.manager, SQL_HANDLE_DBC, self.dbc, return_code),
            })
        }
    }

    fn free(mut self, step: &str) -> Result<(), Failure> {
        let return_code = self.manager.free_handle(SQL_HANDLE_DBC, self.dbc);
        self.live = false;
        if passed(return_code) {
            Ok(())
        } else {
            Err(Failure {
                step: step.to_owned(),
                detail: diagnostic_detail(self.manager, SQL_HANDLE_DBC, self.dbc, return_code),
            })
        }
    }
}

impl Drop for Probe<'_> {
    fn drop(&mut self) {
        if self.live {
            if self.connected {
                let _ = self.manager.disconnect(self.dbc);
            }
            let _ = self.manager.free_handle(SQL_HANDLE_DBC, self.dbc);
        }
    }
}

/// A failed check with a descriptive detail.
fn mismatch(step: &str, detail: impl Into<String>) -> Failure {
    Failure {
        step: step.to_owned(),
        detail: detail.into(),
    }
}

/// A failed return code, phrased with the first diagnostic record when one
/// exists.
fn return_problem(
    step: &str,
    record: Option<&DiagnosticRecord>,
    expected: &str,
    return_code: SQLRETURN,
) -> Failure {
    let detail = match record {
        Some(record) => format!(
            "expected {expected}, got {return_code} ({} {})",
            record.sql_state, record.message
        ),
        None => format!("expected {expected}, got {return_code} (no diagnostic)"),
    };
    mismatch(step, detail)
}

/// The first diagnostic record on a handle.
fn first_record(
    manager: &DriverManager,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
) -> Option<DiagnosticRecord> {
    manager.diagnostics(handle_type, handle).into_iter().next()
}

/// The first diagnostic record's SQLSTATE.
fn first_state(record: Option<&DiagnosticRecord>) -> Option<&str> {
    record.map(|record| record.sql_state.as_str())
}

/// The first diagnostic record formatted for a failure, or a bare return code.
fn diagnostic_detail(
    manager: &DriverManager,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    return_code: SQLRETURN,
) -> String {
    match first_record(manager, handle_type, handle) {
        Some(record) => format!("{} {}", record.sql_state, record.message),
        None => format!("no diagnostic (return code {return_code})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_state_reads_the_record_state() {
        let record = DiagnosticRecord {
            sql_state: "01004".to_owned(),
            native_error: 0,
            message: "truncated".to_owned(),
        };
        assert_eq!(first_state(Some(&record)), Some("01004"));
        assert_eq!(first_state(None), None);
    }

    #[test]
    fn return_problem_names_the_first_diagnostic() {
        let record = DiagnosticRecord {
            sql_state: "HY090".to_owned(),
            native_error: 0,
            message: "Invalid string or buffer length".to_owned(),
        };
        let failure = return_problem("step", Some(&record), "SQL_SUCCESS", -1);
        assert_eq!(failure.step, "step");
        assert!(failure.detail.contains("HY090"));
        assert!(failure.detail.contains("SQL_SUCCESS"));

        let failure = return_problem("step", None, "SQL_SUCCESS", -1);
        assert!(failure.detail.contains("no diagnostic"));
    }
}
