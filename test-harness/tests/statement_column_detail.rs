//! SDK conformance: the wire `Column.detail` carriage.
//!
//! The mock's default replies omit detail fields; a gRPC stub supplies detail
//! values, absent fields, and malformed replies. The host fallback is checked
//! against the Part 3 table of the phase-10 fixture.

#![allow(clippy::too_many_lines)]

use std::path::Path;
use std::sync::{Arc, Mutex};

use flex_odbc::odbc::convert::types::{
    SQL_BIT, SQL_GUID, SQL_INTEGER, SQL_TYPE_TIMESTAMP, SQL_VARCHAR,
};
use flex_odbc_proto::{
    AttributeResponse, Column, ColumnDetail, HelloResponse, OperationResponse, Page, Request,
    Response, Result as ResultMeta, request, response,
};
use flex_odbc_server::{CancelToken, SessionFactory, SessionHandler, SessionReply};
use flex_odbc_test_harness::grpc_conformance::{
    GrpcConfig, GrpcConfigOptions, GrpcServer, Pki, server_config,
};
use flex_odbc_test_harness::*;

const PROTOCOL_VERSION: u32 = 1;
const TOKEN: &str = "column-detail-token";

fn allocate_and_connect(driver: &dyn DriverApi) -> (SQLHANDLE, SQLHANDLE) {
    let (return_code, env) = driver.alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(
        driver.set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3 as SQLLEN),
        SQL_SUCCESS
    );
    let (return_code, dbc) = driver.alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut output = [0u8; 128];
    assert_eq!(
        driver.driver_connect(dbc, &mut input, &mut output).0,
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_DBC, dbc)
    );
    (env, dbc)
}

fn allocate_stmt(driver: &dyn DriverApi, dbc: SQLHANDLE) -> SQLHANDLE {
    let (return_code, stmt) = driver.alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    stmt
}

fn exec_query(driver: &dyn DriverApi, stmt: SQLHANDLE, sql: &str) -> SQLRETURN {
    let mut text = sql.as_bytes().to_vec();
    text.push(0);
    driver.exec_direct(stmt, Some(text.as_mut_slice()), SQL_NTS as SQLINTEGER)
}

fn prepare_query(driver: &dyn DriverApi, stmt: SQLHANDLE, sql: &str) -> SQLRETURN {
    let mut text = sql.as_bytes().to_vec();
    text.push(0);
    driver.prepare(stmt, Some(text.as_mut_slice()), SQL_NTS as SQLINTEGER)
}

fn free_quietly(driver: &dyn DriverApi, handle_type: SQLSMALLINT, handle: SQLHANDLE) {
    if !handle.is_null() {
        let _ = driver.free_handle(handle_type, handle);
    }
}

fn set_integer_attr(
    driver: &dyn DriverApi,
    stmt: SQLHANDLE,
    attribute: SQLINTEGER,
    value: isize,
) -> SQLRETURN {
    driver.set_stmt_attr(stmt, attribute, value as SQLPOINTER, 0)
}

/// A successful `exec_direct` reply carrying one page-less result.
fn exec_direct_result(columns: Vec<Column>) -> OperationResponse {
    OperationResponse {
        success: true,
        result: Some(ResultMeta { columns }),
        page: Some(Page::default()),
        ..Default::default()
    }
}

fn column_with_detail(name: &str, type_code: SQLSMALLINT, detail: Option<ColumnDetail>) -> Column {
    Column {
        name: name.to_owned(),
        type_code: i32::from(type_code),
        column_size: 10,
        decimal_digits: 0,
        nullable: true,
        nullability: Some(i32::from(SQL_NULLABLE)),
        detail,
    }
}

fn ird_handle(driver: &dyn DriverApi, stmt: SQLHANDLE) -> SQLHDESC {
    let (return_code, ird) = driver.get_stmt_attr_handle(stmt, SQL_ATTR_IMP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS);
    ird
}

fn operation_result_for(request: &Request, detail: Option<ColumnDetail>) -> OperationResponse {
    match &request.body {
        Some(
            request::Body::Prepare(_)
            | request::Body::Execute(_)
            | request::Body::ExecDirect(_)
            | request::Body::MoreResults(_)
            | request::Body::GetTables(_)
            | request::Body::GetColumns(_),
        ) => exec_direct_result(vec![column_with_detail("c", SQL_INTEGER, detail)]),
        _ => OperationResponse {
            success: true,
            ..Default::default()
        },
    }
}

type Reply = Arc<dyn Fn(&Request) -> OperationResponse + Send + Sync>;

struct DetailFactory {
    reply: Reply,
}

struct DetailSession {
    reply: Reply,
}

