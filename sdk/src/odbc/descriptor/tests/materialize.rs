use super::*;

#[test]
fn implicit_descriptors_carry_their_kind_and_statement_parent() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(7));
    assert_eq!(ard.kind(), Some(DescriptorKind::Ard));
    assert_eq!(ard.parent(), DescriptorParent::Statement(StmtId::from(7)));
    assert!(ard.records().is_empty());
    assert_eq!(ard.record_count(), 0);
}

#[test]
fn an_explicit_descriptor_has_no_role_until_it_is_bound() {
    let descriptor = explicit_desc(3);
    assert_eq!(descriptor.kind(), None);
    assert_eq!(descriptor.parent().connection().map(|id| id.get()), Some(3));
}

#[test]
fn records_are_addressed_by_one_based_column_number() {
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    ird.materialize(&[
        Column {
            name: "first".to_owned(),
            ..Default::default()
        },
        Column {
            name: "second".to_owned(),
            ..Default::default()
        },
    ])
    .expect("materialize");

    assert_eq!(ird.record_count(), 2);
    assert_eq!(ird.record(1).expect("first").column.name, "first");
    assert_eq!(ird.record(2).expect("second").column.name, "second");
    assert!(ird.record(0).is_none());
    assert!(ird.record(3).is_none());
}

#[test]
fn materializing_replaces_records_with_one_per_column() {
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    let first = Column {
        name: "customer_id".to_owned(),
        ..Default::default()
    };
    let second = Column {
        name: "name".to_owned(),
        ..Default::default()
    };

    ird.materialize(std::slice::from_ref(&first))
        .expect("materialize");
    assert_eq!(ird.records().len(), 1);
    assert_eq!(ird.records()[0].column.name, "customer_id");

    ird.materialize(&[second, first]).expect("materialize");
    let records = ird.records();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].column.name, "name");
    assert_eq!(records[1].column.name, "customer_id");

    ird.clear_records();
    assert!(ird.records().is_empty());
    assert_eq!(ird.record_count(), 0);
}

#[test]
fn integer_attributes_match_the_capture() {
    let record = record_for(integer());

    let numeric = [
        (SQL_DESC_CONCISE_TYPE, 4),
        (SQL_DESC_TYPE, 4),
        (SQL_DESC_NULLABLE, 0),
        (SQL_DESC_PRECISION, 10),
        (SQL_COLUMN_PRECISION, 10),
        (SQL_DESC_SCALE, 0),
        (SQL_COLUMN_SCALE, 0),
        (SQL_DESC_LENGTH, 10),
        (SQL_COLUMN_LENGTH, 4),
        (SQL_DESC_OCTET_LENGTH, 4),
        (SQL_DESC_DISPLAY_SIZE, 11),
        (SQL_DESC_UNSIGNED, 0),
        (SQL_DESC_UPDATABLE, 2),
        (SQL_DESC_SEARCHABLE, 2),
        (SQL_DESC_CASE_SENSITIVE, 0),
        (SQL_DESC_AUTO_UNIQUE_VALUE, 0),
        (SQL_DESC_NUM_PREC_RADIX, 10),
        (SQL_DESC_FIXED_PREC_SCALE, 0),
        (SQL_DESC_UNNAMED, 0),
    ];
    for (field, value) in numeric {
        assert_eq!(
            record.numeric_attribute(field),
            Some(value),
            "field {field} for an INTEGER"
        );
    }

    assert_eq!(
        record.character_attribute(SQL_DESC_NAME).as_deref(),
        Some("customer_id")
    );
    assert_eq!(
        record.character_attribute(SQL_DESC_LABEL).as_deref(),
        Some("customer_id")
    );
    assert_eq!(
        record.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("int")
    );
    assert_eq!(
        record
            .character_attribute(SQL_DESC_LOCAL_TYPE_NAME)
            .as_deref(),
        Some("int")
    );
    for field in [
        SQL_DESC_TABLE_NAME,
        SQL_DESC_BASE_COLUMN_NAME,
        SQL_DESC_BASE_TABLE_NAME,
        SQL_DESC_SCHEMA_NAME,
        SQL_DESC_CATALOG_NAME,
        SQL_DESC_LITERAL_PREFIX,
        SQL_DESC_LITERAL_SUFFIX,
    ] {
        assert_eq!(
            record.character_attribute(field).as_deref(),
            Some(""),
            "field {field}"
        );
    }
}

