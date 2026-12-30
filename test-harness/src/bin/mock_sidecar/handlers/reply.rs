use crate::*;

#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};

/// The result metadata of a DirectQuery case.
pub(crate) fn direct_query_result(case: &DirectQueryCase) -> ResultMeta {
    ResultMeta {
        columns: case
            .columns
            .iter()
            .map(|column| Column {
                name: column.name.clone(),
                type_code: column.type_code,
                column_size: column.column_size,
                decimal_digits: column.decimal_digits,
                nullable: column.nullable,
                nullability: known_nullability(column.nullable),
                detail: None,
            })
            .collect(),
    }
}

/// The one page of a DirectQuery case. The modeled result sets fit in a single
/// page, so `has_more` is false.
pub(crate) fn direct_query_page(case: &DirectQueryCase) -> Page {
    let row_count = case.rows.len() as u64;
    Page {
        rows: case
            .rows
            .iter()
            .map(|values| Row {
                bookmark: 0,
                cells: values
                    .iter()
                    .zip(&case.columns)
                    .map(|(text, column)| typed_cell(column.type_code, column.decimal_digits, text))
                    .collect(),
            })
            .collect(),
        has_more: false,
        first_row: if row_count == 0 { 0 } else { 1 },
        row_count,
    }
}
/// Answer a request whose ODBC function the mock advertises as unimplemented.
///
/// The declared list is the same `MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS` the
/// hello reply carries. A name with no mapped request (for example
/// `SQLGetData`) is advertised only and returns `None` here.
pub(crate) fn unimplemented_reply(
    request_id: u64,
    body: &request::Body,
    declared: &[String],
) -> Option<Response> {
    let declared = |function: &str| declared.iter().any(|name| name == function);
    let operation_failure = || {
        operation(
            request_id,
            false,
            "HYC00",
            "mock unimplemented function",
            0,
            None,
        )
    };
    let message = "mock unimplemented function".to_owned();
    match body {
        request::Body::GetTypeInfo(_) if declared("SQLGetTypeInfo") => Some(operation_failure()),
        request::Body::GetTables(_) if declared("SQLTables") => Some(operation_failure()),
        request::Body::GetColumns(_) if declared("SQLColumns") => Some(operation_failure()),
        request::Body::GetPrimaryKeys(_) if declared("SQLPrimaryKeys") => Some(operation_failure()),
        request::Body::GetForeignKeys(_) if declared("SQLForeignKeys") => Some(operation_failure()),
        request::Body::GetStatistics(_) if declared("SQLStatistics") => Some(operation_failure()),
        request::Body::GetSpecialColumns(_) if declared("SQLSpecialColumns") => {
            Some(operation_failure())
        }
        request::Body::GetProcedures(_) if declared("SQLProcedures") => Some(operation_failure()),
        request::Body::GetProcedureColumns(_) if declared("SQLProcedureColumns") => {
            Some(operation_failure())
        }
        request::Body::GetTablePrivileges(_) if declared("SQLTablePrivileges") => {
            Some(operation_failure())
        }
        request::Body::GetColumnPrivileges(_) if declared("SQLColumnPrivileges") => {
            Some(operation_failure())
        }
        request::Body::DescribeParam(_) if declared("SQLDescribeParam") => Some(response(
            request_id,
            response::Body::DescribeParam(DescribeParamResponse {
                success: false,
                sql_state: "HYC00".to_owned(),
                error_message: message,
                parameter: None,
                diagnostics: Vec::new(),
            }),
        )),
        request::Body::Prepare(_) if declared("SQLPrepare") => Some(operation_failure()),
        request::Body::ExecDirect(_) if declared("SQLExecDirect") || declared("SQLExecDirectW") => {
            Some(operation_failure())
        }
        request::Body::Execute(_) if declared("SQLExecute") => Some(operation_failure()),
        request::Body::Fetch(_) if declared("SQLFetch") => Some(operation_failure()),
        request::Body::MoreResults(_) if declared("SQLMoreResults") => Some(operation_failure()),
        request::Body::FreeCursor(_) if declared("SQLCloseCursor") => Some(operation_failure()),
        request::Body::EndTran(_) if declared("SQLEndTran") => Some(operation_failure()),
        request::Body::GetInfo(_) if declared("SQLGetInfo") => Some(response(
            request_id,
            response::Body::GetInfo(GetInfoResponse {
                success: false,
                sql_state: "HYC00".to_owned(),
                error_message: message,
                value: None,
                diagnostics: Vec::new(),
            }),
        )),
        request::Body::SetAttribute(set) => {
            let function = match set.scope {
                scope if scope == AttributeScope::Connection as i32 => "SQLSetConnectAttr",
                scope if scope == AttributeScope::Statement as i32 => "SQLSetStmtAttr",
                _ => return None,
            };
            declared(function).then(|| {
                response(
                    request_id,
                    response::Body::Attribute(AttributeResponse {
                        success: false,
                        sql_state: "HYC00".to_owned(),
                        error_message: message,
                        status: OperationStatus::Error as i32,
                        value: None,
                        diagnostics: Vec::new(),
                    }),
                )
            })
        }
        request::Body::GetAttribute(get) => {
            let function = match get.scope {
                scope if scope == AttributeScope::Connection as i32 => "SQLGetConnectAttr",
                scope if scope == AttributeScope::Statement as i32 => "SQLGetStmtAttr",
                _ => return None,
            };
            declared(function).then(|| {
                response(
                    request_id,
                    response::Body::Attribute(AttributeResponse {
                        success: false,
                        sql_state: "HYC00".to_owned(),
                        error_message: message,
                        status: OperationStatus::Error as i32,
                        value: None,
                        diagnostics: Vec::new(),
                    }),
                )
            })
        }
        _ => None,
    }
}
/// One bounded page of a static snapshot, addressed by a 1-based absolute
/// start row. `start_row` 0 is the initial page. An empty page echoes the
/// requested start; `row_count` repeats the snapshot's total.
pub(crate) fn static_page_from_rows(
    rows: &[Row],
    start_row: u64,
    max_rows: u32,
    max_bytes: u32,
) -> Page {
    let total = rows.len();
    let start = if start_row == 0 {
        0
    } else {
        usize::try_from(start_row - 1).unwrap_or(usize::MAX)
    };
    let first_row = if start_row > 0 {
        start_row
    } else if start >= total {
        0
    } else {
        (start + 1) as u64
    };
    // A static snapshot keeps the historical 500-row page cap.
    let rows_per_page = max_rows.min(DEFAULT_PAGE_ROWS);
    let (page_rows, next) = bounded_rows(
        rows,
        start,
        rows_per_page,
        max_bytes,
        first_row,
        total as u64,
    );
    Page {
        rows: page_rows,
        has_more: next < total,
        first_row,
        row_count: total as u64,
    }
}

/// Materialize a query's rows into a static snapshot, bounded by `row_limit`
/// when it is nonzero, and take the initial page.
pub(crate) fn static_snapshot(
    query: &str,
    row_limit: u64,
    max_rows: u32,
    max_bytes: u32,
) -> (StaticSnapshot, Page) {
    let mut rows = demo_page(query).rows;
    if row_limit > 0 {
        let limit = usize::try_from(row_limit).unwrap_or(usize::MAX);
        rows.truncate(limit);
    }
    // A bookmark is the row's 1-based position in the bounded snapshot
    // (ADR 0010 decision 12).
    for (index, row) in rows.iter_mut().enumerate() {
        row.bookmark = index as u64 + 1;
    }
    let page = static_page_from_rows(&rows, 0, max_rows, max_bytes);
    let deleted = vec![false; rows.len()];
    let locked = vec![false; rows.len()];
    let next_bookmark = rows.len() as u64 + 1;
    let columns = demo_result(query).columns;
    (
        StaticSnapshot {
            rows,
            deleted,
            locked,
            set_pos_calls: 0,
            columns,
            inserted: Vec::new(),
            next_bookmark,
        },
        page,
    )
}

