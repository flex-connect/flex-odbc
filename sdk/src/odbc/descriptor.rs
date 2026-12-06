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

use std::sync::Mutex;

use flex_odbc_proto::Column;

use crate::odbc::convert::types::{
    SQL_BIGINT, SQL_BINARY, SQL_BIT, SQL_CHAR, SQL_DATETIME, SQL_DECIMAL, SQL_DOUBLE, SQL_FLOAT,
    SQL_INTEGER, SQL_LONGVARBINARY, SQL_LONGVARCHAR, SQL_NUMERIC, SQL_REAL, SQL_SMALLINT,
    SQL_TINYINT, SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_VARBINARY, SQL_VARCHAR,
    SQL_WCHAR, SQL_WLONGVARCHAR, SQL_WVARCHAR, c_type_size,
};
use crate::odbc::diag::DiagSink;
use crate::odbc::handles::lock;
use crate::odbc::{
    SQL_COLUMN_LENGTH, SQL_COLUMN_PRECISION, SQL_COLUMN_SCALE, SQL_DESC_ALLOC_AUTO,
    SQL_DESC_ALLOC_TYPE, SQL_DESC_ALLOC_USER, SQL_DESC_ARRAY_SIZE, SQL_DESC_ARRAY_STATUS_PTR,
    SQL_DESC_AUTO_UNIQUE_VALUE, SQL_DESC_BASE_COLUMN_NAME, SQL_DESC_BASE_TABLE_NAME,
    SQL_DESC_BIND_OFFSET_PTR, SQL_DESC_BIND_TYPE, SQL_DESC_CASE_SENSITIVE, SQL_DESC_CATALOG_NAME,
    SQL_DESC_CONCISE_TYPE, SQL_DESC_COUNT, SQL_DESC_DATA_PTR, SQL_DESC_DISPLAY_SIZE,
    SQL_DESC_FIXED_PREC_SCALE, SQL_DESC_INDICATOR_PTR, SQL_DESC_LABEL, SQL_DESC_LENGTH,
    SQL_DESC_LITERAL_PREFIX, SQL_DESC_LITERAL_SUFFIX, SQL_DESC_LOCAL_TYPE_NAME, SQL_DESC_NAME,
    SQL_DESC_NULLABLE, SQL_DESC_NUM_PREC_RADIX, SQL_DESC_OCTET_LENGTH, SQL_DESC_OCTET_LENGTH_PTR,
    SQL_DESC_PARAMETER_TYPE, SQL_DESC_PRECISION, SQL_DESC_ROWS_PROCESSED_PTR, SQL_DESC_SCALE,
    SQL_DESC_SCHEMA_NAME, SQL_DESC_SEARCHABLE, SQL_DESC_TABLE_NAME, SQL_DESC_TYPE,
    SQL_DESC_TYPE_NAME, SQL_DESC_UNNAMED, SQL_DESC_UNSIGNED, SQL_DESC_UPDATABLE, SQL_NULLABLE,
    SQLLEN, SQLSMALLINT, SQLUSMALLINT,
};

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

/// One descriptor record. The wire `Column` payload is the metadata source;
/// the derived descriptor fields are computed from it on demand. A record for
/// an application-buffer descriptor also carries the binding the application
/// supplied, so the descriptor is the single store for both column metadata
/// and application buffers.
#[derive(Debug, Clone)]
pub struct DescriptorRecord {
    pub column: Column,
    /// The ARD application-buffer binding for this column, when one exists.
    /// The IRD never sets this; the ARD sets it through `bind_column`.
    pub binding: Option<ColumnBinding>,
    /// The APD parameter binding for this parameter, when one exists. The IRD,
    /// IPD, and ARD never set this; the APD sets it through `bind_parameter`.
    pub parameter: Option<ParameterBinding>,
}

impl DescriptorRecord {
    /// A record with no application binding (the IRD's shape).
    pub fn metadata(column: Column) -> Self {
        Self {
            column,
            binding: None,
            parameter: None,
        }
    }
}

/// One application-buffer binding on the ARD. The application's addresses are
/// stored as `usize` so the descriptor stays `Send + Sync`; they are converted
/// back to pointers only where the bound buffers are written.
///
/// These are the record fields `SQLGetDescField`/`SQLSetDescField` will expose:
/// `SQL_DESC_DATA_PTR`, `SQL_DESC_INDICATOR_PTR`, `SQL_DESC_OCTET_LENGTH_PTR`,
/// and the bound `SQL_DESC_CONCISE_TYPE`/`SQL_DESC_OCTET_LENGTH`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnBinding {
    /// The C target type the application requested for `SQLFetch`.
    pub target_type: SQLSMALLINT,
    /// The application data buffer address. A null target unbinds instead of
    /// storing a binding, so this is never zero for a bound column.
    pub target_value: usize,
    /// `BufferLength` in bytes; ignored for fixed-size targets.
    pub buffer_length: SQLLEN,
    /// The `StrLen_or_IndPtr` address, or zero when the application supplied
    /// no indicator pointer.
    pub indicator: usize,
}

