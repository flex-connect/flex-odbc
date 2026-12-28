use super::*;

#[test]
fn bindings_live_in_the_descriptor_records_and_replace_by_column() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(4));
    let first = super::ColumnBinding {
        target_type: 1,
        target_value: 0x1000,
        buffer_length: 64,
        indicator: 0x2000,
        octet_length: 0x2000,
    };
    let replacement = super::ColumnBinding {
        target_value: 0x3000,
        ..first
    };

    ard.bind_column(1, first).expect("bind column 1");
    ard.bind_column(3, first).expect("bind column 3");
    assert_eq!(ard.bound_columns(), vec![(1, first), (3, first)]);
    // The binding is an ARD record, so the descriptor count follows the
    // highest bound column.
    assert_eq!(ard.record_count(), 3);
    assert_eq!(
        ard.record(1).expect("column 1").binding,
        RecordBinding::Column(first)
    );

    // Rebinding replaces rather than duplicating, and the order stays by
    // column number.
    ard.bind_column(1, replacement).expect("rebind column 1");
    assert_eq!(ard.bound_columns(), vec![(1, replacement), (3, first)]);

    // Unbinding a column that is not bound succeeds as a no-op; unbinding
    // a column below the highest bound column keeps the count.
    ard.unbind_column(2);
    ard.unbind_column(1);
    assert_eq!(ard.bound_columns(), vec![(3, first)]);
    assert_eq!(ard.record_count(), 3);
    assert_eq!(
        ard.record(1).expect("column 1").binding,
        RecordBinding::None
    );

    // Unbinding the highest bound column drops SQL_DESC_COUNT to the
    // highest remaining binding.
    ard.unbind_column(3);
    assert_eq!(ard.record_count(), 0);

    // SQL_UNBIND releases every column and resets the count to 0.
    ard.bind_column(2, first).expect("bind column 2");
    assert_eq!(ard.record_count(), 2);
    ard.clear_bindings();
    assert!(ard.bound_columns().is_empty());
    assert_eq!(ard.record_count(), 0);
}

#[test]
fn unbind_column_resets_the_count_only_for_the_count_record() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(4));
    let bound = super::ColumnBinding {
        target_type: SQL_C_CHAR,
        target_value: 0x1000,
        buffer_length: 64,
        indicator: 0x2000,
        octet_length: 0x2000,
    };

    // A metadata-only override on the count record does not keep the
    // count when that column is unbound.
    ard.bind_column(1, bound).expect("bind column 1");
    ard.set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10))
        .expect("precision");
    ard.unbind_column(1);
    assert_eq!(ard.record_count(), 0);

    // Unbinding a column below the count record leaves the count and its
    // count record alone. The precision write clears the data pointer, so
    // the count record is the host's indicator-only binding.
    ard.bind_column(1, bound).expect("bind column 1");
    ard.bind_column(2, bound).expect("bind column 2");
    ard.set_field(2, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10))
        .expect("precision");
    ard.unbind_column(1);
    assert_eq!(ard.record_count(), 2);
    assert_eq!(
        ard.bound_columns(),
        vec![(
            2,
            super::ColumnBinding {
                target_value: 0,
                ..bound
            }
        )]
    );
    ard.unbind_column(2);
    assert_eq!(ard.record_count(), 0);

    // A record bound through SQL_DESC_DATA_PTR drops the count when it is
    // the highest record, and metadata-only records below it go too.
    ard.set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10))
        .expect("precision");
    ard.set_field(2, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x5000))
        .expect("data pointer");
    assert_eq!(ard.record_count(), 2);
    ard.unbind_column(2);
    assert_eq!(ard.record_count(), 0);

    // A below-count unbind does not trim trailing metadata-only records:
    // the count record (3) carries no binding, but column 1 is not it.
    ard.bind_column(1, bound).expect("bind column 1");
    ard.set_field(2, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10))
        .expect("precision");
    ard.set_field(3, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10))
        .expect("precision");
    assert_eq!(ard.record_count(), 3);
    ard.unbind_column(1);
    assert_eq!(ard.record_count(), 3);
    assert!(ard.bound_columns().is_empty());
}