/// A static-row bookmark target: a fetch-order row or an inserted row.
#[derive(Clone, Copy)]
pub(crate) enum BulkTarget {
    Static(usize),
    Inserted(usize),
}

/// The width of a snapshot's rows: its result columns, or the first static
/// row's cells when the metadata is empty.
pub(crate) fn snapshot_column_count(snapshot: &StaticSnapshot) -> usize {
    snapshot
        .columns
        .len()
        .max(snapshot.rows.first().map_or(0, |row| row.cells.len()))
}

/// Locate a 1-based bookmark in the snapshot: a fetch-order row or an inserted
/// row. Zero, missing, and out-of-range bookmarks are `HY111`; a tombstoned
/// row, static or inserted, is `HY109`.
pub(crate) fn locate_bookmark(
    snapshot: &StaticSnapshot,
    bookmark: u64,
) -> Result<BulkTarget, (&'static str, &'static str)> {
    if bookmark == 0 {
        return Err(("HY111", "invalid bookmark value"));
    }
    if bookmark <= snapshot.rows.len() as u64 {
        let index = usize::try_from(bookmark - 1).unwrap_or(usize::MAX);
        if snapshot.deleted[index] {
            Err(("HY109", "the target row was deleted"))
        } else {
            Ok(BulkTarget::Static(index))
        }
    } else if let Some(index) = snapshot
        .inserted
        .iter()
        .position(|row| row.bookmark == bookmark)
    {
        if snapshot.inserted[index].deleted {
            Err(("HY109", "the target row was deleted"))
        } else {
            Ok(BulkTarget::Inserted(index))
        }
    } else {
        Err(("HY111", "invalid bookmark value"))
    }
}

/// Locate a 1-based absolute static row for multirow `SQLSetPos`.
pub(crate) fn locate_absolute_row(
    snapshot: &StaticSnapshot,
    row_number: u64,
) -> Result<usize, (&'static str, &'static str)> {
    let index = usize::try_from(row_number.saturating_sub(1)).unwrap_or(usize::MAX);
    if row_number == 0 || index >= snapshot.rows.len() {
        return Err(("HY109", "row number is beyond the snapshot"));
    }
    if snapshot.deleted[index] {
        return Err(("HY109", "the target row was deleted"));
    }
    Ok(index)
}

/// Validate and apply bulk column values to one row, validating every column
/// before mutating so a rejected row keeps its previous cells.
pub(crate) fn apply_bulk_values(
    row: &mut Row,
    values: &[SetPosValue],
) -> Result<(), (&'static str, &'static str)> {
    let mut updates = Vec::with_capacity(values.len());
    for value in values {
        let column = usize::try_from(value.column).unwrap_or(usize::MAX);
        if column == 0 || column > row.cells.len() {
            return Err(("HY090", "invalid column number"));
        }
        updates.push((column - 1, value.value.clone().unwrap_or_else(null_cell)));
    }
    for (index, cell) in updates {
        row.cells[index] = cell;
    }
    Ok(())
}

