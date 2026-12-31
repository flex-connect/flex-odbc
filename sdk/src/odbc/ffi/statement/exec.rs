use super::*;
use crate::error::DriverError;
use crate::odbc::async_exec::EntryFunction;
use crate::odbc::sql_normalize::{Mode, Normalizer};
use std::sync::Arc;

/// The inputs of a data-at-execution execute.
struct NeedDataSetup<'a> {
    dbc: &'a handles::Connection,
    env: &'a handles::Environment,
    stmt: &'a handles::Statement,
    bindings: Vec<(usize, ParameterBinding)>,
    array: Option<&'a array::ArrayExecution>,
    has_output: bool,
    data_at_execution: Vec<handles::DataAtExecutionParameter>,
}

/// Validate the non-data-at-execution bindings and enter the need-data state
/// for a data-at-execution execute.
fn begin_data_at_execution(
    setup: NeedDataSetup<'_>,
    target: handles::DataAtExecutionTarget,
) -> SQLRETURN {
    let NeedDataSetup {
        dbc,
        env,
        stmt,
        bindings,
        array,
        has_output,
        data_at_execution,
    } = setup;
    // Validate every other binding now; the data-at-execution buffers are not
    // read until their SQLPutData chunks arrive.
    if let Some(execution) = array {
        if let Err(return_code) = array::validate_array_values(stmt, &bindings, execution) {
            return return_code;
        }
    } else {
        // SAFETY: forwarded from the caller; only non-assembled buffers are
        // read.
        if let Err(error) = unsafe { parameter::validate_parameter_values(&bindings) } {
            stmt.diags().set(error.sql_state, 0, error.message);
            return SQL_ERROR;
        }
    }
    // An output-capable binding needs a sidecar that returns output values;
    // reject before entering the need-data state.
    if has_output && !dbc.capabilities().supports_output_parameters {
        stmt.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: the sidecar does not support output parameters",
        );
        return SQL_ERROR;
    }
    if let Some(execution) = array {
        // The processed pointer is the set needing data (ADR 0029).
        let first_set = data_at_execution[0].set;
        // SAFETY: the processed pointer, when non-null, is writable.
        unsafe { execution.array.write_processed(first_set) };
        stmt.begin_data_at_execution(array::array_data_at_execution_state(
            target,
            bindings,
            data_at_execution,
            execution,
        ));
    } else {
        let numbers = data_at_execution
            .into_iter()
            .map(|parameter| parameter.number)
            .collect();
        stmt.begin_data_at_execution(handles::DataAtExecutionState::new(
            target, bindings, numbers,
        ));
    }
    finish_dbc(stmt.diags(), env, dbc, Ok(SqlOk::NeedData))
}

/// Enforce the reference's fewer-bound-than-markers `07002` rule locally before
/// any round trip.
///
/// The marker count comes from the normalized query under the connection's
/// `ScanRules` — the same scan `SQLNumParams` uses, skipping literals, quoted
/// and bracketed identifiers, and comments. The bound count is the number of
/// distinct APD parameter numbers, counting every kind: input, input/output,
/// output-only, and data-at-execution. Only the fewer-bound direction is
/// host-local; the greater-than, ordering, and contiguity checks stay
/// sidecar-owned. On a mismatch the statement execution state is untouched,
/// no request is sent, and a parameter array records the processed count as 0
/// with no status entries (a pre-execution error).
fn check_bound_parameter_count(
    dbc: &handles::Connection,
    stmt: &handles::Statement,
    query: Option<&str>,
    bindings: &[(usize, ParameterBinding)],
    array: Option<&array::ArrayExecution>,
) -> Option<SQLRETURN> {
    let query = query?;
    let rules = dbc.normalizer().scan_rules();
    if !parameters::fewer_bindings_than_markers(query, bindings.len(), &rules) {
        return None;
    }
    if let Some(execution) = array {
        // SAFETY: the processed pointer, when non-null, is writable.
        unsafe { execution.array.write_processed(0) };
    }
    stmt.diags().set(
        SqlState::CountFieldIncorrect,
        0,
        "COUNT field incorrect: fewer parameters are bound than the statement has markers",
    );
    Some(SQL_ERROR)
}

/// The synchronous inputs of a direct-execute request.
struct ExecDirectCommand {
    dbc: Arc<handles::Connection>,
    stmt: Arc<handles::Statement>,
    statement_id: handles::StmtId,
    query: String,
    bindings: Vec<(usize, ParameterBinding)>,
    parameters: Vec<flex_odbc_proto::Parameter>,
    parameter_warning: Option<&'static str>,
    array: Option<array::ArrayExecution>,
}

/// Shared execution path behind `SQLExecDirect` and `SQLExecDirectW`.
///
/// The caller has already validated the handle, the connection state, the text
/// pointer, and the length, and decoded the text to `query`. This snapshots the
/// APD; when any binding is data-at-execution it validates the other bindings,
/// enters the `SQL_NEED_DATA` state without a request, and retains the text for
/// the final `SQLParamData`. Otherwise it materializes the parameters and runs
/// the direct execute.
pub(super) fn exec_direct(
    dbc: &Arc<handles::Connection>,
    stmt: &Arc<handles::Statement>,
    statement_id: handles::StmtId,
    query: String,
) -> SQLRETURN {
    exec_direct_async(EntryFunction::SqlExecDirect, dbc, stmt, statement_id, query)
}

fn exec_direct_async(
    function: EntryFunction,
    dbc: &Arc<handles::Connection>,
    stmt: &Arc<handles::Statement>,
    statement_id: handles::StmtId,
    query: String,
) -> SQLRETURN {
    match prepare_exec_direct(dbc, stmt, statement_id, query) {
        Ok(command) => {
            crate::odbc::async_exec::run_or_start(function, stmt, command, run_exec_direct_command)
        }
        Err(return_code) => return_code,
    }
}

fn prepare_exec_direct(
    dbc: &Arc<handles::Connection>,
    stmt: &Arc<handles::Statement>,
    statement_id: handles::StmtId,
    query: String,
) -> Result<ExecDirectCommand, SQLRETURN> {
    let env = dbc.env().clone();

    // Snapshot the APD before resetting execution state: a conversion
    // failure is a validation failure and leaves the previous state alone.
    let apd = stmt.effective_apd();
    let ipd = stmt.ipd();
    let bindings = apd.bound_parameters();
    // A descriptor-set array size above one with a bound parameter requires
    // the sidecar's parameter-array capability; with no bound parameter the
    // size is ignored (ADR 0029).
    let array = array::array_execution(stmt, &apd, ipd, &bindings, dbc)?;
    // The streamed-kind rules run before the output-capability check and the
    // data-at-execution path: a kind-8 input bound buffer is 07007.
    // SAFETY: SQLBindParameter requires the application buffers to remain
    // valid until the statement is executed.
    if let Err(error) = unsafe { parameter::validate_streamed_parameters(&bindings) } {
        stmt.diags().set(error.sql_state, 0, error.message);
        return Err(SQL_ERROR);
    }
    // Fewer bound parameters than markers is 07002 before the data-at-execution
    // branch and before any value conversion or request.
    if let Some(return_code) =
        check_bound_parameter_count(dbc, stmt, Some(&query), &bindings, array.as_ref())
    {
        return Err(return_code);
    }
    let has_output = bindings
        .iter()
        .any(|(_, binding)| parameter::requires_output_capability(binding));

    let data_at_execution = array::data_at_execution_targets(&bindings, array.as_ref());
    if !data_at_execution.is_empty() {
        return Err(begin_data_at_execution(
            NeedDataSetup {
                dbc,
                env: &env,
                stmt,
                bindings,
                array: array.as_ref(),
                has_output,
                data_at_execution,
            },
            handles::DataAtExecutionTarget::Direct(query),
        ));
    }

    // Reserve the envelope and query text in the parameter budget so the
    // assembled request fits the transport's message bound.
    let reserve = parameter_reserve(request::Body::ExecDirect(ExecDirectRequest {
        connection_id: dbc.connection_id().get(),
        statement_id: WireStmtId::from(statement_id).get(),
        max_rows: stmt.page_rows(),
        max_bytes: HOST_PAGE_BYTES,
        query: query.clone(),
        parameters: Vec::new(),
        static_cursor: static_cursor_requested(&env, stmt),
        row_limit: stmt.attributes().max_rows() as u64,
    }));

    let (parameters, warning) = if let Some(execution) = &array {
        if execution.proceeded.is_empty() {
            return Err(array::finish_all_ignored(
                dbc,
                &env,
                stmt,
                execution,
                Some(&query),
            ));
        }
        let values = array::materialize_array(
            stmt,
            &bindings,
            execution,
            None,
            dbc.capabilities().supports_wide_decimal,
            reserve,
        )?;
        (values.parameters, values.warning)
    } else {
        // SAFETY: SQLBindParameter requires the application buffers to remain
        // valid until the statement is executed.
        let values = match unsafe {
            parameter::parameter_values_with_capabilities(
                &bindings,
                dbc.capabilities().supports_wide_decimal,
                reserve,
            )
        } {
            Ok(values) => values,
            Err(error) => {
                stmt.diags().set(error.sql_state, 0, error.message);
                return Err(SQL_ERROR);
            }
        };
        (values.parameters, values.warning)
    };

    // An output-capable binding needs a sidecar that returns output values;
    // reject before any execute frame and before a worker starts.
    if has_output && !dbc.capabilities().supports_output_parameters {
        stmt.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: the sidecar does not support output parameters",
        );
        return Err(SQL_ERROR);
    }

    Ok(ExecDirectCommand {
        dbc: Arc::clone(dbc),
        stmt: Arc::clone(stmt),
        statement_id,
        query,
        bindings,
        parameters,
        parameter_warning: warning,
        array,
    })
}

/// The shared inputs of an execute request.
struct ExecuteCall<'a> {
    dbc: &'a handles::Connection,
    stmt: &'a handles::Statement,
    statement_id: handles::StmtId,
    bindings: &'a [(usize, ParameterBinding)],
    parameters: Vec<flex_odbc_proto::Parameter>,
    parameter_warning: Option<&'static str>,
    array: Option<&'a array::ArrayExecution>,
}

/// The statement and request context for installing a successful execute.
#[derive(Clone, Copy)]
struct ExecuteInstall<'a> {
    stmt: &'a handles::Statement,
    bindings: &'a [(usize, ParameterBinding)],
    static_cursor: bool,
    row_limit: usize,
    parameter_warning: Option<&'static str>,
    direct_query: Option<&'a str>,
}

