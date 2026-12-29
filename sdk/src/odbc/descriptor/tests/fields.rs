use super::*;

#[test]
fn get_desc_rec_length_is_octet_length_on_every_descriptor_type() {
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    ird.materialize(&[
        integer(),
        Column {
            name: "created_at".to_owned(),
            type_code: 93,
            column_size: 23,
            decimal_digits: 3,
            nullable: false,
            nullability: None,
            detail: None,
        },
    ])
    .expect("materialize");

    let count = ird.record(1).expect("integer record");
    assert_eq!(ird.desc_rec_numeric(&count, SQL_DESC_OCTET_LENGTH), Some(4));
    let timestamp = ird.record(2).expect("timestamp record");
    assert_eq!(
        ird.desc_rec_numeric(&timestamp, SQL_DESC_OCTET_LENGTH),
        Some(16)
    );

    let descriptor = explicit_desc(9);
    descriptor
        .set_field(1, SQL_DESC_CONCISE_TYPE, DescriptorFieldValue::Integer(4))
        .expect("concise type");
    descriptor
        .set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(4))
        .expect("octet length");
    let record = descriptor.record(1).expect("explicit record");
    assert_eq!(
        descriptor.desc_rec_numeric(&record, SQL_DESC_OCTET_LENGTH),
        Some(4)
    );
}

#[test]
fn get_desc_rec_type_defaults_and_datetime_subtypes() {
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    ird.materialize(&[
        integer(),
        Column {
            name: "created_at".to_owned(),
            type_code: 93,
            column_size: 23,
            decimal_digits: 3,
            nullable: false,
            nullability: None,
            detail: None,
        },
    ])
    .expect("materialize");
    let integer_record = ird.record(1).expect("integer record");
    assert_eq!(
        ird.desc_rec_numeric(&integer_record, SQL_DESC_TYPE),
        Some(4)
    );
    assert_eq!(
        ird.desc_rec_numeric(&integer_record, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(0)
    );
    let timestamp = ird.record(2).expect("timestamp record");
    assert_eq!(
        ird.desc_rec_numeric(&timestamp, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_DATETIME))
    );
    assert_eq!(
        ird.desc_rec_numeric(&timestamp, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_TIMESTAMP))
    );

    // An explicit record inside SQL_DESC_COUNT that was never written
    // reports the application default SQL_C_DEFAULT.
    let descriptor = explicit_desc(9);
    descriptor
        .set_field(0, SQL_DESC_COUNT, DescriptorFieldValue::Integer(2))
        .expect("count");
    let unwritten = descriptor.record(2).expect("record 2");
    assert_eq!(
        descriptor.desc_rec_numeric(&unwritten, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_C_DEFAULT))
    );

    // An ARD binding overrides the type; the subtype stays 0.
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(7));
    ard.bind_column(
        1,
        ColumnBinding {
            target_type: 1,
            target_value: 0x1000,
            buffer_length: 32,
            indicator: 0,
            octet_length: 0,
        },
    )
    .expect("bind column");
    let bound = ard.record(1).expect("bound record");
    assert_eq!(ard.desc_rec_numeric(&bound, SQL_DESC_TYPE), Some(1));
    assert_eq!(
        ard.desc_rec_numeric(&bound, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(0)
    );
}

#[test]
fn get_desc_rec_datetime_subtype_maps_date_and_time() {
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    ird.materialize(&[
        Column {
            name: "a_date".to_owned(),
            type_code: 91,
            ..Default::default()
        },
        Column {
            name: "a_time".to_owned(),
            type_code: 92,
            ..Default::default()
        },
    ])
    .expect("materialize");
    let date = ird.record(1).expect("date record");
    assert_eq!(
        ird.desc_rec_numeric(&date, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_DATE))
    );
    let time = ird.record(2).expect("time record");
    assert_eq!(
        ird.desc_rec_numeric(&time, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_TIME))
    );
}

#[test]
fn set_desc_rec_writes_the_record_fields_and_grows_the_count() {
    let descriptor = explicit_desc(3);

    descriptor
        .set_desc_rec(3, 1, 0, 8, 0, 0, Some(0x1000), Some(0x2000), Some(0x3000))
        .expect("record 3 write");

    assert_eq!(descriptor.record_count(), 3);
    let record = descriptor.record(3).expect("record 3");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(1)
    );
    assert_eq!(record.descriptor_numeric(None, SQL_DESC_TYPE), Some(1));
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_OCTET_LENGTH),
        Some(8)
    );
    assert_eq!(
        record.descriptor_pointer(None, SQL_DESC_DATA_PTR),
        Some(0x1000)
    );
    assert_eq!(
        record.descriptor_pointer(None, SQL_DESC_INDICATOR_PTR),
        Some(0x3000)
    );
    assert_eq!(
        record.descriptor_pointer(None, SQL_DESC_OCTET_LENGTH_PTR),
        Some(0x2000)
    );
}

#[test]
fn set_desc_rec_stores_numeric_precision_and_scale() {
    let descriptor = explicit_desc(3);

    descriptor
        .set_desc_rec(1, 2, 0, 16, 10, 2, Some(1), Some(2), Some(3))
        .expect("numeric record");

    let record = descriptor.record(1).expect("record 1");
    assert_eq!(record.descriptor_numeric(None, SQL_DESC_TYPE), Some(2));
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_OCTET_LENGTH),
        Some(16)
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_PRECISION),
        Some(10)
    );
    assert_eq!(record.descriptor_numeric(None, SQL_DESC_SCALE), Some(2));
}

#[test]
fn set_desc_rec_null_data_ptr_unbinds_and_drops_the_count() {
    let descriptor = explicit_desc(3);
    descriptor
        .set_desc_rec(1, 1, 0, 32, 0, 0, Some(1), Some(2), Some(3))
        .expect("bound record");
    assert_eq!(descriptor.record_count(), 1);

    descriptor
        .set_desc_rec(1, 1, 0, 32, 0, 0, None, Some(2), Some(3))
        .expect("unbind record");

    assert_eq!(descriptor.record_count(), 0);
}

#[test]
fn set_desc_rec_accepts_a_consistent_fixed_length_record() {
    let descriptor = explicit_desc(3);
    assert_eq!(
        descriptor.set_desc_rec(1, SQL_C_SLONG, 0, 4, 0, 0, Some(1), Some(2), Some(3)),
        Ok(())
    );
    let record = descriptor.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_C_SLONG))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_OCTET_LENGTH),
        Some(4)
    );
}

#[test]
fn set_desc_rec_rejects_inconsistent_type_and_length() {
    // A fixed-size C type requires its byte size.
    let descriptor = explicit_desc(3);
    assert_eq!(
        descriptor.set_desc_rec(1, SQL_C_SLONG, 0, 2, 0, 0, Some(1), Some(2), Some(3)),
        Err(DescriptorSetError::InconsistentData)
    );
    // A negative length is inconsistent even for a variable-length type.
    assert_eq!(
        descriptor.set_desc_rec(1, SQL_C_CHAR, 0, -1, 0, 0, Some(1), Some(2), Some(3)),
        Err(DescriptorSetError::InconsistentData)
    );
    // A null DataPtr still runs the check before the ARD/explicit unbind.
    assert_eq!(
        descriptor.set_desc_rec(1, SQL_C_SLONG, 0, 2, 0, 0, None, Some(2), Some(3)),
        Err(DescriptorSetError::InconsistentData)
    );
    assert_eq!(descriptor.record_count(), 0);
}

#[test]
fn set_desc_rec_checks_the_datetime_interval_code_bullet() {
    let descriptor = explicit_desc(1);
    assert_eq!(
        descriptor.set_desc_rec(
            1,
            SQL_DATETIME,
            SQL_CODE_TIMESTAMP,
            16,
            0,
            0,
            Some(1),
            Some(2),
            Some(3)
        ),
        Ok(())
    );
    assert_eq!(
        descriptor.set_desc_rec(1, SQL_DATETIME, 4, 16, 0, 0, Some(1), Some(2), Some(3)),
        Err(DescriptorSetError::InconsistentData)
    );
}

