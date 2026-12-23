//! Parameter-array execute path (ADR 0029).
//!
//! The host applies the operation array, materializes one `values` list per
//! bound parameter, maps the reply's dense `parameter_rows` back to original
//! set numbers, writes the status array and processed count, posts per-row
//! diagnostics, and writes each set's output parameters at that set's address.

use flex_odbc_proto::{OperationResponse, OutputParameter, ParameterRowResult};

use super::*;
use crate::odbc::convert::parameter::{
    ArrayConvertError, ArrayParameterValues, AssembledArrayValues, ParameterArray,
};
use crate::odbc::descriptor::Descriptor;
use crate::odbc::diag::{DiagOrigin, DiagRecord, Severity};
use crate::odbc::handles::{DataAtExecutionParameter, DataAtExecutionState, DataAtExecutionTarget};

/// The parameter-array context of one execute.
#[derive(Debug, Clone)]
pub(super) struct ArrayExecution {
    pub array: ParameterArray,
    pub proceeded: Vec<usize>,
}

/// The execute-time capability gate and operation-array read.
///
/// A descriptor-set `SQL_DESC_ARRAY_SIZE` above one with a bound parameter
/// requires `HelloResponse.supports_parameter_arrays`; without it the execute
/// is `HYC00` before any request. With no bound parameter the size is ignored.
pub(super) fn array_execution(
    stmt: &handles::Statement,
    apd: &Descriptor,
    ipd: &Descriptor,
    bindings: &[(usize, ParameterBinding)],
    dbc: &handles::Connection,
) -> Result<Option<ArrayExecution>, SQLRETURN> {
    if apd.array_size() <= 1 || bindings.is_empty() {
        return Ok(None);
    }
    if !dbc.capabilities().supports_parameter_arrays {
        stmt.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: the sidecar does not support parameter arrays",
        );
        return Err(SQL_ERROR);
    }
    let Some(array) = ParameterArray::from_descriptors(apd, ipd) else {
        return Ok(None);
    };
    // SAFETY: the application's operation array, when non-null, is readable
    // for the set count.
    let proceeded = unsafe { array.proceeded_sets() };
    Ok(Some(ArrayExecution { array, proceeded }))
}

/// The data-at-execution targets in set-major order.
pub(super) fn data_at_execution_targets(
    bindings: &[(usize, ParameterBinding)],
    execution: Option<&ArrayExecution>,
) -> Vec<DataAtExecutionParameter> {
    match execution {
        Some(execution) => {
            // SAFETY: forwarded from the caller.
            let targets = unsafe {
                parameter::data_at_execution_targets(
                    bindings,
                    &execution.array,
                    &execution.proceeded,
                )
            };
            targets
                .into_iter()
                .map(|(set, number)| DataAtExecutionParameter { set, number })
                .collect()
        }
        None => {
            // SAFETY: forwarded from the caller.
            let numbers = unsafe { parameter::data_at_execution_numbers(bindings) };
            numbers
                .into_iter()
                .map(|number| DataAtExecutionParameter { set: 1, number })
                .collect()
        }
    }
}

/// Validate every non-data-at-execution binding at every proceeded set.
pub(super) fn validate_array_values(
    stmt: &handles::Statement,
    bindings: &[(usize, ParameterBinding)],
    execution: &ArrayExecution,
) -> Result<(), SQLRETURN> {
    // SAFETY: forwarded from the caller.
    match unsafe {
        parameter::validate_parameter_array_values(bindings, &execution.array, &execution.proceeded)
    } {
        Ok(()) => Ok(()),
        Err(error) => {
            report_array_conversion_error(stmt, &execution.array, &error);
            Err(SQL_ERROR)
        }
    }
}

/// Materialize the array's wire parameters.
pub(super) fn materialize_array(
    stmt: &handles::Statement,
    bindings: &[(usize, ParameterBinding)],
    execution: &ArrayExecution,
    assembled: Option<&AssembledArrayValues>,
    wide_decimal: bool,
    reserve: usize,
) -> Result<ArrayParameterValues, SQLRETURN> {
    // SAFETY: forwarded from the caller.
    match unsafe {
        parameter::parameter_array_values(
            bindings,
            &execution.array,
            &execution.proceeded,
            assembled,
            wide_decimal,
            reserve,
        )
    } {
        Ok(values) => Ok(values),
        Err(error) => {
            report_array_conversion_error(stmt, &execution.array, &error);
            Err(SQL_ERROR)
        }
    }
}

