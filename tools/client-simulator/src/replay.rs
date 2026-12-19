//! Replay a fixture session by session, dispatch each call, and classify it.
//!
//! Sessions are replayed sequentially even though the capture interleaved
//! them; the per-session call order is what the driver observes. Handles are
//! resolved through a per-session symbolic table that starts empty and is
//! cleaned up after the session so no sidecar is left running.

use std::collections::HashSet;

use flex_odbc_test_harness::parameter_baselines::{ParameterBinding, ParameterValue};
use flex_odbc_test_harness::{
    FilterArg, SQL_C_CHAR, SQL_HANDLE_DBC, SQL_HANDLE_ENV, SQL_HANDLE_STMT, SQL_NO_DATA,
    SQL_PARAM_INPUT, SQLRETURN,
};

use crate::backend::{Backend, Handle, success};
use crate::direct;
use crate::fixture::{self, Fixture, Session, Step};
use crate::report::{Report, Status, StepOutcome};

/// Replay options.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Compare `SQLGetData` indicator/text with the capture.
    pub check_data: bool,
    /// Use the fixture's sample-catalog SQL mapping in DM mode too. DM mode
    /// otherwise sends the captured SQL text unchanged.
    pub sample_sql: bool,
}

/// Replay every session in fixture order.
pub fn run(fixture: &Fixture, backend: &mut dyn Backend, options: &Options) -> Report {
    let mut report = Report::new(backend.label());
    report.captured_sessions = fixture.sessions.len();
    // The fixture records the trace's wider missing surface; report only the
    // functions this backend still cannot dispatch.
    report.known_missing_functions = fixture
        .known_missing_functions
        .iter()
        .filter(|call| !backend.supports(call))
        .cloned()
        .collect();
    let known_missing: HashSet<&str> = fixture
        .known_missing_functions
        .iter()
        .map(String::as_str)
        .collect();

    for session in &fixture.sessions {
        if backend.skip_reason().is_some() {
            report.skipped = backend.skip_reason().map(str::to_owned);
            push_skipped(&mut report, session);
            continue;
        }

        let mut state = SessionState::default();
        for step in &session.steps {
            if let Some(reason) = backend.skip_reason() {
                report.skipped = Some(reason.to_owned());
                push_pending(&mut report, session, step, "DM session skipped");
                continue;
            }
            report.push(run_step(
                session,
                step,
                &mut state,
                backend,
                options,
                &known_missing,
            ));
            if let Some(reason) = backend.skip_reason() {
                report.skipped = Some(reason.to_owned());
            }
        }
        state.cleanup(backend);
    }

    report
}

/// The report for a session whose DM connection was skipped.
fn push_skipped(report: &mut Report, session: &Session) {
    for step in &session.steps {
        push_pending(report, session, step, "DM session skipped");
    }
}

fn push_pending(report: &mut Report, session: &Session, step: &Step, reason: &str) {
    report.push(StepOutcome {
        session: session.name.clone(),
        id: step.id.clone(),
        call: step.call.clone(),
        detail: call_detail(step),
        status: Status::Pending,
        unasserted: false,
        expected: expected_description(step),
        actual: "not called".to_owned(),
        note: Some(reason.to_owned()),
        original_sql: step.args.sql.clone(),
        sample_sql: step.args.sample_sql.clone(),
    });
}