#[test]
fn varchar_is_unsigned_and_searchable() {
    let record = record_for(Column {
        name: "country".to_owned(),
        type_code: 12,
        column_size: 2,
        decimal_digits: 0,
        nullable: false,
        nullability: None,
        detail: None,
    });

    assert_eq!(record.numeric_attribute(SQL_DESC_PRECISION), Some(2));
    assert_eq!(record.numeric_attribute(SQL_DESC_LENGTH), Some(2));
    assert_eq!(record.numeric_attribute(SQL_DESC_OCTET_LENGTH), Some(2));
    assert_eq!(record.numeric_attribute(SQL_DESC_DISPLAY_SIZE), Some(2));
    assert_eq!(record.numeric_attribute(SQL_DESC_UNSIGNED), Some(1));
    assert_eq!(record.numeric_attribute(SQL_DESC_SEARCHABLE), Some(3));
    assert_eq!(record.numeric_attribute(SQL_DESC_NUM_PREC_RADIX), Some(0));
    assert_eq!(
        record.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("varchar")
    );
    assert_eq!(
        record
            .character_attribute(SQL_DESC_LITERAL_PREFIX)
            .as_deref(),
        Some("'")
    );
    assert_eq!(
        record
            .character_attribute(SQL_DESC_LITERAL_SUFFIX)
            .as_deref(),
        Some("'")
    );
}

#[test]
fn wide_character_octet_length_doubles_and_prefix_is_n() {
    let record = record_for(Column {
        name: "name".to_owned(),
        type_code: -9,
        column_size: 64,
        decimal_digits: 0,
        nullable: false,
        nullability: None,
        detail: None,
    });

    assert_eq!(record.numeric_attribute(SQL_DESC_PRECISION), Some(64));
    assert_eq!(record.numeric_attribute(SQL_DESC_LENGTH), Some(64));
    assert_eq!(record.numeric_attribute(SQL_COLUMN_LENGTH), Some(128));
    assert_eq!(record.numeric_attribute(SQL_DESC_OCTET_LENGTH), Some(128));
    assert_eq!(record.numeric_attribute(SQL_DESC_DISPLAY_SIZE), Some(64));
    assert_eq!(
        record.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("nvarchar")
    );
    assert_eq!(
        record
            .character_attribute(SQL_DESC_LITERAL_PREFIX)
            .as_deref(),
        Some("N'")
    );
    assert_eq!(
        record
            .character_attribute(SQL_DESC_LITERAL_SUFFIX)
            .as_deref(),
        Some("'")
    );
}

#[test]
fn decimal_includes_sign_and_decimal_point_in_octet_and_display() {
    let record = record_for(Column {
        name: "credit_limit".to_owned(),
        type_code: 3,
        column_size: 10,
        decimal_digits: 2,
        nullable: false,
        nullability: None,
        detail: None,
    });

    assert_eq!(record.numeric_attribute(SQL_DESC_PRECISION), Some(10));
    assert_eq!(record.numeric_attribute(SQL_COLUMN_PRECISION), Some(10));
    assert_eq!(record.numeric_attribute(SQL_DESC_SCALE), Some(2));
    assert_eq!(record.numeric_attribute(SQL_COLUMN_SCALE), Some(2));
    assert_eq!(record.numeric_attribute(SQL_DESC_LENGTH), Some(10));
    assert_eq!(record.numeric_attribute(SQL_COLUMN_LENGTH), Some(12));
    assert_eq!(record.numeric_attribute(SQL_DESC_OCTET_LENGTH), Some(12));
    assert_eq!(record.numeric_attribute(SQL_DESC_DISPLAY_SIZE), Some(12));
    assert_eq!(record.numeric_attribute(SQL_DESC_NUM_PREC_RADIX), Some(10));
    assert_eq!(record.numeric_attribute(SQL_DESC_UNSIGNED), Some(0));
    assert_eq!(
        record.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("decimal")
    );
}