#[test]
fn indicator_only_binding_is_effective_and_grows_the_count() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(4));
    let indicator_only = super::ColumnBinding {
        target_type: SQL_C_CHAR,
        target_value: 0,
        buffer_length: 64,
        indicator: 0x2000,
        octet_length: 0x2000,
    };

    ard.bind_column(2, indicator_only).expect("bind column 2");
    assert_eq!(ard.record_count(), 2);
    assert_eq!(ard.bound_columns(), vec![(2, indicator_only)]);

    let record = ard.record(2).expect("record 2");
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
        Some(0x2000)
    );
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_C_CHAR))
    );
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_OCTET_LENGTH),
        Some(64)
    );

    // A full unbind clears the indicator-only binding and trims the count.
    ard.unbind_column(2);
    assert_eq!(ard.record_count(), 0);
    assert!(ard.bound_columns().is_empty());
}

#[test]
fn unbind_column_trims_trailing_records_but_keeps_indicator_only_columns() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(4));
    let real = super::ColumnBinding {
        target_type: SQL_C_CHAR,
        target_value: 0x1000,
        buffer_length: 64,
        indicator: 0x2000,
        octet_length: 0x2000,
    };
    let indicator_only = super::ColumnBinding {
        target_value: 0,
        ..real
    };

    // An indicator-only column below the count survives the unbind of the
    // highest real column and becomes the new count.
    ard.bind_column(1, indicator_only).expect("bind column 1");
    ard.bind_column(2, real).expect("bind column 2");
    assert_eq!(ard.record_count(), 2);
    ard.unbind_column(2);
    assert_eq!(ard.record_count(), 1);
    assert_eq!(ard.bound_columns(), vec![(1, indicator_only)]);

    // An indicator-only column at the count is trimmed only by its own
    // full unbind.
    ard.bind_column(2, indicator_only).expect("bind column 2");
    assert_eq!(ard.record_count(), 2);
    ard.unbind_column(2);
    assert_eq!(ard.record_count(), 1);
    assert_eq!(ard.bound_columns(), vec![(1, indicator_only)]);
    ard.unbind_column(1);
    assert_eq!(ard.record_count(), 0);
    assert!(ard.bound_columns().is_empty());
}

#[test]
fn effective_column_binding_returns_none_only_without_binding_state() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(4));

    // A metadata-only record has no binding.
    ard.set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10))
        .expect("precision");
    assert!(ard.bound_columns().is_empty());

    // A type override alone is still metadata, not a binding.
    ard.set_field(
        1,
        SQL_DESC_CONCISE_TYPE,
        DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_CHAR)),
    )
    .expect("concise type");
    assert!(ard.bound_columns().is_empty());

    // An indicator pointer alone is an indicator-only binding.
    ard.set_field(
        1,
        SQL_DESC_INDICATOR_PTR,
        DescriptorFieldValue::Pointer(0x3000),
    )
    .expect("indicator pointer");
    assert_eq!(
        ard.bound_columns(),
        vec![(
            1,
            super::ColumnBinding {
                target_type: SQL_C_CHAR,
                target_value: 0,
                buffer_length: 0,
                indicator: 0x3000,
                octet_length: 0,
            }
        )]
    );

    // A null data pointer with no indicator/octet-length pointer is
    // unbound.
    let explicit = explicit_desc(1);
    explicit
        .set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0))
        .expect("null data pointer");
    assert!(explicit.bound_columns().is_empty());
}

