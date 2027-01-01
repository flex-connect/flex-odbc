// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: `SQLBindParameter` input conversions. The first group
//! covers character C data (`SQL_C_CHAR`, `SQL_C_WCHAR`) to exact numeric
//! (`SQL_DECIMAL`, `SQL_NUMERIC`) and timestamp (`SQL_TIMESTAMP`,
//! `SQL_TYPE_TIMESTAMP`) SQL targets. The frozen matrix group adds the
//! date/time targets (from character and temporal C sources, including the
//! ODBC 2.x identifiers), approximate-to-exact numeric, binary values, the GUID
//! and interval family boundaries, and the deferred/undefined precedence.
//!
//! The host converts the bound value in `SQLExecDirect`/`SQLExecute` before the
//! execute request is sent (ADR 0004 decision 3); the mocked sidecar observes only a
//! successfully converted value. The reference digest, the resolved conversion
//! rules, and the expected states are in
//! `docs/test-specs/phase-3/sql-bind-parameter.md`.

use std::ffi::c_void;

use flex_odbc_test_harness::*;
use flex_odbc_test_support::EnvGuard;

const SQL_C_CHAR: SQLSMALLINT = 1;
const SQL_C_WCHAR: SQLSMALLINT = -8;
const SQL_DECIMAL: SQLSMALLINT = 3;
const SQL_NUMERIC: SQLSMALLINT = 2;
const SQL_C_DEFAULT: SQLSMALLINT = 99;
const SQL_FLOAT: SQLSMALLINT = 6;
const SQL_INTERVAL_YEAR: SQLSMALLINT = 101;
const SQL_TIMESTAMP: SQLSMALLINT = 11;
const SQL_TYPE_TIMESTAMP: SQLSMALLINT = 93;
const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

// The remaining C and SQL identifiers the frozen matrix names. The ODBC 2.x
// and 3.x datetime identifiers share numeric values but are interpreted by
// argument position.
const SQL_CHAR: SQLSMALLINT = 1;
const SQL_VARCHAR: SQLSMALLINT = 12;
const SQL_WVARCHAR: SQLSMALLINT = -9;
const SQL_INTEGER: SQLSMALLINT = 4;
const SQL_SMALLINT: SQLSMALLINT = 5;
const SQL_BIT: SQLSMALLINT = -7;
const SQL_BINARY: SQLSMALLINT = -2;
const SQL_VARBINARY: SQLSMALLINT = -3;
const SQL_GUID: SQLSMALLINT = -11;
const SQL_INTERVAL_DAY: SQLSMALLINT = 103;
const SQL_DATE: SQLSMALLINT = 9;
const SQL_TIME: SQLSMALLINT = 10;
const SQL_TYPE_DATE: SQLSMALLINT = 91;
const SQL_TYPE_TIME: SQLSMALLINT = 92;
const SQL_C_TYPE_DATE: SQLSMALLINT = 91;
const SQL_C_TYPE_TIME: SQLSMALLINT = 92;
const SQL_C_TYPE_TIMESTAMP: SQLSMALLINT = 93;
const SQL_C_DATE: SQLSMALLINT = 9;
const SQL_C_TIME: SQLSMALLINT = 10;
const SQL_C_TIMESTAMP: SQLSMALLINT = 11;
const SQL_C_BINARY: SQLSMALLINT = -2;
const SQL_C_NUMERIC: SQLSMALLINT = 2;
const SQL_C_GUID: SQLSMALLINT = -11;
const SQL_C_DOUBLE: SQLSMALLINT = 8;

/// The spec's worked-example `SQLGUID` bytes: `Data1`..`Data3` little-endian
/// and `Data4` unchanged.
const GUID: [u8; 16] = [
    0xff, 0x19, 0x96, 0x6f, 0x86, 0x8b, 0x11, 0xd0, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9, 0x64, 0xff,
];

/// The 36-character uppercase canonical text of [`GUID`].
const GUID_TEXT: &str = "6F9619FF-8B86-D011-B42D-00C04FC964FF";
const SQL_C_FLOAT: SQLSMALLINT = 7;
const SQL_C_SLONG: SQLSMALLINT = -16;
const SQL_REAL: SQLSMALLINT = 7;
const SQL_INTERVAL_DAY_TO_SECOND: SQLSMALLINT = 110;
const SQL_C_INTERVAL_DAY_TO_SECOND: SQLSMALLINT = 110;
const SQL_C_INTERVAL_YEAR: SQLSMALLINT = 101;

// The ODBC 2.x numeric C identifiers share their values with the 2.x concise
// SQL types; the driver reads a value by argument position. The SQL targets
// below are the ones the 2.x numeric conformance cases bind to.
const SQL_C_LONG: SQLSMALLINT = 4;
const SQL_C_SHORT: SQLSMALLINT = 5;
const SQL_C_TINYINT: SQLSMALLINT = -6;
const SQL_BIGINT: SQLSMALLINT = -5;
const SQL_TINYINT: SQLSMALLINT = -6;
const SQL_DOUBLE: SQLSMALLINT = 8;
const SQL_INTERVAL_MONTH: SQLSMALLINT = 102;
const SQL_INTERVAL_HOUR: SQLSMALLINT = 104;

/// The mock's parameterized lookup shape.
const LOOKUP: &[u8] = b"select name from customers where customer_id = ?\0";

/// A one-row, one-column result that proves the converted parameter reached the
/// sidecar without asserting the value's rendering.
const NULLABLE: &[u8] = b"select cast(null as int) as nullable_value where 1 = ?\0";

/// A one-row probe whose marker is not the right operand of `1 = ?`, so a
/// parameter that renders as `0` is not mistaken for the mock's empty-result
/// `where 1 = 0` shape.
const ZERO_SAFE: &[u8] = b"select cast(null as int) as nullable_value where ? = 2\0";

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

/// A bound character buffer and its indicator, kept alive for the binding.
struct Param {
    buffer: Vec<u8>,
    indicator: SQLLEN,
    value_type: SQLSMALLINT,
}

impl Param {
    fn char(text: &str) -> Self {
        let mut buffer = text.as_bytes().to_vec();
        buffer.push(0);
        Self {
            buffer,
            indicator: text.len() as SQLLEN,
            value_type: SQL_C_CHAR,
        }
    }

    fn wide(text: &str) -> Self {
        let buffer: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        Self {
            indicator: buffer.len() as SQLLEN,
            buffer,
            value_type: SQL_C_WCHAR,
        }
    }

    fn double(value: f64) -> Self {
        Self {
            buffer: value.to_le_bytes().to_vec(),
            indicator: 8,
            value_type: SQL_C_DOUBLE,
        }
    }

    fn float(value: f32) -> Self {
        Self {
            buffer: value.to_le_bytes().to_vec(),
            indicator: 4,
            value_type: SQL_C_FLOAT,
        }
    }

    fn bind(
        &mut self,
        stmt: SQLHSTMT,
        parameter_type: SQLSMALLINT,
        column_size: SQLULEN,
        decimal_digits: SQLSMALLINT,
    ) -> SQLRETURN {
        let buffer_length = self.buffer.len() as SQLLEN;
        let pointer: *mut c_void = self.buffer.as_mut_ptr().cast();
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            self.value_type,
            parameter_type,
            column_size,
            decimal_digits,
            pointer,
            buffer_length,
            &mut self.indicator,
        )
    }
}

/// Fetch the single row and read its first column as text.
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

/// Assert a successful non-empty round trip and close the cursor.
fn assert_one_row(stmt: SQLHSTMT, context: &str) {
    assert_eq!(
        num_result_cols(stmt),
        (SQL_SUCCESS, 1),
        "{context}: result columns"
    );
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "{context}: fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1), "{context}: row count");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS, "{context}: close cursor");
}

/// Assert a successful, empty lookup round trip.
fn assert_no_row(stmt: SQLHSTMT, context: &str) {
    assert_eq!(
        num_result_cols(stmt),
        (SQL_SUCCESS, 1),
        "{context}: result columns"
    );
    assert_eq!(fetch(stmt), SQL_NO_DATA, "{context}: fetch");
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 0), "{context}: row count");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS, "{context}: close cursor");
}

/// Assert a conversion failure and that the rejected parameter never reached
/// the sidecar.
fn expect_rejected(
    config: &SidecarConfig,
    stmt: SQLHSTMT,
    query: &mut [u8],
    sqlstate: &str,
    context: &str,
) {
    let before = config.reported();
    assert_eq!(
        exec_direct(stmt, Some(query), NTS),
        SQL_ERROR,
        "{context}: return"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, sqlstate, context);
    assert_eq!(
        config.reported(),
        before,
        "{context}: a rejected parameter must not reach the sidecar"
    );
}

#[test]
fn bind_parameter_character_decimal_text_converts_at_the_bound_precision_and_scale() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // DECIMAL(6,2) holds 1234.56 exactly.
    let mut exact = Param::char("1234.56");
    assert_eq!(
        exact.bind(stmt, SQL_DECIMAL, 6, 2),
        SQL_SUCCESS,
        "bind decimal"
    );
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "decimal: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "decimal(6,2)");

    // SQL_NUMERIC shares the exact-numeric conversion path.
    let mut numeric = Param::char("-1234.56");
    assert_eq!(
        numeric.bind(stmt, SQL_NUMERIC, 6, 2),
        SQL_SUCCESS,
        "bind numeric"
    );
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "numeric: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "numeric(6,2)");

    // A value with no fractional digits is padded to the bound scale.
    let mut padded = Param::char("3");
    assert_eq!(
        padded.bind(stmt, SQL_DECIMAL, 3, 2),
        SQL_SUCCESS,
        "bind padded"
    );
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "scale padding: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "decimal(3,2) scale padding");

    // An approximate-numeric-literal is a valid numeric literal for an exact
    // target: 1.5E2 is 150.0 at the bound scale.
    let mut exponent = Param::char("1.5E2");
    assert_eq!(
        exponent.bind(stmt, SQL_DECIMAL, 4, 1),
        SQL_SUCCESS,
        "bind exponent"
    );
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exponent: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "exponent literal");

    // A scale-zero decimal renders as an integer the mock's lookup parses.
    let mut lookup = Param::char("3");
    assert_eq!(
        lookup.bind(stmt, SQL_DECIMAL, 1, 0),
        SQL_SUCCESS,
        "bind lookup"
    );
    let mut query = LOOKUP.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "lookup: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(first_text(stmt), "Carol");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
}

#[test]
fn bind_parameter_character_decimal_text_ignores_blanks_and_accepts_signs_and_the_decimal_point() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // Leading and trailing blanks are ignored for a numeric target.
    let mut blanked = Param::char(" 3 ");
    assert_eq!(
        blanked.bind(stmt, SQL_DECIMAL, 1, 0),
        SQL_SUCCESS,
        "bind blanks"
    );
    let mut query = LOOKUP.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "blanks: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(first_text(stmt), "Carol");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // An explicit plus sign is part of a signed numeric literal.
    let mut plus = Param::char("+3");
    assert_eq!(plus.bind(stmt, SQL_DECIMAL, 1, 0), SQL_SUCCESS, "bind plus");
    let mut query = LOOKUP.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "plus: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(first_text(stmt), "Carol");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A minus sign converts; the negative literal matches no customer id.
    let mut minus = Param::char("-3");
    assert_eq!(
        minus.bind(stmt, SQL_DECIMAL, 2, 0),
        SQL_SUCCESS,
        "bind minus"
    );
    let mut query = LOOKUP.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "minus: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_no_row(stmt, "negative decimal");

    // The exact-numeric grammar allows a leading period and a bare trailing
    // period.
    let mut leading_period = Param::char(".5");
    assert_eq!(
        leading_period.bind(stmt, SQL_DECIMAL, 1, 1),
        SQL_SUCCESS,
        "bind .5"
    );
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        ".5: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "leading period");

    let mut trailing_period = Param::char("5.");
    assert_eq!(
        trailing_period.bind(stmt, SQL_DECIMAL, 1, 0),
        SQL_SUCCESS,
        "bind 5."
    );
    let mut query = LOOKUP.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "5.: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(first_text(stmt), "Eve");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A sign and a decimal point combined.
    let mut signed = Param::char("+3.5");
    assert_eq!(
        signed.bind(stmt, SQL_DECIMAL, 2, 1),
        SQL_SUCCESS,
        "bind +3.5"
    );
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "+3.5: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "signed decimal");
}

#[test]
fn bind_parameter_character_decimal_text_with_fractional_digits_beyond_the_scale_is_22001() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The whole part fits DECIMAL(6,1); only the fractional digits are lost.
    let mut decimal = Param::char("1234.56");
    assert_eq!(
        decimal.bind(stmt, SQL_DECIMAL, 6, 1),
        SQL_SUCCESS,
        "bind decimal"
    );
    let mut query = NULLABLE.to_vec();
    expect_rejected(
        &config,
        stmt,
        query.as_mut_slice(),
        "22001",
        "decimal fractional truncation",
    );

    let mut numeric = Param::char("3.56");
    assert_eq!(
        numeric.bind(stmt, SQL_NUMERIC, 3, 1),
        SQL_SUCCESS,
        "bind numeric"
    );
    let mut query = NULLABLE.to_vec();
    expect_rejected(
        &config,
        stmt,
        query.as_mut_slice(),
        "22001",
        "numeric fractional truncation",
    );
}

#[test]
fn bind_parameter_character_decimal_text_losing_whole_digits_is_22001() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // Five whole digits cannot fit DECIMAL(4,0); the function-specific
    // character table puts whole-digit loss in the same 22001 state as
    // fractional truncation.
    let mut whole = Param::char("12345");
    assert_eq!(
        whole.bind(stmt, SQL_DECIMAL, 4, 0),
        SQL_SUCCESS,
        "bind whole digits"
    );
    let mut query = NULLABLE.to_vec();
    expect_rejected(
        &config,
        stmt,
        query.as_mut_slice(),
        "22001",
        "decimal whole-digit loss",
    );
}

