//! The `--queries` tier: drive execute -> fetch -> get-data against a sidecar
//! and compare the accumulated rows with the captured query baselines.

use crate::query_baselines::{ExecMode, QueryCase, QueryColumn, ReadMode, compare_query_rows};
use crate::{
    DEFAULT_QUERIES_CONNECTION_STRING, DriverApi, SQL_ATTR_ODBC_VERSION, SQL_C_CHAR, SQL_C_WCHAR,
    SQL_HANDLE_DBC, SQL_HANDLE_ENV, SQL_HANDLE_STMT, SQL_NO_DATA, SQL_NO_NULLS, SQL_NTS,
    SQL_NULL_DATA, SQL_NULLABLE, SQL_OV_ODBC3, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQLHANDLE,
    SQLINTEGER, SQLLEN,
};

/// Text buffer used for every `SQLGetData` call; longer values are read in
/// parts until `SQL_SUCCESS`.
const VALUE_BUFFER_LENGTH: SQLLEN = 256;

/// `SQLDescribeCol` name buffer length in bytes.
const NAME_BUFFER_LENGTH: i16 = 256;

/// Guard against a sidecar that never completes a part-read.
const MAX_PARTS_PER_VALUE: usize = 1024;

/// One query case's result.
pub struct QueryOutcome {
    pub name: String,
    pub result: Result<(), String>,
}

/// Run every query case against one driver.
pub fn run_query_cases(driver: &dyn DriverApi, cases: &[QueryCase]) -> Vec<QueryOutcome> {
    run_query_cases_with(driver, cases, DEFAULT_QUERIES_CONNECTION_STRING)
}

/// Run every query case against one driver with a configured connection string.
pub fn run_query_cases_with(
    driver: &dyn DriverApi,
    cases: &[QueryCase],
    connection_string: &str,
) -> Vec<QueryOutcome> {
    cases
        .iter()
        .map(|case| QueryOutcome {
            name: case.name.clone(),
            result: run_case(driver, case, connection_string),
        })
        .collect()
}

