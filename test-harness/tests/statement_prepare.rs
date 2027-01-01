//! SDK conformance: host-local `SQLPrepare` behavior.
//!
//! The prepared-only captured scenarios replay through the golden suite. This
//! file keeps the host-defined contract the mock can exercise directly: input
//! validation, the open-cursor gate, replacement and execute/close
//! transitions, the prepared-state metadata and error behavior, the explicit
//! length reaching the sidecar, and sidecar/transport failure mapping.

#![allow(clippy::too_many_lines)]

use flex_odbc_test_harness::*;
use flex_odbc_test_support::EnvGuard;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const CUSTOMER_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
const TWO_COLUMN_QUERY: &[u8] = b"select customer_id, name from customers order by customer_id\0";
const CREDIT_LIMIT_QUERY: &[u8] = b"select credit_limit from customers order by customer_id\0";
const NON_QUERY: &[u8] = b"create table row_count_temp (id int not null, name varchar(20) null)\0";

fn connect(dbc: SQLHDBC) {
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
        SQL_SUCCESS,
        "connect: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
}

fn prepare_text(stmt: SQLHSTMT, query: &[u8]) -> SQLRETURN {
    let mut text = query.to_vec();
    prepare(stmt, Some(text.as_mut_slice()), NTS)
}

fn expect_sqlstate(stmt: SQLHSTMT, state: &str, context: &str) {
    let (return_code, actual) = get_diag_rec(SQL_HANDLE_STMT, stmt, 1);
    assert!(
        return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
        "{context}: no diagnostic record"
    );
    assert_eq!(actual.as_deref(), Some(state), "{context}");
}