/// Whether a 1-based request row matches a `MOCK_SIDECAR_BULK_*_ROW` knob.
/// The value is a comma/semicolon-separated row list; `0` or `all` matches
/// every row.
pub(crate) fn bulk_knob_matches(name: &str, row_number: usize) -> bool {
    let Some(value) = env_var(name) else {
        return false;
    };
    value
        .split([',', ';'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .any(|part| {
            part.eq_ignore_ascii_case("all")
                || part
                    .parse::<usize>()
                    .is_ok_and(|number| number == 0 || number == row_number)
        })
}

pub(crate) fn bulk_row_success(bookmark: u64, row: Option<Row>) -> BulkRowResult {
    BulkRowResult {
        success: true,
        sql_state: String::new(),
        error_message: String::new(),
        diagnostics: Vec::new(),
        row,
        bookmark,
    }
}

pub(crate) fn bulk_row_failure(state: &str, message: &str) -> BulkRowResult {
    BulkRowResult {
        success: false,
        sql_state: state.to_owned(),
        error_message: message.to_owned(),
        diagnostics: Vec::new(),
        row: None,
        bookmark: 0,
    }
}

pub(crate) fn bulk_row_warning(result: &mut BulkRowResult) {
    let state = env_var("MOCK_SIDECAR_BULK_WARN_SQLSTATE").unwrap_or_else(|| "01004".to_owned());
    result.diagnostics.push(Diagnostic {
        sql_state: state,
        native_error: 0,
        message: "mock bulk row warning".to_owned(),
        row_number: 0,
        column_number: 0,
        class_origin: String::new(),
    });
}

/// Serve one `bulk` request against the statement's static snapshot (ADR
/// 0040). The handler mutates the snapshot rows and inserted-row set; there is
/// no separate base table. A whole-request failure is the top-level
/// `OperationResponse`; per-row outcomes fill `bulk_rows` in request order.
pub(crate) fn bulk_reply(request_id: u64, session: &mut Session, bulk: BulkRequest) -> Response {
    let connection_id = bulk.connection_id;
    match session.connections.get(&connection_id) {
        None => {
            return operation(
                request_id,
                false,
                "HY000",
                "unknown connection id",
                connection_id,
                None,
            );
        }
        Some(false) => {
            return operation(
                request_id,
                false,
                "08003",
                "connection not open",
                connection_id,
                None,
            );
        }
        Some(true) => {}
    }
    if env_flag("MOCK_SIDECAR_BULK_WHOLE_FAIL") {
        let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
        let message =
            env_var("MOCK_SIDECAR_MESSAGE").unwrap_or_else(|| "mock bulk failure".to_owned());
        return operation(request_id, false, &state, &message, connection_id, None);
    }
    let bulk_operation = match BulkOperation::try_from(bulk.operation) {
        Ok(
            operation @ (BulkOperation::Add
            | BulkOperation::UpdateByBookmark
            | BulkOperation::DeleteByBookmark
            | BulkOperation::FetchByBookmark
            | BulkOperation::RefreshRows
            | BulkOperation::UpdateRows
            | BulkOperation::DeleteRows),
        ) => operation,
        Ok(BulkOperation::Unspecified) | Err(_) => {
            return operation(
                request_id,
                false,
                "HY092",
                "invalid bulk operation",
                connection_id,
                None,
            );
        }
    };
    let is_write = matches!(
        bulk_operation,
        BulkOperation::Add
            | BulkOperation::UpdateByBookmark
            | BulkOperation::DeleteByBookmark
            | BulkOperation::UpdateRows
            | BulkOperation::DeleteRows
    );
    if is_write && env_flag("MOCK_SIDECAR_BULK_NO_SET_POS") {
        return operation(
            request_id,
            false,
            "HYC00",
            "bulk writes require positioned-update support",
            connection_id,
            None,
        );
    }
    let Some(snapshot) = session
        .static_snapshots
        .get_mut(&(connection_id, bulk.statement_id))
    else {
        return operation(
            request_id,
            false,
            "HY010",
            "statement has no static snapshot",
            connection_id,
            None,
        );
    };
    let mut results = Vec::with_capacity(bulk.rows.len());
    for (index, row) in bulk.rows.into_iter().enumerate() {
        let row_number = index + 1;
        if bulk_knob_matches("MOCK_SIDECAR_BULK_FAIL_ROW", row_number) {
            let state =
                env_var("MOCK_SIDECAR_BULK_FAIL_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
            results.push(bulk_row_failure(&state, "mock bulk row failure"));
            continue;
        }
        let warn = bulk_knob_matches("MOCK_SIDECAR_BULK_WARN_ROW", row_number);
        let mut result = match bulk_operation {
            BulkOperation::Add => {
                let mut inserted = Row {
                    bookmark: 0,
                    cells: (0..snapshot_column_count(snapshot))
                        .map(|_| null_cell())
                        .collect(),
                };
                match apply_bulk_values(&mut inserted, &row.values) {
                    Err((state, message)) => bulk_row_failure(state, message),
                    Ok(()) => {
                        let bookmark = snapshot.next_bookmark;
                        snapshot.next_bookmark += 1;
                        inserted.bookmark = bookmark;
                        snapshot.inserted.push(StaticInsertedRow {
                            bookmark,
                            row: inserted,
                            deleted: false,
                        });
                        bulk_row_success(bookmark, None)
                    }
                }
            }
            BulkOperation::UpdateByBookmark => match locate_bookmark(snapshot, row.bookmark) {
                Err((state, message)) => bulk_row_failure(state, message),
                Ok(BulkTarget::Static(index)) => {
                    match apply_bulk_values(&mut snapshot.rows[index], &row.values) {
                        Err((state, message)) => bulk_row_failure(state, message),
                        Ok(()) => bulk_row_success(row.bookmark, None),
                    }
                }
                Ok(BulkTarget::Inserted(index)) => {
                    match apply_bulk_values(&mut snapshot.inserted[index].row, &row.values) {
                        Err((state, message)) => bulk_row_failure(state, message),
                        Ok(()) => bulk_row_success(row.bookmark, None),
                    }
                }
            },
            BulkOperation::DeleteByBookmark => match locate_bookmark(snapshot, row.bookmark) {
                Err((state, message)) => bulk_row_failure(state, message),
                Ok(BulkTarget::Static(index)) => {
                    snapshot.deleted[index] = true;
                    bulk_row_success(row.bookmark, None)
                }
                Ok(BulkTarget::Inserted(index)) => {
                    snapshot.inserted[index].deleted = true;
                    bulk_row_success(row.bookmark, None)
                }
            },
            BulkOperation::FetchByBookmark => match locate_bookmark(snapshot, row.bookmark) {
                Err((state, message)) => bulk_row_failure(state, message),
                Ok(BulkTarget::Static(index)) => {
                    let mut fetched = snapshot.rows[index].clone();
                    fetched.bookmark = row.bookmark;
                    bulk_row_success(row.bookmark, Some(fetched))
                }
                Ok(BulkTarget::Inserted(index)) => {
                    let mut fetched = snapshot.inserted[index].row.clone();
                    fetched.bookmark = row.bookmark;
                    bulk_row_success(row.bookmark, Some(fetched))
                }
            },
            BulkOperation::RefreshRows => match locate_absolute_row(snapshot, row.row_number) {
                Err((state, message)) => bulk_row_failure(state, message),
                Ok(index) => {
                    let mut refreshed = snapshot.rows[index].clone();
                    refreshed.bookmark = row.row_number;
                    bulk_row_success(row.row_number, Some(refreshed))
                }
            },
            BulkOperation::UpdateRows => match locate_absolute_row(snapshot, row.row_number) {
                Err((state, message)) => bulk_row_failure(state, message),
                Ok(index) => match apply_bulk_values(&mut snapshot.rows[index], &row.values) {
                    Err((state, message)) => bulk_row_failure(state, message),
                    Ok(()) => bulk_row_success(row.row_number, None),
                },
            },
            BulkOperation::DeleteRows => match locate_absolute_row(snapshot, row.row_number) {
                Err((state, message)) => bulk_row_failure(state, message),
                Ok(index) => {
                    snapshot.deleted[index] = true;
                    bulk_row_success(row.row_number, None)
                }
            },
            BulkOperation::Unspecified => unreachable!("unspecified bulk operation rejected above"),
        };
        if warn && result.success {
            bulk_row_warning(&mut result);
        }
        results.push(result);
    }
    let reply = response(
        request_id,
        response::Body::Operation(OperationResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            connection_id,
            result: None,
            page: None,
            status: OperationStatus::Success as i32,
            affected_rows: None,
            affected_rows_unavailable: None,
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
            parameter_rows: Vec::new(),
            bulk_rows: results,
        }),
    );
    let reply_limit = env_var("MOCK_SIDECAR_BULK_REPLY_LIMIT")
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|limit| *limit > 0)
        .unwrap_or(MAX_MESSAGE_SIZE);
    if reply.encoded_len() > reply_limit {
        return operation(
            request_id,
            false,
            "HY000",
            "the bulk reply exceeds the 64 MiB message bound",
            connection_id,
            None,
        );
    }
    reply
}

/// Serve one `set_pos` against the statement's static snapshot (ADR 0010
/// decision 13). `SQL_POSITION` reaches the wire only when it carries a
/// LockType other than `SQL_LOCK_NO_CHANGE`. A refresh replies with the
/// one-row page at the target's absolute position, an update rewrites the
/// snapshot cells, a delete tombstones the row so later row operations on it
/// are `HY109`, and a Position does no data work. The lock type applies after
/// the operation: `EXCLUSIVE`/`UNLOCK` set or clear the row's exclusive lock
/// in the snapshot (repeating either is idempotent), and a delete clears the
/// lock so a tombstoned row is never reported locked. The report records
/// `set_pos row=<n> operation=<op> lock_type=<lock>` for every call and
/// `set_pos_state row=<n> locked=<bool> deleted=<bool>` after a success.
///
/// `MOCK_SIDECAR_SET_POS_REFRESH_FAIL` fails the follow-up REFRESH (any
/// REFRESH after an earlier set_pos on the same snapshot): `empty-page`,
/// `no-data`, `error` (`MOCK_SIDECAR_SQLSTATE`/`MOCK_SIDECAR_MESSAGE`),
/// `unexpected`, `cursor-closed`, `hang` (holds past the query deadline), or
/// `transport` (the first set_pos succeeds and the mock exits on the next
/// request, so the follow-up REFRESH fails on the transport). The second
/// return value asks dispatch to set `die_after`.
pub(crate) fn set_pos_reply(
    request_id: u64,
    session: &mut Session,
    set: SetPosRequest,
) -> (Response, bool) {
    let connection_id = set.connection_id;
    match session.connections.get(&connection_id) {
        None => {
            return (
                operation(
                    request_id,
                    false,
                    "HY000",
                    "unknown connection id",
                    connection_id,
                    None,
                ),
                false,
            );
        }
        Some(false) => {
            return (
                operation(
                    request_id,
                    false,
                    "08003",
                    "connection not open",
                    connection_id,
                    None,
                ),
                false,
            );
        }
        Some(true) => {}
    }
    let Some(snapshot) = session
        .static_snapshots
        .get_mut(&(connection_id, set.statement_id))
    else {
        return (
            operation(
                request_id,
                false,
                "HY010",
                "statement has no static snapshot",
                connection_id,
                None,
            ),
            false,
        );
    };
    report_line(&format!(
        "set_pos row={} operation={} lock_type={}",
        set.row_number, set.operation, set.lock_type
    ));
    let call_number = snapshot.set_pos_calls;
    snapshot.set_pos_calls += 1;
    let operation_code = SetPosOperation::try_from(set.operation);
    let follow_up_refresh = operation_code == Ok(SetPosOperation::Refresh) && call_number > 0;
    let refresh_fail = env_var("MOCK_SIDECAR_SET_POS_REFRESH_FAIL");
    if follow_up_refresh {
        match refresh_fail.as_deref() {
            Some("empty-page") => {
                return (
                    operation(
                        request_id,
                        true,
                        "",
                        "",
                        connection_id,
                        Some(Page {
                            rows: Vec::new(),
                            has_more: false,
                            first_row: set.row_number,
                            row_count: snapshot.rows.len() as u64,
                        }),
                    ),
                    false,
                );
            }
            Some("no-data") => {
                return (
                    operation_with_status(
                        request_id,
                        OperationStatus::NoData,
                        "",
                        "",
                        connection_id,
                        None,
                        None,
                    ),
                    false,
                );
            }
            Some("error") => {
                let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                let message = env_var("MOCK_SIDECAR_MESSAGE")
                    .unwrap_or_else(|| "set_pos refresh failed".to_owned());
                return (
                    operation_with_status(
                        request_id,
                        OperationStatus::Error,
                        &state,
                        &message,
                        connection_id,
                        None,
                        None,
                    ),
                    false,
                );
            }
            Some("unexpected") => return (unexpected_body(request_id), false),
            Some("hang") => hold(HangMode::Bounded),
            Some("cursor-closed") => {
                return (
                    operation(
                        request_id,
                        false,
                        "HY010",
                        "statement has no static snapshot",
                        connection_id,
                        None,
                    ),
                    false,
                );
            }
            _ => {}
        }
    }
    if set.row_number == 0 {
        return (
            operation(
                request_id,
                false,
                "HY109",
                "row number 0 is not a positioned row",
                connection_id,
                None,
            ),
            false,
        );
    }
    let index = usize::try_from(set.row_number - 1).unwrap_or(usize::MAX);
    if index >= snapshot.rows.len() {
        return (
            operation(
                request_id,
                false,
                "HY109",
                "row number is beyond the snapshot",
                connection_id,
                None,
            ),
            false,
        );
    }
    if snapshot.deleted[index] {
        return (
            operation(
                request_id,
                false,
                "HY109",
                "the target row was deleted",
                connection_id,
                None,
            ),
            false,
        );
    }
    if set.lock_type > 2 {
        return (
            operation(
                request_id,
                false,
                "HY092",
                "invalid SQLSetPos lock type",
                connection_id,
                None,
            ),
            false,
        );
    }
    let mut page = None;
    match operation_code {
        Ok(SetPosOperation::Refresh) => {
            let row = snapshot.rows[index].clone();
            page = Some(Page {
                rows: vec![row],
                has_more: false,
                first_row: set.row_number,
                row_count: snapshot.rows.len() as u64,
            });
        }
        Ok(SetPosOperation::Update) => {
            let row = &mut snapshot.rows[index];
            for value in set.values {
                let column = usize::try_from(value.column).unwrap_or(usize::MAX);
                if column == 0 || column > row.cells.len() {
                    return (
                        operation(
                            request_id,
                            false,
                            "HY090",
                            "invalid column number",
                            connection_id,
                            None,
                        ),
                        false,
                    );
                }
                row.cells[column - 1] = value.value.unwrap_or_default();
            }
        }
        Ok(SetPosOperation::Delete) => {
            snapshot.deleted[index] = true;
            snapshot.locked[index] = false;
        }
        Ok(SetPosOperation::Position) => {}
        Ok(SetPosOperation::Unspecified) | Err(_) => {
            return (
                operation(
                    request_id,
                    false,
                    "HY092",
                    "invalid SQLSetPos operation",
                    connection_id,
                    None,
                ),
                false,
            );
        }
    }
    match set.lock_type {
        0 => {}
        1 => {
            if !snapshot.deleted[index] {
                snapshot.locked[index] = true;
            }
        }
        2 => snapshot.locked[index] = false,
        _ => unreachable!("validated lock_type above"),
    }
    report_line(&format!(
        "set_pos_state row={} locked={} deleted={}",
        set.row_number, snapshot.locked[index], snapshot.deleted[index]
    ));
    let die_after = refresh_fail.as_deref() == Some("transport") && call_number == 0;
    (
        operation(request_id, true, "", "", connection_id, page),
        die_after,
    )
}
/// The wide-decimal fixture's value: `10^38 - 1` for the plain query, or the
/// substituted bound literal for the parameterized echo.
pub(crate) fn wide_decimal_value(query: &str) -> Option<String> {
    let normalized = normalize_sql(query);
    if normalized == WIDE_DECIMAL_QUERY {
        return Some(WIDE_DECIMAL_VALUE.to_owned());
    }
    normalized
        .strip_prefix(WIDE_DECIMAL_PARAMETER_PREFIX)
        .map(str::trim)
        .filter(|literal| {
            !literal.is_empty()
                && literal
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b'-')
        })
        .map(str::to_owned)
}

