// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used)]

//! Fixture-building tests over a synthetic interleaved trace.

use client_simulator::fixture::{self, CUSTOMERS_SAMPLE_SQL, Fixture, ORDERS_SAMPLE_SQL};
use client_simulator::trace::Trace;

const ORDERS: &str = "1111-aaaa";
const CUSTOMERS: &str = "2222-bbbb";

fn enter(thread: &str, function: &str, args: &[&str]) -> String {
    let mut text = format!("Microsoft.Mashu {thread}\tENTER {function} \n");
    for arg in args {
        text.push_str("\t\t");
        text.push_str(arg);
        text.push('\n');
    }
    text.push('\n');
    text
}

fn exit(thread: &str, function: &str, code: i32, name: &str, args: &[&str]) -> String {
    let mut text =
        format!("Microsoft.Mashu {thread}\tEXIT  {function}  with return code {code} ({name})\n");
    for arg in args {
        text.push_str("\t\t");
        text.push_str(arg);
        text.push('\n');
    }
    text.push('\n');
    text
}

fn call(
    thread: &str,
    function: &str,
    code: i32,
    name: &str,
    enter_args: &[&str],
    exit_args: &[&str],
) -> String {
    let mut text = enter(thread, function, enter_args);
    text.push_str(&exit(thread, function, code, name, exit_args));
    text
}

fn alloc_env(thread: &str, raw: &str) -> String {
    call(
        thread,
        "SQLAllocHandle",
        0,
        "SQL_SUCCESS",
        &[
            "SQLSMALLINT                  1 <SQL_HANDLE_ENV>",
            "SQLHANDLE           0x0000000000000000",
            "SQLHANDLE *         0x0000000000001000",
        ],
        &[
            "SQLSMALLINT                  1 <SQL_HANDLE_ENV>",
            "SQLHANDLE           0x0000000000000000",
            &format!("SQLHANDLE *         0x0000000000001000 ( {raw})"),
        ],
    )
}

fn alloc_dbc(thread: &str, env: &str, raw: &str) -> String {
    call(
        thread,
        "SQLAllocHandle",
        0,
        "SQL_SUCCESS",
        &[
            "SQLSMALLINT                  2 <SQL_HANDLE_DBC>",
            &format!("SQLHANDLE           {env}"),
            "SQLHANDLE *         0x0000000000002000",
        ],
        &[
            "SQLSMALLINT                  2 <SQL_HANDLE_DBC>",
            &format!("SQLHANDLE           {env}"),
            &format!("SQLHANDLE *         0x0000000000002000 ( {raw})"),
        ],
    )
}

fn alloc_stmt(thread: &str, dbc: &str, raw: &str) -> String {
    call(
        thread,
        "SQLAllocHandle",
        0,
        "SQL_SUCCESS",
        &[
            "SQLSMALLINT                  3 <SQL_HANDLE_STMT>",
            &format!("SQLHANDLE           {dbc}"),
            "SQLHANDLE *         0x0000000000003000",
        ],
        &[
            "SQLSMALLINT                  3 <SQL_HANDLE_STMT>",
            &format!("SQLHANDLE           {dbc}"),
            &format!("SQLHANDLE *         0x0000000000003000 ( {raw})"),
        ],
    )
}

fn set_env(
    thread: &str,
    env: &str,
    attribute: i32,
    name: &str,
    value: i32,
    value_name: &str,
) -> String {
    call(
        thread,
        "SQLSetEnvAttr",
        0,
        "SQL_SUCCESS",
        &[
            &format!("SQLHENV             {env}"),
            &format!("SQLINTEGER                 {attribute} <{name}>"),
            &format!("SQLPOINTER                 {value} <{value_name}>"),
            "SQLINTEGER                  -6 ",
        ],
        &[
            &format!("SQLHENV             {env}"),
            &format!("SQLINTEGER                 {attribute} <{name}>"),
            &format!("SQLPOINTER                 {value} <{value_name}>"),
            "SQLINTEGER                  -6 ",
        ],
    )
}