/// One application-buffer binding on the APD (`SQLBindParameter`). It keeps the
/// input buffer and its length, the output buffer the driver may fill, the
/// parameter's C and SQL types, and the descriptor fields the reference assigns
/// from the call's arguments. The addresses are `usize` so the descriptor stays
/// `Send + Sync`; they are converted back only where the buffers are read or
/// written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParameterBinding {
    /// `SQL_DESC_CONCISE_TYPE` of the APD record (`ValueType`).
    pub value_type: SQLSMALLINT,
    /// `SQL_DESC_CONCISE_TYPE` of the IPD record (`ParameterType`).
    pub parameter_type: SQLSMALLINT,
    /// `SQL_DESC_PARAMETER_TYPE`: `SQL_PARAM_INPUT`, `OUTPUT`, or
    /// `INPUT_OUTPUT`.
    pub parameter_kind: SQLSMALLINT,
    /// The input/output buffer (`ParameterValuePtr`).
    pub value: usize,
    /// `BufferLength` (the C buffer's capacity).
    pub buffer_length: SQLLEN,
    /// The input length / output indicator pointer (`StrLen_or_IndPtr`).
    pub indicator: usize,
    /// `ColumnSize`: the SQL column size / precision.
    pub column_size: SQLLEN,
    /// `DecimalDigits`: the scale.
    pub decimal_digits: SQLLEN,
}

/// The SQL type families the descriptor-field derivation distinguishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColumnFamily {
    NarrowCharacter,
    WideCharacter,
    ExactNumeric,
    ApproximateNumeric,
    Bit,
    DateTime,
    Binary,
    Other,
}

impl ColumnFamily {
    fn of(type_code: SQLSMALLINT) -> Self {
        match type_code {
            SQL_CHAR | SQL_VARCHAR | SQL_LONGVARCHAR => Self::NarrowCharacter,
            SQL_WCHAR | SQL_WVARCHAR | SQL_WLONGVARCHAR => Self::WideCharacter,
            SQL_NUMERIC | SQL_DECIMAL | SQL_INTEGER | SQL_SMALLINT | SQL_TINYINT | SQL_BIGINT => {
                Self::ExactNumeric
            }
            SQL_FLOAT | SQL_REAL | SQL_DOUBLE => Self::ApproximateNumeric,
            SQL_BIT => Self::Bit,
            SQL_TYPE_DATE | SQL_TYPE_TIME | SQL_TYPE_TIMESTAMP => Self::DateTime,
            SQL_BINARY | SQL_VARBINARY | SQL_LONGVARBINARY => Self::Binary,
            _ => Self::Other,
        }
    }

    fn is_character(self) -> bool {
        matches!(self, Self::NarrowCharacter | Self::WideCharacter)
    }
}

impl DescriptorRecord {
    /// Attach an application binding to this record. `SQLBindCol` and
    /// `SQLBindParameter` write the binding into the descriptor record so the
    /// ARD/APD record is the single store for a bound column.
    pub fn with_binding(mut self, binding: ColumnBinding) -> Self {
        self.binding = Some(binding);
        self
    }

