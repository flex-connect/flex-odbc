//! Example flex-odbc sidecar.
//!
//! The host spawns one of these per ODBC environment and speaks
//! `[u32 little-endian length][Request/Response protobuf]` frames over
//! stdin/stdout. stdout carries frames only; diagnostics go to stderr.
//!
//! Implement [`Backend`] to provide the real driver behavior. The host calls
//! `alloc_env` when the ODBC environment is allocated, then
//! `alloc_connect` / `connect` / `disconnect` / `free_connect` as the
//! application uses the connection handle.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::process::ExitCode;

use flex_odbc_proto::{
    Cell, Column, HelloResponse, OperationResponse, Page, Request, Response, Result as ResultMeta,
    Row, request, response,
};
use prost::Message;

/// Must match the host's frame limit.
const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;
const PROTOCOL_VERSION: u32 = 1;
const SQL_ATTR_ODBC_VERSION: i32 = 200;
const DEMO_ROW_COUNT: usize = 6;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rust-sidecar: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> io::Result<()> {
    eprintln!("rust-sidecar: ready, waiting for frames");

    let stdin = io::stdin();
    let mut input = stdin.lock();
    let stdout = io::stdout();
    let mut output = stdout.lock();

    let mut backend = DemoBackend::new();
    serve(&mut backend, &mut input, &mut output)
}

/// The implementer surface. Replace [`DemoBackend`] with real database logic.
pub trait Backend {
    /// Initialize the environment (load client libraries, read configuration).
    fn alloc_env(&mut self) -> OperationResponse {
        success(0)
    }

    /// Release the environment.
    fn free_env(&mut self) {}

    /// Apply an environment attribute such as `SQL_ATTR_ODBC_VERSION`.
    fn set_env_attr(&mut self, attribute: i32, value: i64) -> OperationResponse;

    /// Create a connection object. The returned `connection_id` must be unique.
    fn alloc_connect(&mut self) -> OperationResponse;

    /// Open the data source for an allocated connection object.
    fn connect(&mut self, connection_id: u64, connection_string: &str) -> OperationResponse;

    /// Close the data source, keeping the connection object allocated.
    fn disconnect(&mut self, connection_id: u64) -> OperationResponse;

    /// Release a connection object.
    fn free_connect(&mut self, connection_id: u64) -> OperationResponse;

    /// Execute SQL text directly on a statement.
    fn exec_direct(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        query: &str,
        max_rows: u32,
    ) -> OperationResponse;

    /// Return the next batch of rows for a statement's open cursor.
    fn fetch(&mut self, connection_id: u64, statement_id: u64, max_rows: u32) -> OperationResponse;

    /// Release a statement and any pending results it owns.
    fn free_stmt(&mut self, connection_id: u64, statement_id: u64) -> OperationResponse;
}

fn success(connection_id: u64) -> OperationResponse {
    success_with(connection_id, None, None)
}

fn success_with_page(connection_id: u64, page: Page) -> OperationResponse {
    success_with(connection_id, None, Some(page))
}

fn success_with_result(connection_id: u64, result: ResultMeta, page: Page) -> OperationResponse {
    success_with(connection_id, Some(result), Some(page))
}

fn success_with(
    connection_id: u64,
    result: Option<ResultMeta>,
    page: Option<Page>,
) -> OperationResponse {
    OperationResponse {
        success: true,
        sql_state: String::new(),
        error_message: String::new(),
        connection_id,
        result,
        page,
    }
}

fn failure(sql_state: &str, message: &str) -> OperationResponse {
    OperationResponse {
        success: false,
        sql_state: sql_state.to_owned(),
        error_message: message.to_owned(),
        connection_id: 0,
        result: None,
        page: None,
    }
}

/// The demo result metadata for a query.
fn demo_result(query: &str) -> ResultMeta {
    let (name, type_code, column_size, nullable) =
        if query.contains("select cast(null as int) as nullable_value") {
            ("nullable_value", 4, 10, true)
        } else if query.contains("select name from customers order by customer_id") {
            ("name", -9, 64, false)
        } else {
            ("customer_id", 4, 10, false)
        };
    ResultMeta {
        columns: vec![Column {
            name: name.to_owned(),
            type_code,
            column_size,
            decimal_digits: 0,
            nullable,
        }],
    }
}

