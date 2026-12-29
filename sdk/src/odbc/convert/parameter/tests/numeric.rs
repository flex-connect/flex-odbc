use super::*;

#[test]
fn text_is_parsed_for_integer_and_bit_targets() {
    let mut text = b"42\0".to_vec();
    let mut indicator: SQLLEN = 2;
    let mut apd = binding(SQL_C_CHAR, SQL_INTEGER);
    apd.value = text.as_mut_ptr() as usize;
    apd.buffer_length = text.len() as SQLLEN;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;

    // SAFETY: the buffers above outlive the call.
    let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
    assert_eq!(parameters.len(), 1);
    assert_eq!(parameters[0].number, 1);
    assert_eq!(parameters[0].sql_type, i32::from(SQL_INTEGER));
    assert_eq!(kind_of(&parameters[0]), &value::Kind::Integer(42));

    let mut one = b"1\0".to_vec();
    let mut bit_indicator: SQLLEN = 1;
    let mut bit = binding(SQL_C_CHAR, SQL_BIT);
    bit.value = one.as_mut_ptr() as usize;
    bit.buffer_length = one.len() as SQLLEN;
    bit.indicator = (&mut bit_indicator as *mut SQLLEN) as usize;
    // SAFETY: the buffers above outlive the call.
    let parameters = unsafe { parameter_values(&[(1, bit)]) }.expect("materialize");
    assert_eq!(kind_of(&parameters[0]), &value::Kind::Bit(true));
}

#[test]
fn conversion_states_follow_the_reference_tables() {
    fn integer_error(text: &[u8], sql_type: SQLSMALLINT) -> &'static str {
        let mut buffer = text.to_vec();
        let mut indicator: SQLLEN = (buffer.len() - 1) as SQLLEN;
        let mut apd = binding(SQL_C_CHAR, sql_type);
        apd.value = buffer.as_mut_ptr() as usize;
        apd.buffer_length = buffer.len() as SQLLEN;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffers above outlive the call.
        unsafe { parameter_values(&[(1, apd)]) }
            .expect_err("rejected text")
            .sql_state
    }

    // Character to exact numeric: fractional or whole-digit truncation is
    // 22001; a non-literal is 22018.
    assert_eq!(integer_error(b"3.5\0", SQL_INTEGER), "22001");
    assert_eq!(integer_error(b"9999999999\0", SQL_INTEGER), "22001");
    assert_eq!(integer_error(b"x\0", SQL_INTEGER), "22018");

    // Approximate to exact numeric truncates fractional digits silently;
    // only a whole-digit loss is 22003.
    let mut double = 3.5f64;
    let mut indicator: SQLLEN = 0;
    let mut apd = binding(SQL_C_DOUBLE, SQL_INTEGER);
    apd.value = (&mut double as *mut f64) as usize;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    // SAFETY: the buffers above outlive the call.
    let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
    assert_eq!(kind_of(&parameters[0]), &value::Kind::Integer(3));

    // Character to bit follows the numeric-literal rule.
    assert_eq!(integer_error(b"1.5\0", SQL_BIT), "22001");
    assert_eq!(integer_error(b"2\0", SQL_BIT), "22003");
    assert_eq!(integer_error(b"true\0", SQL_BIT), "22018");

    // Character to timestamp converts a valid literal; text that is not a
    // date, time, or timestamp literal is 22018.
    let mut timestamp = b"2024-01-01 10:00:00\0".to_vec();
    let mut timestamp_indicator: SQLLEN = 19;
    let mut apd = binding(SQL_C_CHAR, SQL_TIMESTAMP);
    apd.value = timestamp.as_mut_ptr() as usize;
    apd.buffer_length = timestamp.len() as SQLLEN;
    apd.indicator = (&mut timestamp_indicator as *mut SQLLEN) as usize;
    // SAFETY: the buffers above outlive the call.
    let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("timestamp literal");
    assert!(matches!(kind_of(&parameters[0]), value::Kind::Timestamp(_)));
    assert_eq!(integer_error(b"not-a-timestamp\0", SQL_TIMESTAMP), "22018");

    // Character to decimal with fractional digits beyond a zero scale is
    // the character table's fractional truncation state.
    assert_eq!(integer_error(b"1.5\0", SQL_DECIMAL), "22001");

    // Character data longer than the bound column size is 22001.
    let mut wide_text = b"abcdef\0".to_vec();
    let mut wide_indicator: SQLLEN = 6;
    let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
    apd.value = wide_text.as_mut_ptr() as usize;
    apd.buffer_length = wide_text.len() as SQLLEN;
    apd.indicator = (&mut wide_indicator as *mut SQLLEN) as usize;
    apd.column_size = 3;
    // SAFETY: the buffers above outlive the call.
    let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("column length");
    assert_eq!(error.sql_state, "22001");

    // A default parameter has no procedure default here.
    let mut default: SQLLEN = SQL_DEFAULT_PARAM;
    let mut apd = binding(SQL_C_CHAR, SQL_INTEGER);
    apd.indicator = (&mut default as *mut SQLLEN) as usize;
    // SAFETY: the indicator above outlives the call; the value arguments
    // are ignored for SQL_DEFAULT_PARAM.
    let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("default parameter");
    assert_eq!(error.sql_state, "07S01");
}

