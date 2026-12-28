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

use std::sync::{Arc, Mutex};

use crate::odbc::attributes::MAX_ROW_ARRAY_SIZE;
use crate::odbc::convert::types::{
    CType, SQL_BIGINT, SQL_BINARY, SQL_BIT, SQL_C_DEFAULT, SQL_C_SBIGINT, SQL_C_SLONG,
    SQL_C_SSHORT, SQL_C_STINYINT, SQL_C_UBIGINT, SQL_C_ULONG, SQL_C_USHORT, SQL_C_UTINYINT,
    SQL_CHAR, SQL_CODE_DATE, SQL_CODE_TIME, SQL_CODE_TIMESTAMP, SQL_DATE, SQL_DATETIME,
    SQL_DECIMAL, SQL_DOUBLE, SQL_FLOAT, SQL_INTEGER, SQL_INTERVAL_DAY_TO_SECOND,
    SQL_INTERVAL_HOUR_TO_SECOND, SQL_INTERVAL_MINUTE_TO_SECOND, SQL_INTERVAL_SECOND,
    SQL_INTERVAL_YEAR, SQL_LONGVARBINARY, SQL_LONGVARCHAR, SQL_NUMERIC, SQL_REAL, SQL_SMALLINT,
    SQL_TIME, SQL_TIMESTAMP, SQL_TINYINT, SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP,
    SQL_VARBINARY, SQL_VARCHAR, SQL_WCHAR, SQL_WLONGVARCHAR, SQL_WVARCHAR, descriptor_c_type_size,
    is_known_sql_type,
};
use crate::odbc::diag::DiagSink;
use crate::odbc::domain::Column;
use crate::odbc::handles::{Connection, DescriptorParent, StmtId, lock};
use crate::odbc::result_set::BookmarkMode;
use crate::odbc::{
    SQL_COLUMN_LENGTH, SQL_COLUMN_PRECISION, SQL_COLUMN_SCALE, SQL_DESC_ALLOC_AUTO,
    SQL_DESC_ALLOC_TYPE, SQL_DESC_ALLOC_USER, SQL_DESC_ARRAY_SIZE, SQL_DESC_ARRAY_STATUS_PTR,
    SQL_DESC_AUTO_UNIQUE_VALUE, SQL_DESC_BASE_COLUMN_NAME, SQL_DESC_BASE_TABLE_NAME,
    SQL_DESC_BIND_OFFSET_PTR, SQL_DESC_BIND_TYPE, SQL_DESC_CASE_SENSITIVE, SQL_DESC_CATALOG_NAME,
    SQL_DESC_CONCISE_TYPE, SQL_DESC_COUNT, SQL_DESC_DATA_PTR, SQL_DESC_DATETIME_INTERVAL_CODE,
    SQL_DESC_DATETIME_INTERVAL_PRECISION, SQL_DESC_DISPLAY_SIZE, SQL_DESC_FIXED_PREC_SCALE,
    SQL_DESC_INDICATOR_PTR, SQL_DESC_LABEL, SQL_DESC_LENGTH, SQL_DESC_LITERAL_PREFIX,
    SQL_DESC_LITERAL_SUFFIX, SQL_DESC_LOCAL_TYPE_NAME, SQL_DESC_NAME, SQL_DESC_NULLABLE,
    SQL_DESC_NUM_PREC_RADIX, SQL_DESC_OCTET_LENGTH, SQL_DESC_OCTET_LENGTH_PTR,
    SQL_DESC_PARAMETER_TYPE, SQL_DESC_PRECISION, SQL_DESC_ROWS_PROCESSED_PTR, SQL_DESC_SCALE,
    SQL_DESC_SCHEMA_NAME, SQL_DESC_SEARCHABLE, SQL_DESC_TABLE_NAME, SQL_DESC_TYPE,
    SQL_DESC_TYPE_NAME, SQL_DESC_UNNAMED, SQL_DESC_UNSIGNED, SQL_DESC_UPDATABLE, SQL_NO_NULLS,
    SQL_NTS, SQL_NULLABLE, SQL_NULLABLE_UNKNOWN, SQL_PARAM_INPUT, SQLINTEGER, SQLLEN, SQLSMALLINT,
    SQLUSMALLINT,
};
mod binding;
mod field;
mod record;

pub use binding::*;
pub use field::*;
pub use record::*;

/// `SQL_MAX_IDENTIFIER_LEN`: the maximum identifier length this driver
/// declares, in characters. `SQLGetInfo` reports it as a capability value and
/// the ANSI `SQLSetDescField` write of an IPD `SQL_DESC_NAME` enforces it.
pub const MAX_IDENTIFIER_LEN: SQLINTEGER = 128;

/// The driver-defined default `SQL_DESC_PRECISION` of a `SQL_C_NUMERIC`
/// source value: the `SQL_NUMERIC_STRUCT` maximum. The C API's unset value is
/// 0; the reference makes the actual default driver-defined.
pub const NUMERIC_SOURCE_PRECISION_DEFAULT: SQLLEN = 38;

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

/// The width the host writes through `SQL_DESC_ROWS_PROCESSED_PTR` (ADR 0029).
///
/// The statement attribute `SQL_ATTR_PARAMS_PROCESSED_PTR` is `SQLULEN *` and
/// the IRD `SQL_ATTR_ROWS_FETCHED_PTR` is `SQLULEN *`; the `SQLSetDescField`
/// prose types the IPD field as `SQLUINTEGER *`. The IPD header stores the
/// width tag so the host writes the width the application selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowsProcessedWidth {
    Ulen,
    Uinteger,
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
    rows_processed_width: RowsProcessedWidth,
}

impl HeaderFields {
    fn defaults(role: DescriptorRole) -> Self {
        let implementation = matches!(
            role,
            DescriptorRole::Implicit(DescriptorKind::Ird)
                | DescriptorRole::Implicit(DescriptorKind::Ipd)
        );
        Self {
            array_size: 1,
            bind_type: 0,
            array_status_ptr: 0,
            bind_offset_ptr: 0,
            rows_processed_ptr: if implementation { None } else { Some(0) },
            rows_processed_width: RowsProcessedWidth::Ulen,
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
    /// The verbose `SQL_DESC_TYPE` (`SQL_DATETIME` or `SQL_INTERVAL`) when the
    /// application wrote the verbose family rather than a concise type.
    verbose_type: Option<SQLSMALLINT>,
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
    kind: DescriptorRole,
    parent: DescriptorParent,
    /// One record per descriptor column. A record owns the column metadata and,
    /// for an application descriptor, the application's binding.
    records: Mutex<Vec<DescriptorRecord>>,
    /// The writable header fields.
    header: Mutex<HeaderFields>,
    /// The application's column-0 bookmark record, kept apart from the 1-based
    /// records so `SQL_DESC_COUNT` is unaffected (ADR 0010 decision 14). Only
    /// an ARD or an explicitly allocated application descriptor uses it.
    bookmark: Mutex<BookmarkRecordFields>,
    diags: DiagSink,
}

/// The three ARD header fields a fetch needs, read under one lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeaderSnapshot {
    pub array_size: SQLLEN,
    pub bind_type: SQLLEN,
    pub bind_offset_ptr: usize,
}

/// Whether a successful record-field write is a type or type-attribute change
/// that clears the record's effective `SQL_DESC_DATA_PTR` (the reference's
/// "Sequence of Setting Descriptor Fields" step 3). Header fields and the
/// deferred pointers, `SQL_DESC_PARAMETER_TYPE`, `SQL_DESC_UNNAMED`, and
/// `SQL_DESC_NAME` are not triggers.
fn is_type_change_trigger(field: SQLUSMALLINT) -> bool {
    matches!(
        field,
        SQL_DESC_TYPE
            | SQL_DESC_CONCISE_TYPE
            | SQL_DESC_DATETIME_INTERVAL_CODE
            | SQL_DESC_OCTET_LENGTH
            | SQL_DESC_PRECISION
            | SQL_DESC_SCALE
            | SQL_DESC_LENGTH
            | SQL_DESC_NUM_PREC_RADIX
    )
}

impl Descriptor {
    /// One of the four implicit descriptors owned by a statement.
    pub fn implicit(kind: DescriptorKind, statement: StmtId) -> Self {
        Self {
            kind: DescriptorRole::Implicit(kind),
            parent: DescriptorParent::Statement(statement),
            records: Mutex::new(Vec::new()),
            header: Mutex::new(HeaderFields::defaults(DescriptorRole::Implicit(kind))),
            bookmark: Mutex::new(BookmarkRecordFields::default()),
            diags: DiagSink::new(),
        }
    }

    /// An explicitly allocated descriptor owned by a connection. Its ARD/APD
    /// role is assigned when it is bound to a statement.
    pub fn explicit(connection: Arc<Connection>) -> Self {
        Self {
            kind: DescriptorRole::Explicit,
            parent: DescriptorParent::Connection(connection),
            records: Mutex::new(Vec::new()),
            header: Mutex::new(HeaderFields::defaults(DescriptorRole::Explicit)),
            bookmark: Mutex::new(BookmarkRecordFields::default()),
            diags: DiagSink::new(),
        }
    }

    pub fn kind(&self) -> Option<DescriptorKind> {
        match self.kind {
            DescriptorRole::Implicit(kind) => Some(kind),
            DescriptorRole::Explicit => None,
        }
    }

    /// The descriptor's diagnostic sink.
    pub fn diags(&self) -> &DiagSink {
        &self.diags
    }

    /// The parent handle: the statement for an implicit descriptor, the
    /// connection for an explicit one.
    pub(crate) fn parent(&self) -> DescriptorParent {
        self.parent.clone()
    }