fn driver_connect(thread: &str, dbc: &str) -> String {
    call(
        thread,
        "SQLDriverConnectW",
        1,
        "SQL_SUCCESS_WITH_INFO",
        &[
            &format!("HDBC                {dbc}"),
            "HWND                0x0000000000000000",
            "WCHAR *             0x0000000000004000 [      -3] \"******\\ 0\"",
            "SWORD                       -3 ",
            "WCHAR *             0x0000000000004000 ",
            "SWORD                       -3 ",
            "SWORD *             0x0000000000000000",
            "UWORD                        0 <SQL_DRIVER_NOPROMPT>",
        ],
        &[
            &format!("HDBC                {dbc}"),
            "HWND                0x0000000000000000",
            "WCHAR *             0x0000000000004000 [      -3] \"******\\ 0\"",
            "SWORD                       -3 ",
            "WCHAR *             0x0000000000004000 <Invalid buffer length!> [-3]",
            "SWORD                       -3 ",
            "SWORD *             0x0000000000000000",
            "UWORD                        0 <SQL_DRIVER_NOPROMPT>",
        ],
    )
}

fn get_info(thread: &str, dbc: &str, info: i32, name: &str, value: &str) -> String {
    call(
        thread,
        "SQLGetInfoW",
        0,
        "SQL_SUCCESS",
        &[
            &format!("HDBC                {dbc}"),
            &format!("UWORD                       {info} <{name}>"),
            "PTR                 0x0000000000005000 ",
            "SWORD                      100 ",
            "SWORD *             0x0000000000006000",
        ],
        &[
            &format!("HDBC                {dbc}"),
            &format!("UWORD                       {info} <{name}>"),
            &format!("PTR                 0x0000000000005000 [      24] \"{value}\""),
            "SWORD                      100 ",
            "SWORD *             0x0000000000006000 (24)",
        ],
    )
}

fn exec_direct(thread: &str, stmt: &str, sql: &str) -> String {
    let escaped = sql.replace("\r\n", "\\ d\\ a");
    let value = format!("WCHAR *             0x0000000000007000 [      -3] \"{escaped}\\ 0\"");
    call(
        thread,
        "SQLExecDirectW",
        0,
        "SQL_SUCCESS",
        &[
            &format!("HSTMT               {stmt}"),
            &value,
            "SDWORD                    -3 ",
        ],
        &[
            &format!("HSTMT               {stmt}"),
            &value,
            "SDWORD                    -3 ",
        ],
    )
}

fn num_result_cols(thread: &str, stmt: &str, count: i32) -> String {
    call(
        thread,
        "SQLNumResultCols",
        0,
        "SQL_SUCCESS",
        &[
            &format!("HSTMT               {stmt}"),
            "SWORD *             0x0000000000008000",
        ],
        &[
            &format!("HSTMT               {stmt}"),
            &format!("SWORD *             0x0000000000008000 ({count})"),
        ],
    )
}

fn col_attribute_name(thread: &str, stmt: &str) -> String {
    call(
        thread,
        "SQLColAttributeW",
        0,
        "SQL_SUCCESS",
        &[
            &format!("SQLHSTMT            {stmt}"),
            "SQLSMALLINT                  1 ",
            "SQLSMALLINT               1011 <SQL_DESC_NAME>",
            "SQLPOINTER          0x0000000000009000",
            "SQLSMALLINT               4096 ",
            "SQLSMALLINT *       0x000000000000a000",
            "SQLPOINTER          [Unknown attribute 1011]",
        ],
        &[
            &format!("SQLHSTMT            {stmt}"),
            "SQLSMALLINT                  1 ",
            "SQLSMALLINT               1011 <SQL_DESC_NAME>",
            "SQLPOINTER          0x0000000000009000",
            "SQLSMALLINT               4096 ",
            "SQLSMALLINT *       0x000000000000a000 (16)",
            "SQLPOINTER          [Unknown attribute 1011]",
        ],
    )
}

