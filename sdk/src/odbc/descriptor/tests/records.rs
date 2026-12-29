use super::*;

#[test]
fn header_and_record_writes_round_trip() {
    let descriptor = explicit_desc(1);
    descriptor
        .set_field(0, SQL_DESC_COUNT, DescriptorFieldValue::Integer(3))
        .expect("count");
    descriptor
        .set_field(0, SQL_DESC_ARRAY_SIZE, DescriptorFieldValue::Integer(4))
        .expect("array size");
    descriptor
        .set_field(
            0,
            SQL_DESC_ARRAY_STATUS_PTR,
            DescriptorFieldValue::Pointer(0x1000),
        )
        .expect("array status pointer");
    assert_eq!(descriptor.header_numeric(SQL_DESC_COUNT), Some(3));
    assert_eq!(descriptor.header_numeric(SQL_DESC_ARRAY_SIZE), Some(4));
    assert_eq!(
        descriptor.header_pointer(SQL_DESC_ARRAY_STATUS_PTR),
        Some(0x1000)
    );

    descriptor
        .set_field(3, SQL_DESC_CONCISE_TYPE, DescriptorFieldValue::Integer(1))
        .expect("concise type");
    assert_eq!(descriptor.record_count(), 3);
    let record = descriptor.record(3).expect("record 3");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(1)
    );
    assert_eq!(record.descriptor_numeric(None, SQL_DESC_TYPE), Some(1));
}

#[test]
fn writable_record_numeric_fields_round_trip_on_every_application_descriptor() {
    let descriptors = [
        (
            Some(DescriptorKind::Ard),
            Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1)),
        ),
        (
            Some(DescriptorKind::Apd),
            Descriptor::implicit(DescriptorKind::Apd, StmtId::from(1)),
        ),
        (
            Some(DescriptorKind::Ipd),
            Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1)),
        ),
        (None, explicit_desc(1)),
    ];
    let fields = [
        (SQL_DESC_PRECISION, 10),
        (SQL_DESC_SCALE, 2),
        (SQL_DESC_NUM_PREC_RADIX, 10),
        (SQL_DESC_LENGTH, 12),
        (SQL_DESC_DATETIME_INTERVAL_CODE, 3),
        (SQL_DESC_DATETIME_INTERVAL_PRECISION, 3),
    ];
    for (kind, descriptor) in &descriptors {
        for (field, value) in fields {
            descriptor
                .set_field(1, field, DescriptorFieldValue::Integer(value))
                .unwrap_or_else(|error| panic!("kind {kind:?} field {field}: {error:?}"));
            let record = descriptor.record(1).expect("record 1");
            assert_eq!(
                record.descriptor_numeric(*kind, field),
                Some(value),
                "kind {kind:?} field {field}"
            );
        }
    }
}

#[test]
fn ipd_parameter_type_and_unnamed_round_trip() {
    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
    for (field, value) in [(SQL_DESC_PARAMETER_TYPE, 2), (SQL_DESC_UNNAMED, 1)] {
        ipd.set_field(1, field, DescriptorFieldValue::Integer(value))
            .expect("ipd field");
        let record = ipd.record(1).expect("record 1");
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Ipd), field),
            Some(value),
            "field {field}"
        );
    }
}

#[test]
fn parameter_type_and_unnamed_are_rejected_on_non_ipd_descriptors() {
    let descriptors = [
        Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1)),
        Descriptor::implicit(DescriptorKind::Apd, StmtId::from(1)),
        explicit_desc(1),
    ];
    for descriptor in &descriptors {
        for field in [SQL_DESC_PARAMETER_TYPE, SQL_DESC_UNNAMED] {
            assert_eq!(
                descriptor.set_field(1, field, DescriptorFieldValue::Integer(1)),
                Err(DescriptorSetError::InvalidIdentifier),
                "kind {:?} field {field}",
                descriptor.kind()
            );
        }
    }
}

#[test]
fn ipd_unnamed_named_is_invalid_attribute() {
    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
    assert_eq!(
        ipd.set_field(1, SQL_DESC_UNNAMED, DescriptorFieldValue::Integer(0)),
        Err(DescriptorSetError::InvalidAttribute)
    );
    assert_eq!(DescriptorSetError::InvalidAttribute.sql_state(), "HY092");
    assert_eq!(
        ipd.set_field(1, SQL_DESC_UNNAMED, DescriptorFieldValue::Integer(1)),
        Ok(())
    );
}