/// Report a host-side conversion error in set `k`: the conversion SQLSTATE,
/// `SQL_DIAG_ROW_NUMBER` = `k`, and the processed count `k`; the status array
/// is not written.
pub(super) fn report_array_conversion_error(
    stmt: &handles::Statement,
    array: &ParameterArray,
    error: &ArrayConvertError,
) {
    // SAFETY: the processed pointer, when non-null, is writable.
    unsafe { array.write_processed(error.set) };
    let mut record = DiagRecord::new(error.error.sql_state, 0, error.error.message.clone());
    record.row_number = error.set as i64;
    record.column_number = i32::try_from(error.number).unwrap_or(SQL_COLUMN_NUMBER_UNKNOWN);
    stmt.diags().set_records(vec![record], SQL_ERROR);
}

/// Report a data-at-execution error in the current set: the processed pointer
/// is the row, the status for the row is `SQL_PARAM_ERROR`, and the error is
/// posted.
pub(super) fn report_data_at_execution_error(
    stmt: &handles::Statement,
    array: &ParameterArray,
    set: usize,
    error: &crate::odbc::convert::ConvertError,
) {
    // SAFETY: the processed pointer, when non-null, is writable.
    unsafe { array.write_processed(set) };
    let mut statuses = parameter::unused_statuses(array.set_count);
    if let Some(slot) = statuses.get_mut(set.saturating_sub(1)) {
        *slot = SQL_PARAM_ERROR;
    }
    // SAFETY: the status pointer, when non-null, is writable for the set count.
    unsafe { array.write_status(&statuses) };
    stmt.diags().set(error.sql_state, 0, error.message.clone());
}

/// The all-ignored case: no request, `SQL_SUCCESS`, processed count 0, and
/// `SQL_PARAM_UNUSED` for every set.
pub(super) fn finish_all_ignored(
    dbc: &handles::Connection,
    env: &handles::Environment,
    stmt: &handles::Statement,
    execution: &ArrayExecution,
    direct_query: Option<&str>,
) -> SQLRETURN {
    // SAFETY: the processed and status pointers, when non-null, are writable.
    unsafe {
        execution.array.write_processed(0);
        execution
            .array
            .write_status(&parameter::unused_statuses(execution.array.set_count));
    }
    stmt.mark_executed(0);
    if let Some(query) = direct_query {
        stmt.mark_direct_executed(query.to_string());
    }
    finish_dbc(stmt.diags(), env, dbc, Ok(SqlOk::Success))
}

struct ValidatedRow {
    original_set: usize,
    row: ParameterRowResult,
    status: OperationStatus,
}

/// Validate the reply's `parameter_rows` against the sets sent.
fn validate_rows(
    operation: &OperationResponse,
    proceeded: &[usize],
) -> Result<Vec<ValidatedRow>, ()> {
    let sent = proceeded.len();
    let rows = &operation.parameter_rows;
    if rows.len() > sent {
        return Err(());
    }
    let mut seen = vec![false; sent];
    let mut validated = Vec::with_capacity(rows.len());
    for row in rows {
        let wire = row.row_number as usize;
        if wire == 0 || wire > sent || seen[wire - 1] {
            return Err(());
        }
        seen[wire - 1] = true;
        let status = OperationStatus::try_from(row.status).map_err(|_| ())?;
        if !matches!(
            status,
            OperationStatus::Success | OperationStatus::SuccessWithInfo | OperationStatus::Error
        ) {
            return Err(());
        }
        validated.push(ValidatedRow {
            original_set: proceeded[wire - 1],
            row: row.clone(),
            status,
        });
    }
    let top_status = operation_status(operation);
    if top_status == OperationStatus::NoData {
        return Ok(validated);
    }
    if operation_succeeded(operation) && validated.len() < sent {
        return Err(());
    }
    Ok(validated)
}

/// The statement and request context of an array execute reply.
#[derive(Clone, Copy)]
pub(super) struct ArrayReply<'a> {
    pub dbc: &'a handles::Connection,
    pub env: &'a handles::Environment,
    pub stmt: &'a handles::Statement,
    pub execution: &'a ArrayExecution,
    pub bindings: &'a [(usize, ParameterBinding)],
    pub direct_query: Option<&'a str>,
    pub prepared: bool,
    pub static_cursor: bool,
    pub row_limit: usize,
    pub parameter_warning: Option<&'static str>,
}

