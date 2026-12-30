use super::*;
/// Record fields an application wrote through `SQLSetDescField`. A `None`
/// leaves the field derived from the column metadata or the binding; a set
/// value takes precedence over both.
#[derive(Debug, Clone, Default)]
pub struct RecordOverrides {
    /// `SQL_DESC_CONCISE_TYPE`/`SQL_DESC_TYPE`; the pair shares one value.
    pub concise_type: Option<SQLSMALLINT>,
    /// The verbose `SQL_DESC_TYPE` (`SQL_DATETIME` or `SQL_INTERVAL`) when the
    /// application wrote the verbose family rather than a concise type. The
    /// concise type is then derived from this code and the subcode.
    pub verbose_type: Option<SQLSMALLINT>,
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
    /// `SQL_DESC_DATETIME_INTERVAL_PRECISION` (identifier 26 on a record).
    pub datetime_interval_precision: Option<SQLLEN>,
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
    pub(crate) fn clear_binding(&mut self) {
        self.concise_type = None;
        self.verbose_type = None;
        self.octet_length = None;
        self.data_ptr = None;
        self.indicator_ptr = None;
        self.octet_length_ptr = None;
    }
}
/// The application binding a descriptor record carries, if any. A record is
/// either metadata-only, an ARD column binding, or an APD parameter binding;
/// the two binding kinds never coexist on one record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecordBinding {
    /// No application binding (a metadata-only record).
    #[default]
    None,
    /// An ARD application-buffer binding for this column.
    Column(ColumnBinding),
    /// An APD parameter binding for this parameter.
    Parameter(ParameterBinding),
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
    /// The application binding this record carries, if any. The IRD never sets
    /// one; the ARD sets a column binding through `bind_column` and the APD a
    /// parameter binding through `bind_parameter`.
    pub binding: RecordBinding,
    /// Fields the application set directly with `SQLSetDescField`.
    pub overrides: RecordOverrides,
    /// The column detail metadata resolved once when the record is created:
    /// each supplied wire value, or the host's derived fallback when absent.
    detail: ResolvedColumnDetail,
}

/// Why a result's column metadata could not be materialized into the IRD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterializeError {
    /// `Column.nullability` is present outside `SQL_NO_NULLS`/`SQL_NULLABLE`/
    /// `SQL_NULLABLE_UNKNOWN`.
    Nullability,
    /// A present `ColumnDetail` numeric field is outside its valid value set.
    Detail,
}

impl MaterializeError {
    /// The diagnostic message for the malformed reply.
    pub fn message(self) -> &'static str {
        match self {
            Self::Nullability => "The sidecar returned an invalid column nullability",
            Self::Detail => "The sidecar returned an invalid column detail",
        }
    }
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

/// Whether a wire `Column`'s present detail values are all within their valid
/// value sets. Strings and booleans have no malformed case; `updatable` must
/// be 0/1/2, `searchable` 0/1/2/3, and `num_prec_radix` 0/2/10.
pub fn column_detail_valid(column: &Column) -> bool {
    let Some(detail) = &column.detail else {
        return true;
    };
    detail.updatable.is_none_or(|value| matches!(value, 0..=2))
        && detail.searchable.is_none_or(|value| matches!(value, 0..=3))
        && detail
            .num_prec_radix
            .is_none_or(|value| matches!(value, 0 | 2 | 10))
}

/// The column detail descriptor values resolved once per record: the supplied
/// wire value when present, otherwise the host's derived fallback.
#[derive(Debug, Clone)]
struct ResolvedColumnDetail {
    type_name: String,
    local_type_name: String,
    catalog_name: String,
    schema_name: String,
    table_name: String,
    base_column_name: String,
    updatable: SQLLEN,
    searchable: SQLLEN,
    case_sensitive: SQLLEN,
    auto_unique_value: SQLLEN,
    fixed_prec_scale: SQLLEN,
    unsigned: SQLLEN,
    num_prec_radix: SQLLEN,
}