#[test]
fn integer_bindings_are_range_checked() {
    let mut value: i64 = 40_000;
    let mut indicator: SQLLEN = 0;
    let mut apd = binding(SQL_C_SBIGINT, SQL_SMALLINT);
    apd.value = (&mut value as *mut i64) as usize;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    // SAFETY: the buffers above outlive the call.
    let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("out of range");
    assert_eq!(error.sql_state, "22003");
    assert!(!error.message.contains("40000"), "{}", error.message);
}

#[test]
fn tinyint_parameter_accepts_the_reference_range() {
    let mut indicator: SQLLEN = 0;
    for value in [-128_i32, -1, 0, 127, 200, 255] {
        let mut long = value;
        let apd = struct_binding(&mut long, &mut indicator, SQL_C_SLONG, SQL_TINYINT);
        assert_eq!(
            materialize_one(apd).expect("in-range tinyint"),
            value::Kind::Integer(i64::from(value)),
            "SQL_C_SLONG {value}"
        );
        let mut long = value;
        let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_TINYINT);
        assert_eq!(
            materialize_one(apd).expect("in-range tinyint"),
            value::Kind::Integer(i64::from(value)),
            "SQL_C_LONG {value}"
        );
    }
    for value in [-129_i32, 256] {
        let mut long = value;
        let apd = struct_binding(&mut long, &mut indicator, SQL_C_SLONG, SQL_TINYINT);
        assert_eq!(
            materialize_one(apd).unwrap_err().sql_state,
            "22003",
            "value {value}"
        );
    }
    let mut tiny: i8 = -128;
    let apd = struct_binding(&mut tiny, &mut indicator, SQL_C_STINYINT, SQL_TINYINT);
    assert_eq!(
        materialize_one(apd).expect("signed tinyint source"),
        value::Kind::Integer(-128)
    );
    let mut utiny: u8 = 200;
    let apd = struct_binding(&mut utiny, &mut indicator, SQL_C_UTINYINT, SQL_TINYINT);
    assert_eq!(
        materialize_one(apd).expect("unsigned tinyint source"),
        value::Kind::Integer(200)
    );
}

#[test]
fn unsigned_bindings_use_the_full_range() {
    let mut value: u64 = u64::MAX;
    let sentinel = value.to_string();
    let mut indicator: SQLLEN = 0;
    let mut approximate = binding(SQL_C_UBIGINT, SQL_DOUBLE);
    approximate.value = (&mut value as *mut u64) as usize;
    approximate.indicator = (&mut indicator as *mut SQLLEN) as usize;
    // SAFETY: the buffers above outlive the call.
    let parameters = unsafe { parameter_values(&[(1, approximate)]) }.expect("materialize");
    assert!(matches!(
        kind_of(&parameters[0]),
        value::Kind::DoubleValue(_)
    ));

    let mut apd = binding(SQL_C_UBIGINT, SQL_BIGINT);
    apd.value = (&mut value as *mut u64) as usize;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    // SAFETY: the buffers above outlive the call.
    let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("signed overflow");
    assert_eq!(error.sql_state, "22003");
    assert!(!error.message.contains(&sentinel), "{}", error.message);
}

#[test]
fn numeric_struct_decodes_the_little_endian_magnitude() {
    let bytes = numeric_struct_bytes(0, 0, 1, 12_345);
    let decoded = decode_numeric(&bytes, 0).expect("decode");
    assert_eq!(decoded.unscaled, 12_345);
    assert_eq!(decoded.scale, 0);
}