fn fetch(thread: &str, stmt: &str) -> String {
    call(
        thread,
        "SQLFetch",
        0,
        "SQL_SUCCESS",
        &[&format!("HSTMT               {stmt}")],
        &[&format!("HSTMT               {stmt}")],
    )
}

fn get_data(thread: &str, stmt: &str, column: u16, text: &str) -> String {
    call(
        thread,
        "SQLGetData",
        0,
        "SQL_SUCCESS",
        &[
            &format!("HSTMT               {stmt}"),
            &format!("UWORD                       {column} "),
            "SWORD                       -8 <SQL_C_WCHAR>",
            "PTR                 0x000000000000b000 ",
            "SQLLEN                  2048",
            "SQLLEN *            0x000000000000c000",
        ],
        &[
            &format!("HSTMT               {stmt}"),
            &format!("UWORD                       {column} "),
            "SWORD                       -8 <SQL_C_WCHAR>",
            &format!("PTR                 0x000000000000b000 [       6] \"{text}\""),
            "SQLLEN                  2048",
            "SQLLEN *            0x000000000000c000 (10)",
        ],
    )
}

fn free_stmt(thread: &str, stmt: &str) -> String {
    call(
        thread,
        "SQLFreeHandle",
        0,
        "SQL_SUCCESS",
        &[
            "SQLSMALLINT                  3 <SQL_HANDLE_STMT>",
            &format!("SQLHANDLE           {stmt}"),
        ],
        &[
            "SQLSMALLINT                  3 <SQL_HANDLE_STMT>",
            &format!("SQLHANDLE           {stmt}"),
        ],
    )
}

fn disconnect(thread: &str, dbc: &str) -> String {
    call(
        thread,
        "SQLDisconnect",
        0,
        "SQL_SUCCESS",
        &[&format!("HDBC                {dbc}")],
        &[&format!("HDBC                {dbc}")],
    )
}

fn wide_call(thread: &str, function: &str, code: i32, name: &str, args: &[String]) -> String {
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    call(thread, function, code, name, &refs, &refs)
}

/// One wide name filter argument: a text pointer, a null pointer, or a
/// zero-length buffer.
fn wchar(value: Option<&str>) -> Vec<String> {
    match value {
        None => vec![
            "WCHAR *             0x0000000000000000 <null pointer>".to_owned(),
            "SWORD                        0 ".to_owned(),
        ],
        Some("") => vec![
            "WCHAR *             0x0000000000007000 <zero length>".to_owned(),
            "SWORD                        0 ".to_owned(),
        ],
        Some(text) => {
            let length = text.chars().count();
            vec![
                format!("WCHAR *             0x0000000000007000 [ {length:>7}] \"{text}\""),
                format!("SWORD                       {length} "),
            ]
        }
    }
}

fn catalog_call(thread: &str, function: &str, stmt: &str, names: &[Option<&str>]) -> String {
    let mut args = vec![format!("HSTMT               {stmt}")];
    for name in names {
        args.extend(wchar(*name));
    }
    wide_call(thread, function, 0, "SQL_SUCCESS", &args)
}

fn get_type_info(thread: &str, stmt: &str, data_type: i32) -> String {
    wide_call(
        thread,
        "SQLGetTypeInfo",
        0,
        "SQL_SUCCESS",
        &[
            format!("HSTMT               {stmt}"),
            format!("SWORD                       {data_type} <SQL_ALL_TYPES>"),
        ],
    )
}