fn run_step(
    session: &Session,
    step: &Step,
    state: &mut SessionState,
    backend: &mut dyn Backend,
    options: &Options,
    known_missing: &HashSet<&str>,
) -> StepOutcome {
    let mut outcome = StepOutcome {
        session: session.name.clone(),
        id: step.id.clone(),
        call: step.call.clone(),
        detail: call_detail(step),
        status: Status::Pass,
        unasserted: step.expect.return_code.is_none(),
        expected: expected_description(step),
        actual: String::new(),
        note: None,
        original_sql: step.args.sql.clone(),
        sample_sql: step.args.sample_sql.clone(),
    };

    if step.dm_only && !is_dm(backend) && !direct_executes_dm_only(step, backend) {
        outcome.status = Status::Pending;
        outcome.actual = "not called".to_owned();
        outcome.note = Some("DM-managed: the Driver Manager screens this call".to_owned());
        return outcome;
    }

    if !backend.supports(&step.call) {
        outcome.status = Status::Pending;
        outcome.actual = "not called".to_owned();
        outcome.note = Some(pending_reason(&step.call));
        return outcome;
    }

    match dispatch(step, state, backend, options) {
        Ok(mut actual) => {
            let needs_diagnostic = !success(actual.return_code)
                || step
                    .expect
                    .return_code
                    .is_some_and(|code| !success(code as SQLRETURN));
            if needs_diagnostic
                && let Some((handle_type, symbol)) = diagnostic_target(&step.call, step)
                && let Some(handle) = state.handle_for(symbol)
            {
                actual.diagnostic = backend.diagnostic(handle_type, handle);
            }

            let (status, actual_text, notes) = classify(step, &actual, options);
            outcome.status = status;
            outcome.actual = actual_text;
            outcome.note = notes;

            // A DM connect that failed because the DSN/driver is missing is a
            // skip, not a driver difference: report the call and the rest of
            // the session PENDING.
            if let Some(reason) = backend.skip_reason() {
                outcome.status = Status::Pending;
                outcome.note = Some(format!("DM session skipped: {reason}"));
            } else if !is_dm(backend) {
                let ansi = direct::ansi_name(&step.call);
                if ansi != step.call {
                    let thunk = format!("W→ANSI thunk: {ansi}");
                    outcome.note = Some(match outcome.note.take() {
                        Some(note) => format!("{note}; {thunk}"),
                        None => thunk,
                    });
                }
            }

            // The Driver Manager reports IM001 when the driver does not export
            // the function. The fixture already documents that call as known
            // missing, so it is a PENDING gap, not a replay difference.
            if outcome.status == Status::Diff
                && known_missing.contains(step.call.as_str())
                && actual
                    .diagnostic
                    .as_ref()
                    .is_some_and(|record| record.sql_state == "IM001")
            {
                outcome.status = Status::Pending;
                outcome.note =
                    Some("known missing function: the Driver Manager reports IM001".to_owned());
            }
        }
        Err(reason) => {
            outcome.status = Status::Fail;
            outcome.actual = "not executed".to_owned();
            outcome.note = Some(reason);
        }
    }
    outcome
}

fn is_dm(backend: &dyn Backend) -> bool {
    backend.label() == "dm"
}

/// The SQL text to execute. Direct replay and DM mode with `--sample-sql`
/// prefer the fixture's sample-catalog mapping; DM mode otherwise sends the
/// captured SQL text unchanged.
fn exec_sql(step: &Step, dm: bool, options: &Options) -> Option<String> {
    if dm && !options.sample_sql {
        step.args.sql.clone()
    } else {
        step.args
            .sample_sql
            .clone()
            .or_else(|| step.args.sql.clone())
    }
}

/// Whether direct replay executes a call the trace marked `dmOnly`.
///
/// The Driver Manager implements `SQLGetFunctions`, but it also calls the
/// driver's export when one exists, so a direct backend that implements it can
/// execute the captured call. `SQL_ATTR_CONNECTION_POOLING` is Driver Manager
/// state and never reaches the driver, so `SQLSetEnvAttr` stays DM-only.
fn direct_executes_dm_only(step: &Step, backend: &mut dyn Backend) -> bool {
    step.call == "SQLGetFunctions" && backend.supports(&step.call)
}

fn pending_reason(call: &str) -> String {
    let wide = direct::ansi_name(call) != call;
    if direct::is_exported(call) {
        format!(
            "in the checked-in flex-odbc export list but not dispatched by this replay backend: {call}"
        )
    } else if wide && direct::is_exported(direct::ansi_name(call)) {
        let ansi = direct::ansi_name(call);
        format!(
            "W entrypoint not in the checked-in flex-odbc export list (its ANSI base {ansi} is exported): {call}"
        )
    } else {
        format!("not in the checked-in flex-odbc export list: {call}")
    }
}

// -------------------------------------------------------------------------
// Dispatch
// -------------------------------------------------------------------------

struct Actual {
    return_code: SQLRETURN,
    value: Option<ActualValue>,
    diagnostic: Option<crate::backend::DiagnosticRecord>,
    /// The SQLSTATE `SQLGetDiagRec` wrote, when the record exists.
    sql_state: Option<String>,
}

impl Actual {
    fn code(return_code: SQLRETURN) -> Self {
        Self {
            return_code,
            value: None,
            diagnostic: None,
            sql_state: None,
        }
    }
}

enum ActualValue {
    ColumnCount(i32),
    Numeric(i64),
    Character {
        text: Option<String>,
        string_length: i32,
    },
    Data {
        indicator: i64,
        text: Option<String>,
    },
    Info {
        text: Option<String>,
        numeric: Option<i64>,
    },
}