impl SessionFactory for DetailFactory {
    type Session = DetailSession;

    fn create(&self) -> Result<DetailSession, String> {
        Ok(DetailSession {
            reply: Arc::clone(&self.reply),
        })
    }
}

impl SessionHandler for DetailSession {
    fn call(&mut self, request: Request, _token: CancelToken) -> SessionReply {
        let call_is_free_env = matches!(request.body, Some(request::Body::FreeEnv(_)));
        let request_id = request.request_id;
        let body = match &request.body {
            Some(request::Body::Hello(_)) => response::Body::Hello(HelloResponse {
                version: PROTOCOL_VERSION,
                implementation: "detail-stub".to_owned(),
                supports_static_cursor: true,
                supports_bookmarks: true,
                ..Default::default()
            }),
            Some(request::Body::AllocConnect(_)) => response::Body::Operation(OperationResponse {
                success: true,
                connection_id: 1,
                ..Default::default()
            }),
            Some(request::Body::SetAttribute(_)) => response::Body::Attribute(AttributeResponse {
                success: true,
                ..Default::default()
            }),
            _ => response::Body::Operation((self.reply)(&request)),
        };
        SessionReply {
            response: Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(body),
            },
            close: call_is_free_env,
        }
    }
}

fn start_stub(
    reply: impl Fn(&Request) -> OperationResponse + Send + Sync + 'static,
) -> (GrpcServer, GrpcConfig) {
    let pki = Pki::generate();
    let factory = DetailFactory {
        reply: Arc::new(reply),
    };
    let server = GrpcServer::start(server_config(&pki, Some(TOKEN), None), factory);
    let config = GrpcConfig::new(
        server.local_addr(),
        GrpcConfigOptions {
            ca_pem: &pki.server_cert,
            token: Some(TOKEN),
            client: None,
        },
    );
    (server, config)
}

fn assert_character_field(
    driver: &dyn DriverApi,
    stmt: SQLHANDLE,
    ird: SQLHDESC,
    field: SQLUSMALLINT,
    expected: &str,
) {
    let wide_length = (expected.encode_utf16().count() * 2) as SQLINTEGER;
    let (return_code, text, length) = driver.col_attribute_character(stmt, 1, field, 128, false);
    assert_eq!(return_code, SQL_SUCCESS, "SQLColAttribute {field}");
    assert_eq!(text.as_deref(), Some(expected), "SQLColAttribute {field}");
    assert_eq!(length as usize, expected.len(), "SQLColAttribute {field}");

    let (return_code, text, length) = driver.col_attribute_character_w(stmt, 1, field, 128, false);
    assert_eq!(return_code, SQL_SUCCESS, "SQLColAttributeW {field}");
    assert_eq!(text.as_deref(), Some(expected), "SQLColAttributeW {field}");
    assert_eq!(
        length as usize, wide_length as usize,
        "SQLColAttributeW {field}"
    );

    let (return_code, text, length) =
        driver.get_desc_field_character(ird, 1, field as SQLSMALLINT, 128);
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetDescField {field}");
    assert_eq!(text.as_deref(), Some(expected), "SQLGetDescField {field}");
    assert_eq!(length as usize, expected.len(), "SQLGetDescField {field}");

    let (return_code, text, length) =
        driver.get_desc_field_character_w(ird, 1, field as SQLSMALLINT, 128, false);
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetDescFieldW {field}");
    assert_eq!(text.as_deref(), Some(expected), "SQLGetDescFieldW {field}");
    assert_eq!(length, wide_length, "SQLGetDescFieldW {field}");
}

fn assert_numeric_field(
    driver: &dyn DriverApi,
    stmt: SQLHANDLE,
    ird: SQLHDESC,
    field: SQLUSMALLINT,
    expected: SQLLEN,
) {
    let (return_code, value) = driver.col_attribute_numeric(stmt, 1, field);
    assert_eq!(return_code, SQL_SUCCESS, "SQLColAttribute {field}");
    assert_eq!(value, expected, "SQLColAttribute {field}");

    let (return_code, value) = driver.get_desc_field_numeric(ird, 1, field as SQLSMALLINT);
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetDescField {field}");
    assert_eq!(value, expected, "SQLGetDescField {field}");

    let (return_code, value) = driver.get_desc_field_numeric_w(ird, 1, field as SQLSMALLINT);
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetDescFieldW {field}");
    assert_eq!(value, expected, "SQLGetDescFieldW {field}");
}

