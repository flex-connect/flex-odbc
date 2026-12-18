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

use crate::odbc::attributes::MAX_ROW_ARRAY_SIZE;
use crate::odbc::convert::types::{
    SQL_BIGINT, SQL_BINARY, SQL_BIT, SQL_C_DEFAULT, SQL_C_SBIGINT, SQL_C_SLONG, SQL_C_SSHORT,
    SQL_C_STINYINT, SQL_C_UBIGINT, SQL_C_ULONG, SQL_C_USHORT, SQL_C_UTINYINT, SQL_CHAR,
    SQL_CODE_DATE, SQL_CODE_TIME, SQL_CODE_TIMESTAMP, SQL_DATE, SQL_DATETIME, SQL_DECIMAL,
    SQL_DOUBLE, SQL_FLOAT, SQL_INTEGER, SQL_INTERVAL_DAY_TO_SECOND, SQL_INTERVAL_HOUR_TO_SECOND,
    SQL_INTERVAL_MINUTE_TO_SECOND, SQL_INTERVAL_SECOND, SQL_INTERVAL_YEAR, SQL_LONGVARBINARY,
    SQL_LONGVARCHAR, SQL_NUMERIC, SQL_REAL, SQL_SMALLINT, SQL_TIME, SQL_TIMESTAMP, SQL_TINYINT,
    SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_VARBINARY, SQL_VARCHAR, SQL_WCHAR,
    SQL_WLONGVARCHAR, SQL_WVARCHAR, descriptor_c_type_size, is_known_c_type, is_known_sql_type,
};
use crate::odbc::diag::DiagSink;
use crate::odbc::handles::lock;
use crate::odbc::result_set::BookmarkMode;
use crate::odbc::{
    SQL_COLUMN_LENGTH, SQL_COLUMN_PRECISION, SQL_COLUMN_SCALE, SQL_DESC_ALLOC_AUTO,
    SQL_DESC_ALLOC_TYPE, SQL_DESC_ALLOC_USER, SQL_DESC_ARRAY_SIZE, SQL_DESC_ARRAY_STATUS_PTR,
    SQL_DESC_AUTO_UNIQUE_VALUE, SQL_DESC_BASE_COLUMN_NAME, SQL_DESC_BASE_TABLE_NAME,
    SQL_DESC_BIND_OFFSET_PTR, SQL_DESC_BIND_TYPE, SQL_DESC_CASE_SENSITIVE, SQL_DESC_CATALOG_NAME,
    SQL_DESC_CONCISE_TYPE, SQL_DESC_COUNT, SQL_DESC_DATA_PTR, SQL_DESC_DATETIME_INTERVAL_CODE,
    SQL_DESC_DISPLAY_SIZE, SQL_DESC_FIXED_PREC_SCALE, SQL_DESC_INDICATOR_PTR, SQL_DESC_LABEL,
    SQL_DESC_LENGTH, SQL_DESC_LITERAL_PREFIX, SQL_DESC_LITERAL_SUFFIX, SQL_DESC_LOCAL_TYPE_NAME,
    SQL_DESC_NAME, SQL_DESC_NULLABLE, SQL_DESC_NUM_PREC_RADIX, SQL_DESC_OCTET_LENGTH,
    SQL_DESC_OCTET_LENGTH_PTR, SQL_DESC_PARAMETER_TYPE, SQL_DESC_PRECISION,
    SQL_DESC_ROWS_PROCESSED_PTR, SQL_DESC_SCALE, SQL_DESC_SCHEMA_NAME, SQL_DESC_SEARCHABLE,
    SQL_DESC_TABLE_NAME, SQL_DESC_TYPE, SQL_DESC_TYPE_NAME, SQL_DESC_UNNAMED, SQL_DESC_UNSIGNED,
    SQL_DESC_UPDATABLE, SQL_NO_NULLS, SQL_NTS, SQL_NULLABLE, SQL_NULLABLE_UNKNOWN, SQL_PARAM_INPUT,
    SQLINTEGER, SQLLEN, SQLSMALLINT, SQLUSMALLINT,
};

/// `SQL_MAX_IDENTIFIER_LEN`: the maximum identifier length this driver
/// declares, in characters. `SQLGetInfo` reports it as a capability value and
/// the ANSI `SQLSetDescField` write of an IPD `SQL_DESC_NAME` enforces it.
pub const MAX_IDENTIFIER_LEN: SQLINTEGER = 128;

/// `SQL_INTERVAL`: the verbose `SQL_DESC_TYPE` interval code. ODBC defines it
/// as 10, the same value as the ODBC 2.x concise `SQL_TIME`. The driver's C
/// type table names neither, so the consistency check handles it locally.
const SQL_INTERVAL_TYPE_CODE: SQLSMALLINT = 10;

/// The concise `SQL_DESC_CONCISE_TYPE` a verbose datetime or interval
/// `SQL_DESC_TYPE` derives from its `SQL_DESC_DATETIME_INTERVAL_CODE`.
/// `SQLSetDescRec` receives the verbose type and the code separately. Any other
/// type, or a code the verbose type does not map, keeps the type unchanged.
fn concise_type_for_subtype(type_code: SQLSMALLINT, sub_type: SQLSMALLINT) -> SQLSMALLINT {
    match type_code {
        SQL_DATETIME => match sub_type {
            SQL_CODE_DATE => SQL_TYPE_DATE,
            SQL_CODE_TIME => SQL_TYPE_TIME,
            SQL_CODE_TIMESTAMP => SQL_TYPE_TIMESTAMP,
            _ => type_code,
        },
        SQL_INTERVAL_TYPE_CODE => match sub_type {
            1..=13 => SQL_INTERVAL_YEAR + (sub_type - 1),
            _ => type_code,
        },
        _ => type_code,
    }
}

/// Whether a concise type is one of the thirteen SQL interval types.
fn is_interval_type(type_code: SQLSMALLINT) -> bool {
    (SQL_INTERVAL_YEAR..=SQL_INTERVAL_MINUTE_TO_SECOND).contains(&type_code)
}

/// The verbose `SQL_DESC_TYPE` a concise type reports: the datetime family reads
/// as `SQL_DATETIME` and the interval types read as `SQL_INTERVAL`.
fn verbose_type(type_code: SQLSMALLINT) -> SQLSMALLINT {
    if ColumnFamily::of(type_code) == ColumnFamily::DateTime {
        SQL_DATETIME
    } else if is_interval_type(type_code) {
        SQL_INTERVAL_TYPE_CODE
    } else {
        type_code
    }
}

/// The `SQL_DESC_DATETIME_INTERVAL_CODE` a concise datetime or interval type
/// derives: 1/2/3 for date/time/timestamp and 1..13 for the interval types.
/// Every other type derives 0.
fn derived_datetime_interval_code(type_code: SQLSMALLINT) -> SQLSMALLINT {
    match type_code {
        SQL_TYPE_DATE => SQL_CODE_DATE,
        SQL_TYPE_TIME => SQL_CODE_TIME,
        SQL_TYPE_TIMESTAMP => SQL_CODE_TIMESTAMP,
        type_code if is_interval_type(type_code) => {
            (type_code - SQL_INTERVAL_YEAR + 1) as SQLSMALLINT
        }
        _ => 0,
    }
}

/// How the `SQL_DESC_DATA_PTR` consistency check treats `SQL_DESC_SCALE` for one
/// numeric type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NumericScale {
    /// An exact integer type: a declared scale must be 0.
    Zero,
    /// A decimal or numeric type: 0..=38 and at most a positive precision.
    Decimal,
    /// An approximate numeric type: the scale is undefined and not checked.
    Unchecked,
}

/// The driver-defined default `SQL_DESC_PRECISION` of a `SQL_C_NUMERIC`
/// source value: the `SQL_NUMERIC_STRUCT` maximum. The C API's unset value is
/// 0; the reference makes the actual default driver-defined.
pub const NUMERIC_SOURCE_PRECISION_DEFAULT: SQLLEN = 38;

/// The maximum `SQL_DESC_PRECISION` and the scale rule for a numeric type the
/// consistency check recognizes, or `None` for a nonnumeric type. `SQL_BIT` is
/// not numeric here: a single bit has no precision or scale.
fn numeric_consistency_bounds(type_code: SQLSMALLINT) -> Option<(SQLLEN, NumericScale)> {
    let bounds = match type_code {
        SQL_NUMERIC | SQL_DECIMAL => (38, NumericScale::Decimal),
        SQL_TINYINT | SQL_C_STINYINT | SQL_C_UTINYINT => (3, NumericScale::Zero),
        SQL_SMALLINT | SQL_C_SSHORT | SQL_C_USHORT => (5, NumericScale::Zero),
        SQL_INTEGER | SQL_C_SLONG | SQL_C_ULONG => (10, NumericScale::Zero),
        SQL_BIGINT | SQL_C_SBIGINT => (19, NumericScale::Zero),
        SQL_C_UBIGINT => (20, NumericScale::Zero),
        SQL_REAL => (24, NumericScale::Unchecked),
        SQL_FLOAT => (53, NumericScale::Unchecked),
        SQL_DOUBLE => (53, NumericScale::Unchecked),
        _ => return None,
    };
    Some(bounds)
}

/// Whether a concise type carries a seconds field, whose `SQL_DESC_PRECISION`
/// is the fractional-seconds count: the time and timestamp types and the
/// interval types with a `SECOND` component.
fn has_seconds_precision(type_code: SQLSMALLINT) -> bool {
    matches!(
        type_code,
        SQL_TYPE_TIME
            | SQL_TYPE_TIMESTAMP
            | SQL_INTERVAL_SECOND
            | SQL_INTERVAL_DAY_TO_SECOND
            | SQL_INTERVAL_HOUR_TO_SECOND
            | SQL_INTERVAL_MINUTE_TO_SECOND
    )
}

/// `SQL_NAMED`: the `SQL_DESC_UNNAMED` value that says the field has a name.
/// An IPD record accepts only `SQL_UNNAMED` (1) from an application.
const SQL_NAMED: SQLLEN = 0;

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

/// Record fields an application wrote through `SQLSetDescField`. A `None`
/// leaves the field derived from the column metadata or the binding; a set
/// value takes precedence over both.
#[derive(Debug, Clone, Default)]
pub struct RecordOverrides {
    /// `SQL_DESC_CONCISE_TYPE`/`SQL_DESC_TYPE`; the pair shares one value.
    pub concise_type: Option<SQLSMALLINT>,
    /// `SQL_DESC_OCTET_LENGTH`.
    pub octet_length: Option<SQLLEN>,
    /// `SQL_DESC_PRECISION`.
    pub precision: Option<SQLLEN>,
    /// `SQL_DESC_SCALE`.
    pub scale: Option<SQLLEN>,
    /// `SQL_DESC_NUM_PREC_RADIX`.
    pub num_prec_radix: Option<SQLLEN>,
    /// `SQL_DESC_LENGTH`.
    pub length: Option<SQLLEN>,
    /// `SQL_DESC_DATETIME_INTERVAL_CODE`.
    pub datetime_interval_code: Option<SQLLEN>,
    /// `SQL_DESC_PARAMETER_TYPE` for an IPD record.
    pub parameter_type: Option<SQLLEN>,
    /// `SQL_DESC_UNNAMED` for an IPD record.
    pub unnamed: Option<SQLLEN>,
    /// `SQL_DESC_NAME` for an IPD parameter name.
    pub name: Option<String>,
    /// `SQL_DESC_DATA_PTR`.
    pub data_ptr: Option<usize>,
    /// `SQL_DESC_INDICATOR_PTR`.
    pub indicator_ptr: Option<usize>,
    /// `SQL_DESC_OCTET_LENGTH_PTR`.
    pub octet_length_ptr: Option<usize>,
}

impl RecordOverrides {
    /// Clear the record fields an application buffer binding owns:
    /// `SQL_DESC_CONCISE_TYPE`, `SQL_DESC_OCTET_LENGTH`,
    /// `SQL_DESC_DATA_PTR`, `SQL_DESC_INDICATOR_PTR`, and
    /// `SQL_DESC_OCTET_LENGTH_PTR`. Metadata overrides (precision, scale, and
    /// the rest) stay. A `SQLBindCol` binding or a null-target unbind replaces
    /// the whole binding, so a stale descriptor write cannot keep the record
    /// effectively bound or override the new type and buffer.
    fn clear_binding(&mut self) {
        self.concise_type = None;
        self.octet_length = None;
        self.data_ptr = None;
        self.indicator_ptr = None;
        self.octet_length_ptr = None;
    }
}

