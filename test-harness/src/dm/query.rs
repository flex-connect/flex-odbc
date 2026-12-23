//! Driver Manager statement and query coverage.
//!
//! The query flow runs on the connection opened by the lifecycle run: a case's
//! parameter bindings are bound first, then `SQLExecDirect` -> result metadata
//! -> mixed `SQLBindCol` -> `SQLFetch` -> `SQLGetData`, plus NULL handling and
//! character/wide truncation. The row oracle is the checked-in query baseline,
//! compared with [`compare_rows`](crate::query_baselines::compare_rows). The
//! `--dm` tier reads each case with its `readAs` C target (`SQL_C_CHAR` or
//! `SQL_C_WCHAR`) through the ANSI `SQLGetData` entrypoint, so it skips only a
//! case whose expected rows contain a NULL cell; the dedicated NULL probe
//! covers that.

use flex_odbc::odbc::convert::types::{
    CType, SQL_C_BIT, SQL_C_CHAR, SQL_C_DOUBLE, SQL_C_SLONG, SQL_C_TYPE_TIMESTAMP, SQL_C_WCHAR,
};
use flex_odbc::odbc::{
    SQL_DESC_COUNT, SQL_DESC_DISPLAY_SIZE, SQL_DESC_NAME, SQL_ERROR, SQL_HANDLE_DBC,
    SQL_HANDLE_STMT, SQL_NO_DATA, SQL_NULL_DATA, SQL_PARAM_INPUT, SQL_SUCCESS,
    SQL_SUCCESS_WITH_INFO, SQLHANDLE, SQLHSTMT, SQLLEN, SQLRETURN, SQLSMALLINT, SQLUSMALLINT,
};
use flex_odbc::platform::decode_ansi;

use super::windows::{
    DescribedColumn, DriverManager, nul_terminated, nul_terminated_units, passed,
};
use crate::query_baselines::{ExecMode, QueryCase, ReadMode, compare_rows};

/// `SQL_C_LONG` is the ODBC synonym for `SQL_C_SLONG`.
const SQL_C_LONG: SQLSMALLINT = SQL_C_SLONG;

/// The reference's `SQL_UNKNOWN_TYPE`; every described column must differ.
const SQL_UNKNOWN_TYPE: SQLSMALLINT = 0;

/// Text buffer used for every full `SQLGetData` call.
const VALUE_BUFFER_LENGTH: usize = 256;

/// Guard against a sidecar that never completes a part-read.
const MAX_PARTS_PER_VALUE: usize = 1024;

/// ANSI metadata buffer length in bytes.
const NAME_BUFFER_LENGTH: SQLSMALLINT = 256;

/// Wide `SQLDescribeColW` buffer length in UTF-16 units.
const WIDE_NAME_UNITS: SQLSMALLINT = 256;

/// Wide `SQLColAttributeW` buffer length in bytes.
const WIDE_NAME_BYTES: SQLSMALLINT = 512;

/// A failed coverage check, printed by the lifecycle runner as `FAIL`.
pub(crate) struct Failure {
    pub(crate) step: String,
    pub(crate) detail: String,
}

impl Failure {
    fn mismatch(step: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            step: step.into(),
            detail: detail.into(),
        }
    }

    /// Fold every failed scenario into one failure so a run reports them all.
    pub(super) fn coverage(scope: impl Into<String>, failures: &[Failure]) -> Self {
        let detail = failures
            .iter()
            .map(|failure| format!("{}: {}", failure.step, failure.detail))
            .collect::<Vec<_>>()
            .join("\n    ");
        Self {
            step: format!("{} ({} case(s) failed)", scope.into(), failures.len()),
            detail,
        }
    }
}

/// Whether any expected row carries a NULL cell, which the text-only `--dm`
/// coverage skips.
fn has_null_cell(case: &QueryCase) -> bool {
    case.expected
        .iter()
        .any(|row| row.iter().any(Option::is_none))
}

/// Why the `--dm` coverage cannot run a case, if it cannot.
///
/// A NULL cell has no text to read; the dedicated NULL probe covers that. Every
/// other case runs with its own `readAs` C target, ANSI or wide.
fn dm_skip_reason(case: &QueryCase) -> Option<&'static str> {
    if has_null_cell(case) {
        Some("expected rows contain NULL cells")
    } else {
        None
    }
}

/// Run every query-coverage scenario once, in order, reporting every failure.
pub(crate) fn run_coverage(
    manager: &DriverManager,
    dbc: SQLHANDLE,
    cases: &[QueryCase],
) -> Result<(), Failure> {
    let mut failures = Vec::new();

    for case in cases {
        // Each case runs with its own `readAs` C target; only a NULL-cell case
        // is skipped, and the dedicated NULL probe covers that.
        if let Some(reason) = dm_skip_reason(case) {
            println!("SKIP  query {} ({reason})", case.name);
            continue;
        }
        match check_case(manager, dbc, case) {
            Ok(()) => println!("PASS  query {} (execute, metadata, rows)", case.name),
            Err(failure) => failures.push(failure),
        }
    }

    match ascii_query_case(cases) {
        Some(wide_case) => match check_wide_case(manager, dbc, wide_case) {
            Ok(()) => println!("PASS  query {} (wide metadata)", wide_case.name),
            Err(failure) => failures.push(failure),
        },
        None => failures.push(Failure::mismatch("wide metadata", "no ASCII query case")),
    }

    match check_wide_metadata_truncation(manager, dbc) {
        Ok(()) => println!("PASS  query (wide metadata truncation)"),
        Err(failure) => failures.push(failure),
    }

    match check_null_handling(manager, dbc) {
        Ok(()) => println!("PASS  query (NULL handling)"),
        Err(failure) => failures.push(failure),
    }

    match cases.iter().find(|case| case.name == "customer_types") {
        Some(customer_types) => {
            match check_get_data_truncation(manager, dbc, customer_types) {
                Ok(()) => println!("PASS  query (SQLGetData truncation)"),
                Err(failure) => failures.push(failure),
            }

            match check_bound_truncation(manager, dbc, customer_types) {
                Ok(()) => println!("PASS  query (bound truncation)"),
                Err(failure) => failures.push(failure),
            }

            match check_wide_truncation(manager, dbc, customer_types) {
                Ok(()) => println!("PASS  query (wide truncation)"),
                Err(failure) => failures.push(failure),
            }

            match check_mixed_binding(manager, dbc, customer_types) {
                Ok(()) => println!("PASS  query (mixed binding)"),
                Err(failure) => failures.push(failure),
            }

            match check_timestamp_binding(manager, dbc, customer_types) {
                Ok(()) => println!("PASS  query (timestamp binding)"),
                Err(failure) => failures.push(failure),
            }

            match check_cursor_sequencing(manager, dbc, customer_types) {
                Ok(()) => println!("PASS  query (cursor sequencing)"),
                Err(failure) => failures.push(failure),
            }
        }
        None => failures.push(Failure::mismatch(
            "query coverage",
            "missing customer_types case",
        )),
    }

    if failures.is_empty() {
        Ok(())
    } else {
        Err(Failure::coverage("query coverage", &failures))
    }
}

