use super::*;

#[test]
fn a_null_indicator_becomes_a_null_cell() {
    let mut indicator: SQLLEN = SQL_NULL_DATA;
    let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    // SAFETY: the indicator above outlives the call; the value pointer is
    // null, which is what a NULL binding stores.
    let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
    let cell = parameters[0].value.as_ref().expect("a cell");
    assert!(cell.null);
    assert!(cell.value.is_none());
}

#[test]
fn a_null_indicator_reads_character_text_to_its_terminator() {
    let mut ansi = b"text\0".to_vec();
    let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
    apd.value = ansi.as_mut_ptr() as usize;
    apd.buffer_length = ansi.len() as SQLLEN;
    apd.indicator = 0;
    // SAFETY: the value buffer is NUL-terminated, so a null indicator reads
    // it as SQL_NTS without dereferencing an indicator.
    let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
    assert_eq!(
        kind_of(&parameters[0]),
        &value::Kind::Text("text".to_owned())
    );

    let mut wide: Vec<u8> = "wide"
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    wide.extend_from_slice(&[0, 0]);
    let mut apd = binding(SQL_C_WCHAR, SQL_VARCHAR);
    apd.value = wide.as_mut_ptr() as usize;
    apd.buffer_length = wide.len() as SQLLEN;
    apd.indicator = 0;
    // SAFETY: the value buffer is NUL-terminated in two-byte units.
    let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
    assert_eq!(
        kind_of(&parameters[0]),
        &value::Kind::Text("wide".to_owned())
    );
}

#[test]
fn a_null_indicator_reads_a_fixed_c_value_at_its_type_size() {
    let mut value: i64 = 42;
    let mut apd = binding(SQL_C_SBIGINT, SQL_BIGINT);
    apd.value = (&mut value as *mut i64) as usize;
    apd.indicator = 0;
    // SAFETY: the fixed buffer holds the C type's size; a null indicator is
    // read as an ordinary length, which the fixed read ignores.
    let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
    assert_eq!(kind_of(&parameters[0]), &value::Kind::Integer(42));
}

#[test]
fn character_decimal_text_converts_at_the_bound_precision_and_scale() {
    assert_eq!(
        decimal_text_result("1234.56", 6, 2).expect("decimal"),
        DecimalValue {
            unscaled: 123_456,
            scale: 2,
            unscaled_be: Vec::new(),
        }
    );
    assert_eq!(
        decimal_text_result("-1234.56", 6, 2).expect("negative decimal"),
        DecimalValue {
            unscaled: -123_456,
            scale: 2,
            unscaled_be: Vec::new(),
        }
    );
    assert_eq!(
        decimal_text_result("3", 3, 2).expect("scale padding"),
        DecimalValue {
            unscaled: 300,
            scale: 2,
            unscaled_be: Vec::new(),
        }
    );
    assert_eq!(
        decimal_text_result("1.5E2", 4, 1).expect("approximate literal"),
        DecimalValue {
            unscaled: 1_500,
            scale: 1,
            unscaled_be: Vec::new(),
        }
    );
    for (text, column_size, decimal_digits, expected) in [
        (
            " 3 ",
            2,
            0,
            DecimalValue {
                unscaled: 3,
                scale: 0,
                unscaled_be: Vec::new(),
            },
        ),
        (
            "+3",
            2,
            0,
            DecimalValue {
                unscaled: 3,
                scale: 0,
                unscaled_be: Vec::new(),
            },
        ),
        (
            "-3",
            2,
            0,
            DecimalValue {
                unscaled: -3,
                scale: 0,
                unscaled_be: Vec::new(),
            },
        ),
        (
            ".5",
            1,
            1,
            DecimalValue {
                unscaled: 5,
                scale: 1,
                unscaled_be: Vec::new(),
            },
        ),
        (
            "5.",
            2,
            0,
            DecimalValue {
                unscaled: 5,
                scale: 0,
                unscaled_be: Vec::new(),
            },
        ),
        (
            "+3.5",
            2,
            1,
            DecimalValue {
                unscaled: 35,
                scale: 1,
                unscaled_be: Vec::new(),
            },
        ),
    ] {
        assert_eq!(
            decimal_text_result(text, column_size, decimal_digits).expect(text),
            expected
        );
    }
}