fn get_diag_rec(
    thread: &str,
    dbc: &str,
    record: i32,
    code: i32,
    name: &str,
    state: Option<&str>,
) -> String {
    let enter = [
        "SQLSMALLINT                  2 <SQL_HANDLE_DBC>".to_owned(),
        format!("SQLHANDLE           {dbc}"),
        format!("SQLSMALLINT                  {record} "),
        "SQLWCHAR *          0x0000000000007100 ".to_owned(),
        "SQLINTEGER *        0x0000000000007200".to_owned(),
        "SQLWCHAR *          0x0000000000007300 ".to_owned(),
        "SQLSMALLINT               1024 ".to_owned(),
        "SQLSMALLINT *       0x0000000000007400".to_owned(),
    ];
    let mut exit = enter.clone();
    if let Some(state) = state {
        exit[3] = format!("SQLWCHAR *          0x0000000000007100 [       5] \"{state}\"");
        exit[4] = "SQLINTEGER *        0x0000000000007200 (0)".to_owned();
        exit[5] =
            "SQLWCHAR *          0x0000000000007300 [      66] \"diagnostic text\"".to_owned();
        exit[7] = "SQLSMALLINT *       0x0000000000007400 (66)".to_owned();
    }
    let enter_refs: Vec<&str> = enter.iter().map(String::as_str).collect();
    let exit_refs: Vec<&str> = exit.iter().map(String::as_str).collect();
    call(
        thread,
        "SQLGetDiagRecW",
        code,
        name,
        &enter_refs,
        &exit_refs,
    )
}

const CATALOG: &str = "68dc-3d10";
const CATALOG_SECOND: &str = "1d78-701c";

/// One catalog thread with the captured wide argument forms: a catalog
/// enumeration, a table-type list, per-table columns/keys, the type catalog,
/// and a diagnostic pair.
fn catalog_trace(thread: &str) -> String {
    let env = "0x00000000000000aa";
    let dbc = "0x00000000000000ab";
    let stmt = "0x00000000000000ac";

    let mut trace = String::new();
    trace.push_str(&alloc_env(thread, env));
    trace.push_str(&set_env(
        thread,
        env,
        200,
        "SQL_ATTR_ODBC_VERSION",
        3,
        "SQL_OV_ODBC3",
    ));
    trace.push_str(&alloc_dbc(thread, env, dbc));
    trace.push_str(&driver_connect(thread, dbc));
    trace.push_str(&alloc_stmt(thread, dbc, stmt));
    trace.push_str(&catalog_call(
        thread,
        "SQLTablesW",
        stmt,
        &[Some("%"), Some(""), Some(""), Some("")],
    ));
    trace.push_str(&catalog_call(
        thread,
        "SQLTablesW",
        stmt,
        &[None, None, None, Some("TABLE,VIEW")],
    ));
    trace.push_str(&catalog_call(
        thread,
        "SQLColumnsW",
        stmt,
        &[Some("flex_odbc_test"), Some("dbo"), Some("customers"), None],
    ));
    trace.push_str(&get_type_info(thread, stmt, 0));
    trace.push_str(&catalog_call(
        thread,
        "SQLPrimaryKeysW",
        stmt,
        &[Some("flex_odbc_test"), Some("dbo"), Some("customers")],
    ));
    trace.push_str(&catalog_call(
        thread,
        "SQLForeignKeysW",
        stmt,
        &[
            None,
            None,
            None,
            Some("flex_odbc_test"),
            Some("dbo"),
            Some("customers"),
        ],
    ));
    trace.push_str(&catalog_call(
        thread,
        "SQLForeignKeysW",
        stmt,
        &[
            Some("flex_odbc_test"),
            Some("dbo"),
            Some("customers"),
            None,
            None,
            None,
        ],
    ));
    trace.push_str(&get_diag_rec(
        thread,
        dbc,
        1,
        0,
        "SQL_SUCCESS",
        Some("HY096"),
    ));
    trace.push_str(&get_diag_rec(
        thread,
        dbc,
        2,
        100,
        "SQL_NO_DATA_FOUND",
        None,
    ));
    trace.push_str(&free_stmt(thread, stmt));
    trace.push_str(&disconnect(thread, dbc));
    trace
}

fn build_catalog() -> Fixture {
    let trace = Trace::parse(&catalog_trace(CATALOG));
    let threads = trace
        .select_sessions(&[CATALOG.to_owned()])
        .expect("sessions");
    let captured = fixture::captured_with(&trace, None, Some("direct-query"));
    fixture::build(&trace, &threads, captured).expect("fixture")
}