/// The `SQL_TIMESTAMP_STRUCT` layout `SQLBindCol(SQL_C_TYPE_TIMESTAMP)` fills.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct TimestampStruct {
    year: i16,
    month: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    fraction: u32,
}

/// A statement handle freed when the scenario ends, including on failure.
pub(super) struct Statement<'a> {
    manager: &'a DriverManager,
    pub(super) handle: SQLHSTMT,
    live: bool,
}

impl<'a> Statement<'a> {
    pub(super) fn allocate(manager: &'a DriverManager, dbc: SQLHANDLE) -> Result<Self, Failure> {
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
    pub(super) fn free(mut self) -> SQLRETURN {
        self.live = false;
        self.manager.free_handle(SQL_HANDLE_STMT, self.handle)
    }
}

impl Drop for Statement<'_> {
    fn drop(&mut self) {
        if self.live {
            let _ = self.manager.free_handle(SQL_HANDLE_STMT, self.handle);
        }
    }
}

/// Execute, metadata, and full-row checks for one query case.
fn check_case(manager: &DriverManager, dbc: SQLHANDLE, case: &QueryCase) -> Result<(), Failure> {
    let stmt = Statement::allocate(manager, dbc)?;
    let handle = stmt.handle;

    // Bind every case parameter, in order, before the execute. The encoded
    // value bytes and indicators must outlive `SQLExecDirect`, so `values`
    // stays alive until after it returns.
    let mut values: Vec<(Vec<u8>, SQLLEN)> = case
        .parameters
        .iter()
        .map(|binding| {
            crate::parameter_value_bytes(&binding.value, binding.value_type, binding.parameter_type)
        })
        .collect();
    for (binding, (data, indicator)) in case.parameters.iter().zip(values.iter_mut()) {
        let buffer_length = data.len() as SQLLEN;
        let step = format!("SQLBindParameter({}, {})", case.name, binding.number);
        let return_code = manager.bind_parameter(
            handle,
            binding.number,
            SQL_PARAM_INPUT,
            binding.value_type,
            binding.parameter_type,
            binding.column_size,
            binding.decimal_digits,
            data,
            buffer_length,
            indicator,
        );
        expect_pass(manager, &step, handle, return_code)?;
    }

    let step = format!("SQLExecDirect({})", case.name);
    let return_code = match case.exec_as {
        ExecMode::Wchar => manager.exec_direct_w(handle, &case.sql),
        ExecMode::Char => manager.exec_direct(handle, case.sql.as_bytes()),
    };
    expect_pass(manager, &step, handle, return_code)?;
    drop(values);

    // A successful execute caches 0 for an empty initial page (a zero-row
    // SELECT) and -1 for a non-empty SELECT.
    let step = format!("SQLRowCount({})", case.name);
    let (return_code, count) = manager.row_count(handle);
    expect_pass(manager, &step, handle, return_code)?;
    let expected_count = if case.expected.is_empty() { 0 } else { -1 };
    if count != expected_count {
        return Err(Failure::mismatch(
            &step,
            format!("expected {expected_count}, got {count}"),
        ));
    }

    let step = format!("SQLNumResultCols({})", case.name);
    let (return_code, count) = manager.num_result_cols(handle);
    expect_pass(manager, &step, handle, return_code)?;
    let expected = case.columns.len();
    if usize::try_from(count).ok() != Some(expected) {
        return Err(Failure::mismatch(
            &step,
            format!("expected {expected} columns, got {count}"),
        ));
    }

    for (index, expected_column) in case.columns.iter().enumerate() {
        let column = u16::try_from(index + 1).unwrap_or(u16::MAX);
        let step = format!("SQLDescribeCol({}, {column})", case.name);
        let described = manager.describe_col(handle, column, NAME_BUFFER_LENGTH);
        check_described(manager, &step, handle, &described, &expected_column.name)?;
    }

    let step = format!("SQLColAttribute(SQL_DESC_COUNT, {})", case.name);
    let (return_code, count) = manager.col_attribute_numeric(handle, 1, SQL_DESC_COUNT);
    expect_pass(manager, &step, handle, return_code)?;
    if usize::try_from(count).ok() != Some(expected) {
        return Err(Failure::mismatch(
            &step,
            format!("expected {expected}, got {count}"),
        ));
    }

    for (index, expected_column) in case.columns.iter().enumerate() {
        let expected_name = expected_column.name.as_str();
        let column = u16::try_from(index + 1).unwrap_or(u16::MAX);

        let step = format!("SQLColAttribute(SQL_DESC_NAME, {}, {column})", case.name);
        let (return_code, text, _) =
            manager.col_attribute_character(handle, column, SQL_DESC_NAME, NAME_BUFFER_LENGTH);
        expect_pass(manager, &step, handle, return_code)?;
        if text.as_deref() != Some(expected_name) {
            return Err(Failure::mismatch(
                &step,
                format!("expected {expected_name:?}, got {text:?}"),
            ));
        }

        let step = format!(
            "SQLColAttribute(SQL_DESC_DISPLAY_SIZE, {}, {column})",
            case.name
        );
        let (return_code, display_size) =
            manager.col_attribute_numeric(handle, column, SQL_DESC_DISPLAY_SIZE);
        expect_pass(manager, &step, handle, return_code)?;
        if display_size <= 0 {
            return Err(Failure::mismatch(
                &step,
                format!("expected a positive display size, got {display_size}"),
            ));
        }
    }

    let step = format!("SQLGetData({})", case.name);
    let rows = read_rows(manager, &stmt, expected, case.expected.len(), case.read_as)?;
    let expected_rows = expected_text_rows(case)?;
    compare_rows(&rows, &expected_rows, case.ordered)
        .map_err(|error| Failure::mismatch(&step, error))?;

    Ok(())
}

