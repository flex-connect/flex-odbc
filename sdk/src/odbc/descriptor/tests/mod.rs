use crate::odbc::domain::{Column, ColumnDetail};

use super::column_nullability;
use super::{
    ColumnBinding, DescriptorFieldValue, DescriptorFieldValueKind, DescriptorKind,
    DescriptorSetError, HeaderSnapshot, MAX_IDENTIFIER_LEN, MaterializeError,
    NUMERIC_SOURCE_PRECISION_DEFAULT, ParameterBinding, RecordBinding, SQL_INTERVAL_TYPE_CODE,
    SQL_INTERVAL_YEAR, SQL_TYPE_TIMESTAMP, set_field_value_kind,
};
use crate::odbc::convert::types::{
    SQL_BIGINT, SQL_BINARY, SQL_BIT, SQL_C_BINARY, SQL_C_BIT, SQL_C_CHAR, SQL_C_DEFAULT,
    SQL_C_NUMERIC, SQL_C_SLONG, SQL_C_TYPE_DATE, SQL_C_TYPE_TIMESTAMP, SQL_C_ULONG, SQL_CHAR,
    SQL_CODE_DATE, SQL_CODE_TIME, SQL_CODE_TIMESTAMP, SQL_DATE, SQL_DATETIME, SQL_DECIMAL,
    SQL_DOUBLE, SQL_FLOAT, SQL_GUID, SQL_INTEGER, SQL_INTERVAL_DAY_TO_SECOND,
    SQL_INTERVAL_HOUR_TO_SECOND, SQL_INTERVAL_MINUTE_TO_SECOND, SQL_INTERVAL_MONTH,
    SQL_INTERVAL_SECOND, SQL_LONGVARBINARY, SQL_LONGVARCHAR, SQL_NUMERIC, SQL_REAL, SQL_SMALLINT,
    SQL_TIME, SQL_TIMESTAMP, SQL_TINYINT, SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_VARBINARY, SQL_VARCHAR,
    SQL_WCHAR, SQL_WLONGVARCHAR, SQL_WVARCHAR,
};
use crate::odbc::handles::{Connection, Descriptor, DescriptorParent, StmtId};
use crate::odbc::result_set::BookmarkMode;
use crate::odbc::*;
fn explicit_desc(token: usize) -> Descriptor {
    Descriptor::explicit(Connection::for_test(token))
}

fn record_for(column: Column) -> super::DescriptorRecord {
    super::DescriptorRecord::metadata(column)
}

fn integer() -> Column {
    Column {
        name: "customer_id".to_owned(),
        type_code: 4,
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
        nullability: None,
        detail: None,
    }
}
fn detail_record(type_code: i32, detail: Option<ColumnDetail>) -> super::DescriptorRecord {
    record_for(Column {
        name: "c".to_owned(),
        type_code,
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
        nullability: None,
        detail,
    })
}

const NUMERIC_DETAIL_FIELDS: [SQLUSMALLINT; 7] = [
    SQL_DESC_UPDATABLE,
    SQL_DESC_SEARCHABLE,
    SQL_DESC_CASE_SENSITIVE,
    SQL_DESC_AUTO_UNIQUE_VALUE,
    SQL_DESC_FIXED_PREC_SCALE,
    SQL_DESC_UNSIGNED,
    SQL_DESC_NUM_PREC_RADIX,
];
const CHARACTER_DETAIL_FIELDS: [SQLUSMALLINT; 7] = [
    SQL_DESC_TYPE_NAME,
    SQL_DESC_LOCAL_TYPE_NAME,
    SQL_DESC_CATALOG_NAME,
    SQL_DESC_SCHEMA_NAME,
    SQL_DESC_TABLE_NAME,
    SQL_DESC_BASE_TABLE_NAME,
    SQL_DESC_BASE_COLUMN_NAME,
];
fn parameter_binding(
    parameter_type: SQLSMALLINT,
    column_size: SQLLEN,
    decimal_digits: SQLLEN,
) -> ParameterBinding {
    ParameterBinding {
        value_type: SQL_C_CHAR,
        parameter_type,
        parameter_kind: SQL_PARAM_INPUT,
        value: 0x1000,
        buffer_length: 64,
        indicator: 0,
        column_size,
        decimal_digits,
        source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
        source_scale: 0,
    }
}

mod bindings;
mod copy;
mod fields;
mod header;
mod materialize;
mod records;