#[test]
fn set_desc_rec_checks_the_numeric_precision_scale_bullet() {
    let descriptor = explicit_desc(1);
    assert_eq!(
        descriptor.set_desc_rec(1, SQL_C_NUMERIC, 0, 16, 10, 2, Some(1), Some(2), Some(3)),
        Ok(())
    );
    assert_eq!(
        descriptor.set_desc_rec(1, SQL_C_NUMERIC, 0, 16, 10, 11, Some(1), Some(2), Some(3)),
        Err(DescriptorSetError::InconsistentData)
    );
}

#[test]
fn set_desc_rec_checks_the_seconds_precision_bullet() {
    let descriptor = explicit_desc(1);
    assert_eq!(
        descriptor.set_desc_rec(
            1,
            SQL_C_TYPE_TIMESTAMP,
            0,
            16,
            3,
            0,
            Some(1),
            Some(2),
            Some(3)
        ),
        Ok(())
    );
    assert_eq!(
        descriptor.set_desc_rec(
            1,
            SQL_C_TYPE_TIMESTAMP,
            0,
            16,
            10,
            0,
            Some(1),
            Some(2),
            Some(3)
        ),
        Err(DescriptorSetError::InconsistentData)
    );
}

#[test]
fn data_ptr_record_check_applies_the_datetime_and_precision_bullets() {
    // Bullet (1): an explicit datetime code override is checked.
    let datetime = explicit_desc(1);
    datetime
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_DATETIME)),
        )
        .expect("type");
    datetime
        .set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIMESTAMP)),
        )
        .expect("code");
    assert_eq!(datetime.check_data_ptr_record(1), Ok(()));
    datetime
        .set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(0),
        )
        .expect("code");
    assert_eq!(
        datetime.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );

    // Bullet (2): explicit precision and scale overrides are checked.
    let numeric = explicit_desc(2);
    numeric
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_NUMERIC)),
        )
        .expect("type");
    numeric
        .set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10))
        .expect("precision");
    numeric
        .set_field(1, SQL_DESC_SCALE, DescriptorFieldValue::Integer(2))
        .expect("scale");
    assert_eq!(numeric.check_data_ptr_record(1), Ok(()));
    numeric
        .set_field(1, SQL_DESC_SCALE, DescriptorFieldValue::Integer(11))
        .expect("scale");
    assert_eq!(
        numeric.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );

    // Bullet (2): an APD parameter binding's ColumnSize/DecimalDigits are
    // the declared precision and scale when no override exists.
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(3));
    let mut parameter = ParameterBinding {
        value_type: SQL_C_NUMERIC,
        parameter_type: SQL_NUMERIC,
        parameter_kind: SQL_PARAM_INPUT,
        value: 0x1000,
        buffer_length: 16,
        indicator: 0,
        column_size: 10,
        decimal_digits: 11,
        source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
        source_scale: 0,
    };
    apd.bind_parameter(1, parameter).expect("bind parameter");
    assert_eq!(
        apd.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );
    parameter.decimal_digits = 2;
    apd.bind_parameter(1, parameter).expect("rebind parameter");
    assert_eq!(apd.check_data_ptr_record(1), Ok(()));

    // Bullet (3): an explicit precision override on a timestamp is checked.
    let timestamp = explicit_desc(4);
    timestamp
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_TYPE_TIMESTAMP)),
        )
        .expect("type");
    timestamp
        .set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(3))
        .expect("precision");
    assert_eq!(timestamp.check_data_ptr_record(1), Ok(()));
    timestamp
        .set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10))
        .expect("precision");
    assert_eq!(
        timestamp.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );

    // Bullet (3): the ODBC 2.x concise time and timestamp types carry a
    // seconds precision too.
    for (index, type_code) in [SQL_TIME, SQL_TIMESTAMP].into_iter().enumerate() {
        let descriptor = explicit_desc(5 + index);
        descriptor
            .set_field(
                1,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(type_code)),
            )
            .expect("type");
        descriptor
            .set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10))
            .expect("precision");
        assert_eq!(
            descriptor.check_data_ptr_record(1),
            Err(DescriptorSetError::InconsistentData)
        );
    }
}

#[test]
fn ipd_reports_column_size_and_decimal_digits_for_mapped_types() {
    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
    let read = |field: SQLUSMALLINT| -> SQLLEN {
        let record = ipd.record(1).expect("IPD record 1");
        record
            .descriptor_numeric(Some(DescriptorKind::Ipd), field)
            .expect("numeric field")
    };
    let bind = |parameter_type: SQLSMALLINT, column_size: SQLLEN, decimal_digits: SQLLEN| {
        ipd.bind_parameter(
            1,
            parameter_binding(parameter_type, column_size, decimal_digits),
        )
        .expect("bind parameter");
    };

    // Character (narrow and wide) and binary: LENGTH = ColumnSize.
    for parameter_type in [
        SQL_CHAR,
        SQL_VARCHAR,
        SQL_LONGVARCHAR,
        SQL_WCHAR,
        SQL_WVARCHAR,
        SQL_WLONGVARCHAR,
        SQL_BINARY,
        SQL_VARBINARY,
        SQL_LONGVARBINARY,
    ] {
        bind(parameter_type, 20, 5);
        assert_eq!(read(SQL_DESC_LENGTH), 20, "type {parameter_type} LENGTH");
        assert_eq!(read(SQL_DESC_PRECISION), 0);
        assert_eq!(read(SQL_DESC_SCALE), 0, "type {parameter_type} SCALE");
    }

    // Datetime, both identifier families: LENGTH = ColumnSize; PRECISION =
    // DecimalDigits for time and timestamp, 0 for date.
    for (parameter_type, column_size, decimal_digits, precision) in [
        (SQL_DATE, 10, 0, 0),
        (SQL_TIME, 8, 3, 3),
        (SQL_TIMESTAMP, 23, 3, 3),
        (SQL_TYPE_DATE, 10, 0, 0),
        (SQL_TYPE_TIME, 8, 3, 3),
        (SQL_TYPE_TIMESTAMP, 23, 3, 3),
    ] {
        bind(parameter_type, column_size, decimal_digits);
        assert_eq!(
            read(SQL_DESC_LENGTH),
            column_size,
            "type {parameter_type} LENGTH"
        );
        assert_eq!(
            read(SQL_DESC_PRECISION),
            precision,
            "type {parameter_type} PRECISION"
        );
        assert_eq!(read(SQL_DESC_SCALE), 0, "type {parameter_type} SCALE");
    }

    // Intervals: LENGTH = ColumnSize; PRECISION = DecimalDigits only for
    // the seconds-bearing types.
    for parameter_type in SQL_INTERVAL_YEAR..=SQL_INTERVAL_MINUTE_TO_SECOND {
        bind(parameter_type, 10, 4);
        let seconds = matches!(
            parameter_type,
            SQL_INTERVAL_SECOND
                | SQL_INTERVAL_DAY_TO_SECOND
                | SQL_INTERVAL_HOUR_TO_SECOND
                | SQL_INTERVAL_MINUTE_TO_SECOND
        );
        assert_eq!(
            read(SQL_DESC_LENGTH),
            10,
            "interval {parameter_type} LENGTH"
        );
        assert_eq!(
            read(SQL_DESC_PRECISION),
            if seconds { 4 } else { 0 },
            "interval {parameter_type} PRECISION"
        );
        assert_eq!(read(SQL_DESC_SCALE), 0, "interval {parameter_type} SCALE");
        assert_eq!(
            read(SQL_DESC_DATETIME_INTERVAL_PRECISION),
            2,
            "interval {parameter_type} DATETIME_INTERVAL_PRECISION"
        );
    }
    // A seconds-bearing interval's default seconds precision is 6.
    bind(SQL_INTERVAL_SECOND, 10, 0);
    assert_eq!(
        read(SQL_DESC_PRECISION),
        6,
        "interval default seconds precision"
    );

    // Exact and approximate numeric: PRECISION = ColumnSize; SCALE =
    // DecimalDigits for DECIMAL/NUMERIC only.
    for (parameter_type, column_size, decimal_digits, scale) in [
        (SQL_DECIMAL, 12, 4, 4),
        (SQL_NUMERIC, 12, 4, 4),
        (SQL_FLOAT, 24, 4, 0),
        (SQL_REAL, 24, 4, 0),
        (SQL_DOUBLE, 24, 4, 0),
    ] {
        bind(parameter_type, column_size, decimal_digits);
        assert_eq!(read(SQL_DESC_LENGTH), 0, "type {parameter_type} LENGTH");
        assert_eq!(
            read(SQL_DESC_PRECISION),
            column_size,
            "type {parameter_type} PRECISION"
        );
        assert_eq!(read(SQL_DESC_SCALE), scale, "type {parameter_type} SCALE");
    }

    // Ignored types report the unset default 0.
    for parameter_type in [SQL_INTEGER, SQL_SMALLINT, SQL_TINYINT, SQL_BIGINT, SQL_BIT] {
        bind(parameter_type, 10, 4);
        assert_eq!(read(SQL_DESC_LENGTH), 0, "type {parameter_type} LENGTH");
        assert_eq!(
            read(SQL_DESC_PRECISION),
            0,
            "type {parameter_type} PRECISION"
        );
        assert_eq!(read(SQL_DESC_SCALE), 0, "type {parameter_type} SCALE");
    }

    // SQLGetDescRec reads the same precision and scale through
    // desc_rec_numeric.
    bind(SQL_TYPE_TIMESTAMP, 23, 3);
    let record = ipd.record(1).expect("IPD record 1");
    assert_eq!(ipd.desc_rec_numeric(&record, SQL_DESC_PRECISION), Some(3));
    assert_eq!(ipd.desc_rec_numeric(&record, SQL_DESC_SCALE), Some(0));
    bind(SQL_NUMERIC, 12, 4);
    let record = ipd.record(1).expect("IPD record 1");
    assert_eq!(ipd.desc_rec_numeric(&record, SQL_DESC_PRECISION), Some(12));
    assert_eq!(ipd.desc_rec_numeric(&record, SQL_DESC_SCALE), Some(4));
}