/// Metadata checks through the wide entrypoints for one ASCII case.
fn check_wide_case(
    manager: &DriverManager,
    dbc: SQLHANDLE,
    case: &QueryCase,
) -> Result<(), Failure> {
    let stmt = Statement::allocate(manager, dbc)?;
    let handle = stmt.handle;
    let step = format!("SQLExecDirectW({})", case.name);
    expect_pass(
        manager,
        &step,
        handle,
        manager.exec_direct_w(handle, &case.sql),
    )?;

    let step = format!("SQLNumResultCols({})", case.name);
    let (return_code, count) = manager.num_result_cols(handle);
    expect_pass(manager, &step, handle, return_code)?;
    if usize::try_from(count).ok() != Some(case.columns.len()) {
        return Err(Failure::mismatch(
            &step,
            format!("expected {} columns, got {count}", case.columns.len()),
        ));
    }

    for (index, expected_column) in case.columns.iter().enumerate() {
        let expected_name = expected_column.name.as_str();
        let column = u16::try_from(index + 1).unwrap_or(u16::MAX);
        let (units, _) = wide_lengths(expected_name);

        let step = format!("SQLDescribeColW({}, {column})", case.name);
        let described = manager.describe_col_w(handle, column, WIDE_NAME_UNITS);
        check_described(manager, &step, handle, &described, expected_name)?;
        if usize::try_from(described.name_length).ok() != Some(units) {
            return Err(Failure::mismatch(
                &step,
                format!("expected {units} name units, got {}", described.name_length),
            ));
        }

        let (_, bytes) = wide_lengths(expected_name);
        let step = format!("SQLColAttributeW(SQL_DESC_NAME, {}, {column})", case.name);
        let (return_code, text, length) =
            manager.col_attribute_character_w(handle, column, SQL_DESC_NAME, WIDE_NAME_BYTES);
        expect_pass(manager, &step, handle, return_code)?;
        if text.as_deref() != Some(expected_name) {
            return Err(Failure::mismatch(
                &step,
                format!("expected {expected_name:?}, got {text:?}"),
            ));
        }
        if usize::try_from(length).ok() != Some(bytes) {
            return Err(Failure::mismatch(
                &step,
                format!("expected {bytes} string bytes, got {length}"),
            ));
        }
    }

    Ok(())
}

/// `SQLDescribeColW` truncation must not split the emoji surrogate pair.
fn check_wide_metadata_truncation(manager: &DriverManager, dbc: SQLHANDLE) -> Result<(), Failure> {
    let stmt = Statement::allocate(manager, dbc)?;
    let handle = stmt.handle;
    let sql = "select name as [\u{1F600}ab] from customers where 1 = 0";

    let step = "SQLExecDirectW(wide metadata truncation)";
    expect_pass(manager, step, handle, manager.exec_direct_w(handle, sql))?;

    let step = "SQLDescribeColW(wide metadata truncation)";
    let described = manager.describe_col_w(handle, 1, 2);
    if described.return_code != SQL_SUCCESS_WITH_INFO {
        return Err(failure_from_diagnostic(
            manager,
            step,
            SQL_HANDLE_STMT,
            handle,
            described.return_code,
        ));
    }
    if first_state(manager, handle).as_deref() != Some("01004") {
        return Err(Failure::mismatch(
            step,
            format!("expected 01004, got {:?}", first_state(manager, handle)),
        ));
    }
    if described.name_length != 4 {
        return Err(Failure::mismatch(
            step,
            format!("expected 4 name units, got {}", described.name_length),
        ));
    }
    if described.name.as_deref() != Some("") {
        return Err(Failure::mismatch(
            step,
            format!("expected only the NUL terminator, got {:?}", described.name),
        ));
    }

    Ok(())
}

