use crate::*;

/// The searched-DML shapes the SQLRowCount scenarios use, matched on
/// normalized SQL. Anything else is not modeled here.
pub(crate) enum DmlReply {
    /// The statement affected this many rows.
    Affected(u64),
    /// The statement is a non-query with no affected-row count (DDL, whose
    /// count does not apply).
    NoCount,
    /// The statement matched no rows: `NO_DATA` with no diagnostic.
    NoData,
    /// The statement succeeded but the backend cannot report its count.
    Unavailable,
}

/// One remaining result of an executed batch. The immediate first result has
/// already been returned; a more_results reply serves these in order.
pub(crate) enum BatchResult {
    /// A result set's metadata and first bounded page.
    Result { result: ResultMeta, page: Page },
    /// A row-count-only result; `unavailable` is a suppressed count.
    Count { affected: u64, unavailable: bool },
}

/// Split an executed batch at semicolons outside literals, quoted or bracketed
/// identifiers, comments, and `begin ... end` blocks. The fixture batches
/// contain no semicolon inside a literal, quoted identifier, or comment; the
/// `begin ... end` tracking keeps the modeled `create procedure` setup DDL in
/// one statement.
pub(crate) fn split_batch(query: &str) -> Vec<&str> {
    let bytes = query.as_bytes();
    let mut statements = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'\'' => index = skip_quoted(bytes, index, b'\''),
            b'"' => index = skip_quoted(bytes, index, b'"'),
            b'[' => index = skip_bracketed(bytes, index),
            b'-' if bytes.get(index + 1) == Some(&b'-') => {
                index += 2;
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                index += 2;
                while index + 1 < bytes.len() && !(bytes[index] == b'*' && bytes[index + 1] == b'/')
                {
                    index += 1;
                }
                index = (index + 2).min(bytes.len());
            }
            b';' if depth == 0 => {
                let statement = query[start..index].trim();
                if !statement.is_empty() {
                    statements.push(statement);
                }
                index += 1;
                start = index;
            }
            byte if byte.is_ascii_alphabetic() || byte == b'_' => {
                let word_start = index;
                index += 1;
                while index < bytes.len()
                    && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_')
                {
                    index += 1;
                }
                let word = &query[word_start..index];
                if word.eq_ignore_ascii_case("begin") {
                    depth += 1;
                } else if word.eq_ignore_ascii_case("end") {
                    depth = depth.saturating_sub(1);
                }
            }
            _ => index += 1,
        }
    }
    let statement = query[start..].trim();
    if !statement.is_empty() {
        statements.push(statement);
    }
    statements
}

/// The index just past a quoted span starting at `start`, with doubled
/// delimiters skipped.
fn skip_quoted(bytes: &[u8], start: usize, delimiter: u8) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == delimiter {
            if bytes.get(index + 1) == Some(&delimiter) {
                index += 2;
                continue;
            }
            return index + 1;
        }
        index += 1;
    }
    bytes.len()
}

/// The index just past a bracketed identifier starting at `start`, with `]]`
/// escapes skipped.
fn skip_bracketed(bytes: &[u8], start: usize) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == b']' {
            if bytes.get(index + 1) == Some(&b']') {
                index += 2;
                continue;
            }
            return index + 1;
        }
        index += 1;
    }
    bytes.len()
}

pub(crate) fn dml_reply(normalized: &str) -> Option<DmlReply> {
    match normalized {
        "update customers set name = name where customer_id <= 2" => Some(DmlReply::Affected(2)),
        "update customers set name = name where customer_id <= 3" => Some(DmlReply::Affected(3)),
        "update customers set name = name where 1 = 0" => Some(DmlReply::NoData),
        "create table #row_count_temp (id int not null, name varchar(20) null)" => {
            Some(DmlReply::NoCount)
        }
        "insert into #row_count_temp (id, name) values (1, 'a')" => Some(DmlReply::Affected(1)),
        "insert into #row_count_temp (id, name) values (1, 'a'), (2, 'b')" => {
            Some(DmlReply::Affected(2))
        }
        "delete from #row_count_temp where id <= 2" => Some(DmlReply::Affected(2)),
        "update #row_count_temp set name = name where id = 99" => Some(DmlReply::NoData),
        "delete from #row_count_temp where id = 99" => Some(DmlReply::NoData),
        // The same modeled DML on an ANSI table name. The re-captured ANSI
        // scenarios and the host-local row-count tests use this forwarded
        // identifier; the `#` form above also passes through (ADR 0017 §2).
        "create table row_count_temp (id int not null, name varchar(20) null)" => {
            Some(DmlReply::NoCount)
        }
        "insert into row_count_temp (id, name) values (1, 'a')" => Some(DmlReply::Affected(1)),
        "insert into row_count_temp (id, name) values (1, 'a'), (2, 'b')" => {
            Some(DmlReply::Affected(2))
        }
        "delete from row_count_temp where id <= 2" => Some(DmlReply::Affected(2)),
        "update row_count_temp set name = name where id = 99" => Some(DmlReply::NoData),
        "delete from row_count_temp where id = 99" => Some(DmlReply::NoData),
        // A forwarded searched DML whose count the backend cannot report. The
        // separate table name marks the reply, not the result.
        "update row_count_unavailable set name = name where id = 99" => Some(DmlReply::Unavailable),
        // The modeled echo-procedure setup DDL: a non-query with no count.
        "create procedure dbo.usp_parameter_echo @in int, @out int output as begin set nocount on; set @out = @in + 1; end" => {
            Some(DmlReply::NoCount)
        }
        "drop procedure dbo.usp_parameter_echo" => Some(DmlReply::NoCount),
        _ => None,
    }
}

