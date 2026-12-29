use super::codes::*;
use super::replay::{ReplayConnection, ReplayState};
use super::*;
pub(super) fn execute_step(
    driver: &dyn DriverApi,
    state: &mut ReplayState,
    step: &Step,
    connection: &ReplayConnection,
) -> Result<ActualOutcome, String> {
    let pick = diagnostic_pick(step)?;
    match step.call.as_str() {
        "SQLAllocHandle" => alloc_handle(driver, state, step, pick),
        "SQLSetEnvAttr" => {
            let attribute = arg_i64(step, "attribute")?;
            let value = arg_i64(step, "value")?;
            let return_code = driver.set_env_attr(state.env, attribute as i32, value as SQLLEN);
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_ENV,
                state.env,
                pick,
            ))
        }
        "SQLDriverConnect" => {
            expect_arg(step, "dbc", "dbc")?;
            let mut input = match arg_str(step, "input")? {
                "empty" => b"\0".to_vec(),
                // The capture never records the connection string itself;
                // "default" and "given" both replay with the configured string.
                "default" | "given" => connection.input.clone(),
                other => return Err(format!("unknown connect input kind '{other}'")),
            };
            let output_length = output_length(step)?;
            let mut output = vec![0u8; output_length];
            let (return_code, _) = driver.driver_connect(state.dbc, &mut input, &mut output);
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_DBC,
                state.dbc,
                pick,
            ))
        }
        "SQLConnect" => {
            expect_arg(step, "handle", "dbc")?;
            let return_code = match arg_str(step, "dsn")? {
                "empty" => {
                    let mut server = b"\0".to_vec();
                    driver.connect(state.dbc, &mut server, None, None)
                }
                "provided" => {
                    let mut server = ReplayConnection::nts(&connection.dsn);
                    let mut user = ReplayConnection::nts(&connection.user);
                    let mut auth = ReplayConnection::nts(&connection.pwd);
                    driver.connect(state.dbc, &mut server, Some(&mut user), Some(&mut auth))
                }
                other => return Err(format!("unknown dsn kind '{other}'")),
            };
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_DBC,
                state.dbc,
                pick,
            ))
        }
        "SQLDisconnect" => {
            expect_arg(step, "handle", "dbc")?;
            let return_code = driver.disconnect(state.dbc);
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_DBC,
                state.dbc,
                pick,
            ))
        }
        "SQLFreeHandle" => {
            let handle_type = handle_type_code(arg_str(step, "handleType")?)?;
            let handle = state.handle(arg_str(step, "handle")?)?;
            // A null or bogus handle goes to the driver itself, which
            // returns SQL_INVALID_HANDLE; the runner never fabricates an
            // outcome.
            let return_code = driver.free_handle(handle_type, handle);
            Ok(outcome(driver, return_code, handle_type, handle, pick))
        }
        "SQLPrepare" => {
            expect_arg(step, "handle", "stmt")?;
            let mut text = statement_text(step)?;
            let length = statement_text_length(step)?;
            let return_code = driver.prepare(state.stmt, text.as_deref_mut(), length);
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_STMT,
                state.stmt,
                pick,
            ))
        }
        "SQLExecDirect" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let mut text = statement_text(step)?;
            let length = statement_text_length(step)?;
            let return_code = driver.exec_direct(handle, text.as_deref_mut(), length);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLExecDirectW" => {
            expect_arg(step, "handle", "stmt")?;
            let sql = arg_str(step, "sql")?;
            let units: Vec<u16> = sql.encode_utf16().collect();
            let return_code =
                driver.exec_direct_w(state.stmt, &units, crate::SQL_NTS_LEN as SQLINTEGER);
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_STMT,
                state.stmt,
                pick,
            ))
        }
        "SQLExecute" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let return_code = driver.execute(handle);
            let mut actual = outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick);
            if (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                && let Some(outputs) = expected_output_parameters(step)
            {
                // An input/output or output parameter is written back into
                // the application's value buffer during SQLExecute; record
                // the retained bytes and indicator so the capture's
                // write-back assertion is compared.
                let mut records = Vec::with_capacity(outputs.len());
                for parameter in outputs {
                    let Some((data, indicator)) = driver.parameter_output(handle, parameter) else {
                        continue;
                    };
                    records.push(serde_json::json!({
                        "parameter": parameter,
                        "indicator": indicator,
                        "value": hex_lower(&data),
                    }));
                }
                actual.result = Some(serde_json::json!({ "outputs": records }));
            }
            Ok(actual)
        }
        "SQLMoreResults" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let return_code = driver.more_results(handle);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLParamData" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let (return_code, token) = driver.param_data(handle);
            let mut actual = outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick);
            if return_code == SQL_NEED_DATA {
                actual.result = Some(serde_json::json!({ "valuePtr": token }));
            }
            Ok(actual)
        }
        "SQLPutData" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let length = arg_i64(step, "length")? as SQLLEN;
            let data = put_data_bytes(step)?;
            let return_code = driver.put_data(handle, data.as_deref(), length);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLFreeStmt" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let option = free_stmt_option(step)?;
            let return_code = driver.free_stmt(handle, option);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLCloseCursor" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let return_code = driver.close_cursor(handle);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLSetCursorName" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            // The capture records the text or a JSON null; `appliedName` is
            // reference-only. The buffer is NUL-terminated like the capture
            // tool's, with `nameLength` selecting an explicit prefix.
            let mut name = match step.args.get("cursorName") {
                None | Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::String(text)) => {
                    let mut bytes = crate::encode_ansi(text);
                    bytes.push(0);
                    Some(bytes)
                }
                Some(other) => {
                    return Err(format!(
                        "step '{}': unsupported cursorName argument {other:?}",
                        step.id
                    ));
                }
            };
            let name_length = match step.args.get("nameLength") {
                None | Some(serde_json::Value::Null) => crate::SQL_NTS_LEN,
                Some(value) => {
                    let length = value
                        .as_i64()
                        .ok_or_else(|| format!("step '{}': nameLength is not a number", step.id))?;
                    SQLSMALLINT::try_from(length).map_err(|_| {
                        format!(
                            "step '{}': nameLength {length} is outside SQLSMALLINT",
                            step.id
                        )
                    })?
                }
            };
            let return_code = driver.set_cursor_name(handle, name.as_deref_mut(), name_length);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLSetCursorNameW" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            // The capture records the text or a JSON null; `appliedName` is
            // reference-only. Decode the text to UTF-16 units (not ANSI bytes)
            // with a trailing NUL unit, and let `nameLength` select an explicit
            // prefix.
            let mut name = match step.args.get("cursorName") {
                None | Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::String(text)) => {
                    let mut units: Vec<u16> = text.encode_utf16().collect();
                    units.push(0);
                    Some(units)
                }
                Some(other) => {
                    return Err(format!(
                        "step '{}': unsupported cursorName argument {other:?}",
                        step.id
                    ));
                }
            };
            let name_length = match step.args.get("nameLength") {
                None | Some(serde_json::Value::Null) => crate::SQL_NTS_LEN,
                Some(value) => {
                    let length = value
                        .as_i64()
                        .ok_or_else(|| format!("step '{}': nameLength is not a number", step.id))?;
                    SQLSMALLINT::try_from(length).map_err(|_| {
                        format!(
                            "step '{}': nameLength {length} is outside SQLSMALLINT",
                            step.id
                        )
                    })?
                }
            };
            let return_code = driver.set_cursor_name_w(handle, name.as_deref_mut(), name_length);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLGetCursorName" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let buffer_length = output_buffer_length(step)?;
            let null_name = match step.args.get("cursorName") {
                None | Some(serde_json::Value::Null) => false,
                Some(serde_json::Value::String(kind)) if kind == "null" => true,
                Some(other) => {
                    return Err(format!(
                        "step '{}': unsupported cursorName argument {other:?}",
                        step.id
                    ));
                }
            };
            let (return_code, name, name_length) =
                driver.get_cursor_name(handle, buffer_length, null_name);
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| serde_json::json!({ "name": name, "nameLength": name_length }));
            // Truncation is a warning (`SQL_SUCCESS_WITH_INFO`/`01004`), so
            // resolve the SQLSTATE for every non-success return.
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetCursorNameW" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let buffer_length = output_buffer_length(step)?;
            let null_name = match step.args.get("cursorName") {
                None | Some(serde_json::Value::Null) => false,
                Some(serde_json::Value::String(kind)) if kind == "null" => true,
                Some(other) => {
                    return Err(format!(
                        "step '{}': unsupported cursorName argument {other:?}",
                        step.id
                    ));
                }
            };
            let (return_code, name, name_length) =
                driver.get_cursor_name_w(handle, buffer_length, null_name);
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| serde_json::json!({ "name": name, "nameLength": name_length }));
            // Truncation is a warning (`SQL_SUCCESS_WITH_INFO`/`01004`), so
            // resolve the SQLSTATE for every non-success return.
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLFetch" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let (return_code, bindings) = driver.fetch_bound(handle);
            // Bound buffers are only meaningful after a successful fetch;
            // `fetch_bound` already withholds them on other returns. A fetch
            // with no retained binding records `result: null`, matching the
            // capture.
            let result = ((return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                && !bindings.is_empty())
            .then(|| bound_result(&bindings));
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLFetchScroll" => {
            expect_arg(step, "handle", "stmt")?;
            let orientation = fetch_orientation_code(arg_str(step, "orientation")?)?;
            let offset = arg_i64(step, "offset")?;
            let offset = SQLLEN::try_from(offset)
                .map_err(|_| format!("step '{}': offset {offset} is outside SQLLEN", step.id))?;
            let (return_code, bindings, rows_fetched, statuses) =
                driver.fetch_scroll(state.stmt, orientation, offset);
            let success = return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO;
            let wants = |field: &str| {
                step.result
                    .as_ref()
                    .is_some_and(|result| result.get(field).is_some())
            };
            let result = success.then(|| {
                let mut object = serde_json::Map::new();
                if wants("bindings") {
                    object.insert("bindings".to_owned(), bound_result(&bindings));
                }
                if wants("rowsFetched") {
                    object.insert(
                        "rowsFetched".to_owned(),
                        serde_json::json!(rows_fetched.unwrap_or(0)),
                    );
                }
                if wants("rowStatus") {
                    object.insert(
                        "rowStatus".to_owned(),
                        serde_json::json!(
                            statuses
                                .iter()
                                .map(|status| row_status_symbol(*status))
                                .collect::<Vec<_>>()
                        ),
                    );
                }
                serde_json::Value::Object(object)
            });
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, state.stmt, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLExtendedFetch" => {
            expect_arg(step, "handle", "stmt")?;
            let orientation = fetch_orientation_code(arg_str(step, "orientation")?)?;
            let offset = arg_i64(step, "offset")?;
            let offset = SQLLEN::try_from(offset)
                .map_err(|_| format!("step '{}': offset {offset} is outside SQLLEN", step.id))?;
            let outcome = driver.extended_fetch(state.stmt, orientation as SQLUSMALLINT, offset);
            let return_code = outcome.return_code;
            let success = return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO;
            let wants = |field: &str| {
                step.result
                    .as_ref()
                    .is_some_and(|result| result.get(field).is_some())
            };
            let result = success.then(|| {
                let mut object = serde_json::Map::new();
                if wants("rowCount") {
                    object.insert("rowCount".to_owned(), serde_json::json!(outcome.row_count));
                }
                if wants("rowStatus") {
                    object.insert(
                        "rowStatus".to_owned(),
                        serde_json::json!(
                            outcome
                                .row_status
                                .iter()
                                .map(|status| row_status_symbol(*status))
                                .collect::<Vec<_>>()
                        ),
                    );
                }
                if wants("bindings") {
                    object.insert("bindings".to_owned(), bound_result(&outcome.bindings));
                }
                if wants("stmtRowsFetched") {
                    object.insert(
                        "stmtRowsFetched".to_owned(),
                        serde_json::json!(outcome.stmt_rows_fetched.unwrap_or(0)),
                    );
                }
                if wants("stmtRowStatus") {
                    object.insert(
                        "stmtRowStatus".to_owned(),
                        serde_json::json!(
                            outcome
                                .stmt_row_status
                                .iter()
                                .map(|status| row_status_symbol(*status))
                                .collect::<Vec<_>>()
                        ),
                    );
                }
                serde_json::Value::Object(object)
            });
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, state.stmt, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLBindCol" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let column = arg_i64(step, "column")?;
            let column = SQLUSMALLINT::try_from(column).map_err(|_| {
                format!(
                    "step '{}': column {column} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            let target_type = bind_target_type_code(arg_str(step, "targetType")?)?;
            let buffer_length = arg_i64(step, "bufferLength")?;
            let buffer_length = SQLLEN::try_from(buffer_length).map_err(|_| {
                format!(
                    "step '{}': bufferLength {buffer_length} is outside SQLLEN",
                    step.id
                )
            })?;
            let target = pointer_mode(step, "target")?;
            let indicator = pointer_mode(step, "indicator")?;
            let return_code = driver.bind_col(
                handle,
                column,
                target_type,
                buffer_length,
                target,
                indicator,
            );
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLGetData" => {
            expect_arg(step, "handle", "stmt")?;
            let column = arg_i64(step, "column")?;
            let column = SQLUSMALLINT::try_from(column).map_err(|_| {
                format!(
                    "step '{}': column {column} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            let target_type = target_type_code(arg_str(step, "targetType")?)?;
            let buffer_length = arg_i64(step, "bufferLength")?;
            let buffer_length = SQLLEN::try_from(buffer_length).map_err(|_| {
                format!(
                    "step '{}': bufferLength {buffer_length} is outside SQLLEN",
                    step.id
                )
            })?;
            let null_indicator = step
                .args
                .get("nullIndicator")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            let (return_code, indicator, bytes) = driver.get_data_bytes(
                state.stmt,
                column,
                target_type,
                buffer_length,
                null_indicator,
            );
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| get_data_result(target_type, indicator, &bytes));
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, state.stmt, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLNumResultCols" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let (return_code, result) =
                if step.args.get("output").and_then(serde_json::Value::as_str) == Some("null") {
                    (driver.num_result_cols_null_output(handle), None)
                } else {
                    let (return_code, count) = driver.num_result_cols(handle);
                    let result = (return_code == SQL_SUCCESS
                        || return_code == SQL_SUCCESS_WITH_INFO)
                        .then(|| serde_json::json!({ "columnCount": count }));
                    (return_code, result)
                };
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLNumParams" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let (return_code, count) = driver.num_params(handle);
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| serde_json::json!({ "parameterCount": count }));
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLDescribeCol" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let column = arg_i64(step, "column")?;
            let column = SQLUSMALLINT::try_from(column).map_err(|_| {
                format!(
                    "step '{}': column {column} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            let buffer_length = output_buffer_length(step)?;
            let null_name = describe_col_null_name(step)?;
            let (return_code, name, name_length, data_type, column_size, decimal_digits, nullable) =
                driver.describe_col(handle, column, buffer_length, null_name);

            let result = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
                let mut result = serde_json::json!({
                    "name": name,
                    "dataType": data_type_symbol(data_type)?,
                    "dataTypeCode": data_type,
                    "columnSize": column_size,
                    "decimalDigits": decimal_digits,
                    "nullable": nullable,
                });
                // The capture records the untruncated name length only for
                // steps that pass an explicit name buffer.
                if step.args.get("bufferLength").is_some() || step.args.get("columnName").is_some()
                {
                    result["nameLength"] = serde_json::json!(name_length);
                }
                Some(result)
            } else {
                None
            };

            // Truncation is a warning (`SQL_SUCCESS_WITH_INFO`/`01004`), so
            // resolve the SQLSTATE for every non-success return.
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLDescribeParam" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let parameter = arg_i64(step, "parameter")?;
            let parameter = SQLUSMALLINT::try_from(parameter).map_err(|_| {
                format!(
                    "step '{}': parameter {parameter} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            let (return_code, data_type, column_size, decimal_digits, nullable) =
                driver.describe_param(handle, parameter);

            let result = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
                Some(serde_json::json!({
                    "dataType": data_type_symbol(data_type)?,
                    "dataTypeCode": data_type,
                    "parameterSize": column_size,
                    "decimalDigits": decimal_digits,
                    "nullable": nullable,
                }))
            } else {
                None
            };

            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLColAttribute" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let column = arg_i64(step, "column")?;
            let column = SQLUSMALLINT::try_from(column).map_err(|_| {
                format!(
                    "step '{}': column {column} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            let field = field_identifier_code(step, arg_str(step, "field")?)?;

            let (return_code, result) = if step.args.get("characterAttribute").is_some() {
                let buffer_length = output_buffer_length(step)?;
                let null_buffer = attribute_null_buffer(step)?;
                let (return_code, text, string_length) = driver.col_attribute_character(
                    handle,
                    column,
                    field,
                    buffer_length,
                    null_buffer,
                );
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "text": text, "stringLength": string_length }));
                (return_code, result)
            } else {
                let (return_code, value) = driver.col_attribute_numeric(handle, column, field);
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "value": value }));
                (return_code, result)
            };

            // Truncation is a warning (`SQL_SUCCESS_WITH_INFO`/`01004`), so
            // resolve the SQLSTATE for every non-success return.
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetStmtAttr" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let attribute = statement_attribute_code(arg_str(step, "attribute")?)?;
            let (return_code, descriptor) = driver.get_stmt_attr_handle(handle, attribute);
            let success = return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO;
            if success
                && let Some(output) = step.args.get("output").and_then(serde_json::Value::as_str)
            {
                state.remember_descriptor(output, descriptor)?;
            }
            // Descriptor attributes report a handle; integer attributes write
            // their value into the same pointer-sized output buffer.
            let expects_value = step
                .result
                .as_ref()
                .is_some_and(|result| result.get("value").is_some());
            let result = success.then(|| {
                if expects_value {
                    serde_json::json!({ "value": descriptor as usize as i64 })
                } else {
                    serde_json::json!({
                        "handle": if descriptor.is_null() { "null" } else { "non-null" }
                    })
                }
            });
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLSetStmtAttr" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let attribute = statement_attribute_code(arg_str(step, "attribute")?)?;
            // The rowset output pointers and the row-wise bind offset hold
            // host-owned cells the runner must retain and inspect.
            if let Some(serde_json::Value::String(kind)) = step.args.get("value") {
                let return_code = match kind.as_str() {
                    "rowStatus" => driver.set_stmt_attr_row_status_ptr(handle),
                    "rowsFetched" => driver.set_stmt_attr_rows_fetched_ptr(handle),
                    "bindOffset" => {
                        let offset = step
                            .args
                            .get("offset")
                            .and_then(serde_json::Value::as_i64)
                            .unwrap_or(0);
                        let offset = isize::try_from(offset)
                            .map_err(|_| format!("step '{}': offset is outside isize", step.id))?;
                        driver.set_stmt_attr_row_bind_offset_ptr(handle, offset)
                    }
                    "fetchBookmark" => {
                        let column = arg_u64(step, "column")?;
                        let column = u16::try_from(column).map_err(|_| {
                            format!("step '{}': column is outside SQLUSMALLINT", step.id)
                        })? as SQLUSMALLINT;
                        driver.set_stmt_attr_fetch_bookmark_ptr(
                            handle,
                            FetchBookmarkSource::Column(column),
                        )
                    }
                    "fetchBookmarkValue" => {
                        let bookmark = arg_u64(step, "bookmark")?;
                        driver.set_stmt_attr_fetch_bookmark_ptr(
                            handle,
                            FetchBookmarkSource::Value(bookmark),
                        )
                    }
                    _ => {
                        let value = match kind.as_str() {
                            "null" => None,
                            "desc" => Some(state.desc),
                            other => {
                                return Err(format!(
                                    "step '{}': unknown SQLSetStmtAttr value '{other}'",
                                    step.id
                                ));
                            }
                        };
                        driver.set_stmt_attr_handle(handle, attribute, value)
                    }
                };
                return Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick));
            }
            let value = match step.args.get("value") {
                Some(serde_json::Value::Number(number)) => {
                    let number = number.as_i64().ok_or_else(|| {
                        format!("step '{}': SQLSetStmtAttr value is not an integer", step.id)
                    })?;
                    Some(number as usize as SQLHDESC)
                }
                Some(other) => {
                    return Err(format!(
                        "step '{}': unexpected SQLSetStmtAttr value {other}",
                        step.id
                    ));
                }
                None => {
                    return Err(format!("step '{}': SQLSetStmtAttr has no value", step.id));
                }
            };
            let return_code = driver.set_stmt_attr_handle(handle, attribute, value);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLBindParameter" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let parameter = arg_i64(step, "parameter")?;
            let parameter = SQLUSMALLINT::try_from(parameter).map_err(|_| {
                format!(
                    "step '{}': parameter {parameter} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            let input_output_type = parameter_kind_code(arg_str(step, "inputOutputType")?)?;
            let value_type = bind_target_type_code(arg_str(step, "valueType")?)?;
            let parameter_type = sql_type_code(arg_str(step, "parameterType")?)?;
            let column_size = arg_u64(step, "columnSize")?;
            let column_size = SQLULEN::try_from(column_size).map_err(|_| {
                format!(
                    "step '{}': columnSize {column_size} is outside SQLULEN",
                    step.id
                )
            })?;
            let decimal_digits = arg_i64(step, "decimalDigits")?;
            let decimal_digits = SQLSMALLINT::try_from(decimal_digits).map_err(|_| {
                format!(
                    "step '{}': decimalDigits {decimal_digits} is outside SQLSMALLINT",
                    step.id
                )
            })?;
            let value = match step.args.get("value").and_then(serde_json::Value::as_str) {
                Some("buffer") => ParameterValuePointer::Buffer,
                Some("null") => ParameterValuePointer::Null,
                Some("token") => {
                    let token = arg_u64(step, "token")?;
                    ParameterValuePointer::Token(usize::try_from(token).map_err(|_| {
                        format!("step '{}': token {token} does not fit a pointer", step.id)
                    })?)
                }
                _ => {
                    return Err(format!("step '{}': unknown value pointer mode", step.id));
                }
            };
            // The indicator is either a null pointer or a buffer seeded with
            // the captured value (SQL_NULL_DATA, SQL_DATA_AT_EXEC, a length);
            // an ordinary bind's cell is zero.
            let indicator = match step
                .args
                .get("indicator")
                .and_then(serde_json::Value::as_str)
            {
                Some("buffer") => Some(
                    step.args
                        .get("indicatorValue")
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(0) as SQLLEN,
                ),
                Some("null") => None,
                _ => {
                    return Err(format!(
                        "step '{}': unknown indicator pointer mode",
                        step.id
                    ));
                }
            };
            let buffer_length =
                match step.args.get("bufferLength") {
                    Some(value) => Some(value.as_i64().ok_or_else(|| {
                        format!("step '{}': bufferLength is not an integer", step.id)
                    })? as SQLLEN),
                    None => None,
                };
            let return_code = match step.args.get("typedValue") {
                Some(typed) if !typed.is_null() => {
                    // A captured typed value seeds the C buffer with real
                    // bytes so an execute-time conversion runs, rather than a
                    // zeroed probe buffer.
                    let value = ParameterValue::parse(typed)
                        .map_err(|error| format!("step '{}': typedValue: {error}", step.id))?;
                    let binding = ParameterBinding {
                        number: parameter,
                        input_output_type,
                        value_type,
                        parameter_type,
                        column_size,
                        decimal_digits,
                        value,
                    };
                    driver.bind_parameter_value(handle, &binding)
                }
                _ => driver.bind_parameter(
                    handle,
                    parameter,
                    input_output_type,
                    value_type,
                    parameter_type,
                    column_size,
                    decimal_digits,
                    value,
                    buffer_length,
                    indicator,
                ),
            };
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLGetDescField" => {
            let handle_name = arg_str(step, "handle")?;
            let handle = state.handle(handle_name)?;
            let rec = arg_i64(step, "recNumber")?;
            let rec = SQLSMALLINT::try_from(rec).map_err(|_| {
                format!("step '{}': recNumber {rec} is outside SQLSMALLINT", step.id)
            })?;
            let field = field_identifier_code(step, arg_str(step, "field")?)?;
            let field_code = field as SQLSMALLINT;
            let (return_code, result) = if is_character_descriptor_field(field) {
                let buffer_length = SQLINTEGER::from(output_buffer_length(step)?);
                let (return_code, text, string_length) =
                    driver.get_desc_field_character(handle, rec, field_code, buffer_length);
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "text": text, "stringLength": string_length }));
                (return_code, result)
            } else if is_pointer_descriptor_field(field) {
                let (return_code, set) = driver.get_desc_field_pointer(handle, rec, field_code);
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "set": set }));
                (return_code, result)
            } else {
                let (return_code, value) = driver.get_desc_field_numeric(handle, rec, field_code);
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "value": value }));
                (return_code, result)
            };
            let sql_state = if return_code != SQL_SUCCESS {
                // An implicit descriptor's diagnostics live on its owning
                // statement; a standalone explicit descriptor keeps its own.
                let (handle_type, diag_handle) = match handle_name {
                    "ard" | "apd" | "ird" | "ipd" => (SQL_HANDLE_STMT, state.stmt),
                    "ipd2" => (SQL_HANDLE_STMT, state.stmt2),
                    _ => (SQL_HANDLE_DESC, handle),
                };
                resolve_sql_state(driver, handle_type, diag_handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetDescFieldW" => {
            let handle_name = arg_str(step, "handle")?;
            let handle = state.handle(handle_name)?;
            let rec = arg_i64(step, "recNumber")?;
            let rec = SQLSMALLINT::try_from(rec).map_err(|_| {
                format!("step '{}': recNumber {rec} is outside SQLSMALLINT", step.id)
            })?;
            let field = field_identifier_code(step, arg_str(step, "field")?)?;
            let field_code = field as SQLSMALLINT;
            let (return_code, result) = if is_character_descriptor_field(field) {
                let buffer_length = SQLINTEGER::from(output_buffer_length(step)?);
                let null_buffer = matches!(
                    step.args
                        .get("valuePtr")
                        .and_then(serde_json::Value::as_str),
                    Some("null")
                );
                let (return_code, text, string_length) = driver.get_desc_field_character_w(
                    handle,
                    rec,
                    field_code,
                    buffer_length,
                    null_buffer,
                );
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "text": text, "stringLength": string_length }));
                (return_code, result)
            } else if is_pointer_descriptor_field(field) {
                let (return_code, set) = driver.get_desc_field_pointer_w(handle, rec, field_code);
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "set": set }));
                (return_code, result)
            } else {
                let (return_code, value) = driver.get_desc_field_numeric_w(handle, rec, field_code);
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "value": value }));
                (return_code, result)
            };
            let sql_state = if return_code != SQL_SUCCESS {
                // An implicit descriptor's diagnostics live on its owning
                // statement; a standalone explicit descriptor keeps its own.
                let (handle_type, diag_handle) = match handle_name {
                    "ard" | "apd" | "ird" | "ipd" => (SQL_HANDLE_STMT, state.stmt),
                    "ipd2" => (SQL_HANDLE_STMT, state.stmt2),
                    _ => (SQL_HANDLE_DESC, handle),
                };
                resolve_sql_state(driver, handle_type, diag_handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetDescRec" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let rec = arg_i64(step, "recNumber")?;
            let rec = SQLSMALLINT::try_from(rec).map_err(|_| {
                format!("step '{}': recNumber {rec} is outside SQLSMALLINT", step.id)
            })?;
            let buffer_length = output_buffer_length(step)?;
            let has_name = pointer_mode(step, "name")?;
            let has_string_length = pointer_mode(step, "stringLength")?;
            let has_type = pointer_mode(step, "type")?;
            let has_sub_type = pointer_mode(step, "subType")?;
            let has_length = pointer_mode(step, "length")?;
            let has_precision = pointer_mode(step, "precision")?;
            let has_scale = pointer_mode(step, "scale")?;
            let has_nullable = pointer_mode(step, "nullable")?;

            // A recorded pointer keeps a writable buffer even for a zero or
            // negative length, where the driver writes no text.
            let mut name_buffer = vec![0u8; usize::try_from(buffer_length).unwrap_or(0).max(1)];
            let mut string_length: SQLSMALLINT = 0;
            let mut type_: SQLSMALLINT = 0;
            let mut sub_type: SQLSMALLINT = 0;
            let mut length: SQLLEN = 0;
            let mut precision: SQLSMALLINT = 0;
            let mut scale: SQLSMALLINT = 0;
            let mut nullable: SQLSMALLINT = 0;

            let return_code = driver.get_desc_rec(
                handle,
                rec,
                has_name.then_some(name_buffer.as_mut_slice()),
                buffer_length,
                has_string_length.then_some(&mut string_length),
                has_type.then_some(&mut type_),
                has_sub_type.then_some(&mut sub_type),
                has_length.then_some(&mut length),
                has_precision.then_some(&mut precision),
                has_scale.then_some(&mut scale),
                has_nullable.then_some(&mut nullable),
            );

            let success = return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO;
            let result = success.then(|| {
                let mut object = serde_json::Map::new();
                if has_name {
                    let end = name_buffer
                        .iter()
                        .position(|byte| *byte == 0)
                        .unwrap_or(name_buffer.len());
                    object.insert(
                        "text".to_owned(),
                        serde_json::json!(crate::decode_ansi(&name_buffer[..end])),
                    );
                }
                if has_string_length {
                    object.insert("stringLength".to_owned(), serde_json::json!(string_length));
                }
                if has_type {
                    object.insert("type".to_owned(), serde_json::json!(type_));
                }
                if has_sub_type {
                    object.insert("subType".to_owned(), serde_json::json!(sub_type));
                }
                if has_length {
                    object.insert("length".to_owned(), serde_json::json!(length));
                }
                if has_precision {
                    object.insert("precision".to_owned(), serde_json::json!(precision));
                }
                if has_scale {
                    object.insert("scale".to_owned(), serde_json::json!(scale));
                }
                if has_nullable {
                    object.insert("nullable".to_owned(), serde_json::json!(nullable));
                }
                serde_json::Value::Object(object)
            });
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_DESC, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetDescRecW" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let rec = arg_i64(step, "recNumber")?;
            let rec = SQLSMALLINT::try_from(rec).map_err(|_| {
                format!("step '{}': recNumber {rec} is outside SQLSMALLINT", step.id)
            })?;
            let buffer_length = output_buffer_length(step)?;
            let has_name = pointer_mode(step, "name")?;
            let has_string_length = pointer_mode(step, "stringLength")?;
            let has_type = pointer_mode(step, "type")?;
            let has_sub_type = pointer_mode(step, "subType")?;
            let has_length = pointer_mode(step, "length")?;
            let has_precision = pointer_mode(step, "precision")?;
            let has_scale = pointer_mode(step, "scale")?;
            let has_nullable = pointer_mode(step, "nullable")?;

            // A recorded pointer keeps a writable buffer even for a zero or
            // negative length, where the driver writes no text. The length is a
            // SQLWCHAR-unit count.
            let mut name_buffer = vec![0u16; usize::try_from(buffer_length).unwrap_or(0).max(1)];
            let mut string_length: SQLSMALLINT = 0;
            let mut type_: SQLSMALLINT = 0;
            let mut sub_type: SQLSMALLINT = 0;
            let mut length: SQLLEN = 0;
            let mut precision: SQLSMALLINT = 0;
            let mut scale: SQLSMALLINT = 0;
            let mut nullable: SQLSMALLINT = 0;

            let return_code = driver.get_desc_rec_w(
                handle,
                rec,
                has_name.then_some(name_buffer.as_mut_slice()),
                buffer_length,
                has_string_length.then_some(&mut string_length),
                has_type.then_some(&mut type_),
                has_sub_type.then_some(&mut sub_type),
                has_length.then_some(&mut length),
                has_precision.then_some(&mut precision),
                has_scale.then_some(&mut scale),
                has_nullable.then_some(&mut nullable),
            );

            let success = return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO;
            let result = success.then(|| {
                let mut object = serde_json::Map::new();
                if has_name {
                    let end = name_buffer
                        .iter()
                        .position(|unit| *unit == 0)
                        .unwrap_or(name_buffer.len());
                    object.insert(
                        "text".to_owned(),
                        serde_json::json!(String::from_utf16_lossy(&name_buffer[..end])),
                    );
                }
                if has_string_length {
                    object.insert("stringLength".to_owned(), serde_json::json!(string_length));
                }
                if has_type {
                    object.insert("type".to_owned(), serde_json::json!(type_));
                }
                if has_sub_type {
                    object.insert("subType".to_owned(), serde_json::json!(sub_type));
                }
                if has_length {
                    object.insert("length".to_owned(), serde_json::json!(length));
                }
                if has_precision {
                    object.insert("precision".to_owned(), serde_json::json!(precision));
                }
                if has_scale {
                    object.insert("scale".to_owned(), serde_json::json!(scale));
                }
                if has_nullable {
                    object.insert("nullable".to_owned(), serde_json::json!(nullable));
                }
                serde_json::Value::Object(object)
            });
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_DESC, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLSetDescField" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let rec = arg_i64(step, "recNumber")?;
            let rec = SQLSMALLINT::try_from(rec).map_err(|_| {
                format!("step '{}': recNumber {rec} is outside SQLSMALLINT", step.id)
            })?;
            let field = field_identifier_code(step, arg_str(step, "field")?)?;
            let field_code = field as SQLSMALLINT;
            let return_code = if let Some(text) =
                step.args.get("text").and_then(serde_json::Value::as_str)
            {
                let buffer_length = arg_i64(step, "bufferLength")?;
                let buffer_length = SQLINTEGER::try_from(buffer_length).map_err(|_| {
                    format!(
                        "step '{}': bufferLength {buffer_length} is outside SQLINTEGER",
                        step.id
                    )
                })?;
                let mut bytes = text.as_bytes().to_vec();
                bytes.push(0);
                driver.set_desc_field_character(handle, rec, field_code, &bytes, buffer_length)
            } else if let Some(value) = step.args.get("value").and_then(serde_json::Value::as_str) {
                // A record or header pointer field: "buffer" is a real address,
                // "null" is the null pointer. The anchor outlives the call
                // because the host stores the address.
                let mut anchor = [0u8; std::mem::size_of::<usize>()];
                let pointer = match value {
                    "buffer" => {
                        // The address only has to be non-null; the field stores
                        // it and SQLGetDescField reports only whether it is set.
                        Some(anchor.as_mut_ptr().cast::<std::ffi::c_void>())
                    }
                    "null" => None,
                    other => {
                        return Err(format!(
                            "step '{}': unknown SQLSetDescField value '{other}'",
                            step.id
                        ));
                    }
                };
                driver.set_desc_field_pointer(handle, rec, field_code, pointer)
            } else {
                let value = arg_i64(step, "value")?;
                let buffer_length = match step.args.get("bufferLength") {
                    None | Some(serde_json::Value::Null) => 0,
                    Some(value) => value.as_i64().ok_or_else(|| {
                        format!("step '{}': bufferLength is not a number", step.id)
                    })?,
                };
                let buffer_length = SQLINTEGER::try_from(buffer_length).map_err(|_| {
                    format!(
                        "step '{}': bufferLength {buffer_length} is outside SQLINTEGER",
                        step.id
                    )
                })?;
                driver.set_desc_field_numeric(
                    handle,
                    rec,
                    field_code,
                    value as SQLLEN,
                    buffer_length,
                )
            };
            Ok(outcome(driver, return_code, SQL_HANDLE_DESC, handle, pick))
        }
        "SQLSetDescFieldW" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let rec = arg_i64(step, "recNumber")?;
            let rec = SQLSMALLINT::try_from(rec).map_err(|_| {
                format!("step '{}': recNumber {rec} is outside SQLSMALLINT", step.id)
            })?;
            let field = field_identifier_code(step, arg_str(step, "field")?)?;
            let field_code = field as SQLSMALLINT;
            let return_code = if let Some(text) =
                step.args.get("text").and_then(serde_json::Value::as_str)
            {
                let buffer_length = arg_i64(step, "bufferLength")?;
                let buffer_length = SQLINTEGER::try_from(buffer_length).map_err(|_| {
                    format!(
                        "step '{}': bufferLength {buffer_length} is outside SQLINTEGER",
                        step.id
                    )
                })?;
                // The wide capture's `bufferLength` is a UTF-16LE byte count and
                // its text includes the NUL unit.
                let mut units: Vec<u16> = text.encode_utf16().collect();
                units.push(0);
                driver.set_desc_field_character_w(handle, rec, field_code, &units, buffer_length)
            } else if let Some(value) = step.args.get("value").and_then(serde_json::Value::as_str) {
                // A record or header pointer field: "buffer" is a real address,
                // "null" is the null pointer. The anchor outlives the call
                // because the host stores the address.
                let mut anchor = [0u8; std::mem::size_of::<usize>()];
                let pointer = match value {
                    "buffer" => {
                        // The address only has to be non-null; the field stores
                        // it and SQLGetDescField reports only whether it is set.
                        Some(anchor.as_mut_ptr().cast::<std::ffi::c_void>())
                    }
                    "null" => None,
                    other => {
                        return Err(format!(
                            "step '{}': unknown SQLSetDescFieldW value '{other}'",
                            step.id
                        ));
                    }
                };
                driver.set_desc_field_pointer_w(handle, rec, field_code, pointer)
            } else {
                let value = arg_i64(step, "value")?;
                let buffer_length = match step.args.get("bufferLength") {
                    None | Some(serde_json::Value::Null) => 0,
                    Some(value) => value.as_i64().ok_or_else(|| {
                        format!("step '{}': bufferLength is not a number", step.id)
                    })?,
                };
                let buffer_length = SQLINTEGER::try_from(buffer_length).map_err(|_| {
                    format!(
                        "step '{}': bufferLength {buffer_length} is outside SQLINTEGER",
                        step.id
                    )
                })?;
                driver.set_desc_field_numeric_w(
                    handle,
                    rec,
                    field_code,
                    value as SQLLEN,
                    buffer_length,
                )
            };
            Ok(outcome(driver, return_code, SQL_HANDLE_DESC, handle, pick))
        }
        "SQLSetDescRec" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let rec = arg_i64(step, "recNumber")?;
            let rec = SQLSMALLINT::try_from(rec).map_err(|_| {
                format!("step '{}': recNumber {rec} is outside SQLSMALLINT", step.id)
            })?;
            let type_code = bind_target_type_code(arg_str(step, "type")?)?;
            let sub_type = arg_i64(step, "subType")?;
            let sub_type = SQLSMALLINT::try_from(sub_type).map_err(|_| {
                format!(
                    "step '{}': subType {sub_type} is outside SQLSMALLINT",
                    step.id
                )
            })?;
            let length = arg_i64(step, "length")? as SQLLEN;
            let precision = arg_i64(step, "precision")?;
            let precision = SQLSMALLINT::try_from(precision).map_err(|_| {
                format!(
                    "step '{}': precision {precision} is outside SQLSMALLINT",
                    step.id
                )
            })?;
            let scale = arg_i64(step, "scale")?;
            let scale = SQLSMALLINT::try_from(scale)
                .map_err(|_| format!("step '{}': scale {scale} is outside SQLSMALLINT", step.id))?;
            // "buffer" is a real (non-null) anchor address, "null" is the null
            // pointer. The host stores the address and only ever tests it.
            let mut data_anchor = [0u8; std::mem::size_of::<usize>()];
            let mut string_length_anchor = [0u8; std::mem::size_of::<usize>()];
            let mut indicator_anchor = [0u8; std::mem::size_of::<usize>()];
            let pointer = |name: &str,
                           anchor: &mut [u8; std::mem::size_of::<usize>()]|
             -> Result<Option<SQLPOINTER>, String> {
                match arg_str(step, name)? {
                    "buffer" => Ok(Some(anchor.as_mut_ptr().cast::<std::ffi::c_void>())),
                    "null" => Ok(None),
                    other => Err(format!(
                        "step '{}': unknown SQLSetDescRec {name} '{other}'",
                        step.id
                    )),
                }
            };
            let data_ptr = pointer("dataPtr", &mut data_anchor)?;
            let string_length_ptr = pointer("stringLengthPtr", &mut string_length_anchor)?;
            let indicator_ptr = pointer("indicatorPtr", &mut indicator_anchor)?;
            let return_code = driver.set_desc_rec(
                handle,
                rec,
                type_code,
                sub_type,
                length,
                precision,
                scale,
                data_ptr,
                string_length_ptr,
                indicator_ptr,
            );
            Ok(outcome(driver, return_code, SQL_HANDLE_DESC, handle, pick))
        }
        "SQLCopyDesc" => {
            let source = state.handle(arg_str(step, "source")?)?;
            let target = state.handle(arg_str(step, "target")?)?;
            let return_code = driver.copy_desc(source, target);
            // Diagnostics post on the target descriptor; an invalid source
            // posts none, which the capture matches as a null SQLSTATE.
            Ok(outcome(driver, return_code, SQL_HANDLE_DESC, target, pick))
        }
        "SQLRowCount" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let (return_code, row_count) = driver.row_count(handle);
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| serde_json::json!({ "rowCount": row_count }));
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetTypeInfo" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let data_type = arg_i64(step, "dataType")?;
            let data_type = SQLSMALLINT::try_from(data_type).map_err(|_| {
                format!(
                    "step '{}': dataType {data_type} is outside SQLSMALLINT",
                    step.id
                )
            })?;
            // The numeric value is authoritative; the captured symbol is
            // validated when it is present.
            if let Some(name) = step
                .args
                .get("dataTypeName")
                .and_then(serde_json::Value::as_str)
            {
                let named = data_type_code(name)?;
                if named != data_type {
                    return Err(format!(
                        "step '{}': dataTypeName '{name}' is {named}, but dataType is {data_type}",
                        step.id
                    ));
                }
            }
            let all_types = step
                .args
                .get("sqlAllTypes")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            if all_types != (data_type == crate::type_info::SQL_ALL_TYPES) {
                return Err(format!(
                    "step '{}': sqlAllTypes {all_types} does not match dataType {data_type}",
                    step.id
                ));
            }
            let return_code = driver.get_type_info(handle, data_type);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLTables" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let table = filter_arg(step, "table")?;
            let table_type = filter_arg(step, "tableType")?;
            let return_code = driver.tables(handle, catalog, schema, table, table_type);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLColumns" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let table = filter_arg(step, "table")?;
            let column = filter_arg(step, "column")?;
            let return_code = driver.columns(handle, catalog, schema, table, column);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLPrimaryKeys" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let table = filter_arg(step, "table")?;
            let return_code = driver.primary_keys(handle, catalog, schema, table);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLForeignKeys" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let pk_catalog = filter_arg(step, "pkCatalog")?;
            let pk_schema = filter_arg(step, "pkSchema")?;
            let pk_table = filter_arg(step, "pkTable")?;
            let fk_catalog = filter_arg(step, "fkCatalog")?;
            let fk_schema = filter_arg(step, "fkSchema")?;
            let fk_table = filter_arg(step, "fkTable")?;
            let return_code = driver.foreign_keys(
                handle, pk_catalog, pk_schema, pk_table, fk_catalog, fk_schema, fk_table,
            );
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLStatistics" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let table = filter_arg(step, "table")?;
            let unique = index_type_code(arg_str(step, "unique")?)?;
            let reserved = reserved_option_code(arg_str(step, "reserved")?)?;
            let return_code = driver.statistics(handle, catalog, schema, table, unique, reserved);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLSpecialColumns" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let identifier_type = identifier_type_code(arg_str(step, "identifierType")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let table = filter_arg(step, "table")?;
            let scope = scope_code(arg_str(step, "scope")?)?;
            let nullable = nullability_code(arg_str(step, "nullable")?)?;
            let return_code = driver.special_columns(
                handle,
                identifier_type,
                catalog,
                schema,
                table,
                scope,
                nullable,
            );
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLProcedures" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let proc = filter_arg(step, "proc")?;
            let return_code = driver.procedures(handle, catalog, schema, proc);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLProcedureColumns" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let proc = filter_arg(step, "proc")?;
            let column = filter_arg(step, "column")?;
            let return_code = driver.procedure_columns(handle, catalog, schema, proc, column);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLTablePrivileges" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let table = filter_arg(step, "table")?;
            let return_code = driver.table_privileges(handle, catalog, schema, table);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLColumnPrivileges" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let table = filter_arg(step, "table")?;
            let column = filter_arg(step, "column")?;
            let return_code = driver.column_privileges(handle, catalog, schema, table, column);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLGetInfo" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let info_type = arg_i64(step, "infoType")?;
            let info_type = SQLUSMALLINT::try_from(info_type).map_err(|_| {
                format!(
                    "step '{}': infoType {info_type} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            let name = arg_str(step, "infoTypeName")?;
            let named = info_type_code(name)?;
            if named != info_type {
                return Err(format!(
                    "step '{}': infoTypeName '{name}' is {named}, but infoType is {info_type}",
                    step.id
                ));
            }
            let buffer_length = output_buffer_length(step)?;
            let null_value = info_value_null(step)?;
            let (return_code, bytes, string_length) =
                driver.get_info(handle, info_type, buffer_length, null_value);
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| get_info_result(info_type, null_value, &bytes, string_length));
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_DBC, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetFunctions" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let function_id = arg_i64(step, "functionId")?;
            let function_id = SQLUSMALLINT::try_from(function_id).map_err(|_| {
                format!(
                    "step '{}': functionId {function_id} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            // The numeric id is authoritative; the symbol is validated when
            // the capture records one.
            if let Some(name) = step
                .args
                .get("functionName")
                .and_then(serde_json::Value::as_str)
            {
                let named = function_id_code(name)?;
                if named != function_id {
                    return Err(format!(
                        "step '{}': functionName '{name}' is {named}, but functionId is {function_id}",
                        step.id
                    ));
                }
            }
            let (return_code, words) = driver.get_functions(handle, function_id);
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| get_functions_result(function_id, &words));
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_DBC, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLNativeSql" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            // The capture records the text or a JSON null. The buffer is
            // NUL-terminated like the capture tool's; `textLength` selects an
            // explicit prefix, and `appliedText` is reference-only.
            let mut text = match step.args.get("input") {
                None | Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::String(sql)) => {
                    let mut bytes = sql.as_bytes().to_vec();
                    bytes.push(0);
                    Some(bytes)
                }
                Some(other) => {
                    return Err(format!(
                        "step '{}': unsupported nativeSql input {other:?}",
                        step.id
                    ));
                }
            };
            let text_length = statement_text_length(step)?;
            let buffer_length =
                SQLINTEGER::try_from(arg_i64(step, "bufferLength")?).map_err(|_| {
                    format!(
                        "step '{}': bufferLength is outside the SQLINTEGER range",
                        step.id
                    )
                })?;
            let null_output = match arg_str(step, "outStatementText")? {
                "buffer" => false,
                "null" => true,
                other => {
                    return Err(format!(
                        "step '{}': unknown outStatementText kind '{other}'",
                        step.id
                    ));
                }
            };
            let (return_code, text_out, text_length_2) = driver.native_sql(
                handle,
                text.as_deref_mut(),
                text_length,
                buffer_length,
                null_output,
            );
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| serde_json::json!({ "text": text_out, "textLength": text_length_2 }));
            // Truncation is a warning (`SQL_SUCCESS_WITH_INFO`/`01004`), so
            // resolve the SQLSTATE for every non-success return.
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_DBC, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLNativeSqlW" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            // The input is decoded from JSON text into UTF-16LE code units and
            // NUL-terminated like the capture tool's; `textLength` selects an
            // explicit unit prefix, and `appliedText` is reference-only.
            let mut text = match step.args.get("input") {
                None | Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::String(sql)) => {
                    let mut units: Vec<u16> = sql.encode_utf16().collect();
                    units.push(0);
                    Some(units)
                }
                Some(other) => {
                    return Err(format!(
                        "step '{}': unsupported nativeSqlW input {other:?}",
                        step.id
                    ));
                }
            };
            let text_length = statement_text_length(step)?;
            let buffer_length =
                SQLINTEGER::try_from(arg_i64(step, "bufferLength")?).map_err(|_| {
                    format!(
                        "step '{}': bufferLength is outside the SQLINTEGER range",
                        step.id
                    )
                })?;
            let null_output = match arg_str(step, "outStatementText")? {
                "buffer" => false,
                "null" => true,
                other => {
                    return Err(format!(
                        "step '{}': unknown outStatementText kind '{other}'",
                        step.id
                    ));
                }
            };
            let (return_code, text_out, text_length_2) = driver.native_sql_w(
                handle,
                text.as_deref_mut(),
                text_length,
                buffer_length,
                null_output,
            );
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| serde_json::json!({ "text": text_out, "textLength": text_length_2 }));
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_DBC, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetDiagRec" => {
            let handle_type_name = arg_str(step, "handleType")?;
            let handle_type = handle_type_code(handle_type_name)?;
            let handle = state.handle_of_type(handle_type_name)?;
            let record = record_number(step)?;
            // The capture records no diagnostics for this step, so the
            // outcome carries only the return code.
            let (return_code, _) = driver.get_diag_rec(handle_type, handle, record);
            Ok(plain(return_code))
        }
        "SQLGetDiagField" => {
            let handle_type_name = arg_str(step, "handleType")?;
            let handle_type = handle_type_code(handle_type_name)?;
            let handle = state.handle_of_type(handle_type_name)?;
            match arg_str(step, "identifier")? {
                "SQL_DIAG_NUMBER" => {
                    let (return_code, count) = driver.get_diag_field(handle_type, handle);
                    Ok(ActualOutcome {
                        return_code,
                        sql_state: None,
                        native_error: None,
                        message: None,
                        result: Some(serde_json::json!({ "count": count })),
                    })
                }
                "SQL_DIAG_CURSOR_ROW_COUNT" => {
                    let (return_code, value) =
                        driver.get_diag_cursor_row_count(handle_type, handle);
                    Ok(ActualOutcome {
                        return_code,
                        sql_state: None,
                        native_error: None,
                        message: None,
                        result: Some(serde_json::json!({ "value": value })),
                    })
                }
                other => Err(format!("unsupported diagnostic identifier '{other}'")),
            }
        }
        other => Err(format!(
            "step '{}': call '{}' is not mapped by the replay runner",
            step.id, other
        )),
    }
}
/// An outcome with no derived diagnostic, for calls whose capture records
/// none (env allocation, diagnostic probes).
pub(super) fn plain(return_code: i16) -> ActualOutcome {
    ActualOutcome {
        return_code,
        sql_state: None,
        native_error: None,
        message: None,
        result: None,
    }
}