/// Handle an array execute reply: validate, write status/processed, install
/// the first set's result, write per-set outputs, and post diagnostics.
pub(super) fn handle_array_reply(
    reply: ArrayReply<'_>,
    operation: &mut OperationResponse,
) -> SQLRETURN {
    let ArrayReply {
        dbc,
        env,
        stmt,
        execution,
        bindings,
        direct_query,
        prepared,
        static_cursor,
        row_limit,
        parameter_warning,
    } = reply;
    let validated = match validate_rows(operation, &execution.proceeded) {
        Ok(validated) => validated,
        Err(()) => {
            stmt.diags().set(
                SqlState::GeneralError,
                0,
                "The sidecar returned a malformed parameter-array reply",
            );
            return SQL_ERROR;
        }
    };
    let top_status = operation_status(operation);
    let top_success = operation_succeeded(operation);
    let no_data = top_status == OperationStatus::NoData;
    let pre_execution_error = !top_success && !no_data && validated.is_empty();
    let partial = !top_success && !no_data && !validated.is_empty();

    let mut statuses = parameter::unused_statuses(execution.array.set_count);
    for row in &validated {
        statuses[row.original_set - 1] = match row.status {
            OperationStatus::Success => SQL_PARAM_SUCCESS,
            OperationStatus::SuccessWithInfo => SQL_PARAM_SUCCESS_WITH_INFO,
            OperationStatus::Error => SQL_PARAM_ERROR,
            _ => SQL_PARAM_UNUSED,
        };
    }
    let processed = if pre_execution_error || no_data {
        0
    } else if partial {
        validated.last().map_or(0, |row| row.original_set)
    } else {
        execution.proceeded.len()
    };
    // SAFETY: the processed pointer, when non-null, is writable.
    unsafe { execution.array.write_processed(processed) };
    if !pre_execution_error && (!no_data || !validated.is_empty()) {
        // SAFETY: the status pointer, when non-null, is writable for the set
        // count.
        unsafe { execution.array.write_status(&statuses) };
    }

    if pre_execution_error {
        return handle_statement_operation(stmt, operation);
    }
    if no_data {
        let Some(row_count) = reply_row_count(stmt, operation, 0) else {
            return SQL_ERROR;
        };
        stmt.mark_executed(row_count);
        if let Some(query) = direct_query {
            stmt.mark_direct_executed(query.to_string());
        }
        stmt.set_array_batch(execution.proceeded.clone());
        return finish_dbc(stmt.diags(), env, dbc, Ok(SqlOk::NoData));
    }
    if partial {
        let _ = handle_statement_operation(stmt, operation);
        if let Err((error, set)) = write_array_outputs(execution, bindings, operation, &validated) {
            return output_error(stmt, error, set);
        }
        post_row_diagnostics(stmt, &validated);
        return SQL_ERROR;
    }

    let return_code = handle_operation(stmt.diags(), operation);
    let fallback = match operation.page.as_ref() {
        Some(page) if page.rows.is_empty() && !page.has_more => 0,
        Some(_) => handles::UNKNOWN_ROW_COUNT,
        None if prepared => 0,
        None => handles::UNKNOWN_ROW_COUNT,
    };
    let Some(row_count) = reply_row_count(stmt, operation, fallback) else {
        return SQL_ERROR;
    };
    let has_result = operation.page.is_some();
    let result = operation.result.take().unwrap_or_default();
    if let Some(page) = operation.page.take() {
        let cursor_type = if static_cursor {
            CursorType::Static
        } else {
            CursorType::ForwardOnly
        };
        let installed = install_result(stmt, result, page, row_limit, cursor_type);
        if installed != SQL_SUCCESS {
            return installed;
        }
    }
    stmt.mark_executed(row_count);
    if let Some(query) = direct_query {
        stmt.mark_direct_executed(query.to_string());
    }

    let outputs = match prepare_array_outputs(execution, bindings, operation, &validated) {
        Ok(outputs) => outputs,
        Err((error, set)) => return output_error(stmt, error, set),
    };
    apply_array_outputs(
        stmt,
        execution,
        &validated,
        outputs,
        return_code,
        has_result,
        parameter_warning,
    )
}