impl ResolvedColumnDetail {
    fn resolve(column: &Column) -> Self {
        let type_code = concise_type(column.type_code);
        let family = ColumnFamily::of(type_code);
        let detail = column.detail.as_ref();
        let supplied_type_name = detail.and_then(|detail| detail.type_name.clone());
        let fallback_type_name = || type_name(type_code).to_owned();
        let type_name_value = supplied_type_name
            .clone()
            .unwrap_or_else(fallback_type_name);
        let local_type_name = detail
            .and_then(|detail| detail.local_type_name.clone())
            .or(supplied_type_name)
            .unwrap_or_else(fallback_type_name);
        let text = |value: Option<&String>| value.cloned().unwrap_or_default();
        let flag = |value: bool| if value { 1 } else { 0 };
        let number = |value: i32| value as SQLLEN;
        Self {
            type_name: type_name_value,
            local_type_name,
            catalog_name: text(detail.and_then(|detail| detail.base_catalog_name.as_ref())),
            schema_name: text(detail.and_then(|detail| detail.base_schema_name.as_ref())),
            table_name: text(detail.and_then(|detail| detail.base_table_name.as_ref())),
            base_column_name: text(detail.and_then(|detail| detail.base_column_name.as_ref())),
            updatable: detail.and_then(|detail| detail.updatable).map_or(2, number),
            searchable: detail
                .and_then(|detail| detail.searchable)
                .map_or_else(|| if family.is_character() { 3 } else { 2 }, number),
            case_sensitive: detail
                .and_then(|detail| detail.case_sensitive)
                .map_or(0, flag),
            auto_unique_value: detail
                .and_then(|detail| detail.auto_unique_value)
                .map_or(0, flag),
            fixed_prec_scale: detail
                .and_then(|detail| detail.fixed_prec_scale)
                .map_or(0, flag),
            unsigned: detail.and_then(|detail| detail.unsigned).map_or_else(
                || {
                    if matches!(
                        family,
                        ColumnFamily::ExactNumeric | ColumnFamily::ApproximateNumeric
                    ) {
                        0
                    } else {
                        1
                    }
                },
                flag,
            ),
            num_prec_radix: detail.and_then(|detail| detail.num_prec_radix).map_or_else(
                || match family {
                    ColumnFamily::ApproximateNumeric => 2,
                    ColumnFamily::ExactNumeric | ColumnFamily::Bit => 10,
                    _ => 0,
                },
                number,
            ),
        }
    }
}

impl DescriptorRecord {
    /// A record with no application binding (the IRD's shape). The column
    /// detail fields are resolved once here from the wire `Column`.
    pub fn metadata(column: Column) -> Self {
        let detail = ResolvedColumnDetail::resolve(&column);
        Self {
            column,
            binding: RecordBinding::None,
            overrides: RecordOverrides::default(),
            detail,
        }
    }

    /// `SQL_DESC_NULLABLE` for this record: the wire column's validated
    /// tri-state, materialized when the result was installed. Records the
    /// application created without wire metadata report `SQL_NO_NULLS`.
    pub fn nullability(&self) -> SQLSMALLINT {
        column_nullability(&self.column).unwrap_or(SQL_NO_NULLS)
    }
}
impl DescriptorRecord {
    /// Attach an application binding to this record. `SQLBindCol` and
    /// `SQLBindParameter` write the binding into the descriptor record so the
    /// ARD/APD record is the single store for a bound column.
    pub fn with_binding(mut self, binding: ColumnBinding) -> Self {
        self.binding = RecordBinding::Column(binding);
        self
    }