/// Install a successful execute reply's result, row count, and output
/// parameters.
fn install_execute_success(
    install: &ExecuteInstall<'_>,
    operation: &mut flex_odbc_proto::OperationResponse,
    fallback: SQLLEN,
) -> SQLRETURN {
    let ExecuteInstall {
        stmt,
        bindings,
        static_cursor,
        row_limit,
        parameter_warning,
        direct_query,
    } = *install;
    let return_code = handle_operation(stmt.diags(), operation);
    let Some(row_count) = reply_row_count(stmt, operation, fallback) else {
        return SQL_ERROR;
    };
    let has_result = operation.page.is_some();
    let result = operation.result.take().unwrap_or_default();
    // A successful statement without a page has no result set.
    if let Some(page) = operation.page.take() {
        // The IRD is the host's column-metadata source and is materialized
        // from the result the sidecar returned.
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
    // The statement is now in the executed state even when it produced no
    // result set.
    stmt.mark_executed(row_count);
    if let Some(query) = direct_query {
        stmt.mark_direct_executed(query.to_string());
    }
    let pending = collect_streamed_parameters(bindings, &operation.output_parameters);
    if !pending.is_empty() {
        // Bound output write-back is deferred until each set's final streamed
        // SQLParamData. A result set or warning takes precedence over the
        // streamed phase, which SQLMoreResults activates after the batch is
        // drained.
        let warning = return_code == SQL_SUCCESS_WITH_INFO || parameter_warning.is_some();
        let active = !has_result && !warning;
        stmt.install_streamed_outputs(
            vec![handles::StreamedSet {
                parameters: pending,
                current: None,
                completed: false,
                bound_bindings: bindings.to_vec(),
                bound_outputs: operation.output_parameters.clone(),
            }],
            active,
        );
        if active {
            stmt.diags().record_return(SQL_PARAM_DATA_AVAILABLE);
            return SQL_PARAM_DATA_AVAILABLE;
        }
        if let Some(state) = parameter_warning {
            stmt.diags().push(
                Severity::Warning,
                state,
                0,
                conversion_warning_message(state),
            );
            return SQL_SUCCESS_WITH_INFO;
        }
        return return_code;
    }
    stmt.install_streamed_outputs(Vec::new(), false);
    // SAFETY: every binding in the snapshot was validated at bind time; the C
    // value and indicator pointers it stores remain the caller's until the
    // statement is freed or rebound, and the FFI adapter holds the statement
    // for this write.
    let output_warning =
        match unsafe { parameter::write_output_parameters(bindings, &operation.output_parameters) }
        {
            Ok(warning) => warning,
            Err(error) => {
                stmt.diags().set(error.sql_state, 0, error.message);
                return SQL_ERROR;
            }
        };
    if let Some(state) = output_warning {
        stmt.diags().push(
            Severity::Warning,
            state,
            0,
            conversion_warning_message(state),
        );
        return SQL_SUCCESS_WITH_INFO;
    }
    if let Some(state) = parameter_warning {
        stmt.diags().push(
            Severity::Warning,
            state,
            0,
            conversion_warning_message(state),
        );
        return SQL_SUCCESS_WITH_INFO;
    }
    return_code
}

/// Build the pending streamed output parameters for one set, in ascending
/// parameter order. An absent output record is skipped; an explicit NULL cell
/// stays available; a streamed binding with both pointers null discards its
/// value.
pub(super) fn collect_streamed_parameters(
    bindings: &[(usize, ParameterBinding)],
    outputs: &[flex_odbc_proto::OutputParameter],
) -> Vec<handles::StreamedParameter> {
    let mut pending = Vec::new();
    for output in outputs {
        let Ok(number) = usize::try_from(output.number) else {
            continue;
        };
        let Some((_, binding)) = bindings.iter().find(|(bound, _)| *bound == number) else {
            continue;
        };
        if !parameter::is_streamed_kind(binding.parameter_kind) {
            continue;
        }
        if binding.value == 0 && binding.indicator == 0 {
            continue;
        }
        if pending
            .iter()
            .any(|param: &handles::StreamedParameter| param.number == number)
        {
            continue;
        }
        pending.push(handles::StreamedParameter {
            number,
            token: binding.value,
            value_type: binding.value_type,
            parameter_type: binding.parameter_type,
            decimal_digits: binding.decimal_digits,
            value: output.value.clone().map(Into::into),
            read_state: None,
        });
    }
    pending.sort_by_key(|param| param.number);
    pending
}

/// Send an `exec_direct` request and install or map its reply.
fn run_exec_direct(call: ExecuteCall<'_>, query: String) -> SQLRETURN {
    let ExecuteCall {
        dbc,
        stmt,
        statement_id,
        bindings,
        parameters,
        parameter_warning,
        array,
    } = call;
    let env = dbc.env().clone();

    // An output-capable binding needs a sidecar that returns output values;
    // reject before any execute frame.
    let has_output = bindings
        .iter()
        .any(|(_, binding)| parameter::requires_output_capability(binding));
    if has_output && !dbc.capabilities().supports_output_parameters {
        stmt.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: the sidecar does not support output parameters",
        );
        return SQL_ERROR;
    }

    // A new execution replaces the previous result and prepared state, and
    // replaces any open cursor as a close followed by a new open: the
    // requested attribute values are reinstated so the new cursor installs
    // from the application's request. A request failure leaves the statement
    // idle; a validation failure leaves the previous state unchanged.
    stmt.begin_exec_direct(dbc.capabilities().supports_static_cursor);
    let executing = stmt.begin_executing_guard();

    let static_cursor = static_cursor_requested(&env, stmt);
    let row_limit = stmt.attributes().max_rows();
    // Retain the original text (before parameter substitution on the sidecar)
    // so `SQLDescribeParam` can parse its markers while the cursor is live.
    let direct_query = query.clone();
    let query_deadline = stmt.attributes().query_timeout();
    match env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::ExecDirect(ExecDirectRequest {
                connection_id,
                statement_id: WireStmtId::from(statement_id).get(),
                // The host drives bulk reads with a bounded page size.
                max_rows: stmt.page_rows(),
                max_bytes: HOST_PAGE_BYTES,
                query,
                parameters,
                static_cursor,
                row_limit: row_limit as u64,
            })
        },
        query_deadline,
    ) {
        Ok(response::Body::Operation(mut operation)) => {
            executing.finish();
            if let Some(execution) = &array {
                return array::handle_array_reply(
                    array::ArrayReply {
                        dbc,
                        env: &env,
                        stmt,
                        execution,
                        bindings,
                        direct_query: Some(&direct_query),
                        prepared: false,
                        static_cursor,
                        row_limit,
                        parameter_warning,
                    },
                    &mut operation,
                );
            }
            if !operation.parameter_rows.is_empty() {
                stmt.diags().set(
                    SqlState::GeneralError,
                    0,
                    "The sidecar returned parameter_rows for a non-array execute",
                );
                return SQL_ERROR;
            }
            if operation_succeeded(&operation) {
                // The row count is fixed when the result is installed: a searched
                // DML reports its affected rows, an empty initial page is a
                // zero-row result set, and every other successful execute (a
                // non-empty result set or a non-query with no page) reports "not
                // available".
                let fallback = match operation.page.as_ref() {
                    Some(page) if page.rows.is_empty() && !page.has_more => 0,
                    _ => handles::UNKNOWN_ROW_COUNT,
                };
                return install_execute_success(
                    &ExecuteInstall {
                        stmt,
                        bindings,
                        static_cursor,
                        row_limit,
                        parameter_warning,
                        direct_query: Some(&direct_query),
                    },
                    &mut operation,
                    fallback,
                );
            }
            if operation_status(&operation) == OperationStatus::NoData {
                // SQL_NO_DATA posts no diagnostic. The execution state and
                // result/IRD were already reset before the request, so the
                // statement is executed with no result set; a searched DML
                // reports its affected rows (normally zero for the captured
                // no-row update and delete).
                let Some(row_count) = reply_row_count(stmt, &operation, 0) else {
                    return SQL_ERROR;
                };
                stmt.mark_executed(row_count);
                stmt.mark_direct_executed(direct_query);
                return finish_dbc(stmt.diags(), &env, dbc, Ok(SqlOk::NoData));
            }
            handle_statement_operation(stmt, &operation)
        }
        Ok(_) => {
            executing.finish();
            stmt.diags()
                .unexpected_reply(SqlState::GeneralError, "exec_direct");
            SQL_ERROR
        }
        Err(error) => {
            executing.finish();
            finish_dbc(
                stmt.diags(),
                &env,
                dbc,
                Err(request_failure(
                    error,
                    SqlState::TimeoutExpired,
                    SqlState::CommunicationLinkFailure,
                    "",
                )),
            )
        }
    }
}

/// Run a prepared direct-execute command's request step.
fn run_exec_direct_command(command: ExecDirectCommand) -> SQLRETURN {
    let ExecDirectCommand {
        dbc,
        stmt,
        statement_id,
        query,
        bindings,
        parameters,
        parameter_warning,
        array,
    } = command;
    run_exec_direct(
        ExecuteCall {
            dbc: &dbc,
            stmt: &stmt,
            statement_id,
            bindings: &bindings,
            parameters,
            parameter_warning,
            array: array.as_ref(),
        },
        query,
    )
}

/// The `22018` error for statement text that is not valid in the active code
/// page or contains a lone surrogate.
pub(super) fn invalid_statement_encoding() -> OdbcError {
    OdbcError::new(
        SqlState::InvalidCharacterValueForCast,
        0,
        "Invalid character value for cast specification",
    )
}

/// Whether the host forwards raw SQL text for this connection's sidecar.
///
/// A sidecar that advertises `supports_raw_sql` opts out of host rewrites and
/// the translator; a missing or host-only environment keeps the normalized
/// default.
fn statement_mode(dbc: &handles::Connection) -> Mode {
    if dbc.supports_raw_sql() {
        Mode::Raw
    } else {
        Mode::Normalized
    }
}

/// Normalize ANSI statement text, returning `22018` on invalid `CP_ACP` bytes.
///
/// The strict decode and the `22018` validation run in `Mode::Raw` too.
fn normalize_ansi_statement(
    normalizer: &Normalizer,
    bytes: &[u8],
    mode: Mode,
) -> Result<String, OdbcError> {
    normalizer
        .normalize_ansi(bytes, mode)
        .ok_or_else(invalid_statement_encoding)
}

/// Normalize wide statement units and convert to a `String`, returning `22018`
/// on a lone surrogate in both modes.
pub(super) fn normalize_wide_statement(
    normalizer: &Normalizer,
    units: &[u16],
    mode: Mode,
) -> Result<String, OdbcError> {
    let normalized = normalizer.normalize_units(units, mode);
    String::from_utf16(&normalized).map_err(|_| invalid_statement_encoding())
}

/// Resolve the statement and run every pre-request validation that precedes a
/// read of the caller's statement text.
///
/// The handle/connection check, the active phase gate (`SQL_NEED_DATA` and the
/// streamed-parameter phase), the null-pointer and length checks, and (for
/// `SQLPrepare`/`SQLPrepareW`) the open-cursor gate all run before the text
/// buffer is read, so a pre-request error returns synchronously without
/// dereferencing the pointer. Returns the resolved context when the caller may
/// read the text buffer.
fn validate_statement_text(
    statement_handle: SQLHSTMT,
    text_is_null: bool,
    text_length: SQLINTEGER,
    open_cursor_gate: bool,
) -> Result<StmtCtx, SQLRETURN> {
    let ctx = StmtCtx::resolve_connected(statement_handle)?;
    clear_statement_diags(&ctx.stmt);
    if let Some(return_code) = active_phase_gate(&ctx.stmt) {
        return Err(return_code);
    }
    if text_is_null {
        ctx.stmt.diags().set(
            SqlState::InvalidUseOfNullPointer,
            0,
            "Invalid use of null pointer",
        );
        return Err(SQL_ERROR);
    }
    if text_length <= 0 && text_length != SQL_NTS as SQLINTEGER {
        ctx.stmt.diags().invalid_length();
        return Err(SQL_ERROR);
    }
    if open_cursor_gate && ctx.stmt.ensure_no_open_cursor() != SQL_SUCCESS {
        return Err(SQL_ERROR);
    }
    Ok(ctx)
}

/// Map a statement-text reader error: over-cap text is `HY000`, and any other
/// invalid length is `HY090`.
fn statement_text_error(stmt: &handles::Statement, error: DriverError) -> SQLRETURN {
    match error {
        DriverError::StringTooLong => {
            stmt.diags().set(
                SqlState::GeneralError,
                0,
                "Statement text exceeds the maximum allowed length",
            );
            SQL_ERROR
        }
        DriverError::InvalidLength(_) => {
            stmt.diags().invalid_length_detail(error);
            SQL_ERROR
        }
        // The statement-text readers return only length errors; a lone
        // surrogate is rejected later by `normalize_wide_statement`.
        DriverError::InvalidUtf16 => {
            unreachable!("statement text readers return only length errors")
        }
    }
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLExecDirect(
    statement_handle: SQLHSTMT,
    statement_text: *mut SQLCHAR,
    text_length: SQLINTEGER,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLExecDirect",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let ctx = match validate_statement_text(
                    statement_handle,
                    statement_text.is_null(),
                    text_length,
                    false,
                ) {
                    Ok(ctx) => ctx,
                    Err(return_code) => return return_code,
                };

                // SAFETY: the caller guarantees the buffer is readable for
                // `text_length` bytes, or NUL-terminated for SQL_NTS.
                let bytes = match unsafe { read_statement_bytes(statement_text, text_length) } {
                    Ok(bytes) => bytes,
                    Err(error) => return statement_text_error(&ctx.stmt, error),
                };
                crate::trace::note_text("statement_text", &crate::platform::decode_ansi(&bytes));
                // Decode the validated CP_ACP bytes strictly and normalize
                // once before the wire (ADR 0017 §2, §7, ADR 0022 §4). Invalid
                // input is `22018` with no request in both modes.
                let query = match normalize_ansi_statement(
                    &ctx.dbc.normalizer(),
                    &bytes,
                    statement_mode(&ctx.dbc),
                ) {
                    Ok(query) => query,
                    Err(error) => return finish_statement_error(&ctx.stmt, &ctx.dbc, error),
                };

                exec_direct(&ctx.dbc, &ctx.stmt, ctx.stmt_id, query)
            })
        },
        move || {
            format!(
                "statement_text={} text_length={text_length}",
                crate::odbc::ffi::trace::statement_ansi_arg(
                    statement_text,
                    text_length,
                    "statement_text"
                )
            )
        },
    )
}

/// `SQLExecDirectW`: the wide form of `SQLExecDirect`.
///
/// `StatementText` arrives as UTF-16LE and `TextLength` counts `SQLWCHAR`
/// (16-bit) units; the decoded `String` goes through the same validation and
/// prepare+execute path as the ANSI entrypoint. A null text pointer is
/// `HY009` before the length check, and a length that is zero or negative other
/// than `SQL_NTS` is `HY090`. There are no output arguments.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLExecDirectW(
    statement_handle: SQLHSTMT,
    statement_text: *mut SQLWCHAR,
    text_length: SQLINTEGER,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLExecDirectW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let ctx = match validate_statement_text(
                    statement_handle,
                    statement_text.is_null(),
                    text_length,
                    false,
                ) {
                    Ok(ctx) => ctx,
                    Err(return_code) => return return_code,
                };

                // SAFETY: the caller guarantees the buffer is readable for
                // `text_length` units, or NUL-terminated for SQL_NTS.
                let units = match unsafe { read_statement_wide_units(statement_text, text_length) }
                {
                    Ok(units) => units,
                    Err(error) => return statement_text_error(&ctx.stmt, error),
                };
                crate::trace::note_text("statement_text", &String::from_utf16_lossy(&units));
                // Normalize the validated code units and convert strictly to
                // UTF-8 (ADR 0017 §2, §7, ADR 0022 §4). A lone surrogate is
                // `22018` with no request in both modes.
                let query = match normalize_wide_statement(
                    &ctx.dbc.normalizer(),
                    &units,
                    statement_mode(&ctx.dbc),
                ) {
                    Ok(query) => query,
                    Err(error) => return finish_statement_error(&ctx.stmt, &ctx.dbc, error),
                };

                exec_direct_async(
                    EntryFunction::SqlExecDirectW,
                    &ctx.dbc,
                    &ctx.stmt,
                    ctx.stmt_id,
                    query,
                )
            })
        },
        move || {
            format!(
                "statement_text={} text_length={text_length}",
                crate::odbc::ffi::trace::statement_wide_arg(
                    statement_text,
                    text_length,
                    "statement_text"
                )
            )
        },
    )
}

/// Owned inputs for the `prepare` request step.
struct PrepareCommand {
    dbc: Arc<handles::Connection>,
    stmt: Arc<handles::Statement>,
    statement_id: handles::StmtId,
    query: String,
}

/// Request step for `SQLPrepare` and `SQLPrepareW`.
fn run_prepare(command: PrepareCommand) -> SQLRETURN {
    let PrepareCommand {
        dbc,
        stmt,
        statement_id,
        query,
    } = command;
    prepare(&dbc, &stmt, statement_id, query)
}