#[test]
fn numeric_struct_ignores_its_precision_and_scale_bytes() {
    // The struct's precision (9) and scale (7) bytes are ignored for input;
    // the source scale comes from the APD.
    let bytes = numeric_struct_bytes(9, 7, 1, 12_345);
    let decoded = decode_numeric(&bytes, 2).expect("decode");
    assert_eq!(decoded.unscaled, 12_345);
    assert_eq!(decoded.scale, 2);

    let mut buffer = bytes.to_vec();
    let mut indicator: SQLLEN = buffer.len() as SQLLEN;
    let mut apd = byte_binding(&mut buffer, &mut indicator, SQL_C_NUMERIC, SQL_NUMERIC);
    apd.source_scale = 2;
    apd.decimal_digits = 2;
    apd.column_size = 5;
    assert_eq!(
        materialize_one(apd).expect("numeric -> decimal"),
        value::Kind::DecimalValue(DecimalValue {
            unscaled: 12_345,
            scale: 2,
            unscaled_be: Vec::new(),
        })
    );
}

#[test]
fn numeric_struct_sign_zero_is_negative() {
    let bytes = numeric_struct_bytes(0, 0, 0, 12_345);
    let decoded = decode_numeric(&bytes, 0).expect("decode");
    assert_eq!(decoded.unscaled, -12_345);
}

#[test]
fn numeric_struct_zero_magnitude_is_zero() {
    for sign in [0u8, 1] {
        let bytes = numeric_struct_bytes(0, 0, sign, 0);
        let decoded = decode_numeric(&bytes, 0).expect("decode");
        assert_eq!(decoded.unscaled, 0);
    }
}

#[test]
fn numeric_struct_rejects_a_magnitude_beyond_i128() {
    // Fits the 16-byte magnitude but not the signed 128-bit domain.
    let bytes = numeric_struct_bytes(0, 0, 1, u128::MAX);
    let error = decode_numeric(&bytes, 0).expect_err("beyond i128");
    assert_eq!(error.sql_state, "22003");
}

#[test]
fn numeric_struct_uses_the_apd_scale() {
    let bytes = numeric_struct_bytes(0, 0, 1, 12_345);
    assert_eq!(decode_numeric(&bytes, 0).expect("scale 0").scale, 0);
    assert_eq!(decode_numeric(&bytes, 2).expect("scale 2").scale, 2);
}

#[test]
fn numeric_struct_reads_nineteen_bytes_whatever_the_indicator() {
    let mut buffer = numeric_struct_bytes(0, 0, 1, 12_345).to_vec();
    // A zero indicator would mean a zero-length character value; the
    // numeric reader ignores the length and reads the full struct.
    let mut indicator: SQLLEN = 0;
    let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_NUMERIC, SQL_NUMERIC);
    assert_eq!(
        materialize_one(apd).expect("indicator ignored"),
        value::Kind::DecimalValue(DecimalValue {
            unscaled: 12_345,
            scale: 0,
            unscaled_be: Vec::new(),
        })
    );
}

#[test]
fn numeric_struct_decodes_assembled_data_at_execution_bytes() {
    let bytes = numeric_struct_bytes(0, 0, 1, 12_345);
    let mut apd = binding(SQL_C_NUMERIC, SQL_NUMERIC);
    apd.source_scale = 2;
    // SAFETY: the buffer holds the full 19-byte struct the state machine
    // stores for this C type.
    let input = unsafe { input_from_bytes(&apd, &bytes) }.expect("decode chunks");
    let InputValue::Numeric(raw) = input else {
        panic!("expected a numeric input");
    };
    assert_eq!(raw.bytes, bytes);
    assert_eq!(raw.source_scale, 2);
    let decoded = decode_numeric(&raw.bytes, raw.source_scale).expect("decode");
    assert_eq!(decoded.unscaled, 12_345);
    assert_eq!(decoded.scale, 2);
}

#[test]
fn decimal_bindings_apply_the_scale_and_precision() {
    let mut value: i64 = 123;
    let mut indicator: SQLLEN = 0;
    let mut apd = binding(SQL_C_SBIGINT, SQL_DECIMAL);
    apd.value = (&mut value as *mut i64) as usize;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    apd.column_size = 5;
    apd.decimal_digits = 2;
    // SAFETY: the buffers above outlive the call.
    let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
    assert_eq!(
        kind_of(&parameters[0]),
        &value::Kind::DecimalValue(DecimalValue {
            unscaled: 12_300,
            scale: 2,
            unscaled_be: Vec::new(),
        })
    );
}