#[test]
fn bind_parameter_character_decimal_text_outside_the_representable_range_is_22003() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // A 39-digit value is outside the target's representable numeric domain,
    // not merely a precision overflow.
    let mut overflow = Param::char("123456789012345678901234567890123456789");
    assert_eq!(
        overflow.bind(stmt, SQL_DECIMAL, 38, 0),
        SQL_SUCCESS,
        "bind overflow"
    );
    let mut query = NULLABLE.to_vec();
    expect_rejected(
        &config,
        stmt,
        query.as_mut_slice(),
        "22003",
        "decimal out of range",
    );
}

#[test]
fn bind_parameter_character_decimal_text_that_is_not_a_numeric_literal_is_22018() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    for (text, what) in [
        ("abc", "letters"),
        ("12x", "trailing character"),
        ("1.2.3", "second period"),
        ("1e", "missing exponent digits"),
        ("", "empty"),
        ("   ", "blanks"),
    ] {
        let mut param = Param::char(text);
        assert_eq!(
            param.bind(stmt, SQL_DECIMAL, 5, 2),
            SQL_SUCCESS,
            "bind {what}"
        );
        let mut query = NULLABLE.to_vec();
        expect_rejected(
            &config,
            stmt,
            query.as_mut_slice(),
            "22018",
            &format!("text {what} is not a numeric literal"),
        );
    }
}

#[test]
fn bind_parameter_character_timestamp_text_accepts_the_reference_literal_formats() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // ODBC-timestamp-literal without fractional seconds.
    let mut timestamp = Param::char("2024-02-29 10:30:00");
    assert_eq!(
        timestamp.bind(stmt, SQL_TYPE_TIMESTAMP, 19, 0),
        SQL_SUCCESS,
        "bind timestamp"
    );
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "timestamp: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "timestamp literal");

    // Fractional seconds at the bound precision.
    let mut fractional = Param::char("2024-02-29 10:30:00.123456");
    assert_eq!(
        fractional.bind(stmt, SQL_TYPE_TIMESTAMP, 26, 6),
        SQL_SUCCESS,
        "bind fractional"
    );
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "fractional: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "fractional timestamp");

    // A shorter fraction pads to the bound precision.
    let mut short = Param::char("2024-02-29 10:30:00.123");
    assert_eq!(
        short.bind(stmt, SQL_TYPE_TIMESTAMP, 23, 3),
        SQL_SUCCESS,
        "bind short fraction"
    );
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "short fraction: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "short fractional timestamp");

    // An ODBC-date-literal sets the time portion to zero.
    let mut date = Param::char("2024-02-29");
    assert_eq!(
        date.bind(stmt, SQL_TYPE_TIMESTAMP, 10, 0),
        SQL_SUCCESS,
        "bind date"
    );
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "date: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "date literal");

    // An ODBC-time-literal uses the current date; only the conversion is
    // asserted because the date is driver-defined.
    let mut time = Param::char("10:30:00");
    assert_eq!(
        time.bind(stmt, SQL_TYPE_TIMESTAMP, 8, 0),
        SQL_SUCCESS,
        "bind time"
    );
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "time: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "time literal");

    // Leading and trailing blanks are ignored for a timestamp target.
    let mut blanked = Param::char("  2024-02-29 10:30:00  ");
    assert_eq!(
        blanked.bind(stmt, SQL_TYPE_TIMESTAMP, 19, 0),
        SQL_SUCCESS,
        "bind blanks"
    );
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "timestamp blanks: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "timestamp blanks");

    // The ODBC 2.x concise identifier shares the path.
    let mut concise = Param::char("2024-02-29 10:30:00");
    assert_eq!(
        concise.bind(stmt, SQL_TIMESTAMP, 19, 0),
        SQL_SUCCESS,
        "bind concise timestamp"
    );
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "SQL_TIMESTAMP: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_TIMESTAMP literal");

    // A prepared statement reaches the same conversion through SQLExecute.
    let prepared = statement();
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        prepare(prepared, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, prepared)
    );
    let mut executed = Param::char("2024-02-29 10:30:00");
    assert_eq!(
        executed.bind(prepared, SQL_TYPE_TIMESTAMP, 19, 0),
        SQL_SUCCESS,
        "bind prepared timestamp"
    );
    assert_eq!(
        execute(prepared),
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, prepared)
    );
    assert_one_row(prepared, "prepared timestamp literal");
}

#[test]
fn bind_parameter_character_timestamp_fractional_seconds_beyond_the_precision_is_22008() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // Six fractional digits cannot fit a precision of three.
    let mut six = Param::char("2024-02-29 10:30:00.123456");
    assert_eq!(
        six.bind(stmt, SQL_TYPE_TIMESTAMP, 23, 3),
        SQL_SUCCESS,
        "bind six digits"
    );
    let mut query = NULLABLE.to_vec();
    expect_rejected(
        &config,
        stmt,
        query.as_mut_slice(),
        "22008",
        "fractional seconds truncated to three digits",
    );

    // A precision of zero cannot hold any fractional seconds.
    let mut one = Param::char("2024-02-29 10:30:00.1");
    assert_eq!(
        one.bind(stmt, SQL_TYPE_TIMESTAMP, 19, 0),
        SQL_SUCCESS,
        "bind one digit"
    );
    let mut query = NULLABLE.to_vec();
    expect_rejected(
        &config,
        stmt,
        query.as_mut_slice(),
        "22008",
        "fractional seconds truncated to zero digits",
    );

    // A timestamp-literal to a TIME target: the whole time fields are kept and
    // nonzero fractional seconds are the C to SQL: Character timestamp row's
    // truncation state.
    let mut time = Param::char("2024-02-29 10:30:00.1");
    assert_eq!(
        time.bind(stmt, SQL_TYPE_TIME, 8, 0),
        SQL_SUCCESS,
        "bind timestamp -> time"
    );
    let mut query = NULLABLE.to_vec();
    expect_rejected(
        &config,
        stmt,
        query.as_mut_slice(),
        "22008",
        "timestamp fractional seconds truncated to a TIME target",
    );
}

#[test]
fn bind_parameter_character_timestamp_text_with_an_invalid_format_or_calendar_is_22018() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    for (text, what) in [
        ("not-a-timestamp", "non-literal"),
        ("2024/02/29 10:30:00", "wrong date separator"),
        ("2024-02-29T10:30:00", "wrong timestamp separator"),
        ("2024-02-30 10:30:00", "day outside the month"),
        ("2024-13-01 00:00:00", "month outside the range"),
        ("2024-02-29 24:00:00", "hour outside the range"),
        ("2024-02-29 10:60:00", "minute outside the range"),
    ] {
        let mut param = Param::char(text);
        assert_eq!(
            param.bind(stmt, SQL_TYPE_TIMESTAMP, 19, 0),
            SQL_SUCCESS,
            "bind {what}"
        );
        let mut query = NULLABLE.to_vec();
        expect_rejected(
            &config,
            stmt,
            query.as_mut_slice(),
            "22018",
            &format!("timestamp {what}"),
        );
    }

    // The prepared path is the same conversion.
    let prepared = statement();
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        prepare(prepared, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, prepared)
    );
    let before = config.reported();
    let mut invalid = Param::char("2024-02-30 10:30:00");
    assert_eq!(
        invalid.bind(prepared, SQL_TYPE_TIMESTAMP, 19, 0),
        SQL_SUCCESS,
        "bind prepared invalid"
    );
    assert_eq!(execute(prepared), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        prepared,
        "22018",
        "prepared timestamp invalid calendar",
    );
    assert_eq!(
        config.reported(),
        before,
        "a rejected prepared parameter must not reach the sidecar"
    );
}

#[test]
fn bind_parameter_wide_character_decimal_and_timestamp_text_converts_like_sql_c_char() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // A wide decimal converts and renders as an integer the lookup parses.
    let mut wide_decimal = Param::wide("3");
    assert_eq!(
        wide_decimal.bind(stmt, SQL_DECIMAL, 1, 0),
        SQL_SUCCESS,
        "bind wide decimal"
    );
    let mut query = LOOKUP.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "wide decimal: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(first_text(stmt), "Carol");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A wide timestamp converts the same way.
    let mut wide_timestamp = Param::wide("2024-02-29 10:30:00");
    assert_eq!(
        wide_timestamp.bind(stmt, SQL_TYPE_TIMESTAMP, 19, 0),
        SQL_SUCCESS,
        "bind wide timestamp"
    );
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "wide timestamp: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "wide timestamp");

    // The wide error states are the narrow ones.
    let mut wide_fraction = Param::wide("3.56");
    assert_eq!(
        wide_fraction.bind(stmt, SQL_DECIMAL, 3, 1),
        SQL_SUCCESS,
        "bind wide fraction"
    );
    let mut query = NULLABLE.to_vec();
    expect_rejected(
        &config,
        stmt,
        query.as_mut_slice(),
        "22001",
        "wide decimal fractional truncation",
    );

    let mut wide_invalid = Param::wide("2024/02/29 10:30:00");
    assert_eq!(
        wide_invalid.bind(stmt, SQL_TYPE_TIMESTAMP, 19, 0),
        SQL_SUCCESS,
        "bind wide invalid"
    );
    let mut query = NULLABLE.to_vec();
    expect_rejected(
        &config,
        stmt,
        query.as_mut_slice(),
        "22018",
        "wide timestamp invalid format",
    );
}

// ---------------------------------------------------------------------------
// Frozen C-to-SQL input-conversion matrix (date/time targets, approximate to
// exact numeric, binary values, and the deferred/undefined precedence).
//
// The reference digest and the frozen rows are in
// `docs/test-specs/phase-3/sql-bind-parameter.md` under "Frozen C-to-SQL
// input-conversion matrix". These are direct SDK conformance tests: a success
// reaches the mock as a converted literal, and a rejected conversion sends no
// frame (the mock report file is unchanged).
// ---------------------------------------------------------------------------

/// The ODBC `DATE_STRUCT` layout (`um/sqltypes.h`): 6 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
struct DateStruct {
    year: i16,
    month: u16,
    day: u16,
}

/// The ODBC `TIME_STRUCT` layout (`um/sqltypes.h`): 6 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
struct TimeStruct {
    hour: u16,
    minute: u16,
    second: u16,
}

// The ODBC `SQL_NUMERIC_STRUCT` layout (`um/sqltypes.h`): 19 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
struct NumericStruct {
    precision: u8,
    scale: u8,
    sign: u8,
    val: [u8; 16],
}

/// The ODBC `TIMESTAMP_STRUCT` layout (`um/sqltypes.h`): 16 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
struct TimestampStruct {
    year: i16,
    month: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    fraction: u32,
}

// The fixed C structures are read at exactly the C sizes the reference names.
const _: () = {
    assert!(std::mem::size_of::<DateStruct>() == 6);
    assert!(std::mem::size_of::<TimeStruct>() == 6);
    assert!(std::mem::size_of::<TimestampStruct>() == 16);
    assert!(std::mem::size_of::<NumericStruct>() == 19);
};

/// A fixed-size datetime structure or binary C value and its indicator, kept
/// alive for the binding.
struct FixedParam {
    buffer: Vec<u8>,
    indicator: SQLLEN,
    value_type: SQLSMALLINT,
    /// Overrides the `BufferLength` the bind passes; `None` uses the buffer
    /// length.
    buffer_length: Option<SQLLEN>,
}

impl FixedParam {
    fn date(year: i16, month: u16, day: u16) -> Self {
        Self::from_struct(SQL_C_TYPE_DATE, &DateStruct { year, month, day })
    }

