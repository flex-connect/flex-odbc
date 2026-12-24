// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used)]
#![allow(clippy::panic)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::undocumented_unsafe_blocks)]

//! SDK conformance: parameter arrays and multi-row execute (ADR 0029).
//!
//! The host owns the six `SQL_ATTR_PARAM*` attributes, the operation array,
//! per-set conversion and addressing, the status array, the processed count,
//! per-row diagnostics, output-parameter write-back, and data-at-execution.
//! The mock executes each proceeded set and returns dense `parameter_rows`
//! plus a batch queue for the per-set results and row counts.

use std::io::{BufRead, BufReader};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use flex_odbc_proto::grpc::sidecar_client::SidecarClient;
use flex_odbc_proto::tonic::transport::{Certificate, Channel, ClientTlsConfig, Endpoint};
use flex_odbc_proto::{
    AllocConnectRequest, AllocEnvRequest, Cell, ConnectRequest, ExecDirectRequest, HelloRequest,
    Parameter, Request, Response, Value, request, response, value,
};
use flex_odbc_test_harness::grpc_conformance::Pki;
use flex_odbc_test_harness::*;

const SQL_C_CHAR: SQLSMALLINT = 1;
const SQL_C_SLONG: SQLSMALLINT = -16;
const SQL_TYPE_VARCHAR: SQLSMALLINT = 12;
const SQL_TYPE_DATE: SQLSMALLINT = 91;
const SQL_INTEGER: SQLSMALLINT = 4;
const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const SQL_DIAG_COLUMN_NUMBER: SQLSMALLINT = -1247;
const SQL_DIAG_ROW_NUMBER: SQLSMALLINT = -1248;
const SQL_NO_ROW_NUMBER: SQLLEN = -1;
const SQL_NO_COLUMN_NUMBER: SQLINTEGER = -1;

/// The mock's parameterized lookup shape.
const LOOKUP: &[u8] = b"select name from customers where customer_id = ?\0";
/// The mock's name lookup shape (used for the per-set tokens).
const NAME_LOOKUP: &[u8] = b"select name from customers where name = ?\0";
/// The mock's searched DML shape.
const UPDATE_BY_ID: &[u8] = b"update customers set name = name where customer_id = ?\0";
/// The modeled echo-procedure setup DDL.
const CREATE_ECHO_PROCEDURE: &[u8] = b"create procedure dbo.usp_parameter_echo @in int, @out int output as begin set nocount on; set @out = @in + 1; end\0";
const CALL_ECHO_PROCEDURE: &[u8] = b"{call usp_parameter_echo(?, ?)}\0";
const CALL_ECHO_PROCEDURE_NULL: &[u8] = b"{call usp_parameter_echo(?, ?)} OUTPUT_NULL\0";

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

fn statement_with_env() -> (SQLHENV, SQLHDBC, SQLHSTMT) {
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc statement");
    (env, dbc, stmt)
}

fn free_statement(env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

fn set_attribute(stmt: SQLHSTMT, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the statement handle is live and integer attributes are passed by
    // value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value as SQLPOINTER, 0) }
}

fn set_pointer(stmt: SQLHSTMT, attribute: SQLINTEGER, pointer: SQLPOINTER) -> SQLRETURN {
    // SAFETY: the statement handle is live and pointer attributes pass the
    // address by value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, pointer, 0) }
}

fn exec_query(stmt: SQLHSTMT, query: &[u8]) -> SQLRETURN {
    let mut text = query.to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), NTS)
}

fn describe_param_request_count(config: &SidecarConfig) -> usize {
    config
        .reported()
        .lines()
        .filter(|line| *line == "request describe_param")
        .count()
}

fn first_text(stmt: SQLHSTMT) -> String {
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "get_data: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    text.expect("text data")
}

/// `SQLGetDiagField` for an integer field; `BufferLength` is ignored.
fn diag_integer<T>(stmt: SQLHSTMT, rec: SQLSMALLINT, identifier: SQLSMALLINT) -> (SQLRETURN, T)
where
    T: Default,
{
    let mut value = T::default();
    let mut length: SQLSMALLINT = 0;
    // SAFETY: the handle is live and the output cell matches the field's type.
    let return_code = unsafe {
        SQLGetDiagField(
            SQL_HANDLE_STMT,
            stmt,
            rec,
            identifier,
            (&mut value as *mut T).cast(),
            0,
            &mut length,
        )
    };
    (return_code, value)
}

fn diag_rec(stmt: SQLHSTMT, rec: SQLSMALLINT) -> (SQLRETURN, String, SQLINTEGER, String) {
    let mut state = [0u8; 6];
    let mut native: SQLINTEGER = 0;
    let mut message = [0u8; 256];
    let mut length: SQLSMALLINT = 0;
    // SAFETY: each buffer is sized for its output and the handle is live.
    let return_code = unsafe {
        SQLGetDiagRec(
            SQL_HANDLE_STMT,
            stmt,
            rec,
            state.as_mut_ptr(),
            &mut native,
            message.as_mut_ptr(),
            message.len() as SQLSMALLINT,
            &mut length,
        )
    };
    let state = String::from_utf8_lossy(&state[..5]).into_owned();
    let message = String::from_utf8_lossy(&message[..length.max(0) as usize]).into_owned();
    (return_code, state, native, message)
}

fn diag_count(stmt: SQLHSTMT) -> i32 {
    get_diag_field(SQL_HANDLE_STMT, stmt).1
}

fn bind_int_array(stmt: SQLHSTMT, values: &mut [i32], indicators: &mut [SQLLEN]) -> SQLRETURN {
    bind_parameter(
        stmt,
        1,
        SQL_PARAM_INPUT,
        SQL_C_SLONG,
        SQL_INTEGER,
        10,
        0,
        values.as_mut_ptr().cast(),
        std::mem::size_of::<i32>() as SQLLEN,
        indicators.as_mut_ptr(),
    )
}

fn bind_text_array(
    stmt: SQLHSTMT,
    values: &mut [u8],
    buffer_length: SQLLEN,
    indicators: &mut [SQLLEN],
) -> SQLRETURN {
    bind_parameter(
        stmt,
        1,
        SQL_PARAM_INPUT,
        SQL_C_CHAR,
        SQL_TYPE_VARCHAR,
        buffer_length as SQLULEN,
        0,
        values.as_mut_ptr().cast(),
        buffer_length,
        indicators.as_mut_ptr(),
    )
}

/// A column-wise `SQL_C_CHAR` buffer with one NUL-terminated element per set.
fn text_array(elements: &[&str], buffer_length: usize) -> (Vec<u8>, Vec<SQLLEN>) {
    let mut buffer = vec![0u8; elements.len() * buffer_length];
    let mut indicators = Vec::with_capacity(elements.len());
    for (index, element) in elements.iter().enumerate() {
        let start = index * buffer_length;
        buffer[start..start + element.len()].copy_from_slice(element.as_bytes());
        indicators.push(element.len() as SQLLEN);
    }
    (buffer, indicators)
}

fn set_processed(stmt: SQLHSTMT, processed: &mut SQLULEN) -> SQLRETURN {
    set_pointer(
        stmt,
        SQL_ATTR_PARAMS_PROCESSED_PTR,
        (processed as *mut SQLULEN).cast(),
    )
}

fn set_status(stmt: SQLHSTMT, statuses: &mut [SQLUSMALLINT]) -> SQLRETURN {
    set_pointer(
        stmt,
        SQL_ATTR_PARAM_STATUS_PTR,
        statuses.as_mut_ptr().cast(),
    )
}

fn set_operation(stmt: SQLHSTMT, operations: &mut [SQLUSMALLINT]) -> SQLRETURN {
    set_pointer(
        stmt,
        SQL_ATTR_PARAM_OPERATION_PTR,
        operations.as_mut_ptr().cast(),
    )
}