#[test]
fn apd_binding_does_not_map_column_size_or_decimal_digits() {
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(2));
    for (value_type, parameter_type, column_size, decimal_digits) in [
        (SQL_C_CHAR, SQL_VARCHAR, 20, 5),
        (SQL_C_NUMERIC, SQL_NUMERIC, 12, 4),
        (SQL_C_TYPE_TIMESTAMP, SQL_TYPE_TIMESTAMP, 23, 3),
    ] {
        apd.bind_parameter(
            1,
            ParameterBinding {
                value_type,
                parameter_type,
                parameter_kind: SQL_PARAM_INPUT,
                value: 0x1000,
                buffer_length: 64,
                indicator: 0,
                column_size,
                decimal_digits,
                source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
                source_scale: 0,
            },
        )
        .expect("bind parameter");
        let record = apd.record(1).expect("APD record 1");
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Apd), SQL_DESC_LENGTH),
            Some(0),
            "APD type {parameter_type} LENGTH"
        );
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Apd), SQL_DESC_PRECISION),
            Some(0),
            "APD type {parameter_type} PRECISION"
        );
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Apd), SQL_DESC_SCALE),
            Some(0),
            "APD type {parameter_type} SCALE"
        );
    }
}

#[test]
fn ipd_binding_consistency_check_uses_the_mapped_precision_and_scale() {
    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(3));
    let bind = |parameter_type: SQLSMALLINT, column_size: SQLLEN, decimal_digits: SQLLEN| {
        ipd.bind_parameter(
            1,
            parameter_binding(parameter_type, column_size, decimal_digits),
        )
        .expect("bind parameter");
    };

    // Timestamp: DecimalDigits is the declared precision, so 3 passes and
    // 10 fails the seconds-precision bound.
    bind(SQL_TYPE_TIMESTAMP, 23, 3);
    assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
    bind(SQL_TYPE_TIMESTAMP, 23, 10);
    assert_eq!(
        ipd.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );
    // The ODBC 2.x aliases follow the same rule.
    bind(SQL_TIMESTAMP, 23, 3);
    assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
    bind(SQL_TIMESTAMP, 23, 10);
    assert_eq!(
        ipd.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );
    bind(SQL_TIME, 8, 3);
    assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
    bind(SQL_TIME, 8, 10);
    assert_eq!(
        ipd.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );

    // Numeric: ColumnSize is the declared precision and DecimalDigits the
    // declared scale.
    bind(SQL_NUMERIC, 10, 2);
    assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
    bind(SQL_NUMERIC, 10, 11);
    assert_eq!(
        ipd.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );
    bind(SQL_DECIMAL, 10, 2);
    assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
    bind(SQL_DECIMAL, 39, 2);
    assert_eq!(
        ipd.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );
    bind(SQL_FLOAT, 24, 4);
    assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
    bind(SQL_FLOAT, 54, 4);
    assert_eq!(
        ipd.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );
    bind(SQL_REAL, 24, 4);
    assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
    bind(SQL_REAL, 25, 4);
    assert_eq!(
        ipd.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );
    bind(SQL_DOUBLE, 53, 4);
    assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
    bind(SQL_DOUBLE, 54, 4);
    assert_eq!(
        ipd.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );

    // Ignored arguments do not fail the check: an integer's DecimalDigits
    // is not its scale, and a character type has no numeric rule.
    bind(SQL_INTEGER, 10, 4);
    assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
    bind(SQL_INTEGER, 10, 11);
    assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
    bind(SQL_VARCHAR, 20, 5);
    assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
    bind(SQL_INTERVAL_YEAR, 10, 10);
    assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
    bind(SQL_INTERVAL_SECOND, 10, 3);
    assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
    bind(SQL_INTERVAL_SECOND, 10, 10);
    assert_eq!(
        ipd.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );
    bind(SQL_BIT, 1, 4);
    assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
}

#[test]
fn set_desc_rec_accepts_verbose_datetime_and_interval_type_codes() {
    // `SQL_DESC_TYPE` may name a valid ODBC SQL type; the datetime and
    // interval verbose codes are not C targets, so the check accepts them
    // without widening `CType`.
    let descriptor = explicit_desc(3);
    assert_eq!(
        descriptor.set_desc_rec(1, SQL_DATETIME, 3, 16, 0, 0, Some(1), Some(2), Some(3)),
        Ok(())
    );
    assert_eq!(
        descriptor.set_desc_rec(
            2,
            SQL_INTERVAL_TYPE_CODE,
            1,
            4,
            0,
            0,
            Some(1),
            Some(2),
            Some(3)
        ),
        Ok(())
    );
}