    /// The fetch binding this ARD record describes, or `None` when the record
    /// has no binding state. A direct `SQL_DESC_DATA_PTR` write synthesizes a
    /// binding; per-record type and pointer overrides win over the `SQLBindCol`
    /// binding. An indicator-only binding (a null data pointer with a non-zero
    /// indicator or octet-length pointer) is a binding, not an unbound record.
    pub(crate) fn effective_column_binding(&self) -> Option<ColumnBinding> {
        let binding = match self.binding {
            RecordBinding::Column(binding) => Some(binding),
            _ => None,
        };
        let has_binding_state = binding.is_some()
            || self.overrides.data_ptr.is_some()
            || self.overrides.indicator_ptr.is_some()
            || self.overrides.octet_length_ptr.is_some();
        if !has_binding_state {
            return None;
        }
        let data_ptr = self
            .overrides
            .data_ptr
            .or_else(|| binding.map(|binding| binding.target_value))
            .unwrap_or(0);
        let indicator = self
            .overrides
            .indicator_ptr
            .or_else(|| binding.map(|binding| binding.indicator))
            .unwrap_or(0);
        let octet_length = self
            .overrides
            .octet_length_ptr
            .or_else(|| binding.map(|binding| binding.octet_length))
            .unwrap_or(0);
        if data_ptr == 0 && indicator == 0 && octet_length == 0 {
            return None;
        }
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
            indicator,
            octet_length,
        })
    }

    /// Whether the application wrote any state on this record: an ARD/APD
    /// binding or a field override. A record with none carries only metadata,
    /// so releasing an application record can trim the trailing empty ones.
    pub(crate) fn has_application_state(&self) -> bool {
        !matches!(self.binding, RecordBinding::None)
            || self.overrides.concise_type.is_some()
            || self.overrides.verbose_type.is_some()
            || self.overrides.octet_length.is_some()
            || self.overrides.precision.is_some()
            || self.overrides.scale.is_some()
            || self.overrides.num_prec_radix.is_some()
            || self.overrides.length.is_some()
            || self.overrides.datetime_interval_code.is_some()
            || self.overrides.datetime_interval_precision.is_some()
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
            SQL_DESC_DATETIME_INTERVAL_CODE => {
                SQLLEN::from(derived_datetime_interval_code(type_code))
            }
            SQL_DESC_NULLABLE => SQLLEN::from(self.nullability()),
            SQL_DESC_PRECISION => self.precision(type_code, family),
            SQL_COLUMN_PRECISION => self.column_precision(type_code, family),
            SQL_DESC_SCALE | SQL_COLUMN_SCALE => self.scale(type_code),
            SQL_DESC_LENGTH => self.length(type_code, family),
            SQL_COLUMN_LENGTH | SQL_DESC_OCTET_LENGTH => self.octet_length(type_code, family),
            SQL_DESC_DISPLAY_SIZE => self.display_size(type_code, family),
            SQL_DESC_UNSIGNED => self.detail.unsigned,
            SQL_DESC_UPDATABLE => self.detail.updatable,
            SQL_DESC_SEARCHABLE => self.detail.searchable,
            SQL_DESC_CASE_SENSITIVE => self.detail.case_sensitive,
            SQL_DESC_AUTO_UNIQUE_VALUE => self.detail.auto_unique_value,
            SQL_DESC_NUM_PREC_RADIX => self.detail.num_prec_radix,
            SQL_DESC_FIXED_PREC_SCALE => self.detail.fixed_prec_scale,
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
            SQL_DESC_TYPE_NAME => self.detail.type_name.clone(),
            SQL_DESC_LOCAL_TYPE_NAME => self.detail.local_type_name.clone(),
            SQL_DESC_TABLE_NAME | SQL_DESC_BASE_TABLE_NAME => self.detail.table_name.clone(),
            SQL_DESC_BASE_COLUMN_NAME => self.detail.base_column_name.clone(),
            SQL_DESC_SCHEMA_NAME => self.detail.schema_name.clone(),
            SQL_DESC_CATALOG_NAME => self.detail.catalog_name.clone(),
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
        if matches!(field, SQL_DESC_CONCISE_TYPE | SQL_DESC_TYPE)
            && let Some(type_code) = self.overrides.concise_type
        {
            return Some(SQLLEN::from(if field == SQL_DESC_TYPE {
                self.overrides
                    .verbose_type
                    .unwrap_or_else(|| verbose_type(type_code))
            } else {
                type_code
            }));
        }
        if field == SQL_DESC_OCTET_LENGTH
            && let Some(value) = self.overrides.octet_length
        {
            return Some(value);
        }
        if matches!(field, SQL_DESC_PRECISION | SQL_COLUMN_PRECISION)
            && let Some(value) = self.overrides.precision
        {
            return Some(value);
        }
        if matches!(field, SQL_DESC_SCALE | SQL_COLUMN_SCALE)
            && let Some(value) = self.overrides.scale
        {
            return Some(value);
        }
        if field == SQL_DESC_NUM_PREC_RADIX
            && let Some(value) = self.overrides.num_prec_radix
        {
            return Some(value);
        }
        if field == SQL_DESC_LENGTH
            && let Some(value) = self.overrides.length
        {
            return Some(value);
        }
        if field == SQL_DESC_DATETIME_INTERVAL_CODE
            && let Some(value) = self.overrides.datetime_interval_code
        {
            return Some(value);
        }
        if field == SQL_DESC_DATETIME_INTERVAL_PRECISION
            && let Some(value) = self.overrides.datetime_interval_precision
        {
            return Some(value);
        }
        if field == SQL_DESC_DATETIME_INTERVAL_CODE
            && let Some(type_code) = self.overrides.concise_type
        {
            return Some(SQLLEN::from(derived_datetime_interval_code(type_code)));
        }
        if field == SQL_DESC_PARAMETER_TYPE
            && let Some(value) = self.overrides.parameter_type
        {
            return Some(value);
        }
        if field == SQL_DESC_UNNAMED
            && let Some(value) = self.overrides.unnamed
        {
            return Some(value);
        }
        if let Some(value) = self.binding_numeric(kind, field) {
            return Some(value);
        }
        self.numeric_attribute(field)
    }

    /// The binding-derived numeric fields of an ARD, APD, or IPD record, or
    /// `None` when the record has no binding or the field is not one of them.
    fn binding_numeric(&self, kind: Option<DescriptorKind>, field: SQLUSMALLINT) -> Option<SQLLEN> {
        match kind {
            Some(DescriptorKind::Ard) => {
                let RecordBinding::Column(binding) = self.binding else {
                    return None;
                };
                match field {
                    SQL_DESC_CONCISE_TYPE => Some(SQLLEN::from(binding.target_type)),
                    SQL_DESC_TYPE => Some(SQLLEN::from(verbose_type(binding.target_type))),
                    SQL_DESC_DATETIME_INTERVAL_CODE => Some(SQLLEN::from(
                        derived_datetime_interval_code(binding.target_type),
                    )),
                    SQL_DESC_OCTET_LENGTH => {
                        let size = descriptor_c_type_size(binding.target_type)
                            .map_or(binding.buffer_length, |size| size as SQLLEN);
                        Some(size)
                    }
                    SQL_DESC_DATETIME_INTERVAL_PRECISION
                        if (crate::odbc::sql_types::SQL_C_INTERVAL_YEAR
                            ..=crate::odbc::sql_types::SQL_C_INTERVAL_MINUTE_TO_SECOND)
                            .contains(&binding.target_type) =>
                    {
                        Some(2)
                    }
                    _ => None,
                }
            }
            Some(DescriptorKind::Apd) => {
                let RecordBinding::Parameter(parameter) = self.binding else {
                    return None;
                };
                match field {
                    SQL_DESC_CONCISE_TYPE => Some(SQLLEN::from(parameter.value_type)),
                    SQL_DESC_TYPE => Some(SQLLEN::from(verbose_type(parameter.value_type))),
                    SQL_DESC_DATETIME_INTERVAL_CODE => Some(SQLLEN::from(
                        derived_datetime_interval_code(parameter.value_type),
                    )),
                    SQL_DESC_OCTET_LENGTH => {
                        let size = descriptor_c_type_size(parameter.value_type)
                            .map_or(parameter.buffer_length, |size| size as SQLLEN);
                        Some(size)
                    }
                    SQL_DESC_PARAMETER_TYPE => Some(SQLLEN::from(parameter.parameter_kind)),
                    _ => None,
                }
            }
            Some(DescriptorKind::Ipd) => {
                let RecordBinding::Parameter(parameter) = self.binding else {
                    return None;
                };
                match field {
                    SQL_DESC_PARAMETER_TYPE => Some(SQLLEN::from(parameter.parameter_kind)),
                    SQL_DESC_CONCISE_TYPE => Some(SQLLEN::from(parameter.parameter_type)),
                    SQL_DESC_TYPE => Some(SQLLEN::from(verbose_type(parameter.parameter_type))),
                    SQL_DESC_DATETIME_INTERVAL_CODE => Some(SQLLEN::from(
                        derived_datetime_interval_code(parameter.parameter_type),
                    )),
                    SQL_DESC_LENGTH => Some(if ipd_length_is_mapped(parameter.parameter_type) {
                        parameter.column_size
                    } else {
                        0
                    }),
                    SQL_DESC_PRECISION => Some(
                        if ipd_precision_from_column_size(parameter.parameter_type) {
                            parameter.column_size
                        } else if is_interval_type(parameter.parameter_type)
                            && has_seconds_precision(parameter.parameter_type)
                        {
                            if parameter.decimal_digits > 0 {
                                parameter.decimal_digits
                            } else {
                                6
                            }
                        } else if ipd_precision_from_decimal_digits(parameter.parameter_type) {
                            parameter.decimal_digits
                        } else {
                            0
                        },
                    ),
                    SQL_DESC_DATETIME_INTERVAL_PRECISION
                        if is_interval_type(parameter.parameter_type) =>
                    {
                        Some(2)
                    }
                    SQL_DESC_SCALE => Some(if ipd_scale_is_mapped(parameter.parameter_type) {
                        parameter.decimal_digits
                    } else {
                        0
                    }),
                    _ => None,
                }
            }
            None | Some(DescriptorKind::Ird) => None,
        }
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
                let RecordBinding::Column(binding) = self.binding else {
                    return None;
                };
                (
                    binding.target_value,
                    binding.indicator,
                    binding.octet_length,
                )
            }
            Some(DescriptorKind::Apd) => {
                let RecordBinding::Parameter(parameter) = self.binding else {
                    return None;
                };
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

    /// The application's `SQL_DESC_DATETIME_INTERVAL_PRECISION` override, or
    /// `None` when unset (the conversion default of 2 applies).
    pub fn interval_leading_precision(&self) -> Option<SQLLEN> {
        self.overrides.datetime_interval_precision
    }

    /// The application's `SQL_DESC_PRECISION` override, or `None` when unset
    /// (the conversion default of 6 applies).
    pub fn interval_seconds_precision(&self) -> Option<SQLLEN> {
        self.overrides.precision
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
    pub(crate) fn precision(&self, _type_code: SQLSMALLINT, family: ColumnFamily) -> SQLLEN {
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
    pub(crate) fn column_precision(&self, type_code: SQLSMALLINT, family: ColumnFamily) -> SQLLEN {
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
    pub(crate) fn scale(&self, type_code: SQLSMALLINT) -> SQLLEN {
        match type_code {
            SQL_NUMERIC | SQL_DECIMAL | SQL_TYPE_DATE | SQL_TYPE_TIME | SQL_TYPE_TIMESTAMP
            | SQL_DATE | SQL_TIME | SQL_TIMESTAMP => decimal_digits(&self.column),
            _ => 0,
        }
    }

    /// `SQL_DESC_LENGTH`: the column size for character and numeric types and
    /// the display length for datetime types.
    pub(crate) fn length(&self, type_code: SQLSMALLINT, family: ColumnFamily) -> SQLLEN {
        match family {
            ColumnFamily::DateTime => datetime_length(type_code, decimal_digits(&self.column)),
            _ => column_size(&self.column),
        }
    }

    /// `SQL_DESC_OCTET_LENGTH` and the ODBC 2.x `SQL_COLUMN_LENGTH`: the byte
    /// length of the column's data.
    pub(crate) fn octet_length(&self, type_code: SQLSMALLINT, family: ColumnFamily) -> SQLLEN {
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
                SQL_TYPE_TIMESTAMP | SQL_TIMESTAMP => 16,
                _ => 6,
            },
            ColumnFamily::Binary | ColumnFamily::Other => size,
        }
    }

    /// `SQL_DESC_DISPLAY_SIZE`: the maximum characters needed to display the
    /// value in character form.
    pub(crate) fn display_size(&self, type_code: SQLSMALLINT, family: ColumnFamily) -> SQLLEN {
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
/// Grow the record list so `index` exists, filling new records with default
/// metadata. An application write to record N extends `SQL_DESC_COUNT` to N.
pub(crate) fn grow_records(records: &mut Vec<DescriptorRecord>, index: usize) {
    while records.len() <= index {
        records.push(DescriptorRecord::metadata(Column::default()));
    }
}