fn set_offset(stmt: SQLHSTMT, offset: &mut SQLLEN) -> SQLRETURN {
    set_pointer(
        stmt,
        SQL_ATTR_PARAM_BIND_OFFSET_PTR,
        (offset as *mut SQLLEN).cast(),
    )
}

/// A direct-wire mock with TLS material and a report file.
struct MockWire {
    child: Child,
    addr: SocketAddr,
    report: PathBuf,
    _dir: tempfile::TempDir,
}

impl MockWire {
    fn start(pki: &Pki, withhold_parameter_arrays: bool) -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let cert = dir.path().join("server.pem");
        let key = dir.path().join("server-key.pem");
        let token = dir.path().join("token");
        let report = dir.path().join("report.txt");
        std::fs::write(&cert, &pki.server_cert).expect("write certificate");
        std::fs::write(&key, &pki.server_key).expect("write key");
        std::fs::write(&token, "fixture-token\n").expect("write token");

        let mut command = Command::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"));
        command
            .args([
                "--tls-cert",
                cert.to_str().expect("cert path"),
                "--tls-key",
                key.to_str().expect("key path"),
                "--bind",
                "127.0.0.1:0",
                "--token-file",
                token.to_str().expect("token path"),
                "--exit-on-free-env",
            ])
            .env("MOCK_SIDECAR_REPORT", &report)
            .env_remove("MOCK_SIDECAR_MODE")
            .env_remove("MOCK_SIDECAR_SQLSTATE")
            .env_remove("MOCK_SIDECAR_MESSAGE")
            .env_remove("MOCK_SIDECAR_PARAMETER_ARRAY_MALFORMED_REPLY")
            .env_remove("MOCK_SIDECAR_PARAMETER_ARRAY_REPLY_LIMIT")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        if withhold_parameter_arrays {
            command.env("MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS", "1");
        } else {
            command.env_remove("MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS");
        }
        let mut child = command.spawn().expect("spawn the gRPC mock");
        let stderr = child.stderr.take().expect("piped stderr");
        let lines = Arc::new(Mutex::new(Vec::new()));
        let thread_lines = Arc::clone(&lines);
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                let listening = line.contains("grpc listening on ");
                thread_lines
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(line.clone());
                if listening {
                    drop(sender.send(line));
                }
            }
        });
        let line = receiver
            .recv_timeout(Duration::from_secs(10))
            .expect("the mock printed no listening line");
        let addr = line
            .split_once("grpc listening on ")
            .and_then(|(_, addr)| addr.trim().parse().ok())
            .expect("the listening line names an address");
        Self {
            child,
            addr,
            report,
            _dir: dir,
        }
    }

    fn reported(&self) -> String {
        std::fs::read_to_string(&self.report).unwrap_or_default()
    }
}

impl Drop for MockWire {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

fn wire_envelope(request_id: u64, body: request::Body) -> Request {
    Request {
        protocol_version: 1,
        request_id,
        body: Some(body),
    }
}

async fn wire_open_client(pki: &Pki, port: u16) -> SidecarClient<Channel> {
    let endpoint =
        Endpoint::from_shared(format!("https://127.0.0.1:{port}")).expect("gRPC endpoint");
    let endpoint = endpoint
        .tls_config(
            ClientTlsConfig::new()
                .ca_certificate(Certificate::from_pem(pki.server_cert.clone()))
                .domain_name("localhost"),
        )
        .expect("client TLS");
    SidecarClient::new(endpoint.connect().await.expect("connect the test channel"))
}

async fn wire_call(client: &mut SidecarClient<Channel>, token: &str, request: Request) -> Response {
    let mut tonic_request = flex_odbc_proto::tonic::Request::new(request);
    tonic_request.metadata_mut().insert(
        "authorization",
        format!("Bearer {token}")
            .parse()
            .expect("authorization metadata"),
    );
    tokio::time::timeout(Duration::from_secs(10), client.call(tonic_request))
        .await
        .expect("the sidecar call completes")
        .expect("the sidecar call succeeds")
        .into_inner()
}

fn wire_operation(response: Response) -> flex_odbc_proto::OperationResponse {
    match response.body {
        Some(response::Body::Operation(operation)) => operation,
        other => panic!("expected an operation reply, got {other:?}"),
    }
}

fn wire_integer(value: i64) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Integer(value)),
        }),
    }
}

fn wire_text(text: &str) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Text(text.to_owned())),
        }),
    }
}

async fn wire_exec_direct(
    client: &mut SidecarClient<Channel>,
    token: &str,
    request_id: u64,
    connection_id: u64,
    query: &str,
    parameters: Vec<Parameter>,
) -> flex_odbc_proto::OperationResponse {
    let request = wire_envelope(
        request_id,
        request::Body::ExecDirect(ExecDirectRequest {
            connection_id,
            statement_id: 1,
            query: query.to_owned(),
            max_rows: 0,
            parameters,
            static_cursor: false,
            row_limit: 0,
            max_bytes: 0,
        }),
    );
    wire_operation(wire_call(client, token, request).await)
}

async fn wire_connect(
    client: &mut SidecarClient<Channel>,
    token: &str,
    hello_supports_parameter_arrays: bool,
) -> u64 {
    let hello_reply = wire_call(
        client,
        token,
        wire_envelope(
            1,
            request::Body::Hello(HelloRequest {
                supports_parameter_arrays: hello_supports_parameter_arrays,
                ..Default::default()
            }),
        ),
    )
    .await;
    assert!(matches!(hello_reply.body, Some(response::Body::Hello(_))));
    let allocated = wire_operation(
        wire_call(
            client,
            token,
            wire_envelope(2, request::Body::AllocEnv(AllocEnvRequest {})),
        )
        .await,
    );
    assert!(allocated.success);
    let allocated = wire_operation(
        wire_call(
            client,
            token,
            wire_envelope(3, request::Body::AllocConnect(AllocConnectRequest {})),
        )
        .await,
    );
    assert!(allocated.success);
    let connection_id = allocated.connection_id;
    let connected = wire_operation(
        wire_call(
            client,
            token,
            wire_envelope(
                4,
                request::Body::Connect(ConnectRequest {
                    connection_string: "DSN=mock".to_owned(),
                    connection_id,
                    auth: None,
                }),
            ),
        )
        .await,
    );
    assert!(connected.success, "connect: {:?}", connected.sql_state);
    connection_id
}

