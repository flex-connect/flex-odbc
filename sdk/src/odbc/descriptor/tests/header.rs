use super::*;

#[test]
fn rows_processed_pointer_defaults_to_null_for_implementation_descriptors() {
    // The reference types SQL_DESC_ROWS_PROCESSED_PTR as SQLULEN * with a
    // null-pointer default on both the IRD and IPD, so an unset header
    // reads back as the null pointer rather than an undefined field.
    for kind in [DescriptorKind::Ird, DescriptorKind::Ipd] {
        let descriptor = Descriptor::implicit(kind, StmtId::from(1));
        assert_eq!(
            descriptor.header_pointer(SQL_DESC_ROWS_PROCESSED_PTR),
            Some(0)
        );
    }
}

#[test]
fn ipd_rows_processed_pointer_ignores_rec_number_zero() {
    // The reference says RecNumber is ignored for header fields, so setting
    // the IPD's rows-processed pointer at record 0 succeeds and reads back.
    let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
    assert_eq!(
        ipd.set_field(
            0,
            SQL_DESC_ROWS_PROCESSED_PTR,
            DescriptorFieldValue::Pointer(0x2000)
        ),
        Ok(())
    );
    assert_eq!(
        ipd.header_pointer(SQL_DESC_ROWS_PROCESSED_PTR),
        Some(0x2000)
    );
    // A header write does not grow the record count.
    assert_eq!(ipd.record_count(), 0);
}

#[test]
fn bind_type_header_defaults_and_round_trips() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
    assert_eq!(ard.bind_type(), 0);
    assert_eq!(ard.header_numeric(SQL_DESC_BIND_TYPE), Some(0));
    ard.set_bind_type(8);
    assert_eq!(ard.bind_type(), 8);
    assert_eq!(ard.header_numeric(SQL_DESC_BIND_TYPE), Some(8));
}

#[test]
fn bind_offset_ptr_header_defaults_and_round_trips() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
    assert_eq!(ard.bind_offset_ptr(), 0);
    assert_eq!(ard.header_pointer(SQL_DESC_BIND_OFFSET_PTR), Some(0));
    ard.set_bind_offset_ptr(0x2000);
    assert_eq!(ard.bind_offset_ptr(), 0x2000);
    assert_eq!(ard.header_pointer(SQL_DESC_BIND_OFFSET_PTR), Some(0x2000));
    ard.set_bind_offset_ptr(0);
    assert_eq!(ard.bind_offset_ptr(), 0);
}

#[test]
fn set_stmt_attr_and_desc_field_share_the_bind_header() {
    // The statement-attribute helpers and the descriptor-field API write
    // and read one ARD header. `SQL_ATTR_APP_ROW_DESC` stays HYC00 for an
    // explicit assignment, so this is an internal cross-check only.
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));

    crate::odbc::attributes::set_row_bind_type(&ard, 8).expect("row bind type");
    crate::odbc::attributes::set_row_bind_offset_ptr(&ard, 0x2000);
    assert_eq!(ard.header_numeric(SQL_DESC_BIND_TYPE), Some(8));
    assert_eq!(ard.header_pointer(SQL_DESC_BIND_OFFSET_PTR), Some(0x2000));

    ard.set_field(0, SQL_DESC_BIND_TYPE, DescriptorFieldValue::Integer(16))
        .expect("descriptor bind type");
    ard.set_field(
        0,
        SQL_DESC_BIND_OFFSET_PTR,
        DescriptorFieldValue::Pointer(0x3000),
    )
    .expect("descriptor bind offset");
    assert_eq!(ard.bind_type(), 16);
    assert_eq!(ard.bind_offset_ptr(), 0x3000);
}

#[test]
fn array_size_header_defaults_and_round_trips() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
    assert_eq!(ard.array_size(), 1);
    assert_eq!(ard.header_numeric(SQL_DESC_ARRAY_SIZE), Some(1));
    ard.set_array_size(4);
    assert_eq!(ard.array_size(), 4);
    assert_eq!(ard.header_numeric(SQL_DESC_ARRAY_SIZE), Some(4));
}

