use super::*;

#[test]
fn an_absent_output_record_writes_null_data_and_leaves_the_buffer_untouched() {
    let mut buffer = b"keep\0".to_vec();
    let mut indicator: SQLLEN = 5;
    let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
    apd.parameter_kind = SQL_PARAM_INPUT_OUTPUT;
    apd.value = buffer.as_mut_ptr() as usize;
    apd.buffer_length = buffer.len() as SQLLEN;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;

    // SAFETY: the buffers above outlive the call.
    let warning = unsafe { write_output_parameters(&[(1, apd)], &[]) }.expect("write back");

    assert_eq!(warning, None);
    assert_eq!(indicator, SQL_NULL_DATA);
    assert_eq!(buffer, b"keep\0");
}

#[test]
fn a_both_null_output_binding_is_discarded_without_writing() {
    let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
    apd.parameter_kind = SQL_PARAM_OUTPUT;
    apd.value = 0;
    apd.indicator = 0;

    // SAFETY: a both-null discard binding dereferences no pointer.
    let warning = unsafe { write_output_parameters(&[(1, apd)], &[]) }.expect("discard");

    assert_eq!(warning, None);
}

#[test]
fn an_output_binding_with_a_null_indicator_writes_the_value_without_an_indicator() {
    let mut buffer = b"keep\0".to_vec();
    let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
    apd.parameter_kind = SQL_PARAM_OUTPUT;
    apd.value = buffer.as_mut_ptr() as usize;
    apd.buffer_length = buffer.len() as SQLLEN;
    apd.indicator = 0;
    let outputs = [OutputParameter {
        number: 1,
        value: Some(Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Text("out".to_owned())),
            }),
        }),
    }];

    // SAFETY: the value buffer outlives the call; the null indicator is
    // never written.
    let warning = unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect("write back");

    assert_eq!(warning, None);
    assert_eq!(&buffer[..4], b"out\0");
}

#[test]
fn a_null_output_cell_with_a_null_indicator_is_22002() {
    let mut buffer = [0xAAu8; 16];
    let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
    apd.parameter_kind = SQL_PARAM_OUTPUT;
    apd.value = buffer.as_mut_ptr() as usize;
    apd.buffer_length = buffer.len() as SQLLEN;
    apd.indicator = 0;
    let outputs = [OutputParameter {
        number: 1,
        value: Some(Cell {
            null: true,
            value: None,
        }),
    }];

    // SAFETY: the value buffer outlives the call; the null indicator is
    // never written.
    let error = unsafe { write_output_parameters(&[(1, apd)], &outputs) }
        .expect_err("a NULL output needs an indicator");

    assert_eq!(error.sql_state, "22002");
    assert_eq!(buffer, [0xAAu8; 16], "22002 writes nothing");
}

#[test]
fn an_absent_output_record_with_a_null_indicator_is_22002() {
    let mut buffer = [0xAAu8; 16];
    let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
    apd.parameter_kind = SQL_PARAM_INPUT_OUTPUT;
    apd.value = buffer.as_mut_ptr() as usize;
    apd.buffer_length = buffer.len() as SQLLEN;
    apd.indicator = 0;

    // SAFETY: the value buffer outlives the call; the null indicator is
    // never written.
    let error = unsafe { write_output_parameters(&[(1, apd)], &[]) }
        .expect_err("an absent output needs an indicator");

    assert_eq!(error.sql_state, "22002");
    assert_eq!(buffer, [0xAAu8; 16], "22002 writes nothing");
}

#[test]
fn a_malformed_output_cell_is_a_protocol_error() {
    let mut buffer = b"keep\0".to_vec();
    let mut indicator: SQLLEN = 5;
    let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
    apd.parameter_kind = SQL_PARAM_OUTPUT;
    apd.value = buffer.as_mut_ptr() as usize;
    apd.buffer_length = buffer.len() as SQLLEN;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    let outputs = [OutputParameter {
        number: 1,
        value: Some(Cell {
            null: false,
            value: None,
        }),
    }];

    // SAFETY: the buffers above outlive the call.
    let error =
        unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect_err("malformed cell");

    assert_eq!(error.sql_state, "HY000");
    assert_eq!(buffer, b"keep\0");
}