    /// `SQL_DESC_ALLOC_TYPE`: automatic for an implicit descriptor, user for an
    /// explicitly allocated one.
    pub fn alloc_type(&self) -> SQLSMALLINT {
        if matches!(self.kind, DescriptorRole::Implicit(_)) {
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
                record.descriptor_numeric(self.kind(), field)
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
        match self.kind() {
            Some(DescriptorKind::Ard) => match record.binding {
                RecordBinding::Column(binding) => Some(binding.target_type),
                _ => None,
            },
            Some(DescriptorKind::Apd) => match record.binding {
                RecordBinding::Parameter(parameter) => Some(parameter.value_type),
                _ => None,
            },
            Some(DescriptorKind::Ipd) => match record.binding {
                RecordBinding::Parameter(parameter) => Some(parameter.parameter_type),
                _ => None,
            },
            Some(DescriptorKind::Ird) => Some(concise_type(record.column.type_code)),
            None => None,
        }
    }

    /// `SQLGetDescRec`'s `TypePtr`: `SQL_DATETIME` for a datetime record,
    /// `SQL_INTERVAL` for an interval record, the effective concise type
    /// otherwise, and `SQL_C_DEFAULT` when nothing set it.
    fn desc_rec_type(&self, record: &DescriptorRecord) -> SQLSMALLINT {
        if let Some(verbose) = record.overrides.verbose_type {
            return verbose;
        }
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

    /// Store `SQL_DESC_ROWS_PROCESSED_PTR` directly; 0 clears it. The statement
    /// attributes (`SQL_ATTR_ROWS_FETCHED_PTR`, `SQL_ATTR_PARAMS_PROCESSED_PTR`)
    /// are `SQLULEN *`, so this sets the width tag to `SQLULEN`.
    pub fn set_rows_processed_ptr(&self, pointer: usize) {
        let mut header = lock(&self.header);
        header.rows_processed_ptr = Some(pointer);
        header.rows_processed_width = RowsProcessedWidth::Ulen;
    }

    /// The width tag for `SQL_DESC_ROWS_PROCESSED_PTR` (ADR 0029).
    pub fn rows_processed_width(&self) -> RowsProcessedWidth {
        lock(&self.header).rows_processed_width
    }

    /// Whether this descriptor takes the application binding headers: the ARD,
    /// the APD, and an explicit descriptor whose role is not yet assigned.
    fn supports_bind_fields(&self) -> bool {
        matches!(
            self.kind(),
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
            record.binding = RecordBinding::Parameter(ParameterBinding {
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
    /// Each column's detail metadata is resolved once here.
    ///
    /// Returns `Err(MaterializeError::Nullability)` when a column's nullability
    /// is malformed (present outside the three ODBC values), or
    /// `Err(MaterializeError::Detail)` when a present column detail value is
    /// outside its valid set. Both leave the existing records untouched; the
    /// caller reports such a reply as `HY000` and installs no result.
    pub fn materialize(&self, columns: &[Column]) -> Result<(), MaterializeError> {
        self.validate_columns(columns)?;
        let mut records = lock(&self.records);
        records.clear();
        records.extend(columns.iter().cloned().map(DescriptorRecord::metadata));
        Ok(())
    }

    /// Check column metadata without changing the descriptor records.
    ///
    /// Returns `Err(MaterializeError::Nullability)` when a column's nullability
    /// is malformed (present outside the three ODBC values), or
    /// `Err(MaterializeError::Detail)` when a present column detail value is
    /// outside its valid set.
    pub fn validate_columns(&self, columns: &[Column]) -> Result<(), MaterializeError> {
        if columns
            .iter()
            .any(|column| column_nullability(column).is_none())
        {
            return Err(MaterializeError::Nullability);
        }
        if columns.iter().any(|column| !column_detail_valid(column)) {
            return Err(MaterializeError::Detail);
        }
        Ok(())
    }

    /// Bind one column to an application buffer, replacing an earlier binding
    /// for the same column. The record for the column is created (with empty
    /// metadata) when the descriptor does not have one yet, so the record
    /// count grows to the highest bound column. An indicator-only binding
    /// (`target_value` zero with a non-zero indicator/octet-length pointer) is
    /// stored the same way and grows the count. Descriptor column 0 is the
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
        records[index].binding = RecordBinding::Column(binding);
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
            verbose_type: None,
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
        if self.kind() == Some(DescriptorKind::Ird) {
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
        record.overrides.verbose_type = stored.verbose_type;
        record.overrides.octet_length = stored.octet_length;
        record.overrides.precision = stored.precision;
        record.overrides.scale = stored.scale;
        record
    }

    /// A numeric record-0 field, or `None` when this descriptor has no bookmark
    /// record or the field is not one of its numeric fields.
    pub fn bookmark_numeric(&self, mode: BookmarkMode, field: SQLUSMALLINT) -> Option<SQLLEN> {
        if self.kind() == Some(DescriptorKind::Ird) {
            return self.bookmark_record(mode).numeric_attribute(field);
        }
        if !matches!(self.kind(), Some(DescriptorKind::Ard) | None) {
            return None;
        }
        let stored = *lock(&self.bookmark);
        Some(match field {
            SQL_DESC_TYPE => SQLLEN::from(
                stored
                    .verbose_type
                    .unwrap_or_else(|| verbose_type(stored.concise_type.unwrap_or(SQL_C_DEFAULT))),
            ),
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
        if !matches!(self.kind(), Some(DescriptorKind::Ard) | None) {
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
        if !matches!(self.kind(), Some(DescriptorKind::Ard) | None) {
            return Err(DescriptorSetError::InvalidIndex);
        }
        match value {
            DescriptorFieldValue::Integer(value) => {
                let mut stored = lock(&self.bookmark);
                match field {
                    SQL_DESC_CONCISE_TYPE => {
                        stored.concise_type = Some(narrow_type_code(*value));
                        stored.verbose_type = None;
                    }
                    SQL_DESC_TYPE => {
                        let type_code = narrow_type_code(*value);
                        if is_concise_datetime_or_interval_type(type_code) {
                            return Err(DescriptorSetError::InconsistentData);
                        }
                        if matches!(type_code, SQL_DATETIME | SQL_INTERVAL_TYPE_CODE) {
                            // The bookmark record has no subcode field, so the
                            // verbose family derives its concise type from
                            // subcode 0.
                            stored.concise_type = Some(concise_type_for_subtype(type_code, 0));
                            stored.verbose_type = Some(type_code);
                        } else {
                            stored.concise_type = Some(type_code);
                            stored.verbose_type = None;
                        }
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
        if !matches!(self.kind(), Some(DescriptorKind::Ard) | None) {
            return Err(DescriptorSetError::InvalidIndex);
        }
        let verbose = matches!(type_code, SQL_DATETIME | SQL_INTERVAL_TYPE_CODE);
        let concise_type = concise_type_for_subtype(type_code, sub_type);
        let datetime_interval_code = verbose.then_some(sub_type);
        self.check_data_ptr_values(
            Some(concise_type),
            Some(length),
            datetime_interval_code,
            Some(SQLLEN::from(precision)),
            Some(SQLLEN::from(scale)),
        )?;
        let mut stored = lock(&self.bookmark);
        stored.concise_type = Some(concise_type);
        stored.verbose_type = verbose.then_some(type_code);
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
        records[index].binding = RecordBinding::Parameter(binding);
        // A new binding replaces the whole application buffer binding, so a
        // stale `SQLSetDescRec`/`SQLSetDescField` override (including a null
        // `SQL_DESC_DATA_PTR` clear) cannot keep the old pointers in front of
        // it.
        records[index].overrides.clear_binding();
        Ok(())
    }

    /// Release one parameter's binding. Unbinding a parameter that was not
    /// bound is a no-op; the record stays, so the APD count is unchanged.
    pub fn unbind_parameter(&self, parameter_number: SQLUSMALLINT) {
        let Some(index) = usize::from(parameter_number).checked_sub(1) else {
            return;
        };
        if let Some(record) = lock(&self.records).get_mut(index) {
            record.binding = RecordBinding::None;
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
    /// IPD target and do not supply the source scale. A record whose effective
    /// `SQL_DESC_DATA_PTR` is null (a direct null write or a type-change clear)
    /// is unbound and not returned; a NULL parameter bound with a null value
    /// pointer and a non-null indicator is still returned.
    pub fn bound_parameters(&self) -> Vec<(usize, ParameterBinding)> {
        lock(&self.records)
            .iter()
            .enumerate()
            .filter_map(|(index, record)| match record.binding {
                RecordBinding::Parameter(mut binding) if record.overrides.data_ptr != Some(0) => {
                    binding.source_precision = record.source_precision();
                    binding.source_scale = record.source_scale();
                    Some((index + 1, binding))
                }
                _ => None,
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
            record.binding = RecordBinding::None;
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

    /// Release every ordinary column binding (`SQLFreeStmt(SQL_UNBIND)`). The
    /// 1-based records are cleared, so the ARD's `SQL_DESC_COUNT` returns to 0.
    /// The column-0 bookmark record and its binding are kept: the reference
    /// says `SQL_UNBIND` does not unbind the bookmark column (unbinding it is a
    /// null `SQL_DESC_DATA_PTR` write on record 0).
    pub fn clear_bindings(&self) {
        lock(&self.records).clear();
    }

    /// The bound columns in ascending column order, with a binding attached.
    ///
    /// A record bound by `SQLBindCol` contributes its stored binding. A record
    /// whose `SQL_DESC_DATA_PTR` was written directly (`SQLSetDescRec` or
    /// `SQLSetDescField`) contributes a synthesized binding, so the fetch
    /// honors descriptor-record binds as well as `SQLBindCol`. Per-record
    /// pointer and type overrides win over the stored binding.
    pub fn bound_columns(&self) -> Vec<(usize, ColumnBinding)> {
        let mut columns = Vec::new();
        self.bound_columns_into(&mut columns);
        columns
    }

    /// Fill `columns` with the bound columns in ascending column order,
    /// reusing the caller's allocation.
    ///
    /// The filter order and lock scope match [`Self::bound_columns`]; a fetch
    /// reuses one buffer per statement instead of allocating a fresh `Vec`.
    pub fn bound_columns_into(&self, columns: &mut Vec<(usize, ColumnBinding)>) {
        columns.clear();
        columns.extend(
            lock(&self.records)
                .iter()
                .enumerate()
                .filter_map(|(index, record)| {
                    record
                        .effective_column_binding()
                        .map(|binding| (index + 1, binding))
                }),
        );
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
        if self.kind() == Some(DescriptorKind::Ird) {
            return Err(DescriptorSetError::ImplementationRow);
        }
        if rec_number <= 0 {
            return Err(DescriptorSetError::InvalidIndex);
        }
        if self.kind() != Some(DescriptorKind::Ipd) {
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
            if !matches!(self.kind(), Some(DescriptorKind::Ard) | None) {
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
        if self.kind() == Some(DescriptorKind::Ird) {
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
    /// `concise_type` is the effective concise type: a verbose
    /// `SQL_DATETIME`/`SQL_INTERVAL` `SQL_DESC_TYPE` write is resolved to its
    /// concise type by the caller, so a concise `SQL_TIME`/`SQL_C_TIME` (10)
    /// stays time rather than being read as the verbose `SQL_INTERVAL` (10).
    /// The reference's valid-type rule admits ODBC C or SQL types. A declared
    /// precision of 0 is the C API's unset default and makes no range
    /// comparison; an absent value skips its rule.
    fn check_data_ptr_values(
        &self,
        concise_type: Option<SQLSMALLINT>,
        length: Option<SQLLEN>,
        datetime_interval_code: Option<SQLSMALLINT>,
        precision: Option<SQLLEN>,
        scale: Option<SQLLEN>,
    ) -> Result<(), DescriptorSetError> {
        let ipd = self.kind() == Some(DescriptorKind::Ipd);
        let concise_type = match concise_type {
            Some(concise_type) => concise_type,
            // An IPD record has no `SQL_C_DEFAULT`; it must declare a SQL type.
            None if ipd => return Err(DescriptorSetError::InconsistentData),
            None => SQL_C_DEFAULT,
        };
        let valid = if ipd {
            is_known_sql_type(concise_type)
        } else {
            CType::try_from(concise_type).is_ok()
        };
        if !valid {
            return Err(DescriptorSetError::InconsistentData);
        }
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
        if let Some((max_precision, scale_rule)) = numeric_consistency_bounds(concise_type) {
            if let Some(precision) = precision
                && (precision < 0 || precision > max_precision)
            {
                return Err(DescriptorSetError::InconsistentData);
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
        if has_seconds_precision(concise_type)
            && let Some(precision) = precision
            && !(0..=9).contains(&precision)
        {
            return Err(DescriptorSetError::InconsistentData);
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
        match self.kind() {
            Some(DescriptorKind::Ard) => match record.binding {
                RecordBinding::Column(binding) => descriptor_c_type_size(binding.target_type)
                    .map_or(binding.buffer_length, |size| size as SQLLEN)
                    .into(),
                _ => None,
            },
            Some(DescriptorKind::Apd) => match record.binding {
                RecordBinding::Parameter(parameter) => descriptor_c_type_size(parameter.value_type)
                    .map_or(parameter.buffer_length, |size| size as SQLLEN)
                    .into(),
                _ => None,
            },
            None | Some(DescriptorKind::Ird) | Some(DescriptorKind::Ipd) => None,
        }
    }

    /// The record's declared `SQL_DESC_PRECISION` for the consistency check:
    /// an application field write, else the binding's effective precision. An
    /// APD binding declares `ColumnSize`; an IPD binding declares the mapped
    /// IPD field (`ColumnSize` for the five numeric types, `DecimalDigits` for
    /// time/timestamp and seconds-bearing interval types, 0 otherwise). The
    /// column-derived metadata is not a declared value here.
    fn declared_precision(&self, record: &DescriptorRecord) -> Option<SQLLEN> {
        if let Some(precision) = record.overrides.precision {
            return Some(precision);
        }
        match self.kind() {
            Some(DescriptorKind::Apd) => match record.binding {
                RecordBinding::Parameter(parameter) => Some(parameter.column_size),
                _ => None,
            },
            Some(DescriptorKind::Ipd) => match record.binding {
                RecordBinding::Parameter(parameter) => Some(
                    if ipd_precision_from_column_size(parameter.parameter_type) {
                        parameter.column_size
                    } else if ipd_precision_from_decimal_digits(parameter.parameter_type) {
                        parameter.decimal_digits
                    } else {
                        0
                    },
                ),
                _ => None,
            },
            Some(DescriptorKind::Ard) | Some(DescriptorKind::Ird) | None => None,
        }
    }

    /// The record's declared `SQL_DESC_SCALE` for the consistency check: an
    /// application field write, else the binding's effective scale. An APD
    /// binding declares `DecimalDigits`; an IPD binding declares
    /// `DecimalDigits` for `SQL_NUMERIC`/`SQL_DECIMAL` and 0 otherwise.
    fn declared_scale(&self, record: &DescriptorRecord) -> Option<SQLLEN> {
        if let Some(scale) = record.overrides.scale {
            return Some(scale);
        }
        match self.kind() {
            Some(DescriptorKind::Apd) => match record.binding {
                RecordBinding::Parameter(parameter) => Some(parameter.decimal_digits),
                _ => None,
            },
            Some(DescriptorKind::Ipd) => match record.binding {
                RecordBinding::Parameter(parameter) => {
                    Some(if ipd_scale_is_mapped(parameter.parameter_type) {
                        parameter.decimal_digits
                    } else {
                        0
                    })
                }
                _ => None,
            },
            Some(DescriptorKind::Ard) | Some(DescriptorKind::Ird) | None => None,
        }
    }

    /// Reject a write to an implementation row descriptor, which is read-only
    /// except for its two pointer headers (`HY016`). This is the one role check
    /// every descriptor write goes through.
    pub fn require_writable(&self, field: SQLUSMALLINT) -> Result<(), DescriptorSetError> {
        if self.kind() == Some(DescriptorKind::Ird)
            && !matches!(
                field,
                SQL_DESC_ARRAY_STATUS_PTR | SQL_DESC_ROWS_PROCESSED_PTR
            )
        {
            return Err(DescriptorSetError::ImplementationRow);
        }
        Ok(())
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
        self.require_writable(field)?;
        if self.kind() == Some(DescriptorKind::Ird)
            && field == SQL_DESC_DATETIME_INTERVAL_PRECISION
            && rec_number > 0
        {
            return Err(DescriptorSetError::ImplementationRow);
        }

        if is_header_field(field)
            && !(field == SQL_DESC_DATETIME_INTERVAL_PRECISION && rec_number > 0)
        {
            return self.set_header_field(field, &value);
        }

        if rec_number < 0 {
            return Err(DescriptorSetError::InvalidIndex);
        }
        // Record 0 is the bookmark record of an application descriptor.
        if rec_number == 0 {
            self.set_bookmark_field(field, &value)?;
            if is_type_change_trigger(field) {
                self.clear_bookmark_data_ptr();
            }
            return Ok(());
        }
        let index = (rec_number as usize) - 1;
        // Every `SQL_DESC_DATA_PTR` write runs the consistency check after the
        // IRD and record-index errors above. On an IPD the write only forces
        // the check and stores nothing; the other record pointer fields keep
        // their field-validity outcome.
        if field == SQL_DESC_DATA_PTR {
            self.check_data_ptr_record(rec_number)?;
            if self.kind() == Some(DescriptorKind::Ipd) {
                return Ok(());
            }
        }
        match value {
            DescriptorFieldValue::Integer(value) => self.set_record_numeric(index, field, value)?,
            DescriptorFieldValue::Pointer(value) => self.set_record_pointer(index, field, value)?,
            DescriptorFieldValue::Text(text) => self.set_record_text(index, field, text)?,
        }
        // The reference's "Sequence of Setting Descriptor Fields" step 3: a
        // successful type or type-attribute write after `SQL_DESC_DATA_PTR`
        // clears the effective data pointer and unbinds the record.
        if is_type_change_trigger(field) {
            self.clear_record_data_ptr(index);
        }
        Ok(())
    }

    /// Clear the bookmark record's `SQL_DESC_DATA_PTR` after a successful
    /// type/type-attribute write. The indicator and octet-length pointers are
    /// not affected.
    fn clear_bookmark_data_ptr(&self) {
        lock(&self.bookmark).data_ptr = 0;
    }

    /// Clear a record's effective `SQL_DESC_DATA_PTR` after a successful
    /// type/type-attribute write. An IPD never stores `SQL_DESC_DATA_PTR`, so
    /// the rule is a no-op there. On an application descriptor the clear is
    /// the same override a null `SQL_DESC_DATA_PTR` write stores: an ARD
    /// binding with indicator/octet-length pointers becomes indicator-only,
    /// and one without becomes fully unbound. An explicitly allocated
    /// descriptor (`kind == None`) has no implicit binding read path, so its
    /// `SQLBindCol`/`SQLBindParameter` binding also counts as an effective
    /// data pointer.
    fn clear_record_data_ptr(&self, index: usize) {
        if self.kind() == Some(DescriptorKind::Ipd) {
            return;
        }
        let mut records = lock(&self.records);
        let record = &mut records[index];
        let pointer = record
            .descriptor_pointer(self.kind(), SQL_DESC_DATA_PTR)
            .or_else(|| {
                if self.kind().is_some() {
                    return None;
                }
                match record.binding {
                    RecordBinding::Column(binding) => Some(binding.target_value),
                    RecordBinding::Parameter(parameter) => Some(parameter.value),
                    RecordBinding::None => None,
                }
            });
        if pointer.is_some_and(|pointer| pointer != 0) {
            record.overrides.data_ptr = Some(0);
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
                if self.kind() == Some(DescriptorKind::Ipd) {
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
                let mut header = lock(&self.header);
                header.rows_processed_ptr = Some(*pointer);
                // ADR 0029: the IPD field set through SQLSetDescField is
                // SQLUINTEGER *; the IRD and application descriptors stay
                // SQLULEN *.
                header.rows_processed_width = if self.kind() == Some(DescriptorKind::Ipd) {
                    RowsProcessedWidth::Uinteger
                } else {
                    RowsProcessedWidth::Ulen
                };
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
            SQL_DESC_CONCISE_TYPE => {
                let type_code = narrow_type_code(value);
                let mut records = lock(&self.records);
                grow_records(&mut records, index);
                let record = &mut records[index];
                record.overrides.concise_type = Some(type_code);
                record.overrides.verbose_type = None;
                record.overrides.datetime_interval_code = None;
                Ok(())
            }
            SQL_DESC_TYPE => {
                let type_code = narrow_type_code(value);
                if is_concise_datetime_or_interval_type(type_code) {
                    return Err(DescriptorSetError::InconsistentData);
                }
                let mut records = lock(&self.records);
                grow_records(&mut records, index);
                if matches!(type_code, SQL_DATETIME | SQL_INTERVAL_TYPE_CODE) {
                    // The verbose `SQL_DATETIME`/`SQL_INTERVAL` family derives
                    // its concise type from the record's subcode. The value 10
                    // is both verbose `SQL_INTERVAL` and concise `SQL_TIME`;
                    // the `SQL_DESC_TYPE` argument position makes it verbose.
                    let subcode = self.datetime_interval_code(&records[index]);
                    let record = &mut records[index];
                    record.overrides.concise_type =
                        Some(concise_type_for_subtype(type_code, subcode));
                    record.overrides.verbose_type = Some(type_code);
                    record.overrides.datetime_interval_code = Some(SQLLEN::from(subcode));
                } else {
                    let record = &mut records[index];
                    record.overrides.concise_type = Some(type_code);
                    record.overrides.verbose_type = None;
                    record.overrides.datetime_interval_code = None;
                }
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
                let code = narrow_type_code(value);
                let mut records = lock(&self.records);
                grow_records(&mut records, index);
                let record = &mut records[index];
                record.overrides.datetime_interval_code = Some(value);
                // The reference's interdependence rule: setting the subcode
                // also sets `SQL_DESC_TYPE` and `SQL_DESC_CONCISE_TYPE`. A
                // verbose `SQL_DESC_TYPE` write stores its family; otherwise
                // the record's effective type selects the family, and a
                // non-datetime or unset type keeps the override-only behavior.
                if let Some(verbose) = record.overrides.verbose_type {
                    record.overrides.concise_type = Some(concise_type_for_subtype(verbose, code));
                } else if let Some(type_code) = self.effective_type(record) {
                    if ColumnFamily::of(type_code) == ColumnFamily::DateTime {
                        record.overrides.concise_type =
                            Some(concise_type_for_subtype(SQL_DATETIME, code));
                    } else if is_interval_type(type_code) {
                        record.overrides.concise_type =
                            Some(concise_type_for_subtype(SQL_INTERVAL_TYPE_CODE, code));
                    }
                }
                Ok(())
            }
            SQL_DESC_DATETIME_INTERVAL_PRECISION => {
                let mut records = lock(&self.records);
                grow_records(&mut records, index);
                records[index].overrides.datetime_interval_precision = Some(value);
                Ok(())
            }
            // PARAMETER_TYPE and UNNAMED are IPD-only record fields; the ARD,
            // APD, and an explicit application descriptor report HY091.
            SQL_DESC_PARAMETER_TYPE if self.kind() == Some(DescriptorKind::Ipd) => {
                let mut records = lock(&self.records);
                grow_records(&mut records, index);
                records[index].overrides.parameter_type = Some(value);
                Ok(())
            }
            SQL_DESC_UNNAMED if self.kind() == Some(DescriptorKind::Ipd) => {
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
            self.kind(),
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
        if field != SQL_DESC_NAME || self.kind() != Some(DescriptorKind::Ipd) {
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
        let verbose = matches!(type_code, SQL_DATETIME | SQL_INTERVAL_TYPE_CODE);
        let concise_type = concise_type_for_subtype(type_code, sub_type);
        let datetime_interval_code = verbose.then_some(sub_type);
        self.check_data_ptr_values(
            Some(concise_type),
            Some(length),
            datetime_interval_code,
            Some(SQLLEN::from(precision)),
            Some(SQLLEN::from(scale)),
        )?;
        let index = (rec_number as usize) - 1;
        if data_ptr.is_none() && matches!(self.kind(), Some(DescriptorKind::Ard) | None) {
            self.unbind_record(index);
            return Ok(());
        }
        let mut records = lock(&self.records);
        grow_records(&mut records, index);
        let record = &mut records[index];
        record.overrides.concise_type = Some(concise_type);
        record.overrides.verbose_type = verbose.then_some(type_code);
        // A verbose `Type` stores `SubType`; every other type clears the code to
        // 0, as the SQLSetDescField `SQL_DESC_TYPE` rule requires. A later
        // direct field write still overrides this.
        record.overrides.datetime_interval_code =
            Some(if verbose { SQLLEN::from(sub_type) } else { 0 });
        record.overrides.octet_length = Some(length);
        record.overrides.precision = Some(SQLLEN::from(precision));
        record.overrides.scale = Some(SQLLEN::from(scale));
        // The IPD's `DATA_PTR` only forces the consistency check; the reference
        // says its value is not stored and cannot be retrieved.
        if self.kind() != Some(DescriptorKind::Ipd) {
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
            record.binding = RecordBinding::None;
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

#[cfg(test)]
mod tests {
    use crate::odbc::domain::{Column, ColumnDetail};

    use super::{
        ColumnBinding, Descriptor, DescriptorFieldValue, DescriptorFieldValueKind, DescriptorKind,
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
        SQL_INTERVAL_SECOND, SQL_LONGVARBINARY, SQL_LONGVARCHAR, SQL_NUMERIC, SQL_REAL,
        SQL_SMALLINT, SQL_TIME, SQL_TIMESTAMP, SQL_TINYINT, SQL_TYPE_DATE, SQL_TYPE_TIME,
        SQL_VARBINARY, SQL_VARCHAR, SQL_WCHAR, SQL_WLONGVARCHAR, SQL_WVARCHAR,
    };
    use crate::odbc::handles::{Connection, DescriptorParent, StmtId};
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
                record
                    .descriptor_numeric(Some(DescriptorKind::Ird), SQL_DESC_DATETIME_INTERVAL_CODE),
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

    #[test]
    fn header_and_record_writes_round_trip() {
        let descriptor = explicit_desc(1);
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
                Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1)),
            ),
            (
                Some(DescriptorKind::Apd),
                Descriptor::implicit(DescriptorKind::Apd, StmtId::from(1)),
            ),
            (
                Some(DescriptorKind::Ipd),
                Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1)),
            ),
            (None, explicit_desc(1)),
        ];
        let fields = [
            (SQL_DESC_PRECISION, 10),
            (SQL_DESC_SCALE, 2),
            (SQL_DESC_NUM_PREC_RADIX, 10),
            (SQL_DESC_LENGTH, 12),
            (SQL_DESC_DATETIME_INTERVAL_CODE, 3),
            (SQL_DESC_DATETIME_INTERVAL_PRECISION, 3),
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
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
            Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1)),
            Descriptor::implicit(DescriptorKind::Apd, StmtId::from(1)),
            explicit_desc(1),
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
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
        let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
        for field in [
            SQL_DESC_PRECISION,
            SQL_DESC_SCALE,
            SQL_DESC_NUM_PREC_RADIX,
            SQL_DESC_LENGTH,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            SQL_DESC_DATETIME_INTERVAL_PRECISION,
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
        let descriptor = explicit_desc(1);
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
        assert_eq!(
            ipd.set_field(0, SQL_DESC_CONCISE_TYPE, DescriptorFieldValue::Integer(1)),
            Err(DescriptorSetError::InvalidIndex)
        );
    }

    #[test]
    fn read_only_and_implementation_row_fields_are_rejected() {
        let descriptor = explicit_desc(1);
        assert_eq!(
            descriptor.set_field(0, SQL_DESC_ALLOC_TYPE, DescriptorFieldValue::Integer(1)),
            Err(DescriptorSetError::ReadOnly)
        );

        let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
        let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(1));
        let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
        let explicit = explicit_desc(1);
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
        let explicit = explicit_desc(1);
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
        let character = explicit_desc(2);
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(3));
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(4));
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(2));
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
        let explicit = explicit_desc(1);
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(2));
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
        let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(3));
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
        let explicit = explicit_desc(1);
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
        let null_explicit = explicit_desc(2);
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

    #[test]
    fn get_desc_rec_length_is_octet_length_on_every_descriptor_type() {
        let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
        ird.materialize(&[
            integer(),
            Column {
                name: "created_at".to_owned(),
                type_code: 93,
                column_size: 23,
                decimal_digits: 3,
                nullable: false,
                nullability: None,
                detail: None,
            },
        ])
        .expect("materialize");

        let count = ird.record(1).expect("integer record");
        assert_eq!(ird.desc_rec_numeric(&count, SQL_DESC_OCTET_LENGTH), Some(4));
        let timestamp = ird.record(2).expect("timestamp record");
        assert_eq!(
            ird.desc_rec_numeric(&timestamp, SQL_DESC_OCTET_LENGTH),
            Some(16)
        );

        let descriptor = explicit_desc(9);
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
        let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
        ird.materialize(&[
            integer(),
            Column {
                name: "created_at".to_owned(),
                type_code: 93,
                column_size: 23,
                decimal_digits: 3,
                nullable: false,
                nullability: None,
                detail: None,
            },
        ])
        .expect("materialize");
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
        let descriptor = explicit_desc(9);
        descriptor
            .set_field(0, SQL_DESC_COUNT, DescriptorFieldValue::Integer(2))
            .expect("count");
        let unwritten = descriptor.record(2).expect("record 2");
        assert_eq!(
            descriptor.desc_rec_numeric(&unwritten, SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_C_DEFAULT))
        );

        // An ARD binding overrides the type; the subtype stays 0.
        let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(7));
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
        let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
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
        ])
        .expect("materialize");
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
        let descriptor = explicit_desc(3);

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
        let descriptor = explicit_desc(3);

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
        let descriptor = explicit_desc(3);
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
        let descriptor = explicit_desc(3);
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
        let descriptor = explicit_desc(3);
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
        let descriptor = explicit_desc(1);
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
        let descriptor = explicit_desc(1);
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
        let descriptor = explicit_desc(1);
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
        let datetime = explicit_desc(1);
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
        let numeric = explicit_desc(2);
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
        let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(3));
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
        let timestamp = explicit_desc(4);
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

        // Bullet (3): the ODBC 2.x concise time and timestamp types carry a
        // seconds precision too.
        for (index, type_code) in [SQL_TIME, SQL_TIMESTAMP].into_iter().enumerate() {
            let descriptor = explicit_desc(5 + index);
            descriptor
                .set_field(
                    1,
                    SQL_DESC_CONCISE_TYPE,
                    DescriptorFieldValue::Integer(SQLLEN::from(type_code)),
                )
                .expect("type");
            descriptor
                .set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10))
                .expect("precision");
            assert_eq!(
                descriptor.check_data_ptr_record(1),
                Err(DescriptorSetError::InconsistentData)
            );
        }
    }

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

    #[test]
    fn ipd_reports_column_size_and_decimal_digits_for_mapped_types() {
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
        let read = |field: SQLUSMALLINT| -> SQLLEN {
            let record = ipd.record(1).expect("IPD record 1");
            record
                .descriptor_numeric(Some(DescriptorKind::Ipd), field)
                .expect("numeric field")
        };
        let bind = |parameter_type: SQLSMALLINT, column_size: SQLLEN, decimal_digits: SQLLEN| {
            ipd.bind_parameter(
                1,
                parameter_binding(parameter_type, column_size, decimal_digits),
            )
            .expect("bind parameter");
        };

        // Character (narrow and wide) and binary: LENGTH = ColumnSize.
        for parameter_type in [
            SQL_CHAR,
            SQL_VARCHAR,
            SQL_LONGVARCHAR,
            SQL_WCHAR,
            SQL_WVARCHAR,
            SQL_WLONGVARCHAR,
            SQL_BINARY,
            SQL_VARBINARY,
            SQL_LONGVARBINARY,
        ] {
            bind(parameter_type, 20, 5);
            assert_eq!(read(SQL_DESC_LENGTH), 20, "type {parameter_type} LENGTH");
            assert_eq!(read(SQL_DESC_PRECISION), 0);
            assert_eq!(read(SQL_DESC_SCALE), 0, "type {parameter_type} SCALE");
        }

        // Datetime, both identifier families: LENGTH = ColumnSize; PRECISION =
        // DecimalDigits for time and timestamp, 0 for date.
        for (parameter_type, column_size, decimal_digits, precision) in [
            (SQL_DATE, 10, 0, 0),
            (SQL_TIME, 8, 3, 3),
            (SQL_TIMESTAMP, 23, 3, 3),
            (SQL_TYPE_DATE, 10, 0, 0),
            (SQL_TYPE_TIME, 8, 3, 3),
            (SQL_TYPE_TIMESTAMP, 23, 3, 3),
        ] {
            bind(parameter_type, column_size, decimal_digits);
            assert_eq!(
                read(SQL_DESC_LENGTH),
                column_size,
                "type {parameter_type} LENGTH"
            );
            assert_eq!(
                read(SQL_DESC_PRECISION),
                precision,
                "type {parameter_type} PRECISION"
            );
            assert_eq!(read(SQL_DESC_SCALE), 0, "type {parameter_type} SCALE");
        }

        // Intervals: LENGTH = ColumnSize; PRECISION = DecimalDigits only for
        // the seconds-bearing types.
        for parameter_type in SQL_INTERVAL_YEAR..=SQL_INTERVAL_MINUTE_TO_SECOND {
            bind(parameter_type, 10, 4);
            let seconds = matches!(
                parameter_type,
                SQL_INTERVAL_SECOND
                    | SQL_INTERVAL_DAY_TO_SECOND
                    | SQL_INTERVAL_HOUR_TO_SECOND
                    | SQL_INTERVAL_MINUTE_TO_SECOND
            );
            assert_eq!(
                read(SQL_DESC_LENGTH),
                10,
                "interval {parameter_type} LENGTH"
            );
            assert_eq!(
                read(SQL_DESC_PRECISION),
                if seconds { 4 } else { 0 },
                "interval {parameter_type} PRECISION"
            );
            assert_eq!(read(SQL_DESC_SCALE), 0, "interval {parameter_type} SCALE");
            assert_eq!(
                read(SQL_DESC_DATETIME_INTERVAL_PRECISION),
                2,
                "interval {parameter_type} DATETIME_INTERVAL_PRECISION"
            );
        }
        // A seconds-bearing interval's default seconds precision is 6.
        bind(SQL_INTERVAL_SECOND, 10, 0);
        assert_eq!(
            read(SQL_DESC_PRECISION),
            6,
            "interval default seconds precision"
        );

        // Exact and approximate numeric: PRECISION = ColumnSize; SCALE =
        // DecimalDigits for DECIMAL/NUMERIC only.
        for (parameter_type, column_size, decimal_digits, scale) in [
            (SQL_DECIMAL, 12, 4, 4),
            (SQL_NUMERIC, 12, 4, 4),
            (SQL_FLOAT, 24, 4, 0),
            (SQL_REAL, 24, 4, 0),
            (SQL_DOUBLE, 24, 4, 0),
        ] {
            bind(parameter_type, column_size, decimal_digits);
            assert_eq!(read(SQL_DESC_LENGTH), 0, "type {parameter_type} LENGTH");
            assert_eq!(
                read(SQL_DESC_PRECISION),
                column_size,
                "type {parameter_type} PRECISION"
            );
            assert_eq!(read(SQL_DESC_SCALE), scale, "type {parameter_type} SCALE");
        }

        // Ignored types report the unset default 0.
        for parameter_type in [SQL_INTEGER, SQL_SMALLINT, SQL_TINYINT, SQL_BIGINT, SQL_BIT] {
            bind(parameter_type, 10, 4);
            assert_eq!(read(SQL_DESC_LENGTH), 0, "type {parameter_type} LENGTH");
            assert_eq!(
                read(SQL_DESC_PRECISION),
                0,
                "type {parameter_type} PRECISION"
            );
            assert_eq!(read(SQL_DESC_SCALE), 0, "type {parameter_type} SCALE");
        }

        // SQLGetDescRec reads the same precision and scale through
        // desc_rec_numeric.
        bind(SQL_TYPE_TIMESTAMP, 23, 3);
        let record = ipd.record(1).expect("IPD record 1");
        assert_eq!(ipd.desc_rec_numeric(&record, SQL_DESC_PRECISION), Some(3));
        assert_eq!(ipd.desc_rec_numeric(&record, SQL_DESC_SCALE), Some(0));
        bind(SQL_NUMERIC, 12, 4);
        let record = ipd.record(1).expect("IPD record 1");
        assert_eq!(ipd.desc_rec_numeric(&record, SQL_DESC_PRECISION), Some(12));
        assert_eq!(ipd.desc_rec_numeric(&record, SQL_DESC_SCALE), Some(4));
    }

    #[test]
    fn apd_binding_does_not_map_column_size_or_decimal_digits() {
        let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(2));
        for (value_type, parameter_type, column_size, decimal_digits) in [
            (SQL_C_CHAR, SQL_VARCHAR, 20, 5),
            (SQL_C_NUMERIC, SQL_NUMERIC, 12, 4),
            (SQL_C_TYPE_TIMESTAMP, SQL_TYPE_TIMESTAMP, 23, 3),
        ] {
            apd.bind_parameter(
                1,
                ParameterBinding {
                    value_type,
                    parameter_type,
                    parameter_kind: SQL_PARAM_INPUT,
                    value: 0x1000,
                    buffer_length: 64,
                    indicator: 0,
                    column_size,
                    decimal_digits,
                    source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
                    source_scale: 0,
                },
            )
            .expect("bind parameter");
            let record = apd.record(1).expect("APD record 1");
            assert_eq!(
                record.descriptor_numeric(Some(DescriptorKind::Apd), SQL_DESC_LENGTH),
                Some(0),
                "APD type {parameter_type} LENGTH"
            );
            assert_eq!(
                record.descriptor_numeric(Some(DescriptorKind::Apd), SQL_DESC_PRECISION),
                Some(0),
                "APD type {parameter_type} PRECISION"
            );
            assert_eq!(
                record.descriptor_numeric(Some(DescriptorKind::Apd), SQL_DESC_SCALE),
                Some(0),
                "APD type {parameter_type} SCALE"
            );
        }
    }

    #[test]
    fn ipd_binding_consistency_check_uses_the_mapped_precision_and_scale() {
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(3));
        let bind = |parameter_type: SQLSMALLINT, column_size: SQLLEN, decimal_digits: SQLLEN| {
            ipd.bind_parameter(
                1,
                parameter_binding(parameter_type, column_size, decimal_digits),
            )
            .expect("bind parameter");
        };

        // Timestamp: DecimalDigits is the declared precision, so 3 passes and
        // 10 fails the seconds-precision bound.
        bind(SQL_TYPE_TIMESTAMP, 23, 3);
        assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
        bind(SQL_TYPE_TIMESTAMP, 23, 10);
        assert_eq!(
            ipd.check_data_ptr_record(1),
            Err(DescriptorSetError::InconsistentData)
        );
        // The ODBC 2.x aliases follow the same rule.
        bind(SQL_TIMESTAMP, 23, 3);
        assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
        bind(SQL_TIMESTAMP, 23, 10);
        assert_eq!(
            ipd.check_data_ptr_record(1),
            Err(DescriptorSetError::InconsistentData)
        );
        bind(SQL_TIME, 8, 3);
        assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
        bind(SQL_TIME, 8, 10);
        assert_eq!(
            ipd.check_data_ptr_record(1),
            Err(DescriptorSetError::InconsistentData)
        );

        // Numeric: ColumnSize is the declared precision and DecimalDigits the
        // declared scale.
        bind(SQL_NUMERIC, 10, 2);
        assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
        bind(SQL_NUMERIC, 10, 11);
        assert_eq!(
            ipd.check_data_ptr_record(1),
            Err(DescriptorSetError::InconsistentData)
        );
        bind(SQL_DECIMAL, 10, 2);
        assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
        bind(SQL_DECIMAL, 39, 2);
        assert_eq!(
            ipd.check_data_ptr_record(1),
            Err(DescriptorSetError::InconsistentData)
        );
        bind(SQL_FLOAT, 24, 4);
        assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
        bind(SQL_FLOAT, 54, 4);
        assert_eq!(
            ipd.check_data_ptr_record(1),
            Err(DescriptorSetError::InconsistentData)
        );
        bind(SQL_REAL, 24, 4);
        assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
        bind(SQL_REAL, 25, 4);
        assert_eq!(
            ipd.check_data_ptr_record(1),
            Err(DescriptorSetError::InconsistentData)
        );
        bind(SQL_DOUBLE, 53, 4);
        assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
        bind(SQL_DOUBLE, 54, 4);
        assert_eq!(
            ipd.check_data_ptr_record(1),
            Err(DescriptorSetError::InconsistentData)
        );

        // Ignored arguments do not fail the check: an integer's DecimalDigits
        // is not its scale, and a character type has no numeric rule.
        bind(SQL_INTEGER, 10, 4);
        assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
        bind(SQL_INTEGER, 10, 11);
        assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
        bind(SQL_VARCHAR, 20, 5);
        assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
        bind(SQL_INTERVAL_YEAR, 10, 10);
        assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
        bind(SQL_INTERVAL_SECOND, 10, 3);
        assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
        bind(SQL_INTERVAL_SECOND, 10, 10);
        assert_eq!(
            ipd.check_data_ptr_record(1),
            Err(DescriptorSetError::InconsistentData)
        );
        bind(SQL_BIT, 1, 4);
        assert_eq!(ipd.check_data_ptr_record(1), Ok(()));
    }

    #[test]
    fn set_desc_rec_accepts_verbose_datetime_and_interval_type_codes() {
        // `SQL_DESC_TYPE` may name a valid ODBC SQL type; the datetime and
        // interval verbose codes are not C targets, so the check accepts them
        // without widening `CType`.
        let descriptor = explicit_desc(3);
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
        let descriptor = explicit_desc(3);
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
    fn set_field_type_distinguishes_verbose_interval_from_concise_time() {
        // SQL_DESC_TYPE = SQL_INTERVAL (10) is the verbose interval family;
        // with subcode 1 it derives SQL_INTERVAL_YEAR (101).
        let descriptor = explicit_desc(3);
        descriptor
            .set_field(
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                DescriptorFieldValue::Integer(1),
            )
            .expect("subcode");
        descriptor
            .set_field(
                1,
                SQL_DESC_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTERVAL_TYPE_CODE)),
            )
            .expect("verbose interval type");
        let record = descriptor.record(1).expect("record 1");
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(SQL_INTERVAL_YEAR))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
            Some(1)
        );
        assert_eq!(
            descriptor.desc_rec_numeric(&record, SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
        );

        // The reverse order: SQL_DESC_TYPE first, then the subcode updates the
        // derived concise type.
        let reverse = explicit_desc(4);
        reverse
            .set_field(
                1,
                SQL_DESC_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTERVAL_TYPE_CODE)),
            )
            .expect("verbose interval type");
        reverse
            .set_field(
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                DescriptorFieldValue::Integer(1),
            )
            .expect("subcode");
        let record = reverse.record(1).expect("record 1");
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(SQL_INTERVAL_YEAR))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
            Some(1)
        );

        // SQL_DESC_CONCISE_TYPE = 10 is concise SQL_TIME/SQL_C_TIME: it reports
        // SQL_DATETIME (9) and subcode 2.
        let concise = explicit_desc(5);
        concise
            .set_field(
                1,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_TIME)),
            )
            .expect("concise time");
        let record = concise.record(1).expect("record 1");
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_DATETIME))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(SQL_TIME))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
            Some(SQLLEN::from(SQL_CODE_TIME))
        );
    }