    fn time(hour: u16, minute: u16, second: u16) -> Self {
        Self::from_struct(
            SQL_C_TYPE_TIME,
            &TimeStruct {
                hour,
                minute,
                second,
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn timestamp(
        year: i16,
        month: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        fraction: u32,
    ) -> Self {
        Self::from_struct(
            SQL_C_TYPE_TIMESTAMP,
            &TimestampStruct {
                year,
                month,
                day,
                hour,
                minute,
                second,
                fraction,
            },
        )
    }

    fn binary(bytes: &[u8]) -> Self {
        Self::raw(SQL_C_BINARY, bytes)
    }

    /// A 16-byte `SQLGUID` for the spec's worked-example value.
    fn guid() -> Self {
        Self::raw(SQL_C_GUID, &GUID)
    }

    /// A 19-byte `SQL_NUMERIC_STRUCT` with the little-endian magnitude.
    fn numeric(precision: u8, scale: i8, sign: u8, magnitude: u128) -> Self {
        let mut value = NumericStruct {
            precision,
            scale: scale as u8,
            sign,
            val: [0u8; 16],
        };
        value.val.copy_from_slice(&magnitude.to_le_bytes());
        Self::from_struct(SQL_C_NUMERIC, &value)
    }

    /// A `SQL_C_NUMERIC` binding whose indicator is `SQL_NULL_DATA`; the value
    /// pointer is null.
    fn numeric_null() -> Self {
        Self {
            buffer: Vec::new(),
            indicator: SQL_NULL_DATA,
            value_type: SQL_C_NUMERIC,
            buffer_length: None,
        }
    }

    /// Replace the length indicator, keeping the same data buffer.
    fn with_indicator(mut self, indicator: SQLLEN) -> Self {
        self.indicator = indicator;
        self
    }

    /// Replace the `BufferLength` the bind passes, keeping the same data
    /// buffer.
    fn with_buffer_length(mut self, buffer_length: SQLLEN) -> Self {
        self.buffer_length = Some(buffer_length);
        self
    }

    fn raw(value_type: SQLSMALLINT, bytes: &[u8]) -> Self {
        Self {
            buffer: bytes.to_vec(),
            indicator: bytes.len() as SQLLEN,
            value_type,
            buffer_length: None,
        }
    }

    /// A 28-byte `SQL_INTERVAL_STRUCT`: a 4-byte little-endian interval type, a
    /// 2-byte little-endian sign, two bytes of padding, and the five 4-byte
    /// little-endian semantic slots (year/day, month/hour, minute, second,
    /// fraction).
    fn interval(value_type: SQLSMALLINT, sign: i16, slots: [u32; 5]) -> Self {
        let mut bytes = [0u8; 28];
        bytes[0..4].copy_from_slice(&u32::from(value_type as u16).to_le_bytes());
        bytes[4..6].copy_from_slice(&sign.to_le_bytes());
        for (index, slot) in slots.iter().enumerate() {
            let offset = 8 + index * 4;
            bytes[offset..offset + 4].copy_from_slice(&slot.to_le_bytes());
        }
        Self::raw(value_type, &bytes)
    }

    fn from_struct<T: Copy>(value_type: SQLSMALLINT, value: &T) -> Self {
        // SAFETY: the value is a plain-integer `repr(C)` structure, so its
        // bytes are readable for `size_of::<T>()`.
        let bytes = unsafe {
            std::slice::from_raw_parts((value as *const T).cast::<u8>(), std::mem::size_of::<T>())
        };
        Self {
            buffer: bytes.to_vec(),
            indicator: bytes.len() as SQLLEN,
            value_type,
            buffer_length: None,
        }
    }

    /// Reinterpret the same value under an ODBC 2.x C identifier.
    fn with_type(mut self, value_type: SQLSMALLINT) -> Self {
        self.value_type = value_type;
        self
    }

    fn bytes(&self) -> &[u8] {
        &self.buffer
    }

    fn bind(
        &mut self,
        stmt: SQLHSTMT,
        parameter_type: SQLSMALLINT,
        column_size: SQLULEN,
        decimal_digits: SQLSMALLINT,
    ) -> SQLRETURN {
        let buffer_length = self.buffer_length.unwrap_or(self.buffer.len() as SQLLEN);
        // A NULL parameter is bound with a null value pointer, as the
        // reference's SQL_NULL_DATA row describes.
        let pointer: *mut c_void = if self.indicator == SQL_NULL_DATA {
            std::ptr::null_mut()
        } else {
            self.buffer.as_mut_ptr().cast()
        };
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            self.value_type,
            parameter_type,
            column_size,
            decimal_digits,
            pointer,
            buffer_length,
            &mut self.indicator,
        )
    }
}

/// Execute the bound parameter against the mock's one-row shape and assert the
/// converted value reached the sidecar.
fn assert_bound_success(stmt: SQLHSTMT, context: &str) {
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "{context}: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, context);
}

/// Like [`assert_bound_success`], but the reference permits an optional
/// `SQL_SUCCESS_WITH_INFO`/`01S07` for fractional truncation.
fn assert_bound_success_or_warning(stmt: SQLHSTMT, context: &str) {
    let mut query = NULLABLE.to_vec();
    let return_code = exec_direct(stmt, Some(query.as_mut_slice()), NTS);
    assert!(
        return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
        "{context}: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    if return_code == SQL_SUCCESS_WITH_INFO {
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S07", context);
    }
    assert_one_row(stmt, context);
}

/// Execute the bound parameter and assert the conversion is rejected with
/// `sqlstate` and no frame reached the mock.
fn assert_bound_rejected(config: &SidecarConfig, stmt: SQLHSTMT, sqlstate: &str, context: &str) {
    let mut query = NULLABLE.to_vec();
    expect_rejected(config, stmt, query.as_mut_slice(), sqlstate, context);
}

#[test]
fn bind_parameter_character_text_converts_to_date_and_time_targets() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut date = Param::char("2024-02-29");
    assert_eq!(
        date.bind(stmt, SQL_TYPE_DATE, 10, 0),
        SQL_SUCCESS,
        "bind character date"
    );
    assert_bound_success(stmt, "SQL_C_CHAR -> SQL_TYPE_DATE");

    let mut time = Param::char("10:30:00");
    assert_eq!(
        time.bind(stmt, SQL_TYPE_TIME, 8, 0),
        SQL_SUCCESS,
        "bind character time"
    );
    assert_bound_success(stmt, "SQL_C_CHAR -> SQL_TYPE_TIME");

    // The ODBC 2.x concise SQL names share the target rows.
    let mut concise_date = Param::char("2024-02-29");
    assert_eq!(
        concise_date.bind(stmt, SQL_DATE, 10, 0),
        SQL_SUCCESS,
        "bind character concise date"
    );
    assert_bound_success(stmt, "SQL_C_CHAR -> SQL_DATE");

    let mut concise_time = Param::char("10:30:00");
    assert_eq!(
        concise_time.bind(stmt, SQL_TIME, 8, 0),
        SQL_SUCCESS,
        "bind character concise time"
    );
    assert_bound_success(stmt, "SQL_C_CHAR -> SQL_TIME");

    let mut wide_date = Param::wide("2024-02-29");
    assert_eq!(
        wide_date.bind(stmt, SQL_TYPE_DATE, 10, 0),
        SQL_SUCCESS,
        "bind wide character date"
    );
    assert_bound_success(stmt, "SQL_C_WCHAR -> SQL_TYPE_DATE");

    // The timestamp targets keep their existing conversion path.
    let mut timestamp = Param::char("2024-02-29 10:30:00");
    assert_eq!(
        timestamp.bind(stmt, SQL_TYPE_TIMESTAMP, 19, 0),
        SQL_SUCCESS,
        "bind character timestamp"
    );
    assert_bound_success(stmt, "SQL_C_CHAR -> SQL_TYPE_TIMESTAMP");

    let mut concise_timestamp = Param::char("2024-02-29 10:30:00");
    assert_eq!(
        concise_timestamp.bind(stmt, SQL_TIMESTAMP, 19, 0),
        SQL_SUCCESS,
        "bind character concise timestamp"
    );
    assert_bound_success(stmt, "SQL_C_CHAR -> SQL_TIMESTAMP");
}

#[test]
fn bind_parameter_character_date_and_time_text_with_invalid_values_is_22018() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    for (text, target, size, what) in [
        ("not-a-date", SQL_TYPE_DATE, 10, "date non-literal"),
        ("2024-02-30", SQL_TYPE_DATE, 10, "date invalid calendar"),
        ("2024-13-01", SQL_DATE, 10, "concise date invalid calendar"),
        ("not-a-time", SQL_TYPE_TIME, 8, "time non-literal"),
        ("10:60:00", SQL_TYPE_TIME, 8, "time invalid calendar"),
        ("25:00:00", SQL_TIME, 8, "concise time invalid hour"),
    ] {
        let mut param = Param::char(text);
        assert_eq!(
            param.bind(stmt, target, size, 0),
            SQL_SUCCESS,
            "bind {what}"
        );
        assert_bound_rejected(&config, stmt, "22018", &format!("character {what}"));
    }

    // The wide source shares the narrow states.
    let mut wide = Param::wide("2024-02-30");
    assert_eq!(
        wide.bind(stmt, SQL_TYPE_DATE, 10, 0),
        SQL_SUCCESS,
        "bind wide invalid calendar"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22018",
        "wide character invalid date calendar",
    );
}

#[test]
fn bind_parameter_character_time_literal_with_fraction_is_accepted() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The C to SQL: Character time row accepts a valid ODBC-time-literal
    // whatever its fractional seconds; the fraction is part of the literal, so
    // `hh:mm:ss.123456` is n/a for a TIME target at precision 3.
    let mut six = Param::char("10:30:00.123456");
    assert_eq!(
        six.bind(stmt, SQL_TYPE_TIME, 15, 3),
        SQL_SUCCESS,
        "bind six digits"
    );
    assert_bound_success(stmt, "time literal six fractional digits -> SQL_TYPE_TIME");

    // A precision of zero is still n/a: the time-literal row defines no
    // fraction-truncation state.
    let mut one = Param::char("10:30:00.1");
    assert_eq!(
        one.bind(stmt, SQL_TYPE_TIME, 8, 0),
        SQL_SUCCESS,
        "bind one digit"
    );
    assert_bound_success(stmt, "time literal one fractional digit -> SQL_TYPE_TIME");

    // The C to SQL: Character timestamp row lists a valid time literal as n/a;
    // its fractional seconds are not truncated for a TIMESTAMP target.
    let mut timestamp = Param::char("10:30:00.123456");
    assert_eq!(
        timestamp.bind(stmt, SQL_TYPE_TIMESTAMP, 23, 3),
        SQL_SUCCESS,
        "bind time literal -> timestamp"
    );
    assert_bound_success(
        stmt,
        "time literal six fractional digits -> SQL_TYPE_TIMESTAMP",
    );
}

#[test]
fn bind_parameter_character_timestamp_text_to_date_with_nonzero_time_is_22008() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The C to SQL: Character date row: a valid ODBC-timestamp-literal whose
    // time portion is nonzero is a datetime field overflow for a date target.
    let mut param = Param::char("2024-02-29 10:30:00");
    assert_eq!(
        param.bind(stmt, SQL_TYPE_DATE, 10, 0),
        SQL_SUCCESS,
        "bind timestamp text -> date"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22008",
        "timestamp text with nonzero time -> SQL_TYPE_DATE",
    );
}

#[test]
fn bind_parameter_character_date_text_longer_than_the_column_is_22001() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The C to SQL: Character datetime rows define only validity states, so
    // the over-length rule is the host's driver-defined right-truncation rule.
    let mut date = Param::char("2024-02-29");
    assert_eq!(
        date.bind(stmt, SQL_TYPE_DATE, 5, 0),
        SQL_SUCCESS,
        "bind short date column"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22001",
        "date text longer than the bound column",
    );

    let mut time = Param::char("10:30:00");
    assert_eq!(
        time.bind(stmt, SQL_TYPE_TIME, 4, 0),
        SQL_SUCCESS,
        "bind short time column"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22001",
        "time text longer than the bound column",
    );
}

#[test]
fn bind_parameter_temporal_structures_convert_to_temporal_and_character_targets() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut date = FixedParam::date(2024, 2, 29);
    assert_eq!(
        date.bind(stmt, SQL_TYPE_DATE, 10, 0),
        SQL_SUCCESS,
        "bind date -> date"
    );
    assert_bound_success(stmt, "SQL_C_TYPE_DATE -> SQL_TYPE_DATE");

    let mut date_timestamp = FixedParam::date(2024, 2, 29);
    assert_eq!(
        date_timestamp.bind(stmt, SQL_TYPE_TIMESTAMP, 23, 0),
        SQL_SUCCESS,
        "bind date -> timestamp"
    );
    assert_bound_success(stmt, "SQL_C_TYPE_DATE -> SQL_TYPE_TIMESTAMP");

    let mut time = FixedParam::time(10, 30, 0);
    assert_eq!(
        time.bind(stmt, SQL_TYPE_TIME, 8, 0),
        SQL_SUCCESS,
        "bind time -> time"
    );
    assert_bound_success(stmt, "SQL_C_TYPE_TIME -> SQL_TYPE_TIME");

    let mut time_timestamp = FixedParam::time(10, 30, 0);
    assert_eq!(
        time_timestamp.bind(stmt, SQL_TYPE_TIMESTAMP, 23, 0),
        SQL_SUCCESS,
        "bind time -> timestamp"
    );
    assert_bound_success(stmt, "SQL_C_TYPE_TIME -> SQL_TYPE_TIMESTAMP");

    let mut timestamp = FixedParam::timestamp(2024, 2, 29, 10, 30, 0, 0);
    assert_eq!(
        timestamp.bind(stmt, SQL_TYPE_TIMESTAMP, 23, 0),
        SQL_SUCCESS,
        "bind timestamp -> timestamp"
    );
    assert_bound_success(stmt, "SQL_C_TYPE_TIMESTAMP -> SQL_TYPE_TIMESTAMP");

    // A timestamp with zero time fields converts to a date.
    let mut timestamp_date = FixedParam::timestamp(2024, 2, 29, 0, 0, 0, 0);
    assert_eq!(
        timestamp_date.bind(stmt, SQL_TYPE_DATE, 10, 0),
        SQL_SUCCESS,
        "bind timestamp -> date"
    );
    assert_bound_success(stmt, "SQL_C_TYPE_TIMESTAMP -> SQL_TYPE_DATE");

    // A timestamp with zero fraction converts to a time; the date is ignored.
    let mut timestamp_time = FixedParam::timestamp(2024, 2, 29, 10, 30, 0, 0);
    assert_eq!(
        timestamp_time.bind(stmt, SQL_TYPE_TIME, 8, 0),
        SQL_SUCCESS,
        "bind timestamp -> time"
    );
    assert_bound_success(stmt, "SQL_C_TYPE_TIMESTAMP -> SQL_TYPE_TIME");

    let mut date_character = FixedParam::date(2024, 2, 29);
    assert_eq!(
        date_character.bind(stmt, SQL_CHAR, 10, 0),
        SQL_SUCCESS,
        "bind date -> character"
    );
    assert_bound_success(stmt, "SQL_C_TYPE_DATE -> SQL_CHAR");

    let mut time_character = FixedParam::time(10, 30, 0);
    assert_eq!(
        time_character.bind(stmt, SQL_CHAR, 8, 0),
        SQL_SUCCESS,
        "bind time -> character"
    );
    assert_bound_success(stmt, "SQL_C_TYPE_TIME -> SQL_CHAR");

    let mut timestamp_character = FixedParam::timestamp(2024, 2, 29, 10, 30, 0, 0);
    assert_eq!(
        timestamp_character.bind(stmt, SQL_CHAR, 19, 0),
        SQL_SUCCESS,
        "bind timestamp -> character"
    );
    assert_bound_success(stmt, "SQL_C_TYPE_TIMESTAMP -> SQL_CHAR");
}