#[test]
fn record_overrides_synthesize_the_fetch_binding_and_separate_lengths() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(4));
    let bound = super::ColumnBinding {
        target_type: SQL_C_CHAR,
        target_value: 0x1000,
        buffer_length: 64,
        indicator: 0x2000,
        octet_length: 0x2000,
    };
    ard.bind_column(1, bound).expect("bind column 1");

    // Separate indicator and octet-length cells override the shared
    // SQLBindCol cell without changing the data pointer or type.
    ard.set_field(
        1,
        SQL_DESC_INDICATOR_PTR,
        DescriptorFieldValue::Pointer(0x3000),
    )
    .expect("indicator pointer");
    ard.set_field(
        1,
        SQL_DESC_OCTET_LENGTH_PTR,
        DescriptorFieldValue::Pointer(0x4000),
    )
    .expect("octet-length pointer");
    assert_eq!(
        ard.bound_columns(),
        vec![(
            1,
            super::ColumnBinding {
                indicator: 0x3000,
                octet_length: 0x4000,
                ..bound
            }
        )]
    );

    // A record bound through the descriptor fields alone (SQLSetDescRec's
    // shape) synthesizes a binding; SQLBindCol never ran on it.
    ard.set_field(
        2,
        SQL_DESC_CONCISE_TYPE,
        DescriptorFieldValue::Integer(SQL_C_SLONG as SQLLEN),
    )
    .expect("concise type");
    ard.set_field(2, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(4))
        .expect("octet length");
    ard.set_field(
        2,
        SQL_DESC_INDICATOR_PTR,
        DescriptorFieldValue::Pointer(0x5000),
    )
    .expect("indicator pointer");
    ard.set_field(
        2,
        SQL_DESC_OCTET_LENGTH_PTR,
        DescriptorFieldValue::Pointer(0x6000),
    )
    .expect("octet-length pointer");
    ard.set_field(2, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x7000))
        .expect("data pointer");

    assert_eq!(
        ard.bound_columns(),
        vec![
            (
                1,
                super::ColumnBinding {
                    indicator: 0x3000,
                    octet_length: 0x4000,
                    ..bound
                }
            ),
            (
                2,
                super::ColumnBinding {
                    target_type: SQL_C_SLONG,
                    target_value: 0x7000,
                    buffer_length: 4,
                    indicator: 0x5000,
                    octet_length: 0x6000,
                }
            ),
        ]
    );
}

#[test]
fn bind_column_rejects_an_index_above_the_host_cap() {
    let binding = super::ColumnBinding {
        target_type: 1,
        target_value: 0x1000,
        buffer_length: 64,
        indicator: 0,
        octet_length: 0,
    };
    // SQLSMALLINT::MAX is the inclusive upper bound; the record list grows
    // to that column.
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(4));
    let highest = SQLSMALLINT::MAX as SQLUSMALLINT;
    assert_eq!(ard.bind_column(highest, binding), Ok(()));
    assert_eq!(ard.record_count(), usize::from(highest));
    assert_eq!(
        ard.record(highest).expect("highest column").binding,
        RecordBinding::Column(binding)
    );

    // One past the cap is an invalid descriptor index, and the record list
    // does not grow.
    let capped = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(5));
    assert_eq!(
        capped.bind_column(highest + 1, binding),
        Err(DescriptorSetError::InvalidIndex)
    );
    assert_eq!(capped.record_count(), 0);
}

#[test]
fn parameter_bindings_live_in_the_apd_records_and_reset_by_number() {
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(5));
    let first = super::ParameterBinding {
        value_type: 1,
        parameter_type: 12,
        parameter_kind: 1,
        value: 0x1000,
        buffer_length: 64,
        indicator: 0x2000,
        column_size: 10,
        decimal_digits: 0,
        source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
        source_scale: 0,
    };
    let replacement = super::ParameterBinding {
        column_size: 20,
        ..first
    };

    apd.bind_parameter(1, first).expect("bind parameter 1");
    apd.bind_parameter(3, first).expect("bind parameter 3");
    assert_eq!(apd.bound_parameters(), vec![(1, first), (3, first)]);
    // The binding is an APD record, so the count follows the highest bound
    // parameter. Parameter 2 has a record but no binding.
    assert_eq!(apd.record_count(), 3);

    // Rebinding replaces rather than duplicating, and a failed unbind of an
    // unbound parameter keeps the count.
    apd.bind_parameter(1, replacement)
        .expect("rebind parameter 1");
    assert_eq!(apd.bound_parameters(), vec![(1, replacement), (3, first)]);
    apd.unbind_parameter(2);
    assert_eq!(apd.record_count(), 3);

    // Unbinding a bound parameter clears only its binding; the record (and
    // so SQL_DESC_COUNT) stays.
    apd.unbind_parameter(3);
    assert_eq!(apd.bound_parameters(), vec![(1, replacement)]);
    assert_eq!(apd.record_count(), 3);

    // SQL_RESET_PARAMS clears every binding and returns the count to 0.
    apd.clear_parameters();
    assert!(apd.bound_parameters().is_empty());
    assert_eq!(apd.record_count(), 0);
}