#[test]
fn timestamp_reports_the_datetime_family_and_fractional_precision() {
    let record = record_for(Column {
        name: "created_at".to_owned(),
        type_code: 93,
        column_size: 23,
        decimal_digits: 3,
        nullable: false,
        nullability: None,
        detail: None,
    });

    assert_eq!(record.numeric_attribute(SQL_DESC_CONCISE_TYPE), Some(93));
    assert_eq!(record.numeric_attribute(SQL_DESC_TYPE), Some(9));
    assert_eq!(record.numeric_attribute(SQL_DESC_PRECISION), Some(3));
    assert_eq!(record.numeric_attribute(SQL_COLUMN_PRECISION), Some(23));
    assert_eq!(record.numeric_attribute(SQL_DESC_SCALE), Some(3));
    assert_eq!(record.numeric_attribute(SQL_COLUMN_SCALE), Some(3));
    assert_eq!(record.numeric_attribute(SQL_DESC_LENGTH), Some(23));
    assert_eq!(record.numeric_attribute(SQL_COLUMN_LENGTH), Some(16));
    assert_eq!(record.numeric_attribute(SQL_DESC_OCTET_LENGTH), Some(16));
    assert_eq!(record.numeric_attribute(SQL_DESC_DISPLAY_SIZE), Some(23));
    assert_eq!(
        record.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("datetime")
    );
    assert_eq!(
        record
            .character_attribute(SQL_DESC_LITERAL_PREFIX)
            .as_deref(),
        Some("'")
    );
    assert_eq!(
        record
            .character_attribute(SQL_DESC_LITERAL_SUFFIX)
            .as_deref(),
        Some("'")
    );
}

#[test]
fn odbc2_datetime_identifiers_report_the_datetime_metadata() {
    let date = record_for(Column {
        name: "d".to_owned(),
        type_code: i32::from(SQL_DATE),
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
        nullability: None,
        detail: None,
    });
    assert_eq!(
        date.numeric_attribute(SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_DATE))
    );
    assert_eq!(
        date.numeric_attribute(SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_DATETIME))
    );
    assert_eq!(
        date.numeric_attribute(SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_DATE))
    );
    assert_eq!(date.numeric_attribute(SQL_DESC_OCTET_LENGTH), Some(6));
    assert_eq!(date.numeric_attribute(SQL_DESC_DISPLAY_SIZE), Some(10));
    assert_eq!(date.numeric_attribute(SQL_DESC_LENGTH), Some(10));
    assert_eq!(date.numeric_attribute(SQL_DESC_SCALE), Some(0));
    assert_eq!(
        date.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("date")
    );

    let time = record_for(Column {
        name: "t".to_owned(),
        type_code: i32::from(SQL_TIME),
        column_size: 8,
        decimal_digits: 3,
        nullable: false,
        nullability: None,
        detail: None,
    });
    assert_eq!(
        time.numeric_attribute(SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_TIME))
    );
    assert_eq!(
        time.numeric_attribute(SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_DATETIME))
    );
    assert_eq!(
        time.numeric_attribute(SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_TIME))
    );
    assert_eq!(time.numeric_attribute(SQL_DESC_OCTET_LENGTH), Some(6));
    assert_eq!(time.numeric_attribute(SQL_DESC_DISPLAY_SIZE), Some(12));
    assert_eq!(time.numeric_attribute(SQL_DESC_SCALE), Some(3));
    assert_eq!(
        time.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("time")
    );

    let timestamp = record_for(Column {
        name: "ts".to_owned(),
        type_code: i32::from(SQL_TIMESTAMP),
        column_size: 23,
        decimal_digits: 3,
        nullable: false,
        nullability: None,
        detail: None,
    });
    assert_eq!(
        timestamp.numeric_attribute(SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_TIMESTAMP))
    );
    assert_eq!(
        timestamp.numeric_attribute(SQL_DESC_TYPE),
        Some(SQLLEN::from(SQL_DATETIME))
    );
    assert_eq!(
        timestamp.numeric_attribute(SQL_DESC_DATETIME_INTERVAL_CODE),
        Some(SQLLEN::from(SQL_CODE_TIMESTAMP))
    );
    assert_eq!(timestamp.numeric_attribute(SQL_DESC_OCTET_LENGTH), Some(16));
    assert_eq!(timestamp.numeric_attribute(SQL_DESC_DISPLAY_SIZE), Some(23));
    assert_eq!(timestamp.numeric_attribute(SQL_DESC_SCALE), Some(3));
    assert_eq!(
        timestamp.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("datetime")
    );
}