/// One descriptor record. The wire `Column` payload is the metadata source;
/// the derived descriptor fields are computed from it on demand. A record for
/// an application-buffer descriptor also carries the binding the application
/// supplied, so the descriptor is the single store for both column metadata
/// and application buffers. Fields written through `SQLSetDescField` are kept
/// in `overrides` and win over the derived values.
#[derive(Debug, Clone)]
pub struct DescriptorRecord {
    pub column: Column,
    /// The ARD application-buffer binding for this column, when one exists.
    /// The IRD never sets this; the ARD sets it through `bind_column`.
    pub binding: Option<ColumnBinding>,
    /// The APD parameter binding for this parameter, when one exists. The IRD,
    /// IPD, and ARD never set this; the APD sets it through `bind_parameter`.
    pub parameter: Option<ParameterBinding>,
    /// Fields the application set directly with `SQLSetDescField`.
    pub overrides: RecordOverrides,
}

/// The ODBC nullability a wire `Column` carries, or `None` when field 6 is
/// present with a value outside `SQL_NO_NULLS`/`SQL_NULLABLE`/
/// `SQL_NULLABLE_UNKNOWN` (a malformed reply). An absent field 6 derives
/// `SQL_NULLABLE` from the legacy bool and `SQL_NO_NULLS` otherwise, so every
/// column a sidecar sent before field 6 existed keeps its exact meaning.
pub fn column_nullability(column: &Column) -> Option<SQLSMALLINT> {
    match column.nullability {
        Some(value) => SQLSMALLINT::try_from(value)
            .ok()
            .filter(|value| matches!(*value, SQL_NO_NULLS | SQL_NULLABLE | SQL_NULLABLE_UNKNOWN)),
        None if column.nullable => Some(SQL_NULLABLE),
        None => Some(SQL_NO_NULLS),
    }
}

impl DescriptorRecord {
    /// A record with no application binding (the IRD's shape).
    pub fn metadata(column: Column) -> Self {
        Self {
            column,
            binding: None,
            parameter: None,
            overrides: RecordOverrides::default(),
        }
    }