fn ird_record(
    driver: &dyn DriverApi,
    ird: SQLHDESC,
    rec: SQLSMALLINT,
) -> (
    SQLRETURN,
    Vec<u8>,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLLEN,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLSMALLINT,
) {
    let mut name = [0u8; 128];
    let name_capacity = name.len() as SQLSMALLINT;
    let mut name_length: SQLSMALLINT = 0;
    let mut type_: SQLSMALLINT = 0;
    let mut sub_type: SQLSMALLINT = 0;
    let mut length: SQLLEN = 0;
    let mut precision: SQLSMALLINT = 0;
    let mut scale: SQLSMALLINT = 0;
    let mut nullable: SQLSMALLINT = 0;
    let return_code = driver.get_desc_rec(
        ird,
        rec,
        Some(&mut name),
        name_capacity,
        Some(&mut name_length),
        Some(&mut type_),
        Some(&mut sub_type),
        Some(&mut length),
        Some(&mut precision),
        Some(&mut scale),
        Some(&mut nullable),
    );
    (
        return_code,
        name.to_vec(),
        name_length,
        type_,
        sub_type,
        length,
        precision,
        scale,
        nullable,
    )
}

fn assert_no_result(driver: &dyn DriverApi, stmt: SQLHANDLE) {
    let (return_code, _) = driver.num_result_cols(stmt);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate_with(
        driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "no result installed",
    );
    let (return_code, ..) = driver.describe_col(stmt, 1, 64, false);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate_with(
        driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "describe col after malformed detail",
    );
}

fn expect_invalid_detail(driver: &dyn DriverApi, stmt: SQLHANDLE) {
    expect_sqlstate_with(
        driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY000",
        "malformed column detail",
    );
    let text = driver.diagnostics(SQL_HANDLE_STMT, stmt);
    assert!(
        text.contains("The sidecar returned an invalid column detail"),
        "missing malformed-detail message: {text}"
    );
}

/// The unchanged unprepared/idle IRD gate answers `SQL_NO_DATA`/`HY007` to
/// both descriptor readers.
fn assert_ird_gate_closed(driver: &dyn DriverApi, stmt: SQLHANDLE) {
    let ird = ird_handle(driver, stmt);
    let (return_code, _text, _length) =
        driver.get_desc_field_character(ird, 1, SQL_DESC_TYPE_NAME as SQLSMALLINT, 128);
    assert_eq!(return_code, SQL_NO_DATA, "SQLGetDescField IRD gate");
    expect_sqlstate_with(
        driver,
        SQL_HANDLE_STMT,
        stmt,
        "HY007",
        "SQLGetDescField unprepared IRD gate",
    );

    let mut nullable: SQLSMALLINT = -1;
    let return_code = driver.get_desc_rec(
        ird,
        1,
        None,
        0,
        None,
        None,
        None,
        None,
        None,
        None,
        Some(&mut nullable),
    );
    assert_eq!(return_code, SQL_NO_DATA, "SQLGetDescRec IRD gate");
    expect_sqlstate_with(
        driver,
        SQL_HANDLE_DESC,
        ird,
        "HY007",
        "SQLGetDescRec unprepared IRD gate",
    );
}

#[test]
fn mock_column_detail_reaches_col_attribute_and_get_desc_field() {
    let detail = ColumnDetail {
        type_name: Some("detail_type".to_owned()),
        local_type_name: Some("detail_local".to_owned()),
        base_catalog_name: Some("detail_catalog".to_owned()),
        base_schema_name: Some("detail_schema".to_owned()),
        base_table_name: Some("detail_table".to_owned()),
        base_column_name: Some("detail_column".to_owned()),
        updatable: Some(1),
        searchable: Some(3),
        case_sensitive: Some(true),
        auto_unique_value: Some(true),
        fixed_prec_scale: Some(true),
        unsigned: Some(true),
        num_prec_radix: Some(2),
    };
    let (server, _config) =
        start_stub(move |request| operation_result_for(request, Some(detail.clone())));
    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let ird = ird_handle(&driver, stmt);

    for (field, expected) in [
        (SQL_DESC_TYPE_NAME, "detail_type"),
        (SQL_DESC_LOCAL_TYPE_NAME, "detail_local"),
        (SQL_DESC_CATALOG_NAME, "detail_catalog"),
        (SQL_DESC_SCHEMA_NAME, "detail_schema"),
        (SQL_DESC_TABLE_NAME, "detail_table"),
        (SQL_DESC_BASE_TABLE_NAME, "detail_table"),
        (SQL_DESC_BASE_COLUMN_NAME, "detail_column"),
    ] {
        assert_character_field(&driver, stmt, ird, field, expected);
    }
    for (field, expected) in [
        (SQL_DESC_UPDATABLE, 1),
        (SQL_DESC_SEARCHABLE, 3),
        (SQL_DESC_CASE_SENSITIVE, 1),
        (SQL_DESC_AUTO_UNIQUE_VALUE, 1),
        (SQL_DESC_FIXED_PREC_SCALE, 1),
        (SQL_DESC_UNSIGNED, 1),
        (SQL_DESC_NUM_PREC_RADIX, 2),
    ] {
        assert_numeric_field(&driver, stmt, ird, field, expected);
    }

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
    drop(server);
}