#[test]
fn character_decimal_text_states_follow_the_character_table() {
    assert_eq!(
        decimal_text_result("1234.56", 6, 1)
            .expect_err("fractional truncation")
            .sql_state,
        "22001"
    );
    assert_eq!(
        decimal_text_result("3.56", 3, 1)
            .expect_err("fractional truncation")
            .sql_state,
        "22001"
    );
    assert_eq!(
        decimal_text_result("12345", 4, 0)
            .expect_err("whole-digit loss")
            .sql_state,
        "22001"
    );
    assert_eq!(
        decimal_text_result("123456789012345678901234567890123456789", 38, 0)
            .expect_err("out of range")
            .sql_state,
        "22003"
    );
    for text in ["abc", "12x", "1.2.3", "1e", "", "   "] {
        assert_eq!(
            decimal_text_result(text, 5, 2).expect_err(text).sql_state,
            "22018"
        );
    }

    // A huge exponent must not overflow the scale arithmetic: a positive
    // one is outside the representable domain and a negative one loses
    // every fractional digit.
    let huge_positive = format!("1E{}", "9".repeat(40));
    assert_eq!(
        decimal_text_result(&huge_positive, 38, 0)
            .expect_err("huge positive exponent")
            .sql_state,
        "22003"
    );
    let huge_negative = format!("1E-{}", "9".repeat(40));
    assert_eq!(
        decimal_text_result(&huge_negative, 38, 0)
            .expect_err("huge negative exponent")
            .sql_state,
        "22001"
    );

    // `i64::MIN` is representable; its positive magnitude is not.
    assert_eq!(
        decimal_text_result("-9223372036854775808", 19, 0).expect("i64::MIN decimal"),
        DecimalValue {
            unscaled: i64::MIN,
            scale: 0,
            unscaled_be: Vec::new(),
        }
    );
    assert_eq!(
        decimal_text_result("9223372036854775808", 19, 0)
            .expect_err("i64::MAX plus one")
            .sql_state,
        "22003"
    );
}

#[test]
fn character_timestamp_text_accepts_the_reference_literals() {
    let timestamp = timestamp_text_result("2024-02-29 10:30:00", SQL_TYPE_TIMESTAMP, 0)
        .expect("timestamp literal");
    assert_eq!(
        (
            timestamp.year,
            timestamp.month,
            timestamp.day,
            timestamp.hour,
            timestamp.minute,
            timestamp.second,
            timestamp.nanosecond,
        ),
        (2024, 2, 29, 10, 30, 0, 0)
    );

    let fractional = timestamp_text_result("2024-02-29 10:30:00.123456", SQL_TYPE_TIMESTAMP, 6)
        .expect("fractional seconds");
    assert_eq!(fractional.nanosecond, 123_456_000);

    let date = timestamp_text_result("2024-02-29", SQL_TYPE_TIMESTAMP, 0).expect("date literal");
    assert_eq!(
        (date.year, date.month, date.day, date.hour, date.nanosecond),
        (2024, 2, 29, 0, 0)
    );

    let time = timestamp_text_result("10:30:00", SQL_TYPE_TIMESTAMP, 0).expect("time literal");
    assert_eq!((time.hour, time.minute, time.second), (10, 30, 0));
    assert!((1..=9999).contains(&time.year));

    let blanked = timestamp_text_result("  2024-02-29 10:30:00  ", SQL_TYPE_TIMESTAMP, 0)
        .expect("surrounding blanks");
    assert_eq!(blanked.day, 29);

    let concise = timestamp_text_result("2024-02-29 10:30:00", SQL_TIMESTAMP, 0).expect("concise");
    assert_eq!(concise.year, 2024);
}