#[test]
fn statement_prepare() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    // --- input validation and the prepared-state contract -----------------
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // A null StatementText pointer is HY009; a zero or negative TextLength
    // other than SQL_NTS is HY090.
    assert_eq!(prepare(stmt, None, NTS), SQL_ERROR);
    expect_sqlstate(stmt, "HY009", "null statement text");

    let mut text = TWO_COLUMN_QUERY.to_vec();
    assert_eq!(prepare(stmt, Some(text.as_mut_slice()), 0), SQL_ERROR);
    expect_sqlstate(stmt, "HY090", "zero text length");
    assert_eq!(prepare(stmt, Some(text.as_mut_slice()), -5), SQL_ERROR);
    expect_sqlstate(stmt, "HY090", "negative text length");

    // A successful prepare installs the IRD and no cursor or row count.
    assert_eq!(prepare_text(stmt, TWO_COLUMN_QUERY), SQL_SUCCESS);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 2));

    let (return_code, name, name_length, data_type, column_size, decimal_digits, nullable) =
        describe_col(stmt, 2, 256, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(name.as_deref(), Some("name"));
    assert_eq!(name_length, 4);
    assert_eq!(data_type, -9);
    assert_eq!(column_size, 64);
    assert_eq!(decimal_digits, 0);
    assert_eq!(nullable, SQL_NO_NULLS);

    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_CONCISE_TYPE),
        (SQL_SUCCESS, 4)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_COUNT),
        (SQL_SUCCESS, 2)
    );

    // No execute has happened: no row count, no cursor, and no positioned row.
    assert_eq!(row_count(stmt).0, SQL_ERROR);
    expect_sqlstate(stmt, "HY010", "row count after prepare");
    assert_eq!(get_data_bytes(stmt, 1, SQL_C_CHAR, 64).0, SQL_ERROR);
    expect_sqlstate(stmt, "HY010", "get data after prepare");
    assert_eq!(close_cursor(stmt), SQL_ERROR);
    expect_sqlstate(stmt, "24000", "close cursor after prepare");

    // SQLFreeStmt(SQL_CLOSE) succeeds with no cursor and preserves the
    // prepared query and its IRD.
    assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 2));

    // A second prepare replaces the first query's metadata.
    assert_eq!(prepare_text(stmt, CREDIT_LIMIT_QUERY), SQL_SUCCESS);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 1));

    // SQLExecDirect after a prepare succeeds and replaces the prepared state;
    // its open cursor then blocks a new prepare with 24000.
    let mut direct = TWO_COLUMN_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(direct.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 2));
    assert_eq!(prepare_text(stmt, CUSTOMER_QUERY), SQL_ERROR);
    expect_sqlstate(stmt, "24000", "prepare over an unfetched cursor");

    // Closing the cursor returns the statement to an idle, preparable state:
    // SQLExecDirect cleared the prepared query, so the cleared IRD is not
    // resurrected as a prepared count.
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(num_result_cols(stmt).0, SQL_ERROR);
    expect_sqlstate(stmt, "HY010", "num result cols after exec-direct close");
    assert_eq!(prepare_text(stmt, TWO_COLUMN_QUERY), SQL_SUCCESS);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 2));

    // A prepared non-query reports 0 columns, and other metadata reads are
    // 07005.
    assert_eq!(prepare_text(stmt, NON_QUERY), SQL_SUCCESS);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 0));
    assert_eq!(describe_col(stmt, 1, 256, false).0, SQL_ERROR);
    expect_sqlstate(stmt, "07005", "describe col after prepare non-query");

    // The explicit TextLength selects exactly its prefix: the sidecar sees
    // "SELECT 1", not the trailing comment.
    let mut explicit = b"SELECT 1 -- ignored\0".to_vec();
    assert_eq!(prepare(stmt, Some(explicit.as_mut_slice()), 8), SQL_SUCCESS);
    let reported = config.reported();
    assert!(
        reported.lines().any(|line| {
            let mut fields = line.splitn(4, ' ');
            fields.next() == Some("prepare") && fields.nth(2) == Some("SELECT 1")
        }),
        "the sidecar did not receive the explicit-length prefix: {reported:?}"
    );

    // Statement text has its own cap: one byte above the old 1 MiB string cap
    // succeeds, while a length above MAX_STATEMENT_BYTES is HY000 without
    // reading the buffer or sending a frame.
    let mut above_old_cap = vec![b' '; 1_048_577];
    assert_eq!(
        prepare(stmt, Some(above_old_cap.as_mut_slice()), 1_048_577),
        SQL_SUCCESS
    );
    let prepare_frames = || -> usize {
        config
            .reported()
            .lines()
            .filter(|line| *line == "request prepare")
            .count()
    };
    let before = prepare_frames();
    let mut tiny = [b'a'; 8];
    assert_eq!(
        prepare(stmt, Some(tiny.as_mut_slice()), 67_043_329),
        SQL_ERROR
    );
    expect_sqlstate(stmt, "HY000", "over-cap statement text");
    assert_eq!(prepare_frames(), before);

    // A fetched cursor is also an open cursor: fetch, then prepare is 24000.
    assert_eq!(
        exec_direct(stmt, Some(direct.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(prepare_text(stmt, CUSTOMER_QUERY), SQL_ERROR);
    expect_sqlstate(stmt, "24000", "prepare over a fetched cursor");

    // SQLDisconnect invalidates the live statement handle (ADR 0045 D1).
    expect_success(disconnect(dbc), "SQLDisconnect");
    assert_eq!(prepare_text(stmt, CUSTOMER_QUERY), SQL_INVALID_HANDLE);

    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free DBC after disconnect",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free ENV after disconnect",
    );

    // --- sidecar-reported prepare failure ----------------------------------
    config.set_mode("prepare-fail");
    let fail_state = EnvGuard::new();
    fail_state.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
    fail_state.set("MOCK_SIDECAR_MESSAGE", "mock prepare failure");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(prepare_text(stmt, TWO_COLUMN_QUERY), SQL_ERROR);
    expect_sqlstate(stmt, "HYT00", "prepare-fail");

    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free STMT after failure",
    );
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC after failure");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV after failure");

    config.clear_mode();
    drop(fail_state);

    // --- transport failure during prepare -> 08S01 -------------------------
    // The mock exits after the connect response, so the first prepare request
    // fails on the pipe.
    config.set_mode("die-after-connect");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(prepare_text(stmt, TWO_COLUMN_QUERY), SQL_ERROR);
    expect_sqlstate(stmt, "08S01", "prepare after sidecar exit");

    config.clear_mode();
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT after 08S01");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC after 08S01");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV after 08S01");
}