#[test]
fn bind_parameter_odbc2_temporal_c_identifiers_share_the_temporal_rows() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // 9/10/11 are distinct values from 91/92/93 and must map to the same rows.
    let mut date = FixedParam::date(2024, 2, 29).with_type(SQL_C_DATE);
    assert_eq!(
        date.bind(stmt, SQL_TYPE_DATE, 10, 0),
        SQL_SUCCESS,
        "bind 2.x date -> date: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_bound_success(stmt, "SQL_C_DATE -> SQL_TYPE_DATE");

    let mut time = FixedParam::time(10, 30, 0).with_type(SQL_C_TIME);
    assert_eq!(
        time.bind(stmt, SQL_TYPE_TIME, 8, 0),
        SQL_SUCCESS,
        "bind 2.x time -> time"
    );
    assert_bound_success(stmt, "SQL_C_TIME -> SQL_TYPE_TIME");

    let mut timestamp = FixedParam::timestamp(2024, 2, 29, 10, 30, 0, 0).with_type(SQL_C_TIMESTAMP);
    assert_eq!(
        timestamp.bind(stmt, SQL_TYPE_TIMESTAMP, 23, 0),
        SQL_SUCCESS,
        "bind 2.x timestamp -> timestamp"
    );
    assert_bound_success(stmt, "SQL_C_TIMESTAMP -> SQL_TYPE_TIMESTAMP");

    let mut date_character = FixedParam::date(2024, 2, 29).with_type(SQL_C_DATE);
    assert_eq!(
        date_character.bind(stmt, SQL_CHAR, 10, 0),
        SQL_SUCCESS,
        "bind 2.x date -> character"
    );
    assert_bound_success(stmt, "SQL_C_DATE -> SQL_CHAR");

    let mut time_character = FixedParam::time(10, 30, 0).with_type(SQL_C_TIME);
    assert_eq!(
        time_character.bind(stmt, SQL_CHAR, 8, 0),
        SQL_SUCCESS,
        "bind 2.x time -> character"
    );
    assert_bound_success(stmt, "SQL_C_TIME -> SQL_CHAR");

    let mut timestamp_character =
        FixedParam::timestamp(2024, 2, 29, 10, 30, 0, 0).with_type(SQL_C_TIMESTAMP);
    assert_eq!(
        timestamp_character.bind(stmt, SQL_CHAR, 19, 0),
        SQL_SUCCESS,
        "bind 2.x timestamp -> character"
    );
    assert_bound_success(stmt, "SQL_C_TIMESTAMP -> SQL_CHAR");

    // A date structure has no defined conversion to a time target, under
    // either spelling of the ODBC 2.x identifier.
    let mut date_time_undefined = FixedParam::date(2024, 2, 29).with_type(SQL_C_DATE);
    assert_eq!(
        date_time_undefined.bind(stmt, SQL_TYPE_TIME, 8, 0),
        SQL_SUCCESS,
        "bind 2.x date -> time"
    );
    assert_bound_rejected(&config, stmt, "07006", "SQL_C_DATE -> SQL_TYPE_TIME");
}

#[test]
fn bind_parameter_odbc2_long_to_integer() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // SQL_C_LONG is a 4-byte SQLINTEGER and selects the SQL_C_SLONG rows.
    let mut long = FixedParam::raw(SQL_C_LONG, &42i32.to_le_bytes());
    assert_eq!(
        long.bind(stmt, SQL_INTEGER, 10, 0),
        SQL_SUCCESS,
        "bind SQL_C_LONG -> SQL_INTEGER: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_bound_success(stmt, "SQL_C_LONG -> SQL_INTEGER");
}

#[test]
fn bind_parameter_odbc2_short_to_smallint() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // SQL_C_SHORT is a 2-byte SQLSMALLINT and selects the SQL_C_SSHORT rows.
    let mut short = FixedParam::raw(SQL_C_SHORT, &42i16.to_le_bytes());
    assert_eq!(
        short.bind(stmt, SQL_SMALLINT, 5, 0),
        SQL_SUCCESS,
        "bind SQL_C_SHORT -> SQL_SMALLINT: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_bound_success(stmt, "SQL_C_SHORT -> SQL_SMALLINT");
}

#[test]
fn bind_parameter_odbc2_tinyint_to_tinyint() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // SQL_C_TINYINT is a 1-byte SQLSCHAR and selects the SQL_C_STINYINT rows.
    let mut tiny = FixedParam::raw(SQL_C_TINYINT, &42i8.to_le_bytes());
    assert_eq!(
        tiny.bind(stmt, SQL_TINYINT, 3, 0),
        SQL_SUCCESS,
        "bind SQL_C_TINYINT -> SQL_TINYINT: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_bound_success(stmt, "SQL_C_TINYINT -> SQL_TINYINT");
}

#[test]
fn bind_parameter_odbc2_numeric_c_ids_at_c_range_limits() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // Each identifier carries its own C type's signed range; every limit fits
    // the widened exact numeric target.
    for value in [i32::MIN, i32::MAX] {
        let mut long = FixedParam::raw(SQL_C_LONG, &value.to_le_bytes());
        assert_eq!(
            long.bind(stmt, SQL_BIGINT, 19, 0),
            SQL_SUCCESS,
            "bind SQL_C_LONG {value} -> SQL_BIGINT"
        );
        assert_bound_success(stmt, "SQL_C_LONG range limit -> SQL_BIGINT");
    }
    for value in [i16::MIN, i16::MAX] {
        let mut short = FixedParam::raw(SQL_C_SHORT, &value.to_le_bytes());
        assert_eq!(
            short.bind(stmt, SQL_INTEGER, 10, 0),
            SQL_SUCCESS,
            "bind SQL_C_SHORT {value} -> SQL_INTEGER"
        );
        assert_bound_success(stmt, "SQL_C_SHORT range limit -> SQL_INTEGER");
    }
    for value in [i8::MIN, i8::MAX] {
        let mut tiny = FixedParam::raw(SQL_C_TINYINT, &value.to_le_bytes());
        assert_eq!(
            tiny.bind(stmt, SQL_SMALLINT, 5, 0),
            SQL_SUCCESS,
            "bind SQL_C_TINYINT {value} -> SQL_SMALLINT"
        );
        assert_bound_success(stmt, "SQL_C_TINYINT range limit -> SQL_SMALLINT");
    }
}

#[test]
fn bind_parameter_odbc2_numeric_c_ids_ignore_the_length_indicator() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The reference ignores StrLen_or_Ind for the numeric C types and reads the
    // whole fixed-size buffer. The substituted lookup filters customer_id = 3,
    // so a zero indicator honored as an empty value would match no row.
    for (value_type, bytes) in [
        (SQL_C_LONG, 3i32.to_le_bytes().to_vec()),
        (SQL_C_SHORT, 3i16.to_le_bytes().to_vec()),
        (SQL_C_TINYINT, 3i8.to_le_bytes().to_vec()),
    ] {
        for indicator in [0 as SQLLEN, 1 as SQLLEN] {
            let mut param = FixedParam::raw(value_type, &bytes);
            param.indicator = indicator;
            assert_eq!(
                param.bind(stmt, SQL_BIGINT, 19, 0),
                SQL_SUCCESS,
                "bind C type {value_type}, indicator {indicator}: {}",
                diagnostics(SQL_HANDLE_STMT, stmt)
            );
            let mut query = LOOKUP.to_vec();
            assert_eq!(
                exec_direct(stmt, Some(query.as_mut_slice()), NTS),
                SQL_SUCCESS,
                "C type {value_type}, indicator {indicator}: {}",
                diagnostics(SQL_HANDLE_STMT, stmt)
            );
            assert_eq!(
                first_text(stmt),
                "Carol",
                "C type {value_type}, indicator {indicator}"
            );
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
    }
}

#[test]
fn bind_parameter_odbc2_numeric_c_ids_character_target() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The rendered digits must fit ColumnSize; one byte shorter is 22001.
    for (value_type, bytes, column_size) in [
        (SQL_C_LONG, 12_345i32.to_le_bytes().to_vec(), 5),
        (SQL_C_SHORT, 1_234i16.to_le_bytes().to_vec(), 4),
        (SQL_C_TINYINT, 100i8.to_le_bytes().to_vec(), 3),
    ] {
        let mut param = FixedParam::raw(value_type, &bytes);
        assert_eq!(
            param.bind(stmt, SQL_VARCHAR, column_size, 0),
            SQL_SUCCESS,
            "bind C type {value_type} -> varchar({column_size})"
        );
        assert_bound_success(stmt, "numeric C type -> character target");

        let mut shorter = FixedParam::raw(value_type, &bytes);
        assert_eq!(
            shorter.bind(stmt, SQL_VARCHAR, column_size - 1, 0),
            SQL_SUCCESS,
            "bind C type {value_type} -> varchar({})",
            column_size - 1
        );
        assert_bound_rejected(
            &config,
            stmt,
            "22001",
            "numeric C type -> character target one byte short",
        );
    }
}

#[test]
fn bind_parameter_odbc2_numeric_c_ids_whole_digit_loss() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // 1000 does not fit SQL_TINYINT: truncation of whole digits is 22003.
    let mut long = FixedParam::raw(SQL_C_LONG, &1_000i32.to_le_bytes());
    assert_eq!(
        long.bind(stmt, SQL_TINYINT, 3, 0),
        SQL_SUCCESS,
        "bind SQL_C_LONG 1000 -> SQL_TINYINT"
    );
    assert_bound_rejected(&config, stmt, "22003", "SQL_C_LONG 1000 -> SQL_TINYINT");

    let mut short = FixedParam::raw(SQL_C_SHORT, &1_000i16.to_le_bytes());
    assert_eq!(
        short.bind(stmt, SQL_TINYINT, 3, 0),
        SQL_SUCCESS,
        "bind SQL_C_SHORT 1000 -> SQL_TINYINT"
    );
    assert_bound_rejected(&config, stmt, "22003", "SQL_C_SHORT 1000 -> SQL_TINYINT");
}

#[test]
fn bind_parameter_odbc2_long_decimal_target() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The integral value is padded to the target scale (42 -> 42.00).
    let mut long = FixedParam::raw(SQL_C_LONG, &42i32.to_le_bytes());
    assert_eq!(
        long.bind(stmt, SQL_DECIMAL, 5, 2),
        SQL_SUCCESS,
        "bind SQL_C_LONG -> SQL_DECIMAL(5,2): {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_bound_success(stmt, "SQL_C_LONG -> SQL_DECIMAL(5,2)");
}

#[test]
fn bind_parameter_odbc2_numeric_c_ids_approximate_target() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // Every 1-, 2-, or 4-byte integer is within a DOUBLE's range, so only the
    // success row is reachable from these sources.
    for (value_type, bytes) in [
        (SQL_C_LONG, 42i32.to_le_bytes().to_vec()),
        (SQL_C_SHORT, (-42i16).to_le_bytes().to_vec()),
        (SQL_C_TINYINT, 42i8.to_le_bytes().to_vec()),
    ] {
        let mut param = FixedParam::raw(value_type, &bytes);
        assert_eq!(
            param.bind(stmt, SQL_DOUBLE, 15, 0),
            SQL_SUCCESS,
            "bind C type {value_type} -> SQL_DOUBLE: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_bound_success(stmt, "numeric C type -> SQL_DOUBLE");
    }
}

#[test]
fn bind_parameter_odbc2_long_bit_target() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // SQL_BIT accepts 0 or 1; a negative value or one at least 2 is 22003.
    for value in [1i32, 0] {
        let mut long = FixedParam::raw(SQL_C_LONG, &value.to_le_bytes());
        assert_eq!(
            long.bind(stmt, SQL_BIT, 1, 0),
            SQL_SUCCESS,
            "bind SQL_C_LONG {value} -> SQL_BIT"
        );
        let mut query = ZERO_SAFE.to_vec();
        assert_eq!(
            exec_direct(stmt, Some(query.as_mut_slice()), NTS),
            SQL_SUCCESS,
            "SQL_C_LONG {value} -> SQL_BIT: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_one_row(stmt, &format!("SQL_C_LONG {value} -> SQL_BIT"));
    }
    for value in [2i32, -1] {
        let mut long = FixedParam::raw(SQL_C_LONG, &value.to_le_bytes());
        assert_eq!(
            long.bind(stmt, SQL_BIT, 1, 0),
            SQL_SUCCESS,
            "bind SQL_C_LONG {value} -> SQL_BIT"
        );
        assert_bound_rejected(&config, stmt, "22003", "SQL_C_LONG out-of-range -> SQL_BIT");
    }
}

#[test]
fn bind_parameter_odbc2_numeric_c_ids_single_field_interval_deferred() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The reference defines exact-numeric -> single-field interval; the host
    // defers that pair to HYC00, and the 2.x names reproduce the frozen state.
    for (value_type, bytes, target) in [
        (SQL_C_LONG, 42i32.to_le_bytes().to_vec(), SQL_INTERVAL_DAY),
        (
            SQL_C_SHORT,
            42i16.to_le_bytes().to_vec(),
            SQL_INTERVAL_MONTH,
        ),
        (
            SQL_C_TINYINT,
            42i8.to_le_bytes().to_vec(),
            SQL_INTERVAL_HOUR,
        ),
    ] {
        let mut param = FixedParam::raw(value_type, &bytes);
        assert_eq!(
            param.bind(stmt, target, 10, 0),
            SQL_SUCCESS,
            "bind C type {value_type} -> interval {target}"
        );
        assert_bound_rejected(&config, stmt, "HYC00", "deferred single-field interval");
    }
}

#[test]
fn bind_parameter_odbc2_numeric_c_id_multifield_interval_undefined() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // Footnote [a] limits the interval targets to the six single-field types,
    // so a multi-field interval is not in the C to SQL: Numeric table.
    let mut long = FixedParam::raw(SQL_C_LONG, &42i32.to_le_bytes());
    assert_eq!(
        long.bind(stmt, SQL_INTERVAL_DAY_TO_SECOND, 10, 0),
        SQL_SUCCESS,
        "bind SQL_C_LONG -> SQL_INTERVAL_DAY_TO_SECOND"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "07006",
        "SQL_C_LONG -> SQL_INTERVAL_DAY_TO_SECOND is undefined",
    );
}

#[test]
fn bind_parameter_odbc2_numeric_c_id_non_numeric_target_undefined() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // A date target is outside the C to SQL: Numeric table (07006).
    let mut long = FixedParam::raw(SQL_C_LONG, &42i32.to_le_bytes());
    assert_eq!(
        long.bind(stmt, SQL_TYPE_DATE, 10, 0),
        SQL_SUCCESS,
        "bind SQL_C_LONG -> SQL_TYPE_DATE"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "07006",
        "SQL_C_LONG -> SQL_TYPE_DATE is undefined",
    );
}

#[test]
fn bind_parameter_odbc2_numeric_c_ids_are_known_c_types() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // 4, 5, and -6 are valid C data types at the ValueType position.
    for (value_type, bytes) in [
        (SQL_C_LONG, 42i32.to_le_bytes().to_vec()),
        (SQL_C_SHORT, 42i16.to_le_bytes().to_vec()),
        (SQL_C_TINYINT, 42i8.to_le_bytes().to_vec()),
    ] {
        let mut param = FixedParam::raw(value_type, &bytes);
        assert_eq!(
            param.bind(stmt, SQL_INTEGER, 10, 0),
            SQL_SUCCESS,
            "bind known C type {value_type}: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_bound_success(stmt, "known numeric C type -> SQL_INTEGER");
    }

    // 3 and 6 are outside the known C set: the ValueType gate answers HY003.
    for unknown in [3, 6] {
        let mut param = FixedParam::raw(unknown, &42i32.to_le_bytes());
        assert_eq!(
            param.bind(stmt, SQL_INTEGER, 10, 0),
            SQL_ERROR,
            "bind unknown C type {unknown}"
        );
        expect_sqlstate(
            SQL_HANDLE_STMT,
            stmt,
            "HY003",
            &format!("ValueType {unknown}"),
        );
    }
}