fn dispatch(
    step: &Step,
    state: &mut SessionState,
    backend: &mut dyn Backend,
    options: &Options,
) -> Result<Actual, String> {
    let call = step.call.as_str();
    let handle = |state: &SessionState, symbol: &Option<String>| -> Result<Handle, String> {
        let symbol = symbol
            .as_deref()
            .ok_or_else(|| format!("{call}: step has no symbolic handle"))?;
        state
            .handle_for(symbol)
            .ok_or_else(|| format!("{call}: symbolic handle '{symbol}' is not bound"))
    };

    match call {
        "SQLAllocHandle" => {
            let handle_type = step
                .args
                .handle_type
                .ok_or_else(|| "SQLAllocHandle: no handleType".to_owned())?;
            let input = match step.args.input_handle.as_deref() {
                Some(symbol) if !symbol.is_empty() && symbol != "null" => state
                    .handle_for(symbol)
                    .ok_or_else(|| format!("SQLAllocHandle: parent '{symbol}' is not bound"))?,
                _ => std::ptr::null_mut(),
            };
            let (return_code, raw) = backend.alloc_handle(handle_type, input);
            if success(return_code) {
                let symbol = step
                    .args
                    .handle
                    .clone()
                    .unwrap_or_else(|| default_handle_symbol(handle_type));
                state.bind(symbol, raw, handle_type);
            }
            Ok(Actual::code(return_code))
        }
        "SQLFreeHandle" => {
            let handle_type = step
                .args
                .handle_type
                .ok_or_else(|| "SQLFreeHandle: no handleType".to_owned())?;
            let symbol = step
                .args
                .handle
                .as_deref()
                .ok_or_else(|| "SQLFreeHandle: no symbolic handle".to_owned())?;
            let raw = state
                .handle_for(symbol)
                .ok_or_else(|| format!("SQLFreeHandle: '{symbol}' is not bound"))?;
            let return_code = backend.free_handle(handle_type, raw);
            if success(return_code) {
                state.mark_freed(symbol);
            }
            Ok(Actual::code(return_code))
        }
        "SQLSetEnvAttr" => {
            let env = handle(state, &step.args.handle)?;
            let attribute = step
                .args
                .attribute
                .ok_or_else(|| "SQLSetEnvAttr: no attribute".to_owned())?;
            let value = scalar(&step.args.value)
                .ok_or_else(|| "SQLSetEnvAttr: no integer value".to_owned())?;
            Ok(Actual::code(backend.set_env_attr(env, attribute, value)))
        }
        "SQLDriverConnect" | "SQLDriverConnectW" => {
            let dbc = handle(state, &step.args.handle)?;
            // Direct replay does not use the captured (masked) string. DM mode
            // builds `DSN=<name>;` itself from the registered DSN.
            Ok(Actual::code(backend.driver_connect(dbc, "DSN=replay;")))
        }
        "SQLExecDirect" | "SQLExecDirectW" => {
            let stmt = handle(state, &step.args.handle)?;
            let sql = exec_sql(step, is_dm(backend), options)
                .ok_or_else(|| format!("{call}: step has no sql"))?;
            Ok(Actual::code(backend.exec_direct(stmt, &sql)))
        }
        "SQLBindParameter" => {
            let stmt = handle(state, &step.args.handle)?;
            let binding = step_binding(step)?;
            Ok(Actual::code(backend.bind_parameter(stmt, &binding)))
        }
        "SQLNumResultCols" => {
            let stmt = handle(state, &step.args.handle)?;
            let (return_code, count) = backend.num_result_cols(stmt);
            Ok(Actual {
                return_code,
                value: Some(ActualValue::ColumnCount(count)),
                diagnostic: None,
                sql_state: None,
            })
        }
        "SQLColAttribute" | "SQLColAttributeW" => {
            let stmt = handle(state, &step.args.handle)?;
            let column = step
                .args
                .column
                .ok_or_else(|| format!("{call}: no column"))?;
            let field = step.args.field.ok_or_else(|| format!("{call}: no field"))?;
            if fixture::is_character_field(field) {
                let length = step.args.buffer_length.unwrap_or(0) as i16;
                let (return_code, text, string_length) =
                    backend.col_attribute_character(stmt, column, field, length);
                Ok(Actual {
                    return_code,
                    value: Some(ActualValue::Character {
                        text,
                        string_length,
                    }),
                    diagnostic: None,
                    sql_state: None,
                })
            } else {
                let (return_code, value) = backend.col_attribute_numeric(stmt, column, field);
                Ok(Actual {
                    return_code,
                    value: Some(ActualValue::Numeric(value)),
                    diagnostic: None,
                    sql_state: None,
                })
            }
        }
        "SQLFetch" => {
            let stmt = handle(state, &step.args.handle)?;
            Ok(Actual::code(backend.fetch(stmt)))
        }
        "SQLGetData" => {
            let stmt = handle(state, &step.args.handle)?;
            let column = step
                .args
                .column
                .ok_or_else(|| "SQLGetData: no column".to_owned())?;
            let target =
                step.args
                    .target_type
                    .ok_or_else(|| "SQLGetData: no target type".to_owned())? as i16;
            let buffer_length = step.args.buffer_length.unwrap_or(2048);
            let (return_code, indicator, bytes) =
                backend.get_data_bytes(stmt, column, target, buffer_length);
            let text = if success(return_code) {
                describe_data(target, &bytes, indicator)
            } else {
                None
            };
            Ok(Actual {
                return_code,
                value: Some(ActualValue::Data { indicator, text }),
                diagnostic: None,
                sql_state: None,
            })
        }
        "SQLDisconnect" => {
            let dbc = handle(state, &step.args.handle)?;
            Ok(Actual::code(backend.disconnect(dbc)))
        }
        "SQLSetConnectAttr" | "SQLSetConnectAttrW" => {
            let dbc = handle(state, &step.args.handle)?;
            let attribute = step
                .args
                .attribute
                .ok_or_else(|| "SQLSetConnectAttrW: no attribute".to_owned())?;
            let value = scalar(&step.args.value).unwrap_or(0);
            let length = step.args.string_length.unwrap_or(0) as i32;
            Ok(Actual::code(
                backend.set_connect_attr(dbc, attribute, value, length),
            ))
        }
        "SQLSetStmtAttr" | "SQLSetStmtAttrW" => {
            let stmt = handle(state, &step.args.handle)?;
            let attribute = step
                .args
                .attribute
                .ok_or_else(|| "SQLSetStmtAttrW: no attribute".to_owned())?;
            let value = scalar(&step.args.value).unwrap_or(0);
            let length = step.args.string_length.unwrap_or(0) as i32;
            Ok(Actual::code(
                backend.set_stmt_attr(stmt, attribute, value, length),
            ))
        }
        "SQLGetInfo" | "SQLGetInfoW" => {
            let dbc = handle(state, &step.args.handle)?;
            let info_type = step
                .args
                .info_type
                .ok_or_else(|| format!("{call}: no info type"))?;
            let buffer_length = step.args.buffer_length.unwrap_or(0) as i16;
            let (return_code, text, numeric) = backend.get_info(dbc, info_type, buffer_length);
            Ok(Actual {
                return_code,
                value: Some(ActualValue::Info {
                    text,
                    numeric: (numeric != 0).then_some(numeric),
                }),
                diagnostic: None,
                sql_state: None,
            })
        }
        "SQLGetFunctions" => {
            let dbc = handle(state, &step.args.handle)?;
            let function_id = step
                .args
                .function_id
                .ok_or_else(|| "SQLGetFunctions: no function id".to_owned())?;
            let (return_code, value) = backend.get_functions(dbc, function_id);
            Ok(Actual {
                return_code,
                value: Some(ActualValue::Numeric(value)),
                diagnostic: None,
                sql_state: None,
            })
        }
        "SQLMoreResults" => {
            let stmt = handle(state, &step.args.handle)?;
            Ok(Actual::code(backend.more_results(stmt)))
        }
        "SQLTables" | "SQLTablesW" => {
            let stmt = handle(state, &step.args.handle)?;
            let return_code = backend.tables(
                stmt,
                filter_arg(&step.args.catalog_name),
                filter_arg(&step.args.schema_name),
                filter_arg(&step.args.table_name),
                filter_arg(&step.args.table_type),
            );
            Ok(Actual::code(return_code))
        }
        "SQLColumns" | "SQLColumnsW" => {
            let stmt = handle(state, &step.args.handle)?;
            let return_code = backend.columns(
                stmt,
                filter_arg(&step.args.catalog_name),
                filter_arg(&step.args.schema_name),
                filter_arg(&step.args.table_name),
                filter_arg(&step.args.column_name),
            );
            Ok(Actual::code(return_code))
        }
        "SQLPrimaryKeys" | "SQLPrimaryKeysW" => {
            let stmt = handle(state, &step.args.handle)?;
            let return_code = backend.primary_keys(
                stmt,
                filter_arg(&step.args.catalog_name),
                filter_arg(&step.args.schema_name),
                filter_arg(&step.args.table_name),
            );
            Ok(Actual::code(return_code))
        }
        "SQLForeignKeys" | "SQLForeignKeysW" => {
            let stmt = handle(state, &step.args.handle)?;
            let return_code = backend.foreign_keys(
                stmt,
                filter_arg(&step.args.pk_catalog_name),
                filter_arg(&step.args.pk_schema_name),
                filter_arg(&step.args.pk_table_name),
                filter_arg(&step.args.fk_catalog_name),
                filter_arg(&step.args.fk_schema_name),
                filter_arg(&step.args.fk_table_name),
            );
            Ok(Actual::code(return_code))
        }
        "SQLGetTypeInfo" | "SQLGetTypeInfoW" => {
            let stmt = handle(state, &step.args.handle)?;
            let data_type = step
                .args
                .data_type
                .ok_or_else(|| format!("{call}: no data type"))?;
            Ok(Actual::code(backend.get_type_info(stmt, data_type)))
        }
        "SQLGetDiagRec" | "SQLGetDiagRecW" => {
            let handle_type = step
                .args
                .handle_type
                .ok_or_else(|| format!("{call}: no handle type"))?;
            let record = step
                .args
                .record_number
                .ok_or_else(|| format!("{call}: no record number"))?;
            let raw = handle(state, &step.args.handle)?;
            let (return_code, sql_state) = backend.get_diag_rec(handle_type, raw, record);
            Ok(Actual {
                return_code,
                value: None,
                diagnostic: None,
                sql_state,
            })
        }
        other => Err(format!("{other}: the simulator has no dispatcher")),
    }
}

