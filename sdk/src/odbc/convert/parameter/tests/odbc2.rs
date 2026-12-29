use super::*;

#[test]
fn odbc2_numeric_c_types_convert_like_the_3x_signed_aliases() {
    let mut indicator: SQLLEN = 0;

    // Success for 4 -> SQL_INTEGER, 5 -> SQL_SMALLINT, -6 -> SQL_TINYINT.
    let mut long: i32 = 42;
    let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_INTEGER);
    assert_eq!(
        materialize_one(apd).expect("long to integer"),
        value::Kind::Integer(42)
    );
    let mut short: i16 = 42;
    let apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_SMALLINT);
    assert_eq!(
        materialize_one(apd).expect("short to smallint"),
        value::Kind::Integer(42)
    );
    let mut tiny: i8 = 42;
    let apd = struct_binding(&mut tiny, &mut indicator, SQL_C_TINYINT, SQL_TINYINT);
    assert_eq!(
        materialize_one(apd).expect("tinyint to tinyint"),
        value::Kind::Integer(42)
    );

    // Each C type accepts its full signed range: i32 -> SQL_BIGINT,
    // i16 -> SQL_INTEGER, i8 -> SQL_SMALLINT.
    for (long, short, tiny) in [(i32::MIN, i16::MIN, i8::MIN), (i32::MAX, i16::MAX, i8::MAX)] {
        let mut long = long;
        let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_BIGINT);
        assert_eq!(
            materialize_one(apd).expect("long range"),
            value::Kind::Integer(i64::from(long))
        );
        let mut short = short;
        let apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_INTEGER);
        assert_eq!(
            materialize_one(apd).expect("short range"),
            value::Kind::Integer(i64::from(short))
        );
        let mut tiny = tiny;
        let apd = struct_binding(&mut tiny, &mut indicator, SQL_C_TINYINT, SQL_SMALLINT);
        assert_eq!(
            materialize_one(apd).expect("tiny range"),
            value::Kind::Integer(i64::from(tiny))
        );
    }

    // The length/indicator is ignored for a fixed read: the whole 4-byte
    // buffer is read whether the indicator says 0 or 1.
    for declared in [0, 1] {
        let mut long: i32 = -7;
        let mut apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_BIGINT);
        apd.buffer_length = declared;
        indicator = declared;
        assert_eq!(
            materialize_one(apd).expect("long fixed read"),
            value::Kind::Integer(-7),
            "indicator {declared}"
        );
    }
}

#[test]
fn odbc2_numeric_c_ids_follow_the_c_to_sql_numeric_rows() {
    use crate::odbc::convert::types::{
        SQL_INTERVAL_DAY, SQL_INTERVAL_DAY_TO_SECOND, SQL_INTERVAL_HOUR, SQL_INTERVAL_MONTH,
    };

    let mut indicator: SQLLEN = 0;

    // Character target: the rendered digits must fit ColumnSize (22001).
    let mut long: i32 = 12_345;
    let mut apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_VARCHAR);
    apd.column_size = 5;
    assert_eq!(
        materialize_one(apd).expect("long text"),
        value::Kind::Text("12345".to_owned())
    );
    let mut apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_VARCHAR);
    apd.column_size = 4;
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");

    let mut short: i16 = 1234;
    let mut apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_VARCHAR);
    apd.column_size = 4;
    assert_eq!(
        materialize_one(apd).expect("short text"),
        value::Kind::Text("1234".to_owned())
    );
    let mut apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_VARCHAR);
    apd.column_size = 3;
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");

    let mut tiny: i8 = 100;
    let mut apd = struct_binding(&mut tiny, &mut indicator, SQL_C_TINYINT, SQL_VARCHAR);
    apd.column_size = 3;
    assert_eq!(
        materialize_one(apd).expect("tiny text"),
        value::Kind::Text("100".to_owned())
    );
    let mut apd = struct_binding(&mut tiny, &mut indicator, SQL_C_TINYINT, SQL_VARCHAR);
    apd.column_size = 2;
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");

    // Whole-digit loss to SQL_TINYINT is 22003.
    let mut long: i32 = 1000;
    let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_TINYINT);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22003");
    let mut short: i16 = 1000;
    let apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_TINYINT);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22003");

    // A decimal target pads the scale: 42 -> 42.00.
    let mut long: i32 = 42;
    let mut apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_DECIMAL);
    apd.column_size = 5;
    apd.decimal_digits = 2;
    assert_eq!(
        materialize_one(apd).expect("decimal"),
        value::Kind::DecimalValue(DecimalValue {
            unscaled: 4200,
            scale: 2,
            unscaled_be: Vec::new(),
        })
    );

    // Approximate targets accept every value from these sources.
    let mut long: i32 = 42;
    let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_DOUBLE);
    assert_eq!(
        materialize_one(apd).expect("long double"),
        value::Kind::DoubleValue(42.0)
    );
    let mut short: i16 = -42;
    let apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_DOUBLE);
    assert_eq!(
        materialize_one(apd).expect("short double"),
        value::Kind::DoubleValue(-42.0)
    );
    let mut tiny: i8 = 42;
    let apd = struct_binding(&mut tiny, &mut indicator, SQL_C_TINYINT, SQL_DOUBLE);
    assert_eq!(
        materialize_one(apd).expect("tiny double"),
        value::Kind::DoubleValue(42.0)
    );

    // Bit: 0 and 1 convert; 2 and -1 are out of range (22003).
    for (value, expected) in [(1, true), (0, false)] {
        let mut long: i32 = value;
        let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_BIT);
        assert_eq!(
            materialize_one(apd).expect("bit"),
            value::Kind::Bit(expected),
            "value {value}"
        );
    }
    for value in [2, -1] {
        let mut long: i32 = value;
        let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_BIT);
        assert_eq!(
            materialize_one(apd).unwrap_err().sql_state,
            "22003",
            "value {value}"
        );
    }

    // A defined single-field interval pair is deferred (HYC00); a
    // multi-field interval and a non-numeric target are undefined (07006).
    let mut long: i32 = 42;
    for target in [SQL_INTERVAL_DAY, SQL_INTERVAL_MONTH, SQL_INTERVAL_HOUR] {
        let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, target);
        assert_eq!(
            materialize_one(apd).unwrap_err().sql_state,
            "HYC00",
            "target {target}"
        );
    }
    let mut short: i16 = 42;
    let apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_INTERVAL_DAY);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "HYC00");
    let mut tiny: i8 = 42;
    let apd = struct_binding(&mut tiny, &mut indicator, SQL_C_TINYINT, SQL_INTERVAL_HOUR);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "HYC00");

    let apd = struct_binding(
        &mut long,
        &mut indicator,
        SQL_C_LONG,
        SQL_INTERVAL_DAY_TO_SECOND,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
    let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_TYPE_DATE);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
}