/// Install streamed-output phases (or clear none) and post the per-set
/// diagnostics and return code precedence for a successful array reply.
fn apply_array_outputs(
    stmt: &handles::Statement,
    execution: &ArrayExecution,
    validated: &[ValidatedRow],
    outputs: ArrayOutputs,
    mut return_code: SQLRETURN,
    has_result: bool,
    parameter_warning: Option<&'static str>,
) -> SQLRETURN {
    let row_warning = validated
        .iter()
        .any(|row| row.status != OperationStatus::Success);
    if !outputs.streamed_sets.is_empty() {
        let warning = return_code == SQL_SUCCESS_WITH_INFO
            || row_warning
            || outputs.warning.is_some()
            || parameter_warning.is_some();
        let active = !has_result && !warning;
        stmt.install_streamed_outputs(outputs.streamed_sets, active);
        if active {
            post_row_diagnostics(stmt, validated);
            stmt.diags().record_return(SQL_PARAM_DATA_AVAILABLE);
            return SQL_PARAM_DATA_AVAILABLE;
        }
        stmt.set_array_batch(execution.proceeded.clone());
        post_row_diagnostics(stmt, validated);
        if return_code == SQL_SUCCESS && row_warning {
            return_code = SQL_SUCCESS_WITH_INFO;
        }
        if let Some(state) = outputs.warning.or(parameter_warning) {
            return push_array_warning(stmt, state);
        }
        return return_code;
    }
    stmt.install_streamed_outputs(Vec::new(), false);
    stmt.set_array_batch(execution.proceeded.clone());

    post_row_diagnostics(stmt, validated);
    if return_code == SQL_SUCCESS && row_warning {
        return_code = SQL_SUCCESS_WITH_INFO;
    }
    if let Some(state) = outputs.warning.or(parameter_warning) {
        return push_array_warning(stmt, state);
    }
    return_code
}

/// Post an array output-parameter warning and return `SQL_SUCCESS_WITH_INFO`.
fn push_array_warning(stmt: &handles::Statement, state: &'static str) -> SQLRETURN {
    stmt.diags().push(
        Severity::Warning,
        state,
        0,
        conversion_warning_message(state),
    );
    SQL_SUCCESS_WITH_INFO
}

/// Post a per-set output-parameter conversion error and return `SQL_ERROR`.
fn output_error(
    stmt: &handles::Statement,
    error: crate::odbc::convert::ConvertError,
    set: usize,
) -> SQLRETURN {
    let mut record = DiagRecord::new(error.sql_state, 0, error.message);
    record.row_number = set as i64;
    record.column_number = SQL_COLUMN_NUMBER_UNKNOWN;
    stmt.diags().set_records(vec![record], SQL_ERROR);
    SQL_ERROR
}

/// The output records for one set: the execute reply's top-level list for the
/// first set when it carries output parameters (the mock duplicates record
/// one there), otherwise the set's own `ParameterRowResult` records.
fn set_outputs<'a>(
    execution: &ArrayExecution,
    operation: &'a OperationResponse,
    row: &'a ValidatedRow,
) -> &'a [OutputParameter] {
    if execution.proceeded.first() == Some(&row.original_set)
        && !operation.output_parameters.is_empty()
    {
        &operation.output_parameters
    } else {
        &row.row.output_parameters
    }
}

/// The bindings adjusted to one parameter set's addresses.
fn set_bindings(
    execution: &ArrayExecution,
    bindings: &[(usize, ParameterBinding)],
    set: usize,
) -> Vec<(usize, ParameterBinding)> {
    // SAFETY: the bind offset pointer, when non-null, is readable.
    let offset = unsafe { execution.array.offset() };
    bindings
        .iter()
        .map(|(number, binding)| {
            // SAFETY: the application's buffers are valid at each set's
            // address.
            let adjusted = unsafe { execution.array.binding_for_set(binding, set, offset) };
            (*number, adjusted)
        })
        .collect()
}

struct ArrayOutputs {
    streamed_sets: Vec<handles::StreamedSet>,
    warning: Option<&'static str>,
}

/// Write each non-streamed set's output parameters immediately and collect the
/// sets with pending streamed outputs (whose bound outputs are deferred).
fn prepare_array_outputs(
    execution: &ArrayExecution,
    bindings: &[(usize, ParameterBinding)],
    operation: &OperationResponse,
    validated: &[ValidatedRow],
) -> Result<ArrayOutputs, (crate::odbc::convert::ConvertError, usize)> {
    let mut warning = None;
    let mut streamed_sets = Vec::new();
    for row in validated {
        if !row.row.success || row.status == OperationStatus::Error {
            continue;
        }
        let outputs = set_outputs(execution, operation, row);
        let adjusted = set_bindings(execution, bindings, row.original_set);
        // The streamed token is the bound `ParameterValuePtr` as passed to
        // SQLBindParameter; only the deferred bound-output write-back uses
        // each set's adjusted buffer address.
        let pending = super::exec::collect_streamed_parameters(bindings, outputs);
        if !pending.is_empty() {
            streamed_sets.push(handles::StreamedSet {
                parameters: pending,
                current: None,
                completed: false,
                bound_bindings: adjusted,
                bound_outputs: outputs.to_vec(),
            });
            continue;
        }
        // SAFETY: the application's buffers are valid at each set's address.
        match unsafe { parameter::write_output_parameters(&adjusted, outputs) } {
            Ok(row_warning) => {
                if warning.is_none() {
                    warning = row_warning;
                }
            }
            Err(error) => return Err((error, row.original_set)),
        }
    }
    Ok(ArrayOutputs {
        streamed_sets,
        warning,
    })
}