fn run_case(
    driver: &dyn DriverApi,
    case: &QueryCase,
    connection_string: &str,
) -> Result<(), String> {
    let mut env: SQLHANDLE = std::ptr::null_mut();
    let mut dbc: SQLHANDLE = std::ptr::null_mut();
    let mut stmt: SQLHANDLE = std::ptr::null_mut();

    let result = (|| {
        let (return_code, allocated_env) = driver.alloc_env();
        env = allocated_env;
        if return_code != SQL_SUCCESS {
            return Err(format!("SQLAllocHandle(ENV) returned {return_code}"));
        }
        let return_code = driver.set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3 as SQLLEN);
        if return_code != SQL_SUCCESS {
            return Err(format!(
                "SQLSetEnvAttr returned {return_code}: {}",
                driver.diagnostics(SQL_HANDLE_ENV, env)
            ));
        }

        let (return_code, allocated_dbc) = driver.alloc_connect(env);
        dbc = allocated_dbc;
        if return_code != SQL_SUCCESS {
            return Err(format!("SQLAllocHandle(DBC) returned {return_code}"));
        }
        let mut input = connection_string.as_bytes().to_vec();
        input.push(0);
        let mut output = [0u8; 128];
        let (return_code, _) = driver.driver_connect(dbc, &mut input, &mut output);
        if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
            return Err(format!(
                "SQLDriverConnect returned {return_code}: {}",
                driver.diagnostics(SQL_HANDLE_DBC, dbc)
            ));
        }

        let (return_code, allocated_stmt) = driver.alloc_stmt(dbc);
        stmt = allocated_stmt;
        if return_code != SQL_SUCCESS {
            return Err(format!("SQLAllocHandle(STMT) returned {return_code}"));
        }

        for binding in &case.parameters {
            let return_code = driver.bind_parameter_value(stmt, binding);
            if return_code != SQL_SUCCESS {
                return Err(format!(
                    "SQLBindParameter({}) returned {return_code}: {}",
                    binding.number,
                    driver.diagnostics(SQL_HANDLE_STMT, stmt)
                ));
            }
        }

        // `wchar` sends the text as UTF-16LE through SQLExecDirectW so an
        // N-prefixed literal can carry a non-ANSI character; every other case
        // uses the ANSI entrypoint.
        let return_code = match case.exec_as {
            ExecMode::Wchar => {
                let units: Vec<u16> = case.sql.encode_utf16().collect();
                driver.exec_direct_w(stmt, &units, SQL_NTS as SQLINTEGER)
            }
            ExecMode::Char => {
                let mut sql = case.sql.as_bytes().to_vec();
                sql.push(0);
                driver.exec_direct(stmt, Some(sql.as_mut_slice()), SQL_NTS as SQLINTEGER)
            }
        };
        if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
            return Err(format!(
                "SQLExecDirect returned {return_code}: {}",
                driver.diagnostics(SQL_HANDLE_STMT, stmt)
            ));
        }

        let (return_code, count) = driver.num_result_cols(stmt);
        if return_code != SQL_SUCCESS {
            return Err(format!(
                "SQLNumResultCols returned {return_code}: {}",
                driver.diagnostics(SQL_HANDLE_STMT, stmt)
            ));
        }
        let count = usize::try_from(count)
            .map_err(|_| format!("SQLNumResultCols reported a negative count ({count})"))?;
        if count != case.columns.len() {
            return Err(format!(
                "SQLNumResultCols reported {count} columns; expected {}",
                case.columns.len()
            ));
        }

        assert_metadata(driver, stmt, &case.columns)?;

        let rows = fetch_rows_with(
            driver,
            stmt,
            case.columns.len(),
            case.expected.len(),
            case.read_as,
        )?;

        compare_query_rows(&rows, &case.expected, case.ordered)
    })();

    if !stmt.is_null() {
        let _ = driver.free_handle(SQL_HANDLE_STMT, stmt);
    }
    if !dbc.is_null() {
        let _ = driver.disconnect(dbc);
        let _ = driver.free_handle(SQL_HANDLE_DBC, dbc);
    }
    if !env.is_null() {
        let _ = driver.free_handle(SQL_HANDLE_ENV, env);
    }

    result
}

/// Assert the fixture's metadata for every v2 column; v1 columns skip it.
fn assert_metadata(
    driver: &dyn DriverApi,
    stmt: SQLHANDLE,
    columns: &[QueryColumn],
) -> Result<(), String> {
    for (index, column) in columns.iter().enumerate() {
        let Some(metadata) = &column.metadata else {
            continue;
        };
        let number = u16::try_from(index + 1)
            .map_err(|_| format!("column {} does not fit SQLUSMALLINT", index + 1))?;
        let (return_code, name, _name_length, type_code, column_size, decimal_digits, nullable) =
            driver.describe_col(stmt, number, NAME_BUFFER_LENGTH, false);
        if return_code != SQL_SUCCESS {
            return Err(format!(
                "SQLDescribeCol({number}) returned {return_code}: {}",
                driver.diagnostics(SQL_HANDLE_STMT, stmt)
            ));
        }
        if name.as_deref() != Some(column.name.as_str()) {
            return Err(format!(
                "column {number}: SQLDescribeCol name {:?}; expected {:?}",
                name, column.name
            ));
        }
        if type_code != metadata.type_code {
            return Err(format!(
                "column {number}: typeCode {type_code}; expected {}",
                metadata.type_code
            ));
        }
        if column_size != metadata.column_size {
            return Err(format!(
                "column {number}: columnSize {column_size}; expected {}",
                metadata.column_size
            ));
        }
        if decimal_digits != metadata.decimal_digits {
            return Err(format!(
                "column {number}: decimalDigits {decimal_digits}; expected {}",
                metadata.decimal_digits
            ));
        }
        let expected_nullable = if metadata.nullable {
            SQL_NULLABLE
        } else {
            SQL_NO_NULLS
        };
        if nullable != expected_nullable {
            return Err(format!(
                "column {number}: nullable {nullable}; expected {expected_nullable}"
            ));
        }
    }
    Ok(())
}