/// Build the reply for a modeled searched DML.
pub(crate) fn dml_operation(request_id: u64, connection_id: u64, reply: &DmlReply) -> Response {
    match reply {
        DmlReply::NoData => operation_with_status(
            request_id,
            OperationStatus::NoData,
            "",
            "",
            connection_id,
            None,
            None,
        ),
        DmlReply::NoCount => operation(request_id, true, "", "", connection_id, None),
        DmlReply::Affected(rows) => affected_rows_operation(request_id, connection_id, *rows),
        DmlReply::Unavailable => affected_rows_unavailable_operation(request_id, connection_id),
    }
}

/// A failed operation for a connection that already has results pending on
/// another statement (the captured SQL Server busy error).
pub(crate) fn busy_operation(request_id: u64, connection_id: u64) -> Response {
    operation(
        request_id,
        false,
        "HY000",
        "Connection is busy with results for another hstmt",
        connection_id,
        None,
    )
}

/// A successful operation that carries column metadata and its first page.
pub(crate) fn result_operation(
    request_id: u64,
    connection_id: u64,
    result: ResultMeta,
    page: Page,
) -> Response {
    response(
        request_id,
        response::Body::Operation(OperationResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            connection_id,
            result: Some(result),
            page: Some(page),
            status: OperationStatus::Success as i32,
            affected_rows: None,
            affected_rows_unavailable: None,
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
        }),
    )
}

/// A successful catalog reply that omits the `Result` metadata, which the host
/// must reject as malformed (`HY000`) instead of opening a zero-column cursor.
/// `with_info` makes the reply a `SUCCESS_WITH_INFO` warning.
pub(crate) fn catalog_no_result(request_id: u64, connection_id: u64, with_info: bool) -> Response {
    let (status, sql_state, error_message) = if with_info {
        (
            OperationStatus::SuccessWithInfo,
            "01000",
            "mock catalog warning without a result",
        )
    } else {
        (OperationStatus::Success, "", "")
    };
    operation_with_status(
        request_id,
        status,
        sql_state,
        error_message,
        connection_id,
        None,
        None,
    )
}

/// A successful catalog reply with column metadata but no first page, which the
/// host installs as an empty cursor.
pub(crate) fn catalog_no_page(request_id: u64, connection_id: u64, result: ResultMeta) -> Response {
    operation_with_status(
        request_id,
        OperationStatus::Success,
        "",
        "",
        connection_id,
        Some(result),
        None,
    )
}

/// The result metadata a known golden query returns, or `None` when the mock
/// does not model the SQL. A prepared unknown statement still succeeds, with
/// no metadata, to mirror deferred server-side validation.
pub(crate) fn known_result(query: &str) -> Option<ResultMeta> {
    // A prepared batch reports the first statement's metadata; the remaining
    // statements run when SQLMoreResults advances.
    let query = split_batch(query).first().copied().unwrap_or(query);
    if let Some(case) = golden_case(query) {
        return Some(ResultMeta {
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
        });
    }
    if modeled_batch_select(query) {
        return Some(demo_result(query));
    }
    // A prepare of the descriptor-field IRD probe still reports its column even
    // though the empty `where 1 = 0` page is not a golden query case.
    if normalize_sql(query).contains("select name from customers where 1 = 0") {
        return Some(demo_result(query));
    }
    None
}

/// The batch statements the SQLMoreResults scenarios execute. Each shape is a
/// single result set the mock can materialize as metadata plus a page.
pub(crate) fn modeled_batch_select(query: &str) -> bool {
    let normalized = normalize_sql(query);
    [
        "select customer_id, name from customers where customer_id <= 2 order by customer_id",
        "select customer_id from customers where customer_id <= 2 order by customer_id",
        "select order_id, customer_id, revenue from orders where order_id <= 1003 order by order_id",
        "select order_id from orders where order_id <= 1003 order by order_id",
    ]
    .contains(&normalized.as_str())
}