    /// The numeric `SQL_DESC_*` field value, or `None` when `field` is not a
    /// numeric descriptor field. `SQL_DESC_COUNT` is a header field on the
    /// descriptor, not a record field.
    pub fn numeric_attribute(&self, field: SQLUSMALLINT) -> Option<SQLLEN> {
        let type_code = concise_type(self.column.type_code);
        let family = ColumnFamily::of(type_code);
        Some(match field {
            SQL_DESC_CONCISE_TYPE => SQLLEN::from(type_code),
            // Date, time, and timestamp report the SQL_DATETIME family.
            SQL_DESC_TYPE => {
                if family == ColumnFamily::DateTime {
                    SQLLEN::from(SQL_DATETIME)
                } else {
                    SQLLEN::from(type_code)
                }
            }
            SQL_DESC_NULLABLE => {
                if self.column.nullable {
                    SQLLEN::from(SQL_NULLABLE)
                } else {
                    0
                }
            }
            SQL_DESC_PRECISION => self.precision(type_code, family),
            SQL_COLUMN_PRECISION => self.column_precision(type_code, family),
            SQL_DESC_SCALE | SQL_COLUMN_SCALE => self.scale(type_code),
            SQL_DESC_LENGTH => self.length(type_code, family),
            SQL_COLUMN_LENGTH | SQL_DESC_OCTET_LENGTH => self.octet_length(type_code, family),
            SQL_DESC_DISPLAY_SIZE => self.display_size(type_code, family),
            // Unsigned applies to nonnumeric types; the signed numeric types
            // this driver reports are SQL_FALSE.
            SQL_DESC_UNSIGNED => {
                if matches!(
                    family,
                    ColumnFamily::ExactNumeric | ColumnFamily::ApproximateNumeric
                ) {
                    0
                } else {
                    1
                }
            }
            // A simple base-column select is `SQL_ATTR_READWRITE_UNKNOWN`; the
            // wire carries no updatability information.
            SQL_DESC_UPDATABLE => 2,
            SQL_DESC_SEARCHABLE => {
                if family.is_character() {
                    3
                } else {
                    2
                }
            }
            // The fixture's collation is case-insensitive and the wire carries
            // no collation information.
            SQL_DESC_CASE_SENSITIVE => 0,
            SQL_DESC_AUTO_UNIQUE_VALUE => 0,
            // SQL_BIT is grouped with the exact numeric types by the column
            // size appendix and SQL Server reports radix 10 for it.
            SQL_DESC_NUM_PREC_RADIX => match family {
                ColumnFamily::ApproximateNumeric => 2,
                ColumnFamily::ExactNumeric | ColumnFamily::Bit => 10,
                _ => 0,
            },
            SQL_DESC_FIXED_PREC_SCALE => 0,
            SQL_DESC_UNNAMED => {
                if self.column.name.is_empty() {
                    1
                } else {
                    0
                }
            }
            _ => return None,
        })
    }

    /// The character `SQL_DESC_*` field value, or `None` when `field` is not a
    /// character descriptor field.
    pub fn character_attribute(&self, field: SQLUSMALLINT) -> Option<String> {
        let type_code = concise_type(self.column.type_code);
        let family = ColumnFamily::of(type_code);
        let value = match field {
            SQL_DESC_NAME | SQL_DESC_LABEL => self.column.name.clone(),
            SQL_DESC_TYPE_NAME | SQL_DESC_LOCAL_TYPE_NAME => type_name(type_code).to_owned(),
            // The wire carries no source names for a simple column select, so
            // the reference's "cannot be determined" fallback is empty.
            SQL_DESC_TABLE_NAME
            | SQL_DESC_BASE_COLUMN_NAME
            | SQL_DESC_BASE_TABLE_NAME
            | SQL_DESC_SCHEMA_NAME
            | SQL_DESC_CATALOG_NAME => String::new(),
            SQL_DESC_LITERAL_PREFIX => literal_prefix(family).to_owned(),
            SQL_DESC_LITERAL_SUFFIX => literal_suffix(family).to_owned(),
            _ => return None,
        };
        Some(value)
    }

    /// The numeric value a descriptor field read reports for this record,
    /// including the ARD/APD/IPD binding-derived fields. `kind` selects the
    /// role: an ARD record overrides `CONCISE_TYPE`/`TYPE` and `OCTET_LENGTH`
    /// from its application binding, an APD record from its parameter binding,
    /// and an IPD record reports `PARAMETER_TYPE`. A field the record does not
    /// represent falls through to the column-derived metadata.
    pub fn descriptor_numeric(
        &self,
        kind: Option<DescriptorKind>,
        field: SQLUSMALLINT,
    ) -> Option<SQLLEN> {
        match kind {
            Some(DescriptorKind::Ard) => {
                if let Some(binding) = self.binding {
                    match field {
                        SQL_DESC_CONCISE_TYPE | SQL_DESC_TYPE => {
                            return Some(SQLLEN::from(binding.target_type));
                        }
                        SQL_DESC_OCTET_LENGTH => return Some(binding.buffer_length),
                        _ => {}
                    }
                }
            }
            Some(DescriptorKind::Apd) => {
                if let Some(parameter) = self.parameter {
                    match field {
                        SQL_DESC_CONCISE_TYPE | SQL_DESC_TYPE => {
                            return Some(SQLLEN::from(parameter.value_type));
                        }
                        SQL_DESC_OCTET_LENGTH => {
                            let size = c_type_size(parameter.value_type)
                                .map_or(parameter.buffer_length, |size| size as SQLLEN);
                            return Some(size);
                        }
                        SQL_DESC_PARAMETER_TYPE => {
                            return Some(SQLLEN::from(parameter.parameter_kind));
                        }
                        _ => {}
                    }
                }
            }
            Some(DescriptorKind::Ipd) => {
                if let Some(parameter) = self.parameter {
                    match field {
                        SQL_DESC_PARAMETER_TYPE => {
                            return Some(SQLLEN::from(parameter.parameter_kind));
                        }
                        SQL_DESC_CONCISE_TYPE | SQL_DESC_TYPE => {
                            return Some(SQLLEN::from(parameter.parameter_type));
                        }
                        _ => {}
                    }
                }
            }
            None | Some(DescriptorKind::Ird) => {}
        }
        self.numeric_attribute(field)
    }