#[test]
fn set_desc_rec_stores_and_derives_datetime_and_interval_subtypes() {
    let descriptor = explicit_desc(3);
    descriptor
        .set_desc_rec(1, SQL_DATETIME, 3, 16, 0, 0, Some(1), Some(2), Some(3))
        .expect("datetime record");
    descriptor
        .set_desc_rec(
            2,
            SQL_INTERVAL_TYPE_CODE,
            1,
            4,
            0,
            0,
            Some(1),
            Some(2),
            Some(3),
        )
        .expect("interval record");

    let datetime = descriptor.record(1).expect("datetime record");
    assert_eq!(
        datetime.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_TYPE_TIMESTAMP))
    );
    assert_eq!(
        datetime.descriptor_numeric(None, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_DATETIME))
    );
    assert_eq!(
        datetime.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_TIMESTAMP))
    );
    assert_eq!(
        descriptor.desc_rec_numeric(&datetime, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_DATETIME))
    );
    assert_eq!(
        descriptor.desc_rec_numeric(&datetime, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_TIMESTAMP))
    );
    assert_eq!(
        descriptor.desc_rec_numeric(&datetime, SQL_DESC_OCTET_LENGTH),
        Some(16)
    );

    let interval = descriptor.record(2).expect("interval record");
    assert_eq!(
        interval.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_YEAR))
    );
    assert_eq!(
        interval.descriptor_numeric(None, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
    );
    assert_eq!(
        interval.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(1)
    );
    assert_eq!(
        descriptor.desc_rec_numeric(&interval, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
    );
    assert_eq!(
        descriptor.desc_rec_numeric(&interval, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(1)
    );
    assert_eq!(
        descriptor.desc_rec_numeric(&interval, SQL_DESC_OCTET_LENGTH),
        Some(4)
    );
}

#[test]
fn set_field_type_distinguishes_verbose_interval_from_concise_time() {
    // SQL_DESC_TYPE = SQL_INTERVAL (10) is the verbose interval family;
    // with subcode 1 it derives SQL_INTERVAL_YEAR (101).
    let descriptor = explicit_desc(3);
    descriptor
        .set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(1),
        )
        .expect("subcode");
    descriptor
        .set_field(
            1,
            SQL_DESC_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTERVAL_TYPE_CODE)),
        )
        .expect("verbose interval type");
    let record = descriptor.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_YEAR))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(1)
    );
    assert_eq!(
        descriptor.desc_rec_numeric(&record, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
    );

    // The reverse order: SQL_DESC_TYPE first, then the subcode updates the
    // derived concise type.
    let reverse = explicit_desc(4);
    reverse
        .set_field(
            1,
            SQL_DESC_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTERVAL_TYPE_CODE)),
        )
        .expect("verbose interval type");
    reverse
        .set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(1),
        )
        .expect("subcode");
    let record = reverse.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_YEAR))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(1)
    );

    // SQL_DESC_CONCISE_TYPE = 10 is concise SQL_TIME/SQL_C_TIME: it reports
    // SQL_DATETIME (9) and subcode 2.
    let concise = explicit_desc(5);
    concise
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_TIME)),
        )
        .expect("concise time");
    let record = concise.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_DATETIME))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_TIME))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_TIME))
    );
}

#[test]
fn data_ptr_check_treats_concise_time_as_fixed_size() {
    // A concise SQL_TIME/SQL_C_TIME (10) is time (6 bytes), not the verbose
    // SQL_INTERVAL (10) that maps to an interval concise type.
    let explicit = explicit_desc(1);
    explicit
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_TIME)),
        )
        .expect("concise time");
    explicit
        .set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(16))
        .expect("length");
    assert_eq!(
        explicit.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );
    explicit
        .set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(6))
        .expect("length");
    assert_eq!(explicit.check_data_ptr_record(1), Ok(()));

    // A verbose SQL_INTERVAL (10) with subcode 1 is an interval, which has
    // no fixed size in the host table.
    let interval = explicit_desc(2);
    interval
        .set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(1),
        )
        .expect("subcode");
    interval
        .set_field(
            1,
            SQL_DESC_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTERVAL_TYPE_CODE)),
        )
        .expect("verbose interval");
    interval
        .set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(4))
        .expect("length");
    assert_eq!(interval.check_data_ptr_record(1), Ok(()));
}

#[test]
fn set_desc_rec_ignores_subtype_for_a_non_datetime_type() {
    let descriptor = explicit_desc(3);
    descriptor
        .set_desc_rec(1, SQL_C_CHAR, 3, 32, 0, 0, Some(1), Some(2), Some(3))
        .expect("character record");
    let record = descriptor.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_C_CHAR))
    );
    assert_eq!(
        descriptor.desc_rec_numeric(&record, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(0)
    );
}

#[test]
fn set_desc_rec_checks_ipd_records_and_does_not_store_data_ptr() {
    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
    // SQL_INTEGER with a 2-byte length is inconsistent.
    assert_eq!(
        ipd.set_desc_rec(1, SQL_INTEGER, 0, 2, 0, 0, Some(1), Some(2), Some(3)),
        Err(DescriptorSetError::InconsistentData)
    );
    // A consistent write is accepted; the IPD's DATA_PTR is not stored.
    assert_eq!(
        ipd.set_desc_rec(1, SQL_INTEGER, 0, 4, 0, 0, Some(1), Some(2), Some(3)),
        Ok(())
    );
    let record = ipd.record(1).expect("record 1");
    assert!(record.overrides.data_ptr.is_none());
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Ipd), SQL_DESC_OCTET_LENGTH),
        Some(4)
    );
}

#[test]
fn set_desc_rec_ipd_verbose_datetime_fixed_length_uses_the_concise_type() {
    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
    // SQL_DATETIME + SQL_CODE_TIMESTAMP derives SQL_TYPE_TIMESTAMP (16
    // bytes), not the same-numbered concise SQL_DATE (6 bytes).
    assert_eq!(
        ipd.set_desc_rec(
            1,
            SQL_DATETIME,
            SQL_CODE_TIMESTAMP,
            16,
            0,
            0,
            Some(1),
            Some(2),
            Some(3)
        ),
        Ok(())
    );
    // SQL_DATETIME + SQL_CODE_DATE derives SQL_TYPE_DATE (6 bytes).
    assert_eq!(
        ipd.set_desc_rec(
            1,
            SQL_DATETIME,
            SQL_CODE_DATE,
            6,
            0,
            0,
            Some(1),
            Some(2),
            Some(3)
        ),
        Ok(())
    );
    // The timestamp concise type requires the 16-byte length.
    assert_eq!(
        ipd.set_desc_rec(
            1,
            SQL_DATETIME,
            SQL_CODE_TIMESTAMP,
            6,
            0,
            0,
            Some(1),
            Some(2),
            Some(3)
        ),
        Err(DescriptorSetError::InconsistentData)
    );
    // Interval concise types have no fixed size in the host table, so any
    // non-negative length passes.
    assert_eq!(
        ipd.set_desc_rec(
            1,
            SQL_INTERVAL_TYPE_CODE,
            1,
            4,
            0,
            0,
            Some(1),
            Some(2),
            Some(3)
        ),
        Ok(())
    );
}

#[test]
fn set_desc_rec_clears_datetime_interval_code_on_a_non_datetime_rewrite() {
    let descriptor = explicit_desc(3);
    descriptor
        .set_desc_rec(
            1,
            SQL_DATETIME,
            SQL_CODE_TIMESTAMP,
            16,
            0,
            0,
            Some(1),
            Some(2),
            Some(3),
        )
        .expect("datetime record");
    descriptor
        .set_desc_rec(1, SQL_C_CHAR, 0, 32, 0, 0, Some(1), Some(2), Some(3))
        .expect("character rewrite");
    let record = descriptor.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(0)
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_C_CHAR))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_C_CHAR))
    );
    assert_eq!(
        descriptor.desc_rec_numeric(&record, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(0)
    );

    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
    ipd.set_desc_rec(
        1,
        SQL_INTERVAL_TYPE_CODE,
        1,
        4,
        0,
        0,
        Some(1),
        Some(2),
        Some(3),
    )
    .expect("ipd interval record");
    ipd.set_desc_rec(1, SQL_INTEGER, 0, 4, 0, 0, Some(1), Some(2), Some(3))
        .expect("ipd integer rewrite");
    let record = ipd.record(1).expect("ipd record 1");
    assert_eq!(
        ipd.desc_rec_numeric(&record, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(0)
    );

    // A direct field write after the rewrite still wins.
    descriptor
        .set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIME)),
        )
        .expect("datetime interval code");
    let record = descriptor.record(1).expect("record 1");
    assert_eq!(
        descriptor.desc_rec_numeric(&record, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_TIME))
    );
}

#[test]
fn set_desc_rec_record_zero_on_an_implicit_apd_is_rejected_for_every_pointer_set() {
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(1));
    for (data, string_length, indicator) in [(Some(1), Some(2), Some(3)), (None, None, None)] {
        assert_eq!(
            apd.set_desc_rec(0, 1, 0, 32, 0, 0, data, string_length, indicator),
            Err(DescriptorSetError::InvalidIndex)
        );
    }
    assert_eq!(apd.record_count(), 0);
}