/// The result metadata the mock returns for a query.
pub(crate) fn demo_result(query: &str) -> ResultMeta {
    if wide_decimal_value(query).is_some() {
        return ResultMeta {
            columns: vec![Column {
                name: "wide_decimal".to_owned(),
                type_code: SQL_DECIMAL,
                column_size: 38,
                decimal_digits: 0,
                nullable: false,
                nullability: known_nullability(false),
                detail: None,
            }],
        };
    }
    if let Some(case) = direct_query_case(query) {
        return direct_query_result(case);
    }
    if let Some(case) = golden_case(query) {
        return ResultMeta {
            columns: case
                .columns
                .iter()
                .map(|column| Column {
                    name: column.name.to_owned(),
                    type_code: column.type_code,
                    column_size: column.column_size,
                    decimal_digits: column.decimal_digits,
                    nullable: column.nullable,
                    nullability: known_nullability(column.nullable),
                    detail: None,
                })
                .collect(),
        };
    }

    if modeled_batch_select(query) {
        return batch_select_result(query);
    }

    if normalize_sql(query) == WIDE_ROW_QUERY {
        return ResultMeta {
            columns: (1..=WIDE_ROW_COLUMNS)
                .map(|number| Column {
                    name: format!("c{number}"),
                    type_code: SQL_DOUBLE,
                    column_size: 15,
                    decimal_digits: 0,
                    nullable: false,
                    nullability: known_nullability(false),
                    detail: None,
                })
                .collect(),
        };
    }

    if normalize_sql(query) == UNKNOWN_NULLABILITY_QUERY {
        return ResultMeta {
            columns: vec![Column {
                name: "unknown_nullability".to_owned(),
                type_code: SQL_INTEGER,
                column_size: 10,
                decimal_digits: 0,
                nullable: false,
                nullability: Some(SQL_NULLABLE_UNKNOWN),
                detail: None,
            }],
        };
    }

    let normalized = normalize_sql(query);
    if normalized == DESCRIPTOR_COLUMNS_QUERY {
        return descriptor_columns_result();
    }
    if normalized == INTERVAL_SQL_YEAR_QUERY || normalized == INTERVAL_SQL_SECOND_QUERY {
        let (name, type_code, column_size) = if normalized == INTERVAL_SQL_YEAR_QUERY {
            ("iv_col", SQL_INTERVAL_YEAR, 18)
        } else {
            ("iv_sec", SQL_INTERVAL_SECOND, 22)
        };
        return ResultMeta {
            columns: vec![Column {
                name: name.to_owned(),
                type_code,
                column_size,
                decimal_digits: 0,
                nullable: false,
                nullability: known_nullability(false),
                detail: None,
            }],
        };
    }

    let (name, type_code, column_size, nullable) =
        if normalize_sql(query) == "select n from many_rows" {
            ("n", 4, 10, false)
        } else if query.contains("select cast(null as int) as nullable_value") {
            ("nullable_value", 4, 10, true)
        } else if query.contains("select 'ab😀cd' as pair_text") {
            ("pair_text", -9, 6, false)
        } else if query.contains("select '😀' as pair_text") {
            ("pair_text", -9, 2, false)
        } else if query.contains("select name from customers where customer_id = ")
            || query.contains("select name from customers where name = ")
            || query.contains("select name from customers where created_at = ")
            || query.contains("select name from customers where cast(created_at as date) = ")
            || query.contains("select name from customers order by customer_id")
            || normalize_sql(query).ends_with("select name from customers where 1 = 0")
        {
            ("name", -9, 64, false)
        } else {
            ("customer_id", 4, 10, false)
        };
    ResultMeta {
        columns: vec![Column {
            name: name.to_owned(),
            type_code,
            column_size,
            decimal_digits: 0,
            nullable,
            nullability: known_nullability(nullable),
            detail: None,
        }],
    }
}

/// The captured metadata of the seven-column descriptor-field probe.
fn descriptor_columns_result() -> ResultMeta {
    let column = |name: &str, type_code: i32, column_size: u64, decimal_digits: i32| Column {
        name: name.to_owned(),
        type_code,
        column_size,
        decimal_digits,
        nullable: false,
        nullability: known_nullability(false),
        detail: None,
    };
    ResultMeta {
        columns: vec![
            column("customer_id", SQL_INTEGER, 10, 0),
            column("name", SQL_WVARCHAR, 64, 0),
            column("country", SQL_VARCHAR, 2, 0),
            column("credit_limit", SQL_DECIMAL, 10, 2),
            column("active", SQL_BIT, 1, 0),
            column("created_at", SQL_TYPE_TIMESTAMP, 23, 3),
            column("rating", SQL_FLOAT, 53, 0),
        ],
    }
}