#[test]
fn character_timestamp_text_error_states_follow_the_character_table() {
    assert_eq!(
        timestamp_text_result("2024-02-29 10:30:00.123456", SQL_TYPE_TIMESTAMP, 3)
            .expect_err("six fractional digits")
            .sql_state,
        "22008"
    );
    assert_eq!(
        timestamp_text_result("2024-02-29 10:30:00.1", SQL_TYPE_TIMESTAMP, 0)
            .expect_err("one fractional digit")
            .sql_state,
        "22008"
    );
    for text in [
        "not-a-timestamp",
        "2024/02/29 10:30:00",
        "2024-02-29T10:30:00",
        "2024-02-30 10:30:00",
        "2024-13-01 00:00:00",
        "2024-02-29 24:00:00",
        "2024-02-29 10:60:00",
    ] {
        assert_eq!(
            timestamp_text_result(text, SQL_TYPE_TIMESTAMP, 0)
                .expect_err(text)
                .sql_state,
            "22018"
        );
    }
}

#[test]
fn character_text_converts_to_date_and_time_targets() {
    let mut buffer = b"2024-02-29\0".to_vec();
    let mut indicator: SQLLEN = 10;
    let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_DATE, 10, 0);
    assert_eq!(
        materialize_one(apd).expect("date text"),
        value::Kind::Date(DateValue {
            year: 2024,
            month: 2,
            day: 29,
        })
    );

    let mut buffer = b"2024-02-29 00:00:00\0".to_vec();
    let mut indicator: SQLLEN = 19;
    let apd = character_binding(&mut buffer, &mut indicator, SQL_DATE, 19, 0);
    assert_eq!(
        materialize_one(apd).expect("timestamp text -> date"),
        value::Kind::Date(DateValue {
            year: 2024,
            month: 2,
            day: 29,
        })
    );

    let mut buffer = b"10:30:00\0".to_vec();
    let mut indicator: SQLLEN = 8;
    let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_TIME, 8, 0);
    assert_eq!(
        materialize_one(apd).expect("time text"),
        value::Kind::Time(TimeValue {
            hour: 10,
            minute: 30,
            second: 0,
            nanosecond: 0,
        })
    );

    // A time literal's fraction is part of the literal: it is accepted at
    // any bound precision, unlike a timestamp literal's fraction.
    let mut buffer = b"10:30:00.5\0".to_vec();
    let mut indicator: SQLLEN = 10;
    let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_TIME, 10, 0);
    assert_eq!(
        materialize_one(apd).expect("time literal with a fraction"),
        value::Kind::Time(TimeValue {
            hour: 10,
            minute: 30,
            second: 0,
            nanosecond: 500_000_000,
        })
    );

    let mut buffer = b"10:30:00.123456\0".to_vec();
    let mut indicator: SQLLEN = 15;
    let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_TIME, 15, 3);
    assert_eq!(
        materialize_one(apd).expect("six time-literal fraction digits"),
        value::Kind::Time(TimeValue {
            hour: 10,
            minute: 30,
            second: 0,
            nanosecond: 123_456_000,
        })
    );

    // A time literal converted to a timestamp keeps the fraction and uses
    // the current date.
    let mut buffer = b"10:30:00.123456\0".to_vec();
    let mut indicator: SQLLEN = 15;
    let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_TIMESTAMP, 23, 3);
    match materialize_one(apd).expect("time literal -> timestamp") {
        value::Kind::Timestamp(timestamp) => {
            assert_eq!(timestamp.hour, 10);
            assert_eq!(timestamp.minute, 30);
            assert_eq!(timestamp.second, 0);
            assert_eq!(timestamp.nanosecond, 123_456_000);
        }
        other => panic!("expected a timestamp, got {other:?}"),
    }

    // An invalid calendar field is 22018.
    let mut buffer = b"2024-02-30\0".to_vec();
    let mut indicator: SQLLEN = 10;
    let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_DATE, 10, 0);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22018");

    // Text longer than the bound column is the driver-defined 22001.
    let mut buffer = b"2024-02-29\0".to_vec();
    let mut indicator: SQLLEN = 10;
    let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_DATE, 5, 0);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
}