#[test]
fn implementation_row_rejects_every_writable_record_field() {
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    for field in [
        SQL_DESC_PRECISION,
        SQL_DESC_SCALE,
        SQL_DESC_NUM_PREC_RADIX,
        SQL_DESC_LENGTH,
        SQL_DESC_DATETIME_INTERVAL_CODE,
        SQL_DESC_DATETIME_INTERVAL_PRECISION,
        SQL_DESC_PARAMETER_TYPE,
        SQL_DESC_UNNAMED,
    ] {
        assert_eq!(
            ird.set_field(1, field, DescriptorFieldValue::Integer(1)),
            Err(DescriptorSetError::ImplementationRow),
            "field {field}"
        );
    }
}

#[test]
fn writable_record_fields_use_the_shared_integer_set_path() {
    for field in [
        SQL_DESC_PRECISION,
        SQL_DESC_SCALE,
        SQL_DESC_NUM_PREC_RADIX,
        SQL_DESC_LENGTH,
        SQL_DESC_DATETIME_INTERVAL_CODE,
        SQL_DESC_PARAMETER_TYPE,
        SQL_DESC_UNNAMED,
    ] {
        assert_eq!(
            set_field_value_kind(field),
            Some(DescriptorFieldValueKind::Integer),
            "field {field}"
        );
    }
}

#[test]
fn datetime_interval_code_override_wins_over_the_derived_code() {
    let descriptor = explicit_desc(1);
    descriptor
        .set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(3),
        )
        .expect("datetime interval code");
    let record = descriptor.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(3)
    );
    assert_eq!(
        descriptor.desc_rec_numeric(&record, SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(3)
    );
}

#[test]
fn record_zero_is_an_invalid_index_for_a_record_field() {
    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
    assert_eq!(
        ipd.set_field(0, SQL_DESC_CONCISE_TYPE, DescriptorFieldValue::Integer(1)),
        Err(DescriptorSetError::InvalidIndex)
    );
}

#[test]
fn read_only_and_implementation_row_fields_are_rejected() {
    let descriptor = explicit_desc(1);
    assert_eq!(
        descriptor.set_field(0, SQL_DESC_ALLOC_TYPE, DescriptorFieldValue::Integer(1)),
        Err(DescriptorSetError::ReadOnly)
    );

    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    assert_eq!(
        ird.set_field(1, SQL_DESC_CONCISE_TYPE, DescriptorFieldValue::Integer(1)),
        Err(DescriptorSetError::ImplementationRow)
    );
    // The two pointer headers are the IRD exceptions.
    assert_eq!(
        ird.set_field(
            0,
            SQL_DESC_ARRAY_STATUS_PTR,
            DescriptorFieldValue::Pointer(0x3000)
        ),
        Ok(())
    );
}

#[test]
fn ipd_name_is_writable_and_reads_back() {
    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
    ipd.set_field(
        1,
        SQL_DESC_NAME,
        DescriptorFieldValue::Text("param".to_owned()),
    )
    .expect("name");
    let record = ipd.record(1).expect("record 1");
    assert_eq!(
        record.character_attribute(SQL_DESC_NAME).as_deref(),
        Some("param")
    );
    // A terminator counted by `BufferLength` is not part of the name.
    ipd.set_field(
        1,
        SQL_DESC_NAME,
        DescriptorFieldValue::Text("param\0".to_owned()),
    )
    .expect("name with terminator");
    let record = ipd.record(1).expect("record 1");
    assert_eq!(
        record.character_attribute(SQL_DESC_NAME).as_deref(),
        Some("param")
    );
}

