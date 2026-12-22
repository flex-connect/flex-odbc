//! The `--parameters` tier: bind each fixture value, execute the statement,
//! fetch every row with `SQLGetData`, and compare the rows with the parameter
//! baselines.
//!
//! The fetch and part-read loop is the same one `--queries` uses, so this tier
//! consumes [`crate::query_baseline_replay::fetch_rows`] and
//! [`crate::query_baselines::compare_rows`].

use crate::parameter_baselines::ParameterCase;
use crate::query_baseline_replay::fetch_rows;
use crate::query_baselines::compare_rows;
use crate::{
    DEFAULT_PARAMETERS_CONNECTION_STRING, DriverApi, SQL_ATTR_ODBC_VERSION, SQL_HANDLE_DBC,
    SQL_HANDLE_ENV, SQL_HANDLE_STMT, SQL_NTS, SQL_OV_ODBC3, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO,
    SQLHANDLE, SQLINTEGER, SQLLEN,
};

/// One parameter case's result.
pub struct ParameterOutcome {
    pub name: String,
    pub result: Result<(), String>,
}

/// Run every parameter case against one driver.
pub fn run_parameter_cases(
    driver: &dyn DriverApi,
    cases: &[ParameterCase],
) -> Vec<ParameterOutcome> {
    run_parameter_cases_with(driver, cases, DEFAULT_PARAMETERS_CONNECTION_STRING)
}

/// Run every parameter case against one driver with a configured connection
/// string.
pub fn run_parameter_cases_with(
    driver: &dyn DriverApi,
    cases: &[ParameterCase],
    connection_string: &str,
) -> Vec<ParameterOutcome> {
    cases
        .iter()
        .map(|case| ParameterOutcome {
            name: case.name.clone(),
            result: run_case(driver, case, connection_string),
        })
        .collect()
}

fn run_case(
    driver: &dyn DriverApi,
    case: &ParameterCase,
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
            if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
                return Err(format!(
                    "SQLBindParameter({}) returned {return_code}: {}",
                    binding.number,
                    driver.diagnostics(SQL_HANDLE_STMT, stmt)
                ));
            }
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
