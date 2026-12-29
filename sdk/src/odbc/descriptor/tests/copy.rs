use super::*;

#[test]
fn copy_replaces_the_target_fields_but_keeps_its_allocation_type() {
    let source = explicit_desc(1);
    source
        .set_field(0, SQL_DESC_COUNT, DescriptorFieldValue::Integer(2))
        .expect("count");
    source
        .set_field(0, SQL_DESC_ARRAY_SIZE, DescriptorFieldValue::Integer(4))
        .expect("array size");
    source
        .set_field(
            0,
            SQL_DESC_BIND_OFFSET_PTR,
            DescriptorFieldValue::Pointer(0x2000),
        )
        .expect("bind offset");
    source
        .set_field(1, SQL_DESC_CONCISE_TYPE, DescriptorFieldValue::Integer(1))
        .expect("concise type");
    source
        .set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(32))
        .expect("octet length");
    source
        .set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000))
        .expect("data pointer");

    let target = explicit_desc(2);
    target
        .set_field(0, SQL_DESC_ARRAY_SIZE, DescriptorFieldValue::Integer(7))
        .expect("target array size");
    target
        .set_field(1, SQL_DESC_CONCISE_TYPE, DescriptorFieldValue::Integer(-16))
        .expect("target concise type");

    target.copy_from(&source).expect("copy");

    assert_eq!(target.alloc_type(), SQL_DESC_ALLOC_USER);
    assert_eq!(target.record_count(), 2);
    assert_eq!(target.header_numeric(SQL_DESC_ARRAY_SIZE), Some(4));
    assert_eq!(
        target.header_pointer(SQL_DESC_BIND_OFFSET_PTR),
        Some(0x2000)
    );
    let record = target.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
        Some(1)
    );
    assert_eq!(
        record.descriptor_numeric(None, SQL_DESC_OCTET_LENGTH),
        Some(32)
    );
    assert_eq!(
        record.descriptor_pointer(None, SQL_DESC_DATA_PTR),
        Some(0x1000)
    );
}

#[test]
fn copying_an_ard_binding_into_an_apd_exposes_the_ard_fields() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(7));
    ard.bind_column(
        1,
        ColumnBinding {
            target_type: 1,
            target_value: 0x1000,
            buffer_length: 32,
            indicator: 0x2000,
            octet_length: 0x2000,
        },
    )
    .expect("bind column");
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(8));

    apd.copy_from(&ard).expect("copy");

    assert_eq!(apd.kind(), Some(DescriptorKind::Apd));
    assert_eq!(apd.record_count(), 1);
    let record = apd.record(1).expect("record 1");
    let kind = Some(DescriptorKind::Apd);
    assert_eq!(
        record.descriptor_numeric(kind, SQL_DESC_CONCISE_TYPE),
        Some(1)
    );
    assert_eq!(record.descriptor_numeric(kind, SQL_DESC_TYPE), Some(1));
    assert_eq!(
        record.descriptor_numeric(kind, SQL_DESC_OCTET_LENGTH),
        Some(32)
    );
    assert_eq!(
        record.descriptor_pointer(kind, SQL_DESC_DATA_PTR),
        Some(0x1000)
    );
    assert_eq!(
        record.descriptor_pointer(kind, SQL_DESC_INDICATOR_PTR),
        Some(0x2000)
    );
    assert_eq!(
        record.descriptor_pointer(kind, SQL_DESC_OCTET_LENGTH_PTR),
        Some(0x2000)
    );
    // The copied binding is executable, with the SQL side defaulted from
    // the copied `SQL_DESC_TYPE` and the input kind.
    assert_eq!(
        apd.bound_parameters(),
        vec![(
            1,
            ParameterBinding {
                value_type: 1,
                parameter_type: 1,
                parameter_kind: SQL_PARAM_INPUT,
                value: 0x1000,
                buffer_length: 32,
                indicator: 0x2000,
                column_size: 0,
                decimal_digits: 0,
                source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
                source_scale: 0,
            },
        )]
    );
}

#[test]
fn copying_an_ard_binding_into_an_apd_materializes_an_executable_parameter() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(7));
    ard.bind_column(
        1,
        ColumnBinding {
            target_type: SQL_C_SLONG,
            target_value: 0x1000,
            buffer_length: 4,
            indicator: 0x2000,
            octet_length: 0x2000,
        },
    )
    .expect("bind column");
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(8));

    apd.copy_from(&ard).expect("copy");

    // The C side comes from the copied record; the SQL side defaults to the
    // copied effective `SQL_DESC_TYPE` (`SQL_C_SLONG` here) with
    // `SQL_PARAM_INPUT` and a zero size/scale.
    assert_eq!(
        apd.bound_parameters(),
        vec![(
            1,
            ParameterBinding {
                value_type: SQL_C_SLONG,
                parameter_type: SQL_C_SLONG,
                parameter_kind: SQL_PARAM_INPUT,
                value: 0x1000,
                buffer_length: 4,
                indicator: 0x2000,
                column_size: 0,
                decimal_digits: 0,
                source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
                source_scale: 0,
            },
        )]
    );
}

