//! The hidden `--serve` mode: a perf-owned sidecar over `flex-odbc-server`.
//!
//! One session per accepted channel, one `SessionFactory` per process. It
//! answers the small protocol subset the benchmark drives; anything else is an
//! operation failure.
//!
//! `--serve` honors `MOCK_SIDECAR_MODE`, read once at startup: `ok` (default)
//! constructs each result and page per request, `bench` clones a prebuilt
//! result and first page from a per-session cache, and `bench-floor` answers
//! the query-execution requests with an empty success (no result, no page).
//! `get_info` and the catalog requests are the same in every mode. `--serve`
//! also honors `MOCK_SIDECAR_SCAN_ROWS` (default [`SCAN_ROWS`]) for the
//! `perf_scan` row count, so the client's `--scan-rows` bounds the result.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use flex_odbc::odbc::SQL_DBMS_NAME;
use flex_odbc_proto::{
    AllocConnectRequest, ConnectRequest, DisconnectRequest, ExecDirectRequest, ExecuteRequest,
    FetchRequest, FreeConnectRequest, FreeCursorRequest, FreeStmtRequest, GetInfoRequest,
    GetInfoResponse, GetTablesRequest, HelloResponse, OperationResponse, OperationStatus,
    PrepareRequest, Request, Response, SetEnvAttrRequest, request, response,
};
use flex_odbc_server::{
    AuthToken, CancelToken, DEFAULT_CALL_TIMEOUT, DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION,
    DEFAULT_CONNECTED_IDLE_TIMEOUT, DEFAULT_HTTP2_KEEPALIVE_INTERVAL,
    DEFAULT_HTTP2_KEEPALIVE_TIMEOUT, DEFAULT_MAX_CONCURRENT_STREAMS, DEFAULT_MAX_CONNECTIONS,
    DEFAULT_TCP_KEEPALIVE, ServerConfig, SessionFactory, SessionHandler, SessionReply, TlsIdentity,
};

use super::result::{self, PAGE_SIZE, SCAN_ROWS};

/// How the sidecar answers the query-execution requests.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Construct each result and page per request.
    Ok,
    /// Clone a prebuilt result and first page from a per-session cache.
    Bench,
    /// Answer with a successful empty reply (no result and no page).
    BenchFloor,
}

impl Mode {
    /// The mode named by `MOCK_SIDECAR_MODE`; any other value is `ok`.
    fn parse(value: &str) -> Self {
        match value {
            "bench" => Self::Bench,
            "bench-floor" => Self::BenchFloor,
            _ => Self::Ok,
        }
    }
}

/// The `perf_scan` row count named by `MOCK_SIDECAR_SCAN_ROWS`; unset, empty,
/// non-numeric, and zero values fall back to [`SCAN_ROWS`].
fn scan_rows_from_env_value(value: Option<&str>) -> usize {
    value
        .filter(|value| !value.is_empty())
        .and_then(|value| value.parse().ok())
        .filter(|rows: &usize| *rows > 0)
        .unwrap_or(SCAN_ROWS)
}

/// The options the hidden `--serve` mode parses.
#[derive(Debug, Clone)]
pub struct ServeOptions {
    pub tls_cert: PathBuf,
    pub tls_key: PathBuf,
    pub bind: SocketAddr,
    pub token_file: PathBuf,
}

/// Build the server configuration, bind, and serve until the process ends.
pub fn serve(options: &ServeOptions) -> Result<(), String> {
    let cert_pem = std::fs::read(&options.tls_cert)
        .map_err(|error| format!("could not read {}: {error}", options.tls_cert.display()))?;
    let key_pem = std::fs::read(&options.tls_key)
        .map_err(|error| format!("could not read {}: {error}", options.tls_key.display()))?;
    let token_bytes = std::fs::read(&options.token_file)
        .map_err(|error| format!("could not read {}: {error}", options.token_file.display()))?;
    let token = AuthToken::from_first_line(&token_bytes).map_err(|error| error.to_string())?;

    let config = ServerConfig {
        bind: options.bind,
        tls: TlsIdentity {
            cert_pem,
            key_pem,
            client_ca_pem: None,
        },
        token: Some(token),
        idle_timeout: Duration::ZERO,
        principal: "perf-sidecar".to_owned(),
        policy: None,
        advertise_cancel: true,
        max_connections: DEFAULT_MAX_CONNECTIONS,
        max_concurrent_streams: DEFAULT_MAX_CONCURRENT_STREAMS,
        concurrency_limit_per_connection: DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION,
        tcp_keepalive: DEFAULT_TCP_KEEPALIVE,
        http2_keepalive_interval: DEFAULT_HTTP2_KEEPALIVE_INTERVAL,
        http2_keepalive_timeout: DEFAULT_HTTP2_KEEPALIVE_TIMEOUT,
        connected_idle_timeout: DEFAULT_CONNECTED_IDLE_TIMEOUT,
        call_timeout: DEFAULT_CALL_TIMEOUT,
    };
    // The spawned child inherits the process environment; `mock::run` does not
    // set the variable, so the default stays `ok`.
    let mode = Mode::parse(
        std::env::var("MOCK_SIDECAR_MODE")
            .ok()
            .filter(|value| !value.is_empty())
            .as_deref()
            .unwrap_or("ok"),
    );
    let scan_rows =
        scan_rows_from_env_value(std::env::var("MOCK_SIDECAR_SCAN_ROWS").ok().as_deref());
    let bound = flex_odbc_server::bind(config, PerfFactory { scan_rows, mode })
        .map_err(|error| error.to_string())?;
    eprintln!("grpc listening on {}", bound.local_addr());
    bound.serve_blocking().map_err(|error| error.to_string())
}

/// One session per accepted channel.
pub struct PerfFactory {
    scan_rows: usize,
    mode: Mode,
}

impl SessionFactory for PerfFactory {
    type Session = PerfSession;