#[test]
fn bind_parameter_odbc2_value_overlap_reads_by_argument_position() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The value is read as the C type; the same number at the ParameterType
    // position is the concise SQL type, and both readings convert.
    let mut long = FixedParam::raw(SQL_C_LONG, &42i32.to_le_bytes());
    assert_eq!(
        long.bind(stmt, SQL_SMALLINT, 5, 0),
        SQL_SUCCESS,
        "bind (SQL_C_LONG, SQL_SMALLINT)"
    );
    assert_bound_success(stmt, "value overlap (4, SQL_SMALLINT)");

    let mut short = FixedParam::raw(SQL_C_SHORT, &42i16.to_le_bytes());
    assert_eq!(
        short.bind(stmt, SQL_INTEGER, 10, 0),
        SQL_SUCCESS,
        "bind (SQL_C_SHORT, SQL_INTEGER)"
    );
    assert_bound_success(stmt, "value overlap (5, SQL_INTEGER)");

    let mut tiny = FixedParam::raw(SQL_C_TINYINT, &42i8.to_le_bytes());
    assert_eq!(
        tiny.bind(stmt, SQL_TINYINT, 3, 0),
        SQL_SUCCESS,
        "bind (SQL_C_TINYINT, SQL_TINYINT)"
    );
    assert_bound_success(stmt, "value overlap (-6, SQL_TINYINT)");
}

#[test]
fn bind_parameter_temporal_structures_with_invalid_values_are_22007() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut date = FixedParam::date(2024, 13, 1);
    assert_eq!(
        date.bind(stmt, SQL_TYPE_DATE, 10, 0),
        SQL_SUCCESS,
        "bind invalid date -> date"
    );
    assert_bound_rejected(&config, stmt, "22007", "invalid date -> SQL_TYPE_DATE");

    let mut date_timestamp = FixedParam::date(2024, 2, 30);
    assert_eq!(
        date_timestamp.bind(stmt, SQL_TYPE_TIMESTAMP, 23, 0),
        SQL_SUCCESS,
        "bind invalid date -> timestamp"
    );
    assert_bound_rejected(&config, stmt, "22007", "invalid date -> SQL_TYPE_TIMESTAMP");

    let mut time = FixedParam::time(24, 0, 0);
    assert_eq!(
        time.bind(stmt, SQL_TYPE_TIME, 8, 0),
        SQL_SUCCESS,
        "bind invalid time -> time"
    );
    assert_bound_rejected(&config, stmt, "22007", "invalid time -> SQL_TYPE_TIME");

    let mut time_timestamp = FixedParam::time(10, 60, 0);
    assert_eq!(
        time_timestamp.bind(stmt, SQL_TYPE_TIMESTAMP, 23, 0),
        SQL_SUCCESS,
        "bind invalid time -> timestamp"
    );
    assert_bound_rejected(&config, stmt, "22007", "invalid time -> SQL_TYPE_TIMESTAMP");

    let mut timestamp = FixedParam::timestamp(2024, 2, 30, 10, 30, 0, 0);
    assert_eq!(
        timestamp.bind(stmt, SQL_TYPE_TIMESTAMP, 23, 0),
        SQL_SUCCESS,
        "bind invalid timestamp -> timestamp"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22007",
        "invalid timestamp -> SQL_TYPE_TIMESTAMP",
    );
}

#[test]
fn bind_parameter_temporal_structures_reject_datetime_overflow() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // Nonzero time fields cannot become a date.
    let mut timestamp_date = FixedParam::timestamp(2024, 2, 29, 10, 30, 0, 0);
    assert_eq!(
        timestamp_date.bind(stmt, SQL_TYPE_DATE, 10, 0),
        SQL_SUCCESS,
        "bind timestamp -> date"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22008",
        "timestamp with nonzero time -> SQL_TYPE_DATE",
    );

    // Nonzero fractional seconds cannot become a time.
    let mut timestamp_time = FixedParam::timestamp(2024, 2, 29, 10, 30, 0, 500_000_000);
    assert_eq!(
        timestamp_time.bind(stmt, SQL_TYPE_TIME, 8, 0),
        SQL_SUCCESS,
        "bind timestamp -> time"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22008",
        "timestamp with nonzero fraction -> SQL_TYPE_TIME",
    );

    // Fractional seconds beyond the bound precision are truncated.
    let mut timestamp_timestamp = FixedParam::timestamp(2024, 2, 29, 10, 30, 0, 123_456_000);
    assert_eq!(
        timestamp_timestamp.bind(stmt, SQL_TYPE_TIMESTAMP, 23, 3),
        SQL_SUCCESS,
        "bind timestamp -> timestamp"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22008",
        "timestamp fraction truncated at precision 3",
    );
}

#[test]
fn bind_parameter_temporal_structures_to_character_reject_invalid_and_short_targets() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // An invalid structure converted to character is the table's
    // "Data value is not a valid ..." state (22008).
    let mut invalid_date = FixedParam::date(2024, 13, 1);
    assert_eq!(
        invalid_date.bind(stmt, SQL_CHAR, 10, 0),
        SQL_SUCCESS,
        "bind invalid date -> character"
    );
    assert_bound_rejected(&config, stmt, "22008", "invalid date -> SQL_CHAR");

    let mut invalid_time = FixedParam::time(24, 0, 0);
    assert_eq!(
        invalid_time.bind(stmt, SQL_CHAR, 8, 0),
        SQL_SUCCESS,
        "bind invalid time -> character"
    );
    assert_bound_rejected(&config, stmt, "22008", "invalid time -> SQL_CHAR");

    let mut invalid_timestamp = FixedParam::timestamp(2024, 2, 30, 10, 30, 0, 0);
    assert_eq!(
        invalid_timestamp.bind(stmt, SQL_CHAR, 19, 0),
        SQL_SUCCESS,
        "bind invalid timestamp -> character"
    );
    assert_bound_rejected(&config, stmt, "22008", "invalid timestamp -> SQL_CHAR");

    // The rendered text is longer than the bound column.
    let mut short_date = FixedParam::date(2024, 2, 29);
    assert_eq!(
        short_date.bind(stmt, SQL_CHAR, 9, 0),
        SQL_SUCCESS,
        "bind short date -> character"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22001",
        "date text longer than the character column",
    );

    let mut short_time = FixedParam::time(10, 30, 0);
    assert_eq!(
        short_time.bind(stmt, SQL_CHAR, 7, 0),
        SQL_SUCCESS,
        "bind short time -> character"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22001",
        "time text longer than the character column",
    );

    let mut short_timestamp = FixedParam::timestamp(2024, 2, 29, 10, 30, 0, 0);
    assert_eq!(
        short_timestamp.bind(stmt, SQL_CHAR, 18, 0),
        SQL_SUCCESS,
        "bind short timestamp -> character"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22001",
        "timestamp text longer than the character column",
    );
}

#[test]
fn bind_parameter_temporal_structures_reject_undefined_targets() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut date_time = FixedParam::date(2024, 2, 29);
    assert_eq!(
        date_time.bind(stmt, SQL_TYPE_TIME, 8, 0),
        SQL_SUCCESS,
        "bind date -> time"
    );
    assert_bound_rejected(&config, stmt, "07006", "date -> SQL_TYPE_TIME is undefined");

    let mut time_date = FixedParam::time(10, 30, 0);
    assert_eq!(
        time_date.bind(stmt, SQL_TYPE_DATE, 10, 0),
        SQL_SUCCESS,
        "bind time -> date"
    );
    assert_bound_rejected(&config, stmt, "07006", "time -> SQL_TYPE_DATE is undefined");

    let mut date_integer = FixedParam::date(2024, 2, 29);
    assert_eq!(
        date_integer.bind(stmt, SQL_INTEGER, 10, 0),
        SQL_SUCCESS,
        "bind date -> integer"
    );
    assert_bound_rejected(&config, stmt, "07006", "date -> SQL_INTEGER is undefined");
}

#[test]
fn bind_parameter_approximate_values_convert_to_exact_numeric() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut double = Param::double(1234.56);
    assert_eq!(
        double.bind(stmt, SQL_DECIMAL, 6, 2),
        SQL_SUCCESS,
        "bind double -> decimal"
    );
    assert_bound_success(stmt, "SQL_C_DOUBLE -> SQL_DECIMAL(6,2)");

    let mut float = Param::float(-1234.56);
    assert_eq!(
        float.bind(stmt, SQL_NUMERIC, 6, 2),
        SQL_SUCCESS,
        "bind float -> numeric"
    );
    assert_bound_success(stmt, "SQL_C_FLOAT -> SQL_NUMERIC(6,2)");

    // Fractional digits beyond the scale are truncated; the reference permits
    // SQL_SUCCESS or SQL_SUCCESS_WITH_INFO/01S07.
    let mut truncated = Param::double(1234.56);
    assert_eq!(
        truncated.bind(stmt, SQL_DECIMAL, 6, 1),
        SQL_SUCCESS,
        "bind double -> decimal(6,1)"
    );
    assert_bound_success_or_warning(stmt, "SQL_C_DOUBLE -> SQL_DECIMAL(6,1)");
}

#[test]
fn bind_parameter_approximate_values_reject_whole_digit_loss_and_range() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut whole = Param::double(12345.0);
    assert_eq!(
        whole.bind(stmt, SQL_DECIMAL, 4, 0),
        SQL_SUCCESS,
        "bind whole-digit loss"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22003",
        "approximate value loses whole digits",
    );

    let mut range = Param::double(1e40);
    assert_eq!(
        range.bind(stmt, SQL_DECIMAL, 38, 0),
        SQL_SUCCESS,
        "bind out of range"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22003",
        "approximate value outside the decimal range",
    );

    let mut float_whole = Param::float(12345.0);
    assert_eq!(
        float_whole.bind(stmt, SQL_NUMERIC, 4, 0),
        SQL_SUCCESS,
        "bind float whole-digit loss"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22003",
        "approximate float value loses whole digits",
    );
}

#[test]
fn bind_parameter_approximate_to_interval_is_undefined() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut param = Param::double(1234.56);
    assert_eq!(
        param.bind(stmt, SQL_INTERVAL_DAY, 10, 0),
        SQL_SUCCESS,
        "bind double -> interval day"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "07006",
        "approximate -> SQL_INTERVAL_DAY is undefined",
    );
}

#[test]
fn bind_parameter_binary_values_convert_to_binary_and_character_targets() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // Binary-to-binary success is host-unit-tested in the conversion module: the
    // mock and samples do not model a binary parameter literal (HYC00), so this
    // direct test covers the binary-to-character and binary-to-fixed round trips
    // only.
    let bytes = [0x01u8, 0x02, 0x03, 0x04];

    let mut character = FixedParam::binary(&bytes);
    assert_eq!(
        character.bind(stmt, SQL_CHAR, 4, 0),
        SQL_SUCCESS,
        "bind binary -> character"
    );
    assert_bound_success(stmt, "SQL_C_BINARY -> SQL_CHAR");

    let mut varchar = FixedParam::binary(&bytes);
    assert_eq!(
        varchar.bind(stmt, SQL_VARCHAR, 4, 0),
        SQL_SUCCESS,
        "bind binary -> varchar"
    );
    assert_bound_success(stmt, "SQL_C_BINARY -> SQL_VARCHAR");
}

#[test]
fn bind_parameter_binary_values_convert_to_fixed_targets() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut integer = FixedParam::binary(&42i32.to_le_bytes());
    assert_eq!(
        integer.bind(stmt, SQL_INTEGER, 4, 0),
        SQL_SUCCESS,
        "bind binary -> integer"
    );
    assert_bound_success(stmt, "SQL_C_BINARY -> SQL_INTEGER");

    let mut smallint = FixedParam::binary(&7i16.to_le_bytes());
    assert_eq!(
        smallint.bind(stmt, SQL_SMALLINT, 2, 0),
        SQL_SUCCESS,
        "bind binary -> smallint"
    );
    assert_bound_success(stmt, "SQL_C_BINARY -> SQL_SMALLINT");

    let mut bit = FixedParam::binary(&[1u8]);
    assert_eq!(
        bit.bind(stmt, SQL_BIT, 1, 0),
        SQL_SUCCESS,
        "bind binary -> bit"
    );
    assert_bound_success(stmt, "SQL_C_BINARY -> SQL_BIT");

    // The fixed datetime targets expect the corresponding C structure bytes.
    let date_bytes = FixedParam::date(2024, 2, 29).bytes().to_vec();
    let mut date = FixedParam::binary(&date_bytes);
    assert_eq!(
        date.bind(stmt, SQL_TYPE_DATE, 10, 0),
        SQL_SUCCESS,
        "bind binary -> date"
    );
    assert_bound_success(stmt, "SQL_C_BINARY -> SQL_TYPE_DATE");

    let time_bytes = FixedParam::time(10, 30, 0).bytes().to_vec();
    let mut time = FixedParam::binary(&time_bytes);
    assert_eq!(
        time.bind(stmt, SQL_TYPE_TIME, 8, 0),
        SQL_SUCCESS,
        "bind binary -> time"
    );
    assert_bound_success(stmt, "SQL_C_BINARY -> SQL_TYPE_TIME");

    let timestamp_bytes = FixedParam::timestamp(2024, 2, 29, 10, 30, 0, 0)
        .bytes()
        .to_vec();
    let mut timestamp = FixedParam::binary(&timestamp_bytes);
    assert_eq!(
        timestamp.bind(stmt, SQL_TYPE_TIMESTAMP, 23, 0),
        SQL_SUCCESS,
        "bind binary -> timestamp"
    );
    assert_bound_success(stmt, "SQL_C_BINARY -> SQL_TYPE_TIMESTAMP");
}