#[test]
fn name_field_validity_outranks_the_identifier_length() {
    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
    assert_eq!(MAX_IDENTIFIER_LEN, 128);
    assert_eq!(ipd.check_name_field(1, 128), Ok(()));
    assert_eq!(
        ipd.check_name_field(1, 129),
        Err(DescriptorSetError::StringRightTruncated)
    );
    // `SQL_NTS` is exempt: the length is not known before the scan.
    assert_eq!(ipd.check_name_field(1, SQLINTEGER::from(SQL_NTS)), Ok(()));
    // The record check precedes the length rule.
    assert_eq!(
        ipd.check_name_field(0, 129),
        Err(DescriptorSetError::InvalidIndex)
    );
    assert_eq!(
        ipd.check_name_field(-1, 128),
        Err(DescriptorSetError::InvalidIndex)
    );
    // An over-long write elsewhere keeps the field-validity outcome.
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(1));
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    let explicit = explicit_desc(1);
    for descriptor in [&ard, &apd] {
        assert_eq!(
            descriptor.check_name_field(1, 129),
            Err(DescriptorSetError::InvalidIdentifier)
        );
    }
    assert_eq!(
        ird.check_name_field(1, 129),
        Err(DescriptorSetError::ImplementationRow)
    );
    assert_eq!(
        explicit.check_name_field(1, 129),
        Err(DescriptorSetError::InvalidIdentifier)
    );
}

#[test]
fn data_ptr_check_accepts_default_and_consistent_records() {
    let explicit = explicit_desc(1);
    // A fresh application record is `SQL_C_DEFAULT` with no length.
    assert_eq!(explicit.check_data_ptr_record(1), Ok(()));

    explicit
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
        )
        .expect("type");
    explicit
        .set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(4))
        .expect("length");
    assert_eq!(explicit.check_data_ptr_record(1), Ok(()));

    // A character target accepts any non-negative length.
    let character = explicit_desc(2);
    character
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_CHAR)),
        )
        .expect("type");
    character
        .set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(32))
        .expect("length");
    assert_eq!(character.check_data_ptr_record(1), Ok(()));

    // An implicit ARD binding declares its buffer length.
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(3));
    ard.bind_column(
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
    assert_eq!(ard.check_data_ptr_record(1), Ok(()));

    // A consistent IPD record passes; the forced check stores nothing.
    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(4));
    ipd.set_field(
        1,
        SQL_DESC_CONCISE_TYPE,
        DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTEGER)),
    )
    .expect("type");
    ipd.set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(4))
        .expect("length");
    assert_eq!(
        ipd.set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000)),
        Ok(())
    );
    let record = ipd.record(1).expect("record 1");
    assert!(record.overrides.data_ptr.is_none());
}

#[test]
fn data_ptr_check_uses_the_fixed_type_size_of_an_ard_binding() {
    // `BufferLength` is ignored for a fixed-size target, so a legal
    // `SQLBindCol(SQL_C_SLONG, ..., 0)` must not declare a zero length.
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(2));
    ard.bind_column(
        1,
        ColumnBinding {
            target_type: SQL_C_SLONG,
            target_value: 0x1000,
            buffer_length: 0,
            indicator: 0,
            octet_length: 0,
        },
    )
    .expect("bind column");
    assert_eq!(ard.check_data_ptr_record(1), Ok(()));
    assert_eq!(
        ard.set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x2000)),
        Ok(())
    );
    // A null DATA_PTR unbind on the same record runs the same check first.
    assert_eq!(
        ard.set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0)),
        Ok(())
    );
}

#[test]
fn data_ptr_check_rejects_inconsistent_type_and_length() {
    let explicit = explicit_desc(1);
    // A fixed-size type requires its byte size.
    explicit
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
        )
        .expect("type");
    explicit
        .set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(2))
        .expect("length");
    assert_eq!(
        explicit.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );

    // A negative declared length is inconsistent.
    explicit
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_CHAR)),
        )
        .expect("type");
    explicit
        .set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(-1))
        .expect("length");
    assert_eq!(
        explicit.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );

    // An unknown C type is inconsistent on an application descriptor.
    explicit
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(9999),
        )
        .expect("type");
    assert_eq!(
        explicit.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );

    // An IPD record with no declared SQL type is inconsistent, and its
    // length must match a fixed-size SQL type.
    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(2));
    assert_eq!(
        ipd.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );
    ipd.set_field(
        1,
        SQL_DESC_CONCISE_TYPE,
        DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTEGER)),
    )
    .expect("type");
    ipd.set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(2))
        .expect("length");
    assert_eq!(
        ipd.check_data_ptr_record(1),
        Err(DescriptorSetError::InconsistentData)
    );
    ipd.set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(4))
        .expect("length");
    assert_eq!(ipd.check_data_ptr_record(1), Ok(()));

    // An IRD never runs the check, and record/index errors precede it.
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(3));
    assert_eq!(
        ird.check_data_ptr_record(1),
        Err(DescriptorSetError::ImplementationRow)
    );
    // Record 0 is the application descriptor's unbound bookmark record,
    // whose defaults are consistent; the IPD rejects it.
    assert_eq!(explicit.check_data_ptr_record(0), Ok(()));
    assert_eq!(
        ipd.check_data_ptr_record(0),
        Err(DescriptorSetError::InvalidIndex)
    );
    assert_eq!(
        explicit.check_data_ptr_record(-1),
        Err(DescriptorSetError::InvalidIndex)
    );
}