#[test]
fn ird_reports_the_derived_datetime_interval_code() {
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    ird.materialize(&[
        Column {
            name: "d".to_owned(),
            type_code: i32::from(SQL_DATE),
            ..Default::default()
        },
        Column {
            name: "t".to_owned(),
            type_code: i32::from(SQL_TIME),
            ..Default::default()
        },
        Column {
            name: "ts".to_owned(),
            type_code: i32::from(SQL_TIMESTAMP),
            ..Default::default()
        },
        Column {
            name: "i".to_owned(),
            type_code: i32::from(SQL_INTEGER),
            ..Default::default()
        },
    ])
    .expect("materialize");
    for (index, expected) in [
        (1, SQL_CODE_DATE),
        (2, SQL_CODE_TIME),
        (3, SQL_CODE_TIMESTAMP),
        (4, 0),
    ] {
        let record = ird.record(index).expect("record");
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Ird), SQL_DESC_DATETIME_INTERVAL_CODE),
            Some(SQLLEN::from(expected))
        );
        assert_eq!(
            ird.desc_rec_numeric(&record, SQL_DESC_DATETIME_INTERVAL_CODE),
            Some(SQLLEN::from(expected))
        );
    }
}

#[test]
fn bit_is_treated_as_exact_numeric() {
    let record = record_for(Column {
        name: "active".to_owned(),
        type_code: -7,
        column_size: 1,
        decimal_digits: 0,
        nullable: false,
        nullability: None,
        detail: None,
    });

    assert_eq!(record.numeric_attribute(SQL_DESC_PRECISION), Some(1));
    assert_eq!(record.numeric_attribute(SQL_COLUMN_PRECISION), Some(1));
    assert_eq!(record.numeric_attribute(SQL_DESC_LENGTH), Some(1));
    assert_eq!(record.numeric_attribute(SQL_DESC_OCTET_LENGTH), Some(1));
    assert_eq!(record.numeric_attribute(SQL_DESC_DISPLAY_SIZE), Some(1));
    assert_eq!(record.numeric_attribute(SQL_DESC_NUM_PREC_RADIX), Some(10));
    assert_eq!(record.numeric_attribute(SQL_DESC_UNSIGNED), Some(1));
    assert_eq!(
        record.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("bit")
    );
    assert_eq!(
        record
            .character_attribute(SQL_DESC_LITERAL_PREFIX)
            .as_deref(),
        Some("")
    );
}

#[test]
fn approximate_numeric_uses_bit_precision_and_decimal_column_precision() {
    let record = record_for(Column {
        name: "rating".to_owned(),
        type_code: 6,
        column_size: 53,
        decimal_digits: 0,
        nullable: false,
        nullability: None,
        detail: None,
    });

    assert_eq!(record.numeric_attribute(SQL_DESC_PRECISION), Some(53));
    assert_eq!(record.numeric_attribute(SQL_COLUMN_PRECISION), Some(15));
    assert_eq!(record.numeric_attribute(SQL_DESC_LENGTH), Some(53));
    assert_eq!(record.numeric_attribute(SQL_COLUMN_LENGTH), Some(8));
    assert_eq!(record.numeric_attribute(SQL_DESC_OCTET_LENGTH), Some(8));
    assert_eq!(record.numeric_attribute(SQL_DESC_DISPLAY_SIZE), Some(24));
    assert_eq!(record.numeric_attribute(SQL_DESC_NUM_PREC_RADIX), Some(2));
    assert_eq!(record.numeric_attribute(SQL_DESC_UNSIGNED), Some(0));
    assert_eq!(
        record.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("float")
    );
}

#[test]
fn nullable_and_unnamed_follow_the_column() {
    let record = record_for(Column {
        name: "nullable_value".to_owned(),
        type_code: 4,
        column_size: 10,
        decimal_digits: 0,
        nullable: true,
        nullability: None,
        detail: None,
    });
    assert_eq!(record.numeric_attribute(SQL_DESC_NULLABLE), Some(1));
    assert_eq!(record.numeric_attribute(SQL_DESC_UNNAMED), Some(0));
    assert_eq!(
        record.character_attribute(SQL_DESC_LABEL).as_deref(),
        Some("nullable_value")
    );

    let unnamed = record_for(Column {
        name: String::new(),
        ..integer()
    });
    assert_eq!(unnamed.numeric_attribute(SQL_DESC_UNNAMED), Some(1));
}