/// The metadata of the modeled batch result sets, matching the SQL Server
/// capture's column list for the SQLMoreResults scenarios.
pub(crate) fn batch_select_result(query: &str) -> ResultMeta {
    let integer = |name: &str| Column {
        name: name.to_owned(),
        type_code: SQL_INTEGER,
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
        nullability: known_nullability(false),
        detail: None,
    };
    let columns = match normalize_sql(query).as_str() {
        "select customer_id, name from customers where customer_id <= 2 order by customer_id" => {
            vec![
                integer("customer_id"),
                Column {
                    name: "name".to_owned(),
                    type_code: SQL_WVARCHAR,
                    column_size: 64,
                    decimal_digits: 0,
                    nullable: false,
                    nullability: known_nullability(false),
                    detail: None,
                },
            ]
        }
        "select customer_id from customers where customer_id <= 2 order by customer_id" => {
            vec![integer("customer_id")]
        }
        "select order_id, customer_id, revenue from orders where order_id <= 1003 order by order_id" =>
        {
            vec![
                integer("order_id"),
                integer("customer_id"),
                Column {
                    name: "revenue".to_owned(),
                    type_code: SQL_DECIMAL,
                    column_size: 10,
                    decimal_digits: 2,
                    nullable: false,
                    nullability: known_nullability(false),
                    detail: None,
                },
            ]
        }
        "select order_id from orders where order_id <= 1003 order by order_id" => {
            vec![integer("order_id")]
        }
        _ => Vec::new(),
    };
    ResultMeta { columns }
}

/// The first page of a modeled batch result set. The fixture's sets are small
/// enough that one page holds every row.
pub(crate) fn batch_select_page(query: &str) -> Page {
    let rows = match normalize_sql(query).as_str() {
        "select customer_id, name from customers where customer_id <= 2 order by customer_id" => {
            vec![
                Row {
                    bookmark: 0,
                    cells: vec![integer_cell(1), text_cell("Alice")],
                },
                Row {
                    bookmark: 0,
                    cells: vec![integer_cell(2), text_cell("Bob")],
                },
            ]
        }
        "select customer_id from customers where customer_id <= 2 order by customer_id" => {
            vec![
                Row {
                    bookmark: 0,
                    cells: vec![integer_cell(1)],
                },
                Row {
                    bookmark: 0,
                    cells: vec![integer_cell(2)],
                },
            ]
        }
        "select order_id, customer_id, revenue from orders where order_id <= 1003 order by order_id" =>
        {
            vec![
                Row {
                    bookmark: 0,
                    cells: vec![
                        integer_cell(1001),
                        integer_cell(1),
                        typed_cell(SQL_DECIMAL, 2, "100.00"),
                    ],
                },
                Row {
                    bookmark: 0,
                    cells: vec![
                        integer_cell(1002),
                        integer_cell(2),
                        typed_cell(SQL_DECIMAL, 2, "200.50"),
                    ],
                },
                Row {
                    bookmark: 0,
                    cells: vec![
                        integer_cell(1003),
                        integer_cell(3),
                        typed_cell(SQL_DECIMAL, 2, "50.25"),
                    ],
                },
            ]
        }
        "select order_id from orders where order_id <= 1003 order by order_id" => vec![
            Row {
                bookmark: 0,
                cells: vec![integer_cell(1001)],
            },
            Row {
                bookmark: 0,
                cells: vec![integer_cell(1002)],
            },
            Row {
                bookmark: 0,
                cells: vec![integer_cell(1003)],
            },
        ],
        _ => Vec::new(),
    };
    Page {
        rows,
        has_more: false,
        ..Default::default()
    }
}

/// The first page the mock returns for a query.
pub(crate) fn demo_page(query: &str) -> Page {
    if let Some(value) = wide_decimal_value(query) {
        return page_from_typed(&[&value], SQL_DECIMAL, 0);
    }
    if let Some(case) = direct_query_case(query) {
        return direct_query_page(case);
    }
    if modeled_batch_select(query) {
        return batch_select_page(query);
    }
    // The match is exact so a numeric prefix such as `where 1 = 0.5` is not
    // treated as the empty-result query.
    if normalize_sql(query).ends_with("where 1 = 0") {
        return Page::default();
    }
    if normalize_sql(query) == "select n from many_rows" {
        return Page {
            rows: (1..=MANY_ROW_COUNT as i64)
                .map(|value| Row {
                    bookmark: 0,
                    cells: vec![integer_cell(value)],
                })
                .collect(),
            has_more: false,
            ..Default::default()
        };
    }
    if normalize_sql(query) == WIDE_ROW_QUERY {
        return Page {
            rows: vec![Row {
                bookmark: 0,
                cells: (0..WIDE_ROW_COLUMNS)
                    .map(|_| typed_cell(SQL_DOUBLE, 0, "1.5"))
                    .collect(),
            }],
            has_more: false,
            ..Default::default()
        };
    }
    if normalize_sql(query) == UNKNOWN_NULLABILITY_QUERY {
        return page_from_typed(&["1"], SQL_INTEGER, 0);
    }
    if normalize_sql(query) == INTERVAL_SQL_YEAR_QUERY {
        return page_from_typed(&["INTERVAL '123' YEAR(3)"], SQL_INTERVAL_YEAR, 0);
    }
    if normalize_sql(query) == INTERVAL_SQL_SECOND_QUERY {
        return page_from_typed(&["INTERVAL '59.163' SECOND(3)"], SQL_INTERVAL_SECOND, 0);
    }
    if query.contains("select 'ab😀cd' as pair_text") {
        return page_from_typed(&["ab😀cd"], SQL_WVARCHAR, 0);
    }
    if query.contains("select '😀' as pair_text") {
        return page_from_typed(&["😀"], SQL_WVARCHAR, 0);
    }
    if let Some(case) = golden_case(query) {
        return page_from_rows(&case.rows(), case.columns);
    }
    if query
        .contains("select cast(null as int) as nullable_value from customers order by customer_id")
    {
        // One NULL per customer, as the SQL Server capture returns; the plain
        // literal below has no FROM and is a single row.
        return Page {
            rows: (0..DEMO_ROW_COUNT)
                .map(|_| Row {
                    bookmark: 0,
                    cells: vec![Cell {
                        null: true,
                        ..Default::default()
                    }],
                })
                .collect(),
            has_more: false,
            ..Default::default()
        };
    }
    if query.contains("select cast(null as int) as nullable_value") {
        return Page {
            rows: vec![Row {
                bookmark: 0,
                cells: vec![Cell {
                    null: true,
                    ..Default::default()
                }],
            }],
            has_more: false,
            ..Default::default()
        };
    }
    if query.contains("select name from customers order by customer_id") {
        return page_from_typed(
            &["Alice", "Bob", "Carol", "Dan", "Eve", "Frank"],
            SQL_WVARCHAR,
            0,
        );
    }
    if let Some(id) = customer_id_literal(query) {
        // The substituted literal is what a parameterized lookup filters on; a
        // NULL or non-integer literal matches no row.
        let names = ["Alice", "Bob", "Carol", "Dan", "Eve", "Frank"];
        return match id.parse::<usize>() {
            Ok(id) if (1..=names.len()).contains(&id) => {
                page_from_typed(&[names[id - 1]], SQL_WVARCHAR, 0)
            }
            _ => Page::default(),
        };
    }
    if let Some(literal) = predicate_literal(query, "where name = ") {
        let name = sql_text_literal(&literal);
        return match name.as_deref().and_then(customer_by_name) {
            Some(customer) => page_from_typed(&[customer], SQL_WVARCHAR, 0),
            None => Page::default(),
        };
    }
    if let Some(literal) = predicate_literal(query, "where created_at = ") {
        let timestamp = sql_text_literal(&literal);
        return match timestamp.as_deref().and_then(customer_by_created_at) {
            Some(customer) => page_from_typed(&[customer], SQL_WVARCHAR, 0),
            None => Page::default(),
        };
    }
    if let Some(literal) = predicate_literal(query, "where cast(created_at as date) = ") {
        let timestamp = sql_text_literal(&literal);
        return match timestamp
            .as_deref()
            .and_then(|timestamp| timestamp.get(..10))
            .and_then(customer_by_created_date)
        {
            Some(customer) => page_from_typed(&[customer], SQL_WVARCHAR, 0),
            None => Page::default(),
        };
    }
    if query.contains("select customer_id from customers order by customer_id") {
        return page_from_typed(&["1", "2", "3", "4", "5", "6"], SQL_INTEGER, 0);
    }
    Page {
        rows: (0..DEMO_ROW_COUNT).map(|_| Row::default()).collect(),
        has_more: false,
        ..Default::default()
    }
}

