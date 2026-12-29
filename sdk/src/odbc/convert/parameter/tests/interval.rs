use super::*;

#[test]
fn interval_character_lengths_follow_the_type() {
    let types = [
        SQL_C_INTERVAL_YEAR,
        SQL_C_INTERVAL_MONTH,
        SQL_C_INTERVAL_DAY,
        SQL_C_INTERVAL_HOUR,
        SQL_C_INTERVAL_MINUTE,
        SQL_C_INTERVAL_SECOND,
        SQL_C_INTERVAL_YEAR_TO_MONTH,
        SQL_C_INTERVAL_DAY_TO_HOUR,
        SQL_C_INTERVAL_DAY_TO_MINUTE,
        SQL_C_INTERVAL_DAY_TO_SECOND,
        SQL_C_INTERVAL_HOUR_TO_MINUTE,
        SQL_C_INTERVAL_HOUR_TO_SECOND,
        SQL_C_INTERVAL_MINUTE_TO_SECOND,
    ];
    for value_type in types {
        let display = interval_display_length(value_type);
        let mut slots = [0u32; 5];
        slots[interval_leading_slot(value_type)] = 63;

        let mut bytes = interval_struct(value_type as u16, 0, slots);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let mut apd = byte_binding(&mut bytes, &mut indicator, value_type, SQL_VARCHAR);
        apd.column_size = display;
        assert!(
            materialize_one(apd).is_ok(),
            "C type {value_type} at the display length {display}"
        );

        let mut bytes = interval_struct(value_type as u16, 0, slots);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let mut apd = byte_binding(&mut bytes, &mut indicator, value_type, SQL_VARCHAR);
        apd.column_size = display - 1;
        assert_eq!(
            materialize_one(apd).unwrap_err().sql_state,
            "22001",
            "C type {value_type} below the display length {display}"
        );
    }
}

#[test]
fn interval_wide_character_counts_characters() {
    let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let mut apd = byte_binding(
        &mut bytes,
        &mut indicator,
        SQL_C_INTERVAL_YEAR,
        SQL_WVARCHAR,
    );
    apd.column_size = 2;
    assert!(
        materialize_one(apd).is_ok(),
        "two wide characters hold \"63\""
    );

    let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let mut apd = byte_binding(
        &mut bytes,
        &mut indicator,
        SQL_C_INTERVAL_YEAR,
        SQL_WVARCHAR,
    );
    apd.column_size = 1;
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
}

#[test]
fn interval_negative_character_reserves_the_sign() {
    let mut bytes = interval_struct(1, 1, [63, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let mut apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_VARCHAR);
    apd.column_size = 3;
    assert_eq!(
        materialize_one(apd).expect("negative year text"),
        value::Kind::Text("-63".to_owned())
    );

    let mut bytes = interval_struct(1, 1, [63, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let mut apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_VARCHAR);
    apd.column_size = 2;
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
}

#[test]
fn interval_single_field_to_exact_numeric() {
    let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_INTEGER);
    assert_eq!(
        materialize_one(apd).expect("positive year -> integer"),
        value::Kind::Integer(63)
    );

    let mut bytes = interval_struct(1, 1, [63, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_INTEGER);
    assert_eq!(
        materialize_one(apd).expect("negative year -> integer"),
        value::Kind::Integer(-63)
    );

    let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_TINYINT);
    assert_eq!(
        materialize_one(apd).expect("year -> tinyint"),
        value::Kind::Integer(63)
    );

    let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let mut apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_DECIMAL);
    apd.column_size = 2;
    assert_eq!(
        materialize_one(apd).expect("year -> decimal"),
        value::Kind::DecimalValue(DecimalValue {
            unscaled: 63,
            scale: 0,
            unscaled_be: Vec::new(),
        })
    );
}