/// Whether the mock models the SQL well enough to execute it. The fallback
/// shapes `demo_result`/`demo_page` synthesize count as modeled; anything else
/// is an unknown statement whose error the real driver defers to execute.
pub(crate) fn modeled_query(query: &str) -> bool {
    let normalized = normalize_sql(query);
    wide_decimal_value(query).is_some()
        || modeled_batch_select(query)
        || golden_case(query).is_some()
        || normalized.contains("where 1 = 0")
        || normalized.contains("select cast(null as int) as nullable_value")
        || normalized.contains("select 'ab😀cd' as pair_text")
        || normalized.contains("select '😀' as pair_text")
        || normalized.contains("select name from customers order by customer_id")
        || normalized.contains("select customer_id from customers order by customer_id")
        || normalized.contains("select name from customers where customer_id = ")
        || normalized.contains("select name from customers where name = ")
        || normalized.contains("select name from customers where created_at = ")
        || normalized.contains("select name from customers where cast(created_at as date) = ")
        || normalized
            .contains("select name from customers where cast(customer_id as varchar(10)) = cast(")
        || normalized == "select n from many_rows"
        || normalized == UNKNOWN_NULLABILITY_QUERY
}

/// Answer an `exec_direct` request after parameter substitution. Kept beside
/// the execute path so both routes see the same substituted SQL.
pub(crate) fn exec_direct_response(
    session: &mut Session,
    request_id: u64,
    exec: &ExecDirectRequest,
    query: &str,
    mode: &str,
) -> Response {
    let statements = split_batch(query);
    if statements.len() > 1 {
        return batch_response(
            session,
            request_id,
            exec.connection_id,
            exec.statement_id,
            &statements,
        );
    }
    if env_var("MOCK_SIDECAR_DIAGNOSTIC_MULTI").as_deref() == Some("1") {
        // A warning reply carrying three diagnostic records; the host posts
        // them in order instead of the single fallback.
        return operation_with_status(
            request_id,
            OperationStatus::SuccessWithInfo,
            "01000",
            "",
            exec.connection_id,
            Some(demo_result(query)),
            Some(demo_page(query)),
        );
    }
    if env_var("MOCK_SIDECAR_DIAGNOSTIC_ERROR_WITH_WARNING").as_deref() == Some("1") {
        // An error reply that also carries a warning record: the host reports
        // SQL_ERROR and keeps the record.
        return operation(
            request_id,
            false,
            "42000",
            "mock diagnostic failure",
            exec.connection_id,
            None,
        );
    }
    if mode == "exec-no-data" {
        // A searched statement that affected no rows: no payload and no
        // diagnostic, expressed through the explicit status.
        operation_with_status(
            request_id,
            OperationStatus::NoData,
            "",
            "",
            exec.connection_id,
            None,
            None,
        )
    } else if mode == "exec-success-with-info" {
        // A successful statement with an informational SQLSTATE, carrying the
        // same modeled Result/Page as a plain success.
        operation_with_status(
            request_id,
            OperationStatus::SuccessWithInfo,
            "01S02",
            "Option value changed",
            exec.connection_id,
            Some(demo_result(query)),
            Some(demo_page(query)),
        )
    } else if mode == "exec-success-with-info-affected" {
        // A searched DML that warns: the affected count is cached and the
        // warning SQLSTATE is posted. No result or page is carried.
        response(
            request_id,
            response::Body::Operation(OperationResponse {
                success: true,
                sql_state: "01S02".to_owned(),
                error_message: "Option value changed".to_owned(),
                connection_id: exec.connection_id,
                result: None,
                page: None,
                status: OperationStatus::SuccessWithInfo as i32,
                affected_rows: Some(2),
                affected_rows_unavailable: None,
                output_parameters: Vec::new(),
                diagnostics: Vec::new(),
            }),
        )
    } else if mode == "exec-affected-rows-overflow" {
        // A success reply whose affected-row count does not fit SQLLEN, so the
        // host rejects the malformed count with HY000.
        affected_rows_operation(request_id, exec.connection_id, u64::MAX)
    } else if query.contains("FAIL") {
        let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
        let message =
            env_var("MOCK_SIDECAR_MESSAGE").unwrap_or_else(|| "mock execute failure".to_owned());
        operation(
            request_id,
            false,
            &state,
            &message,
            exec.connection_id,
            None,
        )
    } else if mode == "exec-fail" {
        let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
        let message =
            env_var("MOCK_SIDECAR_MESSAGE").unwrap_or_else(|| "mock execute failure".to_owned());
        operation(
            request_id,
            false,
            &state,
            &message,
            exec.connection_id,
            None,
        )
    } else if let Some(reply) = dml_reply(&normalize_sql(query)) {
        // A searched DML is a non-query: it replaces the statement's cursor
        // with no result and carries only its affected-row outcome.
        session.clear_catalog_cursor(exec.connection_id, exec.statement_id);
        session
            .pending_fetch
            .remove(&(exec.connection_id, exec.statement_id));
        session
            .static_snapshots
            .remove(&(exec.connection_id, exec.statement_id));
        session.deactivate(exec.connection_id, exec.statement_id);
        dml_operation(request_id, exec.connection_id, &reply)
    } else if is_echo_procedure(query) {
        // The modeled echo procedure returns no result set; the output record
        // is attached by `attach_output_parameters`.
        session.clear_catalog_cursor(exec.connection_id, exec.statement_id);
        session
            .pending_fetch
            .remove(&(exec.connection_id, exec.statement_id));
        session
            .static_snapshots
            .remove(&(exec.connection_id, exec.statement_id));
        session.deactivate(exec.connection_id, exec.statement_id);
        operation(request_id, true, "", "", exec.connection_id, None)
    } else if session.is_busy(exec.connection_id, exec.statement_id) {
        // SQL_MAX_CONCURRENT_ACTIVITIES is 1: another statement already has
        // results pending. Leave every piece of state unchanged.
        busy_operation(request_id, exec.connection_id)
    } else {
        session.activate(exec.connection_id, exec.statement_id);
        session.clear_catalog_cursor(exec.connection_id, exec.statement_id);
        session
            .pending_fetch
            .remove(&(exec.connection_id, exec.statement_id));
        session
            .static_snapshots
            .remove(&(exec.connection_id, exec.statement_id));
        report_line(&format!(
            "exec_direct {} {} static_cursor={} row_limit={} {}",
            exec.connection_id,
            exec.statement_id,
            u8::from(exec.static_cursor),
            exec.row_limit,
            query
        ));
        if env_var("MOCK_SIDECAR_OVERSIZE_REPLY").as_deref() == Some("1")
            && query.contains("customer_id")
        {
            // Ignore `max_bytes` and answer with a page over the 64 MiB
            // transport bound: the host must report one per-request failure
            // and keep the session usable for the next connection.
            return result_operation(
                request_id,
                exec.connection_id,
                demo_result(query),
                oversize_page(),
            );
        }
        if exec.static_cursor {
            let (snapshot, mut page) =
                static_snapshot(query, exec.row_limit, exec.max_rows, exec.max_bytes);
            if mode == "static-malformed-row-count" {
                // A non-empty page that claims a smaller snapshot than the
                // rows it returned.
                page.row_count = 1;
                page.has_more = false;
            } else if mode == "static-malformed-first-row" {
                // A non-empty page that does not report its first row.
                page.first_row = 0;
            } else {
                report_line(&format!(
                    "static_snapshot {} {} row_count={}",
                    exec.connection_id,
                    exec.statement_id,
                    snapshot.rows.len()
                ));
                session
                    .static_snapshots
                    .insert((exec.connection_id, exec.statement_id), snapshot);
            }
            result_operation(request_id, exec.connection_id, demo_result(query), page)
        } else if mode == "exec-malformed-cell" {
            let mut page = demo_page(query);
            // Replace the first cell with a value from the wrong type family;
            // the fetch succeeds and the host rejects the read.
            if let Some(cell) = page.rows.first_mut().and_then(|row| row.cells.first_mut()) {
                *cell = text_cell("not-an-integer");
            }
            result_operation(request_id, exec.connection_id, demo_result(query), page)
        } else if matches!(
            mode,
            "fetch-batches" | "fetch-wrong-body" | "fetch-success-no-page" | "cancel-fetch"
        ) && !query.contains("where 1 = 0")
        {
            let mut full = demo_page(query);
            let first = if full.rows.is_empty() {
                Page::default()
            } else {
                let first_row = full.rows.remove(0);
                session
                    .pending_fetch
                    .insert((exec.connection_id, exec.statement_id), full);
                Page {
                    rows: vec![first_row],
                    has_more: true,
                    ..Default::default()
                }
            };
            result_operation(request_id, exec.connection_id, demo_result(query), first)
        } else if mode == "bench" {
            let entry = bench_entry(query, effective_page_bound(exec.max_rows));
            if let Some(remainder) = entry.remainder {
                session
                    .pending_fetch
                    .insert((exec.connection_id, exec.statement_id), remainder);
            }
            result_operation(request_id, exec.connection_id, entry.result, entry.page)
        } else if mode == "bench-floor" {
            // The null-result control: a success with no columns and no cursor.
            session.deactivate(exec.connection_id, exec.statement_id);
            operation(request_id, true, "", "", exec.connection_id, None)
        } else {
            let page = golden_page(
                session,
                exec.connection_id,
                exec.statement_id,
                query,
                exec.max_rows,
                exec.max_bytes,
            )
            .unwrap_or_else(|| demo_page(query));
            result_operation(request_id, exec.connection_id, demo_result(query), page)
        }
    }
}