#[test]
fn odbc2_numeric_c_ids_read_by_argument_position() {
    let mut indicator: SQLLEN = 0;

    // The same values also name SQL types; the C reading selects the source
    // rows. A 4-byte 65536 does not fit SQL_SMALLINT, so a two-byte SQL
    // reading (which would see zero) cannot be what produced the result.
    let mut long: i32 = 65_536;
    let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_SMALLINT);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22003");

    // The overlap cases still bind and convert successfully.
    let mut long: i32 = 42;
    let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_SMALLINT);
    assert_eq!(
        materialize_one(apd).expect("(4, SQL_SMALLINT)"),
        value::Kind::Integer(42)
    );
    let mut short: i16 = 42;
    let apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_INTEGER);
    assert_eq!(
        materialize_one(apd).expect("(5, SQL_INTEGER)"),
        value::Kind::Integer(42)
    );
    let mut tiny: i8 = 42;
    let apd = struct_binding(&mut tiny, &mut indicator, SQL_C_TINYINT, SQL_TINYINT);
    assert_eq!(
        materialize_one(apd).expect("(-6, SQL_TINYINT)"),
        value::Kind::Integer(42)
    );
}

#[test]
fn odbc2_numeric_c_ids_decode_data_at_execution_and_indicator_modes() {
    // The assembled chunk decodes at the C type's signed width.
    let apd = binding(SQL_C_LONG, SQL_INTEGER);
    // SAFETY: the slice is exactly the C type's size.
    let long = unsafe { input_from_bytes(&apd, &(-7i32).to_le_bytes()) }.expect("long");
    assert!(matches!(long, InputValue::Integer(-7)));
    let apd = binding(SQL_C_SHORT, SQL_SMALLINT);
    // SAFETY: the slice is exactly the C type's size.
    let short = unsafe { input_from_bytes(&apd, &(-300i16).to_le_bytes()) }.expect("short");
    assert!(matches!(short, InputValue::Integer(-300)));
    let apd = binding(SQL_C_TINYINT, SQL_TINYINT);
    // SAFETY: the slice is exactly the C type's size.
    let tiny = unsafe { input_from_bytes(&apd, &(-5i8).to_le_bytes()) }.expect("tiny");
    assert!(matches!(tiny, InputValue::Integer(-5)));

    // SQL_NULL_DATA binds a NULL parameter without reading the buffer.
    let mut null_indicator: SQLLEN = SQL_NULL_DATA;
    let mut apd = binding(SQL_C_LONG, SQL_BIGINT);
    apd.value = 0;
    apd.indicator = (&mut null_indicator as *mut SQLLEN) as usize;
    // SAFETY: the NULL binding's value buffer is never read.
    let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("null parameter");
    assert!(parameters[0].value.as_ref().expect("cell").null);

    // A data-at-execution marker is not read as an ordinary length.
    let mut data_at_exec: SQLLEN = SQL_DATA_AT_EXEC;
    let mut apd = binding(SQL_C_LONG, SQL_INTEGER);
    apd.indicator = (&mut data_at_exec as *mut SQLLEN) as usize;
    // SAFETY: the data-at-execution binding's value buffer is not read.
    let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("data at execution");
    assert_eq!(error.sql_state, "HYC00");

    // SQL_DEFAULT_PARAM is 07S01.
    let mut default: SQLLEN = SQL_DEFAULT_PARAM;
    let mut apd = binding(SQL_C_LONG, SQL_INTEGER);
    apd.indicator = (&mut default as *mut SQLLEN) as usize;
    let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("default parameter");
    assert_eq!(error.sql_state, "07S01");
}
