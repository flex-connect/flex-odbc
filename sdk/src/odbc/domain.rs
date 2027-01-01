//! Proto-free domain types for result metadata and cell values (DP018-proto-types-leak-domain).
//!
//! Descriptor records and the conversion core operate on these types. The
//! sidecar wire types in `flex_odbc_proto` stay at the edges (`result_set`
//! payloads, `Parameter`/`OutputParameter` wire structs, FFI install paths),
//! where `From` conversions below map between the two representations.
//! Field names mirror the wire messages so existing field accesses stay
//! unchanged.

/// Result column metadata.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Column {
    pub name: String,
    pub type_code: i32,
    pub column_size: u64,
    pub decimal_digits: i32,
    pub nullable: bool,
    pub nullability: Option<i32>,
    pub detail: Option<ColumnDetail>,
}

/// Sidecar-supplied column detail metadata (ADR 0033 decision 1).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ColumnDetail {
    pub type_name: Option<String>,
    pub local_type_name: Option<String>,
    pub base_catalog_name: Option<String>,
    pub base_schema_name: Option<String>,
    pub base_table_name: Option<String>,
    pub base_column_name: Option<String>,
    pub updatable: Option<i32>,
    pub searchable: Option<i32>,
    pub case_sensitive: Option<bool>,
    pub auto_unique_value: Option<bool>,
    pub fixed_prec_scale: Option<bool>,
    pub unsigned: Option<bool>,
    pub num_prec_radix: Option<i32>,
}

/// One result cell. `null` is explicit; a NULL cell carries no value.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cell {
    pub null: bool,
    pub value: Option<Value>,
}

/// The typed payload of a non-NULL cell.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Value {
    pub kind: Option<ValueKind>,
}

/// The value variant. Names match the wire `Value` oneof arms.
#[derive(Debug, Clone, PartialEq)]
pub enum ValueKind {
    Integer(i64),
    DecimalValue(DecimalValue),
    DoubleValue(f64),
    Bit(bool),
    Text(String),
    Timestamp(TimestampValue),
    Binary(Vec<u8>),
    Date(DateValue),
    Time(TimeValue),
}

/// An exact decimal: value = unscaled * 10^-scale.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DecimalValue {
    pub unscaled: i64,
    pub scale: i32,
    pub unscaled_be: Vec<u8>,
}

/// Date and time components without time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TimestampValue {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub nanosecond: u32,
}

/// A calendar date without time or time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DateValue {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

/// A clock time with an optional fractional second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TimeValue {
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub nanosecond: u32,
}

impl From<flex_odbc_proto::ColumnDetail> for ColumnDetail {
    fn from(detail: flex_odbc_proto::ColumnDetail) -> Self {
        Self {
            type_name: detail.type_name,
            local_type_name: detail.local_type_name,
            base_catalog_name: detail.base_catalog_name,
            base_schema_name: detail.base_schema_name,
            base_table_name: detail.base_table_name,
            base_column_name: detail.base_column_name,
            updatable: detail.updatable,
            searchable: detail.searchable,
            case_sensitive: detail.case_sensitive,
            auto_unique_value: detail.auto_unique_value,
            fixed_prec_scale: detail.fixed_prec_scale,
            unsigned: detail.unsigned,
            num_prec_radix: detail.num_prec_radix,
        }
    }
}

impl From<ColumnDetail> for flex_odbc_proto::ColumnDetail {
    fn from(detail: ColumnDetail) -> Self {
        Self {
            type_name: detail.type_name,
            local_type_name: detail.local_type_name,
            base_catalog_name: detail.base_catalog_name,
            base_schema_name: detail.base_schema_name,
            base_table_name: detail.base_table_name,
            base_column_name: detail.base_column_name,
            updatable: detail.updatable,
            searchable: detail.searchable,
            case_sensitive: detail.case_sensitive,
            auto_unique_value: detail.auto_unique_value,
            fixed_prec_scale: detail.fixed_prec_scale,
            unsigned: detail.unsigned,
            num_prec_radix: detail.num_prec_radix,
        }
    }
}

impl From<flex_odbc_proto::Column> for Column {
    fn from(column: flex_odbc_proto::Column) -> Self {
        Self {
            name: column.name,
            type_code: column.type_code,
            column_size: column.column_size,
            decimal_digits: column.decimal_digits,
            nullable: column.nullable,
            nullability: column.nullability,
            detail: column.detail.map(Into::into),
        }
    }
}

impl From<Column> for flex_odbc_proto::Column {
    fn from(column: Column) -> Self {
        Self {
            name: column.name,
            type_code: column.type_code,
            column_size: column.column_size,
            decimal_digits: column.decimal_digits,
            nullable: column.nullable,
            nullability: column.nullability,
            detail: column.detail.map(Into::into),
        }
    }
}

