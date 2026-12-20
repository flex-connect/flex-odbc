// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: datetime descriptor reporting on the implicit APD, ARD,
//! and IPD.
//!
//! `SQLBindParameter` and `SQLBindCol` record a datetime C or SQL type as the
//! verbose `SQL_DATETIME` family plus the concise type and the
//! `SQL_DESC_DATETIME_INTERVAL_CODE` subcode, for both the ODBC 3.x identifiers
//! (91/92/93) and the ODBC 2.x identifiers (9/10/11). `SQLGetDescField` and
//! `SQLGetDescRec` (ANSI and wide) report the same fields.

use std::ffi::c_void;

use flex_odbc::odbc::convert::types::{
    SQL_C_DATE, SQL_C_TIME, SQL_C_TIMESTAMP, SQL_C_TYPE_DATE, SQL_C_TYPE_TIME,
    SQL_C_TYPE_TIMESTAMP, SQL_CODE_DATE, SQL_CODE_TIME, SQL_CODE_TIMESTAMP, SQL_DATE, SQL_DATETIME,
    SQL_TIME, SQL_TIMESTAMP, SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP,
};
use flex_odbc_test_harness::*;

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

/// Allocate a statement on a connected connection.
fn statement() -> SQLHSTMT {
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc statement");
    stmt
}

/// Assert the datetime descriptor fields on record 1 through both the ANSI and
/// wide field and record entrypoints.
fn assert_datetime_record(
    desc: SQLHDESC,
    expected_concise: SQLSMALLINT,
    expected_code: SQLSMALLINT,
    expected_octet_length: Option<SQLLEN>,
    label: &str,
) {
    let expected_concise = SQLLEN::from(expected_concise);
    let expected_code_len = SQLLEN::from(expected_code);

    for (entrypoint, read) in [
        (
            "SQLGetDescField",
            get_desc_field_numeric as fn(SQLHDESC, SQLSMALLINT, SQLSMALLINT) -> (SQLRETURN, SQLLEN),
        ),
        ("SQLGetDescFieldW", get_desc_field_numeric_w),
    ] {
        assert_eq!(
            read(desc, 1, SQL_DESC_TYPE as SQLSMALLINT),
            (SQL_SUCCESS, SQLLEN::from(SQL_DATETIME)),
            "{label}: {entrypoint} SQL_DESC_TYPE"
        );
        assert_eq!(
            read(desc, 1, SQL_DESC_CONCISE_TYPE as SQLSMALLINT),
            (SQL_SUCCESS, expected_concise),
            "{label}: {entrypoint} SQL_DESC_CONCISE_TYPE"
        );
        assert_eq!(
            read(desc, 1, SQL_DESC_DATETIME_INTERVAL_CODE as SQLSMALLINT),
            (SQL_SUCCESS, expected_code_len),
            "{label}: {entrypoint} SQL_DESC_DATETIME_INTERVAL_CODE"
        );
        if let Some(octet_length) = expected_octet_length {
            assert_eq!(
                read(desc, 1, SQL_DESC_OCTET_LENGTH as SQLSMALLINT),
                (SQL_SUCCESS, octet_length),
                "{label}: {entrypoint} SQL_DESC_OCTET_LENGTH"
            );
        }
    }

    let mut name = [0u8; 32];
    let name_buffer_length = name.len() as SQLSMALLINT;
    let mut name_length: SQLSMALLINT = -1;
    let mut record_type: SQLSMALLINT = -1;
    let mut sub_type: SQLSMALLINT = -1;
    let mut length: SQLLEN = -1;
    let mut precision: SQLSMALLINT = -1;
    let mut scale: SQLSMALLINT = -1;
    let mut nullable: SQLSMALLINT = -1;
    assert_eq!(
        get_desc_rec(
            desc,
            1,
            Some(&mut name[..]),
            name_buffer_length,
            Some(&mut name_length),
            Some(&mut record_type),
            Some(&mut sub_type),
            Some(&mut length),
            Some(&mut precision),
            Some(&mut scale),
            Some(&mut nullable),
        ),
        SQL_SUCCESS,
        "{label}: SQLGetDescRec"
    );
    assert_eq!(record_type, SQL_DATETIME, "{label}: SQLGetDescRec TypePtr");
    assert_eq!(sub_type, expected_code, "{label}: SQLGetDescRec SubTypePtr");
    if let Some(octet_length) = expected_octet_length {
        assert_eq!(length, octet_length, "{label}: SQLGetDescRec LengthPtr");
    }

    let mut name_w = [0u16; 32];
    let name_w_buffer_length = name_w.len() as SQLSMALLINT;
    let mut name_length_w: SQLSMALLINT = -1;
    let mut record_type_w: SQLSMALLINT = -1;
    let mut sub_type_w: SQLSMALLINT = -1;
    let mut length_w: SQLLEN = -1;
    let mut precision_w: SQLSMALLINT = -1;
    let mut scale_w: SQLSMALLINT = -1;
    let mut nullable_w: SQLSMALLINT = -1;
    assert_eq!(
        get_desc_rec_w(
            desc,
            1,
            Some(&mut name_w[..]),
            name_w_buffer_length,
            Some(&mut name_length_w),
            Some(&mut record_type_w),
            Some(&mut sub_type_w),
            Some(&mut length_w),
            Some(&mut precision_w),
            Some(&mut scale_w),
            Some(&mut nullable_w),
        ),
        SQL_SUCCESS,
        "{label}: SQLGetDescRecW"
    );
    assert_eq!(
        record_type_w, SQL_DATETIME,
        "{label}: SQLGetDescRecW TypePtr"
    );
    assert_eq!(
        sub_type_w, expected_code,
        "{label}: SQLGetDescRecW SubTypePtr"
    );
    if let Some(octet_length) = expected_octet_length {
        assert_eq!(length_w, octet_length, "{label}: SQLGetDescRecW LengthPtr");
    }
}