    /// `SQL_DESC_NULLABLE` for this record: the wire column's validated
    /// tri-state, materialized when the result was installed. Records the
    /// application created without wire metadata report `SQL_NO_NULLS`.
    pub fn nullability(&self) -> SQLSMALLINT {
        column_nullability(&self.column).unwrap_or(SQL_NO_NULLS)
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
    /// The `SQL_DESC_OCTET_LENGTH_PTR` address. `SQLBindCol` sets it to the
    /// same address as the indicator; a later descriptor write may separate
    /// them. Zero falls back to the indicator cell.
    pub octet_length: usize,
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
    /// The APD's effective `SQL_DESC_PRECISION`: the source precision of a
    /// `SQL_C_NUMERIC` input value (default
    /// [`NUMERIC_SOURCE_PRECISION_DEFAULT`] when unset).
    pub source_precision: SQLLEN,
    /// The APD's `SQL_DESC_SCALE`: the source scale of a `SQL_C_NUMERIC` input
    /// value (default 0).
    pub source_scale: SQLLEN,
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

    /// The fetch binding this ARD record describes, or `None` when the record
    /// has no application data pointer. A direct `SQL_DESC_DATA_PTR` write
    /// synthesizes a binding; per-record type and pointer overrides win over
    /// the `SQLBindCol` binding.
    fn effective_column_binding(&self) -> Option<ColumnBinding> {
        let data_ptr = self
            .overrides
            .data_ptr
            .or_else(|| self.binding.map(|binding| binding.target_value))?;
        if data_ptr == 0 {
            return None;
        }
        let binding = self.binding;
        Some(ColumnBinding {
            target_type: self
                .overrides
                .concise_type
                .unwrap_or_else(|| binding.map_or(SQL_C_DEFAULT, |binding| binding.target_type)),
            target_value: data_ptr,
            buffer_length: self
                .overrides
                .octet_length
                .unwrap_or_else(|| binding.map_or(0, |binding| binding.buffer_length)),
            indicator: self
                .overrides
                .indicator_ptr
                .unwrap_or_else(|| binding.map_or(0, |binding| binding.indicator)),
            octet_length: self
                .overrides
                .octet_length_ptr
                .unwrap_or_else(|| binding.map_or(0, |binding| binding.octet_length)),
        })
    }

    /// Whether the application wrote any state on this record: an ARD/APD
    /// binding or a field override. A record with none carries only metadata,
    /// so releasing an application record can trim the trailing empty ones.
    fn has_application_state(&self) -> bool {
        self.binding.is_some()
            || self.parameter.is_some()
            || self.overrides.concise_type.is_some()
            || self.overrides.octet_length.is_some()
            || self.overrides.precision.is_some()
            || self.overrides.scale.is_some()
            || self.overrides.num_prec_radix.is_some()
            || self.overrides.length.is_some()
            || self.overrides.datetime_interval_code.is_some()
            || self.overrides.parameter_type.is_some()
            || self.overrides.unnamed.is_some()
            || self.overrides.name.is_some()
            || self.overrides.data_ptr.is_some()
            || self.overrides.indicator_ptr.is_some()
            || self.overrides.octet_length_ptr.is_some()
    }

    /// The numeric `SQL_DESC_*` field value, or `None` when `field` is not a
    /// numeric descriptor field. `SQL_DESC_COUNT` is a header field on the
    /// descriptor, not a record field.
    pub fn numeric_attribute(&self, field: SQLUSMALLINT) -> Option<SQLLEN> {
        let type_code = concise_type(self.column.type_code);
        let family = ColumnFamily::of(type_code);
        Some(match field {
            SQL_DESC_CONCISE_TYPE => SQLLEN::from(type_code),
            // Date, time, and timestamp report the SQL_DATETIME family and the
            // interval types report SQL_INTERVAL.
            SQL_DESC_TYPE => SQLLEN::from(verbose_type(type_code)),
            SQL_DESC_NULLABLE => SQLLEN::from(self.nullability()),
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
            SQL_DESC_NAME => self
                .overrides
                .name
                .clone()
                .unwrap_or_else(|| self.column.name.clone()),
            SQL_DESC_LABEL => self.column.name.clone(),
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
        // An application write through `SQLSetDescField` wins over the
        // binding-derived and column-derived values.
        if matches!(field, SQL_DESC_CONCISE_TYPE | SQL_DESC_TYPE) {
            if let Some(type_code) = self.overrides.concise_type {
                return Some(SQLLEN::from(if field == SQL_DESC_TYPE {
                    verbose_type(type_code)
                } else {
                    type_code
                }));
            }
        }
        if field == SQL_DESC_OCTET_LENGTH {
            if let Some(value) = self.overrides.octet_length {
                return Some(value);
            }
        }
        if matches!(field, SQL_DESC_PRECISION | SQL_COLUMN_PRECISION) {
            if let Some(value) = self.overrides.precision {
                return Some(value);
            }
        }
        if matches!(field, SQL_DESC_SCALE | SQL_COLUMN_SCALE) {
            if let Some(value) = self.overrides.scale {
                return Some(value);
            }
        }
        if field == SQL_DESC_NUM_PREC_RADIX {
            if let Some(value) = self.overrides.num_prec_radix {
                return Some(value);
            }
        }
        if field == SQL_DESC_LENGTH {
            if let Some(value) = self.overrides.length {
                return Some(value);
            }
        }
        if field == SQL_DESC_DATETIME_INTERVAL_CODE {
            if let Some(value) = self.overrides.datetime_interval_code {
                return Some(value);
            }
        }
        if field == SQL_DESC_PARAMETER_TYPE {
            if let Some(value) = self.overrides.parameter_type {
                return Some(value);
            }
        }
        if field == SQL_DESC_UNNAMED {
            if let Some(value) = self.overrides.unnamed {
                return Some(value);
            }
        }
        match kind {
            Some(DescriptorKind::Ard) => {
                if let Some(binding) = self.binding {
                    match field {
                        SQL_DESC_CONCISE_TYPE | SQL_DESC_TYPE => {
                            return Some(SQLLEN::from(binding.target_type));
                        }
                        SQL_DESC_OCTET_LENGTH => {
                            let size = descriptor_c_type_size(binding.target_type)
                                .map_or(binding.buffer_length, |size| size as SQLLEN);
                            return Some(size);
                        }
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
                            let size = descriptor_c_type_size(parameter.value_type)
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
        // An application write through `SQLSetDescField` wins over the binding;
        // an explicit descriptor has no binding and reports only its overrides.
        if matches!(
            kind,
            Some(DescriptorKind::Ard) | Some(DescriptorKind::Apd) | None
        ) {
            let overridden = match field {
                SQL_DESC_DATA_PTR => self.overrides.data_ptr,
                SQL_DESC_INDICATOR_PTR => self.overrides.indicator_ptr,
                SQL_DESC_OCTET_LENGTH_PTR => self.overrides.octet_length_ptr,
                _ => None,
            };
            if overridden.is_some() {
                return overridden;
            }
        }
        let (value, indicator, octet_length) = match kind {
            Some(DescriptorKind::Ard) => {
                let binding = self.binding?;
                (
                    binding.target_value,
                    binding.indicator,
                    binding.octet_length,
                )
            }
            Some(DescriptorKind::Apd) => {
                let parameter = self.parameter?;
                (parameter.value, parameter.indicator, parameter.indicator)
            }
            _ => return None,
        };
        match field {
            SQL_DESC_DATA_PTR => Some(value),
            SQL_DESC_INDICATOR_PTR => Some(indicator),
            SQL_DESC_OCTET_LENGTH_PTR => Some(octet_length),
            _ => None,
        }
    }

    /// The pointer a descriptor field read reports, including the null default
    /// of an application descriptor record with no stored pointer. The three
    /// pointer record fields are valid on the ARD, APD, and an explicitly
    /// allocated descriptor and default to null, so a released binding reads
    /// back as a null pointer with `SQL_SUCCESS` rather than `HY091`. The IRD
    /// and IPD carry no application buffers and report `None`.
    pub fn pointer_attribute(
        &self,
        kind: Option<DescriptorKind>,
        field: SQLUSMALLINT,
    ) -> Option<usize> {
        if let Some(pointer) = self.descriptor_pointer(kind, field) {
            return Some(pointer);
        }
        let application_descriptor = matches!(
            kind,
            Some(DescriptorKind::Ard) | Some(DescriptorKind::Apd) | None
        );
        let pointer_field = matches!(
            field,
            SQL_DESC_DATA_PTR | SQL_DESC_INDICATOR_PTR | SQL_DESC_OCTET_LENGTH_PTR
        );
        (application_descriptor && pointer_field).then_some(0)
    }

    /// The effective `SQL_DESC_PRECISION` of an APD record for a
    /// `SQL_C_NUMERIC` source value: an application override, or the driver
    /// default ([`NUMERIC_SOURCE_PRECISION_DEFAULT`]) when unset. A precision
    /// of 0 is the C API's unset value.
    pub fn source_precision(&self) -> SQLLEN {
        match self.overrides.precision {
            Some(precision) if precision > 0 => precision,
            _ => NUMERIC_SOURCE_PRECISION_DEFAULT,
        }
    }

    /// The effective `SQL_DESC_SCALE` of an APD record for a `SQL_C_NUMERIC`
    /// source value (default 0).
    pub fn source_scale(&self) -> SQLLEN {
        self.overrides.scale.unwrap_or(0)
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

/// Header fields the application can write through `SQLSetDescField`. The
/// record count is not stored here; it is the length of the record list.
#[derive(Debug, Clone, Copy)]
struct HeaderFields {
    array_size: SQLLEN,
    bind_type: SQLLEN,
    array_status_ptr: usize,
    bind_offset_ptr: usize,
    /// `None` until an implementation descriptor's rows-processed pointer is
    /// set; the read path reports the null pointer (0) either way, and the
    /// application descriptors default to `Some(0)`.
    rows_processed_ptr: Option<usize>,
}

impl HeaderFields {
    fn defaults(kind: Option<DescriptorKind>) -> Self {
        let implementation = matches!(kind, Some(DescriptorKind::Ird) | Some(DescriptorKind::Ipd));
        Self {
            array_size: 1,
            bind_type: 0,
            array_status_ptr: 0,
            bind_offset_ptr: 0,
            rows_processed_ptr: if implementation { None } else { Some(0) },
        }
    }
}

/// The virtual record 0 (the bookmark record) of an application row
/// descriptor. It is kept apart from the 1-based records so `SQL_DESC_COUNT`
/// never includes it (ADR 0010 decisions 12 and 14). A never-written field
/// reads the generic application-record default: `SQL_C_DEFAULT`, octet length
/// 0, and the three null pointers.
#[derive(Debug, Clone, Copy, Default)]
struct BookmarkRecordFields {
    /// The written `SQL_DESC_TYPE`/`SQL_DESC_CONCISE_TYPE`; `SQLBindCol(0)`
    /// stores its C target here.
    concise_type: Option<SQLSMALLINT>,
    /// `SQL_DESC_OCTET_LENGTH`; `SQLBindCol(0)` stores its `BufferLength` here.
    octet_length: Option<SQLLEN>,
    precision: Option<SQLLEN>,
    scale: Option<SQLLEN>,
    /// `SQL_DESC_DATA_PTR`: the application's bookmark buffer. Zero is unbound.
    data_ptr: usize,
    /// `SQL_DESC_INDICATOR_PTR`: the fetch's length/indicator cell.
    indicator_ptr: usize,
    /// `SQL_DESC_OCTET_LENGTH_PTR`; `SQLBindCol(0)` sets it to the same address
    /// as the indicator, while a direct record-0 write sets it independently.
    octet_length_ptr: usize,
}

impl BookmarkRecordFields {
    /// The fetch binding this record describes, or `None` when the record is
    /// unbound. The fetch's one length/indicator cell is the indicator pointer.
    fn binding(&self) -> Option<ColumnBinding> {
        if self.data_ptr == 0 {
            return None;
        }
        Some(ColumnBinding {
            target_type: self.concise_type.unwrap_or(SQL_C_DEFAULT),
            target_value: self.data_ptr,
            buffer_length: self.octet_length.unwrap_or(0),
            indicator: self.indicator_ptr,
            // ADR 0010 decision 12: the bookmark fetch uses one length cell,
            // the indicator pointer.
            octet_length: 0,
        })
    }
}

/// A descriptor object with its own diagnostics and parent token.
pub struct Descriptor {
    kind: Option<DescriptorKind>,
    parent: usize,
    /// One record per descriptor column. A record owns the column metadata and,
    /// for an application descriptor, the application's binding.
    records: Mutex<Vec<DescriptorRecord>>,
    /// The writable header fields.
    header: Mutex<HeaderFields>,
    /// The application's column-0 bookmark record, kept apart from the 1-based
    /// records so `SQL_DESC_COUNT` is unaffected (ADR 0010 decision 14). Only
    /// an ARD or an explicitly allocated application descriptor uses it.
    bookmark: Mutex<BookmarkRecordFields>,
    pub diags: DiagSink,
}

/// The three ARD header fields a fetch needs, read under one lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeaderSnapshot {
    pub array_size: SQLLEN,
    pub bind_type: SQLLEN,
    pub bind_offset_ptr: usize,
}

impl Descriptor {
    /// One of the four implicit descriptors owned by a statement.
    pub fn implicit(kind: DescriptorKind, statement: usize) -> Self {
        Self {
            kind: Some(kind),
            parent: statement,
            records: Mutex::new(Vec::new()),
            header: Mutex::new(HeaderFields::defaults(Some(kind))),
            bookmark: Mutex::new(BookmarkRecordFields::default()),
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
            header: Mutex::new(HeaderFields::defaults(None)),
            bookmark: Mutex::new(BookmarkRecordFields::default()),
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

    /// A numeric record field `SQLGetDescRec` reports, or `None` when the field
    /// is not one of the seven fields that call retrieves.
    ///
    /// `SQL_DESC_TYPE` reports the effective record type. An application
    /// descriptor whose record was never written reports its `SQL_C_DEFAULT`
    /// (99) initialization, while an IRD record reports its column's type.
    /// `SQL_DESC_OCTET_LENGTH` is the field's byte length on every descriptor
    /// type (4 for `SQL_INTEGER`, 16 for `SQL_TYPE_TIMESTAMP`), matching
    /// `SQLGetDescField`.
    pub fn desc_rec_numeric(
        &self,
        record: &DescriptorRecord,
        field: SQLUSMALLINT,
    ) -> Option<SQLLEN> {
        match field {
            SQL_DESC_TYPE => Some(SQLLEN::from(self.desc_rec_type(record))),
            SQL_DESC_DATETIME_INTERVAL_CODE => {
                Some(SQLLEN::from(self.datetime_interval_code(record)))
            }
            SQL_DESC_OCTET_LENGTH | SQL_DESC_PRECISION | SQL_DESC_SCALE | SQL_DESC_NULLABLE => {
                record.descriptor_numeric(self.kind, field)
            }
            _ => None,
        }
    }

    /// The effective concise type of a record: an application write wins, then
    /// the role's binding, then the IRD column metadata. A record with no source
    /// reports `SQL_C_DEFAULT`, the application-descriptor initialization.
    fn effective_type(&self, record: &DescriptorRecord) -> Option<SQLSMALLINT> {
        if let Some(type_code) = record.overrides.concise_type {
            return Some(type_code);
        }
        match self.kind {
            Some(DescriptorKind::Ard) => record.binding.map(|binding| binding.target_type),
            Some(DescriptorKind::Apd) => record.parameter.map(|parameter| parameter.value_type),
            Some(DescriptorKind::Ipd) => record.parameter.map(|parameter| parameter.parameter_type),
            Some(DescriptorKind::Ird) => Some(concise_type(record.column.type_code)),
            None => None,
        }
    }

    /// `SQLGetDescRec`'s `TypePtr`: `SQL_DATETIME` for a datetime record,
    /// `SQL_INTERVAL` for an interval record, the effective concise type
    /// otherwise, and `SQL_C_DEFAULT` when nothing set it.
    fn desc_rec_type(&self, record: &DescriptorRecord) -> SQLSMALLINT {
        match self.effective_type(record) {
            Some(type_code) => verbose_type(type_code),
            None => SQL_C_DEFAULT,
        }
    }

    /// `SQLGetDescRec`'s `SubTypePtr`: the stored override, the `SQL_CODE_*`
    /// value derived from a datetime or interval concise type, and 0 for every
    /// other type.
    fn datetime_interval_code(&self, record: &DescriptorRecord) -> SQLSMALLINT {
        if let Some(code) = record.overrides.datetime_interval_code {
            return code.clamp(
                SQLLEN::from(SQLSMALLINT::MIN),
                SQLLEN::from(SQLSMALLINT::MAX),
            ) as SQLSMALLINT;
        }
        match self.effective_type(record) {
            Some(type_code) => derived_datetime_interval_code(type_code),
            None => 0,
        }
    }

    /// A numeric descriptor header field, or `None` when the field is not a
    /// header field or is undefined for this descriptor type.
    pub fn header_numeric(&self, field: SQLUSMALLINT) -> Option<SQLLEN> {
        match field {
            SQL_DESC_ALLOC_TYPE => Some(SQLLEN::from(self.alloc_type())),
            SQL_DESC_COUNT => Some(self.record_count() as SQLLEN),
            SQL_DESC_ARRAY_SIZE => Some(lock(&self.header).array_size),
            SQL_DESC_BIND_TYPE if self.supports_bind_fields() => Some(lock(&self.header).bind_type),
            _ => None,
        }
    }

    /// A pointer descriptor header field, or `None` when the field is undefined
    /// for this descriptor type. The application descriptors own the
    /// binding-pointer headers. `SQL_DESC_ROWS_PROCESSED_PTR` is `SQLULEN *`
    /// with a null-pointer default on the IRD and IPD, so an unset
    /// implementation descriptor reads back as the null pointer (0), just like
    /// an unset application descriptor.
    pub fn header_pointer(&self, field: SQLUSMALLINT) -> Option<usize> {
        match field {
            SQL_DESC_ARRAY_STATUS_PTR => Some(lock(&self.header).array_status_ptr),
            SQL_DESC_BIND_OFFSET_PTR if self.supports_bind_fields() => {
                Some(lock(&self.header).bind_offset_ptr)
            }
            SQL_DESC_ROWS_PROCESSED_PTR => Some(lock(&self.header).rows_processed_ptr.unwrap_or(0)),
            _ => None,
        }
    }

    /// `SQL_DESC_BIND_TYPE`: the row-wise element size, or `SQL_BIND_BY_COLUMN`
    /// (0) for column-wise binding.
    pub fn bind_type(&self) -> SQLLEN {
        lock(&self.header).bind_type
    }

    /// Store `SQL_DESC_BIND_TYPE` directly. This is the header the statement
    /// attributes and `SQLSetDescField` share.
    pub fn set_bind_type(&self, value: SQLLEN) {
        lock(&self.header).bind_type = value;
    }

    /// `SQL_DESC_BIND_OFFSET_PTR`: the application's binding-offset pointer, or
    /// 0 when none is set.
    pub fn bind_offset_ptr(&self) -> usize {
        lock(&self.header).bind_offset_ptr
    }

    /// Store `SQL_DESC_BIND_OFFSET_PTR` directly; 0 clears it.
    pub fn set_bind_offset_ptr(&self, pointer: usize) {
        lock(&self.header).bind_offset_ptr = pointer;
    }

    /// `SQL_DESC_ARRAY_SIZE`: the number of rows in one fetch rowset. The ARD
    /// header defaults to 1 and the statement attribute and `SQLSetDescField`
    /// share this store.
    pub fn array_size(&self) -> SQLLEN {
        lock(&self.header).array_size
    }

    /// Store `SQL_DESC_ARRAY_SIZE` directly. The statement attribute validates
    /// the value before calling this.
    pub fn set_array_size(&self, value: SQLLEN) {
        lock(&self.header).array_size = value;
    }

    /// Read `SQL_DESC_ARRAY_SIZE`, `SQL_DESC_BIND_TYPE`, and
    /// `SQL_DESC_BIND_OFFSET_PTR` under one header lock.
    pub fn header_snapshot(&self) -> HeaderSnapshot {
        let header = lock(&self.header);
        HeaderSnapshot {
            array_size: header.array_size,
            bind_type: header.bind_type,
            bind_offset_ptr: header.bind_offset_ptr,
        }
    }

    /// `SQL_DESC_ARRAY_STATUS_PTR`: the application's row-status array.
    pub fn array_status_ptr(&self) -> usize {
        lock(&self.header).array_status_ptr
    }

    /// Store `SQL_DESC_ARRAY_STATUS_PTR` directly; 0 clears it.
    pub fn set_array_status_ptr(&self, pointer: usize) {
        lock(&self.header).array_status_ptr = pointer;
    }

    /// `SQL_DESC_ROWS_PROCESSED_PTR`: the application's rows-fetched buffer.
    pub fn rows_processed_ptr(&self) -> usize {
        lock(&self.header).rows_processed_ptr.unwrap_or(0)
    }

    /// Store `SQL_DESC_ROWS_PROCESSED_PTR` directly; 0 clears it.
    pub fn set_rows_processed_ptr(&self, pointer: usize) {
        lock(&self.header).rows_processed_ptr = Some(pointer);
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

    /// `SQLCopyDesc`: replace this descriptor's state with `source`'s.
    ///
    /// Every field except `SQL_DESC_ALLOC_TYPE` is copied: the header state and
    /// the records (column metadata, the ARD binding or APD/IPD parameter
    /// state, and the application's overrides). The source's effective record
    /// fields are also stored as overrides on the copy, so the target reads the
    /// same `CONCISE_TYPE`/`TYPE`, `OCTET_LENGTH`, and pointer values whatever
    /// its own role is (an ARD binding copied to an APD reads as the APD's
    /// fields, matching `SQLSetDescField`'s override rule). The target keeps
    /// its own kind, parent, and allocation type.
    ///
    /// A record whose source presents `SQL_DESC_DATA_PTR` is checked against
    /// this (the target) descriptor's consistency rule after the copy, so an
    /// application descriptor accepts only a valid C type and an IPD only a
    /// valid SQL type, each with a matching fixed length. The first
    /// inconsistent record aborts with its `DescriptorSetError`; the target
    /// contents are undefined after the failure, as the reference allows. The
    /// source's pointer decides which records are checked: an IPD's or IRD's
    /// record never presents one, and the target read path hides a copied
    /// pointer on an IPD.
    ///
    /// An APD target (the implicit APD or an explicitly allocated descriptor
    /// that may be associated as `SQL_ATTR_APP_PARAM_DESC`) also builds
    /// executable parameter state: every copied record that presents both
    /// `SQL_DESC_DATA_PTR` and `SQL_DESC_INDICATOR_PTR` becomes a
    /// `SQL_PARAM_INPUT` binding, so a copy from an ARD makes the fetched
    /// buffer the input to a later `SQLExecute`. The C-side fields come from
    /// the copied record; the SQL-side fields are the IPD state a copy to the
    /// APD does not replace, so a record that was already bound with
    /// `SQLBindParameter` keeps its SQL type, kind, `ColumnSize`, and
    /// `DecimalDigits`, while an unbound record derives the SQL type from the
    /// copied `SQL_DESC_TYPE` and defaults the rest. A record that does not
    /// present both pointers materializes nothing. The checks above precede
    /// this step.
    pub fn copy_from(&self, source: &Descriptor) -> Result<(), DescriptorSetError> {
        let header = *lock(&source.header);
        let source_kind = source.kind();
        let target_kind = self.kind();
        // The SQL-side state is the target's pre-existing APD/IPD binding; the
        // copy replaces the records, so capture it before they are overwritten.
        let existing_parameters = self.bound_parameters();
        let mut copied_data_ptr = Vec::new();
        let records: Vec<DescriptorRecord> = source
            .records()
            .into_iter()
            .map(|record| {
                let mut copied = record.clone();
                if let Some(value) = record.descriptor_numeric(source_kind, SQL_DESC_CONCISE_TYPE) {
                    copied.overrides.concise_type = Some(value.clamp(
                        SQLLEN::from(SQLSMALLINT::MIN),
                        SQLLEN::from(SQLSMALLINT::MAX),
                    ) as SQLSMALLINT);
                }
                if let Some(value) = record.descriptor_numeric(source_kind, SQL_DESC_OCTET_LENGTH) {
                    copied.overrides.octet_length = Some(value);
                }
                let data_ptr = record.descriptor_pointer(source_kind, SQL_DESC_DATA_PTR);
                copied_data_ptr.push(data_ptr.is_some());
                if let Some(value) = data_ptr {
                    copied.overrides.data_ptr = Some(value);
                }
                if let Some(value) = record.descriptor_pointer(source_kind, SQL_DESC_INDICATOR_PTR)
                {
                    copied.overrides.indicator_ptr = Some(value);
                }
                if let Some(value) =
                    record.descriptor_pointer(source_kind, SQL_DESC_OCTET_LENGTH_PTR)
                {
                    copied.overrides.octet_length_ptr = Some(value);
                }
                copied
            })
            .collect();
        *lock(&self.header) = header;
        *lock(&self.records) = records;
        for (index, has_data_ptr) in copied_data_ptr.into_iter().enumerate() {
            if has_data_ptr {
                self.check_data_ptr_record((index + 1) as i32)?;
            }
        }
        if matches!(target_kind, Some(DescriptorKind::Apd) | None) {
            self.materialize_parameter_bindings(target_kind, &existing_parameters);
        }
        Ok(())
    }

    /// Build executable parameter state from copied records.
    ///
    /// A record whose effective `SQL_DESC_DATA_PTR` and
    /// `SQL_DESC_INDICATOR_PTR` are both present and non-zero becomes a
    /// `ParameterBinding`. The C-side fields are the copied record's
    /// `SQL_DESC_CONCISE_TYPE`, `SQL_DESC_DATA_PTR`, `SQL_DESC_OCTET_LENGTH`,
    /// and `SQL_DESC_INDICATOR_PTR`. The SQL-side fields are the IPD state a
    /// copy to the APD does not touch: a record that already carried a
    /// `ParameterBinding` (from `SQLBindParameter`) keeps its SQL type, kind,
    /// `ColumnSize`, and `DecimalDigits`; otherwise they default to the
    /// copied effective `SQL_DESC_TYPE`, `SQL_PARAM_INPUT`, 0, and 0. It is
    /// called only for an implicit or explicit APD target, after the field
    /// copy and its consistency checks.
    fn materialize_parameter_bindings(
        &self,
        kind: Option<DescriptorKind>,
        existing: &[(usize, ParameterBinding)],
    ) {
        let mut records = lock(&self.records);
        for (index, record) in records.iter_mut().enumerate() {
            let data_ptr = record.descriptor_pointer(kind, SQL_DESC_DATA_PTR);
            let indicator_ptr = record.descriptor_pointer(kind, SQL_DESC_INDICATOR_PTR);
            let (Some(value), Some(indicator)) = (data_ptr, indicator_ptr) else {
                continue;
            };
            if value == 0 || indicator == 0 {
                continue;
            }
            let value_type = record
                .descriptor_numeric(kind, SQL_DESC_CONCISE_TYPE)
                .map_or(SQL_C_DEFAULT, narrow_type_code);
            let buffer_length = record
                .descriptor_numeric(kind, SQL_DESC_OCTET_LENGTH)
                .unwrap_or(0);
            let retained = existing
                .iter()
                .find(|(number, _)| *number == index + 1)
                .map(|(_, binding)| *binding);
            let (parameter_type, parameter_kind, column_size, decimal_digits) = retained
                .map_or_else(
                    || {
                        (
                            record
                                .descriptor_numeric(kind, SQL_DESC_TYPE)
                                .map_or(SQL_C_DEFAULT, narrow_type_code),
                            SQL_PARAM_INPUT,
                            0,
                            0,
                        )
                    },
                    |binding: ParameterBinding| {
                        (
                            binding.parameter_type,
                            binding.parameter_kind,
                            binding.column_size,
                            binding.decimal_digits,
                        )
                    },
                );
            record.parameter = Some(ParameterBinding {
                value_type,
                parameter_type,
                parameter_kind,
                value,
                buffer_length,
                indicator,
                column_size,
                decimal_digits,
                source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
                source_scale: 0,
            });
        }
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
    ///
    /// Returns false, leaving the existing records untouched, when a column's
    /// nullability is malformed (present outside the three ODBC values). The
    /// caller reports such a reply as `HY000` and installs no result.
    pub fn materialize(&self, columns: &[Column]) -> bool {
        if columns
            .iter()
            .any(|column| column_nullability(column).is_none())
        {
            return false;
        }
        let mut records = lock(&self.records);
        records.clear();
        records.extend(columns.iter().cloned().map(DescriptorRecord::metadata));
        true
    }

    /// Bind one column to an application buffer, replacing an earlier binding
    /// for the same column. The record for the column is created (with empty
    /// metadata) when the descriptor does not have one yet, so the record
    /// count grows to the highest bound column. Descriptor column 0 is the
    /// bookmark, which `SQLBindCol` rejects, so it creates no record.
    ///
    /// `ColumnNumber` is a `SQLUSMALLINT`, but the ARD `SQL_DESC_COUNT` header
    /// is a `SQLSMALLINT`, so a number above `SQLSMALLINT::MAX` is an invalid
    /// descriptor index. The check runs before the record list grows, so one
    /// high bind cannot size it.
    pub fn bind_column(
        &self,
        column_number: SQLUSMALLINT,
        binding: ColumnBinding,
    ) -> Result<(), DescriptorSetError> {
        let Some(index) = usize::from(column_number).checked_sub(1) else {
            return Ok(());
        };
        if column_number > SQLSMALLINT::MAX as SQLUSMALLINT {
            return Err(DescriptorSetError::InvalidIndex);
        }
        let mut records = lock(&self.records);
        while records.len() <= index {
            records.push(DescriptorRecord::metadata(Column::default()));
        }
        records[index].binding = Some(binding);
        // A new binding replaces the whole application buffer binding, so a
        // stale `SQLSetDescRec`/`SQLSetDescField` override cannot keep the old
        // type, length, or pointers in front of it.
        records[index].overrides.clear_binding();
        Ok(())
    }

    /// Write the column-0 bookmark record from a `SQLBindCol(0)` binding. It is
    /// stored apart from the 1-based records, so `SQL_DESC_COUNT` is unchanged
    /// (ADR 0010 decision 14). The bind sets both pointer records from
    /// `StrLen_or_IndPtr`, so the indicator and octet-length pointers hold the
    /// same address.
    pub fn bind_bookmark(&self, binding: ColumnBinding) {
        *lock(&self.bookmark) = BookmarkRecordFields {
            concise_type: Some(binding.target_type),
            octet_length: Some(binding.buffer_length),
            precision: None,
            scale: None,
            data_ptr: binding.target_value,
            indicator_ptr: binding.indicator,
            octet_length_ptr: binding.indicator,
        };
    }

    /// Release the column-0 bookmark record. Unbinding it when nothing is
    /// bound is a no-op.
    pub fn unbind_bookmark(&self) {
        *lock(&self.bookmark) = BookmarkRecordFields::default();
    }

    /// The bookmark binding an application fetch fills, or `None` when the
    /// record is unbound. A record written while `SQL_UB_OFF` is stored but is
    /// not an active fetch binding: the fetch writes no column-0 cell and does
    /// not error while the effective mode is off (ADR 0010 decision 14).
    pub fn bookmark_binding(&self, mode: BookmarkMode) -> Option<ColumnBinding> {
        if mode == BookmarkMode::Off {
            return None;
        }
        lock(&self.bookmark).binding()
    }

    /// The virtual record 0 (the bookmark record) as the descriptor readers see
    /// it.
    ///
    /// The IRD record is shaped by the effective `SQL_ATTR_USE_BOOKMARKS` mode:
    /// variable bookmarks are `SQL_BINARY` with an octet length of 8, fixed
    /// bookmarks `SQL_INTEGER` with 4. The name is empty, the column is
    /// unnamed and nullable, and the precision/scale/display size follow the
    /// frozen table (0/0/16 and 10/0/11). An ARD or explicitly allocated
    /// descriptor record reports its stored application fields, defaulting to
    /// `SQL_C_DEFAULT`, octet length 0, and null pointers.
    pub fn bookmark_record(&self, mode: BookmarkMode) -> DescriptorRecord {
        if self.kind == Some(DescriptorKind::Ird) {
            let variable = mode == BookmarkMode::Variable;
            let column = Column {
                type_code: i32::from(if variable { SQL_BINARY } else { SQL_INTEGER }),
                // The character column size: binary 8 bytes is 8 characters,
                // integer 10 digits is 10.
                column_size: if variable { 8 } else { 10 },
                nullable: true,
                ..Column::default()
            };
            return DescriptorRecord::metadata(column);
        }
        let stored = *lock(&self.bookmark);
        let mut record = DescriptorRecord::metadata(Column::default());
        record.overrides.concise_type = stored.concise_type;
        record.overrides.octet_length = stored.octet_length;
        record.overrides.precision = stored.precision;
        record.overrides.scale = stored.scale;
        record
    }

    /// A numeric record-0 field, or `None` when this descriptor has no bookmark
    /// record or the field is not one of its numeric fields.
    pub fn bookmark_numeric(&self, mode: BookmarkMode, field: SQLUSMALLINT) -> Option<SQLLEN> {
        if self.kind == Some(DescriptorKind::Ird) {
            return self.bookmark_record(mode).numeric_attribute(field);
        }
        if !matches!(self.kind, Some(DescriptorKind::Ard) | None) {
            return None;
        }
        let stored = *lock(&self.bookmark);
        Some(match field {
            SQL_DESC_TYPE => {
                SQLLEN::from(verbose_type(stored.concise_type.unwrap_or(SQL_C_DEFAULT)))
            }
            SQL_DESC_CONCISE_TYPE => SQLLEN::from(stored.concise_type.unwrap_or(SQL_C_DEFAULT)),
            SQL_DESC_OCTET_LENGTH | SQL_COLUMN_LENGTH | SQL_DESC_LENGTH => {
                stored.octet_length.unwrap_or(0)
            }
            SQL_DESC_PRECISION | SQL_COLUMN_PRECISION => stored.precision.unwrap_or(0),
            SQL_DESC_SCALE | SQL_COLUMN_SCALE => stored.scale.unwrap_or(0),
            _ => return None,
        })
    }

    /// A pointer record-0 field of an application descriptor. The three pointer
    /// fields are exposed separately; the IRD has none.
    pub fn bookmark_pointer(&self, field: SQLUSMALLINT) -> Option<usize> {
        if !matches!(self.kind, Some(DescriptorKind::Ard) | None) {
            return None;
        }
        let stored = *lock(&self.bookmark);
        match field {
            SQL_DESC_DATA_PTR => Some(stored.data_ptr),
            SQL_DESC_INDICATOR_PTR => Some(stored.indicator_ptr),
            SQL_DESC_OCTET_LENGTH_PTR => Some(stored.octet_length_ptr),
            _ => None,
        }
    }

    /// `SQLSetDescField` for record 0 of an application descriptor: write one
    /// numeric or pointer field. A non-null `SQL_DESC_DATA_PTR` installs or
    /// replaces the bookmark binding and a null one unbinds it;
    /// `SQL_DESC_COUNT` is never touched. An APD, IPD, or IRD rejects record 0.
    fn set_bookmark_field(
        &self,
        field: SQLUSMALLINT,
        value: &DescriptorFieldValue,
    ) -> Result<(), DescriptorSetError> {
        if !matches!(self.kind, Some(DescriptorKind::Ard) | None) {
            return Err(DescriptorSetError::InvalidIndex);
        }
        match value {
            DescriptorFieldValue::Integer(value) => {
                let mut stored = lock(&self.bookmark);
                match field {
                    SQL_DESC_CONCISE_TYPE | SQL_DESC_TYPE => {
                        stored.concise_type = Some(narrow_type_code(*value));
                    }
                    SQL_DESC_OCTET_LENGTH => stored.octet_length = Some(*value),
                    SQL_DESC_PRECISION => stored.precision = Some(*value),
                    SQL_DESC_SCALE => stored.scale = Some(*value),
                    _ => return Err(DescriptorSetError::InvalidIdentifier),
                }
            }
            DescriptorFieldValue::Pointer(pointer) => {
                if field == SQL_DESC_DATA_PTR {
                    self.check_bookmark_data_ptr()?;
                }
                let mut stored = lock(&self.bookmark);
                match field {
                    SQL_DESC_DATA_PTR => stored.data_ptr = *pointer,
                    SQL_DESC_INDICATOR_PTR => stored.indicator_ptr = *pointer,
                    SQL_DESC_OCTET_LENGTH_PTR => stored.octet_length_ptr = *pointer,
                    _ => return Err(DescriptorSetError::InvalidIdentifier),
                }
            }
            DescriptorFieldValue::Text(_) => return Err(DescriptorSetError::InvalidIdentifier),
        }
        Ok(())
    }

    /// `SQLSetDescRec` for record 0 of an application descriptor: write the
    /// type, length, precision, scale, and three pointer fields at once. A null
    /// `DataPtr` unbinds the record but still stores the other fields; the
    /// record count never changes.
    #[allow(clippy::too_many_arguments)]
    fn set_bookmark_rec(
        &self,
        type_code: SQLSMALLINT,
        sub_type: SQLSMALLINT,
        length: SQLLEN,
        precision: SQLSMALLINT,
        scale: SQLSMALLINT,
        data_ptr: Option<usize>,
        octet_length_ptr: Option<usize>,
        indicator_ptr: Option<usize>,
    ) -> Result<(), DescriptorSetError> {
        if !matches!(self.kind, Some(DescriptorKind::Ard) | None) {
            return Err(DescriptorSetError::InvalidIndex);
        }
        let datetime_interval_code =
            matches!(type_code, SQL_DATETIME | SQL_INTERVAL_TYPE_CODE).then_some(sub_type);
        self.check_data_ptr_values(
            Some(type_code),
            Some(length),
            datetime_interval_code,
            Some(SQLLEN::from(precision)),
            Some(SQLLEN::from(scale)),
        )?;
        let mut stored = lock(&self.bookmark);
        stored.concise_type = Some(concise_type_for_subtype(type_code, sub_type));
        stored.octet_length = Some(length);
        stored.precision = Some(SQLLEN::from(precision));
        stored.scale = Some(SQLLEN::from(scale));
        stored.data_ptr = data_ptr.unwrap_or(0);
        stored.octet_length_ptr = octet_length_ptr.unwrap_or(0);
        stored.indicator_ptr = indicator_ptr.unwrap_or(0);
        Ok(())
    }

    /// The record-0 `SQL_DESC_DATA_PTR` consistency check, using the record's
    /// own declared type, length, precision, and scale.
    fn check_bookmark_data_ptr(&self) -> Result<(), DescriptorSetError> {
        let stored = *lock(&self.bookmark);
        self.check_data_ptr_values(
            Some(stored.concise_type.unwrap_or(SQL_C_DEFAULT)),
            Some(stored.octet_length.unwrap_or(0)),
            None,
            Some(stored.precision.unwrap_or(0)),
            Some(stored.scale.unwrap_or(0)),
        )
    }

    /// Bind one parameter on the APD, replacing an earlier binding for the same
    /// parameter number. The record list grows to the highest bound parameter,
    /// so `SQL_DESC_COUNT` equals the number of bound parameters.
    ///
    /// `ParameterNumber` is a `SQLUSMALLINT`, but the APD and IPD
    /// `SQL_DESC_COUNT` headers are `SQLSMALLINT`, so a number above
    /// `SQLSMALLINT::MAX` is an invalid descriptor index. The check runs before
    /// the record list grows, so one high bind cannot size it.
    pub fn bind_parameter(
        &self,
        parameter_number: SQLUSMALLINT,
        binding: ParameterBinding,
    ) -> Result<(), DescriptorSetError> {
        let Some(index) = usize::from(parameter_number).checked_sub(1) else {
            return Ok(());
        };
        if parameter_number > SQLSMALLINT::MAX as SQLUSMALLINT {
            return Err(DescriptorSetError::InvalidIndex);
        }
        let mut records = lock(&self.records);
        while records.len() <= index {
            records.push(DescriptorRecord::metadata(Column::default()));
        }
        records[index].parameter = Some(binding);
        Ok(())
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

    /// The bound parameters in ascending number order. Each binding carries
    /// the record's effective APD source precision and scale, which govern a
    /// `SQL_C_NUMERIC` input value; `ColumnSize`/`DecimalDigits` describe the
    /// IPD target and do not supply the source scale.
    pub fn bound_parameters(&self) -> Vec<(usize, ParameterBinding)> {
        lock(&self.records)
            .iter()
            .enumerate()
            .filter_map(|(index, record)| {
                record.parameter.map(|mut binding| {
                    binding.source_precision = record.source_precision();
                    binding.source_scale = record.source_scale();
                    (index + 1, binding)
                })
            })
            .collect()
    }

    /// Release one column's binding. Unbinding a column that was not bound is
    /// a no-op. Only unbinding the count record (the column whose number equals
    /// `SQL_DESC_COUNT`) drops the count: the trailing records that are not
    /// effectively bound are removed, so `SQL_DESC_COUNT` becomes the highest
    /// remaining bound column. A metadata-only record does not keep the count.
    /// Unbinding a column below the count record leaves the count unchanged.
    pub fn unbind_column(&self, column_number: SQLUSMALLINT) {
        let Some(index) = usize::from(column_number).checked_sub(1) else {
            return;
        };
        let mut records = lock(&self.records);
        if let Some(record) = records.get_mut(index) {
            // Release the whole application buffer binding: a record bound
            // through `SQLSetDescRec`/`SQLSetDescField` carries its binding in
            // `overrides`, so clearing only `binding` would leave it effective.
            record.binding = None;
            record.overrides.clear_binding();
        }
        if usize::from(column_number) == records.len() {
            while records
                .last()
                .is_some_and(|record| record.effective_column_binding().is_none())
            {
                records.pop();
            }
        }
    }

    /// Release every column binding (`SQLFreeStmt(SQL_UNBIND)`). The records
    /// are cleared, so the ARD's `SQL_DESC_COUNT` returns to 0.
    pub fn clear_bindings(&self) {
        lock(&self.records).clear();
        *lock(&self.bookmark) = BookmarkRecordFields::default();
    }

    /// The bound columns in ascending column order, with a binding attached.
    ///
    /// A record bound by `SQLBindCol` contributes its stored binding. A record
    /// whose `SQL_DESC_DATA_PTR` was written directly (`SQLSetDescRec` or
    /// `SQLSetDescField`) contributes a synthesized binding, so the fetch
    /// honors descriptor-record binds as well as `SQLBindCol`. Per-record
    /// pointer and type overrides win over the stored binding.
    pub fn bound_columns(&self) -> Vec<(usize, ColumnBinding)> {
        lock(&self.records)
            .iter()
            .enumerate()
            .filter_map(|(index, record)| {
                record
                    .effective_column_binding()
                    .map(|binding| (index + 1, binding))
            })
            .collect()
    }

    /// The ANSI `SQL_DESC_NAME` gate for a text write, applied before the text
    /// is read.
    ///
    /// Field validity outranks the identifier-length rule: an IRD is `HY016`, a
    /// descriptor that is not an IPD is `HY091`, and a record below 1 is
    /// `07009`. On a valid IPD record, an explicit `BufferLength` above
    /// `MAX_IDENTIFIER_LEN` is `22001`; the limit itself is accepted, and
    /// `SQL_NTS` is exempt because the length is not known before the scan.
    pub fn check_name_field(
        &self,
        rec_number: i32,
        buffer_length: SQLINTEGER,
    ) -> Result<(), DescriptorSetError> {
        if self.kind == Some(DescriptorKind::Ird) {
            return Err(DescriptorSetError::ImplementationRow);
        }
        if rec_number <= 0 {
            return Err(DescriptorSetError::InvalidIndex);
        }
        if self.kind != Some(DescriptorKind::Ipd) {
            return Err(DescriptorSetError::InvalidIdentifier);
        }
        if buffer_length != SQLINTEGER::from(SQL_NTS) && buffer_length > MAX_IDENTIFIER_LEN {
            return Err(DescriptorSetError::StringRightTruncated);
        }
        Ok(())
    }

    /// The `SQL_DESC_DATA_PTR` consistency check (`HY021`) for one stored record.
    ///
    /// The check runs on every `SQL_DESC_DATA_PTR` write of an ARD, APD,
    /// explicitly allocated application descriptor, or IPD; it never runs on an
    /// IRD. The declared type is the record's effective type (an application
    /// write, a `SQLBindCol`/`SQLBindParameter` binding, a copied record, or
    /// `SQL_C_DEFAULT` when nothing established one), and the declared length,
    /// datetime/interval code, precision, and scale are the record's effective
    /// fields when a source established them. An application descriptor accepts
    /// the known C types and the verbose datetime/interval codes; an IPD
    /// requires a known SQL type. A negative length, a length that disagrees
    /// with a fixed-size type, or an inconsistent datetime code, precision, or
    /// scale is `HY021`. Record 0 runs the bookmark record's check on an
    /// application descriptor; an APD or IPD rejects it.
    pub fn check_data_ptr_record(&self, rec_number: i32) -> Result<(), DescriptorSetError> {
        self.check_data_ptr_index(rec_number)?;
        if rec_number == 0 {
            if !matches!(self.kind, Some(DescriptorKind::Ard) | None) {
                return Err(DescriptorSetError::InvalidIndex);
            }
            return self.check_bookmark_data_ptr();
        }
        let index = (rec_number as usize) - 1;
        let records = self.records();
        let fresh;
        let record = match records.get(index) {
            Some(record) => record,
            None => {
                fresh = DescriptorRecord::metadata(Column::default());
                &fresh
            }
        };
        self.check_data_ptr_values(
            self.effective_type(record),
            self.declared_octet_length(record),
            Some(self.datetime_interval_code(record)),
            self.declared_precision(record),
            self.declared_scale(record),
        )
    }

    /// The field and index errors that precede the type and length rules:
    /// `HY016` for an IRD, then `07009` for a negative record. Record 0 (the
    /// bookmark record) is resolved by the caller.
    fn check_data_ptr_index(&self, rec_number: i32) -> Result<(), DescriptorSetError> {
        if self.kind == Some(DescriptorKind::Ird) {
            return Err(DescriptorSetError::ImplementationRow);
        }
        if rec_number < 0 {
            return Err(DescriptorSetError::InvalidIndex);
        }
        Ok(())
    }

    /// The value rules shared by every consistency-check trigger: type
    /// validity, octet length, then the reference's datetime/interval code,
    /// numeric precision/scale, and seconds-precision bullets, in that order.
    /// The declared values are the record's effective fields for a
    /// `SQL_DESC_DATA_PTR` write, or the incoming `Type`/`SubType`/
    /// `Length`/`Precision`/`Scale` for `SQLSetDescRec`.
    ///
    /// The reference's valid-type rule admits ODBC C or SQL types; the verbose
    /// `SQL_DATETIME`/`SQL_INTERVAL` `SQL_DESC_TYPE` codes are accepted here
    /// rather than widening `is_known_c_type`, whose outcome `SQLBindCol`'s
    /// `HY003` depends on. A declared precision of 0 is the C API's unset
    /// default and makes no range comparison; an absent value skips its rule.
    fn check_data_ptr_values(
        &self,
        type_code: Option<SQLSMALLINT>,
        length: Option<SQLLEN>,
        datetime_interval_code: Option<SQLSMALLINT>,
        precision: Option<SQLLEN>,
        scale: Option<SQLLEN>,
    ) -> Result<(), DescriptorSetError> {
        let ipd = self.kind == Some(DescriptorKind::Ipd);
        let type_code = match type_code {
            Some(type_code) => type_code,
            // An IPD record has no `SQL_C_DEFAULT`; it must declare a SQL type.
            None if ipd => return Err(DescriptorSetError::InconsistentData),
            None => SQL_C_DEFAULT,
        };
        let valid = if ipd {
            is_known_sql_type(type_code)
        } else {
            is_known_c_type(type_code) || matches!(type_code, SQL_DATETIME | SQL_INTERVAL_TYPE_CODE)
        };
        if !valid {
            return Err(DescriptorSetError::InconsistentData);
        }
        // A stored verbose type reads its code from the declared value (0 when
        // no source established one); a concise datetime/interval type derives
        // its code the way `SQLGetDescRec` reports it. The fixed-size lookup
        // uses this effective concise type so a verbose `SQL_DATETIME` or
        // `SQL_INTERVAL` is not read as the same-numbered concise type.
        let concise_type = concise_type_for_subtype(type_code, datetime_interval_code.unwrap_or(0));
        if let Some(length) = length {
            if length < 0 {
                return Err(DescriptorSetError::InconsistentData);
            }
            let fixed = if ipd {
                fixed_sql_type_size(concise_type)
            } else {
                descriptor_c_type_size(concise_type).map(|size| size as SQLLEN)
            };
            if fixed.is_some_and(|size| size != length) {
                return Err(DescriptorSetError::InconsistentData);
            }
        }
        let datetime_interval_code =
            datetime_interval_code.unwrap_or_else(|| derived_datetime_interval_code(concise_type));
        let valid_code = match verbose_type(concise_type) {
            SQL_DATETIME => matches!(
                datetime_interval_code,
                SQL_CODE_DATE | SQL_CODE_TIME | SQL_CODE_TIMESTAMP
            ),
            SQL_INTERVAL_TYPE_CODE => (1..=13).contains(&datetime_interval_code),
            _ => true,
        };
        if !valid_code {
            return Err(DescriptorSetError::InconsistentData);
        }
        if let Some((max_precision, scale_rule)) = numeric_consistency_bounds(type_code) {
            if let Some(precision) = precision {
                if precision < 0 || precision > max_precision {
                    return Err(DescriptorSetError::InconsistentData);
                }
            }
            if let Some(scale) = scale {
                match scale_rule {
                    NumericScale::Zero => {
                        if scale != 0 {
                            return Err(DescriptorSetError::InconsistentData);
                        }
                    }
                    NumericScale::Decimal => {
                        if !(0..=38).contains(&scale)
                            || precision.is_some_and(|precision| precision > 0 && scale > precision)
                        {
                            return Err(DescriptorSetError::InconsistentData);
                        }
                    }
                    NumericScale::Unchecked => {}
                }
            }
        }
        if has_seconds_precision(concise_type) {
            if let Some(precision) = precision {
                if !(0..=9).contains(&precision) {
                    return Err(DescriptorSetError::InconsistentData);
                }
            }
        }
        Ok(())
    }

    /// The record's declared `SQL_DESC_OCTET_LENGTH` for the consistency check,
    /// or `None` when no source establishes one.
    ///
    /// An application field write declares the length everywhere. An implicit
    /// ARD/APD binding declares the C type's fixed size, or its buffer length
    /// for a variable-length target (`BufferLength` is ignored for fixed-size
    /// targets and may be 0); a `SQLBindParameter` binding is treated the same
    /// way. The IPD's record is the parameter's SQL description, so only an
    /// explicit write declares a length there.
    fn declared_octet_length(&self, record: &DescriptorRecord) -> Option<SQLLEN> {
        if let Some(length) = record.overrides.octet_length {
            return Some(length);
        }
        match self.kind {
            Some(DescriptorKind::Ard) => record.binding.map(|binding| {
                descriptor_c_type_size(binding.target_type)
                    .map_or(binding.buffer_length, |size| size as SQLLEN)
            }),
            Some(DescriptorKind::Apd) => record.parameter.map(|parameter| {
                descriptor_c_type_size(parameter.value_type)
                    .map_or(parameter.buffer_length, |size| size as SQLLEN)
            }),
            None | Some(DescriptorKind::Ird) | Some(DescriptorKind::Ipd) => None,
        }
    }

    /// The record's declared `SQL_DESC_PRECISION` for the consistency check:
    /// an application field write, else the APD/IPD parameter binding's
    /// `ColumnSize`, else `None`. The column-derived metadata is not a declared
    /// value here.
    fn declared_precision(&self, record: &DescriptorRecord) -> Option<SQLLEN> {
        if let Some(precision) = record.overrides.precision {
            return Some(precision);
        }
        match self.kind {
            Some(DescriptorKind::Apd) | Some(DescriptorKind::Ipd) => {
                record.parameter.map(|parameter| parameter.column_size)
            }
            Some(DescriptorKind::Ard) | Some(DescriptorKind::Ird) | None => None,
        }
    }

    /// The record's declared `SQL_DESC_SCALE` for the consistency check: an
    /// application field write, else the APD/IPD parameter binding's
    /// `DecimalDigits`, else `None`.
    fn declared_scale(&self, record: &DescriptorRecord) -> Option<SQLLEN> {
        if let Some(scale) = record.overrides.scale {
            return Some(scale);
        }
        match self.kind {
            Some(DescriptorKind::Apd) | Some(DescriptorKind::Ipd) => {
                record.parameter.map(|parameter| parameter.decimal_digits)
            }
            Some(DescriptorKind::Ard) | Some(DescriptorKind::Ird) | None => None,
        }
    }

    /// `SQLSetDescField`: write one header or record field.
    ///
    /// The `RecNumber` argument is ignored for header fields. Record fields use
    /// a 1-based number; record 0 is the bookmark record of an application
    /// descriptor (ADR 0010 decision 14), while an APD or IPD rejects it. An
    /// implementation row descriptor accepts only its two pointer headers. A
    /// record field write grows the record list so `SQL_DESC_COUNT` follows the
    /// highest written record; a bookmark-record write never changes it.
    pub fn set_field(
        &self,
        rec_number: i32,
        field: SQLUSMALLINT,
        value: DescriptorFieldValue,
    ) -> Result<(), DescriptorSetError> {
        // An IRD is read-only except for its two pointer headers. The reference
        // spells this out as HY016 and names the two exceptions.
        if self.kind == Some(DescriptorKind::Ird)
            && !matches!(
                field,
                SQL_DESC_ARRAY_STATUS_PTR | SQL_DESC_ROWS_PROCESSED_PTR
            )
        {
            return Err(DescriptorSetError::ImplementationRow);
        }

        if is_header_field(field) {
            return self.set_header_field(field, &value);
        }

        if rec_number < 0 {
            return Err(DescriptorSetError::InvalidIndex);
        }
        // Record 0 is the bookmark record of an application descriptor.
        if rec_number == 0 {
            return self.set_bookmark_field(field, &value);
        }
        let index = (rec_number as usize) - 1;
        // Every `SQL_DESC_DATA_PTR` write runs the consistency check after the
        // IRD and record-index errors above. On an IPD the write only forces
        // the check and stores nothing; the other record pointer fields keep
        // their field-validity outcome.
        if field == SQL_DESC_DATA_PTR {
            self.check_data_ptr_record(rec_number)?;
            if self.kind == Some(DescriptorKind::Ipd) {
                return Ok(());
            }
        }
        match value {
            DescriptorFieldValue::Integer(value) => self.set_record_numeric(index, field, value),
            DescriptorFieldValue::Pointer(value) => self.set_record_pointer(index, field, value),
            DescriptorFieldValue::Text(text) => self.set_record_text(index, field, text),
        }
    }

    fn set_header_field(
        &self,
        field: SQLUSMALLINT,
        value: &DescriptorFieldValue,
    ) -> Result<(), DescriptorSetError> {
        match field {
            SQL_DESC_ALLOC_TYPE => Err(DescriptorSetError::ReadOnly),
            SQL_DESC_COUNT => {
                let DescriptorFieldValue::Integer(count) = value else {
                    return Err(DescriptorSetError::InvalidIdentifier);
                };
                if *count < 0 {
                    return Err(DescriptorSetError::InvalidIndex);
                }
                // SQL_DESC_COUNT is a SQLSMALLINT; bound the record list so a
                // malformed value cannot allocate an unbounded vector.
                let count = (*count).min(SQLLEN::from(SQLSMALLINT::MAX)) as usize;
                let mut records = lock(&self.records);
                records.resize_with(count, || DescriptorRecord::metadata(Column::default()));
                Ok(())
            }
            SQL_DESC_ARRAY_SIZE => {
                // The IPD does not define ARRAY_SIZE.
                if self.kind == Some(DescriptorKind::Ipd) {
                    return Err(DescriptorSetError::InvalidIdentifier);
                }
                let DescriptorFieldValue::Integer(size) = value else {
                    return Err(DescriptorSetError::InvalidIdentifier);
                };
                // The fetch rowset size is host-capped so the per-fetch row
                // status array cannot grow without bound.
                if *size > MAX_ROW_ARRAY_SIZE as SQLLEN {
                    return Err(DescriptorSetError::InvalidValue);
                }
                lock(&self.header).array_size = *size;
                Ok(())
            }
            SQL_DESC_BIND_TYPE => {
                if !self.supports_bind_fields() {
                    return Err(DescriptorSetError::InvalidIdentifier);
                }
                let DescriptorFieldValue::Integer(bind_type) = value else {
                    return Err(DescriptorSetError::InvalidIdentifier);
                };
                lock(&self.header).bind_type = *bind_type;
                Ok(())
            }
            SQL_DESC_ARRAY_STATUS_PTR => {
                let DescriptorFieldValue::Pointer(pointer) = value else {
                    return Err(DescriptorSetError::InvalidIdentifier);
                };
                lock(&self.header).array_status_ptr = *pointer;
                Ok(())
            }
            SQL_DESC_BIND_OFFSET_PTR => {
                if !self.supports_bind_fields() {
                    return Err(DescriptorSetError::InvalidIdentifier);
                }
                let DescriptorFieldValue::Pointer(pointer) = value else {
                    return Err(DescriptorSetError::InvalidIdentifier);
                };
                lock(&self.header).bind_offset_ptr = *pointer;
                Ok(())
            }
            SQL_DESC_ROWS_PROCESSED_PTR => {
                let DescriptorFieldValue::Pointer(pointer) = value else {
                    return Err(DescriptorSetError::InvalidIdentifier);
                };
                lock(&self.header).rows_processed_ptr = Some(*pointer);
                Ok(())
            }
            _ => Err(DescriptorSetError::InvalidIdentifier),
        }
    }

    fn set_record_numeric(
        &self,
        index: usize,
        field: SQLUSMALLINT,
        value: SQLLEN,
    ) -> Result<(), DescriptorSetError> {
        match field {
            SQL_DESC_CONCISE_TYPE | SQL_DESC_TYPE => {
                let type_code = value.clamp(
                    SQLLEN::from(SQLSMALLINT::MIN),
                    SQLLEN::from(SQLSMALLINT::MAX),
                ) as SQLSMALLINT;
                let mut records = lock(&self.records);
                grow_records(&mut records, index);
                records[index].overrides.concise_type = Some(type_code);
                Ok(())
            }
            SQL_DESC_OCTET_LENGTH => {
                let mut records = lock(&self.records);
                grow_records(&mut records, index);
                records[index].overrides.octet_length = Some(value);
                Ok(())
            }
            SQL_DESC_PRECISION => {
                let mut records = lock(&self.records);
                grow_records(&mut records, index);
                records[index].overrides.precision = Some(value);
                Ok(())
            }
            SQL_DESC_SCALE => {
                let mut records = lock(&self.records);
                grow_records(&mut records, index);
                records[index].overrides.scale = Some(value);
                Ok(())
            }
            SQL_DESC_NUM_PREC_RADIX => {
                let mut records = lock(&self.records);
                grow_records(&mut records, index);
                records[index].overrides.num_prec_radix = Some(value);
                Ok(())
            }
            SQL_DESC_LENGTH => {
                let mut records = lock(&self.records);
                grow_records(&mut records, index);
                records[index].overrides.length = Some(value);
                Ok(())
            }
            SQL_DESC_DATETIME_INTERVAL_CODE => {
                let mut records = lock(&self.records);
                grow_records(&mut records, index);
                records[index].overrides.datetime_interval_code = Some(value);
                Ok(())
            }
            // PARAMETER_TYPE and UNNAMED are IPD-only record fields; the ARD,
            // APD, and an explicit application descriptor report HY091.
            SQL_DESC_PARAMETER_TYPE if self.kind == Some(DescriptorKind::Ipd) => {
                let mut records = lock(&self.records);
                grow_records(&mut records, index);
                records[index].overrides.parameter_type = Some(value);
                Ok(())
            }
            SQL_DESC_UNNAMED if self.kind == Some(DescriptorKind::Ipd) => {
                // The reference's SQLSTATE table: SQL_NAMED is HY092.
                if value == SQL_NAMED {
                    return Err(DescriptorSetError::InvalidAttribute);
                }
                let mut records = lock(&self.records);
                grow_records(&mut records, index);
                records[index].overrides.unnamed = Some(value);
                Ok(())
            }
            _ => Err(DescriptorSetError::InvalidIdentifier),
        }
    }

    fn set_record_pointer(
        &self,
        index: usize,
        field: SQLUSMALLINT,
        value: usize,
    ) -> Result<(), DescriptorSetError> {
        // The record pointer fields belong to the application descriptors; an
        // explicit descriptor stores them in the same shape.
        if !matches!(
            self.kind,
            Some(DescriptorKind::Ard) | Some(DescriptorKind::Apd) | None
        ) {
            return Err(DescriptorSetError::InvalidIdentifier);
        }
        let mut records = lock(&self.records);
        grow_records(&mut records, index);
        match field {
            SQL_DESC_DATA_PTR => records[index].overrides.data_ptr = Some(value),
            SQL_DESC_INDICATOR_PTR => records[index].overrides.indicator_ptr = Some(value),
            SQL_DESC_OCTET_LENGTH_PTR => records[index].overrides.octet_length_ptr = Some(value),
            _ => return Err(DescriptorSetError::InvalidIdentifier),
        }
        Ok(())
    }

    fn set_record_text(
        &self,
        index: usize,
        field: SQLUSMALLINT,
        text: String,
    ) -> Result<(), DescriptorSetError> {
        // SQL_DESC_NAME is writable only on an IPD (a named parameter).
        if field != SQL_DESC_NAME || self.kind != Some(DescriptorKind::Ipd) {
            return Err(DescriptorSetError::InvalidIdentifier);
        }
        // A `BufferLength` that counts the terminator includes the caller's
        // trailing NUL; store the name without it.
        let mut text = text;
        if text.ends_with('\0') {
            text.pop();
        }
        let mut records = lock(&self.records);
        grow_records(&mut records, index);
        records[index].overrides.name = Some(text);
        Ok(())
    }

    /// `SQLSetDescRec`: write one record's binding fields in a single call.
    ///
    /// The call sets `SQL_DESC_TYPE`/`SQL_DESC_CONCISE_TYPE`,
    /// `SQL_DESC_DATETIME_INTERVAL_CODE`, `SQL_DESC_OCTET_LENGTH`,
    /// `SQL_DESC_PRECISION`, `SQL_DESC_SCALE`, and the data, octet-length, and
    /// indicator pointers; a record past the count grows `SQL_DESC_COUNT` to
    /// it. For a `SQL_DATETIME` or `SQL_INTERVAL` `Type`, `SubType` becomes
    /// `SQL_DESC_DATETIME_INTERVAL_CODE` and the concise type is derived from
    /// the pair; any other type clears the code to 0. The incoming `Type` and
    /// `Length` are the declared values for the `SQL_DESC_DATA_PTR` consistency
    /// check, which runs on an ARD, APD, explicitly allocated descriptor, or
    /// IPD before anything is written. A null `DataPtr` releases the record on
    /// an ARD or an explicitly allocated descriptor, so the count shrinks; on
    /// an APD it records a null pointer instead (the reference unbinds only an
    /// ARD column), and on an IPD the pointer is not stored. Record 0 is the
    /// bookmark record of an application descriptor: a null `DataPtr` unbinds
    /// it without changing the count (ADR 0010 decision 14). A negative record
    /// is `07009`; APD and IPD record 0 are `07009`; an IRD is `HY016`.
    #[allow(clippy::too_many_arguments)]
    pub fn set_desc_rec(
        &self,
        rec_number: i32,
        type_code: SQLSMALLINT,
        sub_type: SQLSMALLINT,
        length: SQLLEN,
        precision: SQLSMALLINT,
        scale: SQLSMALLINT,
        data_ptr: Option<usize>,
        octet_length_ptr: Option<usize>,
        indicator_ptr: Option<usize>,
    ) -> Result<(), DescriptorSetError> {
        // Field and index errors precede the consistency check, which uses the
        // values this call declares rather than the stale record. `SubType` is
        // the datetime/interval code only for a verbose datetime/interval
        // `Type`; every other type derives its code from the concise type.
        self.check_data_ptr_index(rec_number)?;
        if rec_number == 0 {
            return self.set_bookmark_rec(
                type_code,
                sub_type,
                length,
                precision,
                scale,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            );
        }
        let datetime_interval_code =
            matches!(type_code, SQL_DATETIME | SQL_INTERVAL_TYPE_CODE).then_some(sub_type);
        self.check_data_ptr_values(
            Some(type_code),
            Some(length),
            datetime_interval_code,
            Some(SQLLEN::from(precision)),
            Some(SQLLEN::from(scale)),
        )?;
        let index = (rec_number as usize) - 1;
        if data_ptr.is_none() && matches!(self.kind, Some(DescriptorKind::Ard) | None) {
            self.unbind_record(index);
            return Ok(());
        }
        let concise_type = concise_type_for_subtype(type_code, sub_type);
        let mut records = lock(&self.records);
        grow_records(&mut records, index);
        let record = &mut records[index];
        record.overrides.concise_type = Some(concise_type);
        // A verbose `Type` stores `SubType`; every other type clears the code to
        // 0, as the SQLSetDescField `SQL_DESC_TYPE` rule requires. A later
        // direct field write still overrides this.
        record.overrides.datetime_interval_code = Some(
            if matches!(type_code, SQL_DATETIME | SQL_INTERVAL_TYPE_CODE) {
                SQLLEN::from(sub_type)
            } else {
                0
            },
        );
        record.overrides.octet_length = Some(length);
        record.overrides.precision = Some(SQLLEN::from(precision));
        record.overrides.scale = Some(SQLLEN::from(scale));
        // The IPD's `DATA_PTR` only forces the consistency check; the reference
        // says its value is not stored and cannot be retrieved.
        if self.kind != Some(DescriptorKind::Ipd) {
            record.overrides.data_ptr = Some(data_ptr.unwrap_or(0));
        }
        record.overrides.octet_length_ptr = Some(octet_length_ptr.unwrap_or(0));
        record.overrides.indicator_ptr = Some(indicator_ptr.unwrap_or(0));
        Ok(())
    }

    /// Release one record's application state and trim the trailing records
    /// that no longer carry any, so `SQL_DESC_COUNT` follows.
    fn unbind_record(&self, index: usize) {
        let mut records = lock(&self.records);
        if let Some(record) = records.get_mut(index) {
            record.binding = None;
            record.parameter = None;
            record.overrides = RecordOverrides::default();
        }
        while records
            .last()
            .is_some_and(|record| !record.has_application_state())
        {
            records.pop();
        }
    }
}

/// Grow the record list so `index` exists, filling new records with default
/// metadata. An application write to record N extends `SQL_DESC_COUNT` to N.
fn grow_records(records: &mut Vec<DescriptorRecord>, index: usize) {
    while records.len() <= index {
        records.push(DescriptorRecord::metadata(Column::default()));
    }
}

/// The ODBC value shape a `SQLSetDescField` field identifier expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescriptorFieldValueKind {
    /// An integer whose value travels in `ValuePtr` itself.
    Integer,
    /// An address stored in `ValuePtr`.
    Pointer,
    /// Text in the buffer `ValuePtr` points at (ANSI bytes or decoded
    /// UTF-16LE).
    Text,
}

/// The value an application wrote through `SQLSetDescField`.
#[derive(Debug, Clone)]
pub enum DescriptorFieldValue {
    Integer(SQLLEN),
    Pointer(usize),
    Text(String),
}

/// Why a `SQLSetDescField` write was rejected, with the SQLSTATE it reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescriptorSetError {
    /// `07009`: a negative record index, record 0 on an APD or IPD, or a
    /// negative `SQL_DESC_COUNT`.
    InvalidIndex,
    /// `HY091`: a read-only ODBC-defined field or a field undefined for the
    /// descriptor.
    ReadOnly,
    /// `HY091`: an unknown field identifier.
    InvalidIdentifier,
    /// `HY016`: any field of an implementation row descriptor other than its
    /// two pointer headers.
    ImplementationRow,
    /// `22001`: an ANSI `SQL_DESC_NAME` write whose explicit `BufferLength`
    /// exceeds `MAX_IDENTIFIER_LEN`.
    StringRightTruncated,
    /// `HY021`: a `SQL_DESC_DATA_PTR` write whose record's declared type or
    /// length is invalid or inconsistent.
    InconsistentData,
    /// `HY092`: an IPD `SQL_DESC_UNNAMED` write of `SQL_NAMED`.
    InvalidAttribute,
    /// `HY092`: a `SQL_DESC_ARRAY_SIZE` write above the host cap
    /// `MAX_ROW_ARRAY_SIZE`; the value was not valid for the field identifier.
    InvalidValue,
}

impl DescriptorSetError {
    pub fn sql_state(self) -> &'static str {
        match self {
            Self::InvalidIndex => "07009",
            Self::ReadOnly | Self::InvalidIdentifier => "HY091",
            Self::ImplementationRow => "HY016",
            Self::StringRightTruncated => "22001",
            Self::InconsistentData => "HY021",
            Self::InvalidAttribute | Self::InvalidValue => "HY092",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidIndex => "Invalid descriptor index",
            Self::ReadOnly | Self::InvalidIdentifier => "Invalid descriptor field identifier",
            Self::ImplementationRow => "Cannot modify an implementation row descriptor",
            Self::StringRightTruncated => "String data, right truncated",
            Self::InconsistentData => "Inconsistent descriptor information",
            Self::InvalidAttribute => "Invalid attribute/option identifier",
            Self::InvalidValue => "The value was not valid for the field identifier",
        }
    }
}

/// The value shape `SQLSetDescField` expects for a field identifier, or `None`
/// when this driver does not define the identifier for a write.
pub fn set_field_value_kind(field: SQLUSMALLINT) -> Option<DescriptorFieldValueKind> {
    use DescriptorFieldValueKind::{Integer, Pointer, Text};
    Some(match field {
        SQL_DESC_ALLOC_TYPE
        | SQL_DESC_COUNT
        | SQL_DESC_ARRAY_SIZE
        | SQL_DESC_BIND_TYPE
        | SQL_DESC_CONCISE_TYPE
        | SQL_DESC_TYPE
        | SQL_DESC_OCTET_LENGTH
        | SQL_DESC_PRECISION
        | SQL_DESC_SCALE
        | SQL_DESC_NUM_PREC_RADIX
        | SQL_DESC_LENGTH
        | SQL_DESC_DATETIME_INTERVAL_CODE
        | SQL_DESC_PARAMETER_TYPE
        | SQL_DESC_UNNAMED => Integer,
        SQL_DESC_ARRAY_STATUS_PTR
        | SQL_DESC_BIND_OFFSET_PTR
        | SQL_DESC_ROWS_PROCESSED_PTR
        | SQL_DESC_DATA_PTR
        | SQL_DESC_INDICATOR_PTR
        | SQL_DESC_OCTET_LENGTH_PTR => Pointer,
        SQL_DESC_NAME => Text,
        _ => return None,
    })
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

/// Narrow a descriptor field value to an ODBC `SQLSMALLINT` type identifier,
/// clamping rather than wrapping.
fn narrow_type_code(value: SQLLEN) -> SQLSMALLINT {
    value.clamp(
        SQLLEN::from(SQLSMALLINT::MIN),
        SQLLEN::from(SQLSMALLINT::MAX),
    ) as SQLSMALLINT
}

fn column_size(column: &Column) -> SQLLEN {
    SQLLEN::try_from(column.column_size).unwrap_or(SQLLEN::MAX)
}

/// The byte size of a fixed-size ODBC SQL type, or `None` for the
/// variable-length character, binary, numeric, and interval types. The sizes
/// are the C-struct sizes the reference names for the corresponding C types.
fn fixed_sql_type_size(sql_type: SQLSMALLINT) -> Option<SQLLEN> {
    let size = match sql_type {
        SQL_BIT | SQL_TINYINT => 1,
        SQL_SMALLINT => 2,
        SQL_INTEGER | SQL_REAL => 4,
        SQL_BIGINT | SQL_FLOAT | SQL_DOUBLE => 8,
        SQL_DATE | SQL_TIME | SQL_TYPE_DATE | SQL_TYPE_TIME => 6,
        SQL_TIMESTAMP | SQL_TYPE_TIMESTAMP => 16,
        _ => return None,
    };
    Some(size)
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

    use super::{
        ColumnBinding, Descriptor, DescriptorFieldValue, DescriptorFieldValueKind, DescriptorKind,
        DescriptorSetError, HeaderSnapshot, MAX_IDENTIFIER_LEN, NUMERIC_SOURCE_PRECISION_DEFAULT,
        ParameterBinding, SQL_INTERVAL_TYPE_CODE, SQL_INTERVAL_YEAR, SQL_TYPE_TIMESTAMP,
        set_field_value_kind,
    };
    use crate::odbc::convert::types::{
        SQL_BINARY, SQL_C_BINARY, SQL_C_BIT, SQL_C_CHAR, SQL_C_DEFAULT, SQL_C_NUMERIC, SQL_C_SLONG,
        SQL_C_TYPE_TIMESTAMP, SQL_C_ULONG, SQL_CODE_DATE, SQL_CODE_TIME, SQL_CODE_TIMESTAMP,
        SQL_DATETIME, SQL_INTEGER, SQL_NUMERIC,
    };
    use crate::odbc::result_set::BookmarkMode;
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
            nullability: None,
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

        ird.materialize(&[second, first]);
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
            nullability: None,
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
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
        assert!(ird.materialize(std::slice::from_ref(&integer())));

        assert!(!ird.materialize(&[Column {
            nullability: Some(7),
            ..integer()
        }]));

        assert_eq!(ird.record_count(), 1);
        assert_eq!(ird.record(1).expect("record").column.name, "customer_id");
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
        assert_eq!(ard.record(1).expect("column 1").binding, Some(first));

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
        assert_eq!(ard.record(1).expect("column 1").binding, None);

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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 4);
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
        // metadata-only count record alone.
        ard.bind_column(1, bound).expect("bind column 1");
        ard.bind_column(2, bound).expect("bind column 2");
        ard.set_field(2, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10))
            .expect("precision");
        ard.unbind_column(1);
        assert_eq!(ard.record_count(), 2);
        assert_eq!(ard.bound_columns(), vec![(2, bound)]);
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
    fn record_overrides_synthesize_the_fetch_binding_and_separate_lengths() {
        let ard = Descriptor::implicit(DescriptorKind::Ard, 4);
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 4);
        let highest = SQLSMALLINT::MAX as SQLUSMALLINT;
        assert_eq!(ard.bind_column(highest, binding), Ok(()));
        assert_eq!(ard.record_count(), usize::from(highest));
        assert_eq!(
            ard.record(highest).expect("highest column").binding,
            Some(binding)
        );

        // One past the cap is an invalid descriptor index, and the record list
        // does not grow.
        let capped = Descriptor::implicit(DescriptorKind::Ard, 5);
        assert_eq!(
            capped.bind_column(highest + 1, binding),
            Err(DescriptorSetError::InvalidIndex)
        );
        assert_eq!(capped.record_count(), 0);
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
        let apd = Descriptor::implicit(DescriptorKind::Apd, 4);
        let highest = SQLSMALLINT::MAX as SQLUSMALLINT;
        assert_eq!(apd.bind_parameter(highest, binding), Ok(()));
        assert_eq!(apd.record_count(), usize::from(highest));
        assert_eq!(
            apd.record(highest).expect("highest parameter").parameter,
            Some(binding)
        );

        // One past the cap is an invalid descriptor index, and the record list
        // does not grow.
        let capped = Descriptor::implicit(DescriptorKind::Apd, 5);
        assert_eq!(
            capped.bind_parameter(highest + 1, binding),
            Err(DescriptorSetError::InvalidIndex)
        );
        assert_eq!(capped.record_count(), 0);
    }

    #[test]
    fn numeric_struct_source_precision_and_scale_come_from_the_apd() {
        let apd = Descriptor::implicit(DescriptorKind::Apd, 1);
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
        apd.set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(38))
            .expect("precision");
        apd.set_field(1, SQL_DESC_SCALE, DescriptorFieldValue::Integer(2))
            .expect("scale");
        let bindings = apd.bound_parameters();
        assert_eq!(bindings[0].1.source_precision, 38);
        assert_eq!(bindings[0].1.source_scale, 2);

        // 0 is the C API's unset value for both fields.
        apd.set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(0))
            .expect("precision");
        apd.set_field(1, SQL_DESC_SCALE, DescriptorFieldValue::Integer(0))
            .expect("scale");
        let bindings = apd.bound_parameters();
        assert_eq!(
            bindings[0].1.source_precision,
            NUMERIC_SOURCE_PRECISION_DEFAULT
        );
        assert_eq!(bindings[0].1.source_scale, 0);
    }

    #[test]
    fn materializing_metadata_records_clears_application_bindings() {
        let descriptor = Descriptor::implicit(DescriptorKind::Ard, 1);
        let binding = super::ColumnBinding {
            target_type: 1,
            target_value: 0x1000,
            buffer_length: 64,
            indicator: 0,
            octet_length: 0,
        };
        descriptor.bind_column(2, binding).expect("bind column 2");

        descriptor.materialize(&[integer()]);
        assert_eq!(descriptor.record_count(), 1);
        assert_eq!(descriptor.record(1).expect("column 1").binding, None);
    }

    #[test]
    fn rows_processed_pointer_defaults_to_null_for_implementation_descriptors() {
        // The reference types SQL_DESC_ROWS_PROCESSED_PTR as SQLULEN * with a
        // null-pointer default on both the IRD and IPD, so an unset header
        // reads back as the null pointer rather than an undefined field.
        for kind in [DescriptorKind::Ird, DescriptorKind::Ipd] {
            let descriptor = Descriptor::implicit(kind, 1);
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, 1);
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 1);
        assert_eq!(ard.bind_type(), 0);
        assert_eq!(ard.header_numeric(SQL_DESC_BIND_TYPE), Some(0));
        ard.set_bind_type(8);
        assert_eq!(ard.bind_type(), 8);
        assert_eq!(ard.header_numeric(SQL_DESC_BIND_TYPE), Some(8));
    }

    #[test]
    fn bind_offset_ptr_header_defaults_and_round_trips() {
        let ard = Descriptor::implicit(DescriptorKind::Ard, 1);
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 1);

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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 1);
        assert_eq!(ard.array_size(), 1);
        assert_eq!(ard.header_numeric(SQL_DESC_ARRAY_SIZE), Some(1));
        ard.set_array_size(4);
        assert_eq!(ard.array_size(), 4);
        assert_eq!(ard.header_numeric(SQL_DESC_ARRAY_SIZE), Some(4));
    }

    #[test]
    fn header_snapshot_reads_the_three_fetch_fields() {
        let ard = Descriptor::implicit(DescriptorKind::Ard, 1);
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
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 1);
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);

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
        let descriptor = Descriptor::explicit(1);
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

    #[test]
    fn header_and_record_writes_round_trip() {
        let descriptor = Descriptor::explicit(1);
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
                Descriptor::implicit(DescriptorKind::Ard, 1),
            ),
            (
                Some(DescriptorKind::Apd),
                Descriptor::implicit(DescriptorKind::Apd, 1),
            ),
            (
                Some(DescriptorKind::Ipd),
                Descriptor::implicit(DescriptorKind::Ipd, 1),
            ),
            (None, Descriptor::explicit(1)),
        ];
        let fields = [
            (SQL_DESC_PRECISION, 10),
            (SQL_DESC_SCALE, 2),
            (SQL_DESC_NUM_PREC_RADIX, 10),
            (SQL_DESC_LENGTH, 12),
            (SQL_DESC_DATETIME_INTERVAL_CODE, 3),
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, 1);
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
            Descriptor::implicit(DescriptorKind::Ard, 1),
            Descriptor::implicit(DescriptorKind::Apd, 1),
            Descriptor::explicit(1),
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, 1);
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
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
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
        let descriptor = Descriptor::explicit(1);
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, 1);
        assert_eq!(
            ipd.set_field(0, SQL_DESC_CONCISE_TYPE, DescriptorFieldValue::Integer(1)),
            Err(DescriptorSetError::InvalidIndex)
        );
    }

    #[test]
    fn read_only_and_implementation_row_fields_are_rejected() {
        let descriptor = Descriptor::explicit(1);
        assert_eq!(
            descriptor.set_field(0, SQL_DESC_ALLOC_TYPE, DescriptorFieldValue::Integer(1)),
            Err(DescriptorSetError::ReadOnly)
        );

        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, 1);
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, 1);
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 1);
        let apd = Descriptor::implicit(DescriptorKind::Apd, 1);
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
        let explicit = Descriptor::explicit(1);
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
        let explicit = Descriptor::explicit(1);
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
        let character = Descriptor::explicit(2);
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 3);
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, 4);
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 2);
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
        let explicit = Descriptor::explicit(1);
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, 2);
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
        let ird = Descriptor::implicit(DescriptorKind::Ird, 3);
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
        let explicit = Descriptor::explicit(1);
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
        let null_explicit = Descriptor::explicit(2);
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
    fn copy_replaces_the_target_fields_but_keeps_its_allocation_type() {
        let source = Descriptor::explicit(1);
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

        let target = Descriptor::explicit(2);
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 7);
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
        let apd = Descriptor::implicit(DescriptorKind::Apd, 8);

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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 7);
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
        let apd = Descriptor::implicit(DescriptorKind::Apd, 8);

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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 7);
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
        let apd = Descriptor::implicit(DescriptorKind::Apd, 8);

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
        let apd = Descriptor::implicit(DescriptorKind::Apd, 8);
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 7);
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 7);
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
        let apd = Descriptor::implicit(DescriptorKind::Apd, 8);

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
        let apd = Descriptor::implicit(DescriptorKind::Apd, 7);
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

        let ipd = Descriptor::implicit(DescriptorKind::Ipd, 8);
        assert_eq!(
            ipd.copy_from(&apd),
            Err(DescriptorSetError::InconsistentData)
        );
    }

    #[test]
    fn copying_a_consistent_cross_kind_data_ptr_record_succeeds() {
        // `SQL_C_BIT` (-7) is also `SQL_BIT`, with a one-byte fixed size in
        // both roles, so the APD-to-IPD copy passes the target check.
        let apd = Descriptor::implicit(DescriptorKind::Apd, 7);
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

        let ipd = Descriptor::implicit(DescriptorKind::Ipd, 8);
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
        let apd = Descriptor::implicit(DescriptorKind::Apd, 7);
        apd.set_field(
            1,
            SQL_DESC_CONCISE_TYPE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
        )
        .expect("type");

        let ipd = Descriptor::implicit(DescriptorKind::Ipd, 8);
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
        let source = Descriptor::explicit(3);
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
        let target = Descriptor::explicit(4);
        assert_eq!(
            target.copy_from(&source),
            Err(DescriptorSetError::InconsistentData)
        );
    }

    #[test]
    fn get_desc_rec_length_is_octet_length_on_every_descriptor_type() {
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
        ird.materialize(&[
            integer(),
            Column {
                name: "created_at".to_owned(),
                type_code: 93,
                column_size: 23,
                decimal_digits: 3,
                nullable: false,
                nullability: None,
            },
        ]);

        let count = ird.record(1).expect("integer record");
        assert_eq!(ird.desc_rec_numeric(&count, SQL_DESC_OCTET_LENGTH), Some(4));
        let timestamp = ird.record(2).expect("timestamp record");
        assert_eq!(
            ird.desc_rec_numeric(&timestamp, SQL_DESC_OCTET_LENGTH),
            Some(16)
        );

        let descriptor = Descriptor::explicit(9);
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
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
        ird.materialize(&[
            integer(),
            Column {
                name: "created_at".to_owned(),
                type_code: 93,
                column_size: 23,
                decimal_digits: 3,
                nullable: false,
                nullability: None,
            },
        ]);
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
        let descriptor = Descriptor::explicit(9);
        descriptor
            .set_field(0, SQL_DESC_COUNT, DescriptorFieldValue::Integer(2))
            .expect("count");
        let unwritten = descriptor.record(2).expect("record 2");
        assert_eq!(
            descriptor.desc_rec_numeric(&unwritten, SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_C_DEFAULT))
        );

        // An ARD binding overrides the type; the subtype stays 0.
        let ard = Descriptor::implicit(DescriptorKind::Ard, 7);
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
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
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
        ]);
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
        let descriptor = Descriptor::explicit(3);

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
        let descriptor = Descriptor::explicit(3);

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
        let descriptor = Descriptor::explicit(3);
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
        let descriptor = Descriptor::explicit(3);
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
        let descriptor = Descriptor::explicit(3);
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
        let descriptor = Descriptor::explicit(1);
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
        let descriptor = Descriptor::explicit(1);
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
        let descriptor = Descriptor::explicit(1);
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
        let datetime = Descriptor::explicit(1);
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
        let numeric = Descriptor::explicit(2);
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
        let apd = Descriptor::implicit(DescriptorKind::Apd, 3);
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
        let timestamp = Descriptor::explicit(4);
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
    }

    #[test]
    fn set_desc_rec_accepts_verbose_datetime_and_interval_type_codes() {
        // `SQL_DESC_TYPE` may name a valid ODBC SQL type; the datetime and
        // interval verbose codes are not C targets, so the check accepts them
        // without widening `is_known_c_type`.
        let descriptor = Descriptor::explicit(3);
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
        let descriptor = Descriptor::explicit(3);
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
    fn set_desc_rec_ignores_subtype_for_a_non_datetime_type() {
        let descriptor = Descriptor::explicit(3);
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, 1);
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, 1);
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
        let descriptor = Descriptor::explicit(3);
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

        let ipd = Descriptor::implicit(DescriptorKind::Ipd, 1);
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
        let apd = Descriptor::implicit(DescriptorKind::Apd, 1);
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, 1);
        assert_eq!(
            ipd.set_desc_rec(0, 1, 0, 32, 0, 0, Some(1), Some(2), Some(3)),
            Err(DescriptorSetError::InvalidIndex)
        );

        let descriptor = Descriptor::explicit(1);
        assert_eq!(
            descriptor.set_desc_rec(-1, 1, 0, 32, 0, 0, Some(1), Some(2), Some(3)),
            Err(DescriptorSetError::InvalidIndex)
        );

        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
        assert_eq!(
            ird.set_desc_rec(1, 1, 0, 32, 0, 0, Some(1), Some(2), Some(3)),
            Err(DescriptorSetError::ImplementationRow)
        );
    }

    #[test]
    fn bookmark_record_shape_follows_the_use_bookmarks_mode() {
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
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
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
        let second = Column {
            name: "name".to_owned(),
            type_code: 12,
            column_size: 20,
            decimal_digits: 0,
            nullable: true,
            nullability: None,
        };
        ird.materialize(&[integer(), second]);
        assert_eq!(ird.record_count(), 2);

        let ard = Descriptor::implicit(DescriptorKind::Ard, 1);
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 1);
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
    fn ard_bookmark_record_zero_data_ptr_written_while_off_is_stored_but_inactive() {
        let ard = Descriptor::implicit(DescriptorKind::Ard, 1);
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
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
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
        let explicit = Descriptor::explicit(1);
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
            Descriptor::implicit(DescriptorKind::Apd, 1),
            Descriptor::implicit(DescriptorKind::Ipd, 1),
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
}