#[test]
fn character_hex_pairs_convert_to_binary() {
    assert_eq!(
        character_hex_result(b"01FF", 4, SQL_BINARY, 4).expect("hex pairs"),
        value::Kind::Binary(vec![0x01, 0xFF])
    );
}

#[test]
fn character_hex_varbinary_and_longvarbinary_share_the_row() {
    for parameter_type in [SQL_VARBINARY, SQL_LONGVARBINARY] {
        assert_eq!(
            character_hex_result(b"01FF", 4, parameter_type, 2).expect("a binary family target"),
            value::Kind::Binary(vec![0x01, 0xFF])
        );
    }
}

#[test]
fn character_hex_pairs_accept_lowercase() {
    for value in [b"01ff".as_slice(), b"01Ff".as_slice()] {
        assert_eq!(
            character_hex_result(value, 4, SQL_BINARY, 2).expect("case-insensitive hex"),
            value::Kind::Binary(vec![0x01, 0xFF])
        );
    }
}

#[test]
fn character_hex_pairs_drop_an_odd_trailing_unit() {
    // The trailing unit is neither converted nor validated.
    for value in [b"01FFA".as_slice(), b"01FFG".as_slice()] {
        assert_eq!(
            character_hex_result(value, 5, SQL_BINARY, 2).expect("odd trailing unit"),
            value::Kind::Binary(vec![0x01, 0xFF])
        );
    }
}

#[test]
fn character_hex_pairs_ignore_the_nts_terminator() {
    assert_eq!(
        character_hex_result(b"01FF\0", SQLLEN::from(SQL_NTS), SQL_BINARY, 2).expect("NTS value"),
        value::Kind::Binary(vec![0x01, 0xFF])
    );
}

#[test]
fn character_hex_pairs_use_the_explicit_length() {
    assert_eq!(
        character_hex_result(b"01FFGG", 4, SQL_BINARY, 2).expect("explicit length"),
        value::Kind::Binary(vec![0x01, 0xFF])
    );
}

#[test]
fn character_hex_empty_and_one_unit_are_empty_binary() {
    assert_eq!(
        character_hex_result(b"", 0, SQL_BINARY, 0).expect("empty value"),
        value::Kind::Binary(Vec::new())
    );
    assert_eq!(
        character_hex_result(b"A", 1, SQL_BINARY, 0).expect("one unit"),
        value::Kind::Binary(Vec::new())
    );
}

#[test]
fn character_hex_column_size_is_a_hard_limit() {
    assert_eq!(
        character_hex_result(b"01FF", 4, SQL_BINARY, 2).expect("two bytes fit"),
        value::Kind::Binary(vec![0x01, 0xFF])
    );
    // ColumnSize 0 is a real zero-byte column, not an "unlimited" sentinel.
    assert_eq!(
        character_hex_result(b"01FF", 4, SQL_BINARY, 1)
            .expect_err("over one byte")
            .sql_state,
        "22001"
    );
    assert_eq!(
        character_hex_result(b"01FF", 4, SQL_BINARY, 0)
            .expect_err("over zero bytes")
            .sql_state,
        "22001"
    );
}

#[test]
fn character_hex_non_hexadecimal_is_22018() {
    assert_eq!(
        character_hex_result(b"0G", 2, SQL_BINARY, 2)
            .expect_err("a non-hex letter")
            .sql_state,
        "22018"
    );
    // An interior NUL with an explicit length is data, not a terminator.
    assert_eq!(
        character_hex_result(b"0\0", 2, SQL_BINARY, 2)
            .expect_err("an interior NUL")
            .sql_state,
        "22018"
    );
}