#[test]
fn nullability_carries_the_wire_tri_state_with_the_legacy_fallback() {
    let record = |nullability: Option<i32>, nullable: bool| {
        record_for(Column {
            name: "c".to_owned(),
            type_code: 4,
            column_size: 10,
            decimal_digits: 0,
            nullable,
            nullability,
            detail: None,
        })
    };

    assert_eq!(
        record(Some(2), false).numeric_attribute(SQL_DESC_NULLABLE),
        Some(SQL_NULLABLE_UNKNOWN.into())
    );
    assert_eq!(
        record(Some(1), true).numeric_attribute(SQL_DESC_NULLABLE),
        Some(SQL_NULLABLE.into())
    );
    assert_eq!(
        record(Some(0), false).numeric_attribute(SQL_DESC_NULLABLE),
        Some(0)
    );
    // An absent field 6 derives the legacy 0/1 from the bool.
    assert_eq!(
        record(None, true).numeric_attribute(SQL_DESC_NULLABLE),
        Some(SQL_NULLABLE.into())
    );
    assert_eq!(
        record(None, false).numeric_attribute(SQL_DESC_NULLABLE),
        Some(0)
    );

    let out_of_set = record(Some(3), false);
    assert_eq!(super::column_nullability(&out_of_set.column), None);
}

#[test]
fn materialize_rejects_a_malformed_nullability_without_touching_records() {
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    assert_eq!(ird.materialize(std::slice::from_ref(&integer())), Ok(()));

    assert_eq!(
        ird.materialize(&[Column {
            nullability: Some(7),
            ..integer()
        }]),
        Err(MaterializeError::Nullability)
    );

    assert_eq!(ird.record_count(), 1);
    assert_eq!(ird.record(1).expect("record").column.name, "customer_id");
}

#[test]
fn materialize_stores_supplied_detail_values_verbatim() {
    let detail = ColumnDetail {
        type_name: Some("custom_type".to_owned()),
        local_type_name: Some("local_type".to_owned()),
        base_catalog_name: Some("catalog".to_owned()),
        base_schema_name: Some("schema".to_owned()),
        base_table_name: Some("table".to_owned()),
        base_column_name: Some("column".to_owned()),
        updatable: Some(0),
        searchable: Some(1),
        case_sensitive: Some(true),
        auto_unique_value: Some(true),
        fixed_prec_scale: Some(true),
        unsigned: Some(true),
        num_prec_radix: Some(2),
    };
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    ird.materialize(&[Column {
        name: "c".to_owned(),
        type_code: i32::from(SQL_INTEGER),
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
        nullability: None,
        detail: Some(detail),
    }])
    .expect("materialize");
    let record = ird.record(1).expect("record");

    assert_eq!(
        record.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("custom_type")
    );
    assert_eq!(
        record
            .character_attribute(SQL_DESC_LOCAL_TYPE_NAME)
            .as_deref(),
        Some("local_type")
    );
    assert_eq!(
        record.character_attribute(SQL_DESC_CATALOG_NAME).as_deref(),
        Some("catalog")
    );
    assert_eq!(
        record.character_attribute(SQL_DESC_SCHEMA_NAME).as_deref(),
        Some("schema")
    );
    assert_eq!(
        record.character_attribute(SQL_DESC_TABLE_NAME).as_deref(),
        Some("table")
    );
    assert_eq!(
        record
            .character_attribute(SQL_DESC_BASE_TABLE_NAME)
            .as_deref(),
        Some("table")
    );
    assert_eq!(
        record
            .character_attribute(SQL_DESC_BASE_COLUMN_NAME)
            .as_deref(),
        Some("column")
    );
    let numeric = [
        (SQL_DESC_UPDATABLE, 0),
        (SQL_DESC_SEARCHABLE, 1),
        (SQL_DESC_CASE_SENSITIVE, 1),
        (SQL_DESC_AUTO_UNIQUE_VALUE, 1),
        (SQL_DESC_FIXED_PREC_SCALE, 1),
        (SQL_DESC_UNSIGNED, 1),
        (SQL_DESC_NUM_PREC_RADIX, 2),
    ];
    for (field, value) in numeric {
        assert_eq!(
            record.numeric_attribute(field),
            Some(value),
            "field {field}"
        );
    }
}