pub(crate) fn page_from_typed(values: &[&str], type_code: i32, decimal_digits: i32) -> Page {
    Page {
        rows: values
            .iter()
            .map(|value| Row {
                bookmark: 0,
                cells: vec![typed_cell(type_code, decimal_digits, value)],
            })
            .collect(),
        has_more: false,
        ..Default::default()
    }
}

pub(crate) fn page_from_rows(rows: &[Vec<Option<&'static str>>], columns: &[GoldenColumn]) -> Page {
    for values in rows {
        assert_eq!(
            values.len(),
            columns.len(),
            "a golden row must have one value per column"
        );
    }
    Page {
        rows: rows
            .iter()
            .map(|values| Row {
                bookmark: 0,
                cells: values
                    .iter()
                    .zip(columns)
                    .map(|(value, column)| golden_cell(column, *value))
                    .collect(),
            })
            .collect(),
        has_more: false,
        ..Default::default()
    }
}

/// Parse one golden text literal into the typed value its column describes; a
/// missing literal is a NULL cell.
pub(crate) fn golden_cell(column: &GoldenColumn, value: Option<&str>) -> Cell {
    match value {
        Some(text) => typed_cell(column.type_code, column.decimal_digits, text),
        None => Cell {
            null: true,
            ..Default::default()
        },
    }
}

/// The first page of a golden case, bounded by the execute request's
/// `max_rows`; any remainder is retained for the statement's next fetch.
/// Returns `None` when the SQL is not a golden case.
pub(crate) fn golden_page(
    session: &mut Session,
    connection_id: u64,
    statement_id: u64,
    query: &str,
    max_rows: u32,
    max_bytes: u32,
) -> Option<Page> {
    let case = golden_case(query)?;
    let full = page_from_rows(&case.rows(), case.columns);
    let total = full.rows.len();
    let (rows, next) = bounded_rows(
        &full.rows,
        0,
        max_rows,
        max_bytes,
        full.first_row,
        full.row_count,
    );
    let has_more = next < total;
    if has_more {
        session.pending_fetch.insert(
            (connection_id, statement_id),
            Page {
                rows: full.rows[next..].to_vec(),
                has_more: false,
                ..Default::default()
            },
        );
        report_line(&format!(
            "golden_page {connection_id} {statement_id} rows={} has_more={} remaining={}",
            rows.len(),
            has_more,
            total - next,
        ));
    }
    Some(Page {
        rows,
        has_more,
        ..full
    })
}

/// The effective page bound `golden_page` uses: the request's `max_rows`, or
/// the default when the request left it at zero, clamped to the protocol
/// maximum.
pub(crate) fn effective_page_bound(max_rows: u32) -> u32 {
    let requested = if max_rows == 0 {
        DEFAULT_PAGE_ROWS
    } else {
        max_rows
    };
    requested.min(flex_odbc_proto::PROTOCOL_MAX_ROWS)
}

/// The number of bytes a varint needs.
pub(crate) fn varint_len(value: u64) -> usize {
    let mut value = value;
    let mut len = 1;
    while value >= 0x80 {
        value >>= 7;
        len += 1;
    }
    len
}

/// The encoded length of a `Page` carrying `row_lens`, without building it.
///
/// Repeated message fields cost a one-byte tag, the length varint, and the
/// row; proto3 omits zero-valued scalars.
pub(crate) fn page_len(
    row_lens: &[usize],
    has_more: bool,
    first_row: u64,
    row_count: u64,
) -> usize {
    let mut len = 0;
    for &row in row_lens {
        len += 1 + varint_len(row as u64) + row;
    }
    if has_more {
        len += 2;
    }
    if first_row != 0 {
        len += 1 + varint_len(first_row);
    }
    if row_count != 0 {
        len += 1 + varint_len(row_count);
    }
    len
}

/// Take the rows for one page from `rows[start..]`, stopping at the row count
/// or the encoded `Page` length, whichever comes first.
///
/// At least one row is taken when the source has one, so a row larger than the
/// byte budget becomes a one-row page. `max_bytes = 0` disables the byte stop.
/// Returns the page rows and the index of the next unconsumed row.
pub(crate) fn bounded_rows(
    rows: &[Row],
    start: usize,
    max_rows: u32,
    max_bytes: u32,
    first_row: u64,
    row_count: u64,
) -> (Vec<Row>, usize) {
    let end = start
        .saturating_add(effective_page_bound(max_rows) as usize)
        .min(rows.len());
    if max_bytes == 0 {
        return (rows[start..end].to_vec(), end);
    }

    let budget = max_bytes as usize;
    let mut row_lens = Vec::with_capacity(end - start);
    let mut taken = Vec::with_capacity(end - start);
    let mut next = start;
    for (offset, row) in rows[start..end].iter().enumerate() {
        row_lens.push(row.encoded_len());
        let has_more = start + offset + 1 < rows.len();
        if page_len(&row_lens, has_more, first_row, row_count) > budget && !taken.is_empty() {
            break;
        }
        taken.push(row.clone());
        next = start + offset + 1;
    }
    (taken, next)
}

/// Take one bounded page from the statement's retained remainder, keeping any
/// rows that do not fit for the next fetch.
pub(crate) fn take_pending_page(
    session: &mut Session,
    key: (u64, u64),
    max_rows: u32,
    max_bytes: u32,
) -> Page {
    let Some(page) = session.pending_fetch.remove(&key) else {
        return Page::default();
    };
    let total = page.rows.len();
    let (rows, next) = bounded_rows(
        &page.rows,
        0,
        max_rows,
        max_bytes,
        page.first_row,
        page.row_count,
    );
    let has_more = next < total;
    if has_more {
        session.pending_fetch.insert(
            key,
            Page {
                rows: page.rows[next..].to_vec(),
                has_more: false,
                first_row: page.first_row,
                row_count: page.row_count,
            },
        );
    }
    Page {
        rows,
        has_more,
        first_row: page.first_row,
        row_count: page.row_count,
    }
}

/// A one-row page whose encoded reply exceeds the 64 MiB transport bound.
pub(crate) fn oversize_page() -> Page {
    let text = "x".repeat(64 * 1024 * 1024 + 1);
    Page {
        rows: vec![Row {
            cells: vec![text_cell(&text)],
            bookmark: 0,
        }],
        ..Default::default()
    }
}

/// The mock's `MOCK_SIDECAR_REQUIRE_MAX_BYTES`/`MOCK_SIDECAR_REQUIRE_MAX_ROWS`/// assertions: every page-carrying request must carry the host's page bounds.
pub(crate) fn page_bounds_violation(body: &request::Body) -> Option<&'static str> {
    let (max_rows, max_bytes) = match body {
        request::Body::Execute(r) => (r.max_rows, r.max_bytes),
        request::Body::ExecDirect(r) => (r.max_rows, r.max_bytes),
        request::Body::Fetch(r) => (r.max_rows, r.max_bytes),
        request::Body::MoreResults(r) => (r.max_rows, r.max_bytes),
        request::Body::GetTypeInfo(r) => (r.max_rows, r.max_bytes),
        request::Body::GetTables(r) => (r.max_rows, r.max_bytes),
        request::Body::GetColumns(r) => (r.max_rows, r.max_bytes),
        request::Body::GetPrimaryKeys(r) => (r.max_rows, r.max_bytes),
        request::Body::GetStatistics(r) => (r.max_rows, r.max_bytes),
        request::Body::GetSpecialColumns(r) => (r.max_rows, r.max_bytes),
        request::Body::GetProcedures(r) => (r.max_rows, r.max_bytes),
        request::Body::GetProcedureColumns(r) => (r.max_rows, r.max_bytes),
        request::Body::GetTablePrivileges(r) => (r.max_rows, r.max_bytes),
        request::Body::GetColumnPrivileges(r) => (r.max_rows, r.max_bytes),
        request::Body::GetForeignKeys(r) => (r.max_rows, r.max_bytes),
        _ => return None,
    };
    if env_var("MOCK_SIDECAR_REQUIRE_MAX_BYTES").as_deref() == Some("1") && max_bytes == 0 {
        return Some("MOCK_SIDECAR_REQUIRE_MAX_BYTES: the request carried no max_bytes");
    }
    if let Some(minimum) =
        env_var("MOCK_SIDECAR_REQUIRE_MAX_ROWS").and_then(|value| value.parse::<u32>().ok())
        && max_rows < minimum
    {
        return Some("MOCK_SIDECAR_REQUIRE_MAX_ROWS: max_rows is below the minimum");
    }
    None
}