#[test]
fn bind_parameter_apd_reports_datetime_descriptor_fields() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let (return_code, apd) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit APD");

    let mut data = [0u8; 16];
    let mut indicator: SQLLEN = 0;

    // (ValueType, ParameterType, ColumnSize, concise C type, subcode, octet length)
    let cases = [
        (
            SQL_C_TYPE_DATE,
            SQL_TYPE_DATE,
            10,
            SQL_C_TYPE_DATE,
            SQL_CODE_DATE,
            6,
        ),
        (
            SQL_C_TYPE_TIME,
            SQL_TYPE_TIME,
            8,
            SQL_C_TYPE_TIME,
            SQL_CODE_TIME,
            6,
        ),
        (
            SQL_C_TYPE_TIMESTAMP,
            SQL_TYPE_TIMESTAMP,
            23,
            SQL_C_TYPE_TIMESTAMP,
            SQL_CODE_TIMESTAMP,
            16,
        ),
        (SQL_C_DATE, SQL_TYPE_DATE, 10, SQL_C_DATE, SQL_CODE_DATE, 6),
        (SQL_C_TIME, SQL_TYPE_TIME, 8, SQL_C_TIME, SQL_CODE_TIME, 6),
        (
            SQL_C_TIMESTAMP,
            SQL_TYPE_TIMESTAMP,
            23,
            SQL_C_TIMESTAMP,
            SQL_CODE_TIMESTAMP,
            16,
        ),
    ];

    for (value_type, parameter_type, column_size, concise, code, octet_length) in cases {
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                value_type,
                parameter_type,
                column_size,
                0,
                data.as_mut_ptr().cast::<c_void>(),
                data.len() as SQLLEN,
                &mut indicator,
            ),
            SQL_SUCCESS,
            "bind ValueType {value_type}"
        );
        assert_datetime_record(
            apd,
            concise,
            code,
            Some(octet_length),
            &format!("APD ValueType {value_type}"),
        );
    }
}