#[test]
fn bind_parameter_binary_values_reject_overflow_and_length_mismatch() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let bytes = [0x01u8, 0x02, 0x03, 0x04];

    let mut varbinary = FixedParam::binary(&bytes);
    assert_eq!(
        varbinary.bind(stmt, SQL_VARBINARY, 2, 0),
        SQL_SUCCESS,
        "bind binary too long"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22001",
        "binary data longer than the binary column",
    );

    let mut character = FixedParam::binary(&bytes);
    assert_eq!(
        character.bind(stmt, SQL_CHAR, 2, 0),
        SQL_SUCCESS,
        "bind binary -> short character"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22001",
        "binary data longer than the character column",
    );

    let mut integer = FixedParam::binary(&bytes[..3]);
    assert_eq!(
        integer.bind(stmt, SQL_INTEGER, 4, 0),
        SQL_SUCCESS,
        "bind 3-byte integer"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22003",
        "binary length does not equal the integer width",
    );

    let mut date = FixedParam::binary(&bytes);
    assert_eq!(
        date.bind(stmt, SQL_TYPE_DATE, 10, 0),
        SQL_SUCCESS,
        "bind 4-byte date"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22003",
        "binary length does not equal the date structure size",
    );

    let mut timestamp = FixedParam::binary(&bytes);
    assert_eq!(
        timestamp.bind(stmt, SQL_TYPE_TIMESTAMP, 23, 0),
        SQL_SUCCESS,
        "bind 4-byte timestamp"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22003",
        "binary length does not equal the timestamp structure size",
    );
}

#[test]
fn bind_parameter_binary_to_guid_is_undefined() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut param = FixedParam::binary(&[0u8; 16]);
    assert_eq!(
        param.bind(stmt, SQL_GUID, 16, 0),
        SQL_SUCCESS,
        "bind binary -> guid"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "07006",
        "SQL_C_BINARY -> SQL_GUID is undefined",
    );
}

#[test]
fn bind_parameter_deferred_sources_still_reject_undefined_targets() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The family check comes first: a deferred C source answers 07006 for a
    // target outside its table, not HYC00.
    let mut numeric_date = FixedParam::raw(SQL_C_NUMERIC, &[0u8; 19]);
    assert_eq!(
        numeric_date.bind(stmt, SQL_TYPE_DATE, 10, 0),
        SQL_SUCCESS,
        "bind numeric -> date"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "07006",
        "SQL_C_NUMERIC -> SQL_TYPE_DATE is undefined",
    );

    let mut guid_integer = FixedParam::raw(SQL_C_GUID, &[0u8; 16]);
    assert_eq!(
        guid_integer.bind(stmt, SQL_INTEGER, 10, 0),
        SQL_SUCCESS,
        "bind guid -> integer"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "07006",
        "SQL_C_GUID -> SQL_INTEGER is undefined",
    );
}

#[test]
fn bind_parameter_guid_is_a_known_c_type() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // -11 is a known C data type at the ValueType position (and SQL_GUID at
    // the ParameterType position); the bind is host-local and sends no frame.
    let before = config.reported();
    let mut param = FixedParam::guid();
    assert_eq!(
        param.bind(stmt, SQL_GUID, 16, 0),
        SQL_SUCCESS,
        "bind SQL_C_GUID -> SQL_GUID: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        config.reported(),
        before,
        "a bind must not reach the sidecar"
    );

    // ValueType 3 is outside the known C set.
    let mut unknown = FixedParam::raw(3, &[0u8; 16]);
    assert_eq!(
        unknown.bind(stmt, SQL_INTEGER, 10, 0),
        SQL_ERROR,
        "bind ValueType 3"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY003", "ValueType 3");
}

#[test]
fn bind_parameter_guid_character_target_success() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut param = FixedParam::guid();
    assert_eq!(param.bind(stmt, SQL_VARCHAR, 36, 0), SQL_SUCCESS, "bind");
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_C_GUID -> SQL_VARCHAR");
    assert!(
        config.reported().contains(GUID_TEXT),
        "the mock substitutes the canonical text: {}",
        config.reported()
    );
}

#[test]
fn bind_parameter_guid_character_target_35_is_22001() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut param = FixedParam::guid();
    assert_eq!(param.bind(stmt, SQL_VARCHAR, 35, 0), SQL_SUCCESS, "bind");
    assert_bound_rejected(
        &config,
        stmt,
        "22001",
        "the 36-character text is longer than the 35-character column",
    );
}

#[test]
fn bind_parameter_guid_character_target_zero_is_22001() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // A specified column length below 36 is 22001, including 0: the
    // character row is a hard column-length test, not the `limit > 0`
    // sentinel.
    let mut param = FixedParam::guid();
    assert_eq!(param.bind(stmt, SQL_CHAR, 0, 0), SQL_SUCCESS, "bind");
    assert_bound_rejected(&config, stmt, "22001", "a zero-length column");
}

#[test]
fn bind_parameter_guid_wide_target_counts_characters() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut wide = FixedParam::guid();
    assert_eq!(wide.bind(stmt, SQL_WVARCHAR, 36, 0), SQL_SUCCESS, "bind 36");
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_C_GUID -> SQL_WVARCHAR(36)");

    let mut short = FixedParam::guid();
    assert_eq!(
        short.bind(stmt, SQL_WVARCHAR, 35, 0),
        SQL_SUCCESS,
        "bind 35"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22001",
        "a wide column of 35 characters cannot hold the 36-character text",
    );
}

#[test]
fn bind_parameter_guid_ignores_the_length_indicator() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The length/indicator is ignored: the 16-byte struct is always read.
    for indicator in [0, 99, SQLLEN::from(SQL_NTS)] {
        let mut param = FixedParam::guid().with_indicator(indicator);
        assert_eq!(
            param.bind(stmt, SQL_VARCHAR, 36, 0),
            SQL_SUCCESS,
            "bind indicator {indicator}"
        );
        assert_eq!(
            exec_bound(stmt),
            SQL_SUCCESS,
            "indicator {indicator}: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_one_row(stmt, &format!("indicator {indicator} reads 16 bytes"));
    }
}

#[test]
fn bind_parameter_guid_ignores_buffer_length() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The conversion assumes the buffer is the C type's size.
    for buffer_length in [0, 1] {
        let mut param = FixedParam::guid().with_buffer_length(buffer_length);
        assert_eq!(
            param.bind(stmt, SQL_VARCHAR, 36, 0),
            SQL_SUCCESS,
            "bind BufferLength {buffer_length}"
        );
        assert_eq!(
            exec_bound(stmt),
            SQL_SUCCESS,
            "BufferLength {buffer_length}: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_one_row(
            stmt,
            &format!("BufferLength {buffer_length} reads 16 bytes"),
        );
    }
}

#[test]
fn bind_parameter_guid_null_data_binds_a_null() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut param = FixedParam::guid().with_indicator(SQL_NULL_DATA);
    assert_eq!(
        param.bind(stmt, SQL_VARCHAR, 36, 0),
        SQL_SUCCESS,
        "bind null"
    );
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_NULL_DATA parameter");
    assert!(
        config.reported().contains("1 = NULL"),
        "the mock substitutes NULL: {}",
        config.reported()
    );
}

#[test]
fn bind_parameter_guid_default_param_is_07s01() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut param = FixedParam::guid().with_indicator(SQL_DEFAULT_PARAM);
    assert_eq!(
        param.bind(stmt, SQL_VARCHAR, 36, 0),
        SQL_SUCCESS,
        "bind default"
    );
    assert_bound_rejected(&config, stmt, "07S01", "SQL_DEFAULT_PARAM");
}

#[test]
fn bind_parameter_guid_integer_target_is_07006() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut param = FixedParam::guid();
    assert_eq!(param.bind(stmt, SQL_INTEGER, 10, 0), SQL_SUCCESS, "bind");
    assert_bound_rejected(
        &config,
        stmt,
        "07006",
        "SQL_C_GUID -> SQL_INTEGER is undefined",
    );
}

#[test]
fn bind_parameter_guid_date_target_is_07006() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut param = FixedParam::guid();
    assert_eq!(param.bind(stmt, SQL_TYPE_DATE, 10, 0), SQL_SUCCESS, "bind");
    assert_bound_rejected(
        &config,
        stmt,
        "07006",
        "SQL_C_GUID -> SQL_TYPE_DATE is undefined",
    );
}

#[test]
fn bind_parameter_guid_multi_field_interval_is_07006() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut param = FixedParam::guid();
    assert_eq!(
        param.bind(stmt, SQL_INTERVAL_DAY_TO_SECOND, 10, 0),
        SQL_SUCCESS,
        "bind"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "07006",
        "SQL_C_GUID -> SQL_INTERVAL_DAY_TO_SECOND is undefined",
    );
}

#[test]
fn bind_parameter_guid_data_at_execution_defined_pair() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut query = NULLABLE.to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let before = config.reported();
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_GUID,
            SQL_VARCHAR,
            36,
            0,
            std::ptr::null_mut(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind data-at-execution guid -> varchar"
    );
    assert_eq!(
        execute(stmt),
        SQL_NEED_DATA,
        "data-at-execution execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        config.reported(),
        before,
        "a data-at-execution parameter must not reach the sidecar before its value"
    );
    let (return_code, _token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA, "SQLParamData: token");
    assert_eq!(
        put_data(stmt, Some(&GUID), GUID.len() as SQLLEN),
        SQL_SUCCESS,
        "SQLPutData: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The assembled 16 bytes enter the same defined pair at the final
    // SQLParamData.
    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "final SQLParamData: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    // The final SQLParamData executes the prepared statement; one substituted
    // row proves the assembled 16-byte GUID reached the mock as text.
    assert_one_row(stmt, "data-at-execution SQL_C_GUID -> SQL_VARCHAR");
}

#[test]
fn bind_parameter_guid_data_at_execution_undefined_pair() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut query = NULLABLE.to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let before = config.reported();
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_GUID,
            SQL_INTEGER,
            10,
            0,
            std::ptr::null_mut(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind data-at-execution guid -> integer"
    );
    assert_eq!(
        execute(stmt),
        SQL_NEED_DATA,
        "data-at-execution execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, _token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA, "SQLParamData: token");
    assert_eq!(
        put_data(stmt, Some(&GUID), GUID.len() as SQLLEN),
        SQL_SUCCESS,
        "SQLPutData: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The family check precedes the assembled decode: SQL_INTEGER is not in
    // the C to SQL: GUID table.
    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_ERROR,
        "final SQLParamData: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07006",
        "SQL_C_GUID -> SQL_INTEGER is undefined",
    );
    assert_eq!(
        config.reported(),
        before,
        "a rejected pair must not reach the sidecar"
    );
}

#[test]
fn bind_parameter_exact_numeric_to_multi_field_interval_is_undefined() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // Footnote [a] of C to SQL: Numeric limits the interval targets to the six
    // single-field types, so a multi-field interval target is not in the table.
    let mut exact = FixedParam::raw(SQL_C_SLONG, &42i32.to_le_bytes());
    assert_eq!(
        exact.bind(stmt, SQL_INTERVAL_DAY_TO_SECOND, 10, 0),
        SQL_SUCCESS,
        "bind exact numeric -> day-to-second interval"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "07006",
        "SQL_C_LONG -> SQL_INTERVAL_DAY_TO_SECOND is undefined",
    );
}

#[test]
fn bind_parameter_interval_sources_reject_approximate_and_multi_field_exact_targets() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The interval tables list character, interval, and single-field exact
    // numeric targets only; an approximate target is not in the table.
    let mut real = FixedParam::raw(SQL_C_INTERVAL_DAY_TO_SECOND, &[0u8; 28]);
    assert_eq!(
        real.bind(stmt, SQL_REAL, 10, 0),
        SQL_SUCCESS,
        "bind interval -> real"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "07006",
        "SQL_C_INTERVAL_DAY_TO_SECOND -> SQL_REAL is undefined",
    );

    // Footnote [b]: only a single-field interval C type converts to an exact
    // numeric target; SQL_C_INTERVAL_DAY_TO_SECOND is multi-field.
    let mut integer = FixedParam::raw(SQL_C_INTERVAL_DAY_TO_SECOND, &[0u8; 28]);
    assert_eq!(
        integer.bind(stmt, SQL_INTEGER, 10, 0),
        SQL_SUCCESS,
        "bind interval -> integer"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "07006",
        "SQL_C_INTERVAL_DAY_TO_SECOND -> SQL_INTEGER is undefined",
    );
}

#[test]
fn bind_parameter_interval_character_target_success() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // A single-field year interval renders its natural digits; the character
    // row tests the target column length, so a two-character column holds "63".
    let mut param = FixedParam::interval(SQL_C_INTERVAL_YEAR, 0, [63, 0, 0, 0, 0]);
    assert_eq!(param.bind(stmt, SQL_VARCHAR, 2, 0), SQL_SUCCESS, "bind");
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_C_INTERVAL_YEAR -> SQL_VARCHAR");
    assert!(
        config.reported().contains("1 = '63'"),
        "the mock substitutes the rendered interval text: {}",
        config.reported()
    );
}

#[test]
fn bind_parameter_interval_exact_numeric_target_success() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // Footnote [b]: a single-field interval C type converts to an exact numeric
    // target. The mock substitutes the numeric literal 63.
    let mut integer = FixedParam::interval(SQL_C_INTERVAL_YEAR, 0, [63, 0, 0, 0, 0]);
    assert_eq!(
        integer.bind(stmt, SQL_INTEGER, 2, 0),
        SQL_SUCCESS,
        "bind integer"
    );
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_C_INTERVAL_YEAR -> SQL_INTEGER");
    assert!(
        config.reported().contains("1 = 63"),
        "the mock substitutes the numeric value: {}",
        config.reported()
    );

    let before = config.reported();
    let mut decimal = FixedParam::interval(SQL_C_INTERVAL_YEAR, 0, [63, 0, 0, 0, 0]);
    assert_eq!(
        decimal.bind(stmt, SQL_DECIMAL, 2, 0),
        SQL_SUCCESS,
        "bind decimal"
    );
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_C_INTERVAL_YEAR -> SQL_DECIMAL");
    let reported = config.reported();
    assert!(
        reported[before.len()..].contains("1 = 63"),
        "the mock substitutes the decimal value: {}",
        &reported[before.len()..]
    );
}