fn synthetic_trace() -> String {
    let env_a = "0x00000000000000aa";
    let dbc_a = "0x00000000000000ab";
    let stmt_a = "0x00000000000000ac";
    let env_b = "0x00000000000000ba";
    let dbc_b = "0x00000000000000bb";
    let stmt_b = "0x00000000000000bc";

    let mut trace = String::new();
    // Thread A allocates everything.
    trace.push_str(&alloc_env(ORDERS, env_a));
    trace.push_str(&set_env(
        ORDERS,
        env_a,
        200,
        "SQL_ATTR_ODBC_VERSION",
        3,
        "SQL_OV_ODBC3",
    ));
    trace.push_str(&set_env(
        ORDERS,
        env_a,
        201,
        "SQL_ATTR_CONNECTION_POOLING",
        2,
        "SQL_CP_ONE_PER_HENV",
    ));
    trace.push_str(&alloc_dbc(ORDERS, env_a, dbc_a));
    trace.push_str(&driver_connect(ORDERS, dbc_a));
    trace.push_str(&get_info(
        ORDERS,
        dbc_a,
        6,
        "SQL_DRIVER_NAME",
        "SQLSRV32.DLL",
    ));
    trace.push_str(&alloc_stmt(ORDERS, dbc_a, stmt_a));
    trace.push_str(&exec_direct(
        ORDERS,
        stmt_a,
        "select \"order_id\", \"customer_id\", \"revenue\", \"order_ts\", \"discount_rate\", \
         \"quantity\", \"paid\"\r\nfrom \"flex_odbc_test\".\"dbo\".\"orders\"",
    ));
    trace.push_str(&num_result_cols(ORDERS, stmt_a, 7));
    trace.push_str(&col_attribute_name(ORDERS, stmt_a));
    trace.push_str(&fetch(ORDERS, stmt_a));
    trace.push_str(&get_data(ORDERS, stmt_a, 2, "Alice"));
    trace.push_str(&call(
        ORDERS,
        "SQLMoreResults",
        100,
        "SQL_NO_DATA_FOUND",
        &[&format!("HSTMT               {stmt_a}")],
        &[&format!("HSTMT               {stmt_a}")],
    ));
    // A missing EXIT leaves this call enter-only.
    trace.push_str(&enter(
        ORDERS,
        "SQLGetData",
        &[
            &format!("HSTMT               {stmt_a}"),
            "UWORD                        3 ",
            "SWORD                       -8 <SQL_C_WCHAR>",
            "PTR                 0x000000000000b000 ",
            "SQLLEN                  2048",
            "SQLLEN *            0x000000000000c000",
        ],
    ));
    // A missing ENTER leaves this call exit-only.
    trace.push_str(&exit(
        ORDERS,
        "SQLFetch",
        0,
        "SQL_SUCCESS",
        &[&format!("HSTMT               {stmt_a}")],
    ));

    // Thread B lost its DBC allocation; the connect call must infer it.
    trace.push_str(&alloc_env(CUSTOMERS, env_b));
    trace.push_str(&set_env(
        CUSTOMERS,
        env_b,
        200,
        "SQL_ATTR_ODBC_VERSION",
        3,
        "SQL_OV_ODBC3",
    ));
    trace.push_str(&driver_connect(CUSTOMERS, dbc_b));
    trace.push_str(&get_info(
        CUSTOMERS,
        dbc_b,
        6,
        "SQL_DRIVER_NAME",
        "SQLSRV32.DLL",
    ));
    trace.push_str(&alloc_stmt(CUSTOMERS, dbc_b, stmt_b));
    trace.push_str(&exec_direct(
        CUSTOMERS,
        stmt_b,
        "select \"customer_id\", \"name\", \"country\", \"created_at\", \"credit_limit\", \
         \"active\", \"rating\"\r\nfrom \"flex_odbc_test\".\"dbo\".\"customers\"",
    ));
    trace.push_str(&fetch(CUSTOMERS, stmt_b));
    trace.push_str(&get_data(CUSTOMERS, stmt_b, 2, "Alice"));
    trace.push_str(&free_stmt(CUSTOMERS, stmt_b));
    trace.push_str(&disconnect(CUSTOMERS, dbc_b));

    // Thread A teardown, interleaved after the other session.
    trace.push_str(&free_stmt(ORDERS, stmt_a));
    trace.push_str(&disconnect(ORDERS, dbc_a));

    // A wrapped fragment that must not become an argument.
    trace.push('\n');
    trace.push_str("              0x00000000000000aa\n");
    trace
}