fn scalar(value: &Option<serde_json::Value>) -> Option<i64> {
    value.as_ref().and_then(serde_json::Value::as_i64)
}

/// Build a catalog filter from the captured field shape: an omitted field is
/// the application's null pointer, an empty string is a valid zero-length
/// filter, and every other value is NUL-terminated text.
fn filter_arg(value: &Option<String>) -> FilterArg {
    match value {
        None => FilterArg::null(),
        Some(text) if text.is_empty() => FilterArg::explicit(&[], 0),
        Some(text) => FilterArg::nts(text.as_bytes()),
    }
}

/// Build the harness binding for a captured `SQLBindParameter` step.
fn step_binding(step: &Step) -> Result<ParameterBinding, String> {
    let call = "SQLBindParameter";
    let parameter = step
        .args
        .parameter
        .ok_or_else(|| format!("{call}: no parameter number"))?;
    let input_output_type = step
        .args
        .input_output_type
        .ok_or_else(|| format!("{call}: no input/output type"))?;
    if input_output_type != i32::from(SQL_PARAM_INPUT) {
        return Err(format!(
            "{call}: input/output type {input_output_type} is not SQL_PARAM_INPUT"
        ));
    }
    let value_type = step
        .args
        .value_type
        .ok_or_else(|| format!("{call}: no value type"))?;
    let value_type =
        i16::try_from(value_type).map_err(|_| format!("{call}: value type is out of range"))?;
    let parameter_type = step
        .args
        .parameter_type
        .ok_or_else(|| format!("{call}: no parameter type"))?;
    let parameter_type = i16::try_from(parameter_type)
        .map_err(|_| format!("{call}: parameter type is out of range"))?;
    let column_size = step
        .args
        .column_size
        .ok_or_else(|| format!("{call}: no column size"))?;
    let column_size = usize::try_from(column_size)
        .map_err(|_| format!("{call}: column size {column_size} is out of range"))?;
    let decimal_digits = step
        .args
        .decimal_digits
        .ok_or_else(|| format!("{call}: no decimal digits"))?;
    let decimal_digits = i16::try_from(decimal_digits)
        .map_err(|_| format!("{call}: decimal digits are out of range"))?;
    let value = step
        .args
        .value
        .as_ref()
        .ok_or_else(|| format!("{call}: no typed value"))?;
    let value = ParameterValue::parse(value).map_err(|error| format!("{call}: {error}"))?;
    Ok(ParameterBinding {
        number: parameter,
        input_output_type: SQL_PARAM_INPUT,
        value_type,
        parameter_type,
        column_size,
        decimal_digits,
        value,
    })
}