#[test]
fn character_hex_non_ascii_byte_is_22018() {
    assert_eq!(
        character_hex_result(&[b'0', 0xFF], 2, SQL_BINARY, 2)
            .expect_err("a non-ASCII unit")
            .sql_state,
        "22018"
    );
}

#[test]
fn character_hex_over_length_precedes_validity() {
    assert_eq!(
        character_hex_result(b"0G", 2, SQL_BINARY, 0)
            .expect_err("over length")
            .sql_state,
        "22001"
    );
    assert_eq!(
        character_hex_result(b"0G", 2, SQL_BINARY, 1)
            .expect_err("in length, not hex")
            .sql_state,
        "22018"
    );
}

#[test]
fn wide_character_hex_pairs_convert_like_ansi() {
    let mut buffer = wide_bytes("01FF");
    let mut indicator = buffer.len() as SQLLEN;
    let apd = wide_character_binding(&mut buffer, &mut indicator, SQL_VARBINARY, 2);
    assert_eq!(
        materialize_one(apd).expect("wide hex pairs"),
        value::Kind::Binary(vec![0x01, 0xFF])
    );
}

#[test]
fn wide_character_hex_non_ascii_unit_is_22018() {
    let mut buffer = wide_bytes("0\u{0100}");
    let mut indicator = buffer.len() as SQLLEN;
    let apd = wide_character_binding(&mut buffer, &mut indicator, SQL_BINARY, 2);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22018");
}

#[test]
fn wide_character_hex_pairs_use_the_utf16_unit_count() {
    // "01" + U+1F600 is four UTF-16 code units but three decoded chars, so
    // the unit count governs both the byte count and the pairing.
    let mut buffer = wide_bytes("01\u{1F600}");
    let mut indicator = buffer.len() as SQLLEN;
    let apd = wide_character_binding(&mut buffer, &mut indicator, SQL_BINARY, 2);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22018");

    let mut buffer = wide_bytes("01\u{1F600}");
    let mut indicator = buffer.len() as SQLLEN;
    let apd = wide_character_binding(&mut buffer, &mut indicator, SQL_BINARY, 1);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
}

#[test]
fn wide_parameter_rejects_lone_surrogate() {
    for units in [[0xD800u16, b'a' as u16], [0xDC00u16, b'a' as u16]] {
        let mut buffer: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        let mut indicator = buffer.len() as SQLLEN;
        let apd = wide_character_binding(&mut buffer, &mut indicator, SQL_VARCHAR, 0);
        let error = materialize_one(apd).expect_err("a lone surrogate must be rejected");
        assert_eq!(error.sql_state, "22018");
    }
}

#[test]
fn wide_parameter_decodes_a_valid_surrogate_pair() {
    let mut buffer = wide_bytes("😀");
    let mut indicator = buffer.len() as SQLLEN;
    let apd = wide_character_binding(&mut buffer, &mut indicator, SQL_VARCHAR, 0);
    assert_eq!(
        materialize_one(apd).expect("valid pair"),
        value::Kind::Text("😀".to_owned())
    );
}

#[test]
fn character_hex_null_data_is_a_null_parameter() {
    let mut indicator: SQLLEN = SQL_NULL_DATA;
    let mut apd = binding(SQL_C_CHAR, SQL_VARBINARY);
    apd.value = 0;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    apd.column_size = 2;
    // SAFETY: the indicator above outlives the call and a null value
    // pointer is permitted with SQL_NULL_DATA.
    let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("null value");
    let cell = parameters[0].value.as_ref().expect("a null cell");
    assert!(cell.null);
    assert!(cell.value.is_none());
}