/// NULL cell, re-read, and re-execute with a bound fixed target.
fn check_null_handling(manager: &DriverManager, dbc: SQLHANDLE) -> Result<(), Failure> {
    let stmt = Statement::allocate(manager, dbc)?;
    let handle = stmt.handle;
    let sql = "select cast(null as int) as nullable_value";

    let step = "SQLExecDirect(cast null)";
    expect_pass(
        manager,
        step,
        handle,
        manager.exec_direct(handle, sql.as_bytes()),
    )?;

    let step = "SQLFetch(cast null)";
    expect_pass(manager, step, handle, manager.fetch(handle))?;

    let step = "SQLGetData(cast null)";
    let mut buffer = vec![0u8; VALUE_BUFFER_LENGTH];
    let mut indicator: SQLLEN = 0;
    let return_code = manager.get_data(handle, 1, SQL_C_CHAR, &mut buffer, &mut indicator);
    expect_pass(manager, step, handle, return_code)?;
    if indicator != SQL_NULL_DATA {
        return Err(Failure::mismatch(
            step,
            format!("expected SQL_NULL_DATA, got {indicator}"),
        ));
    }

    let step = "SQLGetData(cast null, consumed)";
    let return_code = manager.get_data(handle, 1, SQL_C_CHAR, &mut buffer, &mut indicator);
    if return_code != SQL_NO_DATA {
        return Err(Failure::mismatch(
            step,
            format!("expected SQL_NO_DATA, got {return_code}"),
        ));
    }

    let step = "SQLCloseCursor(cast null)";
    expect_pass(manager, step, handle, manager.close_cursor(handle))?;

    let step = "SQLExecDirect(cast null, rebound)";
    expect_pass(
        manager,
        step,
        handle,
        manager.exec_direct(handle, sql.as_bytes()),
    )?;

    let step = "SQLBindCol(cast null)";
    let mut target = [0xAAu8; 4];
    let mut target_indicator: SQLLEN = 0;
    expect_pass(
        manager,
        step,
        handle,
        manager.bind_col(handle, 1, SQL_C_LONG, &mut target, 4, &mut target_indicator),
    )?;

    let step = "SQLFetch(cast null, bound)";
    expect_pass(manager, step, handle, manager.fetch(handle))?;
    if target_indicator != SQL_NULL_DATA {
        return Err(Failure::mismatch(
            step,
            format!("expected SQL_NULL_DATA, got {target_indicator}"),
        ));
    }
    if target != [0xAAu8; 4] {
        return Err(Failure::mismatch(
            step,
            format!("a NULL cell wrote the data buffer: {target:?}"),
        ));
    }

    Ok(())
}

/// Character `SQLGetData` right truncation on the first row's `name`.
fn check_get_data_truncation(
    manager: &DriverManager,
    dbc: SQLHANDLE,
    case: &QueryCase,
) -> Result<(), Failure> {
    let stmt = Statement::allocate(manager, dbc)?;
    let handle = stmt.handle;

    let step = "SQLExecDirect(customer_types, truncation)";
    expect_pass(
        manager,
        step,
        handle,
        manager.exec_direct(handle, case.sql.as_bytes()),
    )?;

    let step = "SQLFetch(customer_types, truncation)";
    expect_pass(manager, step, handle, manager.fetch(handle))?;

    let step = "SQLGetData(customer_types, char truncation)";
    let (text, calls) = read_column_text_parts(manager, handle, 2, 4)?;
    if calls.first() != Some(&SQL_SUCCESS_WITH_INFO) || calls.last() != Some(&SQL_SUCCESS) {
        return Err(Failure::mismatch(
            step,
            format!("expected a warning then SQL_SUCCESS, got {calls:?}"),
        ));
    }
    let expected = expected_cell(case, 0, 1)?;
    if text != expected {
        return Err(Failure::mismatch(
            step,
            format!("expected {expected:?}, got {text:?}"),
        ));
    }

    Ok(())
}

/// Bound character right truncation on the first row's `name`.
fn check_bound_truncation(
    manager: &DriverManager,
    dbc: SQLHANDLE,
    case: &QueryCase,
) -> Result<(), Failure> {
    let stmt = Statement::allocate(manager, dbc)?;
    let handle = stmt.handle;

    let step = "SQLExecDirect(customer_types, bound truncation)";
    expect_pass(
        manager,
        step,
        handle,
        manager.exec_direct(handle, case.sql.as_bytes()),
    )?;

    let step = "SQLBindCol(customer_types, name truncation)";
    let mut buffer = [0xAAu8; 4];
    let mut indicator: SQLLEN = 0;
    expect_pass(
        manager,
        step,
        handle,
        manager.bind_col(handle, 2, SQL_C_CHAR, &mut buffer, 4, &mut indicator),
    )?;

    let step = "SQLFetch(customer_types, bound truncation)";
    let return_code = manager.fetch(handle);
    if return_code != SQL_SUCCESS_WITH_INFO {
        return Err(failure_from_diagnostic(
            manager,
            step,
            SQL_HANDLE_STMT,
            handle,
            return_code,
        ));
    }
    if first_state(manager, handle).as_deref() != Some("01004") {
        return Err(Failure::mismatch(
            step,
            format!("expected 01004, got {:?}", first_state(manager, handle)),
        ));
    }

    let expected = expected_cell(case, 0, 1)?;
    let expected_bytes = expected.len() as SQLLEN;
    if indicator != expected_bytes {
        return Err(Failure::mismatch(
            step,
            format!("expected indicator {expected_bytes}, got {indicator}"),
        ));
    }
    let copied = nul_terminated(&buffer);
    if copied.len() > 3 {
        return Err(Failure::mismatch(
            step,
            format!("expected at most three bytes before the NUL, got {copied:?}"),
        ));
    }
    if copied != &expected.as_bytes()[..copied.len()] {
        return Err(Failure::mismatch(
            step,
            format!("expected the truncated prefix of {expected:?}, got {copied:?}"),
        ));
    }

    Ok(())
}

/// Wide `SQLGetData` part-reads the first row's `name`.
fn check_wide_truncation(
    manager: &DriverManager,
    dbc: SQLHANDLE,
    case: &QueryCase,
) -> Result<(), Failure> {
    let stmt = Statement::allocate(manager, dbc)?;
    let handle = stmt.handle;

    let step = "SQLExecDirect(customer_types, wide truncation)";
    expect_pass(
        manager,
        step,
        handle,
        manager.exec_direct(handle, case.sql.as_bytes()),
    )?;

    let step = "SQLFetch(customer_types, wide truncation)";
    expect_pass(manager, step, handle, manager.fetch(handle))?;

    let step = "SQLGetData(customer_types, wide truncation)";
    let (text, calls) = read_column_wide_parts(manager, handle, 2, 4)?;
    if calls.first() != Some(&SQL_SUCCESS_WITH_INFO) || calls.last() != Some(&SQL_SUCCESS) {
        return Err(Failure::mismatch(
            step,
            format!("expected a warning then SQL_SUCCESS, got {calls:?}"),
        ));
    }
    let expected = expected_cell(case, 0, 1)?;
    if text != expected {
        return Err(Failure::mismatch(
            step,
            format!("expected {expected:?}, got {text:?}"),
        ));
    }

    Ok(())
}