    fn create(&self) -> Result<Self::Session, String> {
        Ok(PerfSession::with_mode(self.scan_rows, self.mode))
    }
}

/// One statement's active cursor: its query and the 1-based row the next page
/// starts at.
struct Cursor {
    query: String,
    next_row: u64,
}

/// Per-channel session state.
pub struct PerfSession {
    scan_rows: usize,
    mode: Mode,
    /// The `bench` cache: the result metadata and first page of a normalized
    /// query at one page size and byte bound, keyed by
    /// `(query.trim().to_lowercase(), page_size, max_bytes)`.
    bench: HashMap<(String, usize, u32), (flex_odbc_proto::Result, flex_odbc_proto::Page, u64)>,
    /// Counts `bench` cache builds so a unit test can prove a repeated key
    /// clones instead of building again.
    #[cfg(test)]
    bench_builds: usize,
    next_connection_id: u64,
    connections: HashMap<u64, bool>,
    prepared: HashMap<(u64, u64), String>,
    cursors: HashMap<(u64, u64), Cursor>,
}

fn response(request_id: u64, body: response::Body) -> Response {
    Response {
        protocol_version: 1,
        request_id,
        body: Some(body),
    }
}

fn operation_reply(
    request_id: u64,
    status: OperationStatus,
    sql_state: &str,
    error_message: &str,
    connection_id: u64,
    result: Option<flex_odbc_proto::Result>,
    page: Option<flex_odbc_proto::Page>,
) -> SessionReply {
    let success = matches!(
        status,
        OperationStatus::Success | OperationStatus::SuccessWithInfo
    );
    SessionReply {
        response: response(
            request_id,
            response::Body::Operation(OperationResponse {
                success,
                sql_state: sql_state.to_owned(),
                error_message: error_message.to_owned(),
                connection_id,
                result,
                page,
                status: status as i32,
                ..OperationResponse::default()
            }),
        ),
        close: false,
    }
}

impl PerfSession {
    /// A session in the default `ok` mode.
    pub fn new(scan_rows: usize) -> Self {
        Self::with_mode(scan_rows, Mode::Ok)
    }

    /// A session in the requested mode.
    fn with_mode(scan_rows: usize, mode: Mode) -> Self {
        Self {
            scan_rows,
            mode,
            bench: HashMap::new(),
            #[cfg(test)]
            bench_builds: 0,
            next_connection_id: 1,
            connections: HashMap::new(),
            prepared: HashMap::new(),
            cursors: HashMap::new(),
        }
    }

    fn ok(&self, request_id: u64, connection_id: u64) -> SessionReply {
        operation_reply(
            request_id,
            OperationStatus::Success,
            "",
            "",
            connection_id,
            None,
            None,
        )
    }

    fn error(
        &self,
        request_id: u64,
        state: &str,
        message: &str,
        connection_id: u64,
    ) -> SessionReply {
        operation_reply(
            request_id,
            OperationStatus::Error,
            state,
            message,
            connection_id,
            None,
            None,
        )
    }

    fn result_page(
        &self,
        request_id: u64,
        connection_id: u64,
        result: flex_odbc_proto::Result,
        page: flex_odbc_proto::Page,
    ) -> SessionReply {
        operation_reply(
            request_id,
            OperationStatus::Success,
            "",
            "",
            connection_id,
            Some(result),
            Some(page),
        )
    }

    /// `HY000` for an unknown connection, `08003` for a known but closed one.
    fn require_open(&self, connection_id: u64) -> Result<(), (&'static str, &'static str)> {
        match self.connections.get(&connection_id) {
            None => Err(("HY000", "unknown connection id")),
            Some(false) => Err(("08003", "connection not open")),
            Some(true) => Ok(()),
        }
    }

    fn require_known(&self, connection_id: u64) -> Result<(), (&'static str, &'static str)> {
        if self.connections.contains_key(&connection_id) {
            Ok(())
        } else {
            Err(("HY000", "unknown connection id"))
        }
    }

    fn page_size(raw: u32) -> usize {
        if raw == 0 { PAGE_SIZE } else { raw as usize }
    }

    /// The `bench` result metadata and first page for one query and page size,
    /// built once per key and cloned afterwards.
    fn bench_entry(
        &mut self,
        query: &str,
        page_size: usize,
        max_bytes: u32,
    ) -> Option<(flex_odbc_proto::Result, flex_odbc_proto::Page, u64)> {
        let key = (query.trim().to_lowercase(), page_size, max_bytes);
        if let Some(entry) = self.bench.get(&key) {
            return Some(entry.clone());
        }
        let result = result::result(query)?;
        let (page, next_row) = result::page_at(query, 1, page_size, max_bytes, self.scan_rows)?;
        #[cfg(test)]
        {
            self.bench_builds += 1;
        }
        let entry = (result, page, next_row);
        self.bench.insert(key, entry.clone());
        Some(entry)
    }

    /// The result metadata the cache holds for a query, or the pure
    /// construction when no entry exists yet. The metadata is independent of
    /// the page size, so a prepare does not build a page.
    fn bench_result(&self, query: &str) -> Option<flex_odbc_proto::Result> {
        let normalized = query.trim().to_lowercase();
        for ((cached, _, _), (result, _, _)) in &self.bench {
            if *cached == normalized {
                return Some(result.clone());
            }
        }
        result::result(query)
    }
}