#[test]
fn character_hex_default_param_is_07s01() {
    assert_eq!(
        character_hex_result(b"01FF", SQL_DEFAULT_PARAM, SQL_BINARY, 2)
            .expect_err("default parameter")
            .sql_state,
        "07S01"
    );
}

#[test]
fn character_hex_target_guid_is_07006() {
    assert_eq!(
        character_hex_result(b"01FF", 4, SQL_GUID, 16)
            .expect_err("undefined pair")
            .sql_state,
        "07006"
    );
}

#[test]
fn character_interval_target_converts_the_literal() {
    let mut text = b"INTERVAL '1' DAY".to_vec();
    let mut indicator: SQLLEN = text.len() as SQLLEN;
    let mut apd = byte_binding(
        &mut text,
        &mut indicator,
        SQL_C_CHAR,
        crate::odbc::convert::types::SQL_INTERVAL_DAY,
    );
    apd.column_size = 15;
    assert_eq!(
        materialize_one(apd).expect("character interval literal"),
        value::Kind::Text("1".to_owned())
    );
}

#[test]
fn character_interval_literal_converts_to_all_thirteen_targets() {
    let cases = [
        (SQL_INTERVAL_YEAR, "INTERVAL '63' YEAR", "63"),
        (SQL_INTERVAL_MONTH, "INTERVAL '11' MONTH", "11"),
        (SQL_INTERVAL_DAY, "INTERVAL '63' DAY", "63"),
        (SQL_INTERVAL_HOUR, "INTERVAL '12' HOUR", "12"),
        (SQL_INTERVAL_MINUTE, "INTERVAL '39' MINUTE", "39"),
        (SQL_INTERVAL_SECOND, "INTERVAL '59' SECOND", "59.000000"),
        (
            SQL_INTERVAL_YEAR_TO_MONTH,
            "INTERVAL '63-11' YEAR TO MONTH",
            "63-11",
        ),
        (
            SQL_INTERVAL_DAY_TO_HOUR,
            "INTERVAL '63 12' DAY TO HOUR",
            "63 12",
        ),
        (
            SQL_INTERVAL_DAY_TO_MINUTE,
            "INTERVAL '63 12:39' DAY TO MINUTE",
            "63 12:39",
        ),
        (
            SQL_INTERVAL_DAY_TO_SECOND,
            "INTERVAL '63 12:39:59.163' DAY TO SECOND(3)",
            "63 12:39:59.163000",
        ),
        (
            SQL_INTERVAL_HOUR_TO_MINUTE,
            "INTERVAL '12:39' HOUR TO MINUTE",
            "12:39",
        ),
        (
            SQL_INTERVAL_HOUR_TO_SECOND,
            "INTERVAL '12:39:59.163' HOUR TO SECOND(3)",
            "12:39:59.163000",
        ),
        (
            SQL_INTERVAL_MINUTE_TO_SECOND,
            "INTERVAL '39:59.163' MINUTE TO SECOND(3)",
            "39:59.163000",
        ),
    ];
    for (parameter_type, literal, expected) in cases {
        let actual = character_interval_result(literal, parameter_type, 32, 0)
            .unwrap_or_else(|error| panic!("{literal}: {error:?}"));
        assert_eq!(actual, value::Kind::Text(expected.to_owned()), "{literal}");
    }
}

#[test]
fn character_interval_literal_requires_the_full_form_and_uppercase_keyword() {
    for bad in [
        "INTERVAL '63'",
        "INTERVAL 63 YEAR",
        "INTERVAL '63' YEAR(2) TO MONTH",
        "interval '63' YEAR",
        " INTERVAL '63' YEAR",
        "INTERVAL '63' YEAR ",
    ] {
        let error =
            character_interval_result(bad, SQL_INTERVAL_YEAR, 32, 0).expect_err("invalid literal");
        assert_eq!(error.sql_state, "22018", "{bad}");
    }
}