#[test]
fn data_ptr_write_runs_the_check_on_the_shared_set_path() {
    let explicit = explicit_desc(1);
    explicit
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
        )
        .expect("type");
    explicit
        .set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(2))
        .expect("length");
    assert_eq!(
        explicit.set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000)),
        Err(DescriptorSetError::InconsistentData)
    );

    // A null pointer write is still a write; a fresh record passes and
    // stores the null pointer.
    let null_explicit = explicit_desc(2);
    assert_eq!(
        null_explicit.set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0)),
        Ok(())
    );
    assert_eq!(
        null_explicit
            .record(1)
            .expect("record 1")
            .overrides
            .data_ptr,
        Some(0)
    );
}

#[test]
fn bookmark_record_shape_follows_the_use_bookmarks_mode() {
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    for (mode, type_code, octet_length, precision, display_size) in [
        (BookmarkMode::Variable, SQL_BINARY, 8, 0, 16),
        (BookmarkMode::Fixed, SQL_INTEGER, 4, 10, 11),
    ] {
        assert_eq!(
            ird.bookmark_numeric(mode, SQL_DESC_TYPE),
            Some(SQLLEN::from(type_code)),
            "SQL_DESC_TYPE for {mode:?}"
        );
        assert_eq!(
            ird.bookmark_numeric(mode, SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(type_code))
        );
        assert_eq!(
            ird.bookmark_numeric(mode, SQL_DESC_OCTET_LENGTH),
            Some(octet_length)
        );
        assert_eq!(
            ird.bookmark_numeric(mode, SQL_DESC_PRECISION),
            Some(precision)
        );
        assert_eq!(ird.bookmark_numeric(mode, SQL_DESC_SCALE), Some(0));
        assert_eq!(ird.bookmark_numeric(mode, SQL_DESC_NULLABLE), Some(1));
        assert_eq!(ird.bookmark_numeric(mode, SQL_DESC_UNNAMED), Some(1));
        assert_eq!(
            ird.bookmark_numeric(mode, SQL_DESC_DISPLAY_SIZE),
            Some(display_size)
        );
        let record = ird.bookmark_record(mode);
        assert_eq!(
            record.character_attribute(SQL_DESC_NAME).as_deref(),
            Some("")
        );
        assert_eq!(
            record.character_attribute(SQL_DESC_LABEL).as_deref(),
            Some("")
        );
    }
}

#[test]
fn bookmark_record_does_not_change_the_descriptor_count() {
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    let second = Column {
        name: "name".to_owned(),
        type_code: 12,
        column_size: 20,
        decimal_digits: 0,
        nullable: true,
        nullability: None,
        detail: None,
    };
    ird.materialize(&[integer(), second]).expect("materialize");
    assert_eq!(ird.record_count(), 2);

    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
    assert_eq!(
        ard.set_field(0, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(8)),
        Ok(())
    );
    assert_eq!(ard.record_count(), 0);

    // The IRD record 0 is read-only, so the test only reads it.
    let record = ird.bookmark_record(BookmarkMode::Variable);
    assert_eq!(record.numeric_attribute(SQL_DESC_OCTET_LENGTH), Some(8));
    assert_eq!(ird.record_count(), 2);
    assert_eq!(ird.record(1).expect("record 1").column.name, "customer_id");
    assert_eq!(ird.record(2).expect("record 2").column.name, "name");
}