    /// The pointer value a descriptor field read reports for this record. Only
    /// the application descriptors carry application buffers; a field that is
    /// not a pointer record field is `None`.
    pub fn descriptor_pointer(
        &self,
        kind: Option<DescriptorKind>,
        field: SQLUSMALLINT,
    ) -> Option<usize> {
        let (value, indicator) = match kind {
            Some(DescriptorKind::Ard) => {
                let binding = self.binding?;
                (binding.target_value, binding.indicator)
            }
            Some(DescriptorKind::Apd) => {
                let parameter = self.parameter?;
                (parameter.value, parameter.indicator)
            }
            _ => return None,
        };
        match field {
            SQL_DESC_DATA_PTR => Some(value),
            SQL_DESC_INDICATOR_PTR | SQL_DESC_OCTET_LENGTH_PTR => Some(indicator),
            _ => None,
        }
    }

    /// `SQL_DESC_PRECISION`: the column size for character and numeric types,
    /// the fractional seconds for datetime types.
    fn precision(&self, _type_code: SQLSMALLINT, family: ColumnFamily) -> SQLLEN {
        match family {
            ColumnFamily::NarrowCharacter
            | ColumnFamily::WideCharacter
            | ColumnFamily::ExactNumeric
            | ColumnFamily::ApproximateNumeric
            | ColumnFamily::Bit => column_size(&self.column),
            ColumnFamily::DateTime => decimal_digits(&self.column),
            ColumnFamily::Binary | ColumnFamily::Other => 0,
        }
    }

    /// `SQL_COLUMN_PRECISION` (ODBC 2.x): the column size for character and
    /// exact numeric types, the decimal precision for approximate numerics, and
    /// the display length for datetime types.
    fn column_precision(&self, type_code: SQLSMALLINT, family: ColumnFamily) -> SQLLEN {
        match family {
            ColumnFamily::NarrowCharacter
            | ColumnFamily::WideCharacter
            | ColumnFamily::ExactNumeric
            | ColumnFamily::Bit => column_size(&self.column),
            ColumnFamily::ApproximateNumeric => match type_code {
                SQL_REAL => 7,
                _ => 15,
            },
            ColumnFamily::DateTime => datetime_length(type_code, decimal_digits(&self.column)),
            ColumnFamily::Binary | ColumnFamily::Other => column_size(&self.column),
        }
    }

    /// `SQL_DESC_SCALE`: the decimal digits for exact and datetime types, 0
    /// otherwise.
    fn scale(&self, type_code: SQLSMALLINT) -> SQLLEN {
        match type_code {
            SQL_NUMERIC | SQL_DECIMAL | SQL_TYPE_DATE | SQL_TYPE_TIME | SQL_TYPE_TIMESTAMP => {
                decimal_digits(&self.column)
            }
            _ => 0,
        }
    }

    /// `SQL_DESC_LENGTH`: the column size for character and numeric types and
    /// the display length for datetime types.
    fn length(&self, type_code: SQLSMALLINT, family: ColumnFamily) -> SQLLEN {
        match family {
            ColumnFamily::DateTime => datetime_length(type_code, decimal_digits(&self.column)),
            _ => column_size(&self.column),
        }
    }

    /// `SQL_DESC_OCTET_LENGTH` and the ODBC 2.x `SQL_COLUMN_LENGTH`: the byte
    /// length of the column's data.
    fn octet_length(&self, type_code: SQLSMALLINT, family: ColumnFamily) -> SQLLEN {
        let size = column_size(&self.column);
        match family {
            ColumnFamily::NarrowCharacter => size,
            ColumnFamily::WideCharacter => size.saturating_mul(2),
            ColumnFamily::ExactNumeric => match type_code {
                SQL_NUMERIC | SQL_DECIMAL => size.saturating_add(2),
                SQL_INTEGER => 4,
                SQL_SMALLINT => 2,
                SQL_TINYINT => 1,
                SQL_BIGINT => 8,
                _ => size,
            },
            ColumnFamily::ApproximateNumeric => match type_code {
                SQL_REAL => 4,
                _ => 8,
            },
            ColumnFamily::Bit => 1,
            ColumnFamily::DateTime => match type_code {
                SQL_TYPE_TIMESTAMP => 16,
                _ => 6,
            },
            ColumnFamily::Binary | ColumnFamily::Other => size,
        }
    }