    #[test]
    fn data_ptr_check_treats_concise_time_as_fixed_size() {
        // A concise SQL_TIME/SQL_C_TIME (10) is time (6 bytes), not the verbose
        // SQL_INTERVAL (10) that maps to an interval concise type.
        let explicit = explicit_desc(1);
        explicit
            .set_field(
                1,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_TIME)),
            )
            .expect("concise time");
        explicit
            .set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(16))
            .expect("length");
        assert_eq!(
            explicit.check_data_ptr_record(1),
            Err(DescriptorSetError::InconsistentData)
        );
        explicit
            .set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(6))
            .expect("length");
        assert_eq!(explicit.check_data_ptr_record(1), Ok(()));

        // A verbose SQL_INTERVAL (10) with subcode 1 is an interval, which has
        // no fixed size in the host table.
        let interval = explicit_desc(2);
        interval
            .set_field(
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                DescriptorFieldValue::Integer(1),
            )
            .expect("subcode");
        interval
            .set_field(
                1,
                SQL_DESC_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTERVAL_TYPE_CODE)),
            )
            .expect("verbose interval");
        interval
            .set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(4))
            .expect("length");
        assert_eq!(interval.check_data_ptr_record(1), Ok(()));
    }

    #[test]
    fn set_desc_rec_ignores_subtype_for_a_non_datetime_type() {
        let descriptor = explicit_desc(3);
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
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
        let descriptor = explicit_desc(3);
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

        let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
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
        let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(1));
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
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
        assert_eq!(
            ipd.set_desc_rec(0, 1, 0, 32, 0, 0, Some(1), Some(2), Some(3)),
            Err(DescriptorSetError::InvalidIndex)
        );

        let descriptor = explicit_desc(1);
        assert_eq!(
            descriptor.set_desc_rec(-1, 1, 0, 32, 0, 0, Some(1), Some(2), Some(3)),
            Err(DescriptorSetError::InvalidIndex)
        );

        let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
        assert_eq!(
            ird.set_desc_rec(1, 1, 0, 32, 0, 0, Some(1), Some(2), Some(3)),
            Err(DescriptorSetError::ImplementationRow)
        );
    }

    #[test]
    fn bookmark_record_shape_follows_the_use_bookmarks_mode() {
        let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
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
        let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
        let second = Column {
            name: "name".to_owned(),
            type_code: 12,
            column_size: 20,
            decimal_digits: 0,
            nullable: true,
            nullability: None,
            detail: None,
        };
        ird.materialize(&[integer(), second]).expect("materialize");
        assert_eq!(ird.record_count(), 2);

        let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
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
    fn clear_bindings_keeps_the_bookmark_record_and_its_binding() {
        let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
        let ordinary = ColumnBinding {
            target_type: SQL_C_CHAR,
            target_value: 0x1000,
            buffer_length: 64,
            indicator: 0x2000,
            octet_length: 0x2000,
        };
        let bookmark = ColumnBinding {
            target_type: SQL_C_BINARY,
            target_value: 0x3000,
            buffer_length: 8,
            indicator: 0x4000,
            octet_length: 0,
        };
        ard.bind_column(1, ordinary).expect("bind column 1");
        ard.bind_bookmark(bookmark);
        assert_eq!(ard.record_count(), 1);

        ard.clear_bindings();

        assert!(ard.records().is_empty());
        assert!(ard.bound_columns().is_empty());
        assert_eq!(ard.record_count(), 0);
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
        assert_eq!(ard.bookmark_pointer(SQL_DESC_DATA_PTR), Some(0x3000));
        assert_eq!(ard.bookmark_pointer(SQL_DESC_INDICATOR_PTR), Some(0x4000));
        assert_eq!(
            ard.bookmark_pointer(SQL_DESC_OCTET_LENGTH_PTR),
            Some(0x4000)
        );
        assert_eq!(ard.bookmark_binding(BookmarkMode::Variable), Some(bookmark));
    }

    #[test]
    fn bookmark_record_zero_type_distinguishes_verbose_interval_from_concise_time() {
        // SQL_DESC_TYPE = 10 is verbose SQL_INTERVAL; the bookmark record has
        // no subcode, so it reads back as verbose 10 and concise 10.
        let verbose = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
        assert_eq!(
            verbose.set_field(
                0,
                SQL_DESC_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTERVAL_TYPE_CODE)),
            ),
            Ok(())
        );
        assert_eq!(
            verbose.bookmark_numeric(BookmarkMode::Variable, SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
        );
        assert_eq!(
            verbose.bookmark_numeric(BookmarkMode::Variable, SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
        );

        // SQL_DESC_CONCISE_TYPE = 10 is concise SQL_TIME; it reports verbose
        // SQL_DATETIME (9) and concise 10.
        let concise = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(2));
        assert_eq!(
            concise.set_field(
                0,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_TIME)),
            ),
            Ok(())
        );
        assert_eq!(
            concise.bookmark_numeric(BookmarkMode::Variable, SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_DATETIME))
        );
        assert_eq!(
            concise.bookmark_numeric(BookmarkMode::Variable, SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(SQL_TIME))
        );
    }

    #[test]
    fn ard_bookmark_record_zero_data_ptr_written_while_off_is_stored_but_inactive() {
        let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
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
        let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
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
        let explicit = explicit_desc(1);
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
            Descriptor::implicit(DescriptorKind::Apd, StmtId::from(1)),
            Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1)),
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

    #[test]
    fn set_field_type_rejects_concise_datetime_and_interval_types() {
        // The SQLSetDescField reference: trying to set SQL_DESC_TYPE to one of
        // the concise datetime or interval types returns HY021. The verbose
        // SQL_DATETIME (9) and SQL_INTERVAL (10) stay accepted in the
        // SQL_DESC_TYPE argument position, and non-datetime concise types stay
        // accepted.
        let mut concise = vec![
            SQL_TIMESTAMP,
            SQL_TYPE_DATE,
            SQL_TYPE_TIME,
            SQL_TYPE_TIMESTAMP,
        ];
        concise.extend(101..=113);

        // The ordinary record path is shared by every writable descriptor kind.
        for descriptor in [
            explicit_desc(1),
            Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1)),
            Descriptor::implicit(DescriptorKind::Apd, StmtId::from(1)),
            Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1)),
        ] {
            for type_code in &concise {
                assert_eq!(
                    descriptor.set_field(
                        1,
                        SQL_DESC_TYPE,
                        DescriptorFieldValue::Integer(SQLLEN::from(*type_code)),
                    ),
                    Err(DescriptorSetError::InconsistentData),
                    "record SQL_DESC_TYPE {type_code}"
                );
            }
        }

        // The bookmark record 0 path exists on an ARD and an explicit
        // application descriptor.
        for descriptor in [
            explicit_desc(2),
            Descriptor::implicit(DescriptorKind::Ard, StmtId::from(2)),
        ] {
            for type_code in &concise {
                assert_eq!(
                    descriptor.set_field(
                        0,
                        SQL_DESC_TYPE,
                        DescriptorFieldValue::Integer(SQLLEN::from(*type_code)),
                    ),
                    Err(DescriptorSetError::InconsistentData),
                    "bookmark SQL_DESC_TYPE {type_code}"
                );
            }
        }

        // Verbose SQL_DATETIME (9) and SQL_INTERVAL (10) remain accepted in
        // the SQL_DESC_TYPE argument position; 10 is verbose SQL_INTERVAL
        // here, not concise SQL_TIME.
        for descriptor in [
            explicit_desc(3),
            Descriptor::implicit(DescriptorKind::Ard, StmtId::from(3)),
        ] {
            for rec in [0, 1] {
                for type_code in [SQL_DATETIME, SQL_INTERVAL_TYPE_CODE] {
                    assert_eq!(
                        descriptor.set_field(
                            rec,
                            SQL_DESC_TYPE,
                            DescriptorFieldValue::Integer(SQLLEN::from(type_code)),
                        ),
                        Ok(()),
                        "verbose SQL_DESC_TYPE {type_code} at record {rec}"
                    );
                }
            }
        }

        // Non-datetime concise types remain accepted on both paths.
        for type_code in [SQL_C_SLONG, SQL_INTEGER, SQL_C_CHAR, SQL_C_BINARY] {
            let descriptor = explicit_desc(4);
            for rec in [0, 1] {
                assert_eq!(
                    descriptor.set_field(
                        rec,
                        SQL_DESC_TYPE,
                        DescriptorFieldValue::Integer(SQLLEN::from(type_code)),
                    ),
                    Ok(()),
                    "non-datetime SQL_DESC_TYPE {type_code} at record {rec}"
                );
            }
        }

        // Error precedence: the IRD rule (HY016) and the record-index rule
        // (07009) outrank the value rule.
        let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(4));
        for rec in [0, 1] {
            assert_eq!(
                ird.set_field(
                    rec,
                    SQL_DESC_TYPE,
                    DescriptorFieldValue::Integer(SQLLEN::from(SQL_TYPE_DATE)),
                ),
                Err(DescriptorSetError::ImplementationRow)
            );
        }
        for descriptor in [
            Descriptor::implicit(DescriptorKind::Apd, StmtId::from(4)),
            Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(4)),
        ] {
            assert_eq!(
                descriptor.set_field(
                    0,
                    SQL_DESC_TYPE,
                    DescriptorFieldValue::Integer(SQLLEN::from(SQL_TYPE_DATE)),
                ),
                Err(DescriptorSetError::InvalidIndex)
            );
        }
        let explicit = explicit_desc(5);
        assert_eq!(
            explicit.set_field(
                -1,
                SQL_DESC_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_TYPE_DATE)),
            ),
            Err(DescriptorSetError::InvalidIndex)
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn set_field_type_change_clears_data_ptr() {
        // The reference's "Sequence of Setting Descriptor Fields" step 3: a
        // successful write of a type or type-attribute record field after
        // SQL_DESC_DATA_PTR clears the effective data pointer and unbinds the
        // record.
        let triggers: [(SQLUSMALLINT, SQLLEN); 8] = [
            (SQL_DESC_TYPE, SQLLEN::from(SQL_C_SLONG)),
            (SQL_DESC_CONCISE_TYPE, SQLLEN::from(SQL_C_SLONG)),
            (
                SQL_DESC_DATETIME_INTERVAL_CODE,
                SQLLEN::from(SQL_CODE_TIMESTAMP),
            ),
            (SQL_DESC_OCTET_LENGTH, 4),
            (SQL_DESC_PRECISION, 10),
            (SQL_DESC_SCALE, 2),
            (SQL_DESC_LENGTH, 12),
            (SQL_DESC_NUM_PREC_RADIX, 10),
        ];

        // Every trigger field clears an explicit descriptor's data pointer.
        for (field, value) in triggers {
            let explicit = explicit_desc(1);
            explicit
                .set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000))
                .expect("data pointer");
            assert_eq!(
                explicit.set_field(1, field, DescriptorFieldValue::Integer(value)),
                Ok(()),
                "trigger field {field}"
            );
            assert_eq!(
                explicit
                    .record(1)
                    .expect("record 1")
                    .pointer_attribute(None, SQL_DESC_DATA_PTR),
                Some(0),
                "trigger field {field} clears DATA_PTR"
            );
        }

        // An explicitly allocated descriptor's SQLBindCol binding is an
        // effective data pointer too: a trigger write clears it. With
        // indicator/octet-length pointers it becomes indicator-only; without
        // them it is fully unbound.
        let explicit_column = explicit_desc(5);
        explicit_column
            .bind_column(
                1,
                ColumnBinding {
                    target_type: SQL_C_SLONG,
                    target_value: 0x1000,
                    buffer_length: 4,
                    indicator: 0x2000,
                    octet_length: 0x3000,
                },
            )
            .expect("bind column");
        assert_eq!(
            explicit_column.set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10)),
            Ok(())
        );
        assert_eq!(
            explicit_column.bound_columns(),
            vec![(
                1,
                ColumnBinding {
                    target_type: SQL_C_SLONG,
                    target_value: 0,
                    buffer_length: 4,
                    indicator: 0x2000,
                    octet_length: 0x3000,
                }
            )]
        );
        let explicit_unbound = explicit_desc(6);
        explicit_unbound
            .bind_column(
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
        assert_eq!(
            explicit_unbound.set_field(1, SQL_DESC_SCALE, DescriptorFieldValue::Integer(2)),
            Ok(())
        );
        assert!(explicit_unbound.bound_columns().is_empty());

        // An explicitly allocated descriptor's SQLBindParameter binding is
        // cleared by a trigger write, and a later rebind makes it usable again.
        let explicit_parameter = explicit_desc(7);
        let parameter = ParameterBinding {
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
        };
        explicit_parameter
            .bind_parameter(1, parameter)
            .expect("bind parameter");
        assert_eq!(
            explicit_parameter.set_field(
                1,
                SQL_DESC_OCTET_LENGTH,
                DescriptorFieldValue::Integer(4)
            ),
            Ok(())
        );
        assert!(explicit_parameter.bound_parameters().is_empty());
        explicit_parameter
            .bind_parameter(1, parameter)
            .expect("rebind parameter");
        assert_eq!(explicit_parameter.bound_parameters(), vec![(1, parameter)]);

        // An ARD binding with indicator/octet-length pointers becomes the
        // host's indicator-only binding; the other fields are unchanged.
        let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
        ard.bind_column(
            1,
            ColumnBinding {
                target_type: SQL_C_SLONG,
                target_value: 0x1000,
                buffer_length: 4,
                indicator: 0x2000,
                octet_length: 0x3000,
            },
        )
        .expect("bind column");
        assert_eq!(
            ard.set_field(
                1,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_CHAR)),
            ),
            Ok(())
        );
        assert_eq!(
            ard.bound_columns(),
            vec![(
                1,
                ColumnBinding {
                    target_type: SQL_C_CHAR,
                    target_value: 0,
                    buffer_length: 4,
                    indicator: 0x2000,
                    octet_length: 0x3000,
                }
            )]
        );
        let record = ard.record(1).expect("record 1");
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
            Some(0x3000)
        );

        // An ARD binding with no indicator/octet-length pointers becomes fully
        // unbound.
        let unbound = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(2));
        unbound
            .bind_column(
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
        assert_eq!(
            unbound.set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(4)),
            Ok(())
        );
        assert!(unbound.bound_columns().is_empty());
        assert_eq!(
            unbound
                .record(1)
                .expect("record 1")
                .descriptor_pointer(Some(DescriptorKind::Ard), SQL_DESC_DATA_PTR),
            Some(0)
        );

        // An explicit record with a data pointer and no indicator/octet-length
        // pointers is fully unbound too.
        let explicit = explicit_desc(2);
        explicit
            .set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000))
            .expect("data pointer");
        assert_eq!(
            explicit.set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(4)),
            Ok(())
        );
        assert!(explicit.bound_columns().is_empty());
        assert_eq!(
            explicit
                .record(1)
                .expect("record 1")
                .pointer_attribute(None, SQL_DESC_DATA_PTR),
            Some(0)
        );

        // An explicit record with an indicator pointer keeps it as an
        // indicator-only binding.
        let indicator_only = explicit_desc(3);
        indicator_only
            .set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000))
            .expect("data pointer");
        indicator_only
            .set_field(
                1,
                SQL_DESC_INDICATOR_PTR,
                DescriptorFieldValue::Pointer(0x2000),
            )
            .expect("indicator pointer");
        assert_eq!(
            indicator_only.set_field(1, SQL_DESC_SCALE, DescriptorFieldValue::Integer(2)),
            Ok(())
        );
        assert_eq!(
            indicator_only.bound_columns(),
            vec![(
                1,
                ColumnBinding {
                    target_type: SQL_C_DEFAULT,
                    target_value: 0,
                    buffer_length: 0,
                    indicator: 0x2000,
                    octet_length: 0,
                }
            )]
        );

        // An APD binding's effective data pointer becomes null.
        let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(3));
        apd.bind_parameter(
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
        )
        .expect("bind parameter");
        assert_eq!(
            apd.set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10)),
            Ok(())
        );
        assert_eq!(
            apd.record(1)
                .expect("record 1")
                .descriptor_pointer(Some(DescriptorKind::Apd), SQL_DESC_DATA_PTR),
            Some(0)
        );
        assert_eq!(
            apd.record(1)
                .expect("record 1")
                .pointer_attribute(Some(DescriptorKind::Apd), SQL_DESC_DATA_PTR),
            Some(0)
        );
        // The cleared parameter is not usable until rebound.
        assert!(apd.bound_parameters().is_empty());

        // A direct null SQL_DESC_DATA_PTR write is equivalent: it unbinds the
        // parameter too.
        let direct_null = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(5));
        direct_null
            .bind_parameter(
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
            )
            .expect("bind parameter");
        assert_eq!(
            direct_null.set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0)),
            Ok(())
        );
        assert!(direct_null.bound_parameters().is_empty());

        // A NULL parameter bound with a null value pointer and a non-null
        // indicator is still sent: only a null effective data pointer unbinds.
        let null_parameter = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(6));
        let null_binding = ParameterBinding {
            value_type: SQL_C_SLONG,
            parameter_type: SQL_INTEGER,
            parameter_kind: SQL_PARAM_INPUT,
            value: 0,
            buffer_length: 4,
            indicator: 0x2000,
            column_size: 10,
            decimal_digits: 0,
            source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
            source_scale: 0,
        };
        null_parameter
            .bind_parameter(1, null_binding)
            .expect("bind null parameter");
        assert_eq!(null_parameter.bound_parameters(), vec![(1, null_binding)]);

        // An IPD never stores SQL_DESC_DATA_PTR, so the rule is a no-op there.
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(4));
        assert_eq!(
            ipd.set_field(
                1,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTEGER)),
            ),
            Ok(())
        );
        assert_eq!(
            ipd.set_field(1, SQL_DESC_OCTET_LENGTH, DescriptorFieldValue::Integer(4)),
            Ok(())
        );
        assert_eq!(
            ipd.set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000)),
            Ok(())
        );
        assert_eq!(
            ipd.set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10)),
            Ok(())
        );
        assert_eq!(ipd.record(1).expect("record 1").overrides.data_ptr, None);
        assert_eq!(
            ipd.record(1)
                .expect("record 1")
                .pointer_attribute(Some(DescriptorKind::Ipd), SQL_DESC_DATA_PTR),
            None
        );

        // Non-trigger record fields and header fields do not clear the data
        // pointer.
        let non_trigger = explicit_desc(4);
        non_trigger
            .set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x4000))
            .expect("data pointer");
        for (field, value) in [
            (
                SQL_DESC_INDICATOR_PTR,
                DescriptorFieldValue::Pointer(0x2000),
            ),
            (
                SQL_DESC_OCTET_LENGTH_PTR,
                DescriptorFieldValue::Pointer(0x3000),
            ),
            (SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x4000)),
        ] {
            assert_eq!(non_trigger.set_field(1, field, value), Ok(()));
            assert_eq!(
                non_trigger
                    .record(1)
                    .expect("record 1")
                    .pointer_attribute(None, SQL_DESC_DATA_PTR),
                Some(0x4000),
                "non-trigger field {field}"
            );
        }
        for (field, value) in [
            (SQL_DESC_COUNT, DescriptorFieldValue::Integer(1)),
            (SQL_DESC_ARRAY_SIZE, DescriptorFieldValue::Integer(2)),
            (SQL_DESC_BIND_TYPE, DescriptorFieldValue::Integer(0)),
            (
                SQL_DESC_ARRAY_STATUS_PTR,
                DescriptorFieldValue::Pointer(0x5000),
            ),
            (
                SQL_DESC_BIND_OFFSET_PTR,
                DescriptorFieldValue::Pointer(0x6000),
            ),
        ] {
            assert_eq!(non_trigger.set_field(1, field, value), Ok(()));
            assert_eq!(
                non_trigger
                    .record(1)
                    .expect("record 1")
                    .pointer_attribute(None, SQL_DESC_DATA_PTR),
                Some(0x4000),
                "header field {field}"
            );
        }

        // The IPD-only non-trigger fields do not clear anything either.
        let ipd_non_trigger = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(5));
        assert_eq!(
            ipd_non_trigger.set_field(
                1,
                SQL_DESC_PARAMETER_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_PARAM_INPUT)),
            ),
            Ok(())
        );
        assert_eq!(
            ipd_non_trigger.set_field(1, SQL_DESC_UNNAMED, DescriptorFieldValue::Integer(1)),
            Ok(())
        );
        assert_eq!(
            ipd_non_trigger.set_field(
                1,
                SQL_DESC_NAME,
                DescriptorFieldValue::Text("param".to_owned()),
            ),
            Ok(())
        );
        assert_eq!(
            ipd_non_trigger
                .record(1)
                .expect("record 1")
                .overrides
                .data_ptr,
            None
        );

        // A trigger write when SQL_DESC_DATA_PTR is already null is a no-op
        // for SQL_DESC_DATA_PTR.
        let already_null = explicit_desc(5);
        assert_eq!(
            already_null.set_field(
                1,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
            ),
            Ok(())
        );
        assert_eq!(
            already_null.record(1).expect("record 1").overrides.data_ptr,
            None
        );
        assert_eq!(
            already_null
                .record(1)
                .expect("record 1")
                .pointer_attribute(None, SQL_DESC_DATA_PTR),
            Some(0)
        );

        // Other fields are not affected by the clear.
        let other = explicit_desc(6);
        other
            .set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000))
            .expect("data pointer");
        other
            .set_field(
                1,
                SQL_DESC_INDICATOR_PTR,
                DescriptorFieldValue::Pointer(0x2000),
            )
            .expect("indicator pointer");
        other
            .set_field(
                1,
                SQL_DESC_OCTET_LENGTH_PTR,
                DescriptorFieldValue::Pointer(0x3000),
            )
            .expect("octet-length pointer");
        other
            .set_field(1, SQL_DESC_PRECISION, DescriptorFieldValue::Integer(10))
            .expect("precision");
        assert_eq!(
            other.set_field(1, SQL_DESC_SCALE, DescriptorFieldValue::Integer(2)),
            Ok(())
        );
        let record = other.record(1).expect("record 1");
        assert_eq!(record.descriptor_pointer(None, SQL_DESC_DATA_PTR), Some(0));
        assert_eq!(
            record.descriptor_pointer(None, SQL_DESC_INDICATOR_PTR),
            Some(0x2000)
        );
        assert_eq!(
            record.descriptor_pointer(None, SQL_DESC_OCTET_LENGTH_PTR),
            Some(0x3000)
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_PRECISION),
            Some(10)
        );
        assert_eq!(record.descriptor_numeric(None, SQL_DESC_SCALE), Some(2));

        // A failed trigger write leaves the record undefined; no clear is
        // asserted after the failure.
        let failed = explicit_desc(7);
        failed
            .set_field(1, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000))
            .expect("data pointer");
        assert_eq!(
            failed.set_field(
                1,
                SQL_DESC_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_TYPE_DATE)),
            ),
            Err(DescriptorSetError::InconsistentData)
        );

        // Error precedence: the IRD rule and the record-index rule outrank the
        // trigger rule.
        let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(6));
        assert_eq!(
            ird.set_field(
                1,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
            ),
            Err(DescriptorSetError::ImplementationRow)
        );
        for descriptor in [
            Descriptor::implicit(DescriptorKind::Apd, StmtId::from(7)),
            Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(7)),
        ] {
            assert_eq!(
                descriptor.set_field(
                    0,
                    SQL_DESC_CONCISE_TYPE,
                    DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
                ),
                Err(DescriptorSetError::InvalidIndex)
            );
        }
        assert_eq!(
            failed.set_field(
                -1,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
            ),
            Err(DescriptorSetError::InvalidIndex)
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn set_field_type_change_clears_bookmark_data_ptr() {
        // Record 0 of an ARD or an explicitly allocated descriptor is the
        // bookmark record. Its writable numeric fields are all triggers: a
        // successful write clears SQL_DESC_DATA_PTR and unbinds the record,
        // leaving the indicator and octet-length pointers and SQL_DESC_COUNT
        // unchanged.
        let triggers: [(SQLUSMALLINT, SQLLEN); 5] = [
            (SQL_DESC_TYPE, SQLLEN::from(SQL_C_SLONG)),
            (SQL_DESC_CONCISE_TYPE, SQLLEN::from(SQL_C_SLONG)),
            (SQL_DESC_OCTET_LENGTH, 4),
            (SQL_DESC_PRECISION, 10),
            (SQL_DESC_SCALE, 2),
        ];

        for (field, value) in triggers {
            for descriptor in [
                Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1)),
                explicit_desc(1),
            ] {
                assert_eq!(
                    descriptor.set_field(
                        0,
                        SQL_DESC_DATA_PTR,
                        DescriptorFieldValue::Pointer(0x1000),
                    ),
                    Ok(())
                );
                assert_eq!(
                    descriptor.set_field(
                        0,
                        SQL_DESC_INDICATOR_PTR,
                        DescriptorFieldValue::Pointer(0x2000),
                    ),
                    Ok(())
                );
                assert_eq!(
                    descriptor.set_field(
                        0,
                        SQL_DESC_OCTET_LENGTH_PTR,
                        DescriptorFieldValue::Pointer(0x3000),
                    ),
                    Ok(())
                );
                assert_eq!(
                    descriptor.set_field(0, field, DescriptorFieldValue::Integer(value)),
                    Ok(()),
                    "bookmark trigger field {field}"
                );
                assert_eq!(
                    descriptor.bookmark_pointer(SQL_DESC_DATA_PTR),
                    Some(0),
                    "bookmark trigger field {field} clears DATA_PTR"
                );
                assert_eq!(
                    descriptor.bookmark_pointer(SQL_DESC_INDICATOR_PTR),
                    Some(0x2000)
                );
                assert_eq!(
                    descriptor.bookmark_pointer(SQL_DESC_OCTET_LENGTH_PTR),
                    Some(0x3000)
                );
                assert_eq!(descriptor.bookmark_binding(BookmarkMode::Variable), None);
                assert_eq!(descriptor.record_count(), 0);
            }
        }

        // Non-trigger pointer fields and header fields do not clear the
        // bookmark data pointer.
        let non_trigger = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(2));
        assert_eq!(
            non_trigger.set_field(0, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x4000)),
            Ok(())
        );
        for (field, value) in [
            (
                SQL_DESC_INDICATOR_PTR,
                DescriptorFieldValue::Pointer(0x2000),
            ),
            (
                SQL_DESC_OCTET_LENGTH_PTR,
                DescriptorFieldValue::Pointer(0x3000),
            ),
            (SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x4000)),
        ] {
            assert_eq!(non_trigger.set_field(0, field, value), Ok(()));
            assert_eq!(
                non_trigger.bookmark_pointer(SQL_DESC_DATA_PTR),
                Some(0x4000),
                "bookmark non-trigger field {field}"
            );
        }
        for (field, value) in [
            (SQL_DESC_COUNT, DescriptorFieldValue::Integer(2)),
            (SQL_DESC_ARRAY_SIZE, DescriptorFieldValue::Integer(2)),
            (SQL_DESC_BIND_TYPE, DescriptorFieldValue::Integer(0)),
            (
                SQL_DESC_ARRAY_STATUS_PTR,
                DescriptorFieldValue::Pointer(0x5000),
            ),
            (
                SQL_DESC_BIND_OFFSET_PTR,
                DescriptorFieldValue::Pointer(0x6000),
            ),
        ] {
            assert_eq!(non_trigger.set_field(0, field, value), Ok(()));
            assert_eq!(
                non_trigger.bookmark_pointer(SQL_DESC_DATA_PTR),
                Some(0x4000),
                "bookmark header field {field}"
            );
        }

        // A trigger write when the bookmark data pointer is already null is a
        // no-op for SQL_DESC_DATA_PTR.
        let already_null = explicit_desc(2);
        assert_eq!(
            already_null.set_field(
                0,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
            ),
            Ok(())
        );
        assert_eq!(already_null.bookmark_pointer(SQL_DESC_DATA_PTR), Some(0));
        assert_eq!(already_null.bookmark_binding(BookmarkMode::Variable), None);

        // A failed trigger write leaves the record undefined; no clear is
        // asserted after the failure.
        let failed = explicit_desc(3);
        assert_eq!(
            failed.set_field(0, SQL_DESC_DATA_PTR, DescriptorFieldValue::Pointer(0x1000)),
            Ok(())
        );
        assert_eq!(
            failed.set_field(
                0,
                SQL_DESC_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_TYPE_DATE)),
            ),
            Err(DescriptorSetError::InconsistentData)
        );

        // Error precedence: APD/IPD record 0 and a negative record are 07009;
        // the IRD is HY016.
        for descriptor in [
            Descriptor::implicit(DescriptorKind::Apd, StmtId::from(3)),
            Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(3)),
        ] {
            assert_eq!(
                descriptor.set_field(
                    0,
                    SQL_DESC_CONCISE_TYPE,
                    DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
                ),
                Err(DescriptorSetError::InvalidIndex)
            );
        }
        let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(4));
        assert_eq!(
            ird.set_field(
                0,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
            ),
            Err(DescriptorSetError::ImplementationRow)
        );
        assert_eq!(
            failed.set_field(
                -1,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_SLONG)),
            ),
            Err(DescriptorSetError::InvalidIndex)
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn datetime_interval_code_write_rederives_concise_type_for_datetime_and_interval_records() {
        // An explicit concise datetime record: a subcode write re-derives the
        // concise type from the subcode and keeps SQL_DESC_TYPE in the
        // SQL_DATETIME family.
        let explicit = explicit_desc(1);
        explicit
            .set_field(
                1,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_TYPE_DATE)),
            )
            .expect("concise date");
        explicit
            .set_field(
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIME)),
            )
            .expect("subcode");
        let record = explicit.record(1).expect("record 1");
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(SQL_TYPE_TIME))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_DATETIME))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
            Some(SQLLEN::from(SQL_CODE_TIME))
        );
        assert_eq!(
            explicit.desc_rec_numeric(&record, SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_DATETIME))
        );

        // An explicit concise interval record: the subcode write re-derives
        // the interval concise type and SQL_DESC_TYPE reads SQL_INTERVAL.
        let interval = explicit_desc(2);
        interval
            .set_field(
                1,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTERVAL_YEAR)),
            )
            .expect("concise interval year");
        interval
            .set_field(
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                DescriptorFieldValue::Integer(2), // SQL_CODE_MONTH
            )
            .expect("subcode");
        let record = interval.record(1).expect("record 1");
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(SQL_INTERVAL_MONTH))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
            Some(2)
        );

        // An ODBC 2.x concise datetime record (SQL_DATE 9) is in the datetime
        // family and re-derives to the ODBC 3.x concise type.
        let legacy = explicit_desc(3);
        legacy
            .set_field(
                1,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_DATE)),
            )
            .expect("concise 2.x date");
        legacy
            .set_field(
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIME)),
            )
            .expect("subcode");
        let record = legacy.record(1).expect("record 1");
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(SQL_TYPE_TIME))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_DATETIME))
        );

        // A binding-derived datetime effective type re-derives on a subcode
        // write: the ARD binding's C target type.
        let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
        ard.bind_column(
            1,
            ColumnBinding {
                target_type: SQL_C_TYPE_DATE,
                target_value: 0x1000,
                buffer_length: 0,
                indicator: 0x2000,
                octet_length: 0x2000,
            },
        )
        .expect("bind column");
        ard.set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIME)),
        )
        .expect("subcode");
        let record = ard.record(1).expect("record 1");
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(SQL_TYPE_TIME))
        );
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_DATETIME))
        );
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_DATETIME_INTERVAL_CODE),
            Some(SQLLEN::from(SQL_CODE_TIME))
        );

        // The IPD binding's SQL parameter type.
        let ipd = Descriptor::implicit(DescriptorKind::Ipd, StmtId::from(1));
        ipd.bind_parameter(
            1,
            ParameterBinding {
                value_type: SQL_C_TYPE_DATE,
                parameter_type: SQL_TYPE_DATE,
                parameter_kind: SQL_PARAM_INPUT,
                value: 0x1000,
                buffer_length: 0,
                indicator: 0x2000,
                column_size: 10,
                decimal_digits: 0,
                source_precision: 0,
                source_scale: 0,
            },
        )
        .expect("bind parameter");
        ipd.set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIME)),
        )
        .expect("subcode");
        let record = ipd.record(1).expect("record 1");
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Ipd), SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(SQL_TYPE_TIME))
        );
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Ipd), SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_DATETIME))
        );
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Ipd), SQL_DESC_DATETIME_INTERVAL_CODE),
            Some(SQLLEN::from(SQL_CODE_TIME))
        );

        // An APD binding-derived datetime record: the binding's C value type
        // selects the datetime family and the subcode write re-derives the
        // concise type.
        let apd = Descriptor::implicit(DescriptorKind::Apd, StmtId::from(1));
        apd.bind_parameter(
            1,
            ParameterBinding {
                value_type: SQL_C_TYPE_DATE,
                parameter_type: SQL_TYPE_DATE,
                parameter_kind: SQL_PARAM_INPUT,
                value: 0x1000,
                buffer_length: 0,
                indicator: 0x2000,
                column_size: 10,
                decimal_digits: 0,
                source_precision: 0,
                source_scale: 0,
            },
        )
        .expect("bind parameter");
        apd.set_field(
            1,
            SQL_DESC_DATETIME_INTERVAL_CODE,
            DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIME)),
        )
        .expect("subcode");
        let record = apd.record(1).expect("record 1");
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Apd), SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(SQL_TYPE_TIME))
        );
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Apd), SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_DATETIME))
        );
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Apd), SQL_DESC_DATETIME_INTERVAL_CODE),
            Some(SQLLEN::from(SQL_CODE_TIME))
        );

        // A binding-derived interval record: the ARD binding's interval C
        // target type selects the interval family and the subcode write
        // re-derives the concise interval type.
        let interval_ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(2));
        interval_ard
            .bind_column(
                1,
                ColumnBinding {
                    target_type: SQL_INTERVAL_YEAR,
                    target_value: 0x1000,
                    buffer_length: 0,
                    indicator: 0x2000,
                    octet_length: 0x2000,
                },
            )
            .expect("bind column");
        interval_ard
            .set_field(
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                DescriptorFieldValue::Integer(2), // SQL_CODE_MONTH
            )
            .expect("subcode");
        let record = interval_ard.record(1).expect("record 1");
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(SQL_INTERVAL_MONTH))
        );
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
        );
        assert_eq!(
            record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_DATETIME_INTERVAL_CODE),
            Some(2)
        );

        // A non-datetime record keeps its concise type and stores the code
        // override.
        let character = explicit_desc(4);
        character
            .set_field(
                1,
                SQL_DESC_CONCISE_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_C_CHAR)),
            )
            .expect("concise char");
        character
            .set_field(
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIME)),
            )
            .expect("subcode");
        let record = character.record(1).expect("record 1");
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(SQL_C_CHAR))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_C_CHAR))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
            Some(SQLLEN::from(SQL_CODE_TIME))
        );

        // An unset effective type keeps the override-only behavior: the code
        // is stored and no concise type is derived.
        let unset = explicit_desc(5);
        unset
            .set_field(
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIME)),
            )
            .expect("subcode");
        let record = unset.record(1).expect("record 1");
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
            Some(0)
        );
        assert_eq!(record.descriptor_numeric(None, SQL_DESC_TYPE), Some(0));
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
            Some(SQLLEN::from(SQL_CODE_TIME))
        );

        // The existing verbose SQL_DESC_TYPE path is unchanged: a verbose
        // datetime type derives its concise type from the subcode, and a later
        // subcode write updates it.
        let verbose = explicit_desc(6);
        verbose
            .set_field(
                1,
                SQL_DESC_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_DATETIME)),
            )
            .expect("verbose datetime");
        verbose
            .set_field(
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_CODE_TIMESTAMP)),
            )
            .expect("subcode");
        let record = verbose.record(1).expect("record 1");
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(SQL_TYPE_TIMESTAMP))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_DATETIME))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
            Some(SQLLEN::from(SQL_CODE_TIMESTAMP))
        );

        // The verbose interval path is unchanged too.
        let verbose_interval = explicit_desc(7);
        verbose_interval
            .set_field(
                1,
                SQL_DESC_TYPE,
                DescriptorFieldValue::Integer(SQLLEN::from(SQL_INTERVAL_TYPE_CODE)),
            )
            .expect("verbose interval");
        verbose_interval
            .set_field(
                1,
                SQL_DESC_DATETIME_INTERVAL_CODE,
                DescriptorFieldValue::Integer(1),
            )
            .expect("subcode");
        let record = verbose_interval.record(1).expect("record 1");
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_CONCISE_TYPE),
            Some(SQLLEN::from(SQL_INTERVAL_YEAR))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_TYPE),
            Some(SQLLEN::from(SQL_INTERVAL_TYPE_CODE))
        );
        assert_eq!(
            record.descriptor_numeric(None, SQL_DESC_DATETIME_INTERVAL_CODE),
            Some(1)
        );
    }
}