/// Validate, command-build, and either start the async worker or run the
/// `prepare` request inline.
fn prepare_async(
    function: EntryFunction,
    dbc: &Arc<handles::Connection>,
    stmt: &Arc<handles::Statement>,
    statement_id: handles::StmtId,
    query: String,
) -> SQLRETURN {
    let command = PrepareCommand {
        dbc: Arc::clone(dbc),
        stmt: Arc::clone(stmt),
        statement_id,
        query,
    };
    crate::odbc::async_exec::run_or_start(function, stmt, command, run_prepare)
}

/// Shared prepare request path behind `SQLPrepare` and `SQLPrepareW`.
///
/// The caller has already validated the handle, the connection state, the text
/// pointer, the length, and the open-cursor gate, and decoded the text to
/// `query`. This resolves the environment, resets the execution and prepared
/// state, sends the `prepare` request, and installs or maps the reply.
fn prepare(
    dbc: &handles::Connection,
    stmt: &handles::Statement,
    statement_id: handles::StmtId,
    query: String,
) -> SQLRETURN {
    let env = dbc.env().clone();

    // A new prepare replaces the previous prepared query and any result
    // state. A request failure leaves the statement idle; a validation
    // failure leaves the previous state unchanged.
    stmt.reset_execution();
    stmt.clear_prepared();
    stmt.ird().clear_records();
    let preparing = stmt.begin_preparing_guard();

    let query_deadline = stmt.attributes().query_timeout();
    match env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::Prepare(PrepareRequest {
                connection_id,
                statement_id: WireStmtId::from(statement_id).get(),
                query: query.clone(),
            })
        },
        query_deadline,
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            preparing.finish();
            // A SUCCESS_WITH_INFO reply installs its payload exactly like
            // SUCCESS and then returns the warning code with its diagnostic.
            let return_code = handle_operation(stmt.diags(), &operation);
            let result = operation.result.unwrap_or_default();
            // The IRD is the host's column-metadata source; a non-query or
            // an unknown statement returns no result and therefore no
            // columns. Server-side validation stays deferred to execute.
            // The columns are retained so a later cursor close restores
            // the prepared IRD. A malformed nullability or detail installs
            // nothing.
            let columns: Vec<crate::odbc::domain::Column> =
                result.columns.into_iter().map(Into::into).collect();
            if let Err(error) = stmt.ird().materialize(&columns) {
                stmt.diags().set(SqlState::GeneralError, 0, error.message());
                return SQL_ERROR;
            }
            stmt.mark_prepared(query, columns);
            return_code
        }
        Ok(response::Body::Operation(operation)) => {
            preparing.finish();
            handle_statement_operation(stmt, &operation)
        }
        Ok(_) => {
            preparing.finish();
            stmt.diags()
                .unexpected_reply(SqlState::GeneralError, "prepare");
            SQL_ERROR
        }
        Err(error) => {
            preparing.finish();
            finish_dbc(
                stmt.diags(),
                &env,
                dbc,
                Err(request_failure(
                    error,
                    SqlState::TimeoutExpired,
                    SqlState::CommunicationLinkFailure,
                    "",
                )),
            )
        }
    }
}

/// Prepare a statement for later execution, installing the result metadata the
/// sidecar returns.
///
/// The handle and connection are validated like `SQLExecDirect`: a stale token
/// or a disconnected connection is `SQL_INVALID_HANDLE`, a null `StatementText`
/// is `SQL_ERROR`/`HY009`, and a `TextLength` that is zero or negative other
/// than `SQL_NTS` is `SQL_ERROR`/`HY090`. A positive explicit length selects
/// that prefix of the text. An open cursor on the statement is
/// `SQL_ERROR`/`24000` before any request: the application must close the
/// cursor before preparing again. Otherwise a successful prepare replaces the
/// prior query and execution state (but not the ARD bindings) with the query
/// and its IRD; it opens no cursor and caches no row count.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLPrepare(
    statement_handle: SQLHSTMT,
    statement_text: *mut SQLCHAR,
    text_length: SQLINTEGER,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLPrepare",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let ctx = match validate_statement_text(
                    statement_handle,
                    statement_text.is_null(),
                    text_length,
                    true,
                ) {
                    Ok(ctx) => ctx,
                    Err(return_code) => return return_code,
                };
                // SAFETY: the caller guarantees the buffer is readable for
                // `text_length` bytes, or NUL-terminated for SQL_NTS.
                let bytes = match unsafe { read_statement_bytes(statement_text, text_length) } {
                    Ok(bytes) => bytes,
                    Err(error) => return statement_text_error(&ctx.stmt, error),
                };
                crate::trace::note_text("statement_text", &crate::platform::decode_ansi(&bytes));

                // Decode the validated CP_ACP bytes strictly and normalize once
                // before the wire (ADR 0017 §2, §7, ADR 0022 §4). Invalid input
                // is `22018` with no request in both modes.
                let query = match normalize_ansi_statement(
                    &ctx.dbc.normalizer(),
                    &bytes,
                    statement_mode(&ctx.dbc),
                ) {
                    Ok(query) => query,
                    Err(error) => return finish_statement_error(&ctx.stmt, &ctx.dbc, error),
                };

                prepare_async(
                    EntryFunction::SqlPrepare,
                    &ctx.dbc,
                    &ctx.stmt,
                    ctx.stmt_id,
                    query,
                )
            })
        },
        move || {
            format!(
                "statement_text={} text_length={text_length}",
                crate::odbc::ffi::trace::statement_ansi_arg(
                    statement_text,
                    text_length,
                    "statement_text"
                )
            )
        },
    )
}

/// `SQLPrepareW`: the wide form of `SQLPrepare`.
///
/// `StatementText` arrives as UTF-16LE and `TextLength` counts `SQLWCHAR`
/// (16-bit) units; the decoded `String` goes through the same validation and
/// prepare path as the ANSI entrypoint. A null text pointer is `HY009` before
/// the length check, and a length that is zero or negative other than
/// `SQL_NTS` is `HY090`. An open cursor is `24000` before any request, and a
/// successful prepare installs the IRD without opening a cursor or caching a
/// row count. There are no output arguments.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLPrepareW(
    statement_handle: SQLHSTMT,
    statement_text: *mut SQLWCHAR,
    text_length: SQLINTEGER,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLPrepareW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let ctx = match validate_statement_text(
                    statement_handle,
                    statement_text.is_null(),
                    text_length,
                    true,
                ) {
                    Ok(ctx) => ctx,
                    Err(return_code) => return return_code,
                };
                // SAFETY: the caller guarantees the buffer is readable for
                // `text_length` units, or NUL-terminated for SQL_NTS.
                let units = match unsafe { read_statement_wide_units(statement_text, text_length) }
                {
                    Ok(units) => units,
                    Err(error) => return statement_text_error(&ctx.stmt, error),
                };
                crate::trace::note_text("statement_text", &String::from_utf16_lossy(&units));

                // Normalize the validated code units and convert strictly to
                // UTF-8 (ADR 0017 §2, §7, ADR 0022 §4). A lone surrogate is
                // `22018` with no request in both modes.
                let query = match normalize_wide_statement(
                    &ctx.dbc.normalizer(),
                    &units,
                    statement_mode(&ctx.dbc),
                ) {
                    Ok(query) => query,
                    Err(error) => return finish_statement_error(&ctx.stmt, &ctx.dbc, error),
                };

                prepare_async(
                    EntryFunction::SqlPrepareW,
                    &ctx.dbc,
                    &ctx.stmt,
                    ctx.stmt_id,
                    query,
                )
            })
        },
        move || {
            format!(
                "statement_text={} text_length={text_length}",
                crate::odbc::ffi::trace::statement_wide_arg(
                    statement_text,
                    text_length,
                    "statement_text"
                )
            )
        },
    )
}

/// Convert one sidecar parameter record into the descriptor's domain type.
///
/// Returns `None` when the record cannot be an ODBC parameter description: an
/// unknown SQL type, a negative or oversized decimal-digit count, an
/// unrepresentable column size, or a nullability outside `SQL_NO_NULLS`,
/// `SQL_NULLABLE`, and `SQL_NULLABLE_UNKNOWN`. Such a reply is malformed.
fn parameter_metadata(parameter: flex_odbc_proto::ParameterMetadata) -> Option<ParameterMetadata> {
    let data_type = SQLSMALLINT::try_from(parameter.data_type).ok()?;
    if !is_known_sql_type(data_type) {
        return None;
    }
    let column_size = SQLLEN::try_from(parameter.column_size).ok()?;
    let decimal_digits = SQLSMALLINT::try_from(parameter.decimal_digits).ok()?;
    if decimal_digits < 0 {
        return None;
    }
    let nullable = SQLSMALLINT::try_from(parameter.nullable).ok()?;
    if !matches!(nullable, SQL_NO_NULLS | SQL_NULLABLE | SQL_NULLABLE_UNKNOWN) {
        return None;
    }
    Some(ParameterMetadata {
        data_type,
        column_size,
        decimal_digits: SQLLEN::from(decimal_digits),
        nullable,
    })
}

/// Execute the statement prepared by `SQLPrepare`.
///
/// The handle and connection are validated like `SQLExecDirect`: a stale token
/// or a disconnected connection is `SQL_INVALID_HANDLE`. A statement that has
/// not been prepared (a `SQLExecDirect` handle or a failed prepare) is
/// `SQL_ERROR`/`HY010`, and an open cursor is `SQL_ERROR`/`24000`; both are
/// checked before any request so direct-FFI callers see the Driver Manager's
/// sequencing rules. The request re-runs the query the sidecar stored at
/// prepare; a successful reply installs the result and first page like
/// `SQLExecDirect` while keeping the prepared state, so the statement can be
/// executed again after its cursor is closed. The row count is fixed at
/// execute: `0` for an empty initial page and for a prepared non-query with no
/// page, and `-1` otherwise. A sidecar failure is mapped from the operation
/// reply, an unexpected response is `HY000`, and a transport failure is
/// `08S01` with the sidecar shut down.
/// The synchronous inputs of a prepared `execute` request.
struct ExecuteCommand {
    dbc: Arc<handles::Connection>,
    stmt: Arc<handles::Statement>,
    statement_id: handles::StmtId,
    bindings: Vec<(usize, ParameterBinding)>,
    parameters: Vec<flex_odbc_proto::Parameter>,
    parameter_warning: Option<&'static str>,
    array: Option<array::ArrayExecution>,
}

/// Run a prepared execute command's request step.
fn run_execute_command(command: ExecuteCommand) -> SQLRETURN {
    let ExecuteCommand {
        dbc,
        stmt,
        statement_id,
        bindings,
        parameters,
        parameter_warning,
        array,
    } = command;
    run_execute(ExecuteCall {
        dbc: &dbc,
        stmt: &stmt,
        statement_id,
        bindings: &bindings,
        parameters,
        parameter_warning,
        array: array.as_ref(),
    })
}

/// Validate the prepared execute and materialize its parameters without
/// sending the request.
fn prepare_execute(
    dbc: &Arc<handles::Connection>,
    stmt: &Arc<handles::Statement>,
    statement_id: handles::StmtId,
) -> Result<ExecuteCommand, SQLRETURN> {
    let env = dbc.env().clone();

    // Snapshot the APD before resetting execution state: a conversion
    // failure is a validation failure and leaves the previous state alone.
    let apd = stmt.effective_apd();
    let ipd = stmt.ipd();
    let bindings = apd.bound_parameters();
    // A descriptor-set array size above one with a bound parameter requires
    // the sidecar's parameter-array capability; with no bound parameter the
    // size is ignored (ADR 0029).
    let array = array::array_execution(stmt, &apd, ipd, &bindings, dbc)?;
    // The streamed-kind rules run before the output-capability check and
    // the data-at-execution path: a kind-8 input bound buffer is 07007.
    // SAFETY: SQLBindParameter requires the application buffers to remain
    // valid until the statement is executed.
    if let Err(error) = unsafe { parameter::validate_streamed_parameters(&bindings) } {
        stmt.diags().set(error.sql_state, 0, error.message);
        return Err(SQL_ERROR);
    }
    // Fewer bound parameters than markers is 07002 before the data-at-execution
    // branch and before any value conversion or request.
    let prepared_query = stmt.prepared_query();
    if let Some(return_code) = check_bound_parameter_count(
        dbc,
        stmt,
        prepared_query.as_deref(),
        &bindings,
        array.as_ref(),
    ) {
        return Err(return_code);
    }
    let has_output = bindings
        .iter()
        .any(|(_, binding)| parameter::requires_output_capability(binding));
    let data_at_execution = array::data_at_execution_targets(&bindings, array.as_ref());
    if !data_at_execution.is_empty() {
        return Err(begin_data_at_execution(
            NeedDataSetup {
                dbc,
                env: &env,
                stmt,
                bindings,
                array: array.as_ref(),
                has_output,
                data_at_execution,
            },
            handles::DataAtExecutionTarget::Prepared,
        ));
    }

    // The execute request carries no query text; reserve the envelope and
    // fixed fields in the parameter budget.
    let reserve = parameter_reserve(request::Body::Execute(ExecuteRequest {
        connection_id: dbc.connection_id().get(),
        statement_id: WireStmtId::from(statement_id).get(),
        max_rows: stmt.page_rows(),
        max_bytes: HOST_PAGE_BYTES,
        parameters: Vec::new(),
        static_cursor: static_cursor_requested(&env, stmt),
        row_limit: stmt.attributes().max_rows() as u64,
    }));

    let (parameters, warning) = if let Some(execution) = &array {
        if execution.proceeded.is_empty() {
            return Err(array::finish_all_ignored(dbc, &env, stmt, execution, None));
        }
        let values = array::materialize_array(
            stmt,
            &bindings,
            execution,
            None,
            dbc.capabilities().supports_wide_decimal,
            reserve,
        )?;
        (values.parameters, values.warning)
    } else {
        // SAFETY: SQLBindParameter requires the application buffers to
        // remain valid until the statement is executed.
        let values = match unsafe {
            parameter::parameter_values_with_capabilities(
                &bindings,
                dbc.capabilities().supports_wide_decimal,
                reserve,
            )
        } {
            Ok(values) => values,
            Err(error) => {
                stmt.diags().set(error.sql_state, 0, error.message);
                return Err(SQL_ERROR);
            }
        };
        (values.parameters, values.warning)
    };

    // An output-capable binding needs a sidecar that returns output values;
    // reject before any execute frame and before a worker starts.
    if has_output && !dbc.capabilities().supports_output_parameters {
        stmt.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: the sidecar does not support output parameters",
        );
        return Err(SQL_ERROR);
    }

    Ok(ExecuteCommand {
        dbc: Arc::clone(dbc),
        stmt: Arc::clone(stmt),
        statement_id,
        bindings,
        parameters,
        parameter_warning: warning,
        array,
    })
}