/// Classify one non-first batch statement into the result a later
/// `SQLMoreResults` serves: a result set with its page, or a row count. A
/// searched DML that affects no rows still advances with SQL_SUCCESS in a
/// batch, so it becomes a zero count rather than `NO_DATA`.
pub(crate) fn batch_result_item(statement: &str) -> Option<BatchResult> {
    let normalized = normalize_sql(statement);
    if let Some(reply) = dml_reply(&normalized) {
        return Some(match reply {
            DmlReply::Affected(rows) => BatchResult::Count {
                affected: rows,
                unavailable: false,
            },
            DmlReply::NoData => BatchResult::Count {
                affected: 0,
                unavailable: false,
            },
            DmlReply::NoCount => BatchResult::Count {
                affected: 0,
                unavailable: true,
            },
            DmlReply::Unavailable => BatchResult::Count {
                affected: 0,
                unavailable: true,
            },
        });
    }
    if modeled_query(statement) {
        return Some(BatchResult::Result {
            result: demo_result(statement),
            page: demo_page(statement),
        });
    }
    None
}

/// Execute a multi-statement batch: return the first result set or count and
/// retain the rest for `SQLMoreResults`.
pub(crate) fn batch_response(
    session: &mut Session,
    request_id: u64,
    connection_id: u64,
    statement_id: u64,
    statements: &[&str],
) -> Response {
    if session.is_busy(connection_id, statement_id) {
        return busy_operation(request_id, connection_id);
    }
    let mut remaining = Vec::new();
    for statement in &statements[1..] {
        let Some(item) = batch_result_item(statement) else {
            return operation(
                request_id,
                false,
                "HY000",
                "unknown query",
                connection_id,
                None,
            );
        };
        remaining.push(item);
    }

    session.clear_catalog_cursor(connection_id, statement_id);
    session.pending_fetch.remove(&(connection_id, statement_id));
    session
        .static_snapshots
        .remove(&(connection_id, statement_id));

    let first = statements[0];
    let normalized = normalize_sql(first);
    let key = (connection_id, statement_id);
    if let Some(reply) = dml_reply(&normalized) {
        // A batch whose first statement is a DML reports it directly and keeps
        // the rest queued.
        session.activate(connection_id, statement_id);
        session.batch_results.insert(key, remaining);
        return dml_operation(request_id, connection_id, &reply);
    }
    if !modeled_query(first) {
        return operation(
            request_id,
            false,
            "HY000",
            "unknown query",
            connection_id,
            None,
        );
    }
    report_line(&format!(
        "exec_direct {connection_id} {statement_id} batch={}",
        statements.len()
    ));
    session.activate(connection_id, statement_id);
    session.batch_results.insert(key, remaining);
    result_operation(
        request_id,
        connection_id,
        demo_result(first),
        demo_page(first),
    )
}