#[test]
fn bind_col_ard_reports_datetime_descriptor_fields() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit ARD");

    let mut data = [0u8; 16];
    let mut indicator: SQLLEN = 0;

    // (TargetType, concise C type, subcode, octet length)
    let cases = [
        (SQL_C_TYPE_DATE, SQL_C_TYPE_DATE, SQL_CODE_DATE, 6),
        (SQL_C_TYPE_TIME, SQL_C_TYPE_TIME, SQL_CODE_TIME, 6),
        (
            SQL_C_TYPE_TIMESTAMP,
            SQL_C_TYPE_TIMESTAMP,
            SQL_CODE_TIMESTAMP,
            16,
        ),
        (SQL_C_DATE, SQL_C_DATE, SQL_CODE_DATE, 6),
        (SQL_C_TIME, SQL_C_TIME, SQL_CODE_TIME, 6),
        (SQL_C_TIMESTAMP, SQL_C_TIMESTAMP, SQL_CODE_TIMESTAMP, 16),
    ];

    for (target_type, concise, code, octet_length) in cases {
        assert_eq!(
            unsafe {
                SQLBindCol(
                    stmt,
                    1,
                    target_type,
                    data.as_mut_ptr().cast::<c_void>(),
                    data.len() as SQLLEN,
                    &mut indicator,
                )
            },
            SQL_SUCCESS,
            "bind TargetType {target_type}"
        );
        assert_datetime_record(
            ard,
            concise,
            code,
            Some(octet_length),
            &format!("ARD TargetType {target_type}"),
        );
    }
}

#[test]
fn bind_parameter_ipd_reports_datetime_descriptor_fields() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let (return_code, ipd) = get_stmt_attr_handle(stmt, SQL_ATTR_IMP_PARAM_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit IPD");

    let mut data = [0u8; 16];
    let mut indicator: SQLLEN = 0;

    // (ValueType, ParameterType, ColumnSize, concise SQL type, subcode)
    let cases = [
        (
            SQL_C_TYPE_DATE,
            SQL_TYPE_DATE,
            10,
            SQL_TYPE_DATE,
            SQL_CODE_DATE,
        ),
        (
            SQL_C_TYPE_TIME,
            SQL_TYPE_TIME,
            8,
            SQL_TYPE_TIME,
            SQL_CODE_TIME,
        ),
        (
            SQL_C_TYPE_TIMESTAMP,
            SQL_TYPE_TIMESTAMP,
            23,
            SQL_TYPE_TIMESTAMP,
            SQL_CODE_TIMESTAMP,
        ),
        (SQL_C_DATE, SQL_DATE, 10, SQL_DATE, SQL_CODE_DATE),
        (SQL_C_TIME, SQL_TIME, 8, SQL_TIME, SQL_CODE_TIME),
        (
            SQL_C_TIMESTAMP,
            SQL_TIMESTAMP,
            23,
            SQL_TIMESTAMP,
            SQL_CODE_TIMESTAMP,
        ),
    ];

    for (value_type, parameter_type, column_size, concise, code) in cases {
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                value_type,
                parameter_type,
                column_size,
                0,
                data.as_mut_ptr().cast::<c_void>(),
                data.len() as SQLLEN,
                &mut indicator,
            ),
            SQL_SUCCESS,
            "bind ParameterType {parameter_type}"
        );
        assert_datetime_record(
            ipd,
            concise,
            code,
            None,
            &format!("IPD ParameterType {parameter_type}"),
        );
    }

    // A negative DecimalDigits is HY104 for the time and timestamp types,
    // including the ODBC 2.x aliases SQL_TIME/SQL_TIMESTAMP.
    for (value_type, parameter_type) in [
        (SQL_C_TYPE_TIME, SQL_TYPE_TIME),
        (SQL_C_TYPE_TIMESTAMP, SQL_TYPE_TIMESTAMP),
        (SQL_C_TIME, SQL_TIME),
        (SQL_C_TIMESTAMP, SQL_TIMESTAMP),
    ] {
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT,
                value_type,
                parameter_type,
                8,
                -1,
                data.as_mut_ptr().cast::<c_void>(),
                data.len() as SQLLEN,
                &mut indicator,
            ),
            SQL_ERROR,
            "negative DecimalDigits for ParameterType {parameter_type}"
        );
        expect_sqlstate(
            SQL_HANDLE_STMT,
            stmt,
            "HY104",
            &format!("negative DecimalDigits for ParameterType {parameter_type}"),
        );
    }
}