/// A demo page: the query's rows, or none for an empty query or the
/// empty-result marker the fetch scenarios use.
fn demo_page(query: &str) -> Page {
    if query.is_empty() || query.contains("where 1 = 0") {
        return Page::default();
    }
    if query.contains("select cast(null as int) as nullable_value") {
        return Page {
            rows: vec![Row {
                cells: vec![Cell {
                    null: true,
                    ..Default::default()
                }],
            }],
            has_more: false,
        };
    }
    if query.contains("select name from customers order by customer_id") {
        return page_from_texts(&["Alice", "Bob", "Carol", "Dan", "Eve", "Frank"]);
    }
    if query.contains("select customer_id from customers order by customer_id") {
        return page_from_texts(&["1", "2", "3", "4", "5", "6"]);
    }
    Page {
        rows: (0..DEMO_ROW_COUNT).map(|_| Row::default()).collect(),
        has_more: false,
    }
}

fn page_from_texts(values: &[&str]) -> Page {
    Page {
        rows: values
            .iter()
            .map(|value| Row {
                cells: vec![text_cell(value)],
            })
            .collect(),
        has_more: false,
    }
}

fn text_cell(value: &str) -> Cell {
    Cell {
        null: false,
        indicator: value.len() as i64,
        value: value.as_bytes().to_vec(),
    }
}

/// A placeholder backend that accepts any non-empty connection string.
#[derive(Default)]
pub struct DemoBackend {
    next_connection_id: u64,
    connections: HashMap<u64, bool>,
}

impl DemoBackend {
    pub fn new() -> Self {
        Self {
            next_connection_id: 1,
            connections: HashMap::new(),
        }
    }
}

impl Backend for DemoBackend {
    fn set_env_attr(&mut self, attribute: i32, value: i64) -> OperationResponse {
        if attribute != SQL_ATTR_ODBC_VERSION {
            return failure("HY092", "unsupported environment attribute");
        }
        if value != 2 && value != 3 {
            return failure("HY024", "invalid SQL_ATTR_ODBC_VERSION value");
        }
        success(0)
    }

    fn alloc_connect(&mut self) -> OperationResponse {
        let connection_id = self.next_connection_id;
        self.next_connection_id += 1;
        self.connections.insert(connection_id, false);
        success(connection_id)
    }

    fn connect(&mut self, connection_id: u64, connection_string: &str) -> OperationResponse {
        if !self.connections.contains_key(&connection_id) {
            return failure("HY000", "unknown connection id");
        }
        if connection_string.trim().is_empty() {
            return failure("08001", "the connection string is empty");
        }

        // Makes the failure path easy to exercise end to end.
        if connection_string.contains("FAIL") {
            return failure(
                "28000",
                "the demo backend rejects connection strings containing FAIL",
            );
        }

        self.connections.insert(connection_id, true);
        success(connection_id)
    }

    fn disconnect(&mut self, connection_id: u64) -> OperationResponse {
        match self.connections.get_mut(&connection_id) {
            Some(connected) => {
                *connected = false;
                success(connection_id)
            }
            None => failure("08003", "connection not open"),
        }
    }

    fn free_connect(&mut self, connection_id: u64) -> OperationResponse {
        self.connections.remove(&connection_id);
        success(connection_id)
    }

    fn exec_direct(
        &mut self,
        connection_id: u64,
        _statement_id: u64,
        query: &str,
        _max_rows: u32,
    ) -> OperationResponse {
        match self.connections.get(&connection_id) {
            Some(true) => success_with_result(connection_id, demo_result(query), demo_page(query)),
            _ => failure("08003", "connection not open"),
        }
    }

    fn fetch(
        &mut self,
        connection_id: u64,
        _statement_id: u64,
        _max_rows: u32,
    ) -> OperationResponse {
        match self.connections.get(&connection_id) {
            Some(true) => success_with_page(connection_id, Page::default()),
            _ => failure("08003", "connection not open"),
        }
    }

    fn free_stmt(&mut self, connection_id: u64, _statement_id: u64) -> OperationResponse {
        success(connection_id)
    }
}

fn response(request_id: u64, body: response::Body) -> Response {
    Response {
        protocol_version: PROTOCOL_VERSION,
        request_id,
        body: Some(body),
    }
}

