use super::*;

#[test]
fn binary_values_convert_to_binary_character_and_fixed_targets() {
    let raw = [0x01u8, 0x02, 0x03, 0x04];
    let mut buffer = raw.to_vec();
    let mut indicator: SQLLEN = buffer.len() as SQLLEN;
    let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_BINARY);
    assert_eq!(
        materialize_one(apd).expect("binary -> binary"),
        value::Kind::Binary(raw.to_vec())
    );

    let mut buffer = raw.to_vec();
    let mut indicator: SQLLEN = buffer.len() as SQLLEN;
    let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_VARBINARY);
    assert_eq!(
        materialize_one(apd).expect("binary -> varbinary"),
        value::Kind::Binary(raw.to_vec())
    );

    let mut buffer = b"abcd".to_vec();
    let mut indicator: SQLLEN = buffer.len() as SQLLEN;
    let mut apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_VARCHAR);
    apd.column_size = 4;
    assert_eq!(
        materialize_one(apd).expect("binary -> character"),
        value::Kind::Text("abcd".to_owned())
    );

    let mut buffer = 42i32.to_le_bytes().to_vec();
    let mut indicator: SQLLEN = buffer.len() as SQLLEN;
    let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_INTEGER);
    assert_eq!(
        materialize_one(apd).expect("binary -> integer"),
        value::Kind::Integer(42)
    );

    // SQL_TINYINT is signed: 0xFF is -1.
    let mut buffer = vec![0xFFu8];
    let mut indicator: SQLLEN = 1;
    let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_TINYINT);
    assert_eq!(
        materialize_one(apd).expect("binary -> tinyint"),
        value::Kind::Integer(-1)
    );

    let mut buffer = vec![1u8];
    let mut indicator: SQLLEN = 1;
    let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_BIT);
    assert_eq!(
        materialize_one(apd).expect("binary -> bit"),
        value::Kind::Bit(true)
    );

    let date = DateStruct {
        year: 2024,
        month: 2,
        day: 29,
    };
    let mut buffer = struct_bytes(&date);
    let mut indicator: SQLLEN = buffer.len() as SQLLEN;
    let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_TYPE_DATE);
    assert_eq!(
        materialize_one(apd).expect("binary -> date"),
        value::Kind::Date(DateValue {
            year: 2024,
            month: 2,
            day: 29,
        })
    );

    let timestamp = TimestampStruct {
        year: 2024,
        month: 2,
        day: 29,
        hour: 10,
        minute: 30,
        second: 0,
        fraction: 0,
    };
    let mut buffer = struct_bytes(&timestamp);
    let mut indicator: SQLLEN = buffer.len() as SQLLEN;
    let apd = byte_binding(
        &mut buffer,
        &mut indicator,
        SQL_C_BINARY,
        SQL_TYPE_TIMESTAMP,
    );
    assert_eq!(
        materialize_one(apd).expect("binary -> timestamp"),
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
}

#[test]
fn binary_length_states_follow_the_binary_table() {
    // A fixed target whose SQL data length differs from the byte count is
    // 22003.
    let mut buffer = 42i32.to_le_bytes().to_vec();
    let mut indicator: SQLLEN = buffer.len() as SQLLEN;
    let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_SMALLINT);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22003");

    // Data longer than the bound column is 22001.
    let mut buffer = b"abcdef".to_vec();
    let mut indicator: SQLLEN = buffer.len() as SQLLEN;
    let mut apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_VARCHAR);
    apd.column_size = 4;
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");

    // A wide character target counts characters, not source bytes.
    let mut buffer = b"abc".to_vec();
    let mut indicator: SQLLEN = 3;
    let mut apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_WVARCHAR);
    apd.column_size = 2;
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
    let mut apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_WVARCHAR);
    apd.column_size = 3;
    assert_eq!(
        materialize_one(apd).expect("binary -> wide character"),
        value::Kind::Text("abc".to_owned())
    );

    // A binary source to an interval target is undefined.
    let mut buffer = b"ab".to_vec();
    let mut indicator: SQLLEN = 2;
    let apd = byte_binding(
        &mut buffer,
        &mut indicator,
        SQL_C_BINARY,
        crate::odbc::convert::types::SQL_INTERVAL_DAY,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");

    // A binary source to SQL_GUID is undefined.
    let mut buffer = vec![0u8; 16];
    let mut indicator: SQLLEN = 16;
    let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_GUID);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
}

#[test]
fn binary_sql_length_pins_the_driver_defined_layouts() {
    assert_eq!(binary_sql_length(SQL_TINYINT), Some(1));
    assert_eq!(binary_sql_length(SQL_BIT), Some(1));
    assert_eq!(binary_sql_length(SQL_SMALLINT), Some(2));
    assert_eq!(binary_sql_length(SQL_INTEGER), Some(4));
    assert_eq!(binary_sql_length(SQL_REAL), Some(4));
    assert_eq!(binary_sql_length(SQL_BIGINT), Some(8));
    assert_eq!(binary_sql_length(SQL_FLOAT), Some(8));
    assert_eq!(binary_sql_length(SQL_DOUBLE), Some(8));
    assert_eq!(binary_sql_length(SQL_TYPE_DATE), Some(6));
    assert_eq!(binary_sql_length(SQL_DATE), Some(6));
    assert_eq!(binary_sql_length(SQL_TYPE_TIME), Some(6));
    assert_eq!(binary_sql_length(SQL_TIME), Some(6));
    assert_eq!(binary_sql_length(SQL_TYPE_TIMESTAMP), Some(16));
    assert_eq!(binary_sql_length(SQL_TIMESTAMP), Some(16));
    assert_eq!(binary_sql_length(SQL_NUMERIC), Some(19));
    assert_eq!(binary_sql_length(SQL_DECIMAL), Some(19));
    assert_eq!(binary_sql_length(SQL_VARCHAR), None);
    assert_eq!(binary_sql_length(SQL_BINARY), None);
    assert_eq!(binary_sql_length(SQL_GUID), None);

    // The 19-byte SQL_NUMERIC_STRUCT layout: precision, scale, sign, and a
    // little-endian magnitude.
    let mut bytes = vec![0u8; 19];
    bytes[0] = 5;
    bytes[1] = 2;
    bytes[2] = 1;
    bytes[3..11].copy_from_slice(&12_345u64.to_le_bytes());
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_BINARY, SQL_DECIMAL);
    assert_eq!(
        materialize_one(apd).expect("binary numeric"),
        value::Kind::DecimalValue(DecimalValue {
            unscaled: 12_345,
            scale: 2,
            unscaled_be: Vec::new(),
        })
    );

    bytes[2] = 0;
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_BINARY, SQL_NUMERIC);
    assert_eq!(
        materialize_one(apd).expect("negative binary numeric"),
        value::Kind::DecimalValue(DecimalValue {
            unscaled: -12_345,
            scale: 2,
            unscaled_be: Vec::new(),
        })
    );
}