#[test]
fn describe_col_and_get_desc_rec_ignore_column_detail() {
    let detail = ColumnDetail {
        type_name: Some("ignored_type".to_owned()),
        local_type_name: Some("ignored_local".to_owned()),
        base_catalog_name: Some("ignored_catalog".to_owned()),
        base_schema_name: Some("ignored_schema".to_owned()),
        base_table_name: Some("ignored_table".to_owned()),
        base_column_name: Some("ignored_column".to_owned()),
        updatable: Some(1),
        searchable: Some(1),
        case_sensitive: Some(true),
        auto_unique_value: Some(true),
        fixed_prec_scale: Some(true),
        unsigned: Some(true),
        num_prec_radix: Some(2),
    };
    let columns = vec![
        column_with_detail("c", SQL_INTEGER, None),
        column_with_detail("c", SQL_INTEGER, Some(detail)),
    ];
    let (server, _config) = start_stub(move |request| match &request.body {
        Some(request::Body::ExecDirect(_)) => exec_direct_result(columns.clone()),
        _ => OperationResponse {
            success: true,
            ..Default::default()
        },
    });
    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let ird = ird_handle(&driver, stmt);

    let plain = driver.describe_col(stmt, 1, 64, false);
    let detailed = driver.describe_col(stmt, 2, 64, false);
    assert_eq!(plain.0, SQL_SUCCESS);
    assert_eq!(plain, detailed);

    let plain_record = ird_record(&driver, ird, 1);
    let detailed_record = ird_record(&driver, ird, 2);
    assert_eq!(plain_record.0, SQL_SUCCESS);
    assert_eq!(plain_record, detailed_record);

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
    drop(server);
}

#[test]
fn absent_column_detail_derives_the_fallback() {
    let columns = vec![
        column_with_detail("guid", SQL_GUID, None),
        column_with_detail("stamp", SQL_TYPE_TIMESTAMP, None),
        column_with_detail("bit", SQL_BIT, None),
        column_with_detail("text", SQL_VARCHAR, None),
    ];
    let (server, _config) = start_stub(move |request| match &request.body {
        Some(request::Body::ExecDirect(_)) => exec_direct_result(columns.clone()),
        _ => OperationResponse {
            success: true,
            ..Default::default()
        },
    });
    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let text = |column, field| driver.col_attribute_character(stmt, column, field, 128, false);
    let numeric = |column, field| driver.col_attribute_numeric(stmt, column, field);

    assert_eq!(text(1, SQL_DESC_TYPE_NAME).1.as_deref(), Some(""));
    assert_eq!(text(1, SQL_DESC_LOCAL_TYPE_NAME).1.as_deref(), Some(""));
    assert_eq!(numeric(1, SQL_DESC_UPDATABLE), (SQL_SUCCESS, 2));
    assert_eq!(numeric(1, SQL_DESC_SEARCHABLE), (SQL_SUCCESS, 2));
    assert_eq!(numeric(1, SQL_DESC_UNSIGNED), (SQL_SUCCESS, 1));
    assert_eq!(numeric(1, SQL_DESC_NUM_PREC_RADIX), (SQL_SUCCESS, 0));

    assert_eq!(text(2, SQL_DESC_TYPE_NAME).1.as_deref(), Some("datetime"));
    assert_eq!(
        text(2, SQL_DESC_LOCAL_TYPE_NAME).1.as_deref(),
        Some("datetime")
    );
    assert_eq!(numeric(2, SQL_DESC_UPDATABLE), (SQL_SUCCESS, 2));
    assert_eq!(numeric(2, SQL_DESC_SEARCHABLE), (SQL_SUCCESS, 2));
    assert_eq!(numeric(2, SQL_DESC_UNSIGNED), (SQL_SUCCESS, 1));
    assert_eq!(numeric(2, SQL_DESC_NUM_PREC_RADIX), (SQL_SUCCESS, 0));

    assert_eq!(text(3, SQL_DESC_TYPE_NAME).1.as_deref(), Some("bit"));
    assert_eq!(text(3, SQL_DESC_LOCAL_TYPE_NAME).1.as_deref(), Some("bit"));
    assert_eq!(numeric(3, SQL_DESC_SEARCHABLE), (SQL_SUCCESS, 2));
    assert_eq!(numeric(3, SQL_DESC_UNSIGNED), (SQL_SUCCESS, 1));
    assert_eq!(numeric(3, SQL_DESC_NUM_PREC_RADIX), (SQL_SUCCESS, 10));

    assert_eq!(text(4, SQL_DESC_TYPE_NAME).1.as_deref(), Some("varchar"));
    assert_eq!(
        text(4, SQL_DESC_LOCAL_TYPE_NAME).1.as_deref(),
        Some("varchar")
    );
    assert_eq!(numeric(4, SQL_DESC_SEARCHABLE), (SQL_SUCCESS, 3));
    assert_eq!(numeric(4, SQL_DESC_UNSIGNED), (SQL_SUCCESS, 1));
    assert_eq!(numeric(4, SQL_DESC_NUM_PREC_RADIX), (SQL_SUCCESS, 0));

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
    drop(server);
}