#[test]
fn interval_single_field_whole_digit_truncation_is_22003() {
    let mut bytes = interval_struct(1, 0, [99, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let mut apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_DECIMAL);
    apd.column_size = 1;
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22003");
}

#[test]
fn interval_single_field_fraction_to_integer_succeeds() {
    let mut bytes = interval_struct(6, 0, [0, 0, 0, 59, 163_000_000]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = byte_binding(
        &mut bytes,
        &mut indicator,
        SQL_C_INTERVAL_SECOND,
        SQL_INTEGER,
    );
    assert_eq!(
        materialize_one(apd).expect("the fraction is dropped"),
        value::Kind::Integer(59)
    );
}

#[test]
fn interval_multi_field_to_exact_numeric_is_07006() {
    let mut bytes = interval_struct(10, 0, [63, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = byte_binding(
        &mut bytes,
        &mut indicator,
        SQL_C_INTERVAL_DAY_TO_SECOND,
        SQL_INTEGER,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");

    let mut bytes = interval_struct(10, 0, [63, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let mut apd = byte_binding(
        &mut bytes,
        &mut indicator,
        SQL_C_INTERVAL_DAY_TO_SECOND,
        SQL_DECIMAL,
    );
    apd.column_size = 10;
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
}

#[test]
fn interval_same_class_target_succeeds() {
    let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = byte_binding(
        &mut bytes,
        &mut indicator,
        SQL_C_INTERVAL_YEAR,
        SQL_INTERVAL_YEAR,
    );
    assert!(
        materialize_one(apd).is_ok(),
        "SQL_C_INTERVAL_YEAR -> SQL_INTERVAL_YEAR"
    );

    let mut bytes = interval_struct(10, 0, [63, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = byte_binding(
        &mut bytes,
        &mut indicator,
        SQL_C_INTERVAL_DAY_TO_SECOND,
        SQL_INTERVAL_DAY_TO_SECOND,
    );
    assert!(
        materialize_one(apd).is_ok(),
        "SQL_C_INTERVAL_DAY_TO_SECOND -> SQL_INTERVAL_DAY_TO_SECOND"
    );
}

#[test]
fn interval_field_truncation_is_22015() {
    // The DAY_TO_MINUTE target does not carry the SECOND field.
    let mut bytes = interval_struct(10, 0, [63, 0, 0, 30, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = byte_binding(
        &mut bytes,
        &mut indicator,
        SQL_C_INTERVAL_DAY_TO_SECOND,
        SQL_INTERVAL_DAY_TO_MINUTE,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22015");
}

#[test]
fn interval_leading_precision_overflow_is_22015() {
    let mut bytes = interval_struct(1, 0, [123, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = byte_binding(
        &mut bytes,
        &mut indicator,
        SQL_C_INTERVAL_YEAR,
        SQL_INTERVAL_YEAR,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22015");
}

#[test]
fn interval_seconds_precision_truncation_is_22015() {
    let mut bytes = interval_struct(6, 0, [0, 0, 0, 0, 123_456_000]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let mut apd = byte_binding(
        &mut bytes,
        &mut indicator,
        SQL_C_INTERVAL_SECOND,
        SQL_INTERVAL_SECOND,
    );
    apd.decimal_digits = 3;
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22015");

    let mut bytes = interval_struct(6, 0, [0, 0, 0, 0, 123_456_000]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let mut apd = byte_binding(
        &mut bytes,
        &mut indicator,
        SQL_C_INTERVAL_SECOND,
        SQL_INTERVAL_SECOND,
    );
    apd.decimal_digits = 6;
    assert!(
        materialize_one(apd).is_ok(),
        "six fractional digits fit the default seconds precision"
    );
}

#[test]
fn interval_cross_class_target_is_07006() {
    let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = byte_binding(
        &mut bytes,
        &mut indicator,
        SQL_C_INTERVAL_YEAR,
        SQL_INTERVAL_DAY,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");

    let mut bytes = interval_struct(3, 0, [63, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = byte_binding(
        &mut bytes,
        &mut indicator,
        SQL_C_INTERVAL_DAY,
        SQL_INTERVAL_YEAR,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
}

#[test]
fn interval_approximate_target_is_07006() {
    for target in [SQL_REAL, SQL_DOUBLE] {
        let mut bytes = interval_struct(3, 0, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_DAY, target);
        assert_eq!(
            materialize_one(apd).unwrap_err().sql_state,
            "07006",
            "target {target}"
        );
    }
}

#[test]
fn interval_bit_binary_temporal_guid_targets_are_07006() {
    for target in [SQL_BIT, SQL_BINARY, SQL_TYPE_DATE, SQL_TIMESTAMP, SQL_GUID] {
        let mut bytes = interval_struct(3, 0, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_DAY, target);
        assert_eq!(
            materialize_one(apd).unwrap_err().sql_state,
            "07006",
            "target {target}"
        );
    }
}

#[test]
fn interval_ignores_indicator_and_buffer_length() {
    for indicator in [0, 99, SQLLEN::from(SQL_NTS)] {
        for buffer_length in [0, 1] {
            let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
            let mut indicator = indicator;
            let mut apd =
                byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_VARCHAR);
            apd.column_size = 2;
            apd.buffer_length = buffer_length;
            assert_eq!(
                materialize_one(apd).expect("the 28 bytes are read"),
                value::Kind::Text("63".to_owned()),
                "indicator {indicator}, buffer length {buffer_length}"
            );
        }
    }
}

#[test]
fn interval_null_data_is_null() {
    // The family check precedes the NULL value: a defined pair is a NULL
    // parameter and an undefined pair is 07006.
    let mut indicator: SQLLEN = SQL_NULL_DATA;
    let mut apd = binding(SQL_C_INTERVAL_YEAR, SQL_VARCHAR);
    apd.column_size = 2;
    apd.value = 0;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    // SAFETY: a NULL parameter reads no value buffer.
    let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("null parameter");
    let cell = parameters[0].value.as_ref().expect("a cell");
    assert!(cell.null);
    assert!(cell.value.is_none());

    let mut indicator: SQLLEN = SQL_NULL_DATA;
    let mut apd = binding(SQL_C_INTERVAL_YEAR, SQL_REAL);
    apd.value = 0;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    // SAFETY: a NULL parameter reads no value buffer.
    let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("an undefined pair");
    assert_eq!(error.sql_state, "07006");
}

#[test]
fn interval_default_param_is_07s01() {
    let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = SQL_DEFAULT_PARAM;
    let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_VARCHAR);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07S01");
}

#[test]
fn interval_data_at_execution_pair_check() {
    let bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
    let assembled = BTreeMap::from([(1, Some(bytes.to_vec()))]);

    // A defined pair assembles the 28 bytes and converts them.
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    let mut apd = binding(SQL_C_INTERVAL_YEAR, SQL_VARCHAR);
    apd.column_size = 2;
    apd.value = 0;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    // SAFETY: the assembled bytes are the 28-byte SQL_INTERVAL_STRUCT.
    let parameters =
        unsafe { parameter_values_with_data_at_execution(&[(1, apd)], Some(&assembled), false, 0) }
            .expect("assembled interval");
    assert_eq!(kind_of(&parameters[0]), &value::Kind::Text("63".to_owned()));

    // An undefined pair is 07006 at the pair check before the assembled
    // value is decoded.
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    let mut apd = binding(SQL_C_INTERVAL_YEAR, SQL_REAL);
    apd.value = 0;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    // SAFETY: the pair check rejects before the assembled bytes are decoded.
    let error =
        unsafe { parameter_values_with_data_at_execution(&[(1, apd)], Some(&assembled), false, 0) }
            .expect_err("an undefined pair");
    assert_eq!(error.sql_state, "07006");
}