#[test]
fn absent_detail_reproduces_every_fallback() {
    let cases = [
        (SQL_INTEGER, "int", 2, 0, 10),
        (SQL_VARCHAR, "varchar", 3, 1, 0),
        (SQL_WVARCHAR, "nvarchar", 3, 1, 0),
        (SQL_DOUBLE, "double", 2, 0, 2),
        (SQL_BIT, "bit", 2, 1, 10),
        (SQL_TYPE_TIMESTAMP, "datetime", 2, 1, 0),
        (SQL_GUID, "", 2, 1, 0),
        (SQL_BINARY, "binary", 2, 1, 0),
    ];
    for (type_code, type_name, searchable, unsigned, radix) in cases {
        let record = detail_record(i32::from(type_code), None);
        assert_eq!(
            record.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
            Some(type_name),
            "type_name for {type_code}"
        );
        assert_eq!(
            record
                .character_attribute(SQL_DESC_LOCAL_TYPE_NAME)
                .as_deref(),
            Some(type_name),
            "local_type_name for {type_code}"
        );
        for field in [
            SQL_DESC_CATALOG_NAME,
            SQL_DESC_SCHEMA_NAME,
            SQL_DESC_TABLE_NAME,
            SQL_DESC_BASE_TABLE_NAME,
            SQL_DESC_BASE_COLUMN_NAME,
        ] {
            assert_eq!(
                record.character_attribute(field).as_deref(),
                Some(""),
                "field {field} for {type_code}"
            );
        }
        assert_eq!(
            record.numeric_attribute(SQL_DESC_UPDATABLE),
            Some(2),
            "updatable for {type_code}"
        );
        assert_eq!(
            record.numeric_attribute(SQL_DESC_SEARCHABLE),
            Some(searchable),
            "searchable for {type_code}"
        );
        assert_eq!(
            record.numeric_attribute(SQL_DESC_CASE_SENSITIVE),
            Some(0),
            "case_sensitive for {type_code}"
        );
        assert_eq!(
            record.numeric_attribute(SQL_DESC_AUTO_UNIQUE_VALUE),
            Some(0),
            "auto_unique_value for {type_code}"
        );
        assert_eq!(
            record.numeric_attribute(SQL_DESC_FIXED_PREC_SCALE),
            Some(0),
            "fixed_prec_scale for {type_code}"
        );
        assert_eq!(
            record.numeric_attribute(SQL_DESC_UNSIGNED),
            Some(unsigned),
            "unsigned for {type_code}"
        );
        assert_eq!(
            record.numeric_attribute(SQL_DESC_NUM_PREC_RADIX),
            Some(radix),
            "num_prec_radix for {type_code}"
        );
    }
}

#[test]
fn local_type_name_falls_back_to_supplied_type_name_then_type_name_of_type_code() {
    let only_type = detail_record(
        i32::from(SQL_INTEGER),
        Some(ColumnDetail {
            type_name: Some("supplied".to_owned()),
            ..Default::default()
        }),
    );
    assert_eq!(
        only_type.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("supplied")
    );
    assert_eq!(
        only_type
            .character_attribute(SQL_DESC_LOCAL_TYPE_NAME)
            .as_deref(),
        Some("supplied")
    );

    let both = detail_record(
        i32::from(SQL_INTEGER),
        Some(ColumnDetail {
            type_name: Some("supplied".to_owned()),
            local_type_name: Some("local".to_owned()),
            ..Default::default()
        }),
    );
    assert_eq!(
        both.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("supplied")
    );
    assert_eq!(
        both.character_attribute(SQL_DESC_LOCAL_TYPE_NAME)
            .as_deref(),
        Some("local")
    );

    let only_local = detail_record(
        i32::from(SQL_INTEGER),
        Some(ColumnDetail {
            local_type_name: Some("local".to_owned()),
            ..Default::default()
        }),
    );
    assert_eq!(
        only_local
            .character_attribute(SQL_DESC_TYPE_NAME)
            .as_deref(),
        Some("int")
    );
    assert_eq!(
        only_local
            .character_attribute(SQL_DESC_LOCAL_TYPE_NAME)
            .as_deref(),
        Some("local")
    );

    let neither = detail_record(i32::from(SQL_INTEGER), None);
    assert_eq!(
        neither.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("int")
    );
    assert_eq!(
        neither
            .character_attribute(SQL_DESC_LOCAL_TYPE_NAME)
            .as_deref(),
        Some("int")
    );
}