/// Fetch every row and read each column as text, rejecting NULL cells.
///
/// The parameter tier's baselines have no NULL cells, so a NULL here is a
/// failure. The query tier uses [`fetch_rows_with`] to keep NULLs.
///
/// `max_rows` bounds the result as the expected row count, so a runaway
/// sidecar fails early instead of growing without limit.
pub(crate) fn fetch_rows(
    driver: &dyn DriverApi,
    stmt: SQLHANDLE,
    columns: usize,
    max_rows: usize,
) -> Result<Vec<Vec<String>>, String> {
    let rows = fetch_rows_with(driver, stmt, columns, max_rows, ReadMode::Char)?;
    rows.into_iter()
        .enumerate()
        .map(|(row_index, row)| {
            row.into_iter()
                .enumerate()
                .map(|(column_index, cell)| {
                    cell.ok_or_else(|| {
                        format!(
                            "row {row_index}, column {}: unexpected NULL cell",
                            column_index + 1
                        )
                    })
                })
                .collect()
        })
        .collect()
}

/// Fetch every row and read each column with `read_as`, keeping NULL cells.
pub(crate) fn fetch_rows_with(
    driver: &dyn DriverApi,
    stmt: SQLHANDLE,
    columns: usize,
    max_rows: usize,
    read_as: ReadMode,
) -> Result<Vec<Vec<Option<String>>>, String> {
    let mut rows: Vec<Vec<Option<String>>> = Vec::new();
    loop {
        let return_code = driver.fetch(stmt);
        match return_code {
            SQL_NO_DATA => break,
            SQL_SUCCESS | SQL_SUCCESS_WITH_INFO => {}
            other => {
                return Err(format!(
                    "SQLFetch returned {other}: {}",
                    driver.diagnostics(SQL_HANDLE_STMT, stmt)
                ));
            }
        }

        let mut row = Vec::with_capacity(columns);
        for column in 1..=columns {
            row.push(read_column(driver, stmt, column as u16, read_as)?);
        }
        rows.push(row);
        if rows.len() > max_rows {
            return Err(format!("returned more rows than expected ({max_rows})"));
        }
    }
    Ok(rows)
}

fn read_column(
    driver: &dyn DriverApi,
    stmt: SQLHANDLE,
    column: u16,
    read_as: ReadMode,
) -> Result<Option<String>, String> {
    let mut value = String::new();
    let mut parts = 0;
    loop {
        parts += 1;
        if parts > MAX_PARTS_PER_VALUE {
            return Err(format!("column {column}: too many part reads"));
        }
        let (return_code, part, is_null) = match read_as {
            ReadMode::Char => {
                let (return_code, text, indicator) =
                    driver.get_data(stmt, column, SQL_C_CHAR, VALUE_BUFFER_LENGTH);
                (return_code, text, indicator == Some(SQL_NULL_DATA))
            }
            ReadMode::Wchar => {
                let (return_code, indicator, bytes) =
                    driver.get_data_bytes(stmt, column, SQL_C_WCHAR, VALUE_BUFFER_LENGTH, false);
                (
                    return_code,
                    Some(decode_wchar_part(&bytes)),
                    indicator == SQL_NULL_DATA,
                )
            }
        };

        match return_code {
            SQL_SUCCESS | SQL_SUCCESS_WITH_INFO => {
                if is_null || part.is_none() {
                    return Ok(None);
                }
                value.push_str(part.as_deref().unwrap_or_default());
                if return_code == SQL_SUCCESS {
                    return Ok(Some(value));
                }
                let (_, state) = driver.get_diag_rec(SQL_HANDLE_STMT, stmt, 1);
                if state.as_deref() != Some("01004") {
                    return Err(format!(
                        "column {column}: SQL_SUCCESS_WITH_INFO without 01004 ({state:?})"
                    ));
                }
            }
            other => {
                return Err(format!(
                    "column {column}: SQLGetData returned {other}: {}",
                    driver.diagnostics(SQL_HANDLE_STMT, stmt)
                ));
            }
        }
    }
}

/// Decode a `SQL_C_WCHAR` part up to the first NUL code unit.
fn decode_wchar_part(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}