/// Validate, command-build, and either start the async worker or run the
/// prepared execute request inline.
fn execute(
    dbc: &Arc<handles::Connection>,
    stmt: &Arc<handles::Statement>,
    statement_id: handles::StmtId,
) -> SQLRETURN {
    if let Some(return_code) = active_phase_gate(stmt) {
        return return_code;
    }

    // The reference requires a successful prepare; the check comes before
    // the cursor check so a directly executed SELECT (which has an open
    // cursor but no prepared query) reports HY010, as captured.
    if !stmt.is_prepared() {
        stmt.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: the statement has not been prepared",
        );
        return SQL_ERROR;
    }

    // A SELECT's cursor must be closed before it is executed again; a
    // non-query opens no cursor, so a second execute is not this path.
    if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
        return SQL_ERROR;
    }

    match prepare_execute(dbc, stmt, statement_id) {
        Ok(command) => crate::odbc::async_exec::run_or_start(
            EntryFunction::SqlExecute,
            stmt,
            command,
            run_execute_command,
        ),
        Err(return_code) => return_code,
    }
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLExecute(statement_handle: SQLHSTMT) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLExecute",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(StmtCtx { stmt_id, stmt, dbc }) =
                    StmtCtx::resolve_connected(statement_handle)
                else {
                    return SQL_INVALID_HANDLE;
                };
                clear_statement_diags(&stmt);
                execute(&dbc, &stmt, stmt_id)
            })
        },
        String::new,
    )
}

/// Send an `execute` request and install or map its reply.
fn run_execute(call: ExecuteCall<'_>) -> SQLRETURN {
    let ExecuteCall {
        dbc,
        stmt,
        statement_id,
        bindings,
        parameters,
        parameter_warning,
        array,
    } = call;
    let env = dbc.env().clone();

    // An output-capable binding needs a sidecar that returns output values;
    // reject before any execute frame.
    let has_output = bindings
        .iter()
        .any(|(_, binding)| parameter::requires_output_capability(binding));
    if has_output && !dbc.capabilities().supports_output_parameters {
        stmt.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: the sidecar does not support output parameters",
        );
        return SQL_ERROR;
    }

    // A new execution clears the previous execution state but keeps the
    // prepared query and its IRD, so the statement stays re-executable.
    stmt.reset_execution();
    let executing = stmt.begin_executing_guard();

    let static_cursor = static_cursor_requested(&env, stmt);
    let row_limit = stmt.attributes().max_rows();
    let query_deadline = stmt.attributes().query_timeout();
    match env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::Execute(ExecuteRequest {
                connection_id,
                statement_id: WireStmtId::from(statement_id).get(),
                // The host drives bulk reads with a bounded page size.
                max_rows: stmt.page_rows(),
                max_bytes: HOST_PAGE_BYTES,
                parameters,
                static_cursor,
                row_limit: row_limit as u64,
            })
        },
        query_deadline,
    ) {
        Ok(response::Body::Operation(mut operation)) => {
            executing.finish();
            if let Some(execution) = &array {
                return array::handle_array_reply(
                    array::ArrayReply {
                        dbc,
                        env: &env,
                        stmt,
                        execution,
                        bindings,
                        direct_query: None,
                        prepared: true,
                        static_cursor,
                        row_limit,
                        parameter_warning,
                    },
                    &mut operation,
                );
            }
            if !operation.parameter_rows.is_empty() {
                stmt.diags().set(
                    SqlState::GeneralError,
                    0,
                    "The sidecar returned parameter_rows for a non-array execute",
                );
                return SQL_ERROR;
            }
            if operation_succeeded(&operation) {
                // The row count is fixed when the result is installed: a
                // searched DML reports its affected rows, an empty initial page
                // is a zero-row result set, a prepared non-query with no page
                // is 0 (the captured prepared path differs from SQLExecDirect's
                // -1), and every other successful execute reports "not
                // available".
                let fallback = match operation.page.as_ref() {
                    Some(page) if page.rows.is_empty() && !page.has_more => 0,
                    Some(_) => handles::UNKNOWN_ROW_COUNT,
                    None => 0,
                };
                return install_execute_success(
                    &ExecuteInstall {
                        stmt,
                        bindings,
                        static_cursor,
                        row_limit,
                        parameter_warning,
                        direct_query: None,
                    },
                    &mut operation,
                    fallback,
                );
            }
            if operation_status(&operation) == OperationStatus::NoData {
                // SQL_NO_DATA posts no diagnostic. The prepared state is
                // retained; the statement is executed with no result set and a
                // searched DML's affected rows (or 0 when the reply has none).
                let Some(row_count) = reply_row_count(stmt, &operation, 0) else {
                    return SQL_ERROR;
                };
                stmt.mark_executed(row_count);
                return finish_dbc(stmt.diags(), &env, dbc, Ok(SqlOk::NoData));
            }
            handle_statement_operation(stmt, &operation)
        }
        Ok(_) => {
            executing.finish();
            stmt.diags()
                .unexpected_reply(SqlState::GeneralError, "execute");
            SQL_ERROR
        }
        Err(error) => {
            executing.finish();
            finish_dbc(
                stmt.diags(),
                &env,
                dbc,
                Err(request_failure(
                    error,
                    SqlState::TimeoutExpired,
                    SqlState::CommunicationLinkFailure,
                    "",
                )),
            )
        }
    }
}

/// `SQLParamData`: report the next data-at-execution parameter's token, or run
/// the statement after the last value arrives.
///
/// The handle and connection are validated like the other statement calls. A
/// call with no active data-at-execution session is `SQL_ERROR`/`HY010`; a null
/// `ValuePtrPtr` while the session is active is `SQL_ERROR`/`HY009`. Each
/// `SQL_NEED_DATA` return writes the bound `ParameterValuePtr` token in
/// ascending parameter order. The call after the last value was supplied builds
/// the parameter snapshot from the assembled chunks and runs the direct or
/// prepared execution path, returning its code (`SQL_NO_DATA` for a zero-row
/// searched DML). The session is cleared whether that execution succeeds or
/// fails.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLParamData(
    statement_handle: SQLHSTMT,
    value_ptr_ptr: *mut SQLPOINTER,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLParamData",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(StmtCtx { stmt_id, stmt, dbc }) =
                    StmtCtx::resolve_connected(statement_handle)
                else {
                    return SQL_INVALID_HANDLE;
                };
                clear_statement_diags(&stmt);

                // A null output pointer is an invalid argument while a value token
                // must be reported; outside the session the sequence error wins.
                if (stmt.has_data_at_execution() || stmt.has_streamed_phase())
                    && value_ptr_ptr.is_null()
                {
                    stmt.diags().set(
                        SqlState::InvalidUseOfNullPointer,
                        0,
                        "Invalid use of null pointer: ValuePtrPtr is null",
                    );
                    return SQL_ERROR;
                }

                // A second `SQLParamData` without an intervening `SQLPutData` is a
                // function sequence error. The final parameter is validated before the
                // session is taken out so a rejected call leaves the need-data state
                // intact.
                let flags = stmt.with_data_at_execution(|dae| {
                    (
                        dae.is_reported(),
                        dae.is_supplied(),
                        dae.is_last_parameter(),
                        dae.is_column_session(),
                    )
                });
                if let Some((reported, supplied, is_last, column_session)) = flags {
                    if reported && !supplied {
                        stmt.diags().set(
                            SqlState::FunctionSequenceError,
                            0,
                            "Function sequence error: SQLParamData was called twice in a row",
                        );
                        return SQL_ERROR;
                    }
                    // A column session defers its conversion and per-row
                    // results to the bulk or SQLSetPos completion path.
                    if reported && supplied && is_last && !column_session {
                        let validation = stmt.with_data_at_execution(|dae| {
                            let wide_decimal = dbc.capabilities().supports_wide_decimal;
                            let reserve =
                                data_at_execution_reserve(&dbc, &stmt, stmt_id, &dae.target);
                            if let Some((array, proceeded)) = dae.array_context() {
                                let assembled = dae.pending_assembled_array_values();
                                // SAFETY: the state machine validated each chunk and
                                // the binding contract keeps the application buffers
                                // valid until execution completes.
                                match unsafe {
                                    parameter::parameter_array_values(
                                        &dae.bindings,
                                        &array,
                                        proceeded,
                                        Some(&assembled),
                                        wide_decimal,
                                        reserve,
                                    )
                                } {
                                    Ok(_) => Ok(()),
                                    Err(error) => Err((error.error, Some((array, error.set)))),
                                }
                            } else {
                                let assembled = dae.pending_assembled_values();
                                // SAFETY: the state machine validated each chunk and
                                // the binding contract keeps the application buffers
                                // valid until execution completes.
                                match unsafe {
                                    parameter::parameter_values_with_data_at_execution(
                                        &dae.bindings,
                                        Some(&assembled),
                                        wide_decimal,
                                        reserve,
                                    )
                                } {
                                    Ok(_) => Ok(()),
                                    Err(error) => Err((error, None)),
                                }
                            }
                        });
                        if let Some(Err((error, array_set))) = validation {
                            if let Some((array, set)) = array_set {
                                array::report_data_at_execution_error(&stmt, &array, set, &error);
                            } else {
                                stmt.diags().set(error.sql_state, 0, error.message);
                            }
                            return SQL_ERROR;
                        }
                    }
                }

                let outcome = stmt.advance_data_at_execution();

                match outcome {
                    None => {
                        if stmt.has_streamed_phase() {
                            // SAFETY: the output pointer was checked non-null
                            // above.
                            return unsafe { streamed_param_data(&stmt, value_ptr_ptr) };
                        }
                        stmt.diags().set(
                            SqlState::FunctionSequenceError,
                            0,
                            "Function sequence error: no SQL_NEED_DATA",
                        );
                        SQL_ERROR
                    }
                    Some(handles::ParamDataOutcome::NeedData(token)) => {
                        // SAFETY: the output pointer was checked non-null above.
                        // Unaligned writes tolerate a buffer that is not naturally aligned.
                        unsafe { value_ptr_ptr.write_unaligned(token as SQLPOINTER) };
                        // For an array execute, the processed pointer is the set
                        // needing data (ADR 0029).
                        if let Some(Some((array, Some(set)))) = stmt.with_data_at_execution(|dae| {
                            dae.array_context()
                                .map(|(array, _)| (array, dae.current_set()))
                        }) {
                            // SAFETY: the processed pointer, when non-null, is
                            // writable.
                            unsafe { array.write_processed(set) };
                        }
                        SQL_NEED_DATA
                    }
                    Some(handles::ParamDataOutcome::Execute(state)) => {
                        finish_data_at_execution(&dbc, &stmt, stmt_id, &state)
                    }
                }
            })
        },
        move || {
            format!(
                "value_ptr_ptr={}",
                crate::odbc::ffi::trace::pointer(value_ptr_ptr)
            )
        },
    )
}

/// Complete one parameter set's streamed outputs: write the deferred bound
/// output parameters (kinds 2/4) and, on the final set, end the phase and
/// close the statement's cursor so a later `SQLMoreResults` is host-local
/// `SQL_NO_DATA`.
fn finish_streamed_outputs(
    stmt: &handles::Statement,
    bindings: &[(usize, ParameterBinding)],
    outputs: &[flex_odbc_proto::OutputParameter],
    last: bool,
) -> SQLRETURN {
    // SAFETY: every binding was validated at bind time and the application's
    // buffers remain valid until execution completes.
    let result = match unsafe { parameter::write_output_parameters(bindings, outputs) } {
        Ok(warning) => warning,
        Err(error) => {
            stmt.diags().set(error.sql_state, 0, error.message);
            if last {
                stmt.discard_streamed();
                stmt.close_cursor();
            }
            return SQL_ERROR;
        }
    };
    let return_code = if let Some(state) = result {
        stmt.diags().push(
            Severity::Warning,
            state,
            0,
            conversion_warning_message(state),
        );
        SQL_SUCCESS_WITH_INFO
    } else {
        SQL_SUCCESS
    };
    if last {
        stmt.discard_streamed();
        stmt.close_cursor();
    }
    return_code
}

/// Advance one streamed-output `SQLParamData` step: report the next token, or
/// complete the phase and write deferred bound outputs.
///
/// # Safety
///
/// `value_ptr_ptr` must be non-null and writable when a token is reported.
unsafe fn streamed_param_data(
    stmt: &handles::Statement,
    value_ptr_ptr: *mut SQLPOINTER,
) -> SQLRETURN {
    match stmt.streamed_param_data_step() {
        handles::StreamedParamDataStep::Token { token, .. } => {
            // SAFETY: the caller guarantees `value_ptr_ptr` is non-null and
            // writable. Unaligned writes tolerate a buffer that is not
            // naturally aligned.
            unsafe { value_ptr_ptr.write_unaligned(token as SQLPOINTER) };
            SQL_PARAM_DATA_AVAILABLE
        }
        handles::StreamedParamDataStep::Complete {
            bindings,
            outputs,
            last,
        } => finish_streamed_outputs(stmt, &bindings, &outputs, last),
        handles::StreamedParamDataStep::SequenceError => {
            stmt.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: no streamed parameter is awaiting SQLParamData",
            );
            SQL_ERROR
        }
    }
}