impl SessionHandler for PerfSession {
    #[allow(clippy::too_many_lines)]
    // The dispatch match mirrors the protocol envelope, one arm per request.
    fn call(&mut self, mut request: Request, _token: CancelToken) -> SessionReply {
        let protocol_version = request.protocol_version;
        let request_id = request.request_id;
        let body = request.body.take();

        if protocol_version != 1 {
            return self.error(request_id, "08001", "unsupported protocol version", 0);
        }
        let Some(body) = body else {
            return self.error(request_id, "08001", "request had no body", 0);
        };

        match body {
            request::Body::Hello(_) => SessionReply {
                response: response(
                    request_id,
                    response::Body::Hello(HelloResponse {
                        version: 1,
                        implementation: "perf-sidecar".to_owned(),
                        supports_cancel: false,
                        supports_auth_material: false,
                        supports_auth_config: false,
                        supports_static_cursor: false,
                        supports_auth_refresh: false,
                        supports_output_parameters: false,
                        supports_integrated_auth: false,
                        supports_certificate_auth: false,
                        supports_bookmarks: false,
                        supports_set_pos: false,
                        supports_bulk_operations: false,
                        supports_enumeration: false,
                        supports_wide_decimal: false,
                        supports_raw_sql: false,
                        supports_type_info: false,
                        supports_txn_capable: false,
                        supports_get_info_advertisement: false,
                        supports_parameter_arrays: false,
                        supports_transactions: false,
                        supports_user_name: false,
                        supports_browse_connect: false,
                        get_info_values: Vec::new(),
                        unimplemented_functions: Vec::new(),
                    }),
                ),
                close: false,
            },
            request::Body::AllocEnv(_) => self.ok(request_id, 0),
            request::Body::FreeEnv(_) => SessionReply {
                response: self.ok(request_id, 0).response,
                close: true,
            },
            request::Body::SetEnvAttr(SetEnvAttrRequest { .. }) => self.ok(request_id, 0),
            request::Body::AllocConnect(AllocConnectRequest {}) => {
                let connection_id = self.next_connection_id;
                self.next_connection_id += 1;
                self.connections.insert(connection_id, false);
                self.ok(request_id, connection_id)
            }
            request::Body::Connect(ConnectRequest { connection_id, .. }) => {
                if let Err((state, message)) = self.require_known(connection_id) {
                    return self.error(request_id, state, message, connection_id);
                }
                self.connections.insert(connection_id, true);
                self.ok(request_id, connection_id)
            }
            request::Body::Disconnect(DisconnectRequest { connection_id }) => {
                if let Err((state, message)) = self.require_open(connection_id) {
                    return self.error(request_id, state, message, connection_id);
                }
                self.connections.insert(connection_id, false);
                self.ok(request_id, connection_id)
            }
            request::Body::FreeConnect(FreeConnectRequest { connection_id }) => {
                if let Err((state, message)) = self.require_known(connection_id) {
                    return self.error(request_id, state, message, connection_id);
                }
                self.connections.remove(&connection_id);
                self.prepared.retain(|(conn, _), _| *conn != connection_id);
                self.cursors.retain(|(conn, _), _| *conn != connection_id);
                self.ok(request_id, connection_id)
            }
            request::Body::Prepare(PrepareRequest {
                connection_id,
                statement_id,
                query,
            }) => {
                if let Err((state, message)) = self.require_open(connection_id) {
                    return self.error(request_id, state, message, connection_id);
                }
                let Some(result) = result::result(&query) else {
                    return self.error(request_id, "42000", "unknown query", connection_id);
                };
                // `bench` reports the cached metadata; the null control has
                // none.
                let prepared_result = match self.mode {
                    Mode::BenchFloor => None,
                    Mode::Bench => self.bench_result(&query),
                    Mode::Ok => Some(result),
                };
                self.prepared.insert((connection_id, statement_id), query);
                self.cursors.remove(&(connection_id, statement_id));
                if self.mode == Mode::BenchFloor {
                    return self.ok(request_id, connection_id);
                }
                operation_reply(
                    request_id,
                    OperationStatus::Success,
                    "",
                    "",
                    connection_id,
                    prepared_result,
                    None,
                )
            }
            request::Body::Execute(ExecuteRequest {
                connection_id,
                statement_id,
                max_rows,
                max_bytes,
                ..
            }) => {
                if let Err((state, message)) = self.require_open(connection_id) {
                    return self.error(request_id, state, message, connection_id);
                }
                let Some(query) = self.prepared.get(&(connection_id, statement_id)).cloned() else {
                    return self.error(
                        request_id,
                        "HY010",
                        "statement is not prepared",
                        connection_id,
                    );
                };
                self.first_page(
                    request_id,
                    connection_id,
                    statement_id,
                    &query,
                    max_rows,
                    max_bytes,
                )
            }
            request::Body::ExecDirect(ExecDirectRequest {
                connection_id,
                statement_id,
                query,
                max_rows,
                max_bytes,
                ..
            }) => {
                if let Err((state, message)) = self.require_open(connection_id) {
                    return self.error(request_id, state, message, connection_id);
                }
                if result::result(&query).is_none() {
                    return self.error(request_id, "42000", "unknown query", connection_id);
                }
                self.first_page(
                    request_id,
                    connection_id,
                    statement_id,
                    &query,
                    max_rows,
                    max_bytes,
                )
            }
            request::Body::Fetch(FetchRequest {
                connection_id,
                statement_id,
                max_rows,
                max_bytes,
                ..
            }) => {
                if let Err((state, message)) = self.require_open(connection_id) {
                    return self.error(request_id, state, message, connection_id);
                }
                if self.mode == Mode::BenchFloor {
                    // The null control has no cursor, so a fetch is the same
                    // empty success.
                    return self.ok(request_id, connection_id);
                }
                let Some(cursor) = self.cursors.get_mut(&(connection_id, statement_id)) else {
                    return self.error(request_id, "HY010", "no cursor", connection_id);
                };
                let page_size = Self::page_size(max_rows);
                let Some((page, next_row)) = result::page_at(
                    &cursor.query,
                    cursor.next_row,
                    page_size,
                    max_bytes,
                    self.scan_rows,
                ) else {
                    return self.error(request_id, "42000", "unknown query", connection_id);
                };
                cursor.next_row = next_row;
                operation_reply(
                    request_id,
                    OperationStatus::Success,
                    "",
                    "",
                    connection_id,
                    None,
                    Some(page),
                )
            }
            request::Body::FreeStmt(FreeStmtRequest {
                connection_id,
                statement_id,
            }) => {
                if let Err((state, message)) = self.require_open(connection_id) {
                    return self.error(request_id, state, message, connection_id);
                }
                self.prepared.remove(&(connection_id, statement_id));
                self.cursors.remove(&(connection_id, statement_id));
                self.ok(request_id, connection_id)
            }
            request::Body::FreeCursor(FreeCursorRequest {
                connection_id,
                statement_id,
            }) => {
                if let Err((state, message)) = self.require_open(connection_id) {
                    return self.error(request_id, state, message, connection_id);
                }
                self.cursors.remove(&(connection_id, statement_id));
                self.ok(request_id, connection_id)
            }
            request::Body::GetInfo(GetInfoRequest {
                connection_id,
                info_type,
            }) => {
                if let Err((state, message)) = self.require_open(connection_id) {
                    return self.error(request_id, state, message, connection_id);
                }
                if info_type == u32::from(SQL_DBMS_NAME) {
                    SessionReply {
                        response: response(
                            request_id,
                            response::Body::GetInfo(GetInfoResponse {
                                success: true,
                                sql_state: String::new(),
                                error_message: String::new(),
                                value: Some(flex_odbc_proto::get_info_response::Value::Text(
                                    "perf-mock".to_owned(),
                                )),
                                diagnostics: Vec::new(),
                            }),
                        ),
                        close: false,
                    }
                } else {
                    SessionReply {
                        response: response(
                            request_id,
                            response::Body::GetInfo(GetInfoResponse {
                                success: false,
                                sql_state: "HYC00".to_owned(),
                                error_message: "unsupported info type".to_owned(),
                                value: None,
                                diagnostics: Vec::new(),
                            }),
                        ),
                        close: false,
                    }
                }
            }
            request::Body::GetTables(GetTablesRequest {
                connection_id,
                statement_id,
                schema,
                max_rows,
                max_bytes,
                ..
            }) => {
                if let Err((state, message)) = self.require_open(connection_id) {
                    return self.error(request_id, state, message, connection_id);
                }
                if schema.as_deref() == Some("perf_bulk") {
                    let result = result::catalog_result();
                    let page_size = Self::page_size(max_rows);
                    let Some((page, next_row)) = result::page_at(
                        result::QUERY_BULK_CATALOG,
                        1,
                        page_size,
                        max_bytes,
                        self.scan_rows,
                    ) else {
                        return self.error(request_id, "42000", "unknown query", connection_id);
                    };
                    self.prepared.remove(&(connection_id, statement_id));
                    self.cursors.insert(
                        (connection_id, statement_id),
                        Cursor {
                            query: result::QUERY_BULK_CATALOG.to_owned(),
                            next_row,
                        },
                    );
                    return self.result_page(request_id, connection_id, result, page);
                }
                let (result, page) = result::catalog();
                self.prepared.remove(&(connection_id, statement_id));
                self.cursors.insert(
                    (connection_id, statement_id),
                    Cursor {
                        query: result::QUERY_ROW.to_owned(),
                        next_row: 2,
                    },
                );
                self.result_page(request_id, connection_id, result, page)
            }
            _ => self.error(request_id, "HYC00", "unsupported request", 0),
        }
    }
}