/// A successful reply for a row-count-only more_results result. A suppressed
/// count is `affected_rows_unavailable`.
pub(crate) fn count_operation(
    request_id: u64,
    connection_id: u64,
    affected: u64,
    unavailable: bool,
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
            affected_rows: if unavailable { None } else { Some(affected) },
            affected_rows_unavailable: unavailable.then_some(true),
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
        }),
    )
}

/// Byte offsets of `?` markers outside SQL literals, quoted or bracketed
/// identifiers, and `--`/`/* */` comments, matching the host's scan.
pub(crate) fn marker_positions(query: &str) -> Vec<usize> {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        Plain,
        Single,
        Double,
        Bracket,
        LineComment,
        BlockComment,
    }

    let bytes = query.as_bytes();
    let mut state = State::Plain;
    let mut positions = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        match state {
            State::Plain => match byte {
                b'\'' => state = State::Single,
                b'"' => state = State::Double,
                b'[' => state = State::Bracket,
                b'-' if bytes.get(index + 1) == Some(&b'-') => {
                    state = State::LineComment;
                    index += 1;
                }
                b'/' if bytes.get(index + 1) == Some(&b'*') => {
                    state = State::BlockComment;
                    index += 1;
                }
                b'?' => positions.push(index),
                _ => {}
            },
            State::Single => {
                if byte == b'\'' {
                    if bytes.get(index + 1) == Some(&b'\'') {
                        index += 1;
                    } else {
                        state = State::Plain;
                    }
                }
            }
            State::Double => {
                if byte == b'"' {
                    if bytes.get(index + 1) == Some(&b'"') {
                        index += 1;
                    } else {
                        state = State::Plain;
                    }
                }
            }
            State::Bracket => {
                if byte == b']' {
                    state = State::Plain;
                }
            }
            State::LineComment => {
                if byte == b'\n' {
                    state = State::Plain;
                }
            }
            State::BlockComment => {
                if byte == b'*' && bytes.get(index + 1) == Some(&b'/') {
                    state = State::Plain;
                    index += 1;
                }
            }
        }
        index += 1;
    }
    positions
}

/// Replace each `?` marker with the corresponding parameter's SQL literal.
///
/// The mock models the simple convention the samples use: markers appear in
/// parameter-number order, every marker is bound, and the substituted text is
/// what the query router matches. A count or number mismatch is `07002`.
pub(crate) fn substitute_parameters(
    query: &str,
    parameters: &[Parameter],
) -> Result<String, (&'static str, String)> {
    // The modeled setup DDL ignores any leftover bindings from an earlier
    // statement on the same handle.
    if is_echo_procedure_ddl(query) {
        return Ok(query.to_owned());
    }
    // Only input-capable parameters supply a value or take part in the marker
    // count; an output-only binding carries no input value (ADR 0004).
    let input_parameters: Vec<&Parameter> = parameters
        .iter()
        .filter(|parameter| is_input_capable(parameter))
        .collect();
    let markers = marker_positions(query);
    if markers.len() == input_parameters.len() {
        return substitute_markers(query, &markers, &input_parameters);
    }
    // An output-only binding may occupy a marker position, as in the modeled
    // `{call usp_parameter_echo(?, ?)}` procedure. Align every binding with its
    // marker by number; an output-only marker stays as `?`.
    let mut ordered: Vec<&Parameter> = parameters.iter().collect();
    ordered.sort_by_key(|parameter| parameter.number);
    if markers.len() == ordered.len()
        && ordered
            .iter()
            .enumerate()
            .all(|(index, parameter)| parameter.number == (index + 1) as u32)
    {
        let mut substituted = String::with_capacity(query.len());
        let mut start = 0usize;
        for (next, position) in markers.iter().enumerate() {
            let parameter = ordered[next];
            substituted.push_str(&query[start..*position]);
            if is_input_capable(parameter) {
                substituted.push_str(&parameter_literal(parameter)?);
            } else {
                substituted.push('?');
            }
            start = position + 1;
        }
        substituted.push_str(&query[start..]);
        return Ok(substituted);
    }
    Err((
        "07002",
        format!(
            "wrong number of parameters: {} markers, {} bound",
            markers.len(),
            input_parameters.len()
        ),
    ))
}