/// Finish a column data-at-execution session by running the bulk or setpos
/// operation the session retained.
fn complete_column_data_at_execution(
    dbc: &handles::Connection,
    stmt: &handles::Statement,
    statement_id: handles::StmtId,
    completion: &handles::ColumnDaeCompletion,
    assembled: &handles::ColumnDaeValues,
) -> SQLRETURN {
    match completion {
        handles::ColumnDaeCompletion::Bulk { operation } => {
            super::bulk::complete_bulk_operations(stmt, dbc, statement_id, *operation, assembled)
        }
        handles::ColumnDaeCompletion::SetPosAdd {
            row_number,
            lock_type,
        } => super::bulk::complete_set_pos_add_alias(
            stmt,
            dbc,
            statement_id,
            *row_number,
            *lock_type,
            assembled,
        ),
        handles::ColumnDaeCompletion::SetPosMultirow {
            operation,
            position,
            lock_type,
        } => super::bulk::complete_set_pos_multirow(
            stmt,
            dbc,
            statement_id,
            *operation,
            *position,
            *lock_type,
            assembled,
        ),
        handles::ColumnDaeCompletion::SetPosUpdate {
            row_number,
            index,
            absolute,
            lock_type,
        } => super::fetch::complete_set_pos_update(
            stmt,
            dbc,
            statement_id,
            super::fetch::SetPosTarget {
                row_number: *row_number,
                index: *index,
                absolute: *absolute,
                lock_type: *lock_type,
            },
            assembled,
        ),
    }
}

/// Assemble the data-at-execution values into the parameter snapshot and run
/// the statement the session retained.
fn finish_data_at_execution(
    dbc: &handles::Connection,
    stmt: &handles::Statement,
    statement_id: handles::StmtId,
    state: &handles::DataAtExecutionState,
) -> SQLRETURN {
    if let handles::DataAtExecutionTarget::Columns(completion) = &state.target {
        let assembled = state.column_values();
        return complete_column_data_at_execution(dbc, stmt, statement_id, completion, &assembled);
    }
    let wide_decimal = dbc.capabilities().supports_wide_decimal;
    let reserve = data_at_execution_reserve(dbc, stmt, statement_id, &state.target);
    let bindings = &state.bindings;
    if let Some(array) = state.array {
        let execution = array::ArrayExecution {
            array,
            proceeded: state.proceeded.clone(),
        };
        let assembled = state.assembled_array_values();
        // SAFETY: the state machine validated each chunk and the binding
        // contract keeps the remaining application buffers valid until
        // execution completes.
        let values = match unsafe {
            parameter::parameter_array_values(
                bindings,
                &execution.array,
                &execution.proceeded,
                Some(&assembled),
                wide_decimal,
                reserve,
            )
        } {
            Ok(values) => values,
            Err(error) => {
                array::report_data_at_execution_error(
                    stmt,
                    &execution.array,
                    error.set,
                    &error.error,
                );
                return SQL_ERROR;
            }
        };
        return match &state.target {
            handles::DataAtExecutionTarget::Direct(query) => run_exec_direct(
                ExecuteCall {
                    dbc,
                    stmt,
                    statement_id,
                    bindings,
                    parameters: values.parameters,
                    parameter_warning: values.warning,
                    array: Some(&execution),
                },
                query.clone(),
            ),
            handles::DataAtExecutionTarget::Prepared => run_execute(ExecuteCall {
                dbc,
                stmt,
                statement_id,
                bindings,
                parameters: values.parameters,
                parameter_warning: values.warning,
                array: Some(&execution),
            }),
            handles::DataAtExecutionTarget::Columns(_) => {
                unreachable!("column data-at-execution sessions return above")
            }
        };
    }
    let assembled = state.assembled_values();
    // SAFETY: the state machine validated each chunk and the binding contract
    // keeps the remaining application buffers valid until execution completes.
    let values = match unsafe {
        parameter::parameter_values_with_data_at_execution(
            bindings,
            Some(&assembled),
            wide_decimal,
            reserve,
        )
    } {
        Ok(values) => values,
        Err(error) => {
            stmt.diags().set(error.sql_state, 0, error.message);
            return SQL_ERROR;
        }
    };
    match &state.target {
        handles::DataAtExecutionTarget::Direct(query) => run_exec_direct(
            ExecuteCall {
                dbc,
                stmt,
                statement_id,
                bindings,
                parameters: values.parameters,
                parameter_warning: values.warning,
                array: None,
            },
            query.clone(),
        ),
        handles::DataAtExecutionTarget::Prepared => run_execute(ExecuteCall {
            dbc,
            stmt,
            statement_id,
            bindings,
            parameters: values.parameters,
            parameter_warning: values.warning,
            array: None,
        }),
        handles::DataAtExecutionTarget::Columns(_) => {
            unreachable!("column data-at-execution sessions return above")
        }
    }
}

/// The encoded length of the execute request a data-at-execution session will
/// send, used as the parameter budget's fixed skeleton.
fn data_at_execution_reserve(
    dbc: &handles::Connection,
    stmt: &handles::Statement,
    statement_id: handles::StmtId,
    target: &handles::DataAtExecutionTarget,
) -> usize {
    let static_cursor = static_cursor_requested(dbc.env(), stmt);
    match target {
        handles::DataAtExecutionTarget::Direct(query) => {
            parameter_reserve(request::Body::ExecDirect(ExecDirectRequest {
                connection_id: dbc.connection_id().get(),
                statement_id: WireStmtId::from(statement_id).get(),
                max_rows: stmt.page_rows(),
                max_bytes: HOST_PAGE_BYTES,
                query: query.clone(),
                parameters: Vec::new(),
                static_cursor,
                row_limit: stmt.attributes().max_rows() as u64,
            }))
        }
        handles::DataAtExecutionTarget::Prepared => {
            parameter_reserve(request::Body::Execute(ExecuteRequest {
                connection_id: dbc.connection_id().get(),
                statement_id: WireStmtId::from(statement_id).get(),
                max_rows: stmt.page_rows(),
                max_bytes: HOST_PAGE_BYTES,
                parameters: Vec::new(),
                static_cursor,
                row_limit: stmt.attributes().max_rows() as u64,
            }))
        }
        // A column session never builds an execute request.
        handles::DataAtExecutionTarget::Columns(_) => 0,
    }
}

/// The fewest wire bytes a chunk can produce. UTF-16LE C data shrinks to
/// UTF-8 (at most two raw bytes per wire byte); ANSI C data never shrinks
/// below its byte length; a fixed-width C value's encoded size is not
/// bounded by its raw size, so it contributes nothing to the conservative
/// total (the final encoded-length check still covers it).
fn wire_lower_bound(value_type: SQLSMALLINT, raw_len: usize) -> usize {
    match value_type {
        SQL_C_WCHAR => raw_len / 2,
        _ if CType::try_from(value_type).is_ok_and(CType::is_character) => raw_len,
        _ => 0,
    }
}

/// Read one `SQLPutData` chunk and append it to the current parameter.
///
/// A `SQL_NULL_DATA` chunk supplies a NULL value; a `SQL_DEFAULT_PARAM` chunk
/// is `07S01`; any other negative length except `SQL_NTS` is `HY090`; a null
/// `DataPtr` with a non-zero length is `HY009`. Data sent after a NULL chunk
/// (or a NULL chunk after data) is `HY020`. A second chunk is `HY019` unless
/// the binding sends character C data to a character or binary SQL target.
pub(super) fn put_data_chunk(
    state: &mut handles::DataAtExecutionState,
    data_ptr: SQLPOINTER,
    length: SQLLEN,
) -> Result<(), crate::odbc::convert::ConvertError> {
    use crate::odbc::convert::ConvertError;

    let binding = state
        .current_binding()
        .ok_or_else(|| ConvertError::function_sequence("SQLPutData without a pending parameter"))?;

    if length == SQL_NULL_DATA {
        if state.is_supplied() {
            return Err(ConvertError::concatenate_null(
                "SQLPutData supplies NULL after a value chunk",
            ));
        }
        state.set_null();
        return Ok(());
    }
    if length == SQL_DEFAULT_PARAM {
        if state.is_supplied() {
            return Err(ConvertError::concatenate_null(
                "SQLPutData supplies a default after a value chunk",
            ));
        }
        return Err(ConvertError::invalid_default(
            "a default parameter has no procedure default value",
        ));
    }
    // The reference's HY009 conditions on a null `DataPtr` whatever the
    // length's sign: it applies whenever the length is not 0,
    // `SQL_DEFAULT_PARAM`, or `SQL_NULL_DATA` (the last two handled above).
    // The negative-length HY090 rule is stated only for a non-null pointer.
    if data_ptr.is_null() && length != 0 {
        return Err(ConvertError::null_pointer(
            "Invalid use of null pointer: DataPtr is null with a non-zero length",
        ));
    }
    if length < 0 && length != SQLLEN::from(SQL_NTS) {
        return Err(ConvertError::invalid_length(format!(
            "invalid SQLPutData length {length}"
        )));
    }
    if state.is_null() {
        return Err(ConvertError::concatenate_null(
            "SQLPutData sends data after a NULL chunk",
        ));
    }

    let character = CType::try_from(binding.value_type).is_ok_and(CType::is_character);
    let chunkable_target = parameter::is_character_sql_type(binding.parameter_type)
        || parameter::is_binary_sql_type(binding.parameter_type);
    // Only character C data to a character or binary target may be sent in
    // pieces; every other repeat is HY019.
    if state.is_supplied() && !(character && chunkable_target) {
        return Err(ConvertError::non_character_pieces(
            "SQLPutData was called more than once for a fixed-width value",
        ));
    }

    // SAFETY: the application guarantees DataPtr holds the length it supplied,
    // or a NUL-terminated buffer for SQL_NTS; a fixed C type reads its size.
    let bytes = unsafe {
        if data_ptr.is_null() {
            Vec::new()
        } else if character {
            let unit = if binding.value_type == SQL_C_WCHAR {
                2
            } else {
                1
            };
            if length == SQLLEN::from(SQL_NTS) {
                read_nul_terminated(data_ptr.cast::<u8>(), unit)?
            } else {
                read_chunk_exact(data_ptr.cast::<u8>(), length as usize)?
            }
        } else {
            let size = CType::try_from(binding.value_type)
                .ok()
                .and_then(CType::size)
                .ok_or_else(|| {
                    ConvertError::unsupported(format!(
                        "SQLPutData C type {} is not implemented",
                        binding.value_type
                    ))
                })?;
            read_chunk_exact(data_ptr.cast::<u8>(), size)?
        }
    };
    if state.chunks_len().saturating_add(bytes.len()) > parameter::MAX_PARAMETER_BYTES {
        return Err(ConvertError::invalid_length(
            "parameter text is longer than 1 MiB",
        ));
    }
    // The wire-size lower bounds held across all parameters are a conservative
    // bound on the encoded request, so rejecting here cannot refuse a request
    // the final build would accept.
    let wire = wire_lower_bound(binding.value_type, bytes.len());
    if state
        .assembled_wire_len()
        .saturating_add(state.chunks_wire_len())
        .saturating_add(wire)
        > crate::ipc::grpc::MAX_MESSAGE_SIZE
    {
        return Err(ConvertError::invalid_length(
            "the bound parameters exceed the 64 MiB request limit",
        ));
    }
    state.add_chunk_wire(wire);
    if bytes.is_empty() {
        state.mark_supplied();
    } else {
        state.append_chunk(&bytes);
    }
    Ok(())
}

/// Read an explicit chunk length, bounded by the parameter size limit.
///
/// # Safety
///
/// `pointer` must be readable for `length` bytes.
unsafe fn read_chunk_exact(
    pointer: *const u8,
    length: usize,
) -> Result<Vec<u8>, crate::odbc::convert::ConvertError> {
    if length > parameter::MAX_PARAMETER_BYTES {
        return Err(crate::odbc::convert::ConvertError::invalid_length(
            "parameter text is longer than 1 MiB",
        ));
    }
    // SAFETY: forwarded from the caller. Copying as bytes tolerates an
    // unaligned pointer and does not form a zero-length `from_raw_parts`.
    Ok(unsafe { super::super::strings::copy_app_bytes(pointer, length) })
}

/// Read a `SQL_NTS` chunk through its NUL terminator, in whole `unit`s.
///
/// # Safety
///
/// `pointer` must be a NUL-terminated buffer of `unit`-byte characters, no
/// longer than the parameter size limit.
unsafe fn read_nul_terminated(
    pointer: *const u8,
    unit: usize,
) -> Result<Vec<u8>, crate::odbc::convert::ConvertError> {
    let mut length = 0usize;
    while length < parameter::MAX_PARAMETER_BYTES {
        // SAFETY: a NUL-terminated buffer is readable through its terminator.
        let terminated =
            (0..unit).all(|offset| unsafe { pointer.add(length + offset).read_unaligned() } == 0);
        if terminated {
            // SAFETY: `length` readable bytes precede the terminator.
            return Ok(unsafe { super::super::strings::copy_app_bytes(pointer, length) });
        }
        length += unit;
    }
    Err(crate::odbc::convert::ConvertError::invalid_length(
        "parameter text is longer than 1 MiB",
    ))
}