fn default_handle_symbol(handle_type: i32) -> String {
    match handle_type {
        1 => "env".to_owned(),
        2 => "dbc".to_owned(),
        3 => "stmt".to_owned(),
        other => format!("handle{other}"),
    }
}

fn diagnostic_target<'a>(call: &str, step: &'a Step) -> Option<(i32, &'a str)> {
    let handle_type = match call {
        "SQLSetEnvAttr" => SQL_HANDLE_ENV,
        "SQLDriverConnect" | "SQLDriverConnectW" | "SQLDisconnect" | "SQLSetConnectAttr"
        | "SQLSetConnectAttrW" | "SQLGetInfo" | "SQLGetInfoW" | "SQLGetFunctions" => SQL_HANDLE_DBC,
        "SQLExecDirect" | "SQLExecDirectW" | "SQLNumResultCols" | "SQLColAttribute"
        | "SQLColAttributeW" | "SQLFetch" | "SQLGetData" | "SQLSetStmtAttr" | "SQLSetStmtAttrW"
        | "SQLMoreResults" | "SQLBindParameter" => SQL_HANDLE_STMT,
        _ => return None,
    };
    step.args
        .handle
        .as_deref()
        .map(|symbol| (i32::from(handle_type), symbol))
}

// -------------------------------------------------------------------------
// Classification
// -------------------------------------------------------------------------