#[test]
fn bind_parameter_rejects_a_parameter_number_above_the_host_cap() {
    let binding = super::ParameterBinding {
        value_type: 1,
        parameter_type: 12,
        parameter_kind: 1,
        value: 0x1000,
        buffer_length: 64,
        indicator: 0x2000,
        column_size: 10,
        decimal_digits: 0,
        source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
        source_scale: 0,
    };
    // SQLSMALLINT::MAX is the inclusive upper bound; the record list grows
    // to that parameter.
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(4));
    let highest = SQLSMALLINT::MAX as SQLUSMALLINT;
    assert_eq!(apd.bind_parameter(highest, binding), Ok(()));
    assert_eq!(apd.record_count(), usize::from(highest));
    assert_eq!(
        apd.record(highest).expect("highest parameter").binding,
        RecordBinding::Parameter(binding)
    );

    // One past the cap is an invalid descriptor index, and the record list
    // does not grow.
    let capped = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(5));
    assert_eq!(
        capped.bind_parameter(highest + 1, binding),
        Err(DescriptorSetError::InvalidIndex)
    );
    assert_eq!(capped.record_count(), 0);
}

#[test]
fn numeric_struct_source_precision_and_scale_come_from_the_apd() {
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(1));
    apd.bind_parameter(
        1,
        super::ParameterBinding {
            value_type: crate::odbc::convert::types::SQL_C_NUMERIC,
            parameter_type: crate::odbc::convert::types::SQL_NUMERIC,
            parameter_kind: 1,
            value: 0x1000,
            buffer_length: 19,
            indicator: 0,
            column_size: 10,
            decimal_digits: 2,
            source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
            source_scale: 0,
        },
    )
    .expect("bind parameter");

    // No override: the host default precision and scale.
    let bindings = apd.bound_parameters();
    assert_eq!(
        bindings[0].1.source_precision,
        NUMERIC_SOURCE_PRECISION_DEFAULT
    );
    assert_eq!(bindings[0].1.source_scale, 0);

    // An effective precision/scale override is threaded into the snapshot.
    // Both are type-attribute trigger fields, so the write clears the
    // parameter's data pointer; rebinding keeps the overrides and makes
    // the parameter usable again.
    apd.set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(38))
        .expect("precision");
    apd.set_field(1, SQL_DESC_SCALE, DescriptorFieldValue::Integer(2))
        .expect("scale");
    assert!(apd.bound_parameters().is_empty());
    apd.bind_parameter(
        1,
        super::ParameterBinding {
            value_type: crate::odbc::convert::types::SQL_C_NUMERIC,
            parameter_type: crate::odbc::convert::types::SQL_NUMERIC,
            parameter_kind: 1,
            value: 0x1000,
            buffer_length: 19,
            indicator: 0,
            column_size: 10,
            decimal_digits: 2,
            source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
            source_scale: 0,
        },
    )
    .expect("rebind parameter");
    let bindings = apd.bound_parameters();
    assert_eq!(bindings[0].1.source_precision, 38);
    assert_eq!(bindings[0].1.source_scale, 2);

    // 0 is the C API's unset value for both fields.
    apd.set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(0))
        .expect("precision");
    apd.set_field(1, SQL_DESC_SCALE, DescriptorFieldValue::Integer(0))
        .expect("scale");
    apd.bind_parameter(
        1,
        super::ParameterBinding {
            value_type: crate::odbc::convert::types::SQL_C_NUMERIC,
            parameter_type: crate::odbc::convert::types::SQL_NUMERIC,
            parameter_kind: 1,
            value: 0x1000,
            buffer_length: 19,
            indicator: 0,
            column_size: 10,
            decimal_digits: 2,
            source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
            source_scale: 0,
        },
    )
    .expect("rebind parameter");
    let bindings = apd.bound_parameters();
    assert_eq!(
        bindings[0].1.source_precision,
        NUMERIC_SOURCE_PRECISION_DEFAULT
    );
    assert_eq!(bindings[0].1.source_scale, 0);
}

#[test]
fn materializing_metadata_records_clears_application_bindings() {
    let descriptor = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
    let binding = super::ColumnBinding {
        target_type: 1,
        target_value: 0x1000,
        buffer_length: 64,
        indicator: 0,
        octet_length: 0,
    };
    descriptor.bind_column(2, binding).expect("bind column 2");

    descriptor.materialize(&[integer()]).expect("materialize");
    assert_eq!(descriptor.record_count(), 1);
    assert_eq!(
        descriptor.record(1).expect("column 1").binding,
        RecordBinding::None
    );
}