/// One prebuilt `bench` reply: the result metadata, the first page, and the
/// remainder the fetch handler serves later, if the result spans more pages.
#[derive(Clone)]
pub(crate) struct BenchEntry {
    pub(crate) result: ResultMeta,
    pub(crate) page: Page,
    pub(crate) remainder: Option<Page>,
}

/// Build the `bench` entry for one raw query text and effective page bound with
/// the same `ok` builders: `demo_result` for the metadata, and the
/// `golden_page` split plus `demo_page` fallback for the pages. Pure, so it
/// never touches a session.
pub(crate) fn build_bench_entry(query: &str, page_bound: u32) -> BenchEntry {
    let result = demo_result(query);
    let Some(case) = golden_case(query) else {
        return BenchEntry {
            result,
            page: demo_page(query),
            remainder: None,
        };
    };
    let mut page = page_from_rows(&case.rows(), case.columns);
    let size = usize::try_from(page_bound).unwrap_or(usize::MAX);
    let remainder = if page.rows.len() > size {
        let remaining = page.rows.split_off(size);
        page.has_more = true;
        Some(Page {
            rows: remaining,
            has_more: false,
            ..Default::default()
        })
    } else {
        None
    };
    BenchEntry {
        result,
        page,
        remainder,
    }
}

/// The process-wide `bench` cache, keyed by the exact raw query text and the
/// effective page bound, so the two raw spellings the `ok` builders route
/// differently never share an entry.
pub(crate) static BENCH_CACHE: OnceLock<Mutex<HashMap<(String, u32), BenchEntry>>> =
    OnceLock::new();

/// Counts `bench` cache builds so a unit test can prove a repeated key clones
/// instead of building again.
#[cfg(test)]
pub(crate) static BENCH_BUILDS: AtomicUsize = AtomicUsize::new(0);

/// The `bench` entry for one raw query text, built once per key and cloned
/// afterwards.
pub(crate) fn bench_entry(query: &str, page_bound: u32) -> BenchEntry {
    let cache = BENCH_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (query.to_owned(), page_bound);
    let entry = {
        let mut entries = cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(entry) = entries.get(&key) {
            return entry.clone();
        }
        #[cfg(test)]
        BENCH_BUILDS.fetch_add(1, Ordering::SeqCst);
        let entry = build_bench_entry(query, page_bound);
        entries.insert(key, entry.clone());
        entry
    };
    report_line(&format!("bench_build {query} {page_bound}"));
    entry
}

// Fixture cell text is valid for its declared type; a malformed fixture
// panics with the offending value.
#[allow(clippy::panic)]
pub(crate) fn typed_cell(type_code: i32, decimal_digits: i32, text: &str) -> Cell {
    let kind = match type_code {
        SQL_INTEGER => value::Kind::Integer(
            text.parse()
                .unwrap_or_else(|error| panic!("invalid integer {text:?}: {error}")),
        ),
        SQL_DECIMAL => value::Kind::DecimalValue(wire_decimal(
            parse_decimal_unscaled(text, decimal_digits),
            decimal_digits,
        )),
        SQL_FLOAT | SQL_DOUBLE => value::Kind::DoubleValue(
            text.parse()
                .unwrap_or_else(|error| panic!("invalid double {text:?}: {error}")),
        ),
        SQL_BIT => value::Kind::Bit(matches!(text.to_ascii_lowercase().as_str(), "true" | "1")),
        SQL_TYPE_TIMESTAMP => value::Kind::Timestamp(parse_timestamp(text)),
        SQL_TYPE_DATE => value::Kind::Date(parse_date(text)),
        SQL_TYPE_TIME => value::Kind::Time(parse_time(text)),
        SQL_BINARY | SQL_GUID => value::Kind::Binary(parse_hex_bytes(text)),
        _ => value::Kind::Text(text.to_owned()),
    };
    Cell {
        null: false,
        value: Some(Value { kind: Some(kind) }),
    }
}

/// Decode a lowercase hex literal into the raw bytes a binary or GUID cell
/// carries. A GUID is the canonical 16 bytes (the host reorders them into the
/// SQLGUID layout); a binary value is the byte string itself.
// Fixture hex literals are valid; a malformed fixture panics with the value.
#[allow(clippy::panic)]
pub(crate) fn parse_hex_bytes(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "hex literal {text:?} must have an even number of digits"
    );
    (0..text.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&text[index..index + 2], 16)
                .unwrap_or_else(|error| panic!("invalid hex literal {text:?}: {error}"))
        })
        .collect()
}

// Fixture decimals are valid; a malformed fixture panics with the value.
#[allow(clippy::expect_used, clippy::panic)]
pub(crate) fn parse_decimal_unscaled(text: &str, scale: i32) -> i128 {
    let text = text.trim();
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => (-1i128, rest),
        None => (1i128, text),
    };
    let (whole, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    let scale = usize::try_from(scale).expect("decimal scale is non-negative");
    assert!(
        fraction.len() <= scale,
        "decimal {text:?} has more than {scale} fraction digits"
    );
    let whole: i128 = whole
        .parse()
        .unwrap_or_else(|error| panic!("invalid decimal whole part {whole:?}: {error}"));
    let fraction = format!("{fraction:0<scale$}");
    let fraction: i128 = if fraction.is_empty() {
        0
    } else {
        fraction
            .parse()
            .unwrap_or_else(|error| panic!("invalid decimal fraction {fraction:?}: {error}"))
    };
    sign * (whole * 10_i128.pow(scale as u32) + fraction)
}

/// The minimal two's-complement big-endian encoding of a decimal magnitude.
pub(crate) fn minimal_unscaled_be(value: i128) -> Vec<u8> {
    if value == 0 {
        return Vec::new();
    }
    let bytes = value.to_be_bytes();
    let fill = if value < 0 { 0xFF } else { 0x00 };
    let mut start = 0;
    while start < bytes.len() - 1 {
        let next_sign = bytes[start + 1] & 0x80 != 0;
        if bytes[start] == fill && next_sign == (fill == 0xFF) {
            start += 1;
        } else {
            break;
        }
    }
    bytes[start..].to_vec()
}

/// Decode a signed two's-complement big-endian value, accepting redundant sign
/// extension.
pub(crate) fn decode_unscaled_be(bytes: &[u8]) -> i128 {
    if bytes.is_empty() {
        return 0;
    }
    let mut start = 0;
    while start + 1 < bytes.len() {
        let next_sign = bytes[start + 1] & 0x80 != 0;
        if (bytes[start] == 0x00 && !next_sign) || (bytes[start] == 0xFF && next_sign) {
            start += 1;
        } else {
            break;
        }
    }
    let significant = &bytes[start..];
    assert!(
        significant.len() <= 16,
        "unscaled_be exceeds the i128 range"
    );
    let mut value: i128 = if significant[0] & 0x80 != 0 { -1 } else { 0 };
    for &byte in significant {
        value = (value << 8) | i128::from(byte);
    }
    value
}

