//! Optional setup SQL for the `--setup-sql` flag.
//!
//! `split_setup_sql` splits a setup script on top-level semicolons, skipping
//! semicolons inside string literals, quoted and bracketed identifiers, and
//! comments. `load_setup_sql` reads and splits a file, rejecting an empty or
//! comment-only script. `run_setup_statements` executes the statements against
//! one driver and prints the `tier=setup` result lines.

use std::path::Path;

use crate::{
    DriverApi, SQL_ATTR_ODBC_VERSION, SQL_CLOSE, SQL_HANDLE_DBC, SQL_HANDLE_ENV, SQL_HANDLE_STMT,
    SQL_NO_DATA, SQL_NTS, SQL_OV_ODBC3, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQLHANDLE, SQLINTEGER,
    SQLLEN,
};

/// How a setup run failed.
enum SetupFailure {
    Connect(String),
    Statement { index: usize, diagnostic: String },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScanState {
    Normal,
    SingleQuote,
    DoubleQuote,
    Bracket,
    LineComment,
    BlockComment,
}

/// Split a setup script on top-level `;` characters.
///
/// Single-quoted literals (`''` escapes a quote), double-quoted identifiers
/// (`""` escapes a quote), bracketed identifiers, `--` line comments, and
/// `/* ... */` block comments do not split. Comments inside a statement are
/// kept verbatim; segments with no SQL text are skipped; an unterminated
/// construct swallows the rest of the text into the current statement.
pub fn split_setup_sql(text: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut current = String::new();
    let mut state = ScanState::Normal;
    let mut chars = text.chars().peekable();

    while let Some(ch) = chars.next() {
        match state {
            ScanState::Normal => {
                if ch == ';' {
                    push_statement(&mut statements, &current);
                    current.clear();
                    continue;
                }
                current.push(ch);
                match ch {
                    '\'' => state = ScanState::SingleQuote,
                    '"' => state = ScanState::DoubleQuote,
                    '[' => state = ScanState::Bracket,
                    '-' if chars.peek() == Some(&'-') => {
                        if let Some(next) = chars.next() {
                            current.push(next);
                        }
                        state = ScanState::LineComment;
                    }
                    '/' if chars.peek() == Some(&'*') => {
                        if let Some(next) = chars.next() {
                            current.push(next);
                        }
                        state = ScanState::BlockComment;
                    }
                    _ => {}
                }
            }
            ScanState::SingleQuote => {
                current.push(ch);
                if ch == '\'' {
                    if chars.peek() == Some(&'\'') {
                        if let Some(next) = chars.next() {
                            current.push(next);
                        }
                    } else {
                        state = ScanState::Normal;
                    }
                }
            }
            ScanState::DoubleQuote => {
                current.push(ch);
                if ch == '"' {
                    if chars.peek() == Some(&'"') {
                        if let Some(next) = chars.next() {
                            current.push(next);
                        }
                    } else {
                        state = ScanState::Normal;
                    }
                }
            }
            ScanState::Bracket => {
                current.push(ch);
                if ch == ']' {
                    state = ScanState::Normal;
                }
            }
            ScanState::LineComment => {
                current.push(ch);
                if ch == '\n' {
                    state = ScanState::Normal;
                }
            }
            ScanState::BlockComment => {
                current.push(ch);
                if ch == '*' && chars.peek() == Some(&'/') {
                    if let Some(next) = chars.next() {
                        current.push(next);
                    }
                    state = ScanState::Normal;
                }
            }
        }
    }

    push_statement(&mut statements, &current);
    statements
}

fn push_statement(statements: &mut Vec<String>, segment: &str) {
    let trimmed = segment.trim();
    if has_sql_content(trimmed) {
        statements.push(trimmed.to_owned());
    }
}

/// Whether a segment holds anything besides whitespace and comments.
fn has_sql_content(segment: &str) -> bool {
    let mut chars = segment.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_whitespace() {
            continue;
        }
        if ch == '-' && chars.peek() == Some(&'-') {
            chars.next();
            for next in chars.by_ref() {
                if next == '\n' {
                    break;
                }
            }
            continue;
        }
        if ch == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut previous = '\0';
            for next in chars.by_ref() {
                if previous == '*' && next == '/' {
                    break;
                }
                previous = next;
            }
            continue;
        }
        return true;
    }
    false
}

