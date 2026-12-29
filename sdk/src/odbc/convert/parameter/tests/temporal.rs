use super::*;

#[test]
fn fixed_and_text_timestamp_forms_round_trip_through_text_targets() {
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
    let mut apd = binding(SQL_C_TYPE_TIMESTAMP, SQL_VARCHAR);
    apd.value = (&mut timestamp as *mut TimestampStruct) as usize;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    // SAFETY: the buffers above outlive the call.
    let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
    assert_eq!(
        kind_of(&parameters[0]),
        &value::Kind::Text("2024-02-29 10:30:00".to_owned())
    );
}

#[cfg(test)]
#[test]
#[allow(clippy::too_many_lines)]
fn temporal_structures_convert_across_the_temporal_and_character_targets() {
    let mut date = DateStruct {
        year: 2024,
        month: 2,
        day: 29,
    };
    let mut indicator: SQLLEN = 0;
    let apd = struct_binding(&mut date, &mut indicator, SQL_C_TYPE_DATE, SQL_TYPE_DATE);
    assert_eq!(
        materialize_one(apd).expect("date -> date"),
        value::Kind::Date(DateValue {
            year: 2024,
            month: 2,
            day: 29,
        })
    );

    // The ODBC 2.x identifier routes to the same row.
    let apd = struct_binding(&mut date, &mut indicator, SQL_C_DATE, SQL_DATE);
    assert_eq!(
        materialize_one(apd).expect("2.x date -> date"),
        value::Kind::Date(DateValue {
            year: 2024,
            month: 2,
            day: 29,
        })
    );

    let apd = struct_binding(&mut date, &mut indicator, SQL_C_TYPE_DATE, SQL_CHAR);
    assert_eq!(
        materialize_one(apd).expect("date -> character"),
        value::Kind::Text("2024-02-29".to_owned())
    );

    let apd = struct_binding(
        &mut date,
        &mut indicator,
        SQL_C_TYPE_DATE,
        SQL_TYPE_TIMESTAMP,
    );
    assert_eq!(
        materialize_one(apd).expect("date -> timestamp"),
        value::Kind::Timestamp(TimestampValue {
            year: 2024,
            month: 2,
            day: 29,
            hour: 0,
            minute: 0,
            second: 0,
            nanosecond: 0,
        })
    );

    let mut time = TimeStruct {
        hour: 10,
        minute: 30,
        second: 0,
    };
    let mut indicator: SQLLEN = 0;
    let apd = struct_binding(&mut time, &mut indicator, SQL_C_TYPE_TIME, SQL_TYPE_TIME);
    assert_eq!(
        materialize_one(apd).expect("time -> time"),
        value::Kind::Time(TimeValue {
            hour: 10,
            minute: 30,
            second: 0,
            nanosecond: 0,
        })
    );

    let apd = struct_binding(&mut time, &mut indicator, SQL_C_TIME, SQL_CHAR);
    assert_eq!(
        materialize_one(apd).expect("2.x time -> character"),
        value::Kind::Text("10:30:00".to_owned())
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
    let mut apd = struct_binding(
        &mut timestamp,
        &mut indicator,
        SQL_C_TYPE_TIMESTAMP,
        SQL_TYPE_TIMESTAMP,
    );
    apd.decimal_digits = 0;
    assert_eq!(
        materialize_one(apd).expect("timestamp -> timestamp"),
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

    let apd = struct_binding(&mut timestamp, &mut indicator, SQL_C_TIMESTAMP, SQL_CHAR);
    assert_eq!(
        materialize_one(apd).expect("2.x timestamp -> character"),
        value::Kind::Text("2024-02-29 10:30:00".to_owned())
    );

    // A timestamp with a nonzero time cannot bind to a date.
    let apd = struct_binding(
        &mut timestamp,
        &mut indicator,
        SQL_C_TYPE_TIMESTAMP,
        SQL_TYPE_DATE,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22008");

    // A nonzero fraction cannot bind to a time.
    let mut fractional = TimestampStruct {
        fraction: 500_000_000,
        ..timestamp
    };
    let apd = struct_binding(
        &mut fractional,
        &mut indicator,
        SQL_C_TYPE_TIMESTAMP,
        SQL_TYPE_TIME,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22008");

    // A fraction below the bound precision is 22008 for a timestamp target.
    let mut apd = struct_binding(
        &mut fractional,
        &mut indicator,
        SQL_C_TYPE_TIMESTAMP,
        SQL_TYPE_TIMESTAMP,
    );
    apd.decimal_digits = 0;
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22008");

    // An invalid calendar field is 22007 when the target preserves it ...
    let mut invalid = DateStruct {
        year: 2024,
        month: 2,
        day: 30,
    };
    let apd = struct_binding(&mut invalid, &mut indicator, SQL_C_TYPE_DATE, SQL_TYPE_DATE);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22007");

    // ... and 22008 when rendering it to character data.
    let apd = struct_binding(&mut invalid, &mut indicator, SQL_C_TYPE_DATE, SQL_CHAR);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22008");

    // A date to a time target is an undefined pair.
    let apd = struct_binding(&mut date, &mut indicator, SQL_C_TYPE_DATE, SQL_TYPE_TIME);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
}

#[test]
fn leap_second_bounds_follow_the_gregorian_calendar() {
    let mut indicator: SQLLEN = 0;
    for second in [60u16, 61u16] {
        let mut time = TimeStruct {
            hour: 10,
            minute: 30,
            second,
        };
        let apd = struct_binding(&mut time, &mut indicator, SQL_C_TYPE_TIME, SQL_TYPE_TIME);
        assert_eq!(
            materialize_one(apd).expect("leap-second time"),
            value::Kind::Time(TimeValue {
                hour: 10,
                minute: 30,
                second: u32::from(second),
                nanosecond: 0,
            })
        );

        let mut timestamp = TimestampStruct {
            year: 2024,
            month: 2,
            day: 29,
            hour: 10,
            minute: 30,
            second,
            fraction: 0,
        };
        let apd = struct_binding(
            &mut timestamp,
            &mut indicator,
            SQL_C_TYPE_TIMESTAMP,
            SQL_TYPE_TIMESTAMP,
        );
        assert_eq!(
            materialize_one(apd).expect("leap-second timestamp"),
            value::Kind::Timestamp(TimestampValue {
                year: 2024,
                month: 2,
                day: 29,
                hour: 10,
                minute: 30,
                second: u32::from(second),
                nanosecond: 0,
            })
        );
    }

    // 62 is out of range: an invalid structure is 22007.
    let mut time = TimeStruct {
        hour: 10,
        minute: 30,
        second: 62,
    };
    let apd = struct_binding(&mut time, &mut indicator, SQL_C_TYPE_TIME, SQL_TYPE_TIME);
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22007");

    let mut timestamp = TimestampStruct {
        year: 2024,
        month: 2,
        day: 29,
        hour: 10,
        minute: 30,
        second: 62,
        fraction: 0,
    };
    let apd = struct_binding(
        &mut timestamp,
        &mut indicator,
        SQL_C_TYPE_TIMESTAMP,
        SQL_TYPE_TIMESTAMP,
    );
    assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22007");

    // A character time literal with a leap second is accepted.
    let mut buffer = b"10:30:60\0".to_vec();
    let mut indicator: SQLLEN = 8;
    let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_TIME, 8, 0);
    assert_eq!(
        materialize_one(apd).expect("character leap-second time"),
        value::Kind::Time(TimeValue {
            hour: 10,
            minute: 30,
            second: 60,
            nanosecond: 0,
        })
    );
}