/// Replace each marker with the corresponding input parameter's SQL literal.
fn substitute_markers(
    query: &str,
    markers: &[usize],
    input_parameters: &[&Parameter],
) -> Result<String, (&'static str, String)> {
    let mut substituted = String::with_capacity(query.len());
    let mut start = 0usize;
    for (next, position) in markers.iter().enumerate() {
        let parameter = input_parameters[next];
        if parameter.number != (next + 1) as u32 {
            return Err((
                "07002",
                format!(
                    "parameter {} is out of order; expected {}",
                    parameter.number,
                    next + 1
                ),
            ));
        }
        substituted.push_str(&query[start..*position]);
        substituted.push_str(&parameter_literal(parameter)?);
        start = position + 1;
    }
    substituted.push_str(&query[start..]);
    Ok(substituted)
}

/// Whether the statement is the modeled `usp_parameter_echo` procedure call.
pub(crate) fn is_echo_procedure(query: &str) -> bool {
    normalize_sql(query).starts_with("{call usp_parameter_echo(")
}

/// Whether the statement is the modeled echo-procedure setup DDL.
pub(crate) fn is_echo_procedure_ddl(query: &str) -> bool {
    matches!(
        normalize_sql(query).as_str(),
        "create procedure dbo.usp_parameter_echo @in int, @out int output as begin set nocount on; set @out = @in + 1; end"
            | "drop procedure dbo.usp_parameter_echo"
    )
}

/// One parameter's SQL literal for substitution.
pub(crate) fn parameter_literal(parameter: &Parameter) -> Result<String, (&'static str, String)> {
    let Some(cell) = parameter.value.as_ref() else {
        return Err(("HY000", "a parameter has no value".to_owned()));
    };
    if cell.null {
        return Ok("NULL".to_owned());
    }
    let Some(value) = cell.value.as_ref() else {
        return Err(("HY000", "a non-NULL parameter has no value".to_owned()));
    };
    match value.kind.as_ref() {
        Some(value::Kind::Integer(integer)) => Ok(integer.to_string()),
        Some(value::Kind::DecimalValue(decimal)) => Ok(decimal_literal(decimal)),
        Some(value::Kind::DoubleValue(double)) => Ok(double.to_string()),
        Some(value::Kind::Bit(bit)) => Ok(if *bit { "1" } else { "0" }.to_owned()),
        Some(value::Kind::Text(text)) => Ok(format!("'{}'", text.replace('\'', "''"))),
        Some(value::Kind::Timestamp(timestamp)) => {
            let fraction = if timestamp.nanosecond == 0 {
                String::new()
            } else {
                format!(".{:09}", timestamp.nanosecond)
            };
            Ok(format!(
                "'{:04}-{:02}-{:02} {:02}:{:02}:{:02}{fraction}'",
                timestamp.year,
                timestamp.month,
                timestamp.day,
                timestamp.hour,
                timestamp.minute,
                timestamp.second
            ))
        }
        Some(value::Kind::Date(date)) => Ok(format!(
            "'{:04}-{:02}-{:02}'",
            date.year, date.month, date.day
        )),
        Some(value::Kind::Time(time)) => {
            let fraction = if time.nanosecond == 0 {
                String::new()
            } else {
                format!(".{:09}", time.nanosecond)
            };
            Ok(format!(
                "'{:02}:{:02}:{:02}{fraction}'",
                time.hour, time.minute, time.second
            ))
        }
        Some(value::Kind::Binary(_)) => Err((
            "HYC00",
            "binary parameter literals are not modeled".to_owned(),
        )),
        None => Err(("HY000", "a non-NULL parameter has no value kind".to_owned())),
    }
}