pub(super) fn outcome(
    driver: &dyn DriverApi,
    return_code: SQLRETURN,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    pick: DiagnosticPick,
) -> ActualOutcome {
    let sql_state = if return_code != crate::SQL_SUCCESS {
        resolve_sql_state(driver, handle_type, handle, pick)
    } else {
        None
    };
    ActualOutcome {
        return_code,
        sql_state,
        native_error: None,
        message: None,
        result: None,
    }
}

/// The parameter numbers a captured execute step records output values for.
pub(super) fn expected_output_parameters(step: &Step) -> Option<Vec<SQLUSMALLINT>> {
    let outputs = step.result.as_ref()?.get("outputs")?.as_array()?;
    let parameters: Vec<SQLUSMALLINT> = outputs
        .iter()
        .filter_map(|output| output.get("parameter")?.as_u64())
        .filter_map(|parameter| SQLUSMALLINT::try_from(parameter).ok())
        .collect();
    (!parameters.is_empty()).then_some(parameters)
}

/// Lowercase hexadecimal, matching the capture tool's output-buffer encoding.
pub(super) fn hex_lower(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap_or(());
        text
    })
}

/// Which diagnostic record the capture asserted: the first (default), or the
/// last (multi-record captures, like the connect informational records
/// before a truncation state).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DiagnosticPick {
    First,
    Last,
}

pub(super) fn diagnostic_pick(step: &Step) -> Result<DiagnosticPick, String> {
    match step.args.get("diagnostic") {
        None | Some(serde_json::Value::Null) => Ok(DiagnosticPick::First),
        Some(serde_json::Value::String(value)) if value == "first" => Ok(DiagnosticPick::First),
        Some(serde_json::Value::String(value)) if value == "last" => Ok(DiagnosticPick::Last),
        Some(other) => Err(format!(
            "step '{}': unknown diagnostic selection {other:?}",
            step.id
        )),
    }
}

/// The SQLSTATE of the record the capture selected: record 1 for `First`,
/// the record-count record for `Last`.
pub(super) fn resolve_sql_state(
    driver: &dyn DriverApi,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    pick: DiagnosticPick,
) -> Option<String> {
    match pick {
        DiagnosticPick::First => driver.get_diag_rec(handle_type, handle, 1).1,
        DiagnosticPick::Last => {
            let (return_code, count) = driver.get_diag_field(handle_type, handle);
            if return_code != crate::SQL_SUCCESS || count < 1 || count > i16::MAX as i32 {
                return None;
            }
            driver
                .get_diag_rec(handle_type, handle, count as SQLSMALLINT)
                .1
        }
    }
}