/// The wire decimal for a value: the legacy `unscaled` field when it fits
/// `i64`, else the minimal `unscaled_be`.
pub(crate) fn wire_decimal(unscaled: i128, scale: i32) -> DecimalValue {
    match i64::try_from(unscaled) {
        Ok(unscaled) => DecimalValue {
            unscaled,
            scale,
            unscaled_be: Vec::new(),
        },
        Err(_) => DecimalValue {
            unscaled: 0,
            scale,
            unscaled_be: minimal_unscaled_be(unscaled),
        },
    }
}

// Fixture timestamps are valid; a malformed fixture panics with the value.
#[allow(clippy::panic)]
pub(crate) fn parse_timestamp(text: &str) -> TimestampValue {
    let rest = text
        .strip_suffix('Z')
        .unwrap_or_else(|| panic!("timestamp {text:?} must end with Z"));
    let (date, time) = rest
        .split_once('T')
        .unwrap_or_else(|| panic!("timestamp {text:?} must contain T"));
    let mut date = date.split('-');
    let mut time = time.split(':');
    let year: i32 = parse_field(date.next(), "year");
    let month: u32 = parse_field(date.next(), "month");
    let day: u32 = parse_field(date.next(), "day");
    let hour: u32 = parse_field(time.next(), "hour");
    let minute: u32 = parse_field(time.next(), "minute");
    let second_field = time.next().unwrap_or_default();
    let (second, fraction) = second_field.split_once('.').unwrap_or((second_field, ""));
    let second: u32 = parse_field(Some(second), "second");
    let digits = format!("{fraction:0<9}");
    let nanosecond: u32 = parse_field(Some(digits.get(..9).unwrap_or_default()), "nanosecond");
    TimestampValue {
        year,
        month,
        day,
        hour,
        minute,
        second,
        nanosecond,
    }
}

// Fixture timestamp fields are valid; a malformed fixture panics with the
// offending field.
#[allow(clippy::panic)]
pub(crate) fn parse_field<T: std::str::FromStr>(field: Option<&str>, what: &str) -> T
where
    <T as std::str::FromStr>::Err: std::fmt::Display,
{
    let field = field.unwrap_or_else(|| panic!("timestamp is missing {what}"));
    field
        .parse()
        .unwrap_or_else(|error| panic!("invalid timestamp {what} {field:?}: {error}"))
}

pub(crate) fn parse_date(text: &str) -> DateValue {
    let mut date = text.split('-');
    DateValue {
        year: parse_field(date.next(), "year"),
        month: parse_field(date.next(), "month"),
        day: parse_field(date.next(), "day"),
    }
}

pub(crate) fn parse_time(text: &str) -> TimeValue {
    let mut time = text.split(':');
    let hour: u32 = parse_field(time.next(), "hour");
    let minute: u32 = parse_field(time.next(), "minute");
    let second_field = time.next().unwrap_or_default();
    let (second, fraction) = second_field.split_once('.').unwrap_or((second_field, ""));
    let second: u32 = parse_field(Some(second), "second");
    let digits = format!("{fraction:0<9}");
    let nanosecond: u32 = parse_field(Some(digits.get(..9).unwrap_or_default()), "nanosecond");
    TimeValue {
        hour,
        minute,
        second,
        nanosecond,
    }
}

pub(crate) fn response(request_id: u64, body: response::Body) -> Response {
    Response {
        protocol_version: PROTOCOL_VERSION,
        request_id,
        body: Some(body),
    }
}

/// A well-formed envelope carrying a body the outstanding request cannot
/// expect; the host must report a protocol error (`HY000`).
pub(crate) fn unexpected_body(request_id: u64) -> Response {
    response(
        request_id,
        response::Body::GetInfo(GetInfoResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            value: None,
            diagnostics: Vec::new(),
        }),
    )
}

pub(crate) fn operation(
    request_id: u64,
    success: bool,
    sql_state: &str,
    error_message: &str,
    connection_id: u64,
    page: Option<Page>,
) -> Response {
    // Every reply carries an explicit status; a success reply is SUCCESS and a
    // failed one is ERROR.
    let status = if success {
        OperationStatus::Success
    } else {
        OperationStatus::Error
    };
    operation_with_status(
        request_id,
        status,
        sql_state,
        error_message,
        connection_id,
        None,
        page,
    )
}

/// An operation reply with an explicit status, including the warning and
/// no-data outcomes that `success` alone cannot express. `success` follows the
/// status, as a protocol-v1-compatible sidecar sets it.
pub(crate) fn operation_with_status(
    request_id: u64,
    status: OperationStatus,
    sql_state: &str,
    error_message: &str,
    connection_id: u64,
    result: Option<ResultMeta>,
    page: Option<Page>,
) -> Response {
    let success = matches!(
        status,
        OperationStatus::Success | OperationStatus::SuccessWithInfo
    );
    response(
        request_id,
        response::Body::Operation(OperationResponse {
            success,
            sql_state: sql_state.to_owned(),
            error_message: error_message.to_owned(),
            connection_id,
            result,
            page,
            status: status as i32,
            affected_rows: None,
            affected_rows_unavailable: None,
            output_parameters: Vec::new(),
            diagnostics: mode_diagnostics(status),
            parameter_rows: Vec::new(),
            bulk_rows: Vec::new(),
        }),
    )
}

/// The multi-record diagnostics the `MOCK_SIDECAR_DIAGNOSTIC_*` modes attach.
pub(crate) fn mode_diagnostics(status: OperationStatus) -> Vec<Diagnostic> {
    if status == OperationStatus::SuccessWithInfo
        && env_var("MOCK_SIDECAR_DIAGNOSTIC_MULTI").as_deref() == Some("1")
    {
        return vec![
            Diagnostic {
                sql_state: "01004".to_owned(),
                native_error: 0,
                message: "String data, right truncated".to_owned(),
                row_number: 1,
                column_number: 2,
                class_origin: "ISO 9075".to_owned(),
            },
            Diagnostic {
                sql_state: "01S07".to_owned(),
                native_error: 0,
                message: "Fractional truncation".to_owned(),
                row_number: 2,
                column_number: 1,
                class_origin: "ISO 9075".to_owned(),
            },
            Diagnostic {
                sql_state: "01S02".to_owned(),
                native_error: 0,
                message: "Option value changed".to_owned(),
                row_number: 3,
                column_number: 0,
                class_origin: "ISO 9075".to_owned(),
            },
        ];
    }
    if status == OperationStatus::Error
        && env_var("MOCK_SIDECAR_DIAGNOSTIC_ERROR_WITH_WARNING").as_deref() == Some("1")
    {
        return vec![Diagnostic {
            sql_state: "01004".to_owned(),
            native_error: 42,
            message: "warning attached to the failure".to_owned(),
            row_number: 4,
            column_number: 3,
            class_origin: "ISO 9075".to_owned(),
        }];
    }
    Vec::new()
}

/// A successful searched DML that affected `affected_rows` rows.
pub(crate) fn affected_rows_operation(
    request_id: u64,
    connection_id: u64,
    affected_rows: u64,
) -> Response {
    response(
        request_id,
        response::Body::Operation(OperationResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            connection_id,
            result: None,
            page: None,
            status: OperationStatus::Success as i32,
            affected_rows: Some(affected_rows),
            affected_rows_unavailable: None,
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
            parameter_rows: Vec::new(),
            bulk_rows: Vec::new(),
        }),
    )
}

/// A successful searched DML whose affected-row count the backend cannot
/// report. The host caches "not available" (`-1`) instead of the page fallback.
pub(crate) fn affected_rows_unavailable_operation(request_id: u64, connection_id: u64) -> Response {
    response(
        request_id,
        response::Body::Operation(OperationResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            connection_id,
            result: None,
            page: None,
            status: OperationStatus::Success as i32,
            affected_rows: None,
            affected_rows_unavailable: Some(true),
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
            parameter_rows: Vec::new(),
            bulk_rows: Vec::new(),
        }),
    )
}