#[test]
fn an_output_binding_with_an_odbc2_numeric_c_type_writes_the_signed_layout() {
    let outputs = [OutputParameter {
        number: 1,
        value: Some(Cell {
            null: false,
            value: Some(Value {
                kind: Some(value::Kind::Integer(7)),
            }),
        }),
    }];
    // 4/5/-6 keep their identifier in the descriptor but write back the
    // SQL_C_SLONG/SSHORT/STINYINT layout.
    for (value_type, expected) in [
        (SQL_C_LONG, &[7u8, 0, 0, 0][..]),
        (SQL_C_SHORT, &[7u8, 0][..]),
        (SQL_C_TINYINT, &[7u8][..]),
    ] {
        let mut buffer = [0u8; 4];
        let mut indicator: SQLLEN = 0;
        let mut apd = byte_binding(&mut buffer, &mut indicator, value_type, SQL_INTEGER);
        apd.parameter_kind = SQL_PARAM_OUTPUT;

        // SAFETY: the value buffer and indicator above outlive the call.
        let warning = unsafe { write_output_parameters(&[(1, apd)], &outputs) }
            .expect("4/5/-6 have an output conversion");

        assert_eq!(warning, None, "C type {value_type}");
        assert_eq!(
            &buffer[..expected.len()],
            expected,
            "C type {value_type} writes the signed layout"
        );
        assert_eq!(indicator, expected.len() as SQLLEN, "C type {value_type}");
    }
}