pub(crate) fn decimal_literal(decimal: &DecimalValue) -> String {
    // A non-empty `unscaled_be` is authoritative.
    let unscaled = if decimal.unscaled_be.is_empty() {
        i128::from(decimal.unscaled)
    } else {
        decode_unscaled_be(&decimal.unscaled_be)
    };
    let scale = usize::try_from(decimal.scale).unwrap_or(0);
    let sign = if unscaled < 0 { "-" } else { "" };
    let digits = unscaled.unsigned_abs().to_string();
    if scale == 0 {
        return format!("{sign}{digits}");
    }
    let digits = if digits.len() <= scale {
        format!("{}{}", "0".repeat(scale + 1 - digits.len()), digits)
    } else {
        digits
    };
    let split = digits.len() - scale;
    format!("{sign}{}.{}", &digits[..split], &digits[split..])
}

/// Whether a bound parameter supplies an input value.
pub(crate) fn is_input_capable(parameter: &Parameter) -> bool {
    matches!(parameter.input_output_type, 0 | 2)
}

/// Whether a bound parameter can return an output value.
pub(crate) fn is_output_capable(parameter: &Parameter) -> bool {
    matches!(parameter.input_output_type, 2 | 4)
}

/// The deterministic output records the mock returns for one execution: one
/// `OutputParameter` per output-capable binding, in ascending number order.
/// The `OUTPUT_NULL` token makes every record a NULL cell; a type the mock does
/// not model is omitted.
pub(crate) fn output_parameters(query: &str, parameters: &[Parameter]) -> Vec<OutputParameter> {
    let null = query.contains("OUTPUT_NULL");
    // The modeled echo procedure returns input parameter 1 + 1 in output
    // parameter 2 instead of the deterministic `40 + number` value.
    let echo_input = if is_echo_procedure(query) {
        parameters
            .iter()
            .find(|parameter| parameter.number == 1 && is_input_capable(parameter))
            .and_then(parameter_integer)
    } else {
        None
    };
    let mut capable: Vec<&Parameter> = parameters
        .iter()
        .filter(|parameter| is_output_capable(parameter))
        .collect();
    capable.sort_by_key(|parameter| parameter.number);

    let mut outputs = Vec::with_capacity(capable.len());
    for parameter in capable {
        let cell = if null {
            null_cell()
        } else if let Some(input) = echo_input
            && parameter.number == 2
        {
            integer_cell(input + 1)
        } else {
            let Some(cell) = output_cell(parameter.sql_type, parameter.number) else {
                continue;
            };
            cell
        };
        outputs.push(OutputParameter {
            number: parameter.number,
            value: Some(cell),
        });
    }
    outputs
}

/// The integer value of an input parameter, when it carries one.
fn parameter_integer(parameter: &Parameter) -> Option<i64> {
    let cell = parameter.value.as_ref()?;
    if cell.null {
        return None;
    }
    match cell.value.as_ref()?.kind.as_ref()? {
        value::Kind::Integer(integer) => Some(*integer),
        _ => None,
    }
}

/// One deterministic typed output value for an SQL type.
pub(crate) fn output_cell(sql_type: i32, number: u32) -> Option<Cell> {
    Some(match sql_type {
        1 | 12 | -1 | -8 | -9 | -10 => text_cell(&format!("output-{number}")),
        -6 | 5 | 4 | -5 => integer_cell(i64::from(40 + number)),
        SQL_BIT => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Bit(true)),
            }),
        },
        6..=8 => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::DoubleValue(2.5)),
            }),
        },
        2 | 3 => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::DecimalValue(DecimalValue {
                    unscaled: 125,
                    scale: 1,
                    unscaled_be: Vec::new(),
                })),
            }),
        },
        11 | 93 => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Timestamp(TimestampValue {
                    year: 2024,
                    month: 1,
                    day: 2,
                    hour: 3,
                    minute: 4,
                    second: 5,
                    nanosecond: 0,
                })),
            }),
        },
        -4..=-2 => Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Binary(vec![0x01, 0x02])),
            }),
        },
        _ => return None,
    })
}

/// Attach the mock's output records to a successful execute reply.
pub(crate) fn attach_output_parameters(
    mut reply: Response,
    query: &str,
    parameters: &[Parameter],
) -> Response {
    let records = output_parameters(query, parameters);
    if records.is_empty() {
        return reply;
    }
    if let Some(response::Body::Operation(operation)) = reply.body.as_mut()
        && operation.success
    {
        operation.output_parameters = records;
    }
    reply
}

