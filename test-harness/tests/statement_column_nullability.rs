//! SDK conformance: the wire `Column.nullability` carriage.
//!
//! The mock emits the ODBC tri-state on every column and models one column
//! whose nullability the backend cannot determine; a gRPC stub supplies the
//! absent-field 0/1 fallback and a present value outside the three values.

#![allow(clippy::too_many_lines)]

use std::path::Path;

use flex_odbc_proto::{Column, OperationResponse, Page, Result as ResultMeta};
use flex_odbc_test_harness::grpc_conformance::{
    GrpcConfig, GrpcConfigOptions, GrpcServer, Pki, StubFactory, server_config,
};
use flex_odbc_test_harness::*;

const UNKNOWN_NULLABILITY_QUERY: &str = "select unknown_nullability from unknowns";
const TOKEN: &str = "nullability-token";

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

fn free_quietly(driver: &dyn DriverApi, handle_type: SQLSMALLINT, handle: SQLHANDLE) {
    if !handle.is_null() {
        let _ = driver.free_handle(handle_type, handle);
    }
}

/// An integer column with the given wire nullability.
fn integer_column(name: &str, nullable: bool, nullability: Option<i32>) -> Column {
    Column {
        name: name.to_owned(),
        type_code: 4,
        column_size: 10,
        decimal_digits: 0,
        nullable,
        nullability,
        detail: None,
    }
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

/// Read `SQL_DESC_NULLABLE` through the IRD handle's field and record readers.
fn ird_nullability(
    driver: &dyn DriverApi,
    stmt: SQLHANDLE,
    column: SQLSMALLINT,
) -> (SQLLEN, SQLSMALLINT) {
    let (return_code, ird) = driver.get_stmt_attr_handle(stmt, SQL_ATTR_IMP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS);
    let (return_code, field) =
        driver.get_desc_field_numeric(ird, column, SQL_DESC_NULLABLE as SQLSMALLINT);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut record: SQLSMALLINT = -1;
    assert_eq!(
        driver.get_desc_rec(
            ird,
            column,
            None,
            0,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(&mut record),
        ),
        SQL_SUCCESS
    );
    (field, record)
}

#[test]
fn mock_unknown_nullability_reaches_every_reader() {
    let _config = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);

    assert_eq!(
        exec_query(&driver, stmt, UNKNOWN_NULLABILITY_QUERY),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let (return_code, name, name_length, data_type, column_size, decimal_digits, nullable) =
        driver.describe_col(stmt, 1, 256, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(name.as_deref(), Some("unknown_nullability"));
    assert_eq!(name_length, 19);
    assert_eq!(
        (data_type, column_size, decimal_digits, nullable),
        (4, 10, 0, SQL_NULLABLE_UNKNOWN)
    );

    let (return_code, value) = driver.col_attribute_numeric(stmt, 1, SQL_DESC_NULLABLE);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(value, SQLLEN::from(SQL_NULLABLE_UNKNOWN));

    let (field, record) = ird_nullability(&driver, stmt, 1);
    assert_eq!(field, SQLLEN::from(SQL_NULLABLE_UNKNOWN));
    assert_eq!(record, SQL_NULLABLE_UNKNOWN);

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

#[test]
fn absent_nullability_derives_the_legacy_bool() {
    let pki = Pki::generate();
    let stub = StubFactory::exec_direct_operation(exec_direct_result(vec![
        integer_column("no_nulls", false, None),
        integer_column("nullable", true, None),
    ]));
    let server = GrpcServer::start(server_config(&pki, Some(TOKEN), None), stub);
    let _config = GrpcConfig::new(
        server.local_addr(),
        GrpcConfigOptions {
            ca_pem: &pki.server_cert,
            token: Some(TOKEN),
            client: None,
        },
    );
    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);

    assert_eq!(
        exec_query(&driver, stmt, "select 1"),
        SQL_SUCCESS,
        "{}",
        driver.diagnostics(SQL_HANDLE_STMT, stmt)
    );

    assert_eq!(driver.describe_col(stmt, 1, 256, false).6, 0);
    assert_eq!(driver.describe_col(stmt, 2, 256, false).6, 1);
    let (field, record) = ird_nullability(&driver, stmt, 1);
    assert_eq!((field, record), (0, 0));
    let (field, record) = ird_nullability(&driver, stmt, 2);
    assert_eq!((field, record), (1, 1));

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}

#[test]
fn invalid_nullability_is_a_malformed_reply() {
    let pki = Pki::generate();
    let stub = StubFactory::exec_direct_operation(exec_direct_result(vec![integer_column(
        "bad",
        true,
        Some(9),
    )]));
    let server = GrpcServer::start(server_config(&pki, Some(TOKEN), None), stub);
    let _config = GrpcConfig::new(
        server.local_addr(),
        GrpcConfigOptions {
            ca_pem: &pki.server_cert,
            token: Some(TOKEN),
            client: None,
        },
    );
    let driver = LibraryDriver::default();
    let (env, dbc) = allocate_and_connect(&driver);
    let stmt = allocate_stmt(&driver, dbc);

    assert_eq!(exec_query(&driver, stmt, "select 1"), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "invalid column nullability");

    // Neither a result set nor an IRD record was installed.
    assert_eq!(driver.num_result_cols(stmt).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "no result installed");

    free_quietly(&driver, SQL_HANDLE_STMT, stmt);
    free_quietly(&driver, SQL_HANDLE_DBC, dbc);
    free_quietly(&driver, SQL_HANDLE_ENV, env);
}