#[test]
fn header_snapshot_reads_the_three_fetch_fields() {
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
    ard.set_array_size(4);
    ard.set_bind_type(16);
    ard.set_bind_offset_ptr(0x3000);

    assert_eq!(
        ard.header_snapshot(),
        HeaderSnapshot {
            array_size: 4,
            bind_type: 16,
            bind_offset_ptr: 0x3000,
        }
    );

    // The snapshot reflects a later change.
    ard.set_array_size(2);
    assert_eq!(ard.header_snapshot().array_size, 2);
}

#[test]
fn ird_pointer_headers_default_to_null_and_round_trip() {
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
    assert_eq!(ird.array_status_ptr(), 0);
    assert_eq!(ird.rows_processed_ptr(), 0);
    assert_eq!(ird.header_pointer(SQL_DESC_ARRAY_STATUS_PTR), Some(0));
    assert_eq!(ird.header_pointer(SQL_DESC_ROWS_PROCESSED_PTR), Some(0));
    ird.set_array_status_ptr(0x1000);
    ird.set_rows_processed_ptr(0x2000);
    assert_eq!(ird.array_status_ptr(), 0x1000);
    assert_eq!(ird.rows_processed_ptr(), 0x2000);
    assert_eq!(ird.header_pointer(SQL_DESC_ARRAY_STATUS_PTR), Some(0x1000));
    assert_eq!(
        ird.header_pointer(SQL_DESC_ROWS_PROCESSED_PTR),
        Some(0x2000)
    );
    ird.set_array_status_ptr(0);
    ird.set_rows_processed_ptr(0);
    assert_eq!(ird.array_status_ptr(), 0);
    assert_eq!(ird.rows_processed_ptr(), 0);
}

#[test]
fn set_stmt_attr_and_desc_field_share_the_block_headers() {
    // The statement attributes and `SQLSetDescField`/`SQLGetDescField` use
    // one ARD array-size header and the IRD's two pointer headers.
    let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
    let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));

    crate::odbc::attributes::set_row_array_size(&ard, 4).expect("row array size");
    crate::odbc::attributes::set_row_status_ptr(&ird, 0x1000);
    crate::odbc::attributes::set_rows_fetched_ptr(&ird, 0x2000);
    assert_eq!(ard.header_numeric(SQL_DESC_ARRAY_SIZE), Some(4));
    assert_eq!(ird.header_pointer(SQL_DESC_ARRAY_STATUS_PTR), Some(0x1000));
    assert_eq!(
        ird.header_pointer(SQL_DESC_ROWS_PROCESSED_PTR),
        Some(0x2000)
    );

    ard.set_field(0, SQL_DESC_ARRAY_SIZE, DescriptorFieldValue::Integer(8))
        .expect("descriptor array size");
    ird.set_field(
        0,
        SQL_DESC_ARRAY_STATUS_PTR,
        DescriptorFieldValue::Pointer(0x3000),
    )
    .expect("descriptor array status");
    ird.set_field(
        0,
        SQL_DESC_ROWS_PROCESSED_PTR,
        DescriptorFieldValue::Pointer(0x4000),
    )
    .expect("descriptor rows processed");
    assert_eq!(ard.array_size(), 8);
    assert_eq!(ird.array_status_ptr(), 0x3000);
    assert_eq!(ird.rows_processed_ptr(), 0x4000);
}

#[test]
fn array_size_rejects_values_above_the_host_cap() {
    let descriptor = explicit_desc(1);
    descriptor
        .set_field(0, SQL_DESC_ARRAY_SIZE, DescriptorFieldValue::Integer(65535))
        .expect("array size at the host cap");
    assert_eq!(descriptor.array_size(), 65535);
    let rejected =
        descriptor.set_field(0, SQL_DESC_ARRAY_SIZE, DescriptorFieldValue::Integer(65536));
    assert_eq!(rejected, Err(DescriptorSetError::InvalidValue));
    assert_eq!(rejected.expect_err("above-cap write").sql_state(), "HY092");
    assert_eq!(descriptor.array_size(), 65535);
}