#[test]
fn set_desc_rec_rejects_negative_implicit_and_ird_records() {
    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
    assert_eq!(
        ipd.set_desc_rec(0, 1, 0, 32, 0, 0, Some(1), Some(2), Some(3)),
        Err(DescriptorSetError::InvalidIndex)
    );

    let descriptor = explicit_desc(1);
    assert_eq!(
        descriptor.set_desc_rec(-1, 1, 0, 32, 0, 0, Some(1), Some(2), Some(3)),
        Err(DescriptorSetError::InvalidIndex)
    );

    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    assert_eq!(
        ird.set_desc_rec(1, 1, 0, 32, 0, 0, Some(1), Some(2), Some(3)),
        Err(DescriptorSetError::ImplementationRow)
    );
}

#[test]
fn set_field_type_rejects_concise_datetime_and_interval_types() {
    // The SQLSetDescField reference: trying to set SQL_DESC_TYPE to one of
    // the concise datetime or interval types returns HY021. The verbose
    // SQL_DATETIME (9) and SQL_INTERVAL (10) stay accepted in the
    // SQL_DESC_TYPE argument position, and non-datetime concise types stay
    // accepted.
    let mut concise = vec![
        SQL_TIMESTAMP,
        SQL_TYPE_DATE,
        SQL_TYPE_TIME,
        SQL_TYPE_TIMESTAMP,
    ];
    concise.extend(101..=113);

    // The ordinary record path is shared by every writable descriptor kind.
    for descriptor in [
        explicit_desc(1),
        Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1)),
        Descriptor::implicit(DescriptorKind::Apd, StmtId::from(1)),
        Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1)),
    ] {
        for type_code in &concise {
            assert_eq!(
                descriptor.set_field(
                    1,
                    SQL_DESC_TYPE,
                    DescriptorFieldValue::Integer(SQLLEN::from(*type_code)),
                ),
                Err(DescriptorSetError::InconsistentData),
                "record SQL_DESC_TYPE {type_code}"
            );
        }
    }

    // The bookmark record 0 path exists on an ARD and an explicit
    // application descriptor.
    for descriptor in [
        explicit_desc(2),
        Descriptor::implicit(DescriptorKind::Ard, StmtId::from(2)),
    ] {
        for type_code in &concise {
            assert_eq!(
                descriptor.set_field(
                    0,
                    SQL_DESC_TYPE,
                    DescriptorFieldValue::Integer(SQLLEN::from(*type_code)),
                ),
                Err(DescriptorSetError::InconsistentData),
                "bookmark SQL_DESC_TYPE {type_code}"
            );
        }
    }

    // Verbose SQL_DATETIME (9) and SQL_INTERVAL (10) remain accepted in
    // the SQL_DESC_TYPE argument position; 10 is verbose SQL_INTERVAL
    // here, not concise SQL_TIME.
    for descriptor in [
        explicit_desc(3),
        Descriptor::implicit(DescriptorKind::Ard, StmtId::from(3)),
    ] {
        for rec in [0, 1] {
            for type_code in [SQL_DATETIME, SQL_INTERVAL_TYPE_CODE] {
                assert_eq!(
                    descriptor.set_field(
                        rec,
                        SQL_DESC_TYPE,
                        DescriptorFieldValue::Integer(SQLLEN::from(type_code)),
                    ),
                    Ok(()),
                    "verbose SQL_DESC_TYPE {type_code} at record {rec}"
                );
            }
        }
    }

    // Non-datetime concise types remain accepted on both paths.
    for type_code in [SQL_C_SLONG, SQL_INTEGER, SQL_C_CHAR, SQL_C_BINARY] {
        let descriptor = explicit_desc(4);
        for rec in [0, 1] {
            assert_eq!(
                descriptor.set_field(
                    rec,
                    SQL_DESC_TYPE,
                    DescriptorFieldValue::Integer(SQLLEN::from(type_code)),
                ),
                Ok(()),
                "non-datetime SQL_DESC_TYPE {type_code} at record {rec}"
            );
        }
    }

    // Error precedence: the IRD rule (HY016) and the record-index rule
    // (07009) outrank the value rule.
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(4));
    for rec in [0, 1] {
        assert_eq!(
            ird.set_field(
                rec,
                SQL_DESC_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_TYPE_DATE)),
            ),
            Err(DescriptorSetError::ImplementationRow)
        );
    }
    for descriptor in [
        Descriptor::implicit(DescriptorKind::Apd, StmtId::from(4)),
        Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(4)),
    ] {
        assert_eq!(
            descriptor.set_field(
                0,
                SQL_DESC_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_TYPE_DATE)),
            ),
            Err(DescriptorSetError::InvalidIndex)
        );
    }
    let explicit = explicit_desc(5);
    assert_eq!(
        explicit.set_field(
            -1,
            SQL_DESC_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_TYPE_DATE)),
        ),
        Err(DescriptorSetError::InvalidIndex)
    );
}