fn build() -> Fixture {
    let trace = Trace::parse(&synthetic_trace());
    let threads = trace.select_sessions(&[]).expect("sessions");
    assert_eq!(threads, vec![ORDERS.to_owned(), CUSTOMERS.to_owned()]);
    let captured = fixture::captured_with(&trace, None, None);
    fixture::build(&trace, &threads, captured).expect("fixture")
}

#[test]
fn sessions_are_named_from_the_executed_table() {
    let fixture = build();
    let names: Vec<&str> = fixture
        .sessions
        .iter()
        .map(|session| session.name.as_str())
        .collect();
    assert_eq!(names, vec!["orders", "customers"]);
}

#[test]
fn sql_is_preserved_and_mapped_to_the_sample_catalog() {
    let fixture = build();
    let orders = &fixture.sessions[0];
    let exec = orders
        .steps
        .iter()
        .find(|step| step.call == "SQLExecDirectW")
        .expect("exec");
    let sql = exec.args.sql.as_deref().expect("original sql");
    assert!(sql.contains("\"dbo\".\"orders\""), "{sql}");
    assert!(!sql.contains('\0'), "the NTS marker is stripped");
    assert_eq!(exec.args.sample_sql.as_deref(), Some(ORDERS_SAMPLE_SQL));

    let customers = &fixture.sessions[1];
    let exec = customers
        .steps
        .iter()
        .find(|step| step.call == "SQLExecDirectW")
        .expect("exec");
    assert_eq!(exec.args.sample_sql.as_deref(), Some(CUSTOMERS_SAMPLE_SQL));
}

#[test]
fn connection_strings_are_redacted() {
    let fixture = build();
    for session in &fixture.sessions {
        let connect = session
            .steps
            .iter()
            .find(|step| step.call == "SQLDriverConnectW")
            .expect("connect");
        assert_eq!(connect.args.connection_string.as_deref(), Some("******"));
        assert!(connect.args.connection_string_redacted);
    }
}

#[test]
fn missing_dbc_allocation_is_synthesized_and_handles_are_symbolic() {
    let fixture = build();
    let customers = &fixture.sessions[1];
    let synthesized = customers
        .steps
        .iter()
        .find(|step| step.synthesized)
        .expect("synthesized allocation");
    assert_eq!(synthesized.call, "SQLAllocHandle");
    assert_eq!(synthesized.args.handle_type, Some(2));
    assert_eq!(synthesized.args.handle.as_deref(), Some("dbc"));
    assert_eq!(synthesized.args.input_handle.as_deref(), Some("env"));

    let connect = customers
        .steps
        .iter()
        .find(|step| step.call == "SQLDriverConnectW")
        .expect("connect");
    assert_eq!(connect.args.handle.as_deref(), Some("dbc"));

    for session in &fixture.sessions {
        for step in &session.steps {
            if let Some(handle) = &step.args.handle {
                assert!(!handle.starts_with("0x"), "raw handle in {}", step.id);
            }
        }
    }
}

