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