#[cfg(test)]
#[test]
#[allow(clippy::too_many_lines)]
fn set_field_type_change_clears_data_ptr() {
    // The reference's "Sequence of Setting Descriptor Fields" step 3: a
    // successful write of a type or type-attribute record field after
    // SQL_DESC_DATA_PTR clears the effective data pointer and unbinds the
    // record.
    let triggers: [(SQLUSMALLINT, SQLLEN); 8] = [
        (SQL_DESC_TYPE, SQLLEN::from(SQL_C_SLONG)),
        (SQL_DESC_CONCISE_TYPE, SQLLEN::from(SQL_C_SLONG)),
        (
            SQL_DESC_DATETIME_INTERVAL_CODE,
            SQLLEN::from(SQL_CODE_TIMESTAMP),
        ),
        (SQL_DESC_OCTET_LENGTH, 4),
        (SQL_DESC_PRECISION, 10),
        (SQL_DESC_SCALE, 2),
        (SQL_DESC_LENGTH, 12),
        (SQL_DESC_NUM_PREC_RADIX, 10),
    ];

    // Every trigger field clears an explicit descriptor's data pointer.
    for (field, value) in triggers {
        let explicit = explicit_desc(1);
        explicit
            .set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000))
            .expect("data pointer");
        assert_eq!(
            explicit.set_field(1, field, DescriptorFieldValue::Integer(value)),
            Ok(()),
            "trigger field {field}"
        );
        assert_eq!(
            explicit
                .record(1)
                .expect("record 1")
                .pointer_attribute(None, SQL_DESC_DATA_PTR),
            Some(0),
            "trigger field {field} clears DATA_PTR"
        );
    }

    // An explicitly allocated descriptor's SQLBindCol binding is an
    // effective data pointer too: a trigger write clears it. With
    // indicator/octet-length pointers it becomes indicator-only; without
    // them it is fully unbound.
    let explicit_column = explicit_desc(5);
    explicit_column
        .bind_column(
            1,
            ColumnBinding {
                target_type: SQL_C_SLONG,
                target_value: 0x1000,
                buffer_length: 4,
                indicator: 0x2000,
                octet_length: 0x3000,
            },
        )
        .expect("bind column");
    assert_eq!(
        explicit_column.set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10)),
        Ok(())
    );
    assert_eq!(
        explicit_column.bound_columns(),
        vec![(
            1,
            ColumnBinding {
                target_type: SQL_C_SLONG,
                target_value: 0,
                buffer_length: 4,
                indicator: 0x2000,
                octet_length: 0x3000,
            }
        )]
    );
    let explicit_unbound = explicit_desc(6);
    explicit_unbound
        .bind_column(
            1,
            ColumnBinding {
                target_type: SQL_C_SLONG,
                target_value: 0x1000,
                buffer_length: 4,
                indicator: 0,
                octet_length: 0,
            },
        )
        .expect("bind column");
    assert_eq!(
        explicit_unbound.set_field(1, SQL_DESC_SCALE, DescriptorFieldValue::Integer(2)),
        Ok(())
    );
    assert!(explicit_unbound.bound_columns().is_empty());

    // An explicitly allocated descriptor's SQLBindParameter binding is
    // cleared by a trigger write, and a later rebind makes it usable again.
    let explicit_parameter = explicit_desc(7);
    let parameter = ParameterBinding {
        value_type: SQL_C_SLONG,
        parameter_type: SQL_INTEGER,
        parameter_kind: SQL_PARAM_INPUT,
        value: 0x1000,
        buffer_length: 4,
        indicator: 0x2000,
        column_size: 10,
        decimal_digits: 0,
        source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
        source_scale: 0,
    };
    explicit_parameter
        .bind_parameter(1, parameter)
        .expect("bind parameter");
    assert_eq!(
        explicit_parameter.set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(4)),
        Ok(())
    );
    assert!(explicit_parameter.bound_parameters().is_empty());
    explicit_parameter
        .bind_parameter(1, parameter)
        .expect("rebind parameter");
    assert_eq!(explicit_parameter.bound_parameters(), vec![(1, parameter)]);

    // An ARD binding with indicator/octet-length pointers becomes the
    // host's indicator-only binding; the other fields are unchanged.
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
    ard.bind_column(
        1,
        ColumnBinding {
            target_type: SQL_C_SLONG,
            target_value: 0x1000,
            buffer_length: 4,
            indicator: 0x2000,
            octet_length: 0x3000,
        },
    )
    .expect("bind column");
    assert_eq!(
        ard.set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_CHAR)),
        ),
        Ok(())
    );
    assert_eq!(
        ard.bound_columns(),
        vec![(
            1,
            ColumnBinding {
                target_type: SQL_C_CHAR,
                target_value: 0,
                buffer_length: 4,
                indicator: 0x2000,
                octet_length: 0x3000,
            }
        )]
    );
    let record = ard.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_pointer(Some(DescriptorKind::Ard), SQL_DESC_DATA_PTR),
        Some(0)
    );
    assert_eq!(
        record.descriptor_pointer(Some(DescriptorKind::Ard), SQL_DESC_INDICATOR_PTR),
        Some(0x2000)
    );
    assert_eq!(
        record.descriptor_pointer(Some(DescriptorKind::Ard), SQL_DESC_OCTET_LENGTH_PTR),
        Some(0x3000)
    );

    // An ARD binding with no indicator/octet-length pointers becomes fully
    // unbound.
    let unbound = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(2));
    unbound
        .bind_column(
            1,
            ColumnBinding {
                target_type: SQL_C_SLONG,
                target_value: 0x1000,
                buffer_length: 4,
                indicator: 0,
                octet_length: 0,
            },
        )
        .expect("bind column");
    assert_eq!(
        unbound.set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(4)),
        Ok(())
    );
    assert!(unbound.bound_columns().is_empty());
    assert_eq!(
        unbound
            .record(1)
            .expect("record 1")
            .descriptor_pointer(Some(DescriptorKind::Ard), SQL_DESC_DATA_PTR),
        Some(0)
    );

    // An explicit record with a data pointer and no indicator/octet-length
    // pointers is fully unbound too.
    let explicit = explicit_desc(2);
    explicit
        .set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000))
        .expect("data pointer");
    assert_eq!(
        explicit.set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(4)),
        Ok(())
    );
    assert!(explicit.bound_columns().is_empty());
    assert_eq!(
        explicit
            .record(1)
            .expect("record 1")
            .pointer_attribute(None, SQL_DESC_DATA_PTR),
        Some(0)
    );

    // An explicit record with an indicator pointer keeps it as an
    // indicator-only binding.
    let indicator_only = explicit_desc(3);
    indicator_only
        .set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000))
        .expect("data pointer");
    indicator_only
        .set_field(
            1,
            SQL_DESC_INDICATOR_PTR,
            DescriptorFieldValue::Pointer(0x2000),
        )
        .expect("indicator pointer");
    assert_eq!(
        indicator_only.set_field(1, SQL_DESC_SCALE, DescriptorFieldValue::Integer(2)),
        Ok(())
    );
    assert_eq!(
        indicator_only.bound_columns(),
        vec![(
            1,
            ColumnBinding {
                target_type: SQL_C_DEFAULT,
                target_value: 0,
                buffer_length: 0,
                indicator: 0x2000,
                octet_length: 0,
            }
        )]
    );

    // An APD binding's effective data pointer becomes null.
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(3));
    apd.bind_parameter(
        1,
        ParameterBinding {
            value_type: SQL_C_SLONG,
            parameter_type: SQL_INTEGER,
            parameter_kind: SQL_PARAM_INPUT,
            value: 0x1000,
            buffer_length: 4,
            indicator: 0x2000,
            column_size: 10,
            decimal_digits: 0,
            source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
            source_scale: 0,
        },
    )
    .expect("bind parameter");
    assert_eq!(
        apd.set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10)),
        Ok(())
    );
    assert_eq!(
        apd.record(1)
            .expect("record 1")
            .descriptor_pointer(Some(DescriptorKind::Apd), SQL_DESC_DATA_PTR),
        Some(0)
    );
    assert_eq!(
        apd.record(1)
            .expect("record 1")
            .pointer_attribute(Some(DescriptorKind::Apd), SQL_DESC_DATA_PTR),
        Some(0)
    );
    // The cleared parameter is not usable until rebound.
    assert!(apd.bound_parameters().is_empty());

    // A direct null SQL_DESC_DATA_PTR write is equivalent: it unbinds the
    // parameter too.
    let direct_null = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(5));
    direct_null
        .bind_parameter(
            1,
            ParameterBinding {
                value_type: SQL_C_SLONG,
                parameter_type: SQL_INTEGER,
                parameter_kind: SQL_PARAM_INPUT,
                value: 0x1000,
                buffer_length: 4,
                indicator: 0x2000,
                column_size: 10,
                decimal_digits: 0,
                source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
                source_scale: 0,
            },
        )
        .expect("bind parameter");
    assert_eq!(
        direct_null.set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0)),
        Ok(())
    );
    assert!(direct_null.bound_parameters().is_empty());

    // A NULL parameter bound with a null value pointer and a non-null
    // indicator is still sent: only a null effective data pointer unbinds.
    let null_parameter = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(6));
    let null_binding = ParameterBinding {
        value_type: SQL_C_SLONG,
        parameter_type: SQL_INTEGER,
        parameter_kind: SQL_PARAM_INPUT,
        value: 0,
        buffer_length: 4,
        indicator: 0x2000,
        column_size: 10,
        decimal_digits: 0,
        source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
        source_scale: 0,
    };
    null_parameter
        .bind_parameter(1, null_binding)
        .expect("bind null parameter");
    assert_eq!(null_parameter.bound_parameters(), vec![(1, null_binding)]);

    // An IPD never stores SQL_DESC_DATA_PTR, so the rule is a no-op there.
    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(4));
    assert_eq!(
        ipd.set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTEGER)),
        ),
        Ok(())
    );
    assert_eq!(
        ipd.set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(4)),
        Ok(())
    );
    assert_eq!(
        ipd.set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000)),
        Ok(())
    );
    assert_eq!(
        ipd.set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10)),
        Ok(())
    );
    assert_eq!(ipd.record(1).expect("record 1").overrides.data_ptr, None);
    assert_eq!(
        ipd.record(1)
            .expect("record 1")
            .pointer_attribute(Some(DescriptorKind::Ipd), SQL_DESC_DATA_PTR),
        None
    );

    // Non-trigger record fields and header fields do not clear the data
    // pointer.
    let non_trigger = explicit_desc(4);
    non_trigger
        .set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x4000))
        .expect("data pointer");
    for (field, value) in [
        (
            SQL_DESC_INDICATOR_PTR,
            DescriptorFieldValue::Pointer(0x2000),
        ),
        (
            SQL_DESC_OCTET_LENGTH_PTR,
            DescriptorFieldValue::Pointer(0x3000),
        ),
        (SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x4000)),
    ] {
        assert_eq!(non_trigger.set_field(1, field, value), Ok(()));
        assert_eq!(
            non_trigger
                .record(1)
                .expect("record 1")
                .pointer_attribute(None, SQL_DESC_DATA_PTR),
            Some(0x4000),
            "non-trigger field {field}"
        );
    }
    for (field, value) in [
        (SQL_DESC_COUNT, DescriptorFieldValue::Integer(1)),
        (SQL_DESC_ARRAY_SIZE, DescriptorFieldValue::Integer(2)),
        (SQL_DESC_BIND_TYPE, DescriptorFieldValue::Integer(0)),
        (
            SQL_DESC_ARRAY_STATUS_PTR,
            DescriptorFieldValue::Pointer(0x5000),
        ),
        (
            SQL_DESC_BIND_OFFSET_PTR,
            DescriptorFieldValue::Pointer(0x6000),
        ),
    ] {
        assert_eq!(non_trigger.set_field(1, field, value), Ok(()));
        assert_eq!(
            non_trigger
                .record(1)
                .expect("record 1")
                .pointer_attribute(None, SQL_DESC_DATA_PTR),
            Some(0x4000),
            "header field {field}"
        );
    }

    // The IPD-only non-trigger fields do not clear anything either.
    let ipd_non_trigger = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(5));
    assert_eq!(
        ipd_non_trigger.set_field(
            1,
            SQL_DESC_PARAMETER_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_PARAM_INPUT)),
        ),
        Ok(())
    );
    assert_eq!(
        ipd_non_trigger.set_field(1, SQL_DESC_UNNAMED, DescriptorFieldValue::Integer(1)),
        Ok(())
    );
    assert_eq!(
        ipd_non_trigger.set_field(
            1,
            SQL_DESC_NAME,
            DescriptorFieldValue::Text("param".to_owned()),
        ),
        Ok(())
    );
    assert_eq!(
        ipd_non_trigger
            .record(1)
            .expect("record 1")
            .overrides
            .data_ptr,
        None
    );

    // A trigger write when SQL_DESC_DATA_PTR is already null is a no-op
    // for SQL_DESC_DATA_PTR.
    let already_null = explicit_desc(5);
    assert_eq!(
        already_null.set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
        ),
        Ok(())
    );
    assert_eq!(
        already_null.record(1).expect("record 1").overrides.data_ptr,
        None
    );
    assert_eq!(
        already_null
            .record(1)
            .expect("record 1")
            .pointer_attribute(None, SQL_DESC_DATA_PTR),
        Some(0)
    );

    // Other fields are not affected by the clear.
    let other = explicit_desc(6);
    other
        .set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000))
        .expect("data pointer");
    other
        .set_field(
            1,
            SQL_DESC_INDICATOR_PTR,
            DescriptorFieldValue::Pointer(0x2000),
        )
        .expect("indicator pointer");
    other
        .set_field(
            1,
            SQL_DESC_OCTET_LENGTH_PTR,
            DescriptorFieldValue::Pointer(0x3000),
        )
        .expect("octet-length pointer");
    other
        .set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10))
        .expect("precision");
    assert_eq!(
        other.set_field(1, SQL_DESC_SCALE, DescriptorFieldValue::Integer(2)),
        Ok(())
    );
    let record = other.record(1).expect("record 1");
    assert_eq!(record.descriptor_pointer(None, SQL_DESC_DATA_PTR), Some(0));
    assert_eq!(
        record.descriptor_pointer(None, SQL_DESC_INDICATOR_PTR),
        Some(0x2000)
    );
    assert_eq!(
        record.descriptor_pointer(None, SQL_DESC_OCTET_LENGTH_PTR),
        Some(0x3000)
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_PRECISION),
        Some(10)
    );
    assert_eq!(record.descriptor_numeric(None, SQL_DESC_SCALE), Some(2));

    // A failed trigger write leaves the record undefined; no clear is
    // asserted after the failure.
    let failed = explicit_desc(7);
    failed
        .set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000))
        .expect("data pointer");
    assert_eq!(
        failed.set_field(
            1,
            SQL_DESC_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_TYPE_DATE)),
        ),
        Err(DescriptorSetError::InconsistentData)
    );

    // Error precedence: the IRD rule and the record-index rule outrank the
    // trigger rule.
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(6));
    assert_eq!(
        ird.set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
        ),
        Err(DescriptorSetError::ImplementationRow)
    );
    for descriptor in [
        Descriptor::implicit(DescriptorKind::Apd, StmtId::from(7)),
        Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(7)),
    ] {
        assert_eq!(
            descriptor.set_field(
                0,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
            ),
            Err(DescriptorSetError::InvalidIndex)
        );
    }
    assert_eq!(
        failed.set_field(
            -1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
        ),
        Err(DescriptorSetError::InvalidIndex)
    );
}