/// Mixed fixed bindings and `SQLGetData` over every `customer_types` row.
fn check_mixed_binding(
    manager: &DriverManager,
    dbc: SQLHANDLE,
    case: &QueryCase,
) -> Result<(), Failure> {
    let stmt = Statement::allocate(manager, dbc)?;
    let handle = stmt.handle;

    let step = "SQLExecDirect(customer_types, mixed binding)";
    expect_pass(
        manager,
        step,
        handle,
        manager.exec_direct(handle, case.sql.as_bytes()),
    )?;

    let mut customer_id = [0u8; 4];
    let mut customer_id_indicator: SQLLEN = 0;
    let mut active = [0u8; 1];
    let mut active_indicator: SQLLEN = 0;
    let mut rating = [0u8; 8];
    let mut rating_indicator: SQLLEN = 0;

    let step = "SQLBindCol(customer_types, mixed)";
    let return_code = manager.bind_col(
        handle,
        1,
        SQL_C_LONG,
        &mut customer_id,
        4,
        &mut customer_id_indicator,
    );
    expect_pass(manager, step, handle, return_code)?;
    let return_code = manager.bind_col(handle, 6, SQL_C_BIT, &mut active, 1, &mut active_indicator);
    expect_pass(manager, step, handle, return_code)?;
    let return_code = manager.bind_col(
        handle,
        7,
        SQL_C_DOUBLE,
        &mut rating,
        8,
        &mut rating_indicator,
    );
    expect_pass(manager, step, handle, return_code)?;

    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut first_row = true;
    loop {
        let step = "SQLFetch(customer_types, mixed)";
        let return_code = manager.fetch(handle);
        match return_code {
            SQL_NO_DATA => break,
            SQL_SUCCESS | SQL_SUCCESS_WITH_INFO => {}
            other => {
                return Err(failure_from_diagnostic(
                    manager,
                    step,
                    SQL_HANDLE_STMT,
                    handle,
                    other,
                ));
            }
        }

        if first_row {
            first_row = false;
            let step = "SQLGetData(customer_types, bound column)";
            let mut buffer = vec![0u8; VALUE_BUFFER_LENGTH];
            let mut indicator: SQLLEN = 0;
            let return_code = manager.get_data(handle, 1, SQL_C_CHAR, &mut buffer, &mut indicator);
            let state = first_state(manager, handle);
            if return_code == SQL_ERROR && state.as_deref() == Some("07009") {
                // The ODBC 2.x DM screens bound columns with 07009.
            } else if matches!(return_code, SQL_SUCCESS | SQL_SUCCESS_WITH_INFO) {
                // The ODBC 3.x DM reaches the driver, which reads the cell (the
                // direct-ABI rule). This is a DM-version difference, not a
                // coverage failure.
                println!(
                    "NOTE {step}: the Driver Manager did not screen the bound column ({return_code}); the direct-ABI rule is SQLGetData reads the cell"
                );
            } else {
                return Err(Failure::mismatch(
                    step,
                    format!("expected SQL_ERROR/07009 or success, got {return_code} {state:?}"),
                ));
            }
        }

        for (column, target_type, indicator) in [
            (1u16, SQL_C_LONG, customer_id_indicator),
            (6u16, SQL_C_BIT, active_indicator),
            (7u16, SQL_C_DOUBLE, rating_indicator),
        ] {
            if let Some(problem) = fixed_indicator_problem(target_type, indicator) {
                return Err(Failure::mismatch(
                    format!("SQLFetch(customer_types, mixed), column {column}"),
                    problem,
                ));
            }
        }

        let customer_id_value = i32::from_ne_bytes(customer_id);
        let active_value = active[0];
        let rating_value = f64::from_ne_bytes(rating);

        let name = read_column_text(manager, handle, 2)?.0;
        let country = read_column_text(manager, handle, 3)?.0;
        let created_at = read_column_text(manager, handle, 4)?.0;
        let credit_limit = read_column_text(manager, handle, 5)?.0;

        rows.push(vec![
            customer_id_value.to_string(),
            name,
            country,
            created_at,
            credit_limit,
            active_value.to_string(),
            bound_double_text(rating_value),
        ]);
        if rows.len() > case.expected.len() {
            return Err(Failure::mismatch(
                "SQLFetch(customer_types, mixed)",
                format!("returned more rows than expected ({})", case.expected.len()),
            ));
        }
    }

    let expected_rows = expected_text_rows(case)?;
    compare_rows(&rows, &expected_rows, case.ordered)
        .map_err(|error| Failure::mismatch("SQLFetch(customer_types, mixed)", error))
}