impl From<flex_odbc_proto::DecimalValue> for DecimalValue {
    fn from(decimal: flex_odbc_proto::DecimalValue) -> Self {
        Self {
            unscaled: decimal.unscaled,
            scale: decimal.scale,
            unscaled_be: decimal.unscaled_be,
        }
    }
}

impl From<DecimalValue> for flex_odbc_proto::DecimalValue {
    fn from(decimal: DecimalValue) -> Self {
        Self {
            unscaled: decimal.unscaled,
            scale: decimal.scale,
            unscaled_be: decimal.unscaled_be,
        }
    }
}

impl From<flex_odbc_proto::TimestampValue> for TimestampValue {
    fn from(value: flex_odbc_proto::TimestampValue) -> Self {
        Self {
            year: value.year,
            month: value.month,
            day: value.day,
            hour: value.hour,
            minute: value.minute,
            second: value.second,
            nanosecond: value.nanosecond,
        }
    }
}

impl From<TimestampValue> for flex_odbc_proto::TimestampValue {
    fn from(value: TimestampValue) -> Self {
        Self {
            year: value.year,
            month: value.month,
            day: value.day,
            hour: value.hour,
            minute: value.minute,
            second: value.second,
            nanosecond: value.nanosecond,
        }
    }
}

impl From<flex_odbc_proto::DateValue> for DateValue {
    fn from(value: flex_odbc_proto::DateValue) -> Self {
        Self {
            year: value.year,
            month: value.month,
            day: value.day,
        }
    }
}

impl From<DateValue> for flex_odbc_proto::DateValue {
    fn from(value: DateValue) -> Self {
        Self {
            year: value.year,
            month: value.month,
            day: value.day,
        }
    }
}

impl From<flex_odbc_proto::TimeValue> for TimeValue {
    fn from(value: flex_odbc_proto::TimeValue) -> Self {
        Self {
            hour: value.hour,
            minute: value.minute,
            second: value.second,
            nanosecond: value.nanosecond,
        }
    }
}

impl From<TimeValue> for flex_odbc_proto::TimeValue {
    fn from(value: TimeValue) -> Self {
        Self {
            hour: value.hour,
            minute: value.minute,
            second: value.second,
            nanosecond: value.nanosecond,
        }
    }
}

impl From<flex_odbc_proto::value::Kind> for ValueKind {
    fn from(kind: flex_odbc_proto::value::Kind) -> Self {
        use flex_odbc_proto::value::Kind;
        match kind {
            Kind::Integer(value) => Self::Integer(value),
            Kind::DecimalValue(value) => Self::DecimalValue(value.into()),
            Kind::DoubleValue(value) => Self::DoubleValue(value),
            Kind::Bit(value) => Self::Bit(value),
            Kind::Text(value) => Self::Text(value),
            Kind::Timestamp(value) => Self::Timestamp(value.into()),
            Kind::Binary(value) => Self::Binary(value),
            Kind::Date(value) => Self::Date(value.into()),
            Kind::Time(value) => Self::Time(value.into()),
        }
    }
}

impl From<ValueKind> for flex_odbc_proto::value::Kind {
    fn from(kind: ValueKind) -> Self {
        match kind {
            ValueKind::Integer(value) => Self::Integer(value),
            ValueKind::DecimalValue(value) => Self::DecimalValue(value.into()),
            ValueKind::DoubleValue(value) => Self::DoubleValue(value),
            ValueKind::Bit(value) => Self::Bit(value),
            ValueKind::Text(value) => Self::Text(value),
            ValueKind::Timestamp(value) => Self::Timestamp(value.into()),
            ValueKind::Binary(value) => Self::Binary(value),
            ValueKind::Date(value) => Self::Date(value.into()),
            ValueKind::Time(value) => Self::Time(value.into()),
        }
    }
}

impl From<flex_odbc_proto::Value> for Value {
    fn from(value: flex_odbc_proto::Value) -> Self {
        Self {
            kind: value.kind.map(Into::into),
        }
    }
}

impl From<Value> for flex_odbc_proto::Value {
    fn from(value: Value) -> Self {
        Self {
            kind: value.kind.map(Into::into),
        }
    }
}

impl From<flex_odbc_proto::Cell> for Cell {
    fn from(cell: flex_odbc_proto::Cell) -> Self {
        Self {
            null: cell.null,
            value: cell.value.map(Into::into),
        }
    }
}

impl From<Cell> for flex_odbc_proto::Cell {
    fn from(cell: Cell) -> Self {
        Self {
            null: cell.null,
            value: cell.value.map(Into::into),
        }
    }
}