/// Serve requests until EOF or `free_env`.
fn serve<B: Backend, R: Read, W: Write>(
    backend: &mut B,
    reader: &mut R,
    writer: &mut W,
) -> io::Result<()> {
    loop {
        let Some(payload) = read_frame(reader)? else {
            return Ok(());
        };

        let request = match Request::decode(payload.as_slice()) {
            Ok(request) => request,
            Err(error) => {
                eprintln!("rust-sidecar: undecodable request: {error}");
                return Ok(());
            }
        };
        let request_id = request.request_id;

        if request.protocol_version != PROTOCOL_VERSION {
            let reply = response(
                request_id,
                response::Body::Operation(failure("08001", "unsupported protocol version")),
            );
            write_frame(writer, &reply.encode_to_vec())?;
            return Ok(());
        }

        let Some(body) = request.body else {
            let reply = response(
                request_id,
                response::Body::Operation(failure("08001", "request had no body")),
            );
            write_frame(writer, &reply.encode_to_vec())?;
            return Ok(());
        };

        let mut free_env = false;
        let reply = match body {
            request::Body::Hello(_) => response(
                request_id,
                response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    implementation: "rust-sidecar".to_owned(),
                }),
            ),
            request::Body::AllocEnv(_) => {
                response(request_id, response::Body::Operation(backend.alloc_env()))
            }
            request::Body::FreeEnv(_) => {
                free_env = true;
                backend.free_env();
                response(request_id, response::Body::Operation(success(0)))
            }
            request::Body::SetEnvAttr(attribute) => response(
                request_id,
                response::Body::Operation(
                    backend.set_env_attr(attribute.attribute, attribute.value),
                ),
            ),
            request::Body::AllocConnect(_) => response(
                request_id,
                response::Body::Operation(backend.alloc_connect()),
            ),
            request::Body::Connect(connect) => response(
                request_id,
                response::Body::Operation(
                    backend.connect(connect.connection_id, &connect.connection_string),
                ),
            ),
            request::Body::Disconnect(disconnect) => response(
                request_id,
                response::Body::Operation(backend.disconnect(disconnect.connection_id)),
            ),
            request::Body::FreeConnect(free) => response(
                request_id,
                response::Body::Operation(backend.free_connect(free.connection_id)),
            ),
            request::Body::ExecDirect(exec) => response(
                request_id,
                response::Body::Operation(backend.exec_direct(
                    exec.connection_id,
                    exec.statement_id,
                    &exec.query,
                    exec.max_rows,
                )),
            ),
            request::Body::Fetch(fetch) => response(
                request_id,
                response::Body::Operation(backend.fetch(
                    fetch.connection_id,
                    fetch.statement_id,
                    fetch.max_rows,
                )),
            ),
            request::Body::Prepare(_) | request::Body::Execute(_) => response(
                request_id,
                response::Body::Operation(failure("HY010", "not implemented")),
            ),
            request::Body::FreeStmt(free) => response(
                request_id,
                response::Body::Operation(backend.free_stmt(free.connection_id, free.statement_id)),
            ),
        };

        write_frame(writer, &reply.encode_to_vec())?;

        if free_env {
            return Ok(());
        }
    }
}

/// Read one length-prefixed frame. `Ok(None)` means the host closed the pipe.
fn read_frame<R: Read>(reader: &mut R) -> io::Result<Option<Vec<u8>>> {
    let mut length_bytes = [0u8; 4];
    match reader.read_exact(&mut length_bytes) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }

    let length = u32::from_le_bytes(length_bytes) as usize;
    if length == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "empty frame"));
    }
    if length > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }

    let mut payload = vec![0u8; length];
    reader.read_exact(&mut payload)?;
    Ok(Some(payload))
}