/// `SQLBindCol(SQL_C_TYPE_TIMESTAMP)` reaches the driver unchanged on a 3.x DM.
fn check_timestamp_binding(
    manager: &DriverManager,
    dbc: SQLHANDLE,
    case: &QueryCase,
) -> Result<(), Failure> {
    let stmt = Statement::allocate(manager, dbc)?;
    let handle = stmt.handle;

    let step = "SQLExecDirect(customer_types, timestamp binding)";
    expect_pass(
        manager,
        step,
        handle,
        manager.exec_direct(handle, case.sql.as_bytes()),
    )?;

    let mut timestamp = TimestampStruct::default();
    let mut indicator: SQLLEN = 0;
    // SAFETY: the binding writes exactly the struct's 16 bytes, and the struct
    // is `repr(C)`. The struct outlives the binding and the fetch.
    let buffer = unsafe {
        std::slice::from_raw_parts_mut(
            (&mut timestamp as *mut TimestampStruct).cast::<u8>(),
            std::mem::size_of::<TimestampStruct>(),
        )
    };

    let step = "SQLBindCol(customer_types, created_at, SQL_C_TYPE_TIMESTAMP)";
    let return_code = manager.bind_col(handle, 4, SQL_C_TYPE_TIMESTAMP, buffer, 16, &mut indicator);
    expect_pass(manager, step, handle, return_code)?;

    let step = "SQLFetch(customer_types, timestamp binding)";
    let return_code = manager.fetch(handle);
    if return_code == SQL_NO_DATA {
        return Err(Failure::mismatch(
            step,
            "the first SQLFetch returned SQL_NO_DATA",
        ));
    }
    expect_pass(manager, step, handle, return_code)?;

    if indicator != 16 {
        return Err(Failure::mismatch(
            step,
            format!("expected an indicator of 16, got {indicator}"),
        ));
    }

    let expected = TimestampStruct {
        year: 2023,
        month: 1,
        day: 15,
        hour: 10,
        minute: 30,
        second: 0,
        fraction: 0,
    };
    if timestamp != expected {
        return Err(Failure::mismatch(
            step,
            format!("expected {expected:?}, got {timestamp:?}"),
        ));
    }

    Ok(())
}

/// The DM screens a second `SQLExecDirect` while a fetched cursor is open.
fn check_cursor_sequencing(
    manager: &DriverManager,
    dbc: SQLHANDLE,
    case: &QueryCase,
) -> Result<(), Failure> {
    let stmt = Statement::allocate(manager, dbc)?;
    let handle = stmt.handle;

    let step = "SQLExecDirect(customer_types, cursor sequencing)";
    expect_pass(
        manager,
        step,
        handle,
        manager.exec_direct(handle, case.sql.as_bytes()),
    )?;

    let step = "SQLFetch(customer_types, cursor sequencing)";
    let return_code = manager.fetch(handle);
    if return_code == SQL_NO_DATA {
        return Err(Failure::mismatch(
            step,
            "the first SQLFetch returned SQL_NO_DATA; the cursor must be positioned and still open",
        ));
    }
    expect_pass(manager, step, handle, return_code)?;

    let step = "SQLExecDirect(customer_types, open cursor)";
    let return_code = manager.exec_direct(handle, case.sql.as_bytes());
    if return_code != SQL_ERROR {
        return Err(Failure::mismatch(
            step,
            format!("expected SQL_ERROR from the DM screen, got {return_code}"),
        ));
    }
    let state = first_state(manager, handle);
    if state.as_deref() != Some("24000") {
        return Err(Failure::mismatch(
            step,
            format!("expected 24000, got {state:?}"),
        ));
    }

    println!(
        "NOTE query (cursor sequencing): the DM returned 24000 before the driver, whereas the direct-ABI SQLExecDirect replaces the open cursor, so only the DM tier observes this screen; the host's prepared SQLExecute 24000 is unchanged"
    );

    let step = "SQLCloseCursor(customer_types, cursor sequencing)";
    expect_pass(manager, step, handle, manager.close_cursor(handle))?;

    let step = "SQLExecDirect(customer_types, after close)";
    expect_pass(
        manager,
        step,
        handle,
        manager.exec_direct(handle, case.sql.as_bytes()),
    )?;

    let step = "SQLFreeHandle(STMT, cursor sequencing)";
    let return_code = stmt.free();
    if !passed(return_code) {
        return Err(Failure::mismatch(
            step,
            format!("expected SQL_SUCCESS, got return code {return_code}"),
        ));
    }

    Ok(())
}

/// Every row, reading each column with the case's `readAs` C target and the
/// matching part-read loop.
fn read_rows(
    manager: &DriverManager,
    stmt: &Statement<'_>,
    columns: usize,
    max_rows: usize,
    read_as: ReadMode,
) -> Result<Vec<Vec<String>>, Failure> {
    let mut rows = Vec::new();
    loop {
        let return_code = manager.fetch(stmt.handle);
        match return_code {
            SQL_NO_DATA => return Ok(rows),
            SQL_SUCCESS | SQL_SUCCESS_WITH_INFO => {}
            other => {
                return Err(failure_from_diagnostic(
                    manager,
                    "SQLFetch",
                    SQL_HANDLE_STMT,
                    stmt.handle,
                    other,
                ));
            }
        }

        let mut row = Vec::with_capacity(columns);
        for column in 1..=columns {
            let column = u16::try_from(column).unwrap_or(u16::MAX);
            let text = match read_as {
                ReadMode::Char => read_column_text(manager, stmt.handle, column)?.0,
                ReadMode::Wchar => {
                    read_column_wide_parts(manager, stmt.handle, column, VALUE_BUFFER_LENGTH)?.0
                }
            };
            row.push(text);
        }
        rows.push(row);
        if rows.len() > max_rows {
            return Err(Failure::mismatch(
                "SQLFetch",
                format!("returned more rows than expected ({max_rows})"),
            ));
        }
    }
}

/// Read one ANSI character column to `SQL_SUCCESS`, returning the text and the
/// return code of every part call.
fn read_column_text(
    manager: &DriverManager,
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
) -> Result<(String, Vec<SQLRETURN>), Failure> {
    read_column_text_parts(manager, stmt, column, VALUE_BUFFER_LENGTH)
}