/// `SQLPutData`: supply one chunk for the current data-at-execution parameter.
///
/// The handle and connection are validated like the other statement calls. A
/// call with no active data-at-execution session, or before the parameter's
/// token was reported by `SQLParamData`, is `SQL_ERROR`/`HY010`. The chunk rules
/// are in [`put_data_chunk`]; an accepted chunk returns `SQL_SUCCESS`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLPutData(
    statement_handle: SQLHSTMT,
    data_ptr: SQLPOINTER,
    str_len_or_ind: SQLLEN,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLPutData",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(StmtCtx { stmt, .. }) = StmtCtx::resolve_connected(statement_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                clear_statement_diags(&stmt);

                let outcome = stmt.with_data_at_execution(|state| {
                    if !state.is_reported() {
                        return Err((
                            crate::odbc::convert::ConvertError::function_sequence(
                                "Function sequence error: SQLParamData has not reported a parameter",
                            ),
                            None,
                        ));
                    }
                    match put_data_chunk(state, data_ptr, str_len_or_ind) {
                        Ok(()) => Ok(()),
                        Err(error) => {
                            let context = state
                                .array_context()
                                .map(|(array, _)| (array, state.current_set().unwrap_or(1)));
                            Err((error, context))
                        }
                    }
                });
                match outcome {
                    None => {
                        let error = crate::odbc::convert::ConvertError::function_sequence(
                            "Function sequence error: no SQL_NEED_DATA",
                        );
                        stmt.diags().set(error.sql_state, 0, error.message);
                        SQL_ERROR
                    }
                    Some(Ok(())) => SQL_SUCCESS,
                    Some(Err((error, context))) => {
                        if let Some((array, set)) = context {
                            array::report_data_at_execution_error(&stmt, &array, set, &error);
                        } else {
                            stmt.diags().set(error.sql_state, 0, error.message);
                        }
                        SQL_ERROR
                    }
                }
            })
        },
        move || {
            format!(
                "data={} length={str_len_or_ind}",
                crate::odbc::ffi::trace::pointer(data_ptr)
            )
        },
    )
}

/// The synchronous inputs of a `more_results` request.
struct MoreResultsCommand {
    dbc: Arc<handles::Connection>,
    stmt: Arc<handles::Statement>,
    statement_id: handles::StmtId,
}

/// Resolve the host-local `SQLMoreResults` paths and otherwise build the
/// request command.
fn prepare_more_results(
    dbc: &Arc<handles::Connection>,
    stmt: &Arc<handles::Statement>,
    statement_id: handles::StmtId,
) -> Result<MoreResultsCommand, SQLRETURN> {
    if stmt.has_streamed_phase() {
        if stmt.streamed_advance_set() {
            stmt.diags().record_return(SQL_PARAM_DATA_AVAILABLE);
            return Err(SQL_PARAM_DATA_AVAILABLE);
        }
        stmt.discard_streamed();
        stmt.close_cursor();
        return Err(finish_dbc(stmt.diags(), dbc.env(), dbc, Ok(SqlOk::NoData)));
    }
    if !stmt.is_executed() {
        return Err(finish_dbc(stmt.diags(), dbc.env(), dbc, Ok(SqlOk::NoData)));
    }
    Ok(MoreResultsCommand {
        dbc: Arc::clone(dbc),
        stmt: Arc::clone(stmt),
        statement_id,
    })
}

/// Shared path behind `SQLMoreResults`: advance the statement to the sidecar's
/// next result set or row count.
///
/// The caller has validated the handle and the connection state and cleared the
/// diagnostics. A statement with no successful execute (never executed,
/// prepared but not executed, or whose cursor was closed) is host-local
/// `SQL_NO_DATA` with no request: the reference has no SQLSTATE for those
/// states and the capture is the oracle. Otherwise the request carries
/// `max_rows = page_rows()` and a `HOST_PAGE_BYTES` budget under the query
/// deadline. A result-set reply replaces
/// the current result and IRD exactly like an execute, discarding the previous
/// result and its read state; a row-count-only reply clears both and caches its
/// count; `NO_DATA` clears both and returns `SQL_NO_DATA`. A sidecar rejection
/// is mapped through the operation reply, an unexpected response is `HY000`,
/// and a transport failure is `08S01` with the sidecar shut down.
fn more_results(
    dbc: &Arc<handles::Connection>,
    stmt: &Arc<handles::Statement>,
    statement_id: handles::StmtId,
) -> SQLRETURN {
    match prepare_more_results(dbc, stmt, statement_id) {
        Ok(command) => crate::odbc::async_exec::run_or_start(
            EntryFunction::SqlMoreResults,
            stmt,
            command,
            run_more_results,
        ),
        Err(return_code) => return_code,
    }
}

/// Request step for `SQLMoreResults`.
fn run_more_results(command: MoreResultsCommand) -> SQLRETURN {
    let MoreResultsCommand {
        dbc,
        stmt,
        statement_id,
    } = command;
    let dbc = &*dbc;
    let stmt = &*stmt;
    let env = dbc.env().clone();

    let row_limit = stmt.attributes().max_rows();
    let query_deadline = stmt.attributes().query_timeout();
    let executing = stmt.begin_executing_guard();
    match env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::MoreResults(MoreResultsRequest {
                connection_id,
                statement_id: WireStmtId::from(statement_id).get(),
                max_rows: stmt.page_rows(),
                max_bytes: HOST_PAGE_BYTES,
            })
        },
        query_deadline,
    ) {
        Ok(response::Body::Operation(mut operation)) if operation_succeeded(&operation) => {
            executing.finish();
            // A SUCCESS_WITH_INFO reply installs its payload exactly like
            // SUCCESS and then returns the warning code with its diagnostic.
            let return_code = handle_operation(stmt.diags(), &operation);
            // Advancing to another result discards the current one and its
            // fetch/get-data read state before the next one is installed.
            stmt.drop_cursor();
            if let Some(page) = operation.page.take() {
                // A result-set reply follows the execute row-count rule: an
                // empty initial page is a zero-row result set and a non-empty
                // page reports "not available".
                let fallback = if page.rows.is_empty() && !page.has_more {
                    0
                } else {
                    handles::UNKNOWN_ROW_COUNT
                };
                let Some(row_count) = reply_row_count(stmt, &operation, fallback) else {
                    return SQL_ERROR;
                };
                let result = operation.result.take().unwrap_or_default();
                // A batch result is served by the sidecar's forward-only
                // cursor; more_results carries no static snapshot position.
                let installed =
                    install_result(stmt, result, page, row_limit, CursorType::ForwardOnly);
                if installed != SQL_SUCCESS {
                    return installed;
                }
                stmt.mark_executed(row_count);
            } else if operation.affected_rows.is_some()
                || operation.affected_rows_unavailable == Some(true)
            {
                // A row-count-only result carries no result set or page. A
                // zero-row searched DML is still SQL_SUCCESS here; SQLRowCount
                // reports SQL_NO_DATA for it.
                stmt.ird().clear_records();
                let Some(row_count) = reply_row_count(stmt, &operation, 0) else {
                    return SQL_ERROR;
                };
                stmt.mark_more_results_count(row_count);
            } else {
                stmt.ird().clear_records();
                stmt.diags().set(
                    SqlState::GeneralError,
                    0,
                    "The sidecar returned an empty result to more_results",
                );
                return SQL_ERROR;
            }
            // Advance the parameter-array set index for the next item.
            let _ = stmt.advance_array_batch();
            return_code
        }
        Ok(response::Body::Operation(operation))
            if operation_status(&operation) == OperationStatus::NoData =>
        {
            executing.finish();
            // The batch is exhausted. Closing the cursor returns a prepared
            // statement to S2 and a directly executed one to S1. A pending
            // streamed-output phase activates now; otherwise a repeated call
            // stays SQL_NO_DATA.
            stmt.close_cursor();
            if stmt.has_streamed_pending() {
                stmt.activate_streamed();
                stmt.diags().record_return(SQL_PARAM_DATA_AVAILABLE);
                return SQL_PARAM_DATA_AVAILABLE;
            }
            finish_dbc(stmt.diags(), &env, dbc, Ok(SqlOk::NoData))
        }
        Ok(response::Body::Operation(operation)) => {
            executing.finish();
            let return_code = handle_statement_operation(stmt, &operation);
            // An error batch item belongs to the next parameter-array set
            // (ADR 0029).
            if let Some(set) = stmt.advance_array_batch() {
                stmt.diags().associate_row(set as i64);
            }
            return_code
        }
        Ok(_) => {
            executing.finish();
            stmt.diags()
                .unexpected_reply(SqlState::GeneralError, "more_results");
            SQL_ERROR
        }
        Err(error) => {
            executing.finish();
            finish_dbc(
                stmt.diags(),
                &env,
                dbc,
                Err(request_failure(
                    error,
                    SqlState::TimeoutExpired,
                    SqlState::CommunicationLinkFailure,
                    "",
                )),
            )
        }
    }
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLMoreResults(statement_handle: SQLHSTMT) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLMoreResults",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(StmtCtx { stmt_id, stmt, dbc }) =
                    StmtCtx::resolve_connected(statement_handle)
                else {
                    return SQL_INVALID_HANDLE;
                };
                clear_statement_diags(&stmt);
                if let Some(return_code) = need_data_gate(&stmt) {
                    return return_code;
                }
                if let Some(return_code) = executing_gate(&stmt) {
                    return return_code;
                }
                more_results(&dbc, &stmt, stmt_id)
            })
        },
        String::new,
    )
}

/// Bind a parameter to an application data buffer.
///
/// This is host-local: the binding is APD state that a prepared execution reads
/// when it sends the parameter values, and no request is sent to the sidecar.
/// A null `ParameterValuePtr` binds a NULL or data-at-execution parameter when
/// the indicator says so; it does not unbind (`SQL_RESET_PARAMS` clears the
/// bindings). The reference's argument rules apply without a sidecar round
/// trip: `ParameterNumber` below 1 is `SQL_ERROR`/`07009`; an invalid
/// `InputOutputType` is `SQL_ERROR`/`HY105`; an unknown `ValueType` is
/// `SQL_ERROR`/`HY003` (the ODBC 2.x numeric identifiers 4, 5, and -6 are in
/// the parameter's known C set and bind like the 3.x signed types); an invalid
/// `ParameterType` is `SQL_ERROR`/`HY004`; a
/// null `StrLen_or_IndPtr` with a non-null value is accepted for input,
/// input/output, and output (the reference assumes a non-NULL input value;
/// character data is read NUL-terminated and a fixed C type at its C size);
/// a null value with an ordinary indicator is `SQL_ERROR`/`HY009`; a negative
/// `BufferLength` is `SQL_ERROR`/`HY090`. A
/// `ColumnSize` that does not fit the descriptor's `SQLLEN` is
/// `SQL_ERROR`/`HY104` only for a type the reference maps it to, and a
/// negative `DecimalDigits` is `SQL_ERROR`/`HY104` only for a type the
/// reference maps it to; both arguments are ignored for every other type.
/// `SQL_PARAM_INPUT_OUTPUT` validates like input; `SQL_PARAM_OUTPUT` validates
/// like input except that both `ParameterValuePtr` and `StrLen_or_IndPtr` may
/// be null (the value is discarded). A `ParameterNumber` above
/// `SQLSMALLINT::MAX` is `SQL_ERROR`/`07009` before any kind or type check, so
/// neither the APD nor the IPD record list grows. The streamed kinds are
/// `SQL_ERROR`/`HYC00`. The binding is stored on the APD; a failed bind leaves
/// the earlier binding unchanged.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn SQLBindParameter(
    statement_handle: SQLHSTMT,
    parameter_number: SQLUSMALLINT,
    input_output_type: SQLSMALLINT,
    value_type: SQLSMALLINT,
    parameter_type: SQLSMALLINT,
    column_size: SQLULEN,
    decimal_digits: SQLSMALLINT,
    parameter_value_ptr: SQLPOINTER,
    buffer_length: SQLLEN,
    str_len_or_ind_ptr: *mut SQLLEN,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLBindParameter",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(StmtCtx { stmt, .. }) = StmtCtx::resolve_connected(statement_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                clear_statement_diags(&stmt);
                if let Some(return_code) = active_phase_gate(&stmt) {
                    return return_code;
                }
                let target = BindTarget {
                    parameter_number,
                    input_output_type,
                    value_type,
                    parameter_type,
                    column_size,
                    decimal_digits,
                    parameter_value_ptr,
                    buffer_length,
                    str_len_or_ind_ptr,
                };
                bind_parameter(&stmt, &target)
            })
        },
        move || {
            format!(
                "parameter_number={parameter_number} input_output_type={input_output_type} value_type={value_type} parameter_type={parameter_type} column_size={column_size} decimal_digits={decimal_digits} value={} buffer_length={buffer_length} indicator={}",
                crate::odbc::ffi::trace::pointer(parameter_value_ptr),
                crate::odbc::ffi::trace::pointer(str_len_or_ind_ptr)
            )
        },
    )
}

/// The `SQLBindParameter` arguments for one parameter binding.
struct BindTarget {
    parameter_number: SQLUSMALLINT,
    input_output_type: SQLSMALLINT,
    value_type: SQLSMALLINT,
    parameter_type: SQLSMALLINT,
    column_size: SQLULEN,
    decimal_digits: SQLSMALLINT,
    parameter_value_ptr: SQLPOINTER,
    buffer_length: SQLLEN,
    str_len_or_ind_ptr: *mut SQLLEN,
}