#[test]
fn missing_enter_and_exit_calls_survive_with_the_available_expectation() {
    let fixture = build();
    let orders = &fixture.sessions[0];
    let enter_only = orders
        .steps
        .iter()
        .find(|step| step.call == "SQLGetData" && step.expect.return_code.is_none())
        .expect("enter-only SQLGetData");
    assert_eq!(enter_only.expect.return_name, None);

    let exit_only = orders
        .steps
        .iter()
        .rev()
        .find(|step| step.call == "SQLFetch" && step.expect.return_code == Some(0))
        .expect("exit-only SQLFetch");
    assert_eq!(exit_only.expect.return_name.as_deref(), Some("SQL_SUCCESS"));
}

#[test]
fn dispatched_functions_are_not_documented_as_missing() {
    let fixture = build();
    // The extractor shares its capability source with replay dispatch, so a
    // function with a `direct` marker is never recorded as missing.
    for function in ["SQLGetInfoW", "SQLMoreResults", "SQLGetFunctions"] {
        assert!(
            !fixture
                .known_missing_functions
                .contains(&function.to_owned()),
            "{function} is dispatched but recorded as missing"
        );
    }
    assert!(fixture.known_missing_functions.is_empty());
}

#[test]
fn dm_only_steps_are_marked() {
    let fixture = build();
    let pooling = fixture.sessions[0]
        .steps
        .iter()
        .find(|step| step.args.attribute == Some(201))
        .expect("connection pooling");
    assert!(pooling.dm_only);
}

#[test]
fn explicit_thread_selection_is_honored() {
    let trace = Trace::parse(&synthetic_trace());
    let threads = trace
        .select_sessions(&[CUSTOMERS.to_owned()])
        .expect("thread");
    assert_eq!(threads, vec![CUSTOMERS.to_owned()]);
}

#[test]
fn catalog_filters_are_extracted_from_the_wide_arguments() {
    let fixture = build_catalog();
    assert_eq!(fixture.sessions.len(), 1);
    assert_eq!(fixture.sessions[0].name, CATALOG);
    let steps = &fixture.sessions[0].steps;

    // SQL_ALL_CATALOGS: "%" with empty schema, table, and table type.
    let tables: Vec<_> = steps
        .iter()
        .filter(|step| step.call == "SQLTablesW")
        .collect();
    assert_eq!(tables.len(), 2, "two distinct table shapes");
    assert_eq!(tables[0].args.catalog_name.as_deref(), Some("%"));
    assert_eq!(tables[0].args.schema_name.as_deref(), Some(""));
    assert_eq!(tables[0].args.table_name.as_deref(), Some(""));
    assert_eq!(tables[0].args.table_type.as_deref(), Some(""));
    assert_eq!(tables[1].args.catalog_name, None, "null pointer filter");
    assert_eq!(tables[1].args.table_type.as_deref(), Some("TABLE,VIEW"));

    let columns = steps
        .iter()
        .find(|step| step.call == "SQLColumnsW")
        .expect("SQLColumnsW");
    assert_eq!(columns.args.catalog_name.as_deref(), Some("flex_odbc_test"));
    assert_eq!(columns.args.schema_name.as_deref(), Some("dbo"));
    assert_eq!(columns.args.table_name.as_deref(), Some("customers"));
    assert_eq!(columns.args.column_name, None, "null pattern pointer");

    let primary = steps
        .iter()
        .find(|step| step.call == "SQLPrimaryKeysW")
        .expect("SQLPrimaryKeysW");
    assert_eq!(primary.args.catalog_name.as_deref(), Some("flex_odbc_test"));
    assert_eq!(primary.args.schema_name.as_deref(), Some("dbo"));
    assert_eq!(primary.args.table_name.as_deref(), Some("customers"));

    let foreign: Vec<_> = steps
        .iter()
        .filter(|step| step.call == "SQLForeignKeysW")
        .collect();
    assert_eq!(foreign.len(), 2, "two distinct foreign-key shapes");
    assert_eq!(foreign[0].args.pk_catalog_name, None);
    assert_eq!(foreign[0].args.pk_schema_name, None);
    assert_eq!(foreign[0].args.pk_table_name, None);
    assert_eq!(
        foreign[0].args.fk_catalog_name.as_deref(),
        Some("flex_odbc_test")
    );
    assert_eq!(foreign[0].args.fk_schema_name.as_deref(), Some("dbo"));
    assert_eq!(foreign[0].args.fk_table_name.as_deref(), Some("customers"));
    assert_eq!(foreign[1].args.pk_table_name.as_deref(), Some("customers"));
    assert_eq!(foreign[1].args.fk_catalog_name, None);
    assert_eq!(foreign[1].args.fk_schema_name, None);
    assert_eq!(foreign[1].args.fk_table_name, None);
}