#[test]
fn aggregate_parameter_size_is_capped_before_the_frame() {
    // `parameter_values` runs before the execute request is built, so an
    // `Err` here means no frame is written and no late framing error.
    const TEXT: usize = 1 << 20;

    fn text_bindings(
        text: &mut [u8],
        indicator: &mut SQLLEN,
        count: usize,
    ) -> Vec<(usize, ParameterBinding)> {
        (1..=count)
            .map(|number| {
                let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
                apd.value = text.as_mut_ptr() as usize;
                apd.buffer_length = text.len() as SQLLEN;
                apd.indicator = (indicator as *mut SQLLEN) as usize;
                (number, apd)
            })
            .collect()
    }

    let mut text = vec![b'a'; TEXT];
    let mut indicator: SQLLEN = TEXT as SQLLEN;

    let bindings = text_bindings(&mut text, &mut indicator, 63);
    // SAFETY: the shared buffers above outlive the call.
    let parameters = unsafe { parameter_values(&bindings) }.expect("under the aggregate cap");
    assert_eq!(parameters.len(), 63);

    let bindings = text_bindings(&mut text, &mut indicator, 65);
    // SAFETY: the shared buffers above outlive the call.
    let error = unsafe { parameter_values(&bindings) }.expect_err("over the aggregate cap");
    assert_eq!(error.sql_state, "HY090");
}

#[test]
fn the_parameter_budget_subtracts_the_request_reserve() {
    // 60 MiB of parameters fit the 64 MiB transport bound, but not once
    // the execute skeleton reserves another 5 MiB.
    const TEXT: usize = 1 << 20;

    let mut text = vec![b'a'; TEXT];
    let mut indicator: SQLLEN = TEXT as SQLLEN;
    let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
    apd.value = text.as_mut_ptr() as usize;
    apd.buffer_length = text.len() as SQLLEN;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    let bindings: Vec<(usize, ParameterBinding)> = (1..=60).map(|n| (n, apd)).collect();

    // SAFETY: the shared buffers above outlive both calls.
    unsafe { parameter_values_with_capabilities(&bindings, false, 0) }
        .expect("under the transport bound");

    // SAFETY: as above.
    let error = unsafe { parameter_values_with_capabilities(&bindings, false, 5 * (1 << 20)) }
        .expect_err("the reserve leaves too little room");
    assert_eq!(error.sql_state, "HY090");
    assert_eq!(
        error.message,
        "the bound parameters exceed the 64 MiB request limit"
    );
}

#[test]
fn numeric_exponent_cap_covers_the_parameter_size_bound() {
    assert!(MAX_NUMERIC_EXPONENT as usize > MAX_PARAMETER_BYTES);
}

#[test]
fn approximate_values_convert_to_decimal_targets() {
    let mut value: f64 = 1234.56;
    let mut indicator: SQLLEN = 0;
    let mut apd = binding(SQL_C_DOUBLE, SQL_DECIMAL);
    apd.value = (&mut value as *mut f64) as usize;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    apd.column_size = 6;
    apd.decimal_digits = 2;
    assert_eq!(
        materialize_one(apd).expect("double -> decimal"),
        value::Kind::DecimalValue(DecimalValue {
            unscaled: 123_456,
            scale: 2,
            unscaled_be: Vec::new(),
        })
    );

    // Fractional digits beyond the scale truncate silently.
    let mut float: f32 = 3.5;
    let mut apd = binding(SQL_C_FLOAT, SQL_NUMERIC);
    apd.value = (&mut float as *mut f32) as usize;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    apd.column_size = 3;
    apd.decimal_digits = 2;
    assert_eq!(
        materialize_one(apd).expect("float -> numeric"),
        value::Kind::DecimalValue(DecimalValue {
            unscaled: 350,
            scale: 2,
            unscaled_be: Vec::new(),
        })
    );

    // A whole-digit loss is 22003.
    let mut value: f64 = 12_345.0;
    let mut apd = binding(SQL_C_DOUBLE, SQL_NUMERIC);
    apd.value = (&mut value as *mut f64) as usize;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    apd.column_size = 4;
    apd.decimal_digits = 0;
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22003");

    // A value outside the representable decimal domain is 22003.
    let mut value: f64 = f64::MAX;
    let mut apd = binding(SQL_C_DOUBLE, SQL_DECIMAL);
    apd.value = (&mut value as *mut f64) as usize;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    apd.column_size = 38;
    apd.decimal_digits = 0;
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22003");

    // Approximate to interval is undefined.
    let mut value: f64 = 1.0;
    let mut apd = binding(SQL_C_DOUBLE, crate::odbc::convert::types::SQL_INTERVAL_DAY);
    apd.value = (&mut value as *mut f64) as usize;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
}