/// Validate and store one `SQLBindParameter` binding on the APD and IPD.
fn bind_parameter(stmt: &handles::Statement, target: &BindTarget) -> SQLRETURN {
    // Parameter numbers are 1-based; less than 1 is an invalid descriptor
    // index. The APD and IPD `SQL_DESC_COUNT` headers are a `SQLSMALLINT`,
    // so a number above `SQLSMALLINT::MAX` is an invalid descriptor index
    // too. The gate runs before the kind and type checks and before either
    // record list grows.
    if target.parameter_number < 1 || target.parameter_number > SQLSMALLINT::MAX as SQLUSMALLINT {
        stmt.diags().set(
            SqlState::InvalidDescriptorIndex,
            0,
            "Invalid descriptor index",
        );
        return SQL_ERROR;
    }

    // Validate the kind first. Input, input/output, output, and the ODBC 3.8
    // streamed kinds bind host-locally; any other value is invalid. A null
    // value buffer is then a NULL or data-at-execution parameter, not an
    // unbind.
    if let Err(return_code) = bind_parameter_kind(stmt, target.input_output_type) {
        return return_code;
    }

    // `SQL_APD_TYPE` selects the C type recorded on the APD record rather
    // than the call's argument. An unset or zero concise type is HY003.
    let value_type = match bind_parameter_value_type(stmt, target) {
        Ok(value_type) => value_type,
        Err(return_code) => return return_code,
    };

    if CType::try_from(value_type).is_err() {
        stmt.diags().set(
            SqlState::InvalidApplicationBufferType,
            0,
            format!("Invalid application buffer type: C type {value_type}"),
        );
        return SQL_ERROR;
    }
    if !is_known_sql_type(target.parameter_type) {
        stmt.diags().set(
            SqlState::InvalidSqlDataType,
            0,
            format!("Invalid SQL data type: SQL type {}", target.parameter_type),
        );
        return SQL_ERROR;
    }
    if let Err(return_code) = bind_parameter_pointers(stmt, target) {
        return return_code;
    }
    if target.buffer_length < 0 {
        stmt.diags().invalid_length();
        return SQL_ERROR;
    }
    let column_size = match bind_parameter_column_size(stmt, target) {
        Ok(column_size) => column_size,
        Err(return_code) => return return_code,
    };
    if let Err(return_code) = bind_parameter_null_value(stmt, target) {
        return return_code;
    }

    let binding = ParameterBinding {
        value_type,
        parameter_type: target.parameter_type,
        parameter_kind: target.input_output_type,
        value: target.parameter_value_ptr as usize,
        buffer_length: target.buffer_length,
        indicator: target.str_len_or_ind_ptr as usize,
        column_size,
        decimal_digits: SQLLEN::from(target.decimal_digits),
        source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
        source_scale: 0,
    };
    let apd = stmt.effective_apd();
    if let Err(error) = apd.bind_parameter(target.parameter_number, binding) {
        set_descriptor_set_error(stmt.diags(), error);
        return SQL_ERROR;
    }
    // The IPD mirrors the parameter's SQL description. Its record carries
    // the parameter type and kind; the count follows the same number.
    if let Err(error) = stmt.ipd().bind_parameter(target.parameter_number, binding) {
        set_descriptor_set_error(stmt.diags(), error);
        return SQL_ERROR;
    }
    SQL_SUCCESS
}

/// Validate the `SQLBindParameter` input/output kind.
fn bind_parameter_kind(
    stmt: &handles::Statement,
    input_output_type: SQLSMALLINT,
) -> Result<(), SQLRETURN> {
    match input_output_type {
        // The reference defines the streamed kinds; the host accepts them at
        // bind and enforces the execute-time streamed-parameter rules.
        SQL_PARAM_INPUT
        | SQL_PARAM_INPUT_OUTPUT
        | SQL_PARAM_OUTPUT
        | SQL_PARAM_INPUT_OUTPUT_STREAM
        | SQL_PARAM_OUTPUT_STREAM => Ok(()),
        _ => {
            stmt.diags()
                .set(SqlState::InvalidParameterType, 0, "Invalid parameter type");
            Err(SQL_ERROR)
        }
    }
}

/// Resolve the C type recorded for the binding, honoring `SQL_APD_TYPE`.
fn bind_parameter_value_type(
    stmt: &handles::Statement,
    target: &BindTarget,
) -> Result<SQLSMALLINT, SQLRETURN> {
    if target.value_type != SQL_APD_TYPE {
        return Ok(target.value_type);
    }
    let apd = stmt.effective_apd();
    let resolved = if usize::from(target.parameter_number) > apd.record_count() {
        None
    } else {
        apd.record(target.parameter_number).and_then(|record| {
            record.descriptor_numeric(Some(DescriptorKind::Apd), SQL_DESC_CONCISE_TYPE)
        })
    };
    match resolved.and_then(|value| SQLSMALLINT::try_from(value).ok()) {
        Some(0) | None => {
            stmt.diags().set(
                SqlState::InvalidApplicationBufferType,
                0,
                "Invalid application buffer type: the APD record has no concise type",
            );
            Err(SQL_ERROR)
        }
        Some(resolved) => Ok(resolved),
    }
}

/// Validate the value and indicator pointers for the binding kind.
fn bind_parameter_pointers(
    stmt: &handles::Statement,
    target: &BindTarget,
) -> Result<(), SQLRETURN> {
    // A null StrLen_or_IndPtr with a non-null value is accepted for every
    // kind: the reference assumes the input value is non-NULL and that
    // character and binary data is NUL-terminated, and an output parameter
    // ignores the indicator at input. With a null value it is accepted only
    // for SQL_PARAM_OUTPUT or SQL_PARAM_OUTPUT_STREAM, which discard the
    // output value; the reference's HY009 covers the both-null input and
    // input/output forms.
    let discards_output = matches!(
        target.input_output_type,
        SQL_PARAM_OUTPUT | SQL_PARAM_OUTPUT_STREAM
    ) && target.parameter_value_ptr.is_null()
        && target.str_len_or_ind_ptr.is_null();
    if target.str_len_or_ind_ptr.is_null()
        && target.parameter_value_ptr.is_null()
        && !discards_output
    {
        stmt.diags().set(
            SqlState::InvalidUseOfNullPointer,
            0,
            "Invalid argument value: ParameterValuePtr and StrLen_or_IndPtr are null",
        );
        return Err(SQL_ERROR);
    }
    Ok(())
}

/// Validate `ColumnSize` and `DecimalDigits` for the binding's SQL type.
fn bind_parameter_column_size(
    stmt: &handles::Statement,
    target: &BindTarget,
) -> Result<SQLLEN, SQLRETURN> {
    // ColumnSize maps to SQL_DESC_LENGTH for the character, binary, and
    // concise datetime/interval types and to SQL_DESC_PRECISION for the
    // exact and approximate numeric types. Only a mapped type validates
    // it: this driver's descriptor stores it as `SQLLEN`, so a value that
    // does not fit is `HY104`. For every other type the argument is
    // ignored, so an unrepresentable value records a placeholder (0, which
    // the unused field never reads).
    let column_size = match SQLLEN::try_from(target.column_size) {
        Ok(value) => value,
        Err(_) if column_size_is_mapped(target.parameter_type) => {
            stmt.diags().set(
                SqlState::InvalidPrecisionOrScaleValue,
                0,
                "Invalid precision or scale value: ColumnSize is out of range",
            );
            return Err(SQL_ERROR);
        }
        Err(_) => 0,
    };
    // DecimalDigits maps to the time/interval seconds precision or the
    // SQL_NUMERIC/SQL_DECIMAL scale; a negative value is `HY104` only for
    // those types and is ignored for every other type.
    if target.decimal_digits < 0 && decimal_digits_is_mapped(target.parameter_type) {
        stmt.diags().set(
            SqlState::InvalidPrecisionOrScaleValue,
            0,
            "Invalid precision or scale value: DecimalDigits is negative",
        );
        return Err(SQL_ERROR);
    }
    Ok(column_size)
}

/// Validate a null value pointer's indicator.
fn bind_parameter_null_value(
    stmt: &handles::Statement,
    target: &BindTarget,
) -> Result<(), SQLRETURN> {
    // The reference permits a null value pointer only when the indicator is
    // SQL_NULL_DATA (a NULL parameter) or a data-at-execution marker; the
    // value is not an unbind. Clearing every parameter is SQL_RESET_PARAMS.
    // An SQL_PARAM_OUTPUT binding whose indicator is also null discards its
    // value, so there is no indicator to read.
    if target.parameter_value_ptr.is_null() && !target.str_len_or_ind_ptr.is_null() {
        // SAFETY: the caller supplies a readable SQLLEN indicator; the
        // pointer was checked non-null above.
        let indicator = unsafe { target.str_len_or_ind_ptr.read_unaligned() };
        if indicator != SQL_NULL_DATA
            && indicator != SQL_DATA_AT_EXEC
            && indicator != SQL_DEFAULT_PARAM
            && indicator > SQL_LEN_DATA_AT_EXEC_OFFSET
        {
            stmt.diags().set(
                SqlState::InvalidUseOfNullPointer,
                0,
                "Invalid argument value: ParameterValuePtr is null but the indicator is not SQL_NULL_DATA, SQL_DEFAULT_PARAM, or a data-at-execution marker",
            );
            return Err(SQL_ERROR);
        }
    }
    Ok(())
}

/// Whether `SQLBindParameter`'s `ColumnSize` maps to an IPD field for this SQL
/// type: `SQL_DESC_LENGTH` for the character, binary, and datetime/interval
/// families, and `SQL_DESC_PRECISION` for the exact and approximate numeric
/// types. Every other type ignores the argument.
fn column_size_is_mapped(parameter_type: SQLSMALLINT) -> bool {
    matches!(
        parameter_type,
        SQL_CHAR
            | SQL_VARCHAR
            | SQL_LONGVARCHAR
            | SQL_WCHAR
            | SQL_WVARCHAR
            | SQL_WLONGVARCHAR
            | SQL_BINARY
            | SQL_VARBINARY
            | SQL_LONGVARBINARY
            | SQL_NUMERIC
            | SQL_DECIMAL
            | SQL_FLOAT
            | SQL_REAL
            | SQL_DOUBLE
            | SQL_DATE
            | SQL_TIME
            | SQL_TIMESTAMP
            | SQL_TYPE_DATE
            | SQL_TYPE_TIME
            | SQL_TYPE_TIMESTAMP
            | SQL_INTERVAL_YEAR
            | SQL_INTERVAL_MONTH
            | SQL_INTERVAL_DAY
            | SQL_INTERVAL_HOUR
            | SQL_INTERVAL_MINUTE
            | SQL_INTERVAL_SECOND
            | SQL_INTERVAL_YEAR_TO_MONTH
            | SQL_INTERVAL_DAY_TO_HOUR
            | SQL_INTERVAL_DAY_TO_MINUTE
            | SQL_INTERVAL_DAY_TO_SECOND
            | SQL_INTERVAL_HOUR_TO_MINUTE
            | SQL_INTERVAL_HOUR_TO_SECOND
            | SQL_INTERVAL_MINUTE_TO_SECOND
    )
}

/// Whether `SQLBindParameter`'s `DecimalDigits` maps to an IPD field for this
/// SQL type: the seconds precision of the time and seconds-bearing interval
/// types (including the ODBC 2.x `SQL_TIME`/`SQL_TIMESTAMP` aliases), or the
/// scale of `SQL_NUMERIC`/`SQL_DECIMAL`. Every other type ignores the argument.
fn decimal_digits_is_mapped(parameter_type: SQLSMALLINT) -> bool {
    matches!(
        parameter_type,
        SQL_NUMERIC
            | SQL_DECIMAL
            | SQL_TIME
            | SQL_TIMESTAMP
            | SQL_TYPE_TIME
            | SQL_TYPE_TIMESTAMP
            | SQL_INTERVAL_SECOND
            | SQL_INTERVAL_DAY_TO_SECOND
            | SQL_INTERVAL_HOUR_TO_SECOND
            | SQL_INTERVAL_MINUTE_TO_SECOND
    )
}

/// Report the number of parameter markers in the statement's prepared SQL.
///
/// The host counts the `?` markers in the text it prepared, skipping literals,
/// quoted and bracketed identifiers, and comments; bindings do not change the
/// count. A statement that has not completed a successful prepare is
/// `SQL_ERROR`/`HY010`. A stale handle or disconnected connection is
/// `SQL_INVALID_HANDLE`, and a null `ParameterCountPtr` is guarded.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLNumParams(
    statement_handle: SQLHSTMT,
    parameter_count_ptr: *mut SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLNumParams",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(StmtCtx { stmt, dbc, .. }) = StmtCtx::resolve_connected(statement_handle)
                else {
                    return SQL_INVALID_HANDLE;
                };
                clear_statement_diags(&stmt);
                if let Some(return_code) = need_data_gate(&stmt) {
                    return return_code;
                }

                if !stmt.is_prepared() {
                    stmt.diags().set(
                        SqlState::FunctionSequenceError,
                        0,
                        "Function sequence error: the statement has not been prepared",
                    );
                    return SQL_ERROR;
                }

                if !parameter_count_ptr.is_null() {
                    let rules = dbc.normalizer().scan_rules();
                    // SAFETY: the caller supplies a writable SQLSMALLINT output buffer.
                    // Unaligned writes tolerate a buffer that is not naturally aligned.
                    unsafe {
                        parameter_count_ptr.write_unaligned(parameters::prepared_parameter_count(
                            stmt.prepared_query().as_deref(),
                            &rules,
                        ));
                    }
                }
                SQL_SUCCESS
            })
        },
        move || {
            format!(
                "parameter_count={}",
                crate::odbc::ffi::trace::pointer(parameter_count_ptr)
            )
        },
    )
}

/// Report one parameter's SQL type, size, decimal digits, and nullability.
///
/// The values come from a `describe_param` request: the sidecar parses the
/// statement's parameter markers and answers with one parameter's metadata.
/// The mock sidecar implements that parsing; the samples answer `HYC00` until
/// they do. A statement that has neither completed a successful prepare nor
/// retained a successful direct execute (before any prepare/execute, after its
/// direct cursor is closed, or after a failed direct execute) is
/// `SQL_ERROR`/`HY010`; a parameter number below 1 is `07009` and a number the
/// sidecar does not report is mapped from its reply. The request is bounded by
/// the connection's `SQL_ATTR_CONNECTION_TIMEOUT` deadline and a missed
/// deadline is `SQL_ERROR`/`HYT01`. A stale handle or disconnected connection
/// is `SQL_INVALID_HANDLE`, and null output pointers are guarded. A successful,
/// well-formed record is cached per statement and parameter number for the
/// current query, so repeated calls send no request; failures, malformed
/// replies, and transport errors are never cached.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLDescribeParam(
    statement_handle: SQLHSTMT,
    parameter_number: SQLUSMALLINT,
    data_type_ptr: *mut SQLSMALLINT,
    parameter_size_ptr: *mut SQLULEN,
    decimal_digits_ptr: *mut SQLSMALLINT,
    nullable_ptr: *mut SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLDescribeParam",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(ctx) = StmtCtx::resolve_connected(statement_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                describe_param(
                    ctx,
                    parameter_number,
                    data_type_ptr,
                    parameter_size_ptr,
                    decimal_digits_ptr,
                    nullable_ptr,
                )
            })
        },
        move || {
            format!(
                "parameter_number={parameter_number} data_type={} parameter_size={} decimal_digits={} nullable={}",
                crate::odbc::ffi::trace::pointer(data_type_ptr),
                crate::odbc::ffi::trace::pointer(parameter_size_ptr),
                crate::odbc::ffi::trace::pointer(decimal_digits_ptr),
                crate::odbc::ffi::trace::pointer(nullable_ptr),
            )
        },
    )
}