    /// `SQL_DESC_DISPLAY_SIZE`: the maximum characters needed to display the
    /// value in character form.
    fn display_size(&self, type_code: SQLSMALLINT, family: ColumnFamily) -> SQLLEN {
        let size = column_size(&self.column);
        match family {
            ColumnFamily::NarrowCharacter | ColumnFamily::WideCharacter => size,
            ColumnFamily::ExactNumeric => match type_code {
                SQL_NUMERIC | SQL_DECIMAL => size.saturating_add(2),
                SQL_INTEGER => 11,
                SQL_SMALLINT => 6,
                SQL_TINYINT => 4,
                SQL_BIGINT => 20,
                _ => size,
            },
            ColumnFamily::ApproximateNumeric => match type_code {
                SQL_REAL => 14,
                _ => 24,
            },
            ColumnFamily::Bit => 1,
            ColumnFamily::DateTime => datetime_length(type_code, decimal_digits(&self.column)),
            // A binary value is displayed as two hex digits per byte.
            ColumnFamily::Binary => size.saturating_mul(2),
            ColumnFamily::Other => size,
        }
    }
}

/// A descriptor object with its own diagnostics and parent token.
pub struct Descriptor {
    kind: Option<DescriptorKind>,
    parent: usize,
    /// One record per descriptor column. A record owns the column metadata and,
    /// for an application descriptor, the application's binding.
    records: Mutex<Vec<DescriptorRecord>>,
    pub diags: DiagSink,
}

impl Descriptor {
    /// One of the four implicit descriptors owned by a statement.
    pub fn implicit(kind: DescriptorKind, statement: usize) -> Self {
        Self {
            kind: Some(kind),
            parent: statement,
            records: Mutex::new(Vec::new()),
            diags: DiagSink::new(),
        }
    }

    /// An explicitly allocated descriptor owned by a connection. Its ARD/APD
    /// role is assigned when it is bound to a statement.
    pub fn explicit(connection: usize) -> Self {
        Self {
            kind: None,
            parent: connection,
            records: Mutex::new(Vec::new()),
            diags: DiagSink::new(),
        }
    }

    pub fn kind(&self) -> Option<DescriptorKind> {
        self.kind
    }

    /// The parent handle token: the statement for an implicit descriptor, the
    /// connection for an explicit one.
    pub fn parent(&self) -> usize {
        self.parent
    }

    /// `SQL_DESC_ALLOC_TYPE`: automatic for an implicit descriptor, user for an
    /// explicitly allocated one.
    pub fn alloc_type(&self) -> SQLSMALLINT {
        if self.kind.is_some() {
            SQL_DESC_ALLOC_AUTO
        } else {
            SQL_DESC_ALLOC_USER
        }
    }

    /// A numeric descriptor header field, or `None` when the field is not a
    /// header field or is undefined for this descriptor type.
    pub fn header_numeric(&self, field: SQLUSMALLINT) -> Option<SQLLEN> {
        match field {
            SQL_DESC_ALLOC_TYPE => Some(SQLLEN::from(self.alloc_type())),
            SQL_DESC_COUNT => Some(self.record_count() as SQLLEN),
            SQL_DESC_ARRAY_SIZE => Some(1),
            SQL_DESC_BIND_TYPE if self.supports_bind_fields() => Some(0),
            _ => None,
        }
    }

    /// A pointer descriptor header field (all null today), or `None` when the
    /// field is undefined for this descriptor type. The application descriptors
    /// own the binding-pointer headers; the IPD rejects
    /// `SQL_DESC_ROWS_PROCESSED_PTR`.
    pub fn header_pointer(&self, field: SQLUSMALLINT) -> Option<usize> {
        match field {
            SQL_DESC_ARRAY_STATUS_PTR => Some(0),
            SQL_DESC_BIND_OFFSET_PTR | SQL_DESC_ROWS_PROCESSED_PTR
                if self.supports_bind_fields() =>
            {
                Some(0)
            }
            _ => None,
        }
    }

    /// Whether this descriptor takes the application binding headers: the ARD,
    /// the APD, and an explicit descriptor whose role is not yet assigned.
    fn supports_bind_fields(&self) -> bool {
        matches!(
            self.kind,
            Some(DescriptorKind::Ard) | Some(DescriptorKind::Apd) | None
        )
    }

    pub fn records(&self) -> Vec<DescriptorRecord> {
        lock(&self.records).clone()
    }

