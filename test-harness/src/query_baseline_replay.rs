//! The `--queries` tier: drive execute -> fetch -> get-data against a sidecar
//! and compare the accumulated rows with the captured query baselines.

use crate::query_baselines::{QueryCase, compare_rows};
use crate::{
    DriverApi, SQL_ATTR_ODBC_VERSION, SQL_C_CHAR, SQL_HANDLE_DBC, SQL_HANDLE_ENV, SQL_HANDLE_STMT,
    SQL_NO_DATA, SQL_NTS, SQL_NULL_DATA, SQL_OV_ODBC3, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO,
    SQLHANDLE, SQLINTEGER, SQLLEN,
};

/// Text buffer used for every `SQLGetData` call; longer values are read in
/// parts until `SQL_SUCCESS`.
const VALUE_BUFFER_LENGTH: SQLLEN = 256;

/// Guard against a sidecar that never completes a part-read.
const MAX_PARTS_PER_VALUE: usize = 1024;

/// One query case's result.
pub struct QueryOutcome {
    pub name: String,
    pub result: Result<(), String>,
}

/// Run every query case against one driver.
pub fn run_query_cases(driver: &dyn DriverApi, cases: &[QueryCase]) -> Vec<QueryOutcome> {
    cases
        .iter()
        .map(|case| QueryOutcome {
            name: case.name.clone(),
            result: run_case(driver, case),
        })
        .collect()
}

fn run_case(driver: &dyn DriverApi, case: &QueryCase) -> Result<(), String> {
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
        let mut input = b"DSN=queries;\0".to_vec();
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

        let mut sql = case.sql.as_bytes().to_vec();
        sql.push(0);
        let return_code = driver.exec_direct(stmt, Some(sql.as_mut_slice()), SQL_NTS as SQLINTEGER);
        if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
            return Err(format!(
                "SQLExecDirect returned {return_code}: {}",
                driver.diagnostics(SQL_HANDLE_STMT, stmt)
            ));
        }

        // SQLNumResultCols is not implemented; the captured column descriptor
        // supplies the column count.
        let rows = fetch_rows(driver, stmt, case.columns.len(), case.expected.len())?;

        compare_rows(&rows, &case.expected, case.ordered)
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

/// Fetch every row and read each column as text.
///
/// `max_rows` bounds the result as the expected row count, so a runaway
/// sidecar fails early instead of growing without limit.
pub(crate) fn fetch_rows(
    driver: &dyn DriverApi,
    stmt: SQLHANDLE,
    columns: usize,
    max_rows: usize,
) -> Result<Vec<Vec<String>>, String> {
    let mut rows: Vec<Vec<String>> = Vec::new();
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
            row.push(read_column(driver, stmt, column as u16)?);
        }
        rows.push(row);
        if rows.len() > max_rows {
            return Err(format!("returned more rows than expected ({max_rows})"));
        }
    }
    Ok(rows)
}

fn read_column(driver: &dyn DriverApi, stmt: SQLHANDLE, column: u16) -> Result<String, String> {
    let mut value = String::new();
    let mut parts = 0;
    loop {
        parts += 1;
        if parts > MAX_PARTS_PER_VALUE {
            return Err(format!("column {column}: too many part reads"));
        }
        let (return_code, text, indicator) =
            driver.get_data(stmt, column, SQL_C_CHAR, VALUE_BUFFER_LENGTH);

        match return_code {
            SQL_SUCCESS | SQL_SUCCESS_WITH_INFO => {
                if text.is_none() || indicator == Some(SQL_NULL_DATA) {
                    return Err(format!("column {column}: unexpected NULL cell"));
                }
                value.push_str(text.as_deref().unwrap_or_default());
                if return_code == SQL_SUCCESS {
                    return Ok(value);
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