#[test]
fn copying_an_ard_binding_with_a_null_indicator_materializes_nothing() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(7));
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
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(8));

    apd.copy_from(&ard).expect("copy");

    assert!(apd.bound_parameters().is_empty());
    // The field copy still happens: the APD reads the copied pointer.
    assert_eq!(
        apd.record(1)
            .expect("record 1")
            .descriptor_pointer(Some(DescriptorKind::Apd), SQL_DESC_DATA_PTR),
        Some(0x1000)
    );
}

#[test]
fn copying_an_ard_binding_onto_a_bound_apd_retains_the_sql_side() {
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(8));
    apd.bind_parameter(
        1,
        ParameterBinding {
            value_type: SQL_C_CHAR,
            parameter_type: SQL_INTEGER,
            parameter_kind: SQL_PARAM_INPUT,
            value: 0x9000,
            buffer_length: 8,
            indicator: 0x9100,
            column_size: 10,
            decimal_digits: 0,
            source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
            source_scale: 0,
        },
    )
    .expect("bind parameter");
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(7));
    ard.bind_column(
        1,
        ColumnBinding {
            target_type: SQL_C_SLONG,
            target_value: 0x1000,
            buffer_length: 4,
            indicator: 0x2000,
            octet_length: 0x2000,
        },
    )
    .expect("bind column");

    apd.copy_from(&ard).expect("copy");

    // The APD record's C side is the copied ARD binding; the SQL side is
    // the pre-copy `SQLBindParameter` state (type, kind, size, scale).
    assert_eq!(
        apd.bound_parameters(),
        vec![(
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
        )]
    );
}

#[test]
fn copying_an_ard_fixed_binding_with_zero_buffer_length_succeeds() {
    // `SQLBindCol(SQL_C_SLONG, ..., 0)` is a legal binding: the effective
    // `SQL_DESC_OCTET_LENGTH` is the C type's fixed size, not the ignored
    // `BufferLength`, so copying it into an APD passes the target check.
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(7));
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
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(8));

    apd.copy_from(&ard).expect("copy");

    let record = apd.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Apd), SQL_DESC_OCTET_LENGTH),
        Some(4)
    );
}

#[test]
fn copying_an_apd_data_ptr_record_into_an_ipd_is_inconsistent() {
    // `SQL_C_SLONG` (-16) is a valid C type but not an SQL type, so the
    // copy into an IPD fails the target consistency check.
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(7));
    apd.set_field(
        1,
        SQL_DESC_CONCISE_TYPE,
        DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
    )
    .expect("type");
    apd.set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(4))
        .expect("length");
    apd.set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000))
        .expect("data pointer");

    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(8));
    assert_eq!(
        ipd.copy_from(&apd),
        Err(DescriptorSetError::InconsistentData)
    );
}

#[test]
fn copying_a_consistent_cross_kind_data_ptr_record_succeeds() {
    // `SQL_C_BIT` (-7) is also `SQL_BIT`, with a one-byte fixed size in
    // both roles, so the APD-to-IPD copy passes the target check.
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(7));
    apd.set_field(
        1,
        SQL_DESC_CONCISE_TYPE,
        DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_BIT)),
    )
    .expect("type");
    apd.set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(1))
        .expect("length");
    apd.set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000))
        .expect("data pointer");

    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(8));
    assert_eq!(ipd.copy_from(&apd), Ok(()));
    let record = ipd.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Ipd), SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_C_BIT))
    );
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Ipd), SQL_DESC_OCTET_LENGTH),
        Some(1)
    );
    assert_eq!(ipd.alloc_type(), SQL_DESC_ALLOC_AUTO);
}

#[test]
fn copying_a_record_without_a_data_ptr_runs_no_check() {
    // No source `SQL_DESC_DATA_PTR` means no target consistency check, so
    // the invalid-as-SQL-type record is copied unvalidated into the IPD.
    let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(7));
    apd.set_field(
        1,
        SQL_DESC_CONCISE_TYPE,
        DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
    )
    .expect("type");

    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(8));
    assert_eq!(ipd.copy_from(&apd), Ok(()));
    let record = ipd.record(1).expect("record 1");
    assert_eq!(
        record.descriptor_numeric(Some(DescriptorKind::Ipd), SQL_DESC_CONCISE_TYPE),
        Some(SQLLEN::from(SQL_C_SLONG))
    );
}

#[test]
fn copying_a_data_ptr_record_with_a_mismatched_length_is_inconsistent() {
    // An implicit ARD binding cannot present a mismatched length because
    // `BufferLength` is ignored for a fixed-size target. An explicit record
    // can: the data-pointer check runs only on the DATA_PTR write, so a
    // later type/length write leaves the record inconsistent.
    let source = explicit_desc(3);
    source
        .set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000))
        .expect("data pointer");
    source
        .set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
        )
        .expect("type");
    source
        .set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(8))
        .expect("length");
    let target = explicit_desc(4);
    assert_eq!(
        target.copy_from(&source),
        Err(DescriptorSetError::InconsistentData)
    );
}
