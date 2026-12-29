use super::*;

#[test]
fn guid_struct_reorders_to_canonical() {
    let mut bytes = GUID_STRUCT.to_vec();
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = guid_apd(&mut bytes, &mut indicator, SQL_GUID, 16);
    assert_eq!(
        materialize_one(apd).expect("SQL_C_GUID -> SQL_GUID"),
        value::Kind::Binary(GUID_CANONICAL.to_vec())
    );
}

#[test]
fn guid_struct_renders_canonical_uppercase_text() {
    let mut bytes = GUID_STRUCT.to_vec();
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = guid_apd(&mut bytes, &mut indicator, SQL_VARCHAR, 36);
    assert_eq!(
        materialize_one(apd).expect("SQL_C_GUID -> SQL_VARCHAR"),
        value::Kind::Text(GUID_TEXT.to_owned())
    );
}

#[test]
fn guid_character_target_36_succeeds() {
    let mut bytes = GUID_STRUCT.to_vec();
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = guid_apd(&mut bytes, &mut indicator, SQL_CHAR, 36);
    assert_eq!(
        materialize_one(apd).expect("36-character column"),
        value::Kind::Text(GUID_TEXT.to_owned())
    );
}

#[test]
fn guid_character_target_35_is_22001() {
    let mut bytes = GUID_STRUCT.to_vec();
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = guid_apd(&mut bytes, &mut indicator, SQL_CHAR, 35);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
}

#[test]
fn guid_character_target_zero_is_22001() {
    let mut bytes = GUID_STRUCT.to_vec();
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = guid_apd(&mut bytes, &mut indicator, SQL_CHAR, 0);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
}

#[test]
fn guid_wide_character_target_counts_characters() {
    let mut bytes = GUID_STRUCT.to_vec();
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = guid_apd(&mut bytes, &mut indicator, SQL_WVARCHAR, 36);
    assert_eq!(
        materialize_one(apd).expect("36-character wide column"),
        value::Kind::Text(GUID_TEXT.to_owned())
    );

    let mut bytes = GUID_STRUCT.to_vec();
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = guid_apd(&mut bytes, &mut indicator, SQL_WVARCHAR, 35);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
}

#[test]
fn guid_input_ignores_indicator_and_buffer_length() {
    for indicator in [0, 99, SQLLEN::from(SQL_NTS)] {
        for buffer_length in [0, 1] {
            let mut bytes = GUID_STRUCT.to_vec();
            let mut indicator = indicator;
            let mut apd = guid_apd(&mut bytes, &mut indicator, SQL_VARCHAR, 36);
            apd.buffer_length = buffer_length;
            assert_eq!(
                materialize_one(apd).expect("the 16 bytes are read"),
                value::Kind::Text(GUID_TEXT.to_owned()),
                "indicator {indicator}, buffer length {buffer_length}"
            );
        }
    }
}

#[test]
fn guid_null_data_is_a_null_parameter() {
    let mut indicator: SQLLEN = SQL_NULL_DATA;
    let mut apd = binding(SQL_C_GUID, SQL_VARCHAR);
    apd.column_size = 36;
    apd.value = 0;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    // SAFETY: a NULL parameter reads no value buffer.
    let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("null parameter");
    let cell = parameters[0].value.as_ref().expect("a cell");
    assert!(cell.null);
    assert!(cell.value.is_none());
}

#[test]
fn guid_default_param_is_07s01() {
    let mut bytes = GUID_STRUCT.to_vec();
    let mut indicator: SQLLEN = SQL_DEFAULT_PARAM;
    let apd = guid_apd(&mut bytes, &mut indicator, SQL_VARCHAR, 36);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07S01");
}

#[test]
fn guid_undefined_target_is_07006() {
    let mut bytes = GUID_STRUCT.to_vec();
    let mut indicator: SQLLEN = bytes.len() as SQLLEN;
    let apd = guid_apd(&mut bytes, &mut indicator, SQL_INTEGER, 10);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
}