    /// The `SQL_DESC_COUNT` header field: the number of records.
    pub fn record_count(&self) -> usize {
        lock(&self.records).len()
    }

    /// The record for an ODBC 1-based column number. Descriptor column 0 (the
    /// bookmark) and numbers past the end have no record.
    pub fn record(&self, column_number: SQLUSMALLINT) -> Option<DescriptorRecord> {
        let index = usize::from(column_number).checked_sub(1)?;
        lock(&self.records).get(index).cloned()
    }

    pub fn clear_records(&self) {
        lock(&self.records).clear();
    }

    /// Replace the records with one per result column. The IRD uses this when
    /// a result set is installed; a new result replaces the previous columns.
    pub fn materialize(&self, columns: &[Column]) {
        let mut records = lock(&self.records);
        records.clear();
        records.extend(columns.iter().cloned().map(DescriptorRecord::metadata));
    }

    /// Bind one column to an application buffer, replacing an earlier binding
    /// for the same column. The record for the column is created (with empty
    /// metadata) when the descriptor does not have one yet, so the record
    /// count grows to the highest bound column. Descriptor column 0 is the
    /// bookmark, which `SQLBindCol` rejects, so it creates no record.
    pub fn bind_column(&self, column_number: SQLUSMALLINT, binding: ColumnBinding) {
        let Some(index) = usize::from(column_number).checked_sub(1) else {
            return;
        };
        let mut records = lock(&self.records);
        while records.len() <= index {
            records.push(DescriptorRecord::metadata(Column::default()));
        }
        records[index].binding = Some(binding);
    }

    /// Bind one parameter on the APD, replacing an earlier binding for the same
    /// parameter number. The record list grows to the highest bound parameter,
    /// so `SQL_DESC_COUNT` equals the number of bound parameters.
    pub fn bind_parameter(&self, parameter_number: SQLUSMALLINT, binding: ParameterBinding) {
        let Some(index) = usize::from(parameter_number).checked_sub(1) else {
            return;
        };
        let mut records = lock(&self.records);
        while records.len() <= index {
            records.push(DescriptorRecord::metadata(Column::default()));
        }
        records[index].parameter = Some(binding);
    }

    /// Release one parameter's binding. Unbinding a parameter that was not
    /// bound is a no-op; the record stays, so the APD count is unchanged.
    pub fn unbind_parameter(&self, parameter_number: SQLUSMALLINT) {
        let Some(index) = usize::from(parameter_number).checked_sub(1) else {
            return;
        };
        if let Some(record) = lock(&self.records).get_mut(index) {
            record.parameter = None;
        }
    }

    /// Release every parameter binding (`SQLFreeStmt(SQL_RESET_PARAMS)` and
    /// `SQL_RESET_PARAMS`). The records are cleared, so the APD's
    /// `SQL_DESC_COUNT` returns to 0.
    pub fn clear_parameters(&self) {
        lock(&self.records).clear();
    }

    /// The bound parameters in ascending number order.
    pub fn bound_parameters(&self) -> Vec<(usize, ParameterBinding)> {
        lock(&self.records)
            .iter()
            .enumerate()
            .filter_map(|(index, record)| record.parameter.map(|binding| (index + 1, binding)))
            .collect()
    }

    /// Release one column's binding. Unbinding a column that was not bound is
    /// a no-op. `SQL_DESC_COUNT` is the highest bound column, so unbinding the
    /// highest bound column drops the count to the highest remaining binding.
    pub fn unbind_column(&self, column_number: SQLUSMALLINT) {
        let Some(index) = usize::from(column_number).checked_sub(1) else {
            return;
        };
        let mut records = lock(&self.records);
        if let Some(record) = records.get_mut(index) {
            record.binding = None;
        }
        while records
            .last()
            .is_some_and(|record| record.binding.is_none())
        {
            records.pop();
        }
    }

    /// Release every column binding (`SQLFreeStmt(SQL_UNBIND)`). The records
    /// are cleared, so the ARD's `SQL_DESC_COUNT` returns to 0.
    pub fn clear_bindings(&self) {
        lock(&self.records).clear();
    }

    /// The bound columns in ascending column order, with a binding attached.
    pub fn bound_columns(&self) -> Vec<(usize, ColumnBinding)> {
        lock(&self.records)
            .iter()
            .enumerate()
            .filter_map(|(index, record)| record.binding.map(|binding| (index + 1, binding)))
            .collect()
    }
}