fn classify(step: &Step, actual: &Actual, options: &Options) -> (Status, String, Option<String>) {
    let mut matched = match step.expect.return_code {
        // An incomplete capture cannot assert the return; accept success and
        // the legitimate end-of-data returns for the fetch family.
        None => {
            success(actual.return_code)
                || (actual.return_code == SQL_NO_DATA
                    && matches!(
                        step.call.as_str(),
                        "SQLFetch" | "SQLGetData" | "SQLMoreResults"
                    ))
        }
        Some(expected) => codes_match(expected as SQLRETURN, actual.return_code),
    };
    let mut notes = Vec::new();
    if step.expect.return_code.is_none() {
        notes.push("captured return missing (trace wrap); executed".to_owned());
    }

    if let Some(expected_state) = &step.expect.sql_state {
        let expected_code = step.expect.return_code.unwrap_or(0) as SQLRETURN;
        // A failed call carries its SQLSTATE in the handle's diagnostic
        // record. `SQLGetDiagRec` is the exception: it returns the record's
        // state in an output buffer, on a success return as well.
        let diag_rec = is_diag_rec(&step.call);
        if diag_rec || !success(expected_code) {
            let actual_state = if diag_rec {
                actual.sql_state.as_deref()
            } else {
                actual
                    .diagnostic
                    .as_ref()
                    .map(|record| record.sql_state.as_str())
            };
            match actual_state {
                Some(state) if state == expected_state => {}
                Some(state) => {
                    matched = false;
                    notes.push(format!("SQLSTATE expected {expected_state}, got {state}"));
                }
                None => {
                    matched = false;
                    notes.push(format!(
                        "SQLSTATE expected {expected_state}, got no diagnostic record"
                    ));
                }
            }
        }
    }

    if let (Some(expected), Some(ActualValue::ColumnCount(actual_count))) =
        (step.expect.column_count, actual.value.as_ref())
        && expected != *actual_count
    {
        matched = false;
        notes.push(format!(
            "column count expected {expected}, got {actual_count}"
        ));
    }

    if options.check_data
        && step.call == "SQLGetData"
        && let Some(ActualValue::Data { indicator, text }) = actual.value.as_ref()
    {
        if let Some(expected) = step.expect.indicator
            && expected != *indicator
        {
            matched = false;
            notes.push(format!("indicator expected {expected}, got {indicator}"));
        }
        if let Some(expected) = &step.expect.text {
            match text {
                Some(actual_text) if actual_text == expected => {}
                Some(actual_text) => {
                    matched = false;
                    notes.push(format!("data expected {expected:?}, got {actual_text:?}"));
                }
                None => {
                    matched = false;
                    notes.push(format!("data expected {expected:?}, got NULL"));
                }
            }
        }
    }

    // Metadata values differ between SQL Server and the CSV sample catalog;
    // report the difference but do not fail the call on it in this milestone.
    if let (Some(expected), Some(ActualValue::Numeric(actual_value))) =
        (step.expect.numeric_value, actual.value.as_ref())
        && expected != *actual_value
    {
        notes.push(format!(
            "captured value {expected}, actual {actual_value} (metadata differs; informational)"
        ));
    }

    let status = if matched { Status::Pass } else { Status::Diff };
    let note = if notes.is_empty() {
        None
    } else {
        Some(notes.join("; "))
    };
    (status, describe_actual(actual), note)
}

fn codes_match(expected: SQLRETURN, actual: SQLRETURN) -> bool {
    (success(expected) && success(actual)) || expected == actual
}

fn is_diag_rec(call: &str) -> bool {
    matches!(call, "SQLGetDiagRec" | "SQLGetDiagRecW")
}

fn expected_description(step: &Step) -> String {
    let mut parts = Vec::new();
    if let Some(name) = &step.expect.return_name {
        parts.push(name.clone());
    } else if let Some(code) = step.expect.return_code {
        parts.push(return_name(code as SQLRETURN).to_owned());
    } else {
        parts.push("(no capture)".to_owned());
    }
    if let Some(count) = step.expect.column_count {
        parts.push(format!("columns={count}"));
    }
    if let Some(value) = step.expect.numeric_value {
        parts.push(format!("value={value}"));
    }
    if let Some(indicator) = step.expect.indicator {
        parts.push(format!("indicator={indicator}"));
    }
    if let Some(text) = &step.expect.text {
        parts.push(format!("text={text:?}"));
    }
    parts.join(" ")
}

fn describe_actual(actual: &Actual) -> String {
    let mut parts = vec![return_name(actual.return_code).to_owned()];
    match &actual.value {
        Some(ActualValue::ColumnCount(count)) => parts.push(format!("columns={count}")),
        Some(ActualValue::Numeric(value)) => parts.push(format!("value={value}")),
        Some(ActualValue::Character {
            text,
            string_length,
        }) => {
            parts.push(format!("length={string_length}"));
            if let Some(text) = text {
                parts.push(format!("text={text:?}"));
            }
        }
        Some(ActualValue::Data { indicator, text }) => {
            parts.push(format!("indicator={indicator}"));
            if let Some(text) = text {
                parts.push(format!("data={text:?}"));
            }
        }
        Some(ActualValue::Info { text, numeric }) => {
            if let Some(value) = numeric {
                parts.push(format!("value={value}"));
            }
            if let Some(text) = text {
                parts.push(format!("text={text:?}"));
            }
        }
        None => {}
    }
    if let Some(record) = &actual.diagnostic {
        parts.push(format!("{}: {}", record.sql_state, record.message));
    }
    if let Some(state) = &actual.sql_state {
        parts.push(format!("sqlState={state}"));
    }
    parts.join(" ")
}