#[test]
fn bind_parameter_data_at_execution_pair_check_precedes_the_deferred_c_type() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut query = NULLABLE.to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_NUMERIC,
            SQL_TYPE_DATE,
            10,
            0,
            std::ptr::null_mut(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind data-at-execution numeric -> date"
    );

    let before = config.reported();
    assert_eq!(
        execute(stmt),
        SQL_NEED_DATA,
        "data-at-execution execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, _token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA, "SQLParamData: token");

    // A 19-byte SQL_NUMERIC_STRUCT: precision 3, scale 0, positive, value 1.
    let mut numeric = [0u8; 19];
    numeric[0] = 3;
    numeric[2] = 1;
    numeric[3] = 1;
    assert_eq!(
        put_data(stmt, Some(&numeric), numeric.len() as SQLLEN),
        SQL_SUCCESS,
        "SQLPutData: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The assembled value enters the same family check at the final
    // SQLParamData: SQL_TYPE_DATE is not in the C to SQL: Numeric table.
    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_ERROR,
        "final SQLParamData: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07006",
        "SQL_C_NUMERIC -> SQL_TYPE_DATE is undefined",
    );
    assert_eq!(
        config.reported(),
        before,
        "a rejected pair must not reach the sidecar"
    );
}

#[test]
fn bind_parameter_data_at_execution_is_input_in_parts() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The reference's combination table makes SQL_PARAM_INPUT with
    // SQL_DATA_AT_EXEC "Input in parts": execution enters SQL_NEED_DATA and
    // sends no frame until SQLParamData/SQLPutData supply the value.
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_VARCHAR,
            20,
            0,
            std::ptr::null_mut(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind data-at-execution"
    );
    let before = config.reported();
    assert_eq!(
        execute(stmt),
        SQL_NEED_DATA,
        "data-at-execution execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        config.reported(),
        before,
        "a data-at-execution parameter must not reach the sidecar before its value"
    );
}

// ---------------------------------------------------------------------------
// SQL_C_NUMERIC (SQL_NUMERIC_STRUCT) input conversions.
//
// The frozen rows are in
// `docs/test-specs/phase-3/sql-bind-parameter-numeric-c-struct.md`. The struct's
// precision and scale bytes are ignored; the source scale is the APD's
// `SQL_DESC_SCALE` (default 0), and the magnitude is a 16-byte little-endian
// unsigned integer bounded by the host's signed 64-bit unscaled decimal domain.
// ---------------------------------------------------------------------------

/// Set the APD record's source `SQL_DESC_PRECISION`/`SQL_DESC_SCALE`. Both are
/// type-attribute trigger fields, so a write after `SQL_DESC_DATA_PTR` clears
/// the data pointer and unbinds the parameter; call this before binding.
fn set_source_numeric(stmt: SQLHSTMT, precision: SQLLEN, scale: SQLLEN) {
    let (return_code, apd) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "get_stmt_attr_handle(APD)");
    assert!(!apd.is_null(), "the implicit APD is a handle");
    assert_eq!(
        set_desc_field_numeric(apd, 1, SQL_DESC_PRECISION as SQLSMALLINT, precision, 0),
        SQL_SUCCESS,
        "SQL_DESC_PRECISION"
    );
    assert_eq!(
        set_desc_field_numeric(apd, 1, SQL_DESC_SCALE as SQLSMALLINT, scale, 0),
        SQL_SUCCESS,
        "SQL_DESC_SCALE"
    );
}

/// Execute the bound parameter against the mock's one-row shape.
fn exec_bound(stmt: SQLHSTMT) -> SQLRETURN {
    let mut query = NULLABLE.to_vec();
    exec_direct(stmt, Some(query.as_mut_slice()), NTS)
}

#[test]
fn bind_parameter_numeric_struct_is_a_known_c_type() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut param = FixedParam::numeric(5, 2, 1, 12_345);
    assert_eq!(
        param.bind(stmt, SQL_NUMERIC, 5, 2),
        SQL_SUCCESS,
        "bind SQL_C_NUMERIC -> SQL_NUMERIC"
    );

    // ValueType 3 is not a defined C type.
    let before = config.reported();
    let mut buffer = [0u8; 19];
    let mut indicator: SQLLEN = 19;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            3,
            SQL_NUMERIC,
            5,
            2,
            buffer.as_mut_ptr().cast(),
            19,
            &mut indicator,
        ),
        SQL_ERROR,
        "ValueType 3 is unknown"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY003", "unknown ValueType");
    assert_eq!(
        config.reported(),
        before,
        "a bind never reaches the sidecar"
    );
}

#[test]
fn bind_parameter_numeric_struct_exact_numeric_success_at_scale() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // 123.45 fits DECIMAL(5,2) exactly at the APD source scale.
    let mut param = FixedParam::numeric(5, 2, 1, 12_345);
    set_source_numeric(stmt, 5, 2);
    assert_eq!(param.bind(stmt, SQL_DECIMAL, 5, 2), SQL_SUCCESS, "bind");
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_C_NUMERIC -> SQL_DECIMAL(5,2)");
}

#[test]
fn bind_parameter_numeric_struct_apd_scale_governs_over_the_struct_byte() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The struct's scale byte says 0; the APD's source scale 2 makes the value
    // 123.45. Reading the byte would scale the magnitude to 12345 and overflow
    // DECIMAL(5,2).
    let mut param = FixedParam::numeric(5, 0, 1, 12_345);
    set_source_numeric(stmt, 5, 2);
    assert_eq!(param.bind(stmt, SQL_DECIMAL, 5, 2), SQL_SUCCESS, "bind");
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "APD scale governs over the struct scale byte");
}

#[test]
fn bind_parameter_numeric_struct_default_source_scale_is_zero() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // No APD override: the source scale is 0, so the magnitude is 12345 and the
    // struct's scale byte 3 is ignored.
    let mut param = FixedParam::numeric(5, 3, 1, 12_345);
    assert_eq!(param.bind(stmt, SQL_INTEGER, 10, 0), SQL_SUCCESS, "bind");
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "default source scale is zero");
}

#[test]
fn bind_parameter_numeric_struct_negative_sign() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // A sign byte of 0 is negative.
    let mut param = FixedParam::numeric(5, 2, 0, 12_345);
    set_source_numeric(stmt, 5, 2);
    assert_eq!(param.bind(stmt, SQL_DECIMAL, 5, 2), SQL_SUCCESS, "bind");
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "sign byte 0 is negative");
}

#[test]
fn bind_parameter_numeric_struct_fractional_truncation_warns_01s07() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // 123.45 -> DECIMAL(3,0) discards a nonzero fractional digit.
    let mut param = FixedParam::numeric(5, 2, 1, 12_345);
    set_source_numeric(stmt, 5, 2);
    assert_eq!(param.bind(stmt, SQL_DECIMAL, 3, 0), SQL_SUCCESS, "bind");
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS_WITH_INFO,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "01S07",
        "fractional truncation to DECIMAL(3,0)",
    );
    assert_one_row(stmt, "fractional truncation to DECIMAL(3,0)");
}

#[test]
fn bind_parameter_numeric_struct_integer_target_fractional_truncation_warns_01s07() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut param = FixedParam::numeric(5, 2, 1, 12_345);
    set_source_numeric(stmt, 5, 2);
    assert_eq!(param.bind(stmt, SQL_INTEGER, 10, 0), SQL_SUCCESS, "bind");
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS_WITH_INFO,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "01S07",
        "fractional truncation to SQL_INTEGER",
    );
    assert_one_row(stmt, "fractional truncation to SQL_INTEGER");
}

#[test]
fn bind_parameter_numeric_struct_zero_fraction_is_exact_success() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // 123.00 truncates only zero digits, so no 01S07.
    let mut param = FixedParam::numeric(5, 2, 1, 12_300);
    set_source_numeric(stmt, 5, 2);
    assert_eq!(param.bind(stmt, SQL_INTEGER, 10, 0), SQL_SUCCESS, "bind");
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "zero fractional digits are an exact success");
}

#[test]
fn bind_parameter_numeric_struct_whole_digit_loss_is_22003() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // 12345 does not fit DECIMAL(4,0).
    let mut param = FixedParam::numeric(5, 0, 1, 12_345);
    set_source_numeric(stmt, 5, 0);
    assert_eq!(param.bind(stmt, SQL_DECIMAL, 4, 0), SQL_SUCCESS, "bind");
    assert_bound_rejected(&config, stmt, "22003", "whole-digit loss for DECIMAL(4,0)");
}

#[test]
fn bind_parameter_numeric_struct_wide_magnitude_round_trips_with_the_capability() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The 20-digit magnitude does not fit the legacy `unscaled` field; the mock
    // advertises `supports_wide_decimal`, so the host sends `unscaled_be`.
    let mut param = FixedParam::numeric(38, 0, 1, 12_345_678_901_234_567_890);
    set_source_numeric(stmt, 38, 0);
    assert_eq!(param.bind(stmt, SQL_DECIMAL, 38, 0), SQL_SUCCESS, "bind");
    assert_bound_success(stmt, "SQL_C_NUMERIC 20-digit -> DECIMAL(38,0)");
    assert!(
        config.reported().contains("12345678901234567890"),
        "the mock receives the exact wide value: {}",
        config.reported()
    );
}

#[test]
fn bind_parameter_numeric_struct_wide_magnitude_without_the_capability_is_22003() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let no_wide = EnvGuard::new();
    no_wide.set("MOCK_SIDECAR_WIDE_DECIMAL", "0");
    let stmt = statement();

    // Without `supports_wide_decimal` the value has no wire form, and the host
    // rejects it rather than truncating to the i64 fallback.
    let mut param = FixedParam::numeric(38, 0, 1, 12_345_678_901_234_567_890);
    set_source_numeric(stmt, 38, 0);
    assert_eq!(param.bind(stmt, SQL_DECIMAL, 38, 0), SQL_SUCCESS, "bind");
    assert_bound_rejected(&config, stmt, "22003", "no wide-decimal capability");
}

#[test]
fn bind_parameter_numeric_struct_character_target_success() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // 123.45 renders as canonical ODBC numeric text at the source scale.
    let mut param = FixedParam::numeric(5, 2, 1, 12_345);
    set_source_numeric(stmt, 5, 2);
    assert_eq!(param.bind(stmt, SQL_VARCHAR, 6, 0), SQL_SUCCESS, "bind");
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_C_NUMERIC -> SQL_VARCHAR");
    assert!(
        config.reported().contains("'123.45'"),
        "the mock substitutes the rendered text: {}",
        config.reported()
    );
}

#[test]
fn bind_parameter_numeric_struct_character_target_over_length_is_22001() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // "-123.45" is 7 characters; the column holds 6.
    let mut param = FixedParam::numeric(5, 2, 0, 12_345);
    set_source_numeric(stmt, 5, 2);
    assert_eq!(param.bind(stmt, SQL_VARCHAR, 6, 0), SQL_SUCCESS, "bind");
    assert_bound_rejected(
        &config,
        stmt,
        "22001",
        "character target over the column length",
    );
}

#[test]
fn bind_parameter_numeric_struct_wide_character_target_counts_characters() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // "-123.45" is 7 characters, so it fits a 7-character wide column.
    let mut wide = FixedParam::numeric(5, 2, 0, 12_345);
    set_source_numeric(stmt, 5, 2);
    assert_eq!(wide.bind(stmt, SQL_WVARCHAR, 7, 0), SQL_SUCCESS, "bind");
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "wide character target fits 7 characters");

    // A 6-character column is the character-count right truncation.
    let mut narrow = FixedParam::numeric(5, 2, 0, 12_345);
    assert_eq!(narrow.bind(stmt, SQL_WVARCHAR, 6, 0), SQL_SUCCESS, "rebind");
    assert_bound_rejected(
        &config,
        stmt,
        "22001",
        "wide character target over the column length",
    );
}

#[test]
fn bind_parameter_numeric_struct_bit_accepts_zero_and_one() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut one = FixedParam::numeric(1, 0, 1, 1);
    set_source_numeric(stmt, 1, 0);
    assert_eq!(one.bind(stmt, SQL_BIT, 1, 0), SQL_SUCCESS, "bind one");
    // The zero-safe probe keeps a `0`-valued parameter from matching the
    // mock's empty-result `where 1 = 0` shape.
    let mut query = ZERO_SAFE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_C_NUMERIC 1 -> SQL_BIT");

    let mut zero = FixedParam::numeric(1, 0, 1, 0);
    assert_eq!(zero.bind(stmt, SQL_BIT, 1, 0), SQL_SUCCESS, "bind zero");
    let mut query = ZERO_SAFE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_C_NUMERIC 0 -> SQL_BIT");
}

#[test]
fn bind_parameter_numeric_struct_bit_fraction_is_22001() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // 1.5 is between 0 and 2 but not 1: fractional truncation.
    let mut param = FixedParam::numeric(2, 1, 1, 15);
    set_source_numeric(stmt, 2, 1);
    assert_eq!(param.bind(stmt, SQL_BIT, 1, 0), SQL_SUCCESS, "bind");
    assert_bound_rejected(&config, stmt, "22001", "SQL_C_NUMERIC 1.5 -> SQL_BIT");
}

#[test]
fn bind_parameter_numeric_struct_bit_out_of_range_is_22003() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut two = FixedParam::numeric(1, 0, 1, 2);
    set_source_numeric(stmt, 1, 0);
    assert_eq!(two.bind(stmt, SQL_BIT, 1, 0), SQL_SUCCESS, "bind 2");
    assert_bound_rejected(&config, stmt, "22003", "SQL_C_NUMERIC 2 -> SQL_BIT");

    let mut negative = FixedParam::numeric(1, 0, 0, 1);
    assert_eq!(negative.bind(stmt, SQL_BIT, 1, 0), SQL_SUCCESS, "bind -1");
    assert_bound_rejected(&config, stmt, "22003", "SQL_C_NUMERIC -1 -> SQL_BIT");
}