#[cfg(test)]
#[test]
#[allow(clippy::too_many_lines)]
fn sql_c_default_resolves_to_the_bound_sql_type_default_c_type() {
    let mut text = b"3\0".to_vec();
    let mut indicator: SQLLEN = 1;
    let mut apd = byte_binding(&mut text, &mut indicator, SQL_C_DEFAULT, SQL_VARCHAR);
    apd.column_size = 20;
    assert_eq!(
        materialize_one(apd).expect("varchar default"),
        value::Kind::Text("3".to_owned())
    );

    let mut wide = wide_bytes("3");
    wide.extend_from_slice(&[0, 0]);
    let mut indicator: SQLLEN = 2;
    let mut apd = byte_binding(&mut wide, &mut indicator, SQL_C_DEFAULT, SQL_WVARCHAR);
    apd.column_size = 20;
    assert_eq!(
        materialize_one(apd).expect("wvarchar default"),
        value::Kind::Text("3".to_owned())
    );

    let mut small: i16 = 3;
    let mut indicator: SQLLEN = 0;
    let apd = struct_binding(&mut small, &mut indicator, SQL_C_DEFAULT, SQL_SMALLINT);
    assert_eq!(
        materialize_one(apd).expect("smallint default"),
        value::Kind::Integer(3)
    );

    let mut tiny: i8 = 3;
    let mut indicator: SQLLEN = 0;
    let apd = struct_binding(&mut tiny, &mut indicator, SQL_C_DEFAULT, SQL_TINYINT);
    assert_eq!(
        materialize_one(apd).expect("tinyint default"),
        value::Kind::Integer(3)
    );

    let mut big: i64 = 3;
    let mut indicator: SQLLEN = 0;
    let apd = struct_binding(&mut big, &mut indicator, SQL_C_DEFAULT, SQL_BIGINT);
    assert_eq!(
        materialize_one(apd).expect("bigint default"),
        value::Kind::Integer(3)
    );

    for (sql_type, expected) in [(SQL_DECIMAL, "12.34"), (SQL_NUMERIC, "12.34")] {
        let mut decimal = expected.as_bytes().to_vec();
        decimal.push(0);
        let mut indicator: SQLLEN = expected.len() as SQLLEN;
        let mut apd = byte_binding(&mut decimal, &mut indicator, SQL_C_DEFAULT, sql_type);
        apd.column_size = 6;
        apd.decimal_digits = 2;
        assert_eq!(
            materialize_one(apd).expect("decimal default"),
            value::Kind::DecimalValue(DecimalValue {
                unscaled: 1_234,
                scale: 2,
                unscaled_be: Vec::new(),
            })
        );
    }

    let mut real: f32 = 3.0;
    let mut indicator: SQLLEN = 0;
    let apd = struct_binding(&mut real, &mut indicator, SQL_C_DEFAULT, SQL_REAL);
    assert_eq!(
        materialize_one(apd).expect("real default"),
        value::Kind::DoubleValue(3.0)
    );

    for sql_type in [SQL_FLOAT, SQL_DOUBLE] {
        let mut double: f64 = 3.0;
        let mut indicator: SQLLEN = 0;
        let apd = struct_binding(&mut double, &mut indicator, SQL_C_DEFAULT, sql_type);
        assert_eq!(
            materialize_one(apd).expect("approximate default"),
            value::Kind::DoubleValue(3.0)
        );
    }

    let mut bit = [1u8];
    let mut indicator: SQLLEN = 0;
    let apd = byte_binding(&mut bit, &mut indicator, SQL_C_DEFAULT, SQL_BIT);
    assert_eq!(
        materialize_one(apd).expect("bit default"),
        value::Kind::Bit(true)
    );

    for sql_type in [SQL_BINARY, SQL_VARBINARY] {
        let mut binary = [1u8, 2, 3, 4];
        let mut indicator: SQLLEN = 4;
        let mut apd = byte_binding(&mut binary, &mut indicator, SQL_C_DEFAULT, sql_type);
        apd.column_size = 4;
        assert_eq!(
            materialize_one(apd).expect("binary default"),
            value::Kind::Binary(vec![1, 2, 3, 4])
        );
    }

    let mut date = DateStruct {
        year: 2024,
        month: 2,
        day: 29,
    };
    let mut indicator: SQLLEN = 0;
    let apd = struct_binding(&mut date, &mut indicator, SQL_C_DEFAULT, SQL_TYPE_DATE);
    assert_eq!(
        materialize_one(apd).expect("date default"),
        value::Kind::Date(DateValue {
            year: 2024,
            month: 2,
            day: 29,
        })
    );

    let mut time = TimeStruct {
        hour: 10,
        minute: 30,
        second: 0,
    };
    let mut indicator: SQLLEN = 0;
    let apd = struct_binding(&mut time, &mut indicator, SQL_C_DEFAULT, SQL_TYPE_TIME);
    assert_eq!(
        materialize_one(apd).expect("time default"),
        value::Kind::Time(TimeValue {
            hour: 10,
            minute: 30,
            second: 0,
            nanosecond: 0,
        })
    );

    let mut timestamp = TimestampStruct {
        year: 2024,
        month: 2,
        day: 29,
        hour: 10,
        minute: 30,
        second: 0,
        fraction: 0,
    };
    let mut indicator: SQLLEN = 0;
    let apd = struct_binding(
        &mut timestamp,
        &mut indicator,
        SQL_C_DEFAULT,
        SQL_TYPE_TIMESTAMP,
    );
    assert_eq!(
        materialize_one(apd).expect("timestamp default"),
        value::Kind::Timestamp(TimestampValue {
            year: 2024,
            month: 2,
            day: 29,
            hour: 10,
            minute: 30,
            second: 0,
            nanosecond: 0,
        })
    );

    let mut guid = GUID_STRUCT;
    let mut indicator: SQLLEN = 16;
    let mut apd = byte_binding(&mut guid, &mut indicator, SQL_C_DEFAULT, SQL_GUID);
    apd.column_size = 16;
    assert_eq!(
        materialize_one(apd).expect("guid default"),
        value::Kind::Binary(GUID_CANONICAL.to_vec())
    );

    let mut interval = interval_struct(1, 0, [1, 0, 0, 0, 0]);
    let mut indicator: SQLLEN = 28;
    let apd = byte_binding(
        &mut interval,
        &mut indicator,
        SQL_C_DEFAULT,
        SQL_INTERVAL_YEAR,
    );
    assert_eq!(
        materialize_one(apd).expect("interval default"),
        value::Kind::Text("1".to_owned())
    );

    let mut unknown = [1u8];
    let mut indicator: SQLLEN = 0;
    let apd = byte_binding(&mut unknown, &mut indicator, SQL_C_DEFAULT, 1234);
    assert_eq!(
        materialize_one(apd).unwrap_err().sql_state,
        "HYC00",
        "an SQL type with no default C type"
    );
}