fn return_name(return_code: SQLRETURN) -> &'static str {
    match return_code {
        0 => "SQL_SUCCESS",
        1 => "SQL_SUCCESS_WITH_INFO",
        100 => "SQL_NO_DATA",
        -1 => "SQL_ERROR",
        -2 => "SQL_INVALID_HANDLE",
        _ => "SQL_OTHER",
    }
}

fn describe_data(target: i16, bytes: &[u8], indicator: i64) -> Option<String> {
    if indicator == -1 {
        return None;
    }
    match target {
        -8 => Some(decode_utf16(bytes)),
        SQL_C_CHAR => Some(decode_ansi(bytes)),
        -16 => bytes
            .get(..4)
            .map(|bytes| i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]).to_string()),
        8 => bytes.get(..8).map(|bytes| {
            f64::from_le_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ])
            .to_string()
        }),
        -7 => bytes
            .first()
            .map(|byte| if *byte == 0 { "0" } else { "1" }.to_owned()),
        93 => describe_timestamp(bytes),
        _ => Some(hex(bytes)),
    }
}

fn decode_utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&chunk| u16::from_le_bytes(chunk))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

fn decode_ansi(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    flex_odbc::platform::decode_ansi(&bytes[..end])
}

fn describe_timestamp(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 16 {
        return Some(hex(bytes));
    }
    let year = i16::from_le_bytes([bytes[0], bytes[1]]);
    let month = u16::from_le_bytes([bytes[2], bytes[3]]);
    let day = u16::from_le_bytes([bytes[4], bytes[5]]);
    let hour = u16::from_le_bytes([bytes[6], bytes[7]]);
    let minute = u16::from_le_bytes([bytes[8], bytes[9]]);
    let second = u16::from_le_bytes([bytes[10], bytes[11]]);
    let fraction = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    Some(format!(
        "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}.{:03}",
        fraction / 1_000_000
    ))
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        write!(text, "{byte:02x}").unwrap_or(());
    }
    text
}

fn call_detail(step: &Step) -> Option<String> {
    let args = &step.args;
    let detail = match step.call.as_str() {
        "SQLAllocHandle" => Some(format!(
            "{}{}",
            args.handle_type_name
                .clone()
                .unwrap_or_else(|| args.handle_type.map(|v| v.to_string()).unwrap_or_default()),
            args.input_handle
                .as_deref()
                .map(|input| format!(" parent={input}"))
                .unwrap_or_default()
        )),
        "SQLSetEnvAttr" => Some(
            args.attribute_name
                .clone()
                .or_else(|| args.attribute.map(|value| value.to_string()))
                .unwrap_or_default(),
        ),
        "SQLSetConnectAttr" | "SQLSetConnectAttrW" | "SQLSetStmtAttr" | "SQLSetStmtAttrW" => Some(
            args.attribute_name
                .clone()
                .or_else(|| args.attribute.map(|value| value.to_string()))
                .unwrap_or_default(),
        ),
        "SQLGetInfo" | "SQLGetInfoW" => Some(
            args.info_type_name
                .clone()
                .or_else(|| args.info_type.map(|value| value.to_string()))
                .unwrap_or_default(),
        ),
        "SQLGetFunctions" => args.function_id.map(|value| format!("function={value}")),
        "SQLColAttribute" | "SQLColAttributeW" => Some(format!(
            "column={} field={}",
            args.column
                .map(|value| value.to_string())
                .unwrap_or_default(),
            args.field_name
                .clone()
                .or_else(|| args.field.map(|value| value.to_string()))
                .unwrap_or_default()
        )),
        "SQLGetData" => Some(format!(
            "column={} target={}",
            args.column
                .map(|value| value.to_string())
                .unwrap_or_default(),
            args.target_type_name
                .clone()
                .or_else(|| args.target_type.map(|value| value.to_string()))
                .unwrap_or_default()
        )),
        "SQLFreeHandle" => Some(format!(
            "{} {}",
            args.handle_type_name.clone().unwrap_or_default(),
            args.handle.clone().unwrap_or_default()
        )),
        _ => None,
    };
    detail.filter(|text| !text.trim().is_empty())
}

// -------------------------------------------------------------------------
// Symbolic handles
// -------------------------------------------------------------------------

struct BoundHandle {
    symbol: String,
    handle: Handle,
    handle_type: i32,
}

#[derive(Default)]
struct SessionState {
    bound: Vec<BoundHandle>,
    freed: HashSet<String>,
}