/// Part-read one ANSI character column with an explicit buffer length.
fn read_column_text_parts(
    manager: &DriverManager,
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    buffer_length: usize,
) -> Result<(String, Vec<SQLRETURN>), Failure> {
    let mut value = String::new();
    let mut calls = Vec::new();
    loop {
        if calls.len() >= MAX_PARTS_PER_VALUE {
            return Err(Failure::mismatch(
                format!("SQLGetData(column {column})"),
                "too many part reads",
            ));
        }
        let mut buffer = vec![0u8; buffer_length];
        let mut indicator: SQLLEN = 0;
        let return_code = manager.get_data(stmt, column, SQL_C_CHAR, &mut buffer, &mut indicator);
        calls.push(return_code);

        match return_code {
            SQL_SUCCESS | SQL_SUCCESS_WITH_INFO => {
                if indicator == SQL_NULL_DATA {
                    return Err(Failure::mismatch(
                        format!("SQLGetData(column {column})"),
                        "unexpected NULL cell",
                    ));
                }
                value.push_str(&decode_ansi(nul_terminated(&buffer)));
                if return_code == SQL_SUCCESS {
                    return Ok((value, calls));
                }
                if first_state(manager, stmt).as_deref() != Some("01004") {
                    return Err(Failure::mismatch(
                        format!("SQLGetData(column {column})"),
                        format!(
                            "SQL_SUCCESS_WITH_INFO without 01004 ({:?})",
                            first_state(manager, stmt)
                        ),
                    ));
                }
            }
            other => {
                return Err(failure_from_diagnostic(
                    manager,
                    &format!("SQLGetData(column {column})"),
                    SQL_HANDLE_STMT,
                    stmt,
                    other,
                ));
            }
        }
    }
}

/// Part-read one `SQL_C_WCHAR` column with an explicit byte length.
fn read_column_wide_parts(
    manager: &DriverManager,
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    buffer_length: usize,
) -> Result<(String, Vec<SQLRETURN>), Failure> {
    let mut units: Vec<u16> = Vec::new();
    let mut calls = Vec::new();
    loop {
        if calls.len() >= MAX_PARTS_PER_VALUE {
            return Err(Failure::mismatch(
                format!("SQLGetData(column {column}, wide)"),
                "too many part reads",
            ));
        }
        let mut buffer = vec![0u8; buffer_length];
        let mut indicator: SQLLEN = 0;
        let return_code = manager.get_data(stmt, column, SQL_C_WCHAR, &mut buffer, &mut indicator);
        calls.push(return_code);

        match return_code {
            SQL_SUCCESS | SQL_SUCCESS_WITH_INFO => {
                if indicator == SQL_NULL_DATA {
                    return Err(Failure::mismatch(
                        format!("SQLGetData(column {column}, wide)"),
                        "unexpected NULL cell",
                    ));
                }
                let part: Vec<u16> = buffer
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                    .collect();
                units.extend_from_slice(nul_terminated_units(&part));
                if return_code == SQL_SUCCESS {
                    return Ok((String::from_utf16_lossy(&units), calls));
                }
                if first_state(manager, stmt).as_deref() != Some("01004") {
                    return Err(Failure::mismatch(
                        format!("SQLGetData(column {column}, wide)"),
                        format!(
                            "SQL_SUCCESS_WITH_INFO without 01004 ({:?})",
                            first_state(manager, stmt)
                        ),
                    ));
                }
            }
            other => {
                return Err(failure_from_diagnostic(
                    manager,
                    &format!("SQLGetData(column {column}, wide)"),
                    SQL_HANDLE_STMT,
                    stmt,
                    other,
                ));
            }
        }
    }
}

fn check_described(
    manager: &DriverManager,
    step: &str,
    stmt: SQLHSTMT,
    described: &DescribedColumn,
    expected_name: &str,
) -> Result<(), Failure> {
    if !passed(described.return_code) {
        return Err(failure_from_diagnostic(
            manager,
            step,
            SQL_HANDLE_STMT,
            stmt,
            described.return_code,
        ));
    }
    match described_column_problem(described, expected_name) {
        Some(problem) => Err(Failure::mismatch(step, problem)),
        None => Ok(()),
    }
}