#[cfg(test)]
#[test]
#[allow(clippy::too_many_lines)]
fn set_field_type_change_clears_bookmark_data_ptr() {
    // Record 0 of an ARD or an explicitly allocated descriptor is the
    // bookmark record. Its writable numeric fields are all triggers: a
    // successful write clears SQL_DESC_DATA_PTR and unbinds the record,
    // leaving the indicator and octet-length pointers and SQL_DESC_COUNT
    // unchanged.
    let triggers: [(SQLUSMALLINT, SQLLEN); 5] = [
        (SQL_DESC_TYPE, SQLLEN::from(SQL_C_SLONG)),
        (SQL_DESC_CONCISE_TYPE, SQLLEN::from(SQL_C_SLONG)),
        (SQL_DESC_OCTET_LENGTH, 4),
        (SQL_DESC_PRECISION, 10),
        (SQL_DESC_SCALE, 2),
    ];

    for (field, value) in triggers {
        for descriptor in [
            Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1)),
            explicit_desc(1),
        ] {
            assert_eq!(
                descriptor.set_field(0, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000),),
                Ok(())
            );
            assert_eq!(
                descriptor.set_field(
                    0,
                    SQL_DESC_INDICATOR_PTR,
                    DescriptorFieldValue::Pointer(0x2000),
                ),
                Ok(())
            );
            assert_eq!(
                descriptor.set_field(
                    0,
                    SQL_DESC_OCTET_LENGTH_PTR,
                    DescriptorFieldValue::Pointer(0x3000),
                ),
                Ok(())
            );
            assert_eq!(
                descriptor.set_field(0, field, DescriptorFieldValue::Integer(value)),
                Ok(()),
                "bookmark trigger field {field}"
            );
            assert_eq!(
                descriptor.bookmark_pointer(SQL_DESC_DATA_PTR),
                Some(0),
                "bookmark trigger field {field} clears DATA_PTR"
            );
            assert_eq!(
                descriptor.bookmark_pointer(SQL_DESC_INDICATOR_PTR),
                Some(0x2000)
            );
            assert_eq!(
                descriptor.bookmark_pointer(SQL_DESC_OCTET_LENGTH_PTR),
                Some(0x3000)
            );
            assert_eq!(descriptor.bookmark_binding(BookmarkMode::Variable), None);
            assert_eq!(descriptor.record_count(), 0);
        }
    }

    // Non-trigger pointer fields and header fields do not clear the
    // bookmark data pointer.
    let non_trigger = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(2));
    assert_eq!(
        non_trigger.set_field(0, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x4000)),
        Ok(())
    );
    for (field, value) in [
        (
            SQL_DESC_INDICATOR_PTR,
            DescriptorFieldValue::Pointer(0x2000),
        ),
        (
            SQL_DESC_OCTET_LENGTH_PTR,
            DescriptorFieldValue::Pointer(0x3000),
        ),
        (SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x4000)),
    ] {
        assert_eq!(non_trigger.set_field(0, field, value), Ok(()));
        assert_eq!(
            non_trigger.bookmark_pointer(SQL_DESC_DATA_PTR),
            Some(0x4000),
            "bookmark non-trigger field {field}"
        );
    }
    for (field, value) in [
        (SQL_DESC_COUNT, DescriptorFieldValue::Integer(2)),
        (SQL_DESC_ARRAY_SIZE, DescriptorFieldValue::Integer(2)),
        (SQL_DESC_BIND_TYPE, DescriptorFieldValue::Integer(0)),
        (
            SQL_DESC_ARRAY_STATUS_PTR,
            DescriptorFieldValue::Pointer(0x5000),
        ),
        (
            SQL_DESC_BIND_OFFSET_PTR,
            DescriptorFieldValue::Pointer(0x6000),
        ),
    ] {
        assert_eq!(non_trigger.set_field(0, field, value), Ok(()));
        assert_eq!(
            non_trigger.bookmark_pointer(SQL_DESC_DATA_PTR),
            Some(0x4000),
            "bookmark header field {field}"
        );
    }

    // A trigger write when the bookmark data pointer is already null is a
    // no-op for SQL_DESC_DATA_PTR.
    let already_null = explicit_desc(2);
    assert_eq!(
        already_null.set_field(
            0,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
        ),
        Ok(())
    );
    assert_eq!(already_null.bookmark_pointer(SQL_DESC_DATA_PTR), Some(0));
    assert_eq!(already_null.bookmark_binding(BookmarkMode::Variable), None);

    // A failed trigger write leaves the record undefined; no clear is
    // asserted after the failure.
    let failed = explicit_desc(3);
    assert_eq!(
        failed.set_field(0, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000)),
        Ok(())
    );
    assert_eq!(
        failed.set_field(
            0,
            SQL_DESC_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_TYPE_DATE)),
        ),
        Err(DescriptorSetError::InconsistentData)
    );

    // Error precedence: APD/IPD record 0 and a negative record are 07009;
    // the IRD is HY016.
    for descriptor in [
        Descriptor::implicit(DescriptorKind::Apd, StmtId::from(3)),
        Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(3)),
    ] {
        assert_eq!(
            descriptor.set_field(
                0,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
            ),
            Err(DescriptorSetError::InvalidIndex)
        );
    }
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(4));
    assert_eq!(
        ird.set_field(
            0,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
        ),
        Err(DescriptorSetError::ImplementationRow)
    );
    assert_eq!(
        failed.set_field(
            -1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
        ),
        Err(DescriptorSetError::InvalidIndex)
    );
}