#[test]
fn character_interval_literal_sign_is_outside_the_quotes() {
    assert_eq!(
        character_interval_result("INTERVAL -'63' YEAR", SQL_INTERVAL_YEAR, 32, 0).unwrap(),
        value::Kind::Text("-63".to_owned())
    );
    assert_eq!(
        character_interval_result("INTERVAL '-63' YEAR", SQL_INTERVAL_YEAR, 32, 0)
            .unwrap_err()
            .sql_state,
        "22018"
    );
}

#[test]
fn character_interval_literal_implied_precision_overflow_is_22018() {
    assert_eq!(
        character_interval_result("INTERVAL '123' YEAR", SQL_INTERVAL_YEAR, 32, 0)
            .unwrap_err()
            .sql_state,
        "22018"
    );
    assert_eq!(
        character_interval_result("INTERVAL '1.1234567' SECOND", SQL_INTERVAL_SECOND, 32, 6)
            .unwrap_err()
            .sql_state,
        "22018"
    );
}

#[test]
fn character_interval_literal_declared_precision_overflow_is_22015() {
    let cases = [
        (SQL_INTERVAL_YEAR, "INTERVAL '123' YEAR(3)", 32, 0),
        (SQL_INTERVAL_SECOND, "INTERVAL '123.1' SECOND(3,1)", 32, 0),
        (
            SQL_INTERVAL_SECOND,
            "INTERVAL '1.1234567' SECOND(2,7)",
            32,
            0,
        ),
        (
            SQL_INTERVAL_YEAR_TO_MONTH,
            "INTERVAL '123-01' YEAR(3) TO MONTH",
            32,
            0,
        ),
    ];
    for (parameter_type, literal, column_size, decimal_digits) in cases {
        let error = character_interval_result(literal, parameter_type, column_size, decimal_digits)
            .expect_err("target precision overflow");
        assert_eq!(error.sql_state, "22015", "{literal}");
    }
}

#[test]
fn character_interval_literal_fits_the_target_precision() {
    assert!(
        character_interval_result("INTERVAL '1.1234' SECOND(2,4)", SQL_INTERVAL_SECOND, 32, 4)
            .is_ok()
    );
    assert_eq!(
        character_interval_result("INTERVAL '1.1234' SECOND(2,4)", SQL_INTERVAL_SECOND, 32, 3)
            .unwrap_err()
            .sql_state,
        "22015"
    );
}

#[test]
fn character_interval_literal_calendar_trailing_field_is_22018() {
    let error = character_interval_result(
        "INTERVAL '163-13' YEAR(3) TO MONTH",
        SQL_INTERVAL_YEAR_TO_MONTH,
        32,
        0,
    )
    .unwrap_err();
    assert_eq!(error.sql_state, "22018");
}

#[test]
fn wide_character_interval_literal_converts_like_ansi() {
    let mut buffer = wide_bytes("INTERVAL '63-11' YEAR TO MONTH");
    let mut indicator = buffer.len() as SQLLEN;
    let apd = wide_character_binding(&mut buffer, &mut indicator, SQL_INTERVAL_YEAR_TO_MONTH, 32);
    assert_eq!(
        materialize_one(apd).expect("wide interval literal"),
        value::Kind::Text("63-11".to_owned())
    );
}

#[test]
fn character_interval_null_data_is_a_null_parameter() {
    let mut indicator: SQLLEN = SQL_NULL_DATA;
    let mut apd = binding(SQL_C_CHAR, SQL_INTERVAL_DAY);
    apd.value = 0;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("null value");
    assert!(parameters[0].value.as_ref().is_some_and(|cell| cell.null));
}

#[test]
fn character_interval_column_size_is_not_a_conversion_bound() {
    assert_eq!(
        character_interval_result("INTERVAL '1' YEAR", SQL_INTERVAL_YEAR, 1, 0).unwrap(),
        value::Kind::Text("1".to_owned())
    );
}