fn expect_pass(
    manager: &DriverManager,
    step: &str,
    stmt: SQLHSTMT,
    return_code: SQLRETURN,
) -> Result<(), Failure> {
    if passed(return_code) {
        Ok(())
    } else {
        Err(failure_from_diagnostic(
            manager,
            step,
            SQL_HANDLE_STMT,
            stmt,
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

/// The first diagnostic record's SQLSTATE on the statement.
fn first_state(manager: &DriverManager, stmt: SQLHSTMT) -> Option<String> {
    manager
        .diagnostics(SQL_HANDLE_STMT, stmt)
        .into_iter()
        .next()
        .map(|record| record.sql_state)
}

/// A described column must carry the expected name and usable metadata.
fn described_column_problem(described: &DescribedColumn, expected_name: &str) -> Option<String> {
    if described.name.as_deref() != Some(expected_name) {
        return Some(format!(
            "expected name {expected_name:?}, got {:?}",
            described.name
        ));
    }
    if described.data_type == SQL_UNKNOWN_TYPE {
        return Some("reported SQL_UNKNOWN_TYPE".to_owned());
    }
    if described.column_size == 0 {
        return Some("reported a zero column size".to_owned());
    }
    if !matches!(described.nullable, 0 | 1) {
        return Some(format!("reported nullable {}", described.nullable));
    }
    None
}

/// The UTF-16 unit and byte count of a name (bytes exclude the NUL).
fn wide_lengths(name: &str) -> (usize, usize) {
    let units = name.encode_utf16().count();
    (units, units * 2)
}

/// A fixed binding's indicator is the C type's size.
fn fixed_indicator_problem(target_type: SQLSMALLINT, indicator: SQLLEN) -> Option<String> {
    let size = CType::try_from(target_type).ok().and_then(CType::size)?;
    (indicator != size as SQLLEN)
        .then(|| format!("expected an indicator of {size}, got {indicator}"))
}

/// Every expected cell of a case the `--dm` coverage runs; NULL-cell cases are
/// skipped before they reach here, so every cell is present as text.
fn expected_text_rows(case: &QueryCase) -> Result<Vec<Vec<String>>, Failure> {
    case.expected
        .iter()
        .enumerate()
        .map(|(row_index, row)| {
            row.iter()
                .enumerate()
                .map(|(column_index, cell)| {
                    cell.clone().ok_or_else(|| {
                        Failure::mismatch(
                            format!("query baseline '{}'", case.name),
                            format!(
                                "row {row_index}, column {column_index} is NULL; the --dm tier expects text"
                            ),
                        )
                    })
                })
                .collect()
        })
        .collect()
}

fn expected_cell(case: &QueryCase, row: usize, column: usize) -> Result<&str, Failure> {
    case.expected
        .get(row)
        .and_then(|cells| cells.get(column))
        .and_then(|cell| cell.as_deref())
        .ok_or_else(|| {
            Failure::mismatch(
                format!("query baseline '{}'", case.name),
                format!("no text cell at row {row}, column {column}"),
            )
        })
}

/// The first query case whose SQL and column names are ASCII.
fn ascii_query_case(cases: &[QueryCase]) -> Option<&QueryCase> {
    cases.iter().find(|case| {
        case.sql.is_ascii() && case.columns.iter().all(|column| column.name.is_ascii())
    })
}

/// Fixed-target doubles compare through the baseline numeric tolerance.
fn bound_double_text(value: f64) -> String {
    value.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn described(name: &str) -> DescribedColumn {
        DescribedColumn {
            return_code: SQL_SUCCESS,
            name: Some(name.to_owned()),
            name_length: i16::try_from(name.len()).unwrap(),
            data_type: 4,
            column_size: 10,
            decimal_digits: 0,
            nullable: 0,
        }
    }

    fn case(name: &str, sql: &str, columns: &[&str]) -> QueryCase {
        QueryCase {
            name: name.to_owned(),
            sql: sql.to_owned(),
            ordered: true,
            columns: columns
                .iter()
                .map(|column| crate::query_baselines::QueryColumn {
                    name: (*column).to_owned(),
                    metadata: None,
                })
                .collect(),
            expected: Vec::new(),
            read_as: crate::query_baselines::ReadMode::Char,
            exec_as: crate::query_baselines::ExecMode::Char,
            parameters: Vec::new(),
        }
    }

    #[test]
    fn a_matching_described_column_has_no_problem() {
        assert!(described_column_problem(&described("customer_id"), "customer_id").is_none());
    }

    #[test]
    fn a_wrong_name_or_unusable_metadata_is_reported() {
        assert!(described_column_problem(&described("name"), "customer_id").is_some());

        let mut unknown = described("name");
        unknown.data_type = SQL_UNKNOWN_TYPE;
        assert!(described_column_problem(&unknown, "name").is_some());

        let mut zero = described("name");
        zero.column_size = 0;
        assert!(described_column_problem(&zero, "name").is_some());

        let mut nullable = described("name");
        nullable.nullable = 2;
        assert!(described_column_problem(&nullable, "name").is_some());
    }

    #[test]
    fn wide_lengths_count_utf16_units_and_bytes() {
        assert_eq!(wide_lengths("name"), (4, 8));
        assert_eq!(wide_lengths("\u{1F600}ab"), (4, 8));
        assert_eq!(wide_lengths(""), (0, 0));
    }

    #[test]
    fn fixed_indicators_use_the_c_type_size() {
        assert!(fixed_indicator_problem(SQL_C_BIT, 1).is_none());
        assert!(fixed_indicator_problem(SQL_C_DOUBLE, 8).is_none());
        assert!(fixed_indicator_problem(SQL_C_BIT, 8).is_some());
        assert!(fixed_indicator_problem(SQL_C_CHAR, 4).is_none());
    }

    #[test]
    fn ascii_query_case_skips_non_ascii_sql_or_columns() {
        let cases = vec![
            case("utf16", "select '\u{1F600}' as emoji", &["emoji"]),
            case("wide_name", "select name from customers", &["caf\u{e9}"]),
            case("ascii", "select name from customers", &["name"]),
        ];
        assert_eq!(
            ascii_query_case(&cases).map(|case| case.name.as_str()),
            Some("ascii")
        );
        assert!(ascii_query_case(&cases[..2]).is_none());
    }

    #[test]
    fn coverage_skips_only_cases_with_null_cells() {
        let mut wide = case("wide", "select name from customers", &["name"]);
        wide.read_as = ReadMode::Wchar;
        assert_eq!(dm_skip_reason(&wide), None);

        let mut null = case("null", "select cast(null as int) as value", &["value"]);
        null.expected = vec![vec![None]];
        assert_eq!(
            dm_skip_reason(&null),
            Some("expected rows contain NULL cells")
        );

        let text = case("text", "select name from customers", &["name"]);
        assert_eq!(dm_skip_reason(&text), None);
    }

    #[test]
    fn bound_doubles_compare_within_the_baseline_tolerance() {
        let actual = vec![vec![bound_double_text(1.0), bound_double_text(4.5)]];
        let expected = vec![vec!["1.0".to_owned(), "4.5000000000000001".to_owned()]];
        compare_rows(&actual, &expected, true).expect("doubles should compare numerically");
    }

    #[test]
    fn coverage_aggregation_names_every_failed_step() {
        let failures = vec![
            Failure::mismatch("SQLExecDirect(first)", "first problem"),
            Failure::mismatch("SQLFetch(second)", "second problem"),
        ];
        let failure = Failure::coverage("query coverage", &failures);

        assert_eq!(failure.step, "query coverage (2 case(s) failed)");
        assert_eq!(
            failure.detail,
            "SQLExecDirect(first): first problem\n    SQLFetch(second): second problem"
        );
    }
}