#[test]
fn output_write_back_gate_defers_to_the_sql_to_c_matrix() {
    fn output(kind: value::Kind) -> [OutputParameter; 1] {
        [OutputParameter {
            number: 1,
            value: Some(Cell {
                null: false,
                value: Some(Value { kind: Some(kind) }),
            }),
        }]
    }

    // SQL_C_BINARY.
    let mut binary = [0u8; 4];
    let mut indicator: SQLLEN = 0;
    let mut apd = byte_binding(&mut binary, &mut indicator, SQL_C_BINARY, SQL_VARBINARY);
    apd.parameter_kind = SQL_PARAM_OUTPUT;
    let outputs = output(value::Kind::Binary(vec![1, 2, 3, 4]));
    // SAFETY: the buffers above outlive the call.
    assert_eq!(
        unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect("binary output"),
        None
    );
    assert_eq!(binary, [1, 2, 3, 4]);
    assert_eq!(indicator, 4);

    // SQL_C_NUMERIC writes the 19-byte SQL_NUMERIC_STRUCT.
    let mut numeric = [0xAAu8; 19];
    let mut indicator: SQLLEN = 0;
    let mut apd = byte_binding(&mut numeric, &mut indicator, SQL_C_NUMERIC, SQL_INTEGER);
    apd.parameter_kind = SQL_PARAM_OUTPUT;
    let outputs = output(value::Kind::Integer(7));
    // SAFETY: the buffers above outlive the call.
    assert_eq!(
        unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect("numeric output"),
        None
    );
    assert_eq!(indicator, 19);
    assert_eq!(&numeric[..4], &[38, 0, 1, 7]);

    // SQL_C_GUID writes the 16-byte SQLGUID struct.
    let mut guid = [0xAAu8; 16];
    let mut indicator: SQLLEN = 0;
    let mut apd = byte_binding(&mut guid, &mut indicator, SQL_C_GUID, SQL_GUID);
    apd.parameter_kind = SQL_PARAM_OUTPUT;
    let outputs = output(value::Kind::Binary(GUID_CANONICAL.to_vec()));
    // SAFETY: the buffers above outlive the call.
    assert_eq!(
        unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect("guid output"),
        None
    );
    assert_eq!(guid, GUID_STRUCT);
    assert_eq!(indicator, 16);

    // An interval C target writes the 28-byte SQL_INTERVAL_STRUCT.
    let mut interval = [0u8; 28];
    let mut indicator: SQLLEN = 0;
    let mut apd = byte_binding(
        &mut interval,
        &mut indicator,
        SQL_C_INTERVAL_YEAR,
        SQL_VARCHAR,
    );
    apd.parameter_kind = SQL_PARAM_OUTPUT;
    let outputs = output(value::Kind::Text("INTERVAL '63' YEAR".to_owned()));
    // SAFETY: the buffers above outlive the call.
    assert_eq!(
        unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect("interval output"),
        None
    );
    assert_eq!(interval, interval_struct(1, 0, [63, 0, 0, 0, 0]));
    assert_eq!(indicator, 28);

    // SQL_C_DEFAULT resolves to the bound SQL type's default C type.
    let mut integer = [0u8; 4];
    let mut indicator: SQLLEN = 0;
    let mut apd = byte_binding(&mut integer, &mut indicator, SQL_C_DEFAULT, SQL_INTEGER);
    apd.parameter_kind = SQL_PARAM_OUTPUT;
    let outputs = output(value::Kind::Integer(7));
    // SAFETY: the buffers above outlive the call.
    assert_eq!(
        unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect("default output"),
        None
    );
    assert_eq!(integer, 7i32.to_ne_bytes());
    assert_eq!(indicator, 4);

    let mut text = [0u8; 8];
    let mut indicator: SQLLEN = 0;
    let mut apd = byte_binding(&mut text, &mut indicator, SQL_C_DEFAULT, SQL_VARCHAR);
    apd.buffer_length = text.len() as SQLLEN;
    apd.parameter_kind = SQL_PARAM_OUTPUT;
    let outputs = output(value::Kind::Text("hi".to_owned()));
    // SAFETY: the buffers above outlive the call.
    assert_eq!(
        unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect("default char output"),
        None
    );
    assert_eq!(&text[..3], b"hi\0");
    assert_eq!(indicator, 2);

    // A defined-but-deferred pair is HYC00.
    let mut interval = [0u8; 28];
    let mut indicator: SQLLEN = 0;
    let mut apd = byte_binding(
        &mut interval,
        &mut indicator,
        SQL_C_INTERVAL_YEAR,
        SQL_INTEGER,
    );
    apd.parameter_kind = SQL_PARAM_OUTPUT;
    let outputs = output(value::Kind::Integer(7));
    // SAFETY: the buffer is sized for the interval target.
    assert_eq!(
        unsafe { write_output_parameters(&[(1, apd)], &outputs) }
            .expect_err("deferred pair")
            .sql_state,
        "HYC00"
    );

    // A pair the SQL-to-C matrix does not define is 07006.
    let mut guid = [0u8; 16];
    let mut indicator: SQLLEN = 0;
    let mut apd = byte_binding(&mut guid, &mut indicator, SQL_C_GUID, SQL_INTEGER);
    apd.parameter_kind = SQL_PARAM_OUTPUT;
    let outputs = output(value::Kind::Integer(7));
    // SAFETY: the buffer is sized for the GUID target.
    assert_eq!(
        unsafe { write_output_parameters(&[(1, apd)], &outputs) }
            .expect_err("undefined pair")
            .sql_state,
        "07006"
    );
}