#[test]
fn supplied_type_name_overrides_guid_and_timestamp() {
    let guid = detail_record(
        i32::from(SQL_GUID),
        Some(ColumnDetail {
            type_name: Some("uniqueidentifier".to_owned()),
            ..Default::default()
        }),
    );
    assert_eq!(
        guid.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("uniqueidentifier")
    );
    assert_eq!(
        guid.character_attribute(SQL_DESC_LOCAL_TYPE_NAME)
            .as_deref(),
        Some("uniqueidentifier")
    );

    let timestamp = detail_record(
        i32::from(SQL_TYPE_TIMESTAMP),
        Some(ColumnDetail {
            type_name: Some("timestamp_custom".to_owned()),
            ..Default::default()
        }),
    );
    assert_eq!(
        timestamp.character_attribute(SQL_DESC_TYPE_NAME).as_deref(),
        Some("timestamp_custom")
    );
    assert_eq!(
        timestamp
            .character_attribute(SQL_DESC_LOCAL_TYPE_NAME)
            .as_deref(),
        Some("timestamp_custom")
    );
}

#[test]
fn empty_string_detail_is_not_absent() {
    let detail = ColumnDetail {
        type_name: Some(String::new()),
        local_type_name: Some(String::new()),
        base_catalog_name: Some(String::new()),
        base_schema_name: Some(String::new()),
        base_table_name: Some(String::new()),
        base_column_name: Some(String::new()),
        ..Default::default()
    };
    let record = detail_record(i32::from(SQL_INTEGER), Some(detail));
    for field in CHARACTER_DETAIL_FIELDS {
        assert_eq!(
            record.character_attribute(field).as_deref(),
            Some(""),
            "field {field}"
        );
    }
}

#[test]
fn malformed_detail_values_are_rejected_without_touching_records() {
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    ird.materialize(std::slice::from_ref(&integer()))
        .expect("materialize");
    let malformed = [
        ColumnDetail {
            updatable: Some(3),
            ..Default::default()
        },
        ColumnDetail {
            updatable: Some(-1),
            ..Default::default()
        },
        ColumnDetail {
            searchable: Some(4),
            ..Default::default()
        },
        ColumnDetail {
            searchable: Some(-1),
            ..Default::default()
        },
        ColumnDetail {
            num_prec_radix: Some(1),
            ..Default::default()
        },
        ColumnDetail {
            num_prec_radix: Some(5),
            ..Default::default()
        },
        ColumnDetail {
            num_prec_radix: Some(-1),
            ..Default::default()
        },
    ];
    for detail in malformed {
        let column = Column {
            detail: Some(detail.clone()),
            ..integer()
        };
        assert_eq!(
            ird.materialize(&[column]),
            Err(MaterializeError::Detail),
            "detail {detail:?}"
        );
        assert_eq!(ird.record_count(), 1);
        assert_eq!(ird.record(1).expect("record").column.name, "customer_id");
    }
}

#[test]
fn absent_detail_equals_present_detail_with_every_field_absent() {
    for type_code in [
        SQL_INTEGER,
        SQL_VARCHAR,
        SQL_DOUBLE,
        SQL_BIT,
        SQL_TYPE_TIMESTAMP,
        SQL_GUID,
    ] {
        let absent = detail_record(i32::from(type_code), None);
        let empty = detail_record(i32::from(type_code), Some(ColumnDetail::default()));
        for field in NUMERIC_DETAIL_FIELDS {
            assert_eq!(
                absent.numeric_attribute(field),
                empty.numeric_attribute(field),
                "numeric field {field} for {type_code}"
            );
        }
        for field in CHARACTER_DETAIL_FIELDS {
            assert_eq!(
                absent.character_attribute(field),
                empty.character_attribute(field),
                "character field {field} for {type_code}"
            );
        }
    }
}

#[test]
fn base_table_name_feeds_both_table_name_fields() {
    let record = detail_record(
        i32::from(SQL_INTEGER),
        Some(ColumnDetail {
            base_table_name: Some("orders".to_owned()),
            ..Default::default()
        }),
    );
    assert_eq!(
        record.character_attribute(SQL_DESC_TABLE_NAME).as_deref(),
        Some("orders")
    );
    assert_eq!(
        record
            .character_attribute(SQL_DESC_BASE_TABLE_NAME)
            .as_deref(),
        Some("orders")
    );
}

#[test]
fn unknown_field_identifiers_have_no_value() {
    let record = record_for(integer());
    assert_eq!(record.numeric_attribute(9999), None);
    assert_eq!(record.character_attribute(9999), None);
}