/// Whether `field` is a descriptor header field, whose `RecNumber` is ignored
/// unless it is out of the record range.
pub fn is_header_field(field: SQLUSMALLINT) -> bool {
    matches!(
        field,
        SQL_DESC_ALLOC_TYPE
            | SQL_DESC_COUNT
            | SQL_DESC_ARRAY_SIZE
            | SQL_DESC_ARRAY_STATUS_PTR
            | SQL_DESC_BIND_OFFSET_PTR
            | SQL_DESC_BIND_TYPE
            | SQL_DESC_ROWS_PROCESSED_PTR
    )
}

/// The SQL metadata `SQLDescribeParam` reports for one parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParameterMetadata {
    pub data_type: SQLSMALLINT,
    pub column_size: SQLLEN,
    pub decimal_digits: SQLLEN,
    pub nullable: SQLSMALLINT,
}

/// Narrow a wire `int32` type code to the ODBC `SQLSMALLINT` identifier,
/// clamping rather than wrapping values the descriptor can never hold.
fn concise_type(type_code: i32) -> SQLSMALLINT {
    type_code.clamp(SQLSMALLINT::MIN as i32, SQLSMALLINT::MAX as i32) as SQLSMALLINT
}

fn column_size(column: &Column) -> SQLLEN {
    SQLLEN::try_from(column.column_size).unwrap_or(SQLLEN::MAX)
}

fn decimal_digits(column: &Column) -> SQLLEN {
    SQLLEN::try_from(column.decimal_digits)
        .unwrap_or(SQLLEN::MAX)
        .max(0)
}

/// The display length of a datetime value, including its fractional seconds.
fn datetime_length(type_code: SQLSMALLINT, decimal_digits: SQLLEN) -> SQLLEN {
    match type_code {
        SQL_TYPE_DATE => 10,
        SQL_TYPE_TIME => 8 + fractional_extra(decimal_digits),
        // `YYYY-MM-DD HH:MM:SS` plus the fractional part.
        _ => 20 + decimal_digits,
    }
}

/// The digits a fractional second adds to a display length, including the
/// decimal point.
fn fractional_extra(decimal_digits: SQLLEN) -> SQLLEN {
    if decimal_digits > 0 {
        decimal_digits + 1
    } else {
        0
    }
}

/// The driver's type name for a concise SQL type. Types the wire cannot carry
/// today report an empty name, the reference's "not applicable" value.
fn type_name(type_code: SQLSMALLINT) -> &'static str {
    match type_code {
        SQL_CHAR => "char",
        SQL_VARCHAR | SQL_LONGVARCHAR => "varchar",
        SQL_WCHAR => "nchar",
        SQL_WVARCHAR | SQL_WLONGVARCHAR => "nvarchar",
        SQL_NUMERIC => "numeric",
        SQL_DECIMAL => "decimal",
        SQL_INTEGER => "int",
        SQL_SMALLINT => "smallint",
        SQL_TINYINT => "tinyint",
        SQL_BIGINT => "bigint",
        SQL_FLOAT => "float",
        SQL_REAL => "real",
        SQL_DOUBLE => "double",
        SQL_BIT => "bit",
        SQL_TYPE_DATE => "date",
        SQL_TYPE_TIME => "time",
        SQL_TYPE_TIMESTAMP => "datetime",
        SQL_BINARY => "binary",
        SQL_VARBINARY | SQL_LONGVARBINARY => "varbinary",
        _ => "",
    }
}

fn literal_prefix(family: ColumnFamily) -> &'static str {
    match family {
        ColumnFamily::NarrowCharacter => "'",
        ColumnFamily::WideCharacter => "N'",
        ColumnFamily::DateTime => "'",
        _ => "",
    }
}