/// The output pointer bits of `SQLDescribeParam` (raw pointers are not `Send`).
#[derive(Clone, Copy)]
struct DescribeParamOutputs {
    data_type: usize,
    parameter_size: usize,
    decimal_digits: usize,
    nullable: usize,
}

/// The synchronous inputs of a `describe_param` request.
struct DescribeParamCommand {
    dbc: Arc<handles::Connection>,
    stmt: Arc<handles::Statement>,
    statement_id: handles::StmtId,
    parameter_number: SQLUSMALLINT,
    generation: u64,
    outputs: DescribeParamOutputs,
}

/// Write a `SQLDescribeParam` record into the caller's non-null outputs.
fn write_describe_param_outputs(
    env: &handles::Environment,
    metadata: ParameterMetadata,
    outputs: DescribeParamOutputs,
) {
    let data_type_ptr = outputs.data_type as *mut SQLSMALLINT;
    if !data_type_ptr.is_null() {
        // The ODBC 2.x environment reports the 2.x datetime concise codes.
        // SAFETY: the pointer value forwarded from the caller is unchanged for
        // the duration of the call and the null check guards the write.
        unsafe { data_type_ptr.write_unaligned(env.sql_type_for_app(metadata.data_type)) };
    }
    let parameter_size_ptr = outputs.parameter_size as *mut SQLULEN;
    if !parameter_size_ptr.is_null() {
        // SAFETY: checked non-null above.
        unsafe {
            parameter_size_ptr
                .write_unaligned(SQLULEN::try_from(metadata.column_size).unwrap_or(SQLULEN::MAX));
        }
    }
    let decimal_digits_ptr = outputs.decimal_digits as *mut SQLSMALLINT;
    if !decimal_digits_ptr.is_null() {
        // SAFETY: checked non-null above.
        unsafe {
            decimal_digits_ptr.write_unaligned(
                SQLSMALLINT::try_from(metadata.decimal_digits).unwrap_or(SQLSMALLINT::MAX),
            );
        }
    }
    let nullable_ptr = outputs.nullable as *mut SQLSMALLINT;
    if !nullable_ptr.is_null() {
        // SAFETY: checked non-null above.
        unsafe { nullable_ptr.write_unaligned(metadata.nullable) };
    }
}

/// Request step for `SQLDescribeParam`.
fn run_describe_param(command: DescribeParamCommand) -> SQLRETURN {
    let DescribeParamCommand {
        dbc,
        stmt,
        statement_id,
        parameter_number,
        generation,
        outputs,
    } = command;
    let env = dbc.env().clone();
    let metadata = match env.request_with_connection(
        &dbc,
        |connection_id| {
            request::Body::DescribeParam(DescribeParamRequest {
                connection_id,
                statement_id: WireStmtId::from(statement_id).get(),
                parameter_number: u32::from(parameter_number),
            })
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::DescribeParam(reply)) if reply.success => match reply.parameter {
            Some(parameter) => match parameter_metadata(parameter) {
                Some(metadata) => metadata,
                None => {
                    stmt.diags().set(
                        SqlState::GeneralError,
                        0,
                        "The sidecar returned malformed parameter metadata",
                    );
                    return SQL_ERROR;
                }
            },
            None => {
                stmt.diags().set(
                    SqlState::GeneralError,
                    0,
                    "The sidecar returned no parameter metadata",
                );
                return SQL_ERROR;
            }
        },
        Ok(response::Body::DescribeParam(reply)) => {
            let state = if reply.sql_state.is_empty() {
                "HY000"
            } else {
                reply.sql_state.as_str()
            };
            let message = if reply.error_message.is_empty() {
                "The sidecar rejected SQLDescribeParam"
            } else {
                reply.error_message.as_str()
            };
            stmt.diags().set_reply(
                &reply.diagnostics,
                crate::odbc::diag::DiagRecord::new(state, 0, message),
                SQL_ERROR,
            );
            return SQL_ERROR;
        }
        Ok(_) => {
            stmt.diags()
                .unexpected_reply(SqlState::GeneralError, "describe_param");
            return SQL_ERROR;
        }
        Err(error) => {
            return finish_dbc(
                stmt.diags(),
                &env,
                &dbc,
                Err(request_failure(
                    error,
                    SqlState::ConnectionTimeoutExpired,
                    SqlState::CommunicationLinkFailure,
                    "",
                )),
            );
        }
    };
    stmt.cache_describe_param(parameter_number, metadata, generation);
    write_describe_param_outputs(&env, metadata, outputs);
    SQL_SUCCESS
}

fn describe_param(
    ctx: StmtCtx,
    parameter_number: SQLUSMALLINT,
    data_type_ptr: *mut SQLSMALLINT,
    parameter_size_ptr: *mut SQLULEN,
    decimal_digits_ptr: *mut SQLSMALLINT,
    nullable_ptr: *mut SQLSMALLINT,
) -> SQLRETURN {
    let StmtCtx { stmt_id, stmt, dbc } = ctx;
    clear_statement_diags(&stmt);
    if let Some(return_code) = need_data_gate(&stmt) {
        return return_code;
    }

    if !stmt.can_describe() {
        stmt.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: the statement has not been prepared or executed",
        );
        return SQL_ERROR;
    }

    if parameter_number < 1 {
        stmt.diags().set(
            SqlState::InvalidDescriptorIndex,
            0,
            "Invalid descriptor index",
        );
        return SQL_ERROR;
    }

    let outputs = DescribeParamOutputs {
        data_type: data_type_ptr as usize,
        parameter_size: parameter_size_ptr as usize,
        decimal_digits: decimal_digits_ptr as usize,
        nullable: nullable_ptr as usize,
    };

    // The prepared statement's parameter metadata is fixed until the query
    // state changes. A hit writes the same outputs without a round trip; only a
    // successful, well-formed reply is cached, at the generation captured
    // before the request so a late reply after an invalidation cannot install
    // stale metadata.
    let generation = stmt.describe_param_generation();
    if let Some(metadata) = stmt.cached_describe_param(parameter_number) {
        write_describe_param_outputs(dbc.env(), metadata, outputs);
        return SQL_SUCCESS;
    }

    let command = DescribeParamCommand {
        dbc: Arc::clone(&dbc),
        stmt: Arc::clone(&stmt),
        statement_id: stmt_id,
        parameter_number,
        generation,
        outputs,
    };
    crate::odbc::async_exec::run_or_start(
        EntryFunction::SqlDescribeParam,
        &stmt,
        command,
        run_describe_param,
    )
}

/// Bind a result column to an application data buffer, or unbind it.
///
/// This is host-local: the binding is ARD state that `SQLFetch` applies to the
/// next row, and no request is sent to the sidecar. A null `TargetValuePtr`
/// with a null `StrLen_or_IndPtr` unbinds the column (and succeeds even when it
/// was not bound). A null `TargetValuePtr` with a non-null `StrLen_or_IndPtr`
/// is an indicator-only binding: the data buffer is unbound, the
/// length/indicator binding stays, and the next fetch writes the converted
/// length or `SQL_NULL_DATA` to the indicator with no data-buffer write. Column
/// 0 with a null `TargetValuePtr` releases the bookmark binding regardless of
/// `StrLen_or_IndPtr` (there is no indicator-only bookmark binding).
///
/// A real or indicator-only bind validates its arguments: column 0 (bookmarks
/// off) and a column past an executed result are `SQL_ERROR`/`07009`, an
/// unknown C target is `SQL_ERROR`/`HY003`, and a negative `BufferLength` is
/// `SQL_ERROR`/`HY090`. A bind that grows the record at a column above
/// `SQLSMALLINT::MAX` is also `SQL_ERROR`/`07009` before any record growth,
/// even before an execute when the result-column check cannot run; a full
/// unbind at any column number is unaffected and succeeds. Known-but-deferred C
/// targets bind successfully; their conversions remain deferred to the fetch.
/// Before an execute the column count is unknown, so the binding is stored and
/// the column check deferred.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLBindCol(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    target_value: SQLPOINTER,
    buffer_length: SQLLEN,
    length_or_indicator: *mut SQLLEN,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLBindCol",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(ctx) = StmtCtx::resolve_connected(statement_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                bind_col(
                    ctx,
                    column_number,
                    target_type,
                    target_value,
                    buffer_length,
                    length_or_indicator,
                )
            })
        },
        move || {
            format!(
                "column_number={column_number} target_type={target_type} target_value={} buffer_length={buffer_length} length_or_indicator={}",
                crate::odbc::ffi::trace::pointer(target_value),
                crate::odbc::ffi::trace::pointer(length_or_indicator),
            )
        },
    )
}

fn bind_col(
    ctx: StmtCtx,
    column_number: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    target_value: SQLPOINTER,
    buffer_length: SQLLEN,
    length_or_indicator: *mut SQLLEN,
) -> SQLRETURN {
    let StmtCtx { stmt, .. } = ctx;
    clear_statement_diags(&stmt);
    if let Some(return_code) = active_phase_gate(&stmt) {
        return return_code;
    }

    // A null target with a null indicator is a full unbind: the reference
    // ignores TargetType and BufferLength and succeeds even when the column
    // was not bound. Column 0 releases the bookmark binding regardless of
    // StrLen_or_IndPtr (there is no indicator-only bookmark binding). A
    // null target with a non-null indicator is an indicator-only binding
    // and runs the same validation as a real bind below.
    let ard = stmt.effective_ard();
    if target_value.is_null() && column_number == 0 {
        ard.unbind_bookmark();
        return SQL_SUCCESS;
    }
    if target_value.is_null() && length_or_indicator.is_null() {
        ard.unbind_column(column_number);
        return SQL_SUCCESS;
    }

    // Column 0 is the bookmark. For a real or indicator-only bind, the ARD
    // `SQL_DESC_COUNT` header is a `SQLSMALLINT`, so a bindable column
    // number above `SQLSMALLINT::MAX` is an invalid descriptor index. The
    // cap is independent of the result set, so it applies before an
    // execute, and it runs before any record growth so one high bind cannot
    // size the list.
    if column_number > SQLSMALLINT::MAX as SQLUSMALLINT {
        stmt.diags().set(
            SqlState::InvalidDescriptorIndex,
            0,
            "Invalid descriptor index",
        );
        return SQL_ERROR;
    }

    // Column 0 is the bookmark column. It is valid only with bookmarks
    // enabled and takes the C target its mode names (ADR 0010 decision 12).
    if column_number == 0 {
        if CType::try_from(target_type).is_err() {
            stmt.diags().set(
                SqlState::InvalidApplicationBufferType,
                0,
                format!("Invalid application buffer type: C type {target_type}"),
            );
            return SQL_ERROR;
        }
        if buffer_length < 0 {
            stmt.diags().invalid_length();
            return SQL_ERROR;
        }
        match stmt.attributes().bookmark_mode() {
            result_set::BookmarkMode::Off => {
                stmt.diags().set(
                    SqlState::InvalidDescriptorIndex,
                    0,
                    "Invalid descriptor index",
                );
                return SQL_ERROR;
            }
            result_set::BookmarkMode::Variable => {
                if target_type != SQL_C_VARBOOKMARK {
                    stmt.diags().set(
                        SqlState::RestrictedDataTypeAttribute,
                        0,
                        "Restricted data type attribute violation: a variable bookmark requires SQL_C_VARBOOKMARK",
                    );
                    return SQL_ERROR;
                }
                if buffer_length != 8 {
                    stmt.diags()
                        .invalid_length_detail("a variable bookmark buffer must be 8 bytes");
                    return SQL_ERROR;
                }
            }
            result_set::BookmarkMode::Fixed => {
                if target_type != SQL_C_BOOKMARK {
                    stmt.diags().set(
                        SqlState::RestrictedDataTypeAttribute,
                        0,
                        "Restricted data type attribute violation: a fixed bookmark requires SQL_C_BOOKMARK",
                    );
                    return SQL_ERROR;
                }
            }
        }
        ard.bind_bookmark(ColumnBinding {
            target_type,
            target_value: target_value as usize,
            buffer_length,
            indicator: length_or_indicator as usize,
            octet_length: 0,
        });
        return SQL_SUCCESS;
    }
    if let Some(count) = stmt.num_result_cols()
        && usize::from(column_number) > usize::try_from(count).unwrap_or(0)
    {
        stmt.diags().set(
            SqlState::InvalidDescriptorIndex,
            0,
            "Invalid descriptor index",
        );
        return SQL_ERROR;
    }

    if CType::try_from(target_type).is_err() {
        stmt.diags().set(
            SqlState::InvalidApplicationBufferType,
            0,
            format!("Invalid application buffer type: C type {target_type}"),
        );
        return SQL_ERROR;
    }
    if buffer_length < 0 {
        stmt.diags().invalid_length();
        return SQL_ERROR;
    }

    // A failed bind leaves the earlier binding and SQL_DESC_COUNT alone;
    // only a validated bind replaces the column's entry.
    if let Err(error) = ard.bind_column(
        column_number,
        ColumnBinding {
            target_type,
            target_value: target_value as usize,
            buffer_length,
            indicator: length_or_indicator as usize,
            octet_length: length_or_indicator as usize,
        },
    ) {
        set_descriptor_set_error(stmt.diags(), error);
        return SQL_ERROR;
    }
    SQL_SUCCESS
}