#[test]
fn bind_parameter_numeric_struct_approximate_target_success() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut param = FixedParam::numeric(5, 2, 1, 12_345);
    set_source_numeric(stmt, 5, 2);
    assert_eq!(param.bind(stmt, SQL_DOUBLE, 15, 0), SQL_SUCCESS, "bind");
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_C_NUMERIC -> SQL_DOUBLE");
}

#[test]
fn bind_parameter_numeric_struct_single_field_interval_is_hyc00() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The single-field interval target stays a defined-but-deferred pair.
    let mut param = FixedParam::numeric(1, 0, 1, 1);
    set_source_numeric(stmt, 1, 0);
    assert_eq!(
        param.bind(stmt, SQL_INTERVAL_DAY, 10, 0),
        SQL_SUCCESS,
        "bind"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "HYC00",
        "SQL_C_NUMERIC -> SQL_INTERVAL_DAY is deferred",
    );
}

#[test]
fn bind_parameter_numeric_struct_multi_field_interval_is_07006() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut param = FixedParam::numeric(1, 0, 1, 1);
    set_source_numeric(stmt, 1, 0);
    assert_eq!(
        param.bind(stmt, SQL_INTERVAL_DAY_TO_SECOND, 10, 0),
        SQL_SUCCESS,
        "bind"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "07006",
        "SQL_C_NUMERIC -> SQL_INTERVAL_DAY_TO_SECOND is undefined",
    );
}

#[test]
fn bind_parameter_numeric_struct_date_target_is_07006() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut param = FixedParam::numeric(1, 0, 1, 1);
    set_source_numeric(stmt, 1, 0);
    assert_eq!(param.bind(stmt, SQL_TYPE_DATE, 10, 0), SQL_SUCCESS, "bind");
    assert_bound_rejected(
        &config,
        stmt,
        "07006",
        "SQL_C_NUMERIC -> SQL_TYPE_DATE is undefined",
    );
}

#[test]
fn bind_parameter_numeric_struct_ignores_the_length_indicator() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The driver assumes the buffer is the C type's size whatever the
    // indicator says, so indicators 0 and 1 still read the full 19 bytes.
    for indicator in [0, 1] {
        let mut param = FixedParam::numeric(5, 2, 1, 12_345).with_indicator(indicator);
        set_source_numeric(stmt, 5, 2);
        assert_eq!(
            param.bind(stmt, SQL_DECIMAL, 5, 2),
            SQL_SUCCESS,
            "bind indicator {indicator}"
        );
        assert_eq!(
            exec_bound(stmt),
            SQL_SUCCESS,
            "indicator {indicator}: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_one_row(stmt, &format!("indicator {indicator} reads 19 bytes"));
    }
}

#[test]
fn bind_parameter_numeric_struct_null_data_binds_a_null() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut param = FixedParam::numeric_null();
    set_source_numeric(stmt, 5, 2);
    assert_eq!(
        param.bind(stmt, SQL_DECIMAL, 5, 2),
        SQL_SUCCESS,
        "bind null"
    );
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_NULL_DATA parameter");
    assert!(
        config.reported().contains("1 = NULL"),
        "the mock substitutes NULL: {}",
        config.reported()
    );
}

#[test]
fn bind_parameter_default_c_type_resolves_before_classification() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // SQL_C_DEFAULT on SQL_VARCHAR resolves to SQL_C_CHAR (text), not a
    // deferred C type of its own.
    let mut text = Param::char("3");
    text.value_type = SQL_C_DEFAULT;
    assert_eq!(
        text.bind(stmt, SQL_VARCHAR, 20, 0),
        SQL_SUCCESS,
        "bind default varchar"
    );
    let before = config.reported();
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_C_DEFAULT -> SQL_VARCHAR");
    let reported = config.reported();
    assert!(
        reported[before.len()..].contains("1 = '3'"),
        "default varchar is sent as text: {}",
        &reported[before.len()..]
    );

    // SQL_C_DEFAULT on SQL_INTEGER resolves to SQL_C_SLONG (integer).
    let mut integer = FixedParam::raw(SQL_C_DEFAULT, &3i32.to_le_bytes());
    assert_eq!(
        integer.bind(stmt, SQL_INTEGER, 10, 0),
        SQL_SUCCESS,
        "bind default integer"
    );
    let before = config.reported();
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_C_DEFAULT -> SQL_INTEGER");
    let reported = config.reported();
    assert!(
        reported[before.len()..].contains("1 = 3"),
        "default integer is sent as an integer: {}",
        &reported[before.len()..]
    );
}

#[test]
fn bind_parameter_input_default_unknown_sql_type() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let before = config.reported();

    let mut param = FixedParam::raw(SQL_C_DEFAULT, &1i32.to_le_bytes());
    assert_eq!(
        param.bind(stmt, 1234, 10, 0),
        SQL_ERROR,
        "an unknown ParameterType is rejected at bind"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY004", "unknown ParameterType");
    assert_eq!(
        config.reported(),
        before,
        "a bind must not reach the sidecar"
    );
}

#[test]
fn bind_parameter_default_c_type_covers_every_default_target() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // Character SQL targets resolve to SQL_C_CHAR / SQL_C_WCHAR.
    let mut varchar = Param::char("3");
    varchar.value_type = SQL_C_DEFAULT;
    assert_eq!(
        varchar.bind(stmt, SQL_VARCHAR, 20, 0),
        SQL_SUCCESS,
        "bind default varchar"
    );
    assert_bound_success(stmt, "SQL_C_DEFAULT -> SQL_VARCHAR");

    let mut wvarchar = Param::wide("3");
    wvarchar.value_type = SQL_C_DEFAULT;
    assert_eq!(
        wvarchar.bind(stmt, SQL_WVARCHAR, 20, 0),
        SQL_SUCCESS,
        "bind default wvarchar"
    );
    assert_bound_success(stmt, "SQL_C_DEFAULT -> SQL_WVARCHAR");

    // DECIMAL and NUMERIC resolve to SQL_C_CHAR.
    for parameter_type in [SQL_DECIMAL, SQL_NUMERIC] {
        let mut exact = Param::char("12.34");
        exact.value_type = SQL_C_DEFAULT;
        assert_eq!(
            exact.bind(stmt, parameter_type, 6, 2),
            SQL_SUCCESS,
            "bind default exact numeric {parameter_type}"
        );
        assert_bound_success(stmt, &format!("SQL_C_DEFAULT -> {parameter_type}"));
    }

    // The integer family resolves to its matching C integer width.
    let integer_cases: [(SQLSMALLINT, Vec<u8>); 4] = [
        (SQL_INTEGER, 3i32.to_le_bytes().to_vec()),
        (SQL_SMALLINT, 3i16.to_le_bytes().to_vec()),
        (SQL_TINYINT, vec![3u8]),
        (SQL_BIGINT, 3i64.to_le_bytes().to_vec()),
    ];
    for (parameter_type, bytes) in integer_cases {
        let mut param = FixedParam::raw(SQL_C_DEFAULT, &bytes);
        assert_eq!(
            param.bind(stmt, parameter_type, 10, 0),
            SQL_SUCCESS,
            "bind default integer {parameter_type}"
        );
        assert_bound_success(stmt, &format!("SQL_C_DEFAULT -> {parameter_type}"));
    }

    // Approximate and bit targets resolve to SQL_C_DOUBLE / SQL_C_FLOAT /
    // SQL_C_BIT.
    let approximate_cases: [(SQLSMALLINT, Vec<u8>); 3] = [
        (SQL_DOUBLE, 3.0f64.to_le_bytes().to_vec()),
        (SQL_FLOAT, 3.0f64.to_le_bytes().to_vec()),
        (SQL_REAL, 3.0f32.to_le_bytes().to_vec()),
    ];
    for (parameter_type, bytes) in approximate_cases {
        let mut param = FixedParam::raw(SQL_C_DEFAULT, &bytes);
        assert_eq!(
            param.bind(stmt, parameter_type, 10, 0),
            SQL_SUCCESS,
            "bind default approximate {parameter_type}"
        );
        assert_bound_success(stmt, &format!("SQL_C_DEFAULT -> {parameter_type}"));
    }
    let mut bit = FixedParam::raw(SQL_C_DEFAULT, &[1u8]);
    assert_eq!(
        bit.bind(stmt, SQL_BIT, 1, 0),
        SQL_SUCCESS,
        "bind default bit"
    );
    assert_bound_success(stmt, "SQL_C_DEFAULT -> SQL_BIT");

    // Datetime targets resolve to their matching C structure.
    let mut date = FixedParam::date(2024, 2, 29).with_type(SQL_C_DEFAULT);
    assert_eq!(
        date.bind(stmt, SQL_TYPE_DATE, 10, 0),
        SQL_SUCCESS,
        "bind default date"
    );
    assert_bound_success(stmt, "SQL_C_DEFAULT -> SQL_TYPE_DATE");

    let mut time = FixedParam::time(10, 30, 0).with_type(SQL_C_DEFAULT);
    assert_eq!(
        time.bind(stmt, SQL_TYPE_TIME, 8, 0),
        SQL_SUCCESS,
        "bind default time"
    );
    assert_bound_success(stmt, "SQL_C_DEFAULT -> SQL_TYPE_TIME");

    let mut timestamp = FixedParam::timestamp(2024, 2, 29, 10, 30, 0, 0).with_type(SQL_C_DEFAULT);
    assert_eq!(
        timestamp.bind(stmt, SQL_TYPE_TIMESTAMP, 23, 0),
        SQL_SUCCESS,
        "bind default timestamp"
    );
    assert_bound_success(stmt, "SQL_C_DEFAULT -> SQL_TYPE_TIMESTAMP");

    // Binary and GUID default targets bind; the mock and samples do not model
    // a binary parameter literal (HYC00), so the host-local conversion tests
    // cover their round trips.
    for parameter_type in [SQL_BINARY, SQL_VARBINARY] {
        let mut binary = FixedParam::raw(SQL_C_DEFAULT, &[1, 2, 3, 4]);
        assert_eq!(
            binary.bind(stmt, parameter_type, 4, 0),
            SQL_SUCCESS,
            "bind default binary {parameter_type}"
        );
    }
    let mut guid = FixedParam::raw(SQL_C_DEFAULT, &GUID);
    assert_eq!(
        guid.bind(stmt, SQL_GUID, 16, 0),
        SQL_SUCCESS,
        "bind default guid"
    );

    // An interval target resolves to the matching interval C type.
    let mut interval =
        FixedParam::interval(SQL_C_INTERVAL_YEAR, 0, [1, 0, 0, 0, 0]).with_type(SQL_C_DEFAULT);
    assert_eq!(
        interval.bind(stmt, SQL_INTERVAL_YEAR, 32, 0),
        SQL_SUCCESS,
        "bind default interval"
    );
    assert_bound_success(stmt, "SQL_C_DEFAULT -> SQL_INTERVAL_YEAR");
}

#[test]
fn bind_parameter_character_interval_literal_converts_to_the_target_literal() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut literal = Param::char("INTERVAL '1' YEAR");
    assert_eq!(
        literal.bind(stmt, SQL_INTERVAL_YEAR, 32, 0),
        SQL_SUCCESS,
        "bind character interval"
    );
    let before = config.reported();
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "INTERVAL '1' YEAR -> SQL_INTERVAL_YEAR");
    let reported = config.reported();
    assert!(
        reported[before.len()..].contains("1 = '1'"),
        "the target literal text rides the text cell: {}",
        &reported[before.len()..]
    );
}

#[test]
fn bind_parameter_character_interval_overflow_is_22015() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut overflow = Param::char("INTERVAL '123' YEAR(3)");
    assert_eq!(
        overflow.bind(stmt, SQL_INTERVAL_YEAR, 32, 0),
        SQL_SUCCESS,
        "bind character interval overflow"
    );
    assert_bound_rejected(&config, stmt, "22015", "leading precision loss is 22015");
}

#[test]
fn bind_parameter_character_interval_invalid_is_22018() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut invalid = Param::char("INTERVAL '1' MONTH");
    assert_eq!(
        invalid.bind(stmt, SQL_INTERVAL_YEAR, 32, 0),
        SQL_SUCCESS,
        "bind character interval invalid"
    );
    assert_bound_rejected(
        &config,
        stmt,
        "22018",
        "a mismatched qualifier is not a valid interval literal",
    );
}

#[test]
fn bind_parameter_interval_sources_convert_to_character_exact_and_same_class() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // Character target.
    let mut character = FixedParam::interval(SQL_C_INTERVAL_YEAR, 0, [63, 0, 0, 0, 0]);
    assert_eq!(
        character.bind(stmt, SQL_VARCHAR, 2, 0),
        SQL_SUCCESS,
        "bind interval -> varchar"
    );
    let before = config.reported();
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_C_INTERVAL_YEAR -> SQL_VARCHAR");
    let reported = config.reported();
    assert!(
        reported[before.len()..].contains("1 = '63'"),
        "interval text: {}",
        &reported[before.len()..]
    );

    // Exact numeric target.
    let mut numeric = FixedParam::interval(SQL_C_INTERVAL_YEAR, 0, [63, 0, 0, 0, 0]);
    assert_eq!(
        numeric.bind(stmt, SQL_INTEGER, 2, 0),
        SQL_SUCCESS,
        "bind interval -> integer"
    );
    let before = config.reported();
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_C_INTERVAL_YEAR -> SQL_INTEGER");
    let reported = config.reported();
    assert!(
        reported[before.len()..].contains("1 = 63"),
        "interval integer: {}",
        &reported[before.len()..]
    );

    // Same-class interval target: the converted value is the target literal
    // text in the text cell with the interval sql_type.
    let mut same_class = FixedParam::interval(SQL_C_INTERVAL_YEAR, 0, [63, 0, 0, 0, 0]);
    assert_eq!(
        same_class.bind(stmt, SQL_INTERVAL_YEAR, 32, 0),
        SQL_SUCCESS,
        "bind interval -> interval"
    );
    let before = config.reported();
    assert_eq!(
        exec_bound(stmt),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_one_row(stmt, "SQL_C_INTERVAL_YEAR -> SQL_INTERVAL_YEAR");
    let reported = config.reported();
    assert!(
        reported[before.len()..].contains("1 = '63'"),
        "same-class interval text: {}",
        &reported[before.len()..]
    );
}