#[test]
fn sqlsetpos_bound_column_numeric_uses_ard_precision_and_scale() {
    fn column(
        target_type: SQLSMALLINT,
        value: usize,
        buffer_length: SQLLEN,
        indicator: usize,
    ) -> ColumnBinding {
        ColumnBinding {
            target_type,
            target_value: value,
            buffer_length,
            indicator,
            octet_length: indicator,
        }
    }
    fn kind(cell: &Cell) -> &value::Kind {
        cell.value
            .as_ref()
            .and_then(|value| value.kind.as_ref())
            .expect("a typed cell")
    }

    // ARD precision 5 / scale 2 governs over the struct's precision and
    // scale bytes: magnitude 12345 becomes decimal 123.45.
    let mut numeric = numeric_struct_bytes(9, 7, 1, 12_345);
    let mut indicator: SQLLEN = 19;
    let binding = column(
        SQL_C_NUMERIC,
        numeric.as_mut_ptr() as usize,
        numeric.len() as SQLLEN,
        (&mut indicator as *mut SQLLEN) as usize,
    );
    // SAFETY: the numeric struct and indicator outlive the call.
    let cell: flex_odbc_proto::Cell =
        unsafe { bound_column_value(&binding, SQL_DECIMAL, 5, 2, 5, 2) }
            .expect("ARD scale")
            .into();
    assert_eq!(
        kind(&cell),
        &value::Kind::DecimalValue(DecimalValue {
            unscaled: 12_345,
            scale: 2,
            unscaled_be: Vec::new(),
        })
    );

    // With the ARD unset the defaults 38/0 govern; the struct's pbyte 9 and
    // sbyte 7 are ignored.
    let mut indicator: SQLLEN = 19;
    let binding = column(
        SQL_C_NUMERIC,
        numeric.as_mut_ptr() as usize,
        numeric.len() as SQLLEN,
        (&mut indicator as *mut SQLLEN) as usize,
    );
    // SAFETY: the numeric struct and indicator outlive the call.
    let cell: flex_odbc_proto::Cell =
        unsafe { bound_column_value(&binding, SQL_DECIMAL, 38, 0, 38, 0) }
            .expect("defaults")
            .into();
    assert_eq!(
        kind(&cell),
        &value::Kind::DecimalValue(DecimalValue {
            unscaled: 12_345,
            scale: 0,
            unscaled_be: Vec::new(),
        })
    );

    // Whole-digit loss against the target decimal precision is 22003.
    let mut indicator: SQLLEN = 19;
    let binding = column(
        SQL_C_NUMERIC,
        numeric.as_mut_ptr() as usize,
        numeric.len() as SQLLEN,
        (&mut indicator as *mut SQLLEN) as usize,
    );
    // SAFETY: the numeric struct and indicator outlive the call.
    assert_eq!(
        unsafe { bound_column_value(&binding, SQL_DECIMAL, 3, 2, 5, 2) }
            .expect_err("whole-digit loss")
            .sql_state,
        "22003"
    );

    // SQL_C_DEFAULT resolves to SQL_C_SLONG for an INTEGER column.
    let mut integer: i32 = 42;
    let mut indicator: SQLLEN = 0;
    let binding = column(
        SQL_C_DEFAULT,
        (&mut integer as *mut i32) as usize,
        4,
        (&mut indicator as *mut SQLLEN) as usize,
    );
    // SAFETY: the integer and indicator outlive the call.
    let cell: flex_odbc_proto::Cell =
        unsafe { bound_column_value(&binding, SQL_INTEGER, 10, 0, 38, 0) }
            .expect("default")
            .into();
    assert_eq!(kind(&cell), &value::Kind::Integer(42));
}