impl PerfSession {
    fn first_page(
        &mut self,
        request_id: u64,
        connection_id: u64,
        statement_id: u64,
        query: &str,
        max_rows: u32,
        max_bytes: u32,
    ) -> SessionReply {
        let page_size = Self::page_size(max_rows);
        let (result, page, next_row) = match self.mode {
            Mode::BenchFloor => return self.ok(request_id, connection_id),
            Mode::Bench => match self.bench_entry(query, page_size, max_bytes) {
                Some(entry) => entry,
                None => return self.error(request_id, "42000", "unknown query", connection_id),
            },
            Mode::Ok => {
                let Some(result) = result::result(query) else {
                    return self.error(request_id, "42000", "unknown query", connection_id);
                };
                let Some((page, next_row)) =
                    result::page_at(query, 1, page_size, max_bytes, self.scan_rows)
                else {
                    return self.error(request_id, "42000", "unknown query", connection_id);
                };
                (result, page, next_row)
            }
        };
        self.cursors.insert(
            (connection_id, statement_id),
            Cursor {
                query: query.to_owned(),
                next_row,
            },
        );
        self.result_page(request_id, connection_id, result, page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flex_odbc_proto::{
        AllocConnectRequest, AllocEnvRequest, ConnectRequest, ExecDirectRequest, ExecuteRequest,
        FetchRequest, FreeCursorRequest, FreeEnvRequest, FreeStmtRequest, GetInfoRequest,
        GetTablesRequest, HelloRequest, PrepareRequest, value,
    };

    fn kind(cell: &flex_odbc_proto::Cell) -> &value::Kind {
        cell.value
            .as_ref()
            .and_then(|value| value.kind.as_ref())
            .expect("a non-null cell value")
    }

    /// Assert one row against the deterministic all-family table.
    fn assert_deterministic_row(cells: &[flex_odbc_proto::Cell], i: u64) {
        let expected = format!("row-{i}");
        for column in [0, 1] {
            match kind(&cells[column]) {
                value::Kind::Text(text) => assert_eq!(text, &expected, "column {column}"),
                _ => panic!("column {column} is not text"),
            }
        }
        match kind(&cells[2]) {
            value::Kind::Bit(bit) => assert_eq!(*bit, i.is_multiple_of(2), "bit_col"),
            _ => panic!("column 2 is not bit"),
        }
        match kind(&cells[3]) {
            value::Kind::DecimalValue(decimal) => {
                assert_eq!(decimal.unscaled, (i % 1_000_000) as i64, "decimal_col");
                assert_eq!(decimal.scale, 2, "decimal_col scale");
            }
            _ => panic!("column 3 is not decimal"),
        }
        match kind(&cells[4]) {
            value::Kind::Integer(integer) => {
                assert_eq!(*integer, i as i64, "integer_col");
            }
            _ => panic!("column 4 is not integer"),
        }
        match kind(&cells[5]) {
            value::Kind::DoubleValue(double) => {
                assert_eq!(*double, i as f64 / 8.0, "double_col");
            }
            _ => panic!("column 5 is not double"),
        }
        match kind(&cells[6]) {
            value::Kind::Timestamp(timestamp) => {
                assert_eq!(timestamp.year, 2023, "timestamp year");
                assert_eq!(timestamp.month, 1, "timestamp month");
                assert_eq!(timestamp.day, 15, "timestamp day");
                assert_eq!(timestamp.hour, ((i / 3600) % 24) as u32, "timestamp hour");
                assert_eq!(timestamp.minute, ((i / 60) % 60) as u32, "timestamp minute");
                assert_eq!(timestamp.second, (i % 60) as u32, "timestamp second");
                assert_eq!(timestamp.nanosecond, 0, "timestamp nanosecond");
            }
            _ => panic!("column 6 is not a timestamp"),
        }
        match kind(&cells[7]) {
            value::Kind::Binary(bytes) => {
                assert_eq!(
                    bytes,
                    &[i as u8, (i >> 8) as u8, (i >> 16) as u8, (i >> 24) as u8],
                    "binary_col"
                );
            }
            _ => panic!("column 7 is not binary"),
        }
    }

    fn assert_bulk_row(cells: &[flex_odbc_proto::Cell], index: u64) {
        assert_eq!(cells.len(), 5, "bulk row {index} column count");
        for column in [0, 1, 4] {
            assert!(
                cells[column].null,
                "bulk row {index} column {column} is not NULL"
            );
        }
        match kind(&cells[2]) {
            value::Kind::Text(name) => {
                assert_eq!(name, &format!("perf_table_{index:04}"), "bulk row {index}");
            }
            _ => panic!("bulk row {index} TABLE_NAME is not text"),
        }
        match kind(&cells[3]) {
            value::Kind::Text(table_type) => {
                assert_eq!(table_type, "TABLE", "bulk row {index} TABLE_TYPE");
            }
            _ => panic!("bulk row {index} TABLE_TYPE is not text"),
        }
    }

    fn request(request_id: u64, body: request::Body) -> Request {
        Request {
            protocol_version: 1,
            request_id,
            body: Some(body),
        }
    }

    /// Call the handler with an untripped token, for a test that does not
    /// exercise cancellation.
    trait CallWithToken {
        fn call_with_token(&mut self, request: Request) -> SessionReply;
    }

    impl CallWithToken for PerfSession {
        fn call_with_token(&mut self, request: Request) -> SessionReply {
            SessionHandler::call(self, request, CancelToken::default())
        }
    }

    fn operation(reply: &SessionReply) -> &OperationResponse {
        match reply.response.body.as_ref().expect("a body") {
            response::Body::Operation(operation) => operation,
            other => panic!("expected an operation reply, got {other:?}"),
        }
    }

    fn connect(session: &mut PerfSession) -> u64 {
        let reply = session.call_with_token(request(
            1,
            request::Body::AllocConnect(AllocConnectRequest {}),
        ));
        let connection_id = operation(&reply).connection_id;
        let reply = session.call_with_token(request(
            2,
            request::Body::Connect(ConnectRequest {
                connection_string: "DSN=mock;".to_owned(),
                connection_id,
                auth: None,
            }),
        ));
        assert!(operation(&reply).success);
        connection_id
    }

    #[test]
    fn server_page_boundaries() {
        let mut session = PerfSession::new(1250);
        let connection_id = connect(&mut session);
        let reply = session.call_with_token(request(
            3,
            request::Body::ExecDirect(ExecDirectRequest {
                connection_id,
                statement_id: 1,
                query: result::QUERY_SCAN.to_owned(),
                max_rows: PAGE_SIZE as u32,
                ..ExecDirectRequest::default()
            }),
        ));
        let first = operation(&reply).page.clone().expect("page 1");
        assert_eq!(
            (first.first_row, first.row_count, first.has_more),
            (1, 500, true)
        );

        let reply = session.call_with_token(request(
            4,
            request::Body::Fetch(FetchRequest {
                connection_id,
                statement_id: 1,
                max_rows: PAGE_SIZE as u32,
                ..FetchRequest::default()
            }),
        ));
        let second = operation(&reply).page.clone().expect("page 2");
        assert_eq!(
            (second.first_row, second.row_count, second.has_more),
            (501, 500, true)
        );

        let reply = session.call_with_token(request(
            5,
            request::Body::Fetch(FetchRequest {
                connection_id,
                statement_id: 1,
                max_rows: PAGE_SIZE as u32,
                ..FetchRequest::default()
            }),
        ));
        let third = operation(&reply).page.clone().expect("page 3");
        assert_eq!(
            (third.first_row, third.row_count, third.has_more),
            (1001, 250, false)
        );

        // Row 1 and row 1250 are exactly the deterministic all-family values.
        assert_deterministic_row(&first.rows[0].cells, 1);
        assert_deterministic_row(&third.rows[249].cells, 1250);
    }

    #[test]
    fn server_bulk_catalog_pages() {
        let mut session = PerfSession::new(250);
        let connection_id = connect(&mut session);
        let reply = session.call_with_token(request(
            3,
            request::Body::GetTables(GetTablesRequest {
                connection_id,
                statement_id: 1,
                schema: Some("perf_bulk".to_owned()),
                max_rows: PAGE_SIZE as u32,
                ..GetTablesRequest::default()
            }),
        ));
        let op = operation(&reply);
        assert!(op.success, "{}", op.sql_state);
        assert_eq!(op.result.as_ref().expect("catalog result").columns.len(), 5);
        let first = op.page.as_ref().expect("page 1");
        assert_eq!(
            (first.first_row, first.row_count, first.has_more),
            (1, 500, true)
        );
        assert_eq!(first.rows.len(), 500);
        assert_bulk_row(&first.rows[0].cells, 1);
        assert_bulk_row(&first.rows[499].cells, 500);
        let cursor = session
            .cursors
            .get(&(connection_id, 1))
            .expect("bulk cursor");
        assert_eq!(cursor.query, result::QUERY_BULK_CATALOG);
        assert_eq!(cursor.next_row, 501);

        let reply = session.call_with_token(request(
            4,
            request::Body::Fetch(FetchRequest {
                connection_id,
                statement_id: 1,
                max_rows: PAGE_SIZE as u32,
                ..FetchRequest::default()
            }),
        ));
        let op = operation(&reply);
        assert!(op.success, "{}", op.sql_state);
        let second = op.page.as_ref().expect("page 2");
        assert_eq!(
            (second.first_row, second.row_count, second.has_more),
            (501, 500, false)
        );
        assert_eq!(second.rows.len(), 500);
        assert_bulk_row(&second.rows[0].cells, 501);
        assert_bulk_row(&second.rows[499].cells, 1000);
        assert_eq!(
            session
                .cursors
                .get(&(connection_id, 1))
                .expect("bulk cursor")
                .next_row,
            1001
        );

        // All-null filters still serve the one-row small catalog.
        let reply = session.call_with_token(request(
            5,
            request::Body::GetTables(GetTablesRequest {
                connection_id,
                statement_id: 2,
                max_rows: PAGE_SIZE as u32,
                ..GetTablesRequest::default()
            }),
        ));
        let op = operation(&reply);
        assert!(op.success, "{}", op.sql_state);
        let small = op.page.as_ref().expect("small catalog page");
        assert_eq!(
            (small.first_row, small.row_count, small.has_more),
            (1, 1, false)
        );
        match kind(&small.rows[0].cells[2]) {
            value::Kind::Text(name) => assert_eq!(name, "perf_table"),
            _ => panic!("small catalog TABLE_NAME is not text"),
        }
        match kind(&small.rows[0].cells[3]) {
            value::Kind::Text(table_type) => assert_eq!(table_type, "TABLE"),
            _ => panic!("small catalog TABLE_TYPE is not text"),
        }
        for column in [0, 1, 4] {
            assert!(
                small.rows[0].cells[column].null,
                "small catalog column {column}"
            );
        }
        assert_eq!(
            session
                .cursors
                .get(&(connection_id, 2))
                .expect("small catalog cursor")
                .next_row,
            2
        );
    }

    #[test]
    fn server_parameter_execute() {
        let mut session = PerfSession::new(250);
        let connection_id = connect(&mut session);
        let reply = session.call_with_token(request(
            3,
            request::Body::Prepare(PrepareRequest {
                connection_id,
                statement_id: 1,
                query: result::QUERY_SMALL_PARAM.to_owned(),
            }),
        ));
        assert!(operation(&reply).success, "prepare parameterized query");

        let parameter = flex_odbc_proto::Parameter {
            number: 1,
            sql_type: i32::from(flex_odbc::odbc::convert::types::SQL_INTEGER),
            value: Some(flex_odbc_proto::Cell {
                null: false,
                value: Some(flex_odbc_proto::Value {
                    kind: Some(value::Kind::Integer(1)),
                }),
            }),
            input_output_type: 0,
            ..Default::default()
        };
        for (request_id, parameters) in [(4, Vec::new()), (5, vec![parameter])] {
            let reply = session.call_with_token(request(
                request_id,
                request::Body::Execute(ExecuteRequest {
                    connection_id,
                    statement_id: 1,
                    max_rows: PAGE_SIZE as u32,
                    parameters,
                    ..ExecuteRequest::default()
                }),
            ));
            let op = operation(&reply);
            assert!(op.success, "{}", op.sql_state);
            let result = op.result.as_ref().expect("small result");
            assert_eq!(result.columns.len(), 1);
            assert_eq!(result.columns[0].name, "n");
            let page = op.page.as_ref().expect("small page");
            assert_eq!(
                (page.first_row, page.row_count, page.has_more),
                (1, 10, false)
            );
            assert_eq!(page.rows.len(), 10);
            for (index, row) in page.rows.iter().enumerate() {
                match kind(&row.cells[0]) {
                    value::Kind::Integer(value) => {
                        assert_eq!(*value, (index + 1) as i64, "row {}", index + 1);
                    }
                    _ => panic!("row {} is not an integer", index + 1),
                }
            }
        }

        // An unknown query is still 42000.
        let reply = session.call_with_token(request(
            6,
            request::Body::Prepare(PrepareRequest {
                connection_id,
                statement_id: 2,
                query: "select n from unknown".to_owned(),
            }),
        ));
        let op = operation(&reply);
        assert!(!op.success);
        assert_eq!(op.sql_state, "42000");
    }

    #[test]
    fn server_echoes_request_id() {
        let mut session = PerfSession::new(250);
        let connection_id = connect(&mut session);
        let cases: Vec<request::Body> = vec![
            request::Body::Hello(HelloRequest::default()),
            request::Body::AllocEnv(AllocEnvRequest {}),
            request::Body::AllocConnect(AllocConnectRequest {}),
            request::Body::Connect(ConnectRequest {
                connection_string: "DSN=mock;".to_owned(),
                connection_id,
                auth: None,
            }),
            request::Body::Prepare(PrepareRequest {
                connection_id,
                statement_id: 9,
                query: result::QUERY_SMALL.to_owned(),
            }),
            request::Body::Execute(ExecuteRequest {
                connection_id,
                statement_id: 9,
                max_rows: PAGE_SIZE as u32,
                ..ExecuteRequest::default()
            }),
            request::Body::ExecDirect(ExecDirectRequest {
                connection_id,
                statement_id: 10,
                query: result::QUERY_SMALL.to_owned(),
                max_rows: PAGE_SIZE as u32,
                ..ExecDirectRequest::default()
            }),
            request::Body::Fetch(FetchRequest {
                connection_id,
                statement_id: 9,
                max_rows: PAGE_SIZE as u32,
                ..FetchRequest::default()
            }),
            request::Body::FreeStmt(FreeStmtRequest {
                connection_id,
                statement_id: 10,
            }),
            request::Body::FreeCursor(FreeCursorRequest {
                connection_id,
                statement_id: 9,
            }),
            request::Body::GetInfo(GetInfoRequest {
                connection_id,
                info_type: u32::from(SQL_DBMS_NAME),
            }),
            request::Body::GetTables(GetTablesRequest {
                connection_id,
                statement_id: 11,
                max_rows: PAGE_SIZE as u32,
                ..GetTablesRequest::default()
            }),
            request::Body::FreeEnv(FreeEnvRequest {}),
        ];

        for (index, body) in cases.into_iter().enumerate() {
            let request_id = 100 + index as u64;
            let reply = session.call_with_token(request(request_id, body));
            assert_eq!(reply.response.request_id, request_id);
            assert_eq!(reply.response.protocol_version, 1);
        }
    }

    fn connected(mode: Mode) -> (PerfSession, u64) {
        let mut session = PerfSession::with_mode(250, mode);
        let connection_id = connect(&mut session);
        (session, connection_id)
    }

    fn exec_direct(
        session: &mut PerfSession,
        connection_id: u64,
        statement_id: u64,
        query: &str,
        request_id: u64,
    ) -> SessionReply {
        session.call_with_token(request(
            request_id,
            request::Body::ExecDirect(ExecDirectRequest {
                connection_id,
                statement_id,
                query: query.to_owned(),
                max_rows: PAGE_SIZE as u32,
                ..ExecDirectRequest::default()
            }),
        ))
    }

    fn fetch(
        session: &mut PerfSession,
        connection_id: u64,
        statement_id: u64,
        request_id: u64,
    ) -> SessionReply {
        session.call_with_token(request(
            request_id,
            request::Body::Fetch(FetchRequest {
                connection_id,
                statement_id,
                max_rows: PAGE_SIZE as u32,
                ..FetchRequest::default()
            }),
        ))
    }

    /// `bench` replies equal `ok` replies field for field for every query
    /// family, including the scan's first page and its later fetch pages.
    #[test]
    fn mock_bench_server_parity() {
        let (mut ok_session, ok_connection) = connected(Mode::Ok);
        let (mut bench_session, bench_connection) = connected(Mode::Bench);

        for (index, query) in [result::QUERY_SMALL, result::QUERY_ROW, result::QUERY_SCAN]
            .iter()
            .enumerate()
        {
            let statement_id = index as u64 + 1;
            let ok_reply = exec_direct(&mut ok_session, ok_connection, statement_id, query, 10);
            let bench_reply = exec_direct(
                &mut bench_session,
                bench_connection,
                statement_id,
                query,
                10,
            );
            assert_eq!(
                operation(&ok_reply),
                operation(&bench_reply),
                "exec_direct parity for {query}"
            );
        }

        let statement_id = 4;
        let ok_first = exec_direct(
            &mut ok_session,
            ok_connection,
            statement_id,
            result::QUERY_SCAN,
            20,
        );
        let bench_first = exec_direct(
            &mut bench_session,
            bench_connection,
            statement_id,
            result::QUERY_SCAN,
            20,
        );
        assert_eq!(
            operation(&ok_first).page,
            operation(&bench_first).page,
            "scan first page"
        );
        for step in 0..2 {
            let ok_page = fetch(&mut ok_session, ok_connection, statement_id, 30 + step);
            let bench_page = fetch(
                &mut bench_session,
                bench_connection,
                statement_id,
                30 + step,
            );
            assert_eq!(
                operation(&ok_page).page,
                operation(&bench_page).page,
                "scan fetch {step}"
            );
        }
    }

    /// `bench-floor` answers every query-execution request with an empty
    /// success, while the catalog and info replies are unchanged.
    #[test]
    fn mock_bench_server_floor_empty() {
        let (mut session, connection_id) = connected(Mode::BenchFloor);

        let reply = exec_direct(&mut session, connection_id, 1, result::QUERY_SMALL, 10);
        let empty = operation(&reply);
        assert!(empty.success);
        assert!(empty.result.is_none(), "floor exec_direct result");
        assert!(empty.page.is_none(), "floor exec_direct page");

        let reply = session.call_with_token(request(
            11,
            request::Body::Prepare(PrepareRequest {
                connection_id,
                statement_id: 2,
                query: result::QUERY_SMALL.to_owned(),
            }),
        ));
        assert!(operation(&reply).result.is_none(), "floor prepare result");
        let reply = session.call_with_token(request(
            12,
            request::Body::Execute(ExecuteRequest {
                connection_id,
                statement_id: 2,
                max_rows: PAGE_SIZE as u32,
                ..ExecuteRequest::default()
            }),
        ));
        let empty = operation(&reply);
        assert!(empty.success);
        assert!(empty.result.is_none(), "floor execute result");
        assert!(empty.page.is_none(), "floor execute page");

        let reply = session.call_with_token(request(
            13,
            request::Body::GetTables(GetTablesRequest {
                connection_id,
                statement_id: 3,
                max_rows: PAGE_SIZE as u32,
                ..GetTablesRequest::default()
            }),
        ));
        let catalog = operation(&reply);
        assert!(catalog.success);
        assert!(catalog.result.is_some(), "catalog result");
        assert!(catalog.page.is_some(), "catalog page");

        let reply = session.call_with_token(request(
            14,
            request::Body::GetInfo(GetInfoRequest {
                connection_id,
                info_type: u32::from(SQL_DBMS_NAME),
            }),
        ));
        match reply.response.body.as_ref().expect("a body") {
            response::Body::GetInfo(info) => {
                assert!(info.success);
                assert!(matches!(
                    info.value,
                    Some(flex_odbc_proto::get_info_response::Value::Text(ref text))
                        if text == "perf-mock"
                ));
            }
            other => panic!("expected a get_info reply, got {other:?}"),
        }
    }

    /// Two identical `bench` executes build the cached entry once.
    #[test]
    fn mock_bench_server_builds_once() {
        let (mut session, connection_id) = connected(Mode::Bench);
        let first = exec_direct(&mut session, connection_id, 1, result::QUERY_SCAN, 10);
        let second = exec_direct(&mut session, connection_id, 1, result::QUERY_SCAN, 11);
        assert_eq!(session.bench_builds, 1, "one build for a repeated key");
        assert_eq!(operation(&first), operation(&second));
    }

    /// The PRF015 convert query serves one 500-row page and an empty next page,
    /// and the existing queries still answer.
    #[test]
    fn server_convert_query() {
        let mut session = PerfSession::new(0);
        let connection_id = connect(&mut session);

        let reply = exec_direct(&mut session, connection_id, 1, result::QUERY_CONVERT, 10);
        let executed = operation(&reply);
        assert!(executed.success, "convert exec_direct succeeds");
        let result = executed.result.as_ref().expect("convert result metadata");
        assert_eq!(result.columns.len(), 16);
        let page = executed.page.as_ref().expect("convert first page");
        assert_eq!(
            (page.first_row, page.row_count, page.has_more),
            (1, 500, false)
        );
        assert_eq!(page.rows.len(), 500);

        let reply = fetch(&mut session, connection_id, 1, 11);
        let page = operation(&reply).page.as_ref().expect("empty next page");
        assert_eq!(
            (page.first_row, page.row_count, page.has_more),
            (501, 0, false)
        );
        assert!(page.rows.is_empty());

        let reply = exec_direct(&mut session, connection_id, 2, result::QUERY_SMALL, 12);
        assert!(
            operation(&reply).success,
            "the existing queries still answer"
        );
        assert!(operation(&reply).result.is_some());
    }

    /// A session in the default `ok` mode keeps the page boundaries and the
    /// catalog and info replies.
    #[test]
    fn mock_bench_server_default_ok() {
        let mut session = PerfSession::new(1250);
        let connection_id = connect(&mut session);

        let reply = exec_direct(&mut session, connection_id, 1, result::QUERY_SCAN, 10);
        let first = operation(&reply).page.clone().expect("page 1");
        assert_eq!(
            (first.first_row, first.row_count, first.has_more),
            (1, 500, true)
        );
        let reply = fetch(&mut session, connection_id, 1, 11);
        let second = operation(&reply).page.clone().expect("page 2");
        assert_eq!(
            (second.first_row, second.row_count, second.has_more),
            (501, 500, true)
        );

        let reply = session.call_with_token(request(
            12,
            request::Body::GetTables(GetTablesRequest {
                connection_id,
                statement_id: 2,
                max_rows: PAGE_SIZE as u32,
                ..GetTablesRequest::default()
            }),
        ));
        assert!(operation(&reply).result.is_some());
        let reply = session.call_with_token(request(
            13,
            request::Body::GetInfo(GetInfoRequest {
                connection_id,
                info_type: u32::from(SQL_DBMS_NAME),
            }),
        ));
        assert!(matches!(
            reply.response.body.as_ref().expect("a body"),
            response::Body::GetInfo(info) if info.success
        ));
    }

    /// An unknown query is `42000` in both `ok` and `bench` modes, on
    /// `exec_direct`, `prepare`, a `fetch` whose cursor holds an unknown
    /// query, and `first_page` itself.
    #[test]
    fn server_unknown_query_42000() {
        const UNKNOWN: &str = "select n from unknown";
        for (label, mode) in [("ok", Mode::Ok), ("bench", Mode::Bench)] {
            let (mut session, connection_id) = connected(mode);

            let reply = exec_direct(&mut session, connection_id, 1, UNKNOWN, 10);
            let executed = operation(&reply);
            assert!(!executed.success, "exec_direct {label}");
            assert_eq!(executed.sql_state, "42000", "exec_direct {label}");

            let reply = session.call_with_token(request(
                11,
                request::Body::Prepare(PrepareRequest {
                    connection_id,
                    statement_id: 2,
                    query: UNKNOWN.to_owned(),
                }),
            ));
            let prepared = operation(&reply);
            assert!(!prepared.success, "prepare {label}");
            assert_eq!(prepared.sql_state, "42000", "prepare {label}");

            // `execute` replays a prepared query, so an unknown query reaches
            // the fetch path only through a cursor; insert one directly.
            session.cursors.insert(
                (connection_id, 3),
                Cursor {
                    query: UNKNOWN.to_owned(),
                    next_row: 1,
                },
            );
            let reply = fetch(&mut session, connection_id, 3, 12);
            let fetched = operation(&reply);
            assert!(!fetched.success, "fetch {label}");
            assert_eq!(fetched.sql_state, "42000", "fetch {label}");

            let reply = session.first_page(13, connection_id, 4, UNKNOWN, PAGE_SIZE as u32, 0);
            let first = operation(&reply);
            assert!(!first.success, "first_page {label}");
            assert_eq!(first.sql_state, "42000", "first_page {label}");
        }
    }

    /// `MOCK_SIDECAR_SCAN_ROWS` falls back to `SCAN_ROWS` when unset, empty,
    /// non-numeric, or zero, and accepts a positive integer otherwise.
    #[test]
    fn mock_scan_rows_mapping() {
        assert_eq!(scan_rows_from_env_value(None), SCAN_ROWS);
        assert_eq!(scan_rows_from_env_value(Some("")), SCAN_ROWS);
        assert_eq!(scan_rows_from_env_value(Some("abc")), SCAN_ROWS);
        assert_eq!(scan_rows_from_env_value(Some("-5")), SCAN_ROWS);
        assert_eq!(scan_rows_from_env_value(Some("0")), SCAN_ROWS);
        assert_eq!(scan_rows_from_env_value(Some("1")), 1);
        assert_eq!(scan_rows_from_env_value(Some("250")), 250);
    }
}