fn literal_suffix(family: ColumnFamily) -> &'static str {
    match family {
        ColumnFamily::NarrowCharacter | ColumnFamily::WideCharacter | ColumnFamily::DateTime => "'",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::Column;

    use super::{Descriptor, DescriptorKind};
    use crate::odbc::*;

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
        }
    }

    #[test]
    fn implicit_descriptors_carry_their_kind_and_statement_parent() {
        let ard = Descriptor::implicit(DescriptorKind::Ard, 7);
        assert_eq!(ard.kind(), Some(DescriptorKind::Ard));
        assert_eq!(ard.parent(), 7);
        assert!(ard.records().is_empty());
        assert_eq!(ard.record_count(), 0);
    }

    #[test]
    fn an_explicit_descriptor_has_no_role_until_it_is_bound() {
        let descriptor = Descriptor::explicit(3);
        assert_eq!(descriptor.kind(), None);
        assert_eq!(descriptor.parent(), 3);
    }

    #[test]
    fn records_are_addressed_by_one_based_column_number() {
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
        ird.materialize(&[
            Column {
                name: "first".to_owned(),
                ..Default::default()
            },
            Column {
                name: "second".to_owned(),
                ..Default::default()
            },
        ]);

        assert_eq!(ird.record_count(), 2);
        assert_eq!(ird.record(1).expect("first").column.name, "first");
        assert_eq!(ird.record(2).expect("second").column.name, "second");
        assert!(ird.record(0).is_none());
        assert!(ird.record(3).is_none());
    }

    #[test]
    fn materializing_replaces_records_with_one_per_column() {
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
        let first = Column {
            name: "customer_id".to_owned(),
            ..Default::default()
        };
        let second = Column {
            name: "name".to_owned(),
            ..Default::default()
        };

        ird.materialize(std::slice::from_ref(&first));
        assert_eq!(ird.records().len(), 1);
        assert_eq!(ird.records()[0].column.name, "customer_id");

        ird.materialize(&[second.clone(), first]);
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
    fn bit_is_treated_as_exact_numeric() {
        let record = record_for(Column {
            name: "active".to_owned(),
            type_code: -7,
            column_size: 1,
            decimal_digits: 0,
            nullable: false,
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
    fn unknown_field_identifiers_have_no_value() {
        let record = record_for(integer());
        assert_eq!(record.numeric_attribute(9999), None);
        assert_eq!(record.character_attribute(9999), None);
    }

    #[test]
    fn bindings_live_in_the_descriptor_records_and_replace_by_column() {
        let ard = Descriptor::implicit(DescriptorKind::Ard, 4);
        let first = super::ColumnBinding {
            target_type: 1,
            target_value: 0x1000,
            buffer_length: 64,
            indicator: 0x2000,
        };
        let replacement = super::ColumnBinding {
            target_value: 0x3000,
            ..first
        };

        ard.bind_column(1, first);
        ard.bind_column(3, first);
        assert_eq!(ard.bound_columns(), vec![(1, first), (3, first)]);
        // The binding is an ARD record, so the descriptor count follows the
        // highest bound column.
        assert_eq!(ard.record_count(), 3);
        assert_eq!(ard.record(1).expect("column 1").binding, Some(first));

        // Rebinding replaces rather than duplicating, and the order stays by
        // column number.
        ard.bind_column(1, replacement);
        assert_eq!(ard.bound_columns(), vec![(1, replacement), (3, first)]);

        // Unbinding a column that is not bound succeeds as a no-op; unbinding
        // a column below the highest bound column keeps the count.
        ard.unbind_column(2);
        ard.unbind_column(1);
        assert_eq!(ard.bound_columns(), vec![(3, first)]);
        assert_eq!(ard.record_count(), 3);
        assert_eq!(ard.record(1).expect("column 1").binding, None);

        // Unbinding the highest bound column drops SQL_DESC_COUNT to the
        // highest remaining binding.
        ard.unbind_column(3);
        assert_eq!(ard.record_count(), 0);

        // SQL_UNBIND releases every column and resets the count to 0.
        ard.bind_column(2, first);
        assert_eq!(ard.record_count(), 2);
        ard.clear_bindings();
        assert!(ard.bound_columns().is_empty());
        assert_eq!(ard.record_count(), 0);
    }

    #[test]
    fn parameter_bindings_live_in_the_apd_records_and_reset_by_number() {
        let apd = Descriptor::implicit(DescriptorKind::Apd, 5);
        let first = super::ParameterBinding {
            value_type: 1,
            parameter_type: 12,
            parameter_kind: 1,
            value: 0x1000,
            buffer_length: 64,
            indicator: 0x2000,
            column_size: 10,
            decimal_digits: 0,
        };
        let replacement = super::ParameterBinding {
            column_size: 20,
            ..first
        };

        apd.bind_parameter(1, first);
        apd.bind_parameter(3, first);
        assert_eq!(apd.bound_parameters(), vec![(1, first), (3, first)]);
        // The binding is an APD record, so the count follows the highest bound
        // parameter. Parameter 2 has a record but no binding.
        assert_eq!(apd.record_count(), 3);

        // Rebinding replaces rather than duplicating, and a failed unbind of an
        // unbound parameter keeps the count.
        apd.bind_parameter(1, replacement);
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
    fn materializing_metadata_records_clears_application_bindings() {
        let descriptor = Descriptor::implicit(DescriptorKind::Ard, 1);
        let binding = super::ColumnBinding {
            target_type: 1,
            target_value: 0x1000,
            buffer_length: 64,
            indicator: 0,
        };
        descriptor.bind_column(2, binding);

        descriptor.materialize(&[integer()]);
        assert_eq!(descriptor.record_count(), 1);
        assert_eq!(descriptor.record(1).expect("column 1").binding, None);
    }
}