#[test]
fn sql_get_type_info_extracts_the_data_type() {
    let fixture = build_catalog();
    let step = fixture.sessions[0]
        .steps
        .iter()
        .find(|step| step.call == "SQLGetTypeInfo")
        .expect("SQLGetTypeInfo");
    assert_eq!(step.args.data_type, Some(0), "SQL_ALL_TYPES");
    assert_eq!(step.args.data_type_name.as_deref(), Some("SQL_ALL_TYPES"));
}

#[test]
fn sql_get_diag_rec_extracts_the_handle_record_and_sqlstate() {
    let fixture = build_catalog();
    let diagnostics: Vec<_> = fixture.sessions[0]
        .steps
        .iter()
        .filter(|step| step.call == "SQLGetDiagRecW")
        .collect();
    assert_eq!(diagnostics.len(), 2, "two captured records");

    let first = diagnostics[0];
    assert_eq!(first.args.handle_type, Some(2), "SQL_HANDLE_DBC");
    assert_eq!(first.args.handle.as_deref(), Some("dbc"));
    assert_eq!(first.args.record_number, Some(1));
    assert_eq!(first.expect.return_code, Some(0));
    assert_eq!(first.expect.sql_state.as_deref(), Some("HY096"));

    let second = diagnostics[1];
    assert_eq!(second.args.handle_type, Some(2));
    assert_eq!(second.args.handle.as_deref(), Some("dbc"));
    assert_eq!(second.args.record_number, Some(2));
    assert_eq!(second.expect.return_code, Some(100), "SQL_NO_DATA");
    assert_eq!(second.expect.sql_state, None);
}

#[test]
fn catalog_functions_are_dispatched_not_missing() {
    let fixture = build_catalog();
    for function in [
        "SQLTablesW",
        "SQLColumnsW",
        "SQLPrimaryKeysW",
        "SQLForeignKeysW",
        "SQLGetTypeInfo",
        "SQLGetDiagRecW",
    ] {
        assert!(
            !fixture
                .known_missing_functions
                .contains(&function.to_owned()),
            "{function} is dispatched but recorded as missing"
        );
    }
}

#[test]
fn extract_accepts_explicit_session_thread_ids() {
    let directory = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let log = directory.join("catalog-session-threads.log");
    let out = directory.join("catalog-session-threads.json");
    let mut text = catalog_trace(CATALOG);
    text.push_str(&catalog_trace(CATALOG_SECOND));
    std::fs::write(&log, text).expect("write synthetic trace");

    let result = client_simulator::cli::run(
        vec![
            "extract".to_owned(),
            "--trace".to_owned(),
            log.display().to_string(),
            "--sessions".to_owned(),
            format!("{CATALOG},{CATALOG_SECOND}"),
            "--out".to_owned(),
            out.display().to_string(),
        ]
        .into_iter(),
    );
    assert!(result.is_ok(), "{result:?}");

    let fixture = Fixture::load(&out).expect("extracted fixture");
    let threads: std::collections::BTreeSet<&str> = fixture
        .sessions
        .iter()
        .map(|session| session.thread.as_str())
        .collect();
    let expected: std::collections::BTreeSet<&str> =
        [CATALOG, CATALOG_SECOND].into_iter().collect();
    assert_eq!(threads, expected, "explicit thread ids were not selected");

    drop(std::fs::remove_file(&log));
    drop(std::fs::remove_file(&out));
}