/// Answer an `execute` request with the query a successful `prepare` stored.
/// An empty statement and a non-query succeed without a result or page; a
/// modeled statement returns the same `Result` and first `Page` as
/// `exec_direct`; anything else returns the deferred error.
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_prepared(
    session: &mut Session,
    request_id: u64,
    connection_id: u64,
    statement_id: u64,
    query: &str,
    static_cursor: bool,
    row_limit: u64,
    max_rows: u32,
    max_bytes: u32,
    mode: &str,
) -> Response {
    let statements = split_batch(query);
    if statements.len() > 1 {
        return batch_response(
            session,
            request_id,
            connection_id,
            statement_id,
            &statements,
        );
    }
    session.clear_batch_results(connection_id, statement_id);
    let normalized = normalize_sql(query);
    let non_query = normalized.is_empty();
    if !non_query && session.is_busy(connection_id, statement_id) {
        // SQL_MAX_CONCURRENT_ACTIVITIES is 1: another statement already has
        // results pending. Leave every piece of state unchanged.
        return busy_operation(request_id, connection_id);
    }
    session.clear_catalog_cursor(connection_id, statement_id);
    session.pending_fetch.remove(&(connection_id, statement_id));
    session
        .static_snapshots
        .remove(&(connection_id, statement_id));
    report_line(&format!(
        "execute {connection_id} {statement_id} static_cursor={} row_limit={row_limit}",
        u8::from(static_cursor)
    ));
    if non_query {
        // A non-query replaces the statement's cursor with no result, so it
        // releases the connection's slot.
        session.deactivate(connection_id, statement_id);
        return operation(request_id, true, "", "", connection_id, None);
    }
    if let Some(reply) = dml_reply(&normalized) {
        session.deactivate(connection_id, statement_id);
        return dml_operation(request_id, connection_id, &reply);
    }
    if is_echo_procedure(query) {
        // The modeled echo procedure returns no result set; the output record
        // is attached by `attach_output_parameters`.
        session.deactivate(connection_id, statement_id);
        return operation(request_id, true, "", "", connection_id, None);
    }
    if modeled_query(query) {
        session.activate(connection_id, statement_id);
        if static_cursor {
            let (snapshot, mut page) = static_snapshot(query, row_limit, max_rows, max_bytes);
            if mode == "execute-malformed-static-page" {
                // A rejected static page whose reply also names an extra
                // column. The host must not install the rejected result's
                // metadata on the statement.
                let mut result = demo_result(query);
                result.columns.push(Column {
                    name: "rejected".to_owned(),
                    ..Default::default()
                });
                page.first_row = 0;
                return result_operation(request_id, connection_id, result, page);
            }
            report_line(&format!(
                "static_snapshot {connection_id} {statement_id} row_count={}",
                snapshot.rows.len()
            ));
            session
                .static_snapshots
                .insert((connection_id, statement_id), snapshot);
            return result_operation(request_id, connection_id, demo_result(query), page);
        }
        if mode == "bench" {
            let entry = bench_entry(query, effective_page_bound(max_rows));
            if let Some(remainder) = entry.remainder {
                session
                    .pending_fetch
                    .insert((connection_id, statement_id), remainder);
            }
            return result_operation(request_id, connection_id, entry.result, entry.page);
        }
        if mode == "bench-floor" {
            // The null-result control: a success with no columns and no cursor.
            session.deactivate(connection_id, statement_id);
            return operation(request_id, true, "", "", connection_id, None);
        }
        let page = golden_page(
            session,
            connection_id,
            statement_id,
            query,
            max_rows,
            max_bytes,
        )
        .unwrap_or_else(|| demo_page(query));
        return result_operation(request_id, connection_id, demo_result(query), page);
    }
    operation(
        request_id,
        false,
        "HY000",
        "unknown query",
        connection_id,
        None,
    )
}

/// A successful operation that carries optional column metadata and no page,
/// as a prepare reply does.
pub(crate) fn prepared_operation(
    request_id: u64,
    connection_id: u64,
    result: Option<ResultMeta>,
) -> Response {
    response(
        request_id,
        response::Body::Operation(OperationResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            connection_id,
            result,
            page: None,
            status: OperationStatus::Success as i32,
            affected_rows: None,
            affected_rows_unavailable: None,
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
        }),
    )
}

/// Count `?` parameter markers with the same literal/comment scan the
/// substitution uses.
pub(crate) fn parameter_marker_count(query: &str) -> usize {
    marker_positions(query).len()
}

/// A successful `describe_param` reply carrying one parameter's metadata. The
/// shape is deterministic so the host's indexing is observable: parameter `n`
/// is a VARCHAR whose column size is `10 * n`.
pub(crate) fn describe_param_success(request_id: u64, parameter_number: u32) -> Response {
    response(
        request_id,
        response::Body::DescribeParam(DescribeParamResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            parameter: Some(ParameterMetadata {
                data_type: SQL_VARCHAR,
                column_size: 10 * u64::from(parameter_number),
                decimal_digits: 0,
                nullable: SQL_NULLABLE,
            }),
            diagnostics: Vec::new(),
        }),
    )
}

/// A successful `describe_param` reply the host must reject as malformed: the
/// SQL type identifier is not a valid ODBC SQL type.
pub(crate) fn describe_param_malformed(request_id: u64) -> Response {
    response(
        request_id,
        response::Body::DescribeParam(DescribeParamResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            parameter: Some(ParameterMetadata {
                data_type: 9999,
                column_size: 1,
                decimal_digits: 0,
                nullable: SQL_NULLABLE,
            }),
            diagnostics: Vec::new(),
        }),
    )
}

/// A failed `describe_param` reply.
pub(crate) fn describe_param_failure(
    request_id: u64,
    sql_state: &str,
    error_message: &str,
) -> Response {
    response(
        request_id,
        response::Body::DescribeParam(DescribeParamResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: error_message.to_owned(),
            parameter: None,
            diagnostics: Vec::new(),
        }),
    )
}
