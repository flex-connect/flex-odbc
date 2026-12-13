//! The hidden `--serve` mode: a perf-owned sidecar over `flex-odbc-server`.
//!
//! One session per accepted channel, one `SessionFactory` per process. It
//! answers the small protocol subset the benchmark drives; anything else is an
//! operation failure.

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
    AuthToken, ServerConfig, SessionFactory, SessionHandler, SessionReply, TlsIdentity,
};

use super::result::{self, PAGE_SIZE, SCAN_ROWS};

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
    };
    let bound = flex_odbc_server::bind(
        config,
        PerfFactory {
            scan_rows: SCAN_ROWS,
        },
    )
    .map_err(|error| error.to_string())?;
    eprintln!("grpc listening on {}", bound.local_addr());
    bound.serve_blocking().map_err(|error| error.to_string())
}

/// One session per accepted channel.
pub struct PerfFactory {
    scan_rows: usize,
}

impl SessionFactory for PerfFactory {
    type Session = PerfSession;

    fn create(&self) -> Result<Self::Session, String> {
        Ok(PerfSession::new(self.scan_rows))
    }
}

/// One statement's active cursor: its query and next page.
struct Cursor {
    query: String,
    next_page: u64,
}

/// Per-channel session state.
pub struct PerfSession {
    scan_rows: usize,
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
    pub fn new(scan_rows: usize) -> Self {
        Self {
            scan_rows,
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
}

impl SessionHandler for PerfSession {
    fn call(&mut self, request: Request) -> SessionReply {
        let Request {
            protocol_version,
            request_id,
            body,
        } = request;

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
                        supports_bookmarks: false,
                        supports_set_pos: false,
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
                self.prepared.insert((connection_id, statement_id), query);
                self.cursors.remove(&(connection_id, statement_id));
                operation_reply(
                    request_id,
                    OperationStatus::Success,
                    "",
                    "",
                    connection_id,
                    Some(result),
                    None,
                )
            }
            request::Body::Execute(ExecuteRequest {
                connection_id,
                statement_id,
                max_rows,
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
                self.first_page(request_id, connection_id, statement_id, &query, max_rows)
            }
            request::Body::ExecDirect(ExecDirectRequest {
                connection_id,
                statement_id,
                query,
                max_rows,
                ..
            }) => {
                if let Err((state, message)) = self.require_open(connection_id) {
                    return self.error(request_id, state, message, connection_id);
                }
                if result::result(&query).is_none() {
                    return self.error(request_id, "42000", "unknown query", connection_id);
                }
                self.first_page(request_id, connection_id, statement_id, &query, max_rows)
            }
            request::Body::Fetch(FetchRequest {
                connection_id,
                statement_id,
                max_rows,
                ..
            }) => {
                if let Err((state, message)) = self.require_open(connection_id) {
                    return self.error(request_id, state, message, connection_id);
                }
                let Some(cursor) = self.cursors.get_mut(&(connection_id, statement_id)) else {
                    return self.error(request_id, "HY010", "no cursor", connection_id);
                };
                let page_size = Self::page_size(max_rows);
                let page = result::page(&cursor.query, cursor.next_page, page_size, self.scan_rows)
                    .expect("a known query page");
                cursor.next_page += 1;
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
                            }),
                        ),
                        close: false,
                    }
                }
            }
            request::Body::GetTables(GetTablesRequest {
                connection_id,
                statement_id,
                ..
            }) => {
                if let Err((state, message)) = self.require_open(connection_id) {
                    return self.error(request_id, state, message, connection_id);
                }
                let (result, page) = result::catalog();
                self.prepared.remove(&(connection_id, statement_id));
                self.cursors.insert(
                    (connection_id, statement_id),
                    Cursor {
                        query: result::QUERY_ROW.to_owned(),
                        next_page: 2,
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
    ) -> SessionReply {
        let result = result::result(query).expect("a known query result");
        let page_size = Self::page_size(max_rows);
        let page =
            result::page(query, 1, page_size, self.scan_rows).expect("page 1 of a known query");
        self.cursors.insert(
            (connection_id, statement_id),
            Cursor {
                query: query.to_owned(),
                next_page: 2,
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
            value::Kind::Bit(bit) => assert_eq!(*bit, i % 2 == 0, "bit_col"),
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

    fn request(request_id: u64, body: request::Body) -> Request {
        Request {
            protocol_version: 1,
            request_id,
            body: Some(body),
        }
    }

    fn operation(reply: &SessionReply) -> &OperationResponse {
        match reply.response.body.as_ref().expect("a body") {
            response::Body::Operation(operation) => operation,
            other => panic!("expected an operation reply, got {other:?}"),
        }
    }

    fn connect(session: &mut PerfSession) -> u64 {
        let reply = session.call(request(
            1,
            request::Body::AllocConnect(AllocConnectRequest {}),
        ));
        let connection_id = operation(&reply).connection_id;
        let reply = session.call(request(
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
        let mut session = PerfSession::new(250);
        let connection_id = connect(&mut session);
        let reply = session.call(request(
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
            (1, 100, true)
        );

        let reply = session.call(request(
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
            (101, 100, true)
        );

        let reply = session.call(request(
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
            (201, 50, false)
        );

        // Row 1 and row 250 are exactly the deterministic all-family values.
        assert_deterministic_row(&first.rows[0].cells, 1);
        assert_deterministic_row(&third.rows[49].cells, 250);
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
            let reply = session.call(request(request_id, body));
            assert_eq!(reply.response.request_id, request_id);
            assert_eq!(reply.response.protocol_version, 1);
        }
    }
}