/// Write one length-prefixed frame.
fn write_frame<W: Write>(writer: &mut W, payload: &[u8]) -> io::Result<()> {
    writer.write_all(&(payload.len() as u32).to_le_bytes())?;
    writer.write_all(payload)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocates_connects_and_disconnects() {
        let mut backend = DemoBackend::new();
        let allocated = backend.alloc_connect();
        assert!(allocated.success);
        let id = allocated.connection_id;

        assert!(backend.connect(id, "DSN=mock").success);
        assert!(backend.disconnect(id).success);
        assert!(backend.free_connect(id).success);
    }

    #[test]
    fn rejects_empty_and_failing_connection_strings() {
        let mut backend = DemoBackend::new();
        let id = backend.alloc_connect().connection_id;

        assert_eq!(backend.connect(id, "  ").sql_state, "08001");
        assert_eq!(backend.connect(id, "DSN=FAIL").sql_state, "28000");
    }

    #[test]
    fn rejects_unknown_connections() {
        let mut backend = DemoBackend::new();
        assert_eq!(backend.connect(99, "DSN=mock").sql_state, "HY000");
        assert_eq!(backend.disconnect(99).sql_state, "08003");
    }

    #[test]
    fn validates_environment_attributes() {
        let mut backend = DemoBackend::new();
        assert!(backend.set_env_attr(SQL_ATTR_ODBC_VERSION, 3).success);
        assert_eq!(
            backend.set_env_attr(SQL_ATTR_ODBC_VERSION, 99).sql_state,
            "HY024"
        );
        assert_eq!(backend.set_env_attr(1234, 3).sql_state, "HY092");
    }

    #[test]
    fn exec_direct_returns_six_rows() {
        let mut backend = DemoBackend::new();
        let id = backend.alloc_connect().connection_id;
        assert!(backend.connect(id, "DSN=mock").success);

        let response = backend.exec_direct(
            id,
            1,
            "select customer_id from customers order by customer_id",
            0,
        );

        assert!(response.success);
        let result = response.result.expect("result");
        let page = response.page.expect("page");
        assert_eq!(result.columns.len(), 1);
        assert_eq!(page.rows.len(), 6);
        assert!(!page.has_more);
        let cell = &page.rows[0].cells[0];
        assert!(!cell.null);
        assert_eq!(cell.value, b"1");
        assert_eq!(cell.indicator, 1);
    }

    #[test]
    fn exec_direct_returns_no_rows_for_an_empty_result_set() {
        let mut backend = DemoBackend::new();
        let id = backend.alloc_connect().connection_id;
        assert!(backend.connect(id, "DSN=mock").success);

        let response =
            backend.exec_direct(id, 1, "select customer_id from customers where 1 = 0", 0);

        assert!(response.success);
        assert_eq!(response.result.expect("result").columns.len(), 1);
        assert!(response.page.expect("page").rows.is_empty());
    }

    #[test]
    fn fetch_returns_an_empty_page_for_an_open_connection() {
        let mut backend = DemoBackend::new();
        let id = backend.alloc_connect().connection_id;
        assert!(backend.connect(id, "DSN=mock").success);

        let response = backend.fetch(id, 1, 0);

        assert!(response.success);
        assert!(response.page.expect("page").rows.is_empty());
    }

    #[test]
    fn fetch_requires_a_connected_connection() {
        let mut backend = DemoBackend::new();
        let id = backend.alloc_connect().connection_id;

        assert_eq!(backend.fetch(id, 1, 0).sql_state, "08003");
        assert_eq!(backend.fetch(99, 1, 0).sql_state, "08003");
    }

    #[test]
    fn exec_direct_requires_a_connected_connection() {
        let mut backend = DemoBackend::new();
        let id = backend.alloc_connect().connection_id;

        assert_eq!(backend.exec_direct(id, 1, "select 1", 0).sql_state, "08003");
        assert_eq!(backend.exec_direct(99, 1, "select 1", 0).sql_state, "08003");
    }

    #[test]
    fn frees_a_statement() {
        let mut backend = DemoBackend::new();
        let id = backend.alloc_connect().connection_id;
        assert!(backend.connect(id, "DSN=mock").success);

        let response = backend.free_stmt(id, 7);
        assert!(response.success);
        assert_eq!(response.connection_id, id);
    }

    #[test]
    fn serve_answers_the_handshake_and_alloc_env() {
        let mut backend = DemoBackend::new();
        let hello = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: 1,
            body: Some(request::Body::Hello(Default::default())),
        };
        let alloc_env = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: 2,
            body: Some(request::Body::AllocEnv(Default::default())),
        };

        let mut input = Vec::new();
        write_frame(&mut input, &hello.encode_to_vec()).expect("hello frame");
        write_frame(&mut input, &alloc_env.encode_to_vec()).expect("alloc_env frame");

        let mut output = Vec::new();
        serve(&mut backend, &mut input.as_slice(), &mut output).expect("serve");

        let mut cursor = output.as_slice();
        let hello_reply = Response::decode(
            read_frame(&mut cursor)
                .expect("frame")
                .expect("payload")
                .as_slice(),
        )
        .expect("hello reply");
        assert_eq!(hello_reply.request_id, 1);
        assert!(matches!(
            hello_reply.body,
            Some(response::Body::Hello(HelloResponse { version: 1, .. }))
        ));

        let alloc_env_reply = Response::decode(
            read_frame(&mut cursor)
                .expect("frame")
                .expect("payload")
                .as_slice(),
        )
        .expect("alloc_env reply");
        assert_eq!(alloc_env_reply.request_id, 2);
        assert!(matches!(
            alloc_env_reply.body,
            Some(response::Body::Operation(OperationResponse {
                success: true,
                ..
            }))
        ));
    }
}
