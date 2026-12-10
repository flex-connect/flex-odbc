//! SDK conformance: `SQLBindParameter` input conversions from character C data
//! (`SQL_C_CHAR`, `SQL_C_WCHAR`) to exact numeric (`SQL_DECIMAL`,
//! `SQL_NUMERIC`) and timestamp (`SQL_TIMESTAMP`, `SQL_TYPE_TIMESTAMP`) SQL
//! targets.
//!
//! The host converts the bound text in `SQLExecDirect`/`SQLExecute` before the
//! execute request is sent (ADR 0004); the mocked sidecar observes only a
//! successfully converted value. The reference digest, the resolved conversion
//! rules, and the expected states are in
//! `docs/test-specs/phase-3/sql-bind-parameter.md`.

use std::ffi::c_void;

use flex_odbc_test_harness::*;

const SQL_C_CHAR: SQLSMALLINT = 1;
const SQL_C_WCHAR: SQLSMALLINT = -8;
const SQL_DECIMAL: SQLSMALLINT = 3;
const SQL_NUMERIC: SQLSMALLINT = 2;
const SQL_TIMESTAMP: SQLSMALLINT = 11;
const SQL_TYPE_TIMESTAMP: SQLSMALLINT = 93;
const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

/// The mock's parameterized lookup shape.
const LOOKUP: &[u8] = b"select name from customers where customer_id = ?\0";

/// A one-row, one-column result that proves the converted parameter reached the
/// sidecar without asserting the value's rendering.
const NULLABLE: &[u8] = b"select cast(null as int) as nullable_value where 1 = ?\0";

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
