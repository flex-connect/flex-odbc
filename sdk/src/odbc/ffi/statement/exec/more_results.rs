//! `SQLMoreResults` request step.

use super::*;

/// Request step for `SQLMoreResults`.
pub(super) fn run_more_results(command: MoreResultsCommand) -> SQLRETURN {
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
    let mut executing = stmt.deferred_executing_guard();
    match env.request_with_refresh_after_enqueue(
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
        || executing.activate(),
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
            // (ADR 0029 decision 3).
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