#[test]
fn local_type_name_falls_back_to_supplied_type_name_then_type_name_of_type_code() {
    let columns = vec![
        column_with_detail(
            "supplied",
            SQL_INTEGER,
            Some(ColumnDetail {
                type_name: Some("supplied_type".to_owned()),
                ..Default::default()
            }),
        ),
        column_with_detail("code", SQL_VARCHAR, Some(ColumnDetail::default())),
        column_with_detail(
            "local",
            SQL_INTEGER,
            Some(ColumnDetail {
                type_name: Some("supplied_type".to_owned()),
                local_type_name: Some("local_supplied".to_owned()),
                ..Default::default()
            }),
        ),
    ];
    let (server, _config) = start_stub(move |request| match &request.body {
        Some(request::Body::ExecDirect(_)) => exec_direct_result(columns.clone()),
        _ => OperationResponse {
            success: true,
            ..Default::default()
        },
    });
    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );

    assert_eq!(
        driver
            .col_attribute_character(stmt, 1, SQL_DESC_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("supplied_type")
    );
    assert_eq!(
        driver
            .col_attribute_character(stmt, 1, SQL_DESC_LOCAL_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("supplied_type")
    );
    assert_eq!(
        driver
            .col_attribute_character(stmt, 2, SQL_DESC_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("varchar")
    );
    assert_eq!(
        driver
            .col_attribute_character(stmt, 2, SQL_DESC_LOCAL_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("varchar")
    );
    assert_eq!(
        driver
            .col_attribute_character(stmt, 3, SQL_DESC_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("supplied_type")
    );
    assert_eq!(
        driver
            .col_attribute_character(stmt, 3, SQL_DESC_LOCAL_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("local_supplied")
    );

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
    drop(server);
}

#[test]
fn supplied_type_name_overrides_guid_and_timestamp() {
    let columns = vec![
        column_with_detail(
            "guid",
            SQL_GUID,
            Some(ColumnDetail {
                type_name: Some("uniqueidentifier".to_owned()),
                ..Default::default()
            }),
        ),
        column_with_detail(
            "stamp",
            SQL_TYPE_TIMESTAMP,
            Some(ColumnDetail {
                type_name: Some("timestamp_custom".to_owned()),
                ..Default::default()
            }),
        ),
    ];
    let (server, _config) = start_stub(move |request| match &request.body {
        Some(request::Body::ExecDirect(_)) => exec_direct_result(columns.clone()),
        _ => OperationResponse {
            success: true,
            ..Default::default()
        },
    });
    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );

    assert_eq!(
        driver
            .col_attribute_character(stmt, 1, SQL_DESC_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("uniqueidentifier")
    );
    assert_eq!(
        driver
            .col_attribute_character(stmt, 1, SQL_DESC_LOCAL_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("uniqueidentifier")
    );
    assert_eq!(
        driver
            .col_attribute_character(stmt, 2, SQL_DESC_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("timestamp_custom")
    );
    assert_eq!(
        driver
            .col_attribute_character(stmt, 2, SQL_DESC_LOCAL_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("timestamp_custom")
    );

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
    drop(server);
}

#[test]
fn empty_string_detail_is_not_absent() {
    let columns = vec![
        column_with_detail(
            "empty",
            SQL_VARCHAR,
            Some(ColumnDetail {
                type_name: Some(String::new()),
                local_type_name: Some(String::new()),
                base_catalog_name: Some(String::new()),
                base_schema_name: Some(String::new()),
                base_table_name: Some(String::new()),
                base_column_name: Some(String::new()),
                updatable: Some(0),
                searchable: Some(0),
                case_sensitive: Some(false),
                auto_unique_value: Some(false),
                fixed_prec_scale: Some(false),
                unsigned: Some(false),
                num_prec_radix: Some(0),
            }),
        ),
        column_with_detail(
            "empty_local",
            SQL_INTEGER,
            Some(ColumnDetail {
                type_name: Some("supplied_type".to_owned()),
                local_type_name: Some(String::new()),
                ..Default::default()
            }),
        ),
    ];
    let (server, _config) = start_stub(move |request| match &request.body {
        Some(request::Body::ExecDirect(_)) => exec_direct_result(columns.clone()),
        _ => OperationResponse {
            success: true,
            ..Default::default()
        },
    });
    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );

    assert_eq!(
        driver
            .col_attribute_character(stmt, 1, SQL_DESC_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("")
    );
    assert_eq!(
        driver
            .col_attribute_character(stmt, 1, SQL_DESC_LOCAL_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("")
    );
    for field in [
        SQL_DESC_CATALOG_NAME,
        SQL_DESC_SCHEMA_NAME,
        SQL_DESC_TABLE_NAME,
        SQL_DESC_BASE_TABLE_NAME,
        SQL_DESC_BASE_COLUMN_NAME,
    ] {
        let (return_code, text, length) =
            driver.col_attribute_character(stmt, 1, field, 128, false);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(text.as_deref(), Some(""));
        assert_eq!(length, 0);
    }
    assert_eq!(
        driver.col_attribute_numeric(stmt, 1, SQL_DESC_UPDATABLE),
        (SQL_SUCCESS, 0)
    );
    assert_eq!(
        driver.col_attribute_numeric(stmt, 1, SQL_DESC_SEARCHABLE),
        (SQL_SUCCESS, 0)
    );
    assert_eq!(
        driver.col_attribute_numeric(stmt, 1, SQL_DESC_CASE_SENSITIVE),
        (SQL_SUCCESS, 0)
    );
    assert_eq!(
        driver.col_attribute_numeric(stmt, 1, SQL_DESC_AUTO_UNIQUE_VALUE),
        (SQL_SUCCESS, 0)
    );
    assert_eq!(
        driver.col_attribute_numeric(stmt, 1, SQL_DESC_FIXED_PREC_SCALE),
        (SQL_SUCCESS, 0)
    );
    assert_eq!(
        driver.col_attribute_numeric(stmt, 1, SQL_DESC_UNSIGNED),
        (SQL_SUCCESS, 0)
    );
    assert_eq!(
        driver.col_attribute_numeric(stmt, 1, SQL_DESC_NUM_PREC_RADIX),
        (SQL_SUCCESS, 0)
    );

    assert_eq!(
        driver
            .col_attribute_character(stmt, 2, SQL_DESC_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("supplied_type")
    );
    assert_eq!(
        driver
            .col_attribute_character(stmt, 2, SQL_DESC_LOCAL_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("")
    );

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
    drop(server);
}

#[test]
fn invalid_column_detail_is_a_malformed_reply() {
    let state = Arc::new(Mutex::new(None::<ColumnDetail>));
    let stub_state = Arc::clone(&state);
    let (server, _config) = start_stub(move |request| {
        let detail = stub_state.lock().expect("state").clone();
        operation_result_for(request, detail)
    });
    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_and_connect(&driver);

    let cases = [
        ColumnDetail {
            updatable: Some(3),
            ..Default::default()
        },
        ColumnDetail {
            searchable: Some(4),
            ..Default::default()
        },
        ColumnDetail {
            num_prec_radix: Some(5),
            ..Default::default()
        },
        ColumnDetail {
            num_prec_radix: Some(-1),
            ..Default::default()
        },
    ];

    for detail in cases {
        // SQLPrepare: malformed detail leaves an empty IRD and unprepared.
        *state.lock().expect("state") = Some(detail.clone());
        let stmt = allocate_stmt(&driver, dbc);
        assert_eq!(prepare_query(&driver, stmt, "select 1"), SQL_ERROR);
        expect_invalid_detail(&driver, stmt);
        assert_no_result(&driver, stmt);
        assert_ird_gate_closed(&driver, stmt);
        assert_eq!(driver.execute(stmt), SQL_ERROR);
        expect_sqlstate_with(
            &driver,
            SQL_HANDLE_STMT,
            stmt,
            "HY010",
            "execute after failed prepare",
        );
        free_quietly(&driver, SQL_HANDLE_STMT, stmt);

        // SQLExecDirect: malformed detail leaves no IRD.
        let stmt = allocate_stmt(&driver, dbc);
        assert_eq!(exec_query(&driver, stmt, "select 1"), SQL_ERROR);
        expect_invalid_detail(&driver, stmt);
        assert_no_result(&driver, stmt);
        assert_ird_gate_closed(&driver, stmt);
        free_quietly(&driver, SQL_HANDLE_STMT, stmt);

        // Sidecar-backed catalog replies: empty IRD and no result set.
        let stmt = allocate_stmt(&driver, dbc);
        assert_eq!(
            driver.tables(
                stmt,
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null()
            ),
            SQL_ERROR
        );
        expect_invalid_detail(&driver, stmt);
        assert_no_result(&driver, stmt);
        assert_ird_gate_closed(&driver, stmt);
        free_quietly(&driver, SQL_HANDLE_STMT, stmt);

        let stmt = allocate_stmt(&driver, dbc);
        assert_eq!(
            driver.columns(
                stmt,
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null()
            ),
            SQL_ERROR
        );
        expect_invalid_detail(&driver, stmt);
        assert_no_result(&driver, stmt);
        assert_ird_gate_closed(&driver, stmt);
        free_quietly(&driver, SQL_HANDLE_STMT, stmt);

        // SQLMoreResults: the current result is discarded per the next-result
        // rule.
        *state.lock().expect("state") = None;
        let stmt = allocate_stmt(&driver, dbc);
        assert_eq!(
            exec_query(&driver, stmt, "select 1"),
            SQL_SUCCESS,
            "{}",
            driver.diagnostics(SQL_HANDLE_STMT, stmt)
        );
        let ird = ird_handle(&driver, stmt);
        *state.lock().expect("state") = Some(detail);
        assert_eq!(driver.more_results(stmt), SQL_ERROR);
        expect_invalid_detail(&driver, stmt);
        // The statement stays executed with its prior IRD records preserved.
        let (return_code, text, length) =
            driver.get_desc_field_character(ird, 1, SQL_DESC_TYPE_NAME as SQLSMALLINT, 128);
        assert_eq!(
            return_code, SQL_SUCCESS,
            "prior IRD field after malformed more_results"
        );
        assert_eq!(text.as_deref(), Some("int"));
        assert_eq!(length, 3);
        let record = ird_record(&driver, ird, 1);
        assert_eq!(record.0, SQL_SUCCESS);
        assert_eq!(record.2, 1);
        assert_eq!(&record.1[..1], b"c");
        assert_eq!(driver.fetch(stmt), SQL_ERROR);
        expect_sqlstate_with(
            &driver,
            SQL_HANDLE_STMT,
            stmt,
            "24000",
            "fetch after malformed more_results",
        );
        free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    }

    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
    drop(server);
}

#[test]
fn column_zero_bookmark_uses_the_fallback() {
    let _config = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_and_connect(&driver);
    let query = "select customer_id from customers order by customer_id";

    for (mode, type_name, unsigned, radix) in
        [(SQL_UB_VARIABLE, "binary", 1, 0), (SQL_UB_ON, "int", 0, 10)]
    {
        let stmt = allocate_stmt(&driver, dbc);
        assert_eq!(
            set_integer_attr(&driver, stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
            SQL_SUCCESS
        );
        assert_eq!(
            set_integer_attr(&driver, stmt, SQL_ATTR_USE_BOOKMARKS, mode),
            SQL_SUCCESS
        );
        assert_eq!(
            exec_query(&driver, stmt, query),
            SQL_SUCCESS,
            "{}",
            driver.diagnostics(SQL_HANDLE_STMT, stmt)
        );

        assert_eq!(
            driver
                .col_attribute_character(stmt, 0, SQL_DESC_TYPE_NAME, 64, false)
                .1
                .as_deref(),
            Some(type_name)
        );
        assert_eq!(
            driver
                .col_attribute_character(stmt, 0, SQL_DESC_LOCAL_TYPE_NAME, 64, false)
                .1
                .as_deref(),
            Some(type_name)
        );
        assert_eq!(
            driver.col_attribute_numeric(stmt, 0, SQL_DESC_UPDATABLE),
            (SQL_SUCCESS, 2)
        );
        assert_eq!(
            driver.col_attribute_numeric(stmt, 0, SQL_DESC_SEARCHABLE),
            (SQL_SUCCESS, 2)
        );
        assert_eq!(
            driver.col_attribute_numeric(stmt, 0, SQL_DESC_UNSIGNED),
            (SQL_SUCCESS, unsigned)
        );
        assert_eq!(
            driver.col_attribute_numeric(stmt, 0, SQL_DESC_NUM_PREC_RADIX),
            (SQL_SUCCESS, radix)
        );
        free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    }

    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

#[test]
fn get_type_info_uses_the_fallback() {
    let _config = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(driver.get_type_info(stmt, 0), SQL_SUCCESS);

    assert_eq!(
        driver
            .col_attribute_character(stmt, 1, SQL_DESC_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("varchar")
    );
    assert_eq!(
        driver
            .col_attribute_character(stmt, 1, SQL_DESC_LOCAL_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("varchar")
    );
    assert_eq!(
        driver.col_attribute_numeric(stmt, 1, SQL_DESC_UPDATABLE),
        (SQL_SUCCESS, 2)
    );
    assert_eq!(
        driver.col_attribute_numeric(stmt, 1, SQL_DESC_SEARCHABLE),
        (SQL_SUCCESS, 3)
    );
    assert_eq!(
        driver.col_attribute_numeric(stmt, 1, SQL_DESC_UNSIGNED),
        (SQL_SUCCESS, 1)
    );
    assert_eq!(
        driver.col_attribute_numeric(stmt, 1, SQL_DESC_NUM_PREC_RADIX),
        (SQL_SUCCESS, 0)
    );
    assert_eq!(
        driver
            .col_attribute_character(stmt, 2, SQL_DESC_TYPE_NAME, 128, false)
            .1
            .as_deref(),
        Some("smallint")
    );
    assert_eq!(
        driver.col_attribute_numeric(stmt, 2, SQL_DESC_SEARCHABLE),
        (SQL_SUCCESS, 2)
    );
    assert_eq!(
        driver.col_attribute_numeric(stmt, 2, SQL_DESC_UNSIGNED),
        (SQL_SUCCESS, 0)
    );
    assert_eq!(
        driver.col_attribute_numeric(stmt, 2, SQL_DESC_NUM_PREC_RADIX),
        (SQL_SUCCESS, 10)
    );

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

#[test]
fn non_ascii_type_name_ansi_replaces_with_question_mark_and_wide_is_exact() {
    let detail = ColumnDetail {
        type_name: Some("a😀b".to_owned()),
        local_type_name: Some("l😀z".to_owned()),
        ..Default::default()
    };
    let (server, _config) =
        start_stub(move |request| operation_result_for(request, Some(detail.clone())));
    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let ird = ird_handle(&driver, stmt);

    for (field, wide) in [
        (SQL_DESC_TYPE_NAME, "a😀b"),
        (SQL_DESC_LOCAL_TYPE_NAME, "l😀z"),
    ] {
        let ansi = flex_odbc::platform::decode_ansi(&flex_odbc::platform::encode_ansi(wide));
        assert!(
            ansi.contains('?'),
            "the active code page must replace the unrepresentable character"
        );
        let wide_length = (wide.encode_utf16().count() * 2) as SQLSMALLINT;
        let (return_code, text, length) =
            driver.col_attribute_character(stmt, 1, field, 128, false);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(text.as_deref(), Some(ansi.as_str()));
        assert_eq!(length as usize, ansi.len());

        let (return_code, text, length) =
            driver.col_attribute_character_w(stmt, 1, field, 128, false);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(text.as_deref(), Some(wide));
        assert_eq!(length, wide_length);

        let (return_code, text, length) =
            driver.get_desc_field_character(ird, 1, field as SQLSMALLINT, 128);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(text.as_deref(), Some(ansi.as_str()));
        assert_eq!(length as usize, ansi.len());

        let (return_code, text, length) =
            driver.get_desc_field_character_w(ird, 1, field as SQLSMALLINT, 128, false);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(text.as_deref(), Some(wide));
        assert_eq!(length, SQLINTEGER::from(wide_length));
    }

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
    drop(server);
}

#[test]
fn wide_column_detail_uses_byte_lengths_and_pair_safe_truncation() {
    let detail = ColumnDetail {
        type_name: Some("a😀b".to_owned()),
        ..Default::default()
    };
    let (server, _config) =
        start_stub(move |request| operation_result_for(request, Some(detail.clone())));
    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);
    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let ird = ird_handle(&driver, stmt);

    let (return_code, text, length) =
        driver.col_attribute_character_w(stmt, 1, SQL_DESC_TYPE_NAME, 64, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("a😀b"));
    assert_eq!(length, 8);

    let (return_code, text, length) =
        driver.col_attribute_character_w(stmt, 1, SQL_DESC_TYPE_NAME, 6, false);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    assert_eq!(text.as_deref(), Some("a"));
    assert_eq!(length, 8);
    expect_sqlstate_with(&driver, SQL_HANDLE_STMT, stmt, "01004", "wide truncation");

    let (return_code, text, length) =
        driver.get_desc_field_character_w(ird, 1, SQL_DESC_TYPE_NAME as SQLSMALLINT, 64, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("a😀b"));
    assert_eq!(length, 8);

    let (return_code, text, length) =
        driver.get_desc_field_character_w(ird, 1, SQL_DESC_TYPE_NAME as SQLSMALLINT, 4, false);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    assert_eq!(text.as_deref(), Some("a"));
    assert_eq!(length, 8);

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
    drop(server);
}