#[cfg(test)]
#[test]
#[allow(clippy::too_many_lines)]
fn datetime_interval_code_write_rederives_concise_type_for_datetime_and_interval_records() {
    // An explicit concise datetime record: a subcode write re-derives the
    // concise type from the subcode and keeps SQL_DESC_TYPE in the
    // SQL_DATETIME family.
    let explicit = explicit_desc(1);
    explicit
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_TYPE_DATE)),
        )
        .expect("concise date");
    explicit
        .set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIME)),
        )
        .expect("subcode");
    let record = explicit.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_TYPE_TIME))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_DATETIME))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_TIME))
    );
    assert_eq!(
        explicit.desc_rec_numeric(&record, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_DATETIME))
    );

    // An explicit concise interval record: the subcode write re-derives
    // the interval concise type and SQL_DESC_TYPE reads SQL_INTERVAL.
    let interval = explicit_desc(2);
    interval
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTERVAL_YEAR)),
        )
        .expect("concise interval year");
    interval
        .set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(2), // SQL_CODE_MONTH
        )
        .expect("subcode");
    let record = interval.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_MONTH))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(2)
    );

    // An ODBC 2.x concise datetime record (SQL_DATE 9) is in the datetime
    // family and re-derives to the ODBC 3.x concise type.
    let legacy = explicit_desc(3);
    legacy
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_DATE)),
        )
        .expect("concise 2.x date");
    legacy
        .set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIME)),
        )
        .expect("subcode");
    let record = legacy.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_TYPE_TIME))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_DATETIME))
    );

    // A binding-derived datetime effective type re-derives on a subcode
    // write: the ARD binding's C target type.
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
    ard.bind_column(
        1,
        ColumnBinding {
            target_type: SQL_C_TYPE_DATE,
            target_value: 0x1000,
            buffer_length: 0,
            indicator: 0x2000,
            octet_length: 0x2000,
        },
    )
    .expect("bind column");
    ard.set_field(
        1,
        SQL_DESC_DATETIME_INTERVAL_CODE,
        DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIME)),
    )
    .expect("subcode");
    let record = ard.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_TYPE_TIME))
    );
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_DATETIME))
    );
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_TIME))
    );

    // The IPD binding's SQL parameter type.
    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
    ipd.bind_parameter(
        1,
        ParameterBinding {
            value_type: SQL_C_TYPE_DATE,
            parameter_type: SQL_TYPE_DATE,
            parameter_kind: SQL_PARAM_INPUT,
            value: 0x1000,
            buffer_length: 0,
            indicator: 0x2000,
            column_size: 10,
            decimal_digits: 0,
            source_precision: 0,
            source_scale: 0,
        },
    )
    .expect("bind parameter");
    ipd.set_field(
        1,
        SQL_DESC_DATETIME_INTERVAL_CODE,
        DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIME)),
    )
    .expect("subcode");
    let record = ipd.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Ipd), SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_TYPE_TIME))
    );
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Ipd), SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_DATETIME))
    );
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Ipd), SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_TIME))
    );

    // An APD binding-derived datetime record: the binding's C value type
    // selects the datetime family and the subcode write re-derives the
    // concise type.
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(1));
    apd.bind_parameter(
        1,
        ParameterBinding {
            value_type: SQL_C_TYPE_DATE,
            parameter_type: SQL_TYPE_DATE,
            parameter_kind: SQL_PARAM_INPUT,
            value: 0x1000,
            buffer_length: 0,
            indicator: 0x2000,
            column_size: 10,
            decimal_digits: 0,
            source_precision: 0,
            source_scale: 0,
        },
    )
    .expect("bind parameter");
    apd.set_field(
        1,
        SQL_DESC_DATETIME_INTERVAL_CODE,
        DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIME)),
    )
    .expect("subcode");
    let record = apd.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Apd), SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_TYPE_TIME))
    );
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Apd), SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_DATETIME))
    );
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Apd), SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_TIME))
    );

    // A binding-derived interval record: the ARD binding's interval C
    // target type selects the interval family and the subcode write
    // re-derives the concise interval type.
    let interval_ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(2));
    interval_ard
        .bind_column(
            1,
            ColumnBinding {
                target_type: SQL_INTERVAL_YEAR,
                target_value: 0x1000,
                buffer_length: 0,
                indicator: 0x2000,
                octet_length: 0x2000,
            },
        )
        .expect("bind column");
    interval_ard
        .set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(2), // SQL_CODE_MONTH
        )
        .expect("subcode");
    let record = interval_ard.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_MONTH))
    );
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
    );
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(2)
    );

    // A non-datetime record keeps its concise type and stores the code
    // override.
    let character = explicit_desc(4);
    character
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_CHAR)),
        )
        .expect("concise char");
    character
        .set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIME)),
        )
        .expect("subcode");
    let record = character.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_C_CHAR))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_C_CHAR))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_TIME))
    );

    // An unset effective type keeps the override-only behavior: the code
    // is stored and no concise type is derived.
    let unset = explicit_desc(5);
    unset
        .set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIME)),
        )
        .expect("subcode");
    let record = unset.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(0)
    );
    assert_eq!(record.descriptor_numeric(None, SQL_DESC_TYPE), Some(0));
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_TIME))
    );

    // The existing verbose SQL_DESC_TYPE path is unchanged: a verbose
    // datetime type derives its concise type from the subcode, and a later
    // subcode write updates it.
    let verbose = explicit_desc(6);
    verbose
        .set_field(
            1,
            SQL_DESC_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_DATETIME)),
        )
        .expect("verbose datetime");
    verbose
        .set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIMESTAMP)),
        )
        .expect("subcode");
    let record = verbose.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_TYPE_TIMESTAMP))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_DATETIME))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_TIMESTAMP))
    );

    // The verbose interval path is unchanged too.
    let verbose_interval = explicit_desc(7);
    verbose_interval
        .set_field(
            1,
            SQL_DESC_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTERVAL_TYPE_CODE)),
        )
        .expect("verbose interval");
    verbose_interval
        .set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(1),
        )
        .expect("subcode");
    let record = verbose_interval.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_YEAR))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(1)
    );
}