impl SessionState {
    fn bind(&mut self, symbol: String, handle: Handle, handle_type: i32) {
        self.freed.remove(&symbol);
        self.bound.push(BoundHandle {
            symbol,
            handle,
            handle_type,
        });
    }

    fn handle_for(&self, symbol: &str) -> Option<Handle> {
        self.bound
            .iter()
            .rev()
            .find(|bound| bound.symbol == symbol && !self.freed.contains(&bound.symbol))
            .map(|bound| bound.handle)
    }

    fn mark_freed(&mut self, symbol: &str) {
        self.freed.insert(symbol.to_owned());
    }

    /// Free anything the fixture left open, children first, so the sidecar is
    /// reaped at the end of the session.
    fn cleanup(&mut self, backend: &mut dyn Backend) {
        let pending: Vec<(String, i32, Handle)> = self
            .bound
            .iter()
            .rev()
            .filter(|bound| !self.freed.contains(&bound.symbol))
            .map(|bound| (bound.symbol.clone(), bound.handle_type, bound.handle))
            .collect();
        for (symbol, handle_type, handle) in pending {
            backend.free_handle(handle_type, handle);
            self.freed.insert(symbol);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_match_treats_success_variants_as_equivalent() {
        assert!(codes_match(0, 0));
        assert!(codes_match(1, 0));
        assert!(codes_match(0, 1));
        assert!(codes_match(100, 100));
        assert!(!codes_match(100, 0));
        assert!(!codes_match(-1, 0));
    }

    #[test]
    fn exec_sql_prefers_the_sample_mapping_unless_dm_keeps_the_capture() {
        let step = Step {
            id: "1".to_owned(),
            call: "SQLExecDirectW".to_owned(),
            dm_only: false,
            synthesized: false,
            args: fixture::Args {
                sql: Some("select * from \"db\".\"dbo\".\"t\"".to_owned()),
                sample_sql: Some("select * from t".to_owned()),
                ..Default::default()
            },
            expect: Default::default(),
        };
        let options = Options::default();
        assert_eq!(
            exec_sql(&step, true, &options).as_deref(),
            Some("select * from \"db\".\"dbo\".\"t\"")
        );
        assert_eq!(
            exec_sql(&step, false, &options).as_deref(),
            Some("select * from t")
        );
        let sampled = Options {
            sample_sql: true,
            ..Options::default()
        };
        assert_eq!(
            exec_sql(&step, true, &sampled).as_deref(),
            Some("select * from t")
        );
    }

    #[test]
    fn timestamp_round_trip() {
        let mut bytes = [0u8; 16];
        bytes[0..2].copy_from_slice(&2024i16.to_le_bytes());
        bytes[2..4].copy_from_slice(&1u16.to_le_bytes());
        bytes[4..6].copy_from_slice(&2u16.to_le_bytes());
        bytes[6..8].copy_from_slice(&13u16.to_le_bytes());
        bytes[8..10].copy_from_slice(&0u16.to_le_bytes());
        bytes[10..12].copy_from_slice(&0u16.to_le_bytes());
        bytes[12..16].copy_from_slice(&123_000_000u32.to_le_bytes());
        assert_eq!(
            describe_timestamp(&bytes).as_deref(),
            Some("2024-01-02 13:00:00.123")
        );
    }

    #[test]
    fn wchar_data_decodes_as_utf16() {
        let mut bytes = Vec::new();
        for unit in "Alice".encode_utf16().chain(std::iter::once(0)) {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(describe_data(-8, &bytes, 10).as_deref(), Some("Alice"));
        assert_eq!(describe_data(-8, &bytes, -1), None);
    }

    #[test]
    fn handle_table_does_not_report_freed_handles() {
        let mut state = SessionState::default();
        state.bind("stmt".to_owned(), 1 as Handle, 3);
        assert_eq!(state.handle_for("stmt"), Some(1 as Handle));
        state.mark_freed("stmt");
        assert_eq!(state.handle_for("stmt"), None);
    }

    #[test]
    fn pending_reasons_distinguish_missing_exports_from_wide_thunks() {
        // Exported but direct replay does not dispatch it, ANSI or wide.
        assert!(pending_reason("SQLCopyDesc").contains("not dispatched"));
        assert!(pending_reason("SQLDescribeColW").contains("not dispatched"));
        assert!(pending_reason("SQLColumnPrivilegesW").contains("not dispatched"));
        assert!(pending_reason("SQLMoreResults").contains("not dispatched"));
        // The W form is absent but its ANSI base is exported.
        let wide = pending_reason("SQLRowCountW");
        assert!(wide.contains("not in the checked-in"));
        assert!(wide.contains("SQLRowCount"));
        // Neither form is in the checked-in export list.
        assert!(pending_reason("SQLBulkOperations").contains("not in the checked-in"));
    }
}
