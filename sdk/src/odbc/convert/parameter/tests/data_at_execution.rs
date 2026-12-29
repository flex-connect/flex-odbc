use super::*;

#[test]
fn unsupported_c_types_and_data_at_execution_are_unimplemented() {
    let mut data_at_exec: SQLLEN = SQL_DATA_AT_EXEC;
    let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
    apd.indicator = (&mut data_at_exec as *mut SQLLEN) as usize;
    // SAFETY: the indicator above outlives the call.
    let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("data at execution");
    assert_eq!(error.sql_state, "HYC00");
}

#[test]
fn data_at_execution_numbers_follow_the_indicator() {
    let mut length_known: SQLLEN = SQL_LEN_DATA_AT_EXEC_OFFSET - 2;
    let mut unknown: SQLLEN = SQL_DATA_AT_EXEC;
    let mut ordinary: SQLLEN = 3;
    let mut first = binding(SQL_C_CHAR, SQL_VARCHAR);
    first.indicator = (&mut length_known as *mut SQLLEN) as usize;
    let mut second = binding(SQL_C_CHAR, SQL_VARCHAR);
    second.indicator = (&mut ordinary as *mut SQLLEN) as usize;
    let mut third = binding(SQL_C_CHAR, SQL_VARCHAR);
    third.indicator = (&mut unknown as *mut SQLLEN) as usize;

    // SAFETY: the indicator cells above outlive the call.
    let numbers = unsafe { data_at_execution_numbers(&[(1, first), (2, second), (3, third)]) };

    assert_eq!(numbers, vec![1, 3]);
}

#[test]
fn assembled_data_at_execution_values_materialize_without_reading_the_binding() {
    // The binding's value pointer is null: a data-at-execution value is
    // assembled from SQLPutData chunks, never read from ParameterValuePtr.
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    let mut text = binding(SQL_C_CHAR, SQL_VARCHAR);
    text.value = 0;
    text.indicator = (&mut indicator as *mut SQLLEN) as usize;
    let mut wide = binding(SQL_C_WCHAR, SQL_VARCHAR);
    wide.value = 0;
    wide.indicator = (&mut indicator as *mut SQLLEN) as usize;
    let mut null = binding(SQL_C_CHAR, SQL_VARCHAR);
    null.value = 0;
    null.indicator = (&mut indicator as *mut SQLLEN) as usize;

    let mut assembled = BTreeMap::new();
    assembled.insert(1, Some(b"abc".to_vec()));
    // A two-unit character split across two chunks decodes from the
    // concatenated bytes; the trailing odd byte of a broken unit is dropped.
    assembled.insert(2, Some(vec![b'H', 0, b'i', 0, 0xFF]));
    assembled.insert(3, None);

    // SAFETY: the assembled values cover every data-at-execution binding,
    // so their null application buffers are never read.
    let parameters = unsafe {
        parameter_values_with_data_at_execution(
            &[(1, text), (2, wide), (3, null)],
            Some(&assembled),
            false,
            0,
        )
    }
    .expect("materialize");

    assert_eq!(
        kind_of(&parameters[0]),
        &value::Kind::Text("abc".to_owned())
    );
    assert_eq!(kind_of(&parameters[1]), &value::Kind::Text("Hi".to_owned()));
    let cell = parameters[2].value.as_ref().expect("a cell");
    assert!(cell.null);
    assert!(cell.value.is_none());
}

#[test]
fn validation_skips_data_at_execution_bindings() {
    // The data-at-execution binding's buffer is not readable; validation
    // must not touch it.
    let mut data_at_exec: SQLLEN = SQL_DATA_AT_EXEC;
    let mut deferred = binding(SQL_C_CHAR, SQL_VARCHAR);
    deferred.value = 0;
    deferred.indicator = (&mut data_at_exec as *mut SQLLEN) as usize;
    let mut literal = b"4\0".to_vec();
    let mut indicator: SQLLEN = 1;
    let mut integer = binding(SQL_C_CHAR, SQL_INTEGER);
    integer.value = literal.as_mut_ptr() as usize;
    integer.buffer_length = literal.len() as SQLLEN;
    integer.indicator = (&mut indicator as *mut SQLLEN) as usize;

    // SAFETY: the ordinary binding's buffers above outlive the call.
    unsafe { validate_parameter_values(&[(1, deferred), (2, integer)]) }
        .expect("valid non-data-at-execution binding");
}

#[test]
fn wide_data_at_execution_rejects_lone_surrogate() {
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    let mut apd = binding(SQL_C_WCHAR, SQL_VARCHAR);
    apd.value = 0;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    let mut assembled = BTreeMap::new();
    assembled.insert(1, Some(vec![0x00, 0xD8, b'a', 0x00]));
    // SAFETY: the assembled value covers the only data-at-execution
    // binding, so its null application buffer is never read.
    let error =
        unsafe { parameter_values_with_data_at_execution(&[(1, apd)], Some(&assembled), false, 0) }
            .expect_err("a lone surrogate must be rejected");
    assert_eq!(error.sql_state, "22018");
}