#[test]
fn parameter_array_executes_with_the_capability() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values: [i32; 3] = [1, 2, 3];
    let mut indicators: [SQLLEN; 3] = [4, 4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);

    assert_eq!(
        exec_query(stmt, LOOKUP),
        SQL_SUCCESS,
        "array execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let report = config.reported();
    assert!(
        report.contains("parameter_array sets=3 value=0 values=1"),
        "the request carries values, not value: {report}"
    );
    assert_eq!(first_text(stmt), "Alice");
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(first_text(stmt), "Bob");
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(first_text(stmt), "Carol");
    assert_eq!(more_results(stmt), SQL_NO_DATA);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_without_the_capability_is_hyc00_at_execute() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_env("MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS", "1");
    let (env, dbc, stmt) = statement_with_env();
    let (return_code, apd) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(
        set_desc_field_numeric(apd, 0, SQL_DESC_ARRAY_SIZE as SQLSMALLINT, 2, 0),
        SQL_SUCCESS
    );
    let mut values: [i32; 2] = [1, 2];
    let mut indicators: [SQLLEN; 2] = [4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );

    let before = config.reported();
    assert_eq!(exec_query(stmt, LOOKUP), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HYC00",
        "array execute without the capability",
    );
    assert_eq!(
        config.reported(),
        before,
        "no request for the refused execute"
    );

    let mut query = LOOKUP.to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let before = config.reported();
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HYC00",
        "array execute without the capability",
    );
    assert_eq!(
        config.reported(),
        before,
        "no request for the refused execute"
    );
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_with_no_bound_parameter_is_ignored() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 10), SQL_SUCCESS);
    let mut query = b"select name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let report = config.reported();
    assert!(!report.contains("parameter_array"), "report: {report}");
    assert!(!report.contains("values="), "report: {report}");
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_operation_ignore_skips_the_set() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values: [i32; 3] = [1, 2, 3];
    let mut indicators: [SQLLEN; 3] = [4, 4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    let mut operations: [SQLUSMALLINT; 3] =
        [SQL_PARAM_PROCEED, SQL_PARAM_IGNORE, SQL_PARAM_PROCEED];
    assert_eq!(set_operation(stmt, &mut operations), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 3] = [99; 3];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    assert_eq!(
        exec_query(stmt, LOOKUP),
        SQL_SUCCESS,
        "array execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let report = config.reported();
    assert!(
        report.contains("parameter_array sets=2 value=0 values=1"),
        "only sets 1 and 3 are sent: {report}"
    );
    assert_eq!(
        statuses,
        [SQL_PARAM_SUCCESS, SQL_PARAM_UNUSED, SQL_PARAM_SUCCESS]
    );
    assert_eq!(processed, 2);
    assert_eq!(first_text(stmt), "Alice");
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(first_text(stmt), "Carol");
    assert_eq!(more_results(stmt), SQL_NO_DATA);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_operation_row_status_ignore_values_skip_the_set() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values: [i32; 4] = [1, 2, 3, 4];
    let mut indicators: [SQLLEN; 4] = [4, 4, 4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 4), SQL_SUCCESS);
    let mut operations: [SQLUSMALLINT; 4] = [
        SQL_ROW_DELETED,
        SQL_ROW_UPDATED,
        SQL_ROW_ERROR,
        SQL_PARAM_PROCEED,
    ];
    assert_eq!(set_operation(stmt, &mut operations), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 4] = [99; 4];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    assert_eq!(
        exec_query(stmt, LOOKUP),
        SQL_SUCCESS,
        "array execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let report = config.reported();
    assert!(
        report.contains("parameter_array sets=1 value=0 values=1"),
        "only set 4 is sent: {report}"
    );
    assert_eq!(
        statuses,
        [
            SQL_PARAM_UNUSED,
            SQL_PARAM_UNUSED,
            SQL_PARAM_UNUSED,
            SQL_PARAM_SUCCESS
        ]
    );
    assert_eq!(processed, 1);
    assert_eq!(first_text(stmt), "Dan");
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_operation_row_status_proceed_values_execute_the_set() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values: [i32; 3] = [1, 2, 3];
    let mut indicators: [SQLLEN; 3] = [4, 4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    let mut operations: [SQLUSMALLINT; 3] =
        [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS_WITH_INFO, SQL_ROW_ADDED];
    assert_eq!(set_operation(stmt, &mut operations), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 3] = [99; 3];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    assert_eq!(
        exec_query(stmt, LOOKUP),
        SQL_SUCCESS,
        "array execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let report = config.reported();
    assert!(
        report.contains("parameter_array sets=3 value=0 values=1"),
        "all three sets are sent: {report}"
    );
    assert_eq!(statuses, [SQL_PARAM_SUCCESS; 3]);
    assert_eq!(processed, 3);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_operation_norow_and_unrecognized_values_proceed() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values: [i32; 2] = [1, 2];
    let mut indicators: [SQLLEN; 2] = [4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
    let mut operations: [SQLUSMALLINT; 2] = [SQL_ROW_NOROW, 99];
    assert_eq!(set_operation(stmt, &mut operations), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 2] = [99; 2];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    assert_eq!(
        exec_query(stmt, LOOKUP),
        SQL_SUCCESS,
        "array execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let report = config.reported();
    assert!(
        report.contains("parameter_array sets=2 value=0 values=1"),
        "both sets proceed: {report}"
    );
    assert_eq!(statuses, [SQL_PARAM_SUCCESS; 2]);
    assert_eq!(processed, 2);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_all_sets_ignored_sends_no_request() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values: [i32; 3] = [1, 2, 3];
    let mut indicators: [SQLLEN; 3] = [4, 4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    let mut operations: [SQLUSMALLINT; 3] = [SQL_PARAM_IGNORE; 3];
    assert_eq!(set_operation(stmt, &mut operations), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 3] = [99; 3];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    let before = config.reported();
    assert_eq!(
        exec_query(stmt, LOOKUP),
        SQL_SUCCESS,
        "all ignored: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        config.reported(),
        before,
        "no request when every set is ignored"
    );
    assert_eq!(statuses, [SQL_PARAM_UNUSED; 3]);
    assert_eq!(processed, 0);
    free_statement(env, dbc, stmt);
}

#[test]
fn describe_param_reasks_after_an_all_ignored_direct_execute() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();

    let mut two_markers = b"select * from customers where name = ? and id = ?\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(two_markers.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let initial = describe_param(stmt, 2);
    assert_eq!(
        initial.0,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(initial.1, SQL_TYPE_VARCHAR);
    assert_eq!(initial.2, 20);
    assert_eq!(initial.3, 0);
    assert_eq!(initial.4, SQL_NULLABLE);
    assert_eq!(describe_param_request_count(&config), 1);

    let mut values: [i32; 3] = [1, 2, 3];
    let mut indicators: [SQLLEN; 3] = [4, 4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    let mut operations: [SQLUSMALLINT; 3] = [SQL_PARAM_IGNORE; 3];
    assert_eq!(set_operation(stmt, &mut operations), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 3] = [99; 3];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    let before_direct = config.reported();
    assert_eq!(
        exec_query(stmt, LOOKUP),
        SQL_SUCCESS,
        "all-ignored direct execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        config.reported(),
        before_direct,
        "all-ignored direct execute sends no request"
    );
    assert_eq!(statuses, [SQL_PARAM_UNUSED; 3]);
    assert_eq!(processed, 0);

    // The mock still holds the prepared query because the all-ignored direct
    // execute sent nothing, so the refreshed request returns the same metadata.
    let refreshed = describe_param(stmt, 2);
    assert_eq!(refreshed, initial);
    assert_eq!(
        describe_param_request_count(&config),
        2,
        "the all-ignored direct execute invalidates the cache"
    );
    assert_eq!(describe_param(stmt, 2), refreshed);
    assert_eq!(
        describe_param_request_count(&config),
        2,
        "the refreshed record is cached"
    );

    // The prepared all-ignored SQLExecute keeps the prepared query and cache.
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc second statement");
    let mut one_marker = LOOKUP.to_vec();
    assert_eq!(
        prepare(stmt, Some(one_marker.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare second statement: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let prepared = describe_param(stmt, 1);
    assert_eq!(
        prepared.0,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(prepared.1, SQL_TYPE_VARCHAR);
    assert_eq!(prepared.2, 10);
    assert_eq!(prepared.3, 0);
    assert_eq!(prepared.4, SQL_NULLABLE);
    let after_prepared_describe = describe_param_request_count(&config);
    assert_eq!(after_prepared_describe, 3);

    let mut values: [i32; 3] = [1, 2, 3];
    let mut indicators: [SQLLEN; 3] = [4, 4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    let mut operations: [SQLUSMALLINT; 3] = [SQL_PARAM_IGNORE; 3];
    assert_eq!(set_operation(stmt, &mut operations), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 3] = [99; 3];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    let before_prepared = config.reported();
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "all-ignored prepared execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        config.reported(),
        before_prepared,
        "all-ignored prepared execute sends no request"
    );
    assert_eq!(statuses, [SQL_PARAM_UNUSED; 3]);
    assert_eq!(processed, 0);
    assert_eq!(
        describe_param(stmt, 1),
        prepared,
        "prepared execute keeps the cached metadata"
    );
    assert_eq!(
        describe_param_request_count(&config),
        after_prepared_describe,
        "prepared execute does not invalidate the cache"
    );

    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_status_array_reports_success_and_processed_count() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values: [i32; 3] = [1, 2, 3];
    let mut indicators: [SQLLEN; 3] = [4, 4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 3] = [99; 3];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    assert_eq!(
        exec_query(stmt, LOOKUP),
        SQL_SUCCESS,
        "array execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(statuses, [SQL_PARAM_SUCCESS; 3]);
    assert_eq!(processed, 3);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_status_array_reports_success_with_info() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let (mut values, mut indicators) = text_array(&["Alice", "WARN"], 8);
    assert_eq!(
        bind_text_array(stmt, &mut values, 8, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 2] = [99; 2];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    let return_code = exec_query(stmt, NAME_LOOKUP);
    assert_eq!(
        return_code,
        SQL_SUCCESS_WITH_INFO,
        "warn array: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "warn array");
    assert_eq!(statuses, [SQL_PARAM_SUCCESS, SQL_PARAM_SUCCESS_WITH_INFO]);
    assert_eq!(processed, 2);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_status_array_reports_error_and_unused() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let (mut values, mut indicators) = text_array(&["Alice", "FAIL", "Carol", "Dan"], 8);
    assert_eq!(
        bind_text_array(stmt, &mut values, 8, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 4), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 4] = [99; 4];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    assert_eq!(exec_query(stmt, NAME_LOOKUP), SQL_ERROR);
    assert_eq!(
        statuses,
        [
            SQL_PARAM_SUCCESS,
            SQL_PARAM_ERROR,
            SQL_PARAM_UNUSED,
            SQL_PARAM_UNUSED
        ]
    );
    assert_eq!(processed, 2);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_processed_count_is_zero_on_no_data() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values: [i32; 2] = [99, 99];
    let mut indicators: [SQLLEN; 2] = [4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
    // Set 2 is ignored, so the wire array is the single value `[99]`.
    let mut operations: [SQLUSMALLINT; 2] = [SQL_PARAM_PROCEED, SQL_PARAM_IGNORE];
    assert_eq!(set_operation(stmt, &mut operations), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 2] = [99; 2];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    assert_eq!(
        exec_query(stmt, UPDATE_BY_ID),
        SQL_NO_DATA,
        "zero-row DML array: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(processed, 0);
    assert_eq!(statuses, [SQL_PARAM_SUCCESS, SQL_PARAM_UNUSED]);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_processed_count_is_the_error_set_on_a_partial_array() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let (mut values, mut indicators) = text_array(&["Alice", "FAIL", "Carol", "Dan"], 8);
    assert_eq!(
        bind_text_array(stmt, &mut values, 8, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 4), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 4] = [99; 4];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    assert_eq!(exec_query(stmt, NAME_LOOKUP), SQL_ERROR);
    assert_eq!(processed, 2);
    assert_eq!(
        statuses,
        [
            SQL_PARAM_SUCCESS,
            SQL_PARAM_ERROR,
            SQL_PARAM_UNUSED,
            SQL_PARAM_UNUSED
        ]
    );
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_processed_count_is_zero_on_a_pre_execution_error() {
    // A 07002 marker-count mismatch: host-local before any request, processed
    // count 0, no status entries.
    {
        let config = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        let (env, dbc, stmt) = statement_with_env();
        let mut values: [i32; 3] = [1, 2, 3];
        let mut indicators: [SQLLEN; 3] = [4, 4, 4];
        assert_eq!(
            bind_int_array(stmt, &mut values, &mut indicators),
            SQL_SUCCESS
        );
        assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
        let mut statuses: [SQLUSMALLINT; 3] = [99; 3];
        assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
        let mut processed: SQLULEN = 99;
        assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

        let before = config.reported();
        let mut query = b"select name from customers where customer_id = ? and name = ?\0".to_vec();
        assert_eq!(
            exec_direct(stmt, Some(query.as_mut_slice()), NTS),
            SQL_ERROR
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "07002", "marker count mismatch");
        assert_eq!(processed, 0);
        assert_eq!(
            statuses, [99; 3],
            "no status entries on a pre-execution error"
        );
        assert_eq!(
            config.reported(),
            before,
            "the host-local 07002 check must send no request"
        );
        free_statement(env, dbc, stmt);
    }

    // An HY000 malformed reply: processed count 0, no status entries.
    {
        let config = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        config.set_env(
            "MOCK_SIDECAR_PARAMETER_ARRAY_MALFORMED_REPLY",
            "short-success",
        );
        let (env, dbc, stmt) = statement_with_env();
        let mut values: [i32; 1] = [1];
        let mut indicators: [SQLLEN; 1] = [4];
        assert_eq!(
            bind_int_array(stmt, &mut values, &mut indicators),
            SQL_SUCCESS
        );
        assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
        let mut statuses: [SQLUSMALLINT; 2] = [99; 2];
        assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
        let mut processed: SQLULEN = 0;
        assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

        assert_eq!(exec_query(stmt, LOOKUP), SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "malformed reply");
        assert_eq!(processed, 0);
        assert_eq!(statuses, [99; 2], "no status entries on a malformed reply");
        free_statement(env, dbc, stmt);
    }
}

#[test]
fn parameter_array_processed_count_is_the_failing_set_on_a_conversion_error() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let (mut values, mut indicators) = text_array(&["1", "abc", "3"], 4);
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_INTEGER,
            10,
            0,
            values.as_mut_ptr().cast(),
            4,
            indicators.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 3] = [99; 3];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    let before = config.reported();
    assert_eq!(exec_query(stmt, LOOKUP), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22018", "conversion error in set 2");
    let (return_code, row) = diag_integer::<SQLLEN>(stmt, 1, SQL_DIAG_ROW_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(row, 2);
    assert_eq!(processed, 2);
    assert_eq!(statuses, [99; 3], "status array not written");
    assert_eq!(
        config.reported(),
        before,
        "no request on a conversion error"
    );
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_null_processed_pointer_writes_nothing() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values: [i32; 3] = [1, 2, 3];
    let mut indicators: [SQLLEN; 3] = [4, 4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_PARAMS_PROCESSED_PTR, std::ptr::null_mut()),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_query(stmt, LOOKUP),
        SQL_SUCCESS,
        "null processed pointer: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_null_status_pointer_writes_nothing() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values: [i32; 3] = [1, 2, 3];
    let mut indicators: [SQLLEN; 3] = [4, 4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_PARAM_STATUS_PTR, std::ptr::null_mut()),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_query(stmt, LOOKUP),
        SQL_SUCCESS,
        "null status pointer: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_conversion_error_in_a_set_reports_the_original_set_number() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let (mut values, mut indicators) = text_array(&["1", "abc", "3"], 4);
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_INTEGER,
            10,
            0,
            values.as_mut_ptr().cast(),
            4,
            indicators.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    let mut operations: [SQLUSMALLINT; 3] =
        [SQL_PARAM_IGNORE, SQL_PARAM_PROCEED, SQL_PARAM_PROCEED];
    assert_eq!(set_operation(stmt, &mut operations), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 3] = [99; 3];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    let before = config.reported();
    assert_eq!(exec_query(stmt, LOOKUP), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22018", "conversion error in set 2");
    let (return_code, row) = diag_integer::<SQLLEN>(stmt, 1, SQL_DIAG_ROW_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(row, 2, "the original set number, not the wire index");
    assert_eq!(processed, 2);
    assert_eq!(statuses, [99; 3], "status array not written");
    assert_eq!(
        config.reported(),
        before,
        "no request on a conversion error"
    );
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_marker_count_mismatch_is_07002_per_parameter_number() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values: [i32; 3] = [1, 2, 3];
    let mut indicators: [SQLLEN; 3] = [4, 4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 3] = [99; 3];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    let mut query = b"select name from customers where customer_id = ? and name = ?\0".to_vec();
    let before = config.reported();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07002", "marker count mismatch");
    assert_eq!(processed, 0);
    assert_eq!(statuses, [99; 3], "no status entries");
    assert_eq!(
        config.reported(),
        before,
        "the host-local 07002 check must send no request: {}",
        config.reported()
    );
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_malformed_request_is_hy000() {
    let pki = Pki::generate();
    let mock = MockWire::start(&pki, false);
    let mock_no_cap = MockWire::start(&pki, false);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("test runtime");
    runtime.block_on(async {
        let token = "fixture-token";
        let lookup = "select name from customers where customer_id = ?";

        // `values` without the host capability bit.
        {
            let mut client = wire_open_client(&pki, mock_no_cap.addr.port()).await;
            let connection_id = wire_connect(&mut client, token, false).await;
            let values = Parameter {
                number: 1,
                sql_type: i32::from(SQL_INTEGER),
                value: None,
                input_output_type: 0,
                values: vec![wire_integer(1), wire_integer(2)],
            };
            let operation =
                wire_exec_direct(&mut client, token, 5, connection_id, lookup, vec![values]).await;
            assert!(!operation.success);
            assert_eq!(operation.sql_state, "HY000");
            assert!(operation.parameter_rows.is_empty());
        }

        let mut client = wire_open_client(&pki, mock.addr.port()).await;
        let connection_id = wire_connect(&mut client, token, true).await;

        // Both `value` and `values`.
        let both = Parameter {
            number: 1,
            sql_type: i32::from(SQL_INTEGER),
            value: Some(wire_integer(1)),
            input_output_type: 0,
            values: vec![wire_integer(1), wire_integer(2)],
        };
        let operation =
            wire_exec_direct(&mut client, token, 5, connection_id, lookup, vec![both]).await;
        assert!(!operation.success);
        assert_eq!(operation.sql_state, "HY000");
        assert!(operation.parameter_rows.is_empty());

        // Ragged lengths across parameter numbers.
        let ragged = vec![
            Parameter {
                number: 1,
                sql_type: i32::from(SQL_INTEGER),
                value: None,
                input_output_type: 0,
                values: vec![wire_integer(1), wire_integer(2)],
            },
            Parameter {
                number: 2,
                sql_type: i32::from(SQL_TYPE_VARCHAR),
                value: None,
                input_output_type: 0,
                values: vec![wire_text("a")],
            },
        ];
        let operation = wire_exec_direct(
            &mut client,
            token,
            6,
            connection_id,
            "select name from customers where customer_id = ? and name = ?",
            ragged,
        )
        .await;
        assert!(!operation.success);
        assert_eq!(operation.sql_state, "HY000");
        assert!(operation.parameter_rows.is_empty());

        // `values` on an output-only parameter.
        let output_only = vec![
            Parameter {
                number: 1,
                sql_type: i32::from(SQL_INTEGER),
                value: None,
                input_output_type: 0,
                values: vec![wire_integer(1), wire_integer(2)],
            },
            Parameter {
                number: 2,
                sql_type: i32::from(SQL_INTEGER),
                value: None,
                input_output_type: 4,
                values: vec![wire_integer(1), wire_integer(2)],
            },
        ];
        let operation =
            wire_exec_direct(&mut client, token, 7, connection_id, lookup, output_only).await;
        assert!(!operation.success);
        assert_eq!(operation.sql_state, "HY000");
        assert!(operation.parameter_rows.is_empty());

        // An empty `values` list is indistinguishable from no value on the
        // wire; the single-row substitution rejects it with HY000.
        let empty = vec![Parameter {
            number: 1,
            sql_type: i32::from(SQL_INTEGER),
            value: None,
            input_output_type: 0,
            values: Vec::new(),
        }];
        let operation = wire_exec_direct(&mut client, token, 8, connection_id, lookup, empty).await;
        assert!(!operation.success);
        assert_eq!(operation.sql_state, "HY000");
        assert!(operation.parameter_rows.is_empty());

        // No malformed request executed a set.
        assert!(
            !mock.reported().contains("parameter_array"),
            "no set executed: {}",
            mock.reported()
        );
        assert!(
            !mock_no_cap.reported().contains("parameter_array"),
            "no set executed without the capability: {}",
            mock_no_cap.reported()
        );
    });
}

#[test]
fn parameter_array_oversize_request_is_rejected_before_enqueue() {
    // A large array exceeding the parameter budget is HY090 before
    // materializing the full list.
    {
        let config = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        let (env, dbc, stmt) = statement_with_env();
        let cell = 1usize << 20;
        let mut values = vec![b'a'; 65 * cell];
        let mut indicators = vec![cell as SQLLEN; 65];
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                SQL_C_CHAR,
                SQL_TYPE_VARCHAR,
                cell as SQLULEN,
                0,
                values.as_mut_ptr().cast(),
                cell as SQLLEN,
                indicators.as_mut_ptr(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 65), SQL_SUCCESS);
        let mut statuses: [SQLUSMALLINT; 65] = [99; 65];
        assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
        let mut processed: SQLULEN = 0;
        assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

        let before = config.reported();
        assert_eq!(exec_query(stmt, LOOKUP), SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY090", "oversize array");
        assert!(
            processed > 0 && processed < 65,
            "the budget stops before the full list: {processed}"
        );
        let (return_code, row) = diag_integer::<SQLLEN>(stmt, 1, SQL_DIAG_ROW_NUMBER);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(row, processed as SQLLEN);
        assert_eq!(statuses, [99; 65], "status array not written");
        assert_eq!(
            config.reported(),
            before,
            "no request for the oversize array"
        );
        free_statement(env, dbc, stmt);
    }

    // The final encoded-length check is HY000. A raw-SQL query of 3-byte UTF-8
    // characters passes the statement-text unit cap but encodes past the
    // 64 MiB message bound; with no bound parameter the array size is ignored
    // and the request is refused before enqueue.
    {
        let config = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        config.set_mode("raw-sql");
        let (env, dbc, stmt) = statement_with_env();
        assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 10), SQL_SUCCESS);
        let mut units = vec![0x20ACu16; 22_370_000];
        let before = config.reported();
        // SAFETY: the statement handle is live and the buffer holds the
        // supplied unit count.
        let return_code =
            unsafe { SQLExecDirectW(stmt, units.as_mut_ptr(), units.len() as SQLINTEGER) };
        assert_eq!(return_code, SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "final encoded length");
        assert_eq!(
            config.reported(),
            before,
            "no request for the oversize query"
        );
        free_statement(env, dbc, stmt);
    }
}

#[test]
fn parameter_array_malformed_reply_is_hy000() {
    let modes = [
        "non-array",
        "row-zero",
        "row-out-of-range",
        "row-duplicate",
        "status-invalid",
        "list-too-long",
        "short-success",
    ];
    for mode in modes {
        let config = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        config.set_env("MOCK_SIDECAR_PARAMETER_ARRAY_MALFORMED_REPLY", mode);
        let (env, dbc, stmt) = statement_with_env();
        if mode == "non-array" {
            let mut query = b"select name from customers where 1 = 0\0".to_vec();
            assert_eq!(
                prepare(stmt, Some(query.as_mut_slice()), NTS),
                SQL_SUCCESS,
                "prepare: {}",
                diagnostics(SQL_HANDLE_STMT, stmt)
            );
            assert_eq!(execute(stmt), SQL_ERROR, "mode {mode}");
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", mode);
            let (return_code, columns) = num_result_cols(stmt);
            assert_eq!(
                (return_code, columns),
                (SQL_SUCCESS, 1),
                "mode {mode}: prepared state unchanged"
            );
        } else {
            let mut query =
                b"select name from customers where 1 = 0 and customer_id = ?\0".to_vec();
            assert_eq!(
                prepare(stmt, Some(query.as_mut_slice()), NTS),
                SQL_SUCCESS,
                "prepare: {}",
                diagnostics(SQL_HANDLE_STMT, stmt)
            );
            let mut values: [i32; 2] = [1, 2];
            let mut indicators: [SQLLEN; 2] = [4, 4];
            assert_eq!(
                bind_int_array(stmt, &mut values, &mut indicators),
                SQL_SUCCESS
            );
            assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
            let mut statuses: [SQLUSMALLINT; 2] = [99; 2];
            assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
            let mut processed: SQLULEN = 0;
            assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

            assert_eq!(execute(stmt), SQL_ERROR, "mode {mode}");
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", mode);
            assert_eq!(processed, 0, "mode {mode}: processed count");
            assert_eq!(statuses, [99; 2], "mode {mode}: status array untouched");
            let (return_code, columns) = num_result_cols(stmt);
            assert_eq!(
                (return_code, columns),
                (SQL_SUCCESS, 1),
                "mode {mode}: prepared state unchanged"
            );
        }
        free_statement(env, dbc, stmt);
    }
}

#[test]
fn parameter_array_reply_size_partial_array_is_hy000_with_reported_statuses() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_env("MOCK_SIDECAR_PARAMETER_ARRAY_REPLY_LIMIT", "2");
    let (env, dbc, stmt) = statement_with_env();
    let mut values: [i32; 4] = [1, 2, 3, 4];
    let mut indicators: [SQLLEN; 4] = [4, 4, 4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 4), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 4] = [99; 4];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    assert_eq!(exec_query(stmt, LOOKUP), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "reply-size partial array");
    assert_eq!(
        statuses,
        [
            SQL_PARAM_SUCCESS,
            SQL_PARAM_SUCCESS,
            SQL_PARAM_UNUSED,
            SQL_PARAM_UNUSED
        ]
    );
    assert_eq!(processed, 2);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_partial_array_reports_the_error_set_and_unused_sets() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let (mut values, mut indicators) = text_array(&["Alice", "FAIL", "Carol", "Dan"], 8);
    assert_eq!(
        bind_text_array(stmt, &mut values, 8, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 4), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 4] = [99; 4];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    assert_eq!(exec_query(stmt, NAME_LOOKUP), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "partial array");
    assert_eq!(
        statuses,
        [
            SQL_PARAM_SUCCESS,
            SQL_PARAM_ERROR,
            SQL_PARAM_UNUSED,
            SQL_PARAM_UNUSED
        ]
    );
    assert_eq!(processed, 2);
    let (return_code, row) = diag_integer::<SQLLEN>(stmt, 2, SQL_DIAG_ROW_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(row, 2);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_continue_after_error_reports_success_with_info() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let (mut values, mut indicators) = text_array(&["Alice", "FAIL_CONTINUE", "Carol"], 16);
    assert_eq!(
        bind_text_array(stmt, &mut values, 16, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 3] = [99; 3];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    assert_eq!(
        exec_query(stmt, NAME_LOOKUP),
        SQL_SUCCESS_WITH_INFO,
        "continue after error: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        statuses,
        [SQL_PARAM_SUCCESS, SQL_PARAM_ERROR, SQL_PARAM_SUCCESS]
    );
    assert_eq!(processed, 3);
    assert_eq!(diag_count(stmt), 2);
    // The no-row top-level SWI fallback warning precedes the row-2 error.
    let (return_code, state, _, message) = diag_rec(stmt, 1);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(state, "01000");
    assert!(
        message.contains("raw SQLSTATE: HY000"),
        "record 1 keeps the rejected raw state suffix: {message}"
    );
    let (return_code, row) = diag_integer::<SQLLEN>(stmt, 1, SQL_DIAG_ROW_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(row, SQL_NO_ROW_NUMBER);
    let (return_code, column) = diag_integer::<SQLINTEGER>(stmt, 1, SQL_DIAG_COLUMN_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column, SQL_NO_COLUMN_NUMBER);
    let (return_code, state, _, _) = diag_rec(stmt, 2);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(state, "HY000");
    let (return_code, row) = diag_integer::<SQLLEN>(stmt, 2, SQL_DIAG_ROW_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(row, 2);
    let (return_code, column) = diag_integer::<SQLINTEGER>(stmt, 2, SQL_DIAG_COLUMN_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column, 1);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_per_row_diagnostics_report_the_original_set_number() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let (mut values, mut indicators) = text_array(&["Alice", "FAIL", "Carol"], 8);
    assert_eq!(
        bind_text_array(stmt, &mut values, 8, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 3] = [99; 3];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    assert_eq!(exec_query(stmt, NAME_LOOKUP), SQL_ERROR);
    assert_eq!(diag_count(stmt), 2);
    let (return_code, row) = diag_integer::<SQLLEN>(stmt, 1, SQL_DIAG_ROW_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(row, SQL_NO_ROW_NUMBER);
    let (return_code, column) = diag_integer::<SQLINTEGER>(stmt, 1, SQL_DIAG_COLUMN_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column, SQL_NO_COLUMN_NUMBER);
    let (return_code, row) = diag_integer::<SQLLEN>(stmt, 2, SQL_DIAG_ROW_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(row, 2);
    let (return_code, column) = diag_integer::<SQLINTEGER>(stmt, 2, SQL_DIAG_COLUMN_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column, 1);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_diagnostics_cap_at_sixteen_records() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let (mut values, mut indicators) = text_array(&["Alice", "WARN"], 8);
    assert_eq!(
        bind_text_array(stmt, &mut values, 8, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 2] = [99; 2];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 99;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    assert_eq!(
        exec_query(stmt, NAME_LOOKUP),
        SQL_SUCCESS_WITH_INFO,
        "warn array: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(statuses, [SQL_PARAM_SUCCESS, SQL_PARAM_SUCCESS_WITH_INFO]);
    assert_eq!(processed, 2);
    assert_eq!(diag_count(stmt), 16);
    // The top-level warning is inserted first and stays at warning rank; the
    // D4 newest-warning eviction keeps it plus row warnings 1-14 and 16.
    let (return_code, state, _, message) = diag_rec(stmt, 1);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(state, "01S02");
    assert_eq!(message, "[Flex Connect][flex-odbc]Option value changed");
    let (return_code, row) = diag_integer::<SQLLEN>(stmt, 1, SQL_DIAG_ROW_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(row, SQL_NO_ROW_NUMBER);
    let (return_code, column) = diag_integer::<SQLINTEGER>(stmt, 1, SQL_DIAG_COLUMN_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column, SQL_NO_COLUMN_NUMBER);
    let (return_code, _, _, message) = diag_rec(stmt, 2);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(message, "[Flex Connect][flex-odbc]Option value changed (1)");
    let (return_code, row) = diag_integer::<SQLLEN>(stmt, 2, SQL_DIAG_ROW_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(row, 2);
    let (return_code, column) = diag_integer::<SQLINTEGER>(stmt, 2, SQL_DIAG_COLUMN_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column, 1);
    let (return_code, _, _, message) = diag_rec(stmt, 16);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(
        message,
        "[Flex Connect][flex-odbc]Option value changed (16)"
    );
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_select_returns_one_result_set_per_set() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values: [i32; 3] = [1, 2, 3];
    let mut indicators: [SQLLEN; 3] = [4, 4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);

    assert_eq!(
        exec_query(stmt, LOOKUP),
        SQL_SUCCESS,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(first_text(stmt), "Alice");
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(first_text(stmt), "Bob");
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(first_text(stmt), "Carol");
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    assert_eq!(more_results(stmt), SQL_NO_DATA);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_dml_returns_one_row_count_per_set() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values: [i32; 3] = [1, 2, 3];
    let mut indicators: [SQLLEN; 3] = [4, 4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);

    assert_eq!(
        exec_query(stmt, UPDATE_BY_ID),
        SQL_SUCCESS,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 1));
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 1));
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 1));
    assert_eq!(more_results(stmt), SQL_NO_DATA);

    values[2] = 99;
    assert_eq!(values[2], 99);
    assert_eq!(
        exec_query(stmt, UPDATE_BY_ID),
        SQL_SUCCESS,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 1));
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 1));
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(row_count(stmt), (SQL_NO_DATA, 0));
    assert_eq!(more_results(stmt), SQL_NO_DATA);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_more_results_error_item_reports_the_set_and_continues() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let (mut values, mut indicators) = text_array(&["Alice", "FAIL_CONTINUE", "Carol"], 16);
    assert_eq!(
        bind_text_array(stmt, &mut values, 16, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);

    assert_eq!(
        exec_query(stmt, NAME_LOOKUP),
        SQL_SUCCESS_WITH_INFO,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(first_text(stmt), "Alice");
    assert_eq!(more_results(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "error item");
    let (return_code, row) = diag_integer::<SQLLEN>(stmt, 1, SQL_DIAG_ROW_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(row, 2);
    let (return_code, column) = diag_integer::<SQLINTEGER>(stmt, 1, SQL_DIAG_COLUMN_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column, 1);
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(first_text(stmt), "Carol");
    assert_eq!(more_results(stmt), SQL_NO_DATA);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_more_results_steps_through_sets_and_ends_with_no_data() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values: [i32; 3] = [1, 2, 3];
    let mut indicators: [SQLLEN; 3] = [4, 4, 4];
    assert_eq!(
        bind_int_array(stmt, &mut values, &mut indicators),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);

    assert_eq!(
        exec_query(stmt, LOOKUP),
        SQL_SUCCESS,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(first_text(stmt), "Alice");
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(first_text(stmt), "Bob");
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(first_text(stmt), "Carol");
    assert_eq!(more_results(stmt), SQL_NO_DATA);

    // Re-execute and close the cursor mid-batch.
    assert_eq!(
        exec_query(stmt, LOOKUP),
        SQL_SUCCESS,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(first_text(stmt), "Alice");
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(first_text(stmt), "Bob");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(more_results(stmt), SQL_NO_DATA);
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "fetch after close");
    free_statement(env, dbc, stmt);
}

fn create_echo_procedure(stmt: SQLHSTMT) {
    assert_eq!(
        exec_query(stmt, CREATE_ECHO_PROCEDURE),
        SQL_SUCCESS,
        "create procedure: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

#[repr(C)]
struct EchoRow {
    input: i32,
    output: i32,
    input_indicator: SQLLEN,
    output_indicator: SQLLEN,
}

#[test]
fn parameter_array_output_parameters_write_back_per_set() {
    // Column-wise binding.
    {
        let _config = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        let (env, dbc, stmt) = statement_with_env();
        create_echo_procedure(stmt);
        let mut inputs: [i32; 2] = [3, 5];
        let mut input_indicators: [SQLLEN; 2] = [4, 4];
        let mut outputs: [i32; 2] = [0, 0];
        let mut output_indicators: [SQLLEN; 2] = [0, 0];
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                SQL_C_SLONG,
                SQL_INTEGER,
                10,
                0,
                inputs.as_mut_ptr().cast(),
                4,
                input_indicators.as_mut_ptr(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            bind_parameter(
                stmt,
                2,
                SQL_PARAM_OUTPUT,
                SQL_C_SLONG,
                SQL_INTEGER,
                10,
                0,
                outputs.as_mut_ptr().cast(),
                4,
                output_indicators.as_mut_ptr(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
        assert_eq!(
            exec_query(stmt, CALL_ECHO_PROCEDURE),
            SQL_SUCCESS,
            "exec: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(outputs, [4, 6]);
        assert_eq!(output_indicators, [4, 4]);
        free_statement(env, dbc, stmt);
    }

    // Row-wise binding.
    {
        let _config = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        let (env, dbc, stmt) = statement_with_env();
        create_echo_procedure(stmt);
        let mut rows = [
            EchoRow {
                input: 3,
                output: 0,
                input_indicator: 4,
                output_indicator: 0,
            },
            EchoRow {
                input: 5,
                output: 0,
                input_indicator: 4,
                output_indicator: 0,
            },
        ];
        assert_eq!(
            set_attribute(
                stmt,
                SQL_ATTR_PARAM_BIND_TYPE,
                std::mem::size_of::<EchoRow>() as isize,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                SQL_C_SLONG,
                SQL_INTEGER,
                10,
                0,
                std::ptr::addr_of_mut!(rows[0].input).cast(),
                4,
                std::ptr::addr_of_mut!(rows[0].input_indicator),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            bind_parameter(
                stmt,
                2,
                SQL_PARAM_OUTPUT,
                SQL_C_SLONG,
                SQL_INTEGER,
                10,
                0,
                std::ptr::addr_of_mut!(rows[0].output).cast(),
                4,
                std::ptr::addr_of_mut!(rows[0].output_indicator),
            ),
            SQL_SUCCESS
        );
        assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
        assert_eq!(
            exec_query(stmt, CALL_ECHO_PROCEDURE),
            SQL_SUCCESS,
            "exec: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(rows[0].output, 4);
        assert_eq!(rows[1].output, 6);
        assert_eq!(rows[0].output_indicator, 4);
        assert_eq!(rows[1].output_indicator, 4);
        free_statement(env, dbc, stmt);
    }

    // Column-wise binding with a bind offset.
    {
        let _config = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        let (env, dbc, stmt) = statement_with_env();
        create_echo_procedure(stmt);
        let mut inputs: [i32; 4] = [0, 0, 3, 5];
        let mut input_indicators: [SQLLEN; 4] = [0, 4, 4, 0];
        let mut outputs: [i32; 4] = [0, 0, 0, 0];
        let mut output_indicators: [SQLLEN; 4] = [0, 0, 0, 0];
        let mut offset: SQLLEN = 8;
        assert_eq!(set_offset(stmt, &mut offset), SQL_SUCCESS);
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                SQL_C_SLONG,
                SQL_INTEGER,
                10,
                0,
                inputs.as_mut_ptr().cast(),
                4,
                input_indicators.as_mut_ptr(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            bind_parameter(
                stmt,
                2,
                SQL_PARAM_OUTPUT,
                SQL_C_SLONG,
                SQL_INTEGER,
                10,
                0,
                outputs.as_mut_ptr().cast(),
                4,
                output_indicators.as_mut_ptr(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
        assert_eq!(
            exec_query(stmt, CALL_ECHO_PROCEDURE),
            SQL_SUCCESS,
            "exec: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(outputs, [0, 0, 4, 6]);
        assert_eq!(output_indicators, [0, 4, 4, 0]);
        free_statement(env, dbc, stmt);
    }
}

#[test]
fn parameter_array_output_parameter_null_and_absent_sets_set_sql_null_data() {
    // `OUTPUT_NULL` returns a NULL cell for every set.
    {
        let _config = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        let (env, dbc, stmt) = statement_with_env();
        create_echo_procedure(stmt);
        let mut inputs: [i32; 2] = [3, 5];
        let mut input_indicators: [SQLLEN; 2] = [4, 4];
        let mut outputs: [i32; 2] = [0, 0];
        let mut output_indicators: [SQLLEN; 2] = [0, 0];
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                SQL_C_SLONG,
                SQL_INTEGER,
                10,
                0,
                inputs.as_mut_ptr().cast(),
                4,
                input_indicators.as_mut_ptr(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            bind_parameter(
                stmt,
                2,
                SQL_PARAM_OUTPUT,
                SQL_C_SLONG,
                SQL_INTEGER,
                10,
                0,
                outputs.as_mut_ptr().cast(),
                4,
                output_indicators.as_mut_ptr(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
        assert_eq!(
            exec_query(stmt, CALL_ECHO_PROCEDURE_NULL),
            SQL_SUCCESS,
            "exec: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(output_indicators, [SQL_NULL_DATA, SQL_NULL_DATA]);
        assert_eq!(outputs, [0, 0]);
        free_statement(env, dbc, stmt);
    }

    // An unmodeled output SQL type omits the record; the absent set is NULL.
    {
        let _config = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        let (env, dbc, stmt) = statement_with_env();
        create_echo_procedure(stmt);
        let (mut values, mut indicators) = text_array(&["x", "y"], 8);
        assert_eq!(
            bind_text_array(stmt, &mut values, 8, &mut indicators),
            SQL_SUCCESS
        );
        let mut outputs = [0xAAu8; 32];
        let mut output_indicators: [SQLLEN; 2] = [0, 0];
        assert_eq!(
            bind_parameter(
                stmt,
                2,
                SQL_PARAM_OUTPUT,
                SQL_C_CHAR,
                SQL_TYPE_DATE,
                20,
                0,
                outputs.as_mut_ptr().cast(),
                16,
                output_indicators.as_mut_ptr(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
        assert_eq!(
            exec_query(stmt, CALL_ECHO_PROCEDURE),
            SQL_SUCCESS,
            "exec: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(output_indicators, [SQL_NULL_DATA, SQL_NULL_DATA]);
        assert_eq!(outputs, [0xAAu8; 32]);
        free_statement(env, dbc, stmt);
    }
}

#[test]
fn parameter_array_output_parameter_requires_the_output_capability_per_set() {
    // Withheld `supports_output_parameters`: HYC00 before any request.
    {
        let config = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        config.set_mode("no-output-parameters");
        let (env, dbc, stmt) = statement_with_env();
        create_echo_procedure(stmt);
        let mut inputs: [i32; 2] = [3, 5];
        let mut input_indicators: [SQLLEN; 2] = [4, 4];
        let mut outputs: [i32; 2] = [0, 0];
        let mut output_indicators: [SQLLEN; 2] = [0, 0];
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                SQL_C_SLONG,
                SQL_INTEGER,
                10,
                0,
                inputs.as_mut_ptr().cast(),
                4,
                input_indicators.as_mut_ptr(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            bind_parameter(
                stmt,
                2,
                SQL_PARAM_OUTPUT,
                SQL_C_SLONG,
                SQL_INTEGER,
                10,
                0,
                outputs.as_mut_ptr().cast(),
                4,
                output_indicators.as_mut_ptr(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
        let before = config.reported();
        assert_eq!(exec_query(stmt, CALL_ECHO_PROCEDURE), SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "output capability");
        assert_eq!(config.reported(), before, "no request");
        assert_eq!(outputs, [0, 0]);
        free_statement(env, dbc, stmt);
    }

    // With the capability: per-set write-back.
    {
        let _config = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        let (env, dbc, stmt) = statement_with_env();
        create_echo_procedure(stmt);
        let mut inputs: [i32; 2] = [3, 5];
        let mut input_indicators: [SQLLEN; 2] = [4, 4];
        let mut outputs: [i32; 2] = [0, 0];
        let mut output_indicators: [SQLLEN; 2] = [0, 0];
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                SQL_C_SLONG,
                SQL_INTEGER,
                10,
                0,
                inputs.as_mut_ptr().cast(),
                4,
                input_indicators.as_mut_ptr(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            bind_parameter(
                stmt,
                2,
                SQL_PARAM_OUTPUT,
                SQL_C_SLONG,
                SQL_INTEGER,
                10,
                0,
                outputs.as_mut_ptr().cast(),
                4,
                output_indicators.as_mut_ptr(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
        assert_eq!(
            exec_query(stmt, CALL_ECHO_PROCEDURE),
            SQL_SUCCESS,
            "exec: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(outputs, [4, 6]);
        assert_eq!(output_indicators, [4, 4]);
        free_statement(env, dbc, stmt);
    }
}

#[test]
fn parameter_array_data_at_execution_reports_the_row_needing_data() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values = vec![0u8; 3 * 8];
    values[0..1].copy_from_slice(b"1");
    values[16..17].copy_from_slice(b"3");
    let mut indicators: [SQLLEN; 3] = [1, SQL_DATA_AT_EXEC, 1];
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_INTEGER,
            10,
            0,
            values.as_mut_ptr().cast(),
            8,
            indicators.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 3] = [99; 3];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 0;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    let before = config.reported();
    assert_eq!(
        exec_query(stmt, LOOKUP),
        SQL_NEED_DATA,
        "exec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(processed, 2);
    assert_eq!(config.reported(), before, "no request before data");

    let (return_code, token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, values.as_mut_ptr() as usize);
    assert_eq!(processed, 2);
    assert_eq!(put_data(stmt, Some(b"2"), 1), SQL_SUCCESS);
    let (return_code, _) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "final param_data: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(processed, 3);
    assert_eq!(
        statuses,
        [SQL_PARAM_SUCCESS, SQL_PARAM_SUCCESS, SQL_PARAM_SUCCESS]
    );
    assert_eq!(first_text(stmt), "Alice");
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(first_text(stmt), "Bob");
    assert_eq!(more_results(stmt), SQL_SUCCESS);
    assert_eq!(first_text(stmt), "Carol");
    assert_eq!(more_results(stmt), SQL_NO_DATA);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_data_at_execution_error_sets_the_processed_row_and_status() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement_with_env();
    let mut values = vec![0u8; 3 * 8];
    values[0..1].copy_from_slice(b"1");
    values[16..17].copy_from_slice(b"3");
    let mut indicators: [SQLLEN; 3] = [1, SQL_DATA_AT_EXEC, 1];
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_INTEGER,
            10,
            0,
            values.as_mut_ptr().cast(),
            8,
            indicators.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    let mut statuses: [SQLUSMALLINT; 3] = [99; 3];
    assert_eq!(set_status(stmt, &mut statuses), SQL_SUCCESS);
    let mut processed: SQLULEN = 0;
    assert_eq!(set_processed(stmt, &mut processed), SQL_SUCCESS);

    let before = config.reported();
    assert_eq!(exec_query(stmt, LOOKUP), SQL_NEED_DATA);
    assert_eq!(processed, 2);
    let (return_code, token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, values.as_mut_ptr() as usize);
    assert_eq!(put_data(stmt, Some(b"abc"), 3), SQL_SUCCESS);
    let (return_code, _) = param_data(stmt);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22018", "dae conversion");
    assert_eq!(processed, 2);
    assert_eq!(
        statuses,
        [SQL_PARAM_UNUSED, SQL_PARAM_ERROR, SQL_PARAM_UNUSED]
    );
    assert_eq!(config.reported(), before, "no request");
    assert_eq!(cancel(stmt), SQL_SUCCESS);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_get_info_reports_batch_mode_with_the_capability() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    for (info_type, expected) in [
        (SQL_PARAM_ARRAY_ROW_COUNTS, SQL_PARC_BATCH),
        (SQL_PARAM_ARRAY_SELECTS, SQL_PAS_BATCH),
    ] {
        let (return_code, buffer, length) = get_info(dbc, info_type, 4, false);
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "info {info_type}: {}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        assert_eq!(length, 4);
        assert_eq!(
            u32::from_le_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]),
            expected
        );
    }
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn parameter_array_get_info_reports_zero_without_the_capability() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_env("MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS", "1");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    for info_type in [SQL_PARAM_ARRAY_ROW_COUNTS, SQL_PARAM_ARRAY_SELECTS] {
        let (return_code, _, _) = get_info(dbc, info_type, 4, false);
        assert_eq!(return_code, SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "08003", "before connect");
    }
    connect(dbc);
    for info_type in [SQL_PARAM_ARRAY_ROW_COUNTS, SQL_PARAM_ARRAY_SELECTS] {
        let (return_code, buffer, length) = get_info(dbc, info_type, 4, false);
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "info {info_type}: {}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        assert_eq!(length, 4);
        assert_eq!(
            u32::from_le_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]),
            0
        );
    }
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    for info_type in [SQL_PARAM_ARRAY_ROW_COUNTS, SQL_PARAM_ARRAY_SELECTS] {
        let (return_code, _, _) = get_info(dbc, info_type, 4, false);
        assert_eq!(return_code, SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "08003", "after disconnect");
    }
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

// --- APPEND ---
