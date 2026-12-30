//! Descriptor domain objects.
//!
//! ODBC keeps four implicit descriptors on every statement (ARD, APD, IRD,
//! IPD) and lets an application allocate explicit connection-scoped
//! descriptors. This foundation stores descriptor records and their
//! per-descriptor diagnostics; the field, binding, and attribute APIs arrive
//! later.
//!
//! One record is one column of the descriptor. A record always carries the
//! column metadata the descriptor derives its fields from, and an
//! application-buffer descriptor (ARD/APD) additionally stores the
//! application's binding fields (`DATA_PTR`, `INDICATOR_PTR`, `OCTET_LENGTH_PTR`,
//! bound C type, buffer length) in the same record. `SQLBindCol` writes an ARD
//! record; `SQLBindParameter` will write an APD record the same way.
//!
//! The IRD is materialized from the result metadata when a result set is
//! installed; ARD, APD, and IPD start empty. The descriptor fields the wire
//! does not carry (`TYPE_NAME`, `DISPLAY_SIZE`, `OCTET_LENGTH`, and the
//! unsigned/updatable information) are derived from the column's SQL type,
//! size, and scale when a metadata function reads a record.

use crate::odbc::domain::Column;
use crate::odbc::sql_types::{
    SQL_BIGINT, SQL_BINARY, SQL_BIT, SQL_C_DEFAULT, SQL_C_SBIGINT, SQL_C_SLONG, SQL_C_SSHORT,
    SQL_C_STINYINT, SQL_C_UBIGINT, SQL_C_ULONG, SQL_C_USHORT, SQL_C_UTINYINT, SQL_CHAR,
    SQL_CODE_DATE, SQL_CODE_TIME, SQL_CODE_TIMESTAMP, SQL_DATE, SQL_DATETIME, SQL_DECIMAL,
    SQL_DOUBLE, SQL_FLOAT, SQL_INTEGER, SQL_INTERVAL_DAY_TO_SECOND, SQL_INTERVAL_HOUR_TO_SECOND,
    SQL_INTERVAL_MINUTE_TO_SECOND, SQL_INTERVAL_SECOND, SQL_INTERVAL_YEAR, SQL_LONGVARBINARY,
    SQL_LONGVARCHAR, SQL_NUMERIC, SQL_REAL, SQL_SMALLINT, SQL_TIME, SQL_TIMESTAMP, SQL_TINYINT,
    SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_VARBINARY, SQL_VARCHAR, SQL_WCHAR,
    SQL_WLONGVARCHAR, SQL_WVARCHAR, descriptor_c_type_size,
};
use crate::odbc::{
    SQL_COLUMN_LENGTH, SQL_COLUMN_PRECISION, SQL_COLUMN_SCALE, SQL_DESC_ALLOC_TYPE,
    SQL_DESC_ARRAY_SIZE, SQL_DESC_ARRAY_STATUS_PTR, SQL_DESC_AUTO_UNIQUE_VALUE,
    SQL_DESC_BASE_COLUMN_NAME, SQL_DESC_BASE_TABLE_NAME, SQL_DESC_BIND_OFFSET_PTR,
    SQL_DESC_BIND_TYPE, SQL_DESC_CASE_SENSITIVE, SQL_DESC_CATALOG_NAME, SQL_DESC_CONCISE_TYPE,
    SQL_DESC_COUNT, SQL_DESC_DATA_PTR, SQL_DESC_DATETIME_INTERVAL_CODE,
    SQL_DESC_DATETIME_INTERVAL_PRECISION, SQL_DESC_DISPLAY_SIZE, SQL_DESC_FIXED_PREC_SCALE,
    SQL_DESC_INDICATOR_PTR, SQL_DESC_LABEL, SQL_DESC_LENGTH, SQL_DESC_LITERAL_PREFIX,
    SQL_DESC_LITERAL_SUFFIX, SQL_DESC_LOCAL_TYPE_NAME, SQL_DESC_NAME, SQL_DESC_NULLABLE,
    SQL_DESC_NUM_PREC_RADIX, SQL_DESC_OCTET_LENGTH, SQL_DESC_OCTET_LENGTH_PTR,
    SQL_DESC_PARAMETER_TYPE, SQL_DESC_PRECISION, SQL_DESC_ROWS_PROCESSED_PTR, SQL_DESC_SCALE,
    SQL_DESC_SCHEMA_NAME, SQL_DESC_SEARCHABLE, SQL_DESC_TABLE_NAME, SQL_DESC_TYPE,
    SQL_DESC_TYPE_NAME, SQL_DESC_UNNAMED, SQL_DESC_UNSIGNED, SQL_DESC_UPDATABLE, SQL_NO_NULLS,
    SQL_NULLABLE, SQL_NULLABLE_UNKNOWN, SQLLEN, SQLSMALLINT, SQLUSMALLINT,
};
mod binding;
pub(crate) mod field;
pub(crate) mod record;

pub use binding::*;
pub use field::*;
pub use record::*;

pub(crate) use crate::odbc::binding::ColumnFamily;
pub use crate::odbc::binding::{NUMERIC_SOURCE_PRECISION_DEFAULT, RowsProcessedWidth};
pub use crate::odbc_types::MAX_IDENTIFIER_LEN;

/// The role a descriptor plays. Only the four implicit statement descriptors
/// have a role; an explicitly allocated descriptor is assigned one when it is
/// bound to a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescriptorKind {
    /// Application row descriptor.
    Ard,
    /// Application parameter descriptor.
    Apd,
    /// Implementation row descriptor.
    Ird,
    /// Implementation parameter descriptor.
    Ipd,
}

/// Whether a descriptor is one of the four implicit statement descriptors or
/// an explicitly allocated descriptor whose role is assigned when it is bound
/// to a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescriptorRole {
    /// An implicit statement descriptor with its fixed role.
    Implicit(DescriptorKind),
    /// An explicitly allocated descriptor with no fixed role.
    Explicit,
}

/// The three ARD header fields a fetch needs, read under one lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeaderSnapshot {
    pub array_size: SQLLEN,
    pub bind_type: SQLLEN,
    pub bind_offset_ptr: usize,
}

#[cfg(test)]
mod tests;