/// Write each successful set's output parameters at that set's address.
fn write_array_outputs(
    execution: &ArrayExecution,
    bindings: &[(usize, ParameterBinding)],
    operation: &OperationResponse,
    validated: &[ValidatedRow],
) -> Result<Option<&'static str>, (crate::odbc::convert::ConvertError, usize)> {
    let mut warning = None;
    for row in validated {
        if !row.row.success || row.status == OperationStatus::Error {
            continue;
        }
        let outputs = set_outputs(execution, operation, row);
        let adjusted = set_bindings(execution, bindings, row.original_set);
        // SAFETY: the application's buffers are valid at each set's address.
        match unsafe { parameter::write_output_parameters(&adjusted, outputs) } {
            Ok(row_warning) => {
                if warning.is_none() {
                    warning = row_warning;
                }
            }
            Err(error) => return Err((error, row.original_set)),
        }
    }
    Ok(warning)
}

/// Post the reply's per-row diagnostics with the original set number and the
/// parameter number (or `SQL_COLUMN_NUMBER_UNKNOWN`).
fn post_row_diagnostics(stmt: &handles::Statement, validated: &[ValidatedRow]) {
    for row in validated {
        let row_number = row.original_set as i64;
        if row.row.diagnostics.is_empty() {
            let is_error = !row.row.success || row.status == OperationStatus::Error;
            let is_warning = row.status == OperationStatus::SuccessWithInfo;
            if (is_error || is_warning)
                && (!row.row.sql_state.is_empty() || !row.row.error_message.is_empty())
            {
                let state = if row.row.sql_state.is_empty() {
                    if is_error { "HY000" } else { "01000" }
                } else {
                    row.row.sql_state.as_str()
                };
                let severity = if state.starts_with("01") || is_warning {
                    Severity::Warning
                } else {
                    Severity::Error
                };
                let mut record = DiagRecord::new(state, 0, row.row.error_message.clone());
                record.row_number = row_number;
                record.column_number = SQL_COLUMN_NUMBER_UNKNOWN;
                record.origin = DiagOrigin::Sidecar;
                stmt.diags().push_record(severity, record);
            }
            continue;
        }
        for diagnostic in &row.row.diagnostics {
            let state = if diagnostic.sql_state.is_empty() {
                if row.row.sql_state.is_empty() {
                    if row.status == OperationStatus::Error {
                        "HY000"
                    } else {
                        "01000"
                    }
                } else {
                    row.row.sql_state.as_str()
                }
            } else {
                diagnostic.sql_state.as_str()
            };
            let message = if diagnostic.message.is_empty() {
                row.row.error_message.clone()
            } else {
                diagnostic.message.clone()
            };
            let severity =
                if state.starts_with("01") || row.status == OperationStatus::SuccessWithInfo {
                    Severity::Warning
                } else {
                    Severity::Error
                };
            let mut record = DiagRecord::new(state, diagnostic.native_error, message);
            record.row_number = row_number;
            record.column_number = if diagnostic.column_number > 0 {
                diagnostic.column_number
            } else {
                SQL_COLUMN_NUMBER_UNKNOWN
            };
            record.class_origin = if diagnostic.class_origin.is_empty() {
                None
            } else {
                Some(diagnostic.class_origin.clone())
            };
            record.origin = DiagOrigin::Sidecar;
            stmt.diags().push_record(severity, record);
        }
    }
}

/// Build the data-at-execution state for an array execute.
pub(super) fn array_data_at_execution_state(
    target: DataAtExecutionTarget,
    bindings: Vec<(usize, ParameterBinding)>,
    parameters: Vec<DataAtExecutionParameter>,
    execution: &ArrayExecution,
) -> DataAtExecutionState {
    DataAtExecutionState::new_array(
        target,
        bindings,
        parameters,
        execution.array,
        execution.proceeded.clone(),
    )
}