/// Read a setup script and split it into statements.
///
/// A missing, unreadable, empty, or comment-only file is an error naming
/// `--setup-sql`.
pub fn load_setup_sql(path: &Path) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("--setup-sql {}: {error}", path.display()))?;
    let statements = split_setup_sql(&text);
    if statements.is_empty() {
        return Err(format!(
            "--setup-sql {}: the file contains no SQL statements",
            path.display()
        ));
    }
    Ok(statements)
}

/// Execute the setup statements on one driver, printing the `tier=setup`
/// output. Returns `false` when connecting or a statement failed.
pub(crate) fn run_setup_statements(
    driver: &dyn DriverApi,
    connection_string: &str,
    statements: &[String],
) -> bool {
    let mut env: SQLHANDLE = std::ptr::null_mut();
    let mut dbc: SQLHANDLE = std::ptr::null_mut();
    let mut passed = 0usize;

    let outcome = (|| -> Result<(), SetupFailure> {
        let (return_code, allocated_env) = driver.alloc_env();
        env = allocated_env;
        if return_code != SQL_SUCCESS {
            return Err(SetupFailure::Connect(format!(
                "SQLAllocHandle(ENV) returned {return_code}"
            )));
        }
        let return_code = driver.set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3 as SQLLEN);
        if return_code != SQL_SUCCESS {
            return Err(SetupFailure::Connect(
                driver.diagnostics(SQL_HANDLE_ENV, env),
            ));
        }
        let (return_code, allocated_dbc) = driver.alloc_connect(env);
        dbc = allocated_dbc;
        if return_code != SQL_SUCCESS {
            return Err(SetupFailure::Connect(format!(
                "SQLAllocHandle(DBC) returned {return_code}"
            )));
        }
        let mut input = connection_string.as_bytes().to_vec();
        input.push(0);
        let mut output = [0u8; 128];
        let (return_code, _) = driver.driver_connect(dbc, &mut input, &mut output);
        if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
            return Err(SetupFailure::Connect(
                driver.diagnostics(SQL_HANDLE_DBC, dbc),
            ));
        }

        for (index, statement) in statements.iter().enumerate() {
            let (return_code, stmt) = driver.alloc_stmt(dbc);
            if return_code != SQL_SUCCESS {
                return Err(SetupFailure::Statement {
                    index: index + 1,
                    diagnostic: driver.diagnostics(SQL_HANDLE_DBC, dbc),
                });
            }
            let mut sql = statement.as_bytes().to_vec();
            sql.push(0);
            let return_code =
                driver.exec_direct(stmt, Some(sql.as_mut_slice()), SQL_NTS as SQLINTEGER);
            let failed = !matches!(
                return_code,
                SQL_SUCCESS | SQL_SUCCESS_WITH_INFO | SQL_NO_DATA
            );
            if failed {
                let diagnostic = driver.diagnostics(SQL_HANDLE_STMT, stmt);
                let _ = driver.free_stmt(stmt, SQL_CLOSE);
                let _ = driver.free_handle(SQL_HANDLE_STMT, stmt);
                return Err(SetupFailure::Statement {
                    index: index + 1,
                    diagnostic,
                });
            }
            let _ = driver.free_stmt(stmt, SQL_CLOSE);
            let _ = driver.free_handle(SQL_HANDLE_STMT, stmt);
            passed += 1;
        }
        Ok(())
    })();

    if !dbc.is_null() {
        let _ = driver.disconnect(dbc);
        let _ = driver.free_handle(SQL_HANDLE_DBC, dbc);
    }
    if !env.is_null() {
        let _ = driver.free_handle(SQL_HANDLE_ENV, env);
    }

    match outcome {
        Ok(()) => {
            println!("SUMMARY tier=setup passed={passed} failed=0");
            true
        }
        Err(SetupFailure::Connect(diagnostic)) => {
            println!("FAIL  setup connect");
            println!("      {diagnostic}");
            println!("SUMMARY tier=setup passed=0 failed=1");
            false
        }
        Err(SetupFailure::Statement { index, diagnostic }) => {
            println!("FAIL  setup statement {index}");
            println!("      {diagnostic}");
            println!("SUMMARY tier=setup passed={passed} failed=1");
            false
        }
    }
}
