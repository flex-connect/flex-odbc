use super::*;

#[test]
fn character_binary_is_a_known_pair() {
    // The C type and the SQL type resolve independently: SQL_C_CHAR (1) as
    // the source and SQL_BINARY (-2) as the target name a defined,
    // implemented pair, as does the wide source to SQL_VARBINARY.
    assert!(check_pair(SQL_C_CHAR, SQL_BINARY).is_ok());
    assert!(check_pair(SQL_C_WCHAR, SQL_VARBINARY).is_ok());
}

#[test]
fn undefined_and_deferred_pairs_follow_the_family_check() {
    let mut numeric = [0u8; 19];
    let mut indicator: SQLLEN = numeric.len() as SQLLEN;
    // A defined pair answers 07006 for a target outside its table and
    // HYC00 for a target inside it that this slice still defers.
    let apd = byte_binding(&mut numeric, &mut indicator, SQL_C_NUMERIC, SQL_TYPE_DATE);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
    let apd = byte_binding(
        &mut numeric,
        &mut indicator,
        SQL_C_NUMERIC,
        crate::odbc::convert::types::SQL_INTERVAL_DAY,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "HYC00");

    // The family check precedes the struct's value states: an out-of-domain
    // magnitude still answers 07006 or HYC00 for the pair.
    let mut beyond = [0u8; 19];
    beyond[2] = 1;
    beyond[3..].copy_from_slice(&12_345_678_901_234_567_890u128.to_le_bytes());
    let apd = byte_binding(&mut beyond, &mut indicator, SQL_C_NUMERIC, SQL_TYPE_DATE);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
    let apd = byte_binding(
        &mut beyond,
        &mut indicator,
        SQL_C_NUMERIC,
        crate::odbc::convert::types::SQL_INTERVAL_DAY,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "HYC00");

    let mut guid = GUID_STRUCT.to_vec();
    let mut indicator: SQLLEN = guid.len() as SQLLEN;
    let apd = byte_binding(&mut guid, &mut indicator, SQL_C_GUID, SQL_INTEGER);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
    let mut guid = GUID_STRUCT.to_vec();
    let mut indicator: SQLLEN = guid.len() as SQLLEN;
    let mut apd = byte_binding(&mut guid, &mut indicator, SQL_C_GUID, SQL_CHAR);
    apd.column_size = 36;
    assert_eq!(
        materialize_one(apd).expect("SQL_C_GUID -> SQL_CHAR"),
        value::Kind::Text(GUID_TEXT.to_owned())
    );

    // Character to binary is defined and implemented.
    let mut text = b"01".to_vec();
    let mut indicator: SQLLEN = 2;
    let mut apd = byte_binding(&mut text, &mut indicator, SQL_C_CHAR, SQL_BINARY);
    apd.column_size = 1;
    assert_eq!(
        materialize_one(apd).expect("SQL_C_CHAR -> SQL_BINARY"),
        value::Kind::Binary(vec![0x01])
    );

    // Character to interval is defined and converts the literal.
    let mut literal = b"INTERVAL '1' DAY".to_vec();
    let mut indicator: SQLLEN = literal.len() as SQLLEN;
    let mut apd = byte_binding(
        &mut literal,
        &mut indicator,
        SQL_C_CHAR,
        crate::odbc::convert::types::SQL_INTERVAL_DAY,
    );
    apd.column_size = 15;
    assert_eq!(
        materialize_one(apd).expect("SQL_C_CHAR -> SQL_INTERVAL_DAY"),
        value::Kind::Text("1".to_owned())
    );
}