#[test]
fn ard_bookmark_record_reflects_the_bind_col_binding() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
    ard.bind_bookmark(ColumnBinding {
        target_type: SQL_C_BINARY,
        target_value: 0x1000,
        buffer_length: 8,
        indicator: 0x2000,
        octet_length: 0,
    });
    assert_eq!(
        ard.bookmark_numeric(BookmarkMode::Variable, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_C_BINARY))
    );
    assert_eq!(
        ard.bookmark_numeric(BookmarkMode::Variable, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_C_BINARY))
    );
    assert_eq!(
        ard.bookmark_numeric(BookmarkMode::Variable, SQL_DESC_OCTET_LENGTH),
        Some(8)
    );
    assert_eq!(ard.bookmark_pointer(SQL_DESC_DATA_PTR), Some(0x1000));
    assert_eq!(ard.bookmark_pointer(SQL_DESC_INDICATOR_PTR), Some(0x2000));
    assert_eq!(
        ard.bookmark_pointer(SQL_DESC_OCTET_LENGTH_PTR),
        Some(0x2000)
    );
    assert_eq!(
        ard.bookmark_binding(BookmarkMode::Variable),
        Some(ColumnBinding {
            target_type: SQL_C_BINARY,
            target_value: 0x1000,
            buffer_length: 8,
            indicator: 0x2000,
            octet_length: 0,
        })
    );

    // A null DATA_PTR write unbinds the record without changing the count.
    assert_eq!(
        ard.set_field(0, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0)),
        Ok(())
    );
    assert_eq!(ard.bookmark_pointer(SQL_DESC_DATA_PTR), Some(0));
    assert_eq!(ard.bookmark_binding(BookmarkMode::Variable), None);
    assert_eq!(ard.record_count(), 0);

    ard.bind_bookmark(ColumnBinding {
        target_type: SQL_C_ULONG,
        target_value: 0x3000,
        buffer_length: 4,
        indicator: 0x4000,
        octet_length: 0,
    });
    assert_eq!(
        ard.bookmark_numeric(BookmarkMode::Fixed, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_C_ULONG))
    );
    assert_eq!(
        ard.bookmark_numeric(BookmarkMode::Fixed, SQL_DESC_OCTET_LENGTH),
        Some(4)
    );
}

#[test]
fn clear_bindings_keeps_the_bookmark_record_and_its_binding() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
    let ordinary = ColumnBinding {
        target_type: SQL_C_CHAR,
        target_value: 0x1000,
        buffer_length: 64,
        indicator: 0x2000,
        octet_length: 0x2000,
    };
    let bookmark = ColumnBinding {
        target_type: SQL_C_BINARY,
        target_value: 0x3000,
        buffer_length: 8,
        indicator: 0x4000,
        octet_length: 0,
    };
    ard.bind_column(1, ordinary).expect("bind column 1");
    ard.bind_bookmark(bookmark);
    assert_eq!(ard.record_count(), 1);

    ard.clear_bindings();

    assert!(ard.records().is_empty());
    assert!(ard.bound_columns().is_empty());
    assert_eq!(ard.record_count(), 0);
    assert_eq!(
        ard.bookmark_numeric(BookmarkMode::Variable, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_C_BINARY))
    );
    assert_eq!(
        ard.bookmark_numeric(BookmarkMode::Variable, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_C_BINARY))
    );
    assert_eq!(
        ard.bookmark_numeric(BookmarkMode::Variable, SQL_DESC_OCTET_LENGTH),
        Some(8)
    );
    assert_eq!(ard.bookmark_pointer(SQL_DESC_DATA_PTR), Some(0x3000));
    assert_eq!(ard.bookmark_pointer(SQL_DESC_INDICATOR_PTR), Some(0x4000));
    assert_eq!(
        ard.bookmark_pointer(SQL_DESC_OCTET_LENGTH_PTR),
        Some(0x4000)
    );
    assert_eq!(ard.bookmark_binding(BookmarkMode::Variable), Some(bookmark));
}

#[test]
fn bookmark_record_zero_type_distinguishes_verbose_interval_from_concise_time() {
    // SQL_DESC_TYPE = 10 is verbose SQL_INTERVAL; the bookmark record has
    // no subcode, so it reads back as verbose 10 and concise 10.
    let verbose = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
    assert_eq!(
        verbose.set_field(
            0,
            SQL_DESC_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTERVAL_TYPE_CODE)),
        ),
        Ok(())
    );
    assert_eq!(
        verbose.bookmark_numeric(BookmarkMode::Variable, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
    );
    assert_eq!(
        verbose.bookmark_numeric(BookmarkMode::Variable, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
    );

    // SQL_DESC_CONCISE_TYPE = 10 is concise SQL_TIME; it reports verbose
    // SQL_DATETIME (9) and concise 10.
    let concise = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(2));
    assert_eq!(
        concise.set_field(
            0,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_TIME)),
        ),
        Ok(())
    );
    assert_eq!(
        concise.bookmark_numeric(BookmarkMode::Variable, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_DATETIME))
    );
    assert_eq!(
        concise.bookmark_numeric(BookmarkMode::Variable, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_TIME))
    );
}

#[test]
fn ard_bookmark_record_zero_data_ptr_written_while_off_is_stored_but_inactive() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
    assert_eq!(
        ard.bookmark_numeric(BookmarkMode::Off, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_C_DEFAULT))
    );
    assert_eq!(
        ard.bookmark_numeric(BookmarkMode::Off, SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_C_DEFAULT))
    );
    assert_eq!(
        ard.bookmark_numeric(BookmarkMode::Off, SQL_DESC_OCTET_LENGTH),
        Some(0)
    );
    for field in [
        SQL_DESC_DATA_PTR,
        SQL_DESC_INDICATOR_PTR,
        SQL_DESC_OCTET_LENGTH_PTR,
    ] {
        assert_eq!(ard.bookmark_pointer(field), Some(0));
    }
    assert_eq!(ard.bookmark_binding(BookmarkMode::Off), None);

    assert_eq!(
        ard.set_field(0, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000)),
        Ok(())
    );
    assert_eq!(
        ard.set_field(
            0,
            SQL_DESC_INDICATOR_PTR,
            DescriptorFieldValue::Pointer(0x2000)
        ),
        Ok(())
    );
    assert_eq!(ard.bookmark_pointer(SQL_DESC_DATA_PTR), Some(0x1000));
    assert_eq!(ard.bookmark_pointer(SQL_DESC_INDICATOR_PTR), Some(0x2000));
    assert_eq!(ard.record_count(), 0);

    // The record is stored but not an active fetch binding while OFF; a
    // later non-OFF mode makes the stored data pointer the binding.
    assert_eq!(ard.bookmark_binding(BookmarkMode::Off), None);
    assert_eq!(
        ard.bookmark_binding(BookmarkMode::Variable),
        Some(ColumnBinding {
            target_type: SQL_C_DEFAULT,
            target_value: 0x1000,
            buffer_length: 0,
            indicator: 0x2000,
            octet_length: 0,
        })
    );
}

#[test]
fn ird_bookmark_record_write_is_rejected() {
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    for value in [
        (
            SQL_DESC_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_BINARY)),
        ),
        (SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(8)),
        (SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000)),
        (
            SQL_DESC_INDICATOR_PTR,
            DescriptorFieldValue::Pointer(0x2000),
        ),
        (
            SQL_DESC_OCTET_LENGTH_PTR,
            DescriptorFieldValue::Pointer(0x3000),
        ),
    ] {
        assert_eq!(
            ird.set_field(0, value.0, value.1),
            Err(DescriptorSetError::ImplementationRow)
        );
    }
    assert_eq!(
        ird.set_desc_rec(0, SQL_C_BINARY, 0, 8, 0, 0, Some(1), Some(2), Some(3)),
        Err(DescriptorSetError::ImplementationRow)
    );
}

#[test]
fn explicit_descriptor_accepts_a_bookmark_record_while_apd_and_ipd_reject_it() {
    let explicit = explicit_desc(1);
    assert_eq!(
        explicit.set_field(0, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(8)),
        Ok(())
    );
    assert_eq!(
        explicit.set_field(
            0,
            SQL_DESC_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_BINARY))
        ),
        Ok(())
    );
    assert_eq!(
        explicit.bookmark_numeric(BookmarkMode::Off, SQL_DESC_OCTET_LENGTH),
        Some(8)
    );
    assert_eq!(
        explicit.bookmark_numeric(BookmarkMode::Off, SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_C_BINARY))
    );

    for descriptor in [
        Descriptor::implicit(DescriptorKind::Apd, StmtId::from(1)),
        Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1)),
    ] {
        assert_eq!(
            descriptor.set_field(0, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(8)),
            Err(DescriptorSetError::InvalidIndex)
        );
    }
    assert_eq!(
        explicit.set_field(-1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(8)),
        Err(DescriptorSetError::InvalidIndex)
    );
}