#[test]
fn interval_and_guid_family_boundaries_follow_the_tables() {
    // The function-specific C to SQL: GUID table defines the six character
    // targets and SQL_GUID; each defined pair converts.
    let mut guid = GUID_STRUCT.to_vec();
    let mut indicator: SQLLEN = guid.len() as SQLLEN;
    let mut apd = byte_binding(&mut guid, &mut indicator, SQL_C_GUID, SQL_VARCHAR);
    apd.column_size = 36;
    assert_eq!(
        materialize_one(apd).expect("SQL_C_GUID -> SQL_VARCHAR"),
        value::Kind::Text(GUID_TEXT.to_owned())
    );
    let mut guid = GUID_STRUCT.to_vec();
    let mut indicator: SQLLEN = guid.len() as SQLLEN;
    let apd = byte_binding(&mut guid, &mut indicator, SQL_C_GUID, SQL_GUID);
    assert_eq!(
        materialize_one(apd).expect("SQL_C_GUID -> SQL_GUID"),
        value::Kind::Binary(GUID_CANONICAL.to_vec())
    );
    // A target outside the GUID table is undefined.
    let mut guid = GUID_STRUCT.to_vec();
    let mut indicator: SQLLEN = guid.len() as SQLLEN;
    let apd = byte_binding(&mut guid, &mut indicator, SQL_C_GUID, SQL_INTEGER);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");

    // Footnote [a]: an exact numeric source reaches a single-field interval
    // target only; a multi-field interval target is undefined.
    let mut value: i32 = 42;
    let mut indicator: SQLLEN = 0;
    let mut exact = binding(SQL_C_SLONG, SQL_INTERVAL_YEAR);
    exact.value = (&mut value as *mut i32) as usize;
    exact.indicator = (&mut indicator as *mut SQLLEN) as usize;
    assert_eq!(materialize_one(exact).unwrap_err().sql_state, "HYC00");
    let mut exact = binding(SQL_C_SLONG, SQL_INTERVAL_DAY_TO_SECOND);
    exact.value = (&mut value as *mut i32) as usize;
    exact.indicator = (&mut indicator as *mut SQLLEN) as usize;
    assert_eq!(materialize_one(exact).unwrap_err().sql_state, "07006");

    // A multi-field interval target is outside the numeric table.
    let mut numeric = [0u8; 19];
    let mut numeric_indicator: SQLLEN = numeric.len() as SQLLEN;
    let apd = byte_binding(
        &mut numeric,
        &mut numeric_indicator,
        SQL_C_NUMERIC,
        SQL_INTERVAL_DAY_TO_SECOND,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");

    // Footnote [b]: an interval C source reaches an exact numeric target
    // only when its structure is single-field.
    let mut interval = [0u8; 28];
    let mut interval_indicator: SQLLEN = interval.len() as SQLLEN;
    let apd = byte_binding(
        &mut interval,
        &mut interval_indicator,
        SQL_C_INTERVAL_YEAR,
        SQL_INTEGER,
    );
    assert_eq!(
        materialize_one(apd).expect("single-field interval -> exact numeric"),
        value::Kind::Integer(0)
    );
    let apd = byte_binding(
        &mut interval,
        &mut interval_indicator,
        SQL_C_INTERVAL_DAY_TO_SECOND,
        SQL_INTEGER,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");

    // The interval tables are class-local: a year-month C type does not
    // reach a day-time interval target, and the reverse.
    let apd = byte_binding(
        &mut interval,
        &mut interval_indicator,
        SQL_C_INTERVAL_YEAR,
        SQL_INTERVAL_DAY,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
    let apd = byte_binding(
        &mut interval,
        &mut interval_indicator,
        SQL_C_INTERVAL_DAY,
        SQL_INTERVAL_YEAR,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");

    // A same-class interval target is an ordinary defined pair.
    let apd = byte_binding(
        &mut interval,
        &mut interval_indicator,
        SQL_C_INTERVAL_YEAR,
        SQL_INTERVAL_YEAR,
    );
    assert!(
        materialize_one(apd).is_ok(),
        "SQL_C_INTERVAL_YEAR -> SQL_INTERVAL_YEAR"
    );
    let apd = byte_binding(
        &mut interval,
        &mut interval_indicator,
        SQL_C_INTERVAL_DAY_TO_SECOND,
        SQL_INTERVAL_DAY_TO_SECOND,
    );
    assert!(
        materialize_one(apd).is_ok(),
        "SQL_C_INTERVAL_DAY_TO_SECOND -> SQL_INTERVAL_DAY_TO_SECOND"
    );

    // An approximate source has no interval target.
    let mut approximate: f64 = 1.0;
    let mut approximate_indicator: SQLLEN = 0;
    let mut apd = binding(SQL_C_DOUBLE, SQL_INTERVAL_DAY);
    apd.value = (&mut approximate as *mut f64) as usize;
    apd.indicator = (&mut approximate_indicator as *mut SQLLEN) as usize;
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
}

#[test]
fn bit_to_interval_is_undefined() {
    let mut bit: u8 = 1;
    let mut indicator: SQLLEN = 0;
    let mut apd = binding(SQL_C_BIT, crate::odbc::convert::types::SQL_INTERVAL_DAY);
    apd.value = (&mut bit as *mut u8) as usize;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    // The C to SQL: Bit table has no interval row.
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
}
