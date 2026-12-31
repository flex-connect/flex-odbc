//! Descriptor handle object: records, headers, bindings, and diagnostics.

use std::sync::{Arc, Mutex};

use crate::odbc::attribute_failure::AttributeError;
use crate::odbc::attributes::AttributeSet;
use crate::odbc::binding::{
    ColumnBinding, ColumnFamily, NUMERIC_SOURCE_PRECISION_DEFAULT, ParameterBinding,
    RowsProcessedWidth,
};
use crate::odbc::convert::interval::IntervalPrecision;
use crate::odbc::convert::parameter::ParameterArray;
use crate::odbc::cursor_mode::BookmarkMode;
use crate::odbc::descriptor::field::*;
use crate::odbc::descriptor::record::*;
use crate::odbc::descriptor::{DescriptorKind, DescriptorRole, DescriptorSetError, HeaderSnapshot};
use crate::odbc::diag::DiagSink;
use crate::odbc::domain::Column;
use crate::odbc::handles::{Connection, DescriptorParent, StmtId, lock};
use crate::odbc::sql_types::*;
use crate::odbc::*;
use crate::odbc_types::{MAX_IDENTIFIER_LEN, MAX_ROW_ARRAY_SIZE};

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
    /// Whether a caught panic or recovered lock poison made this handle
    /// unusable (G5-5).
    poisoned: super::PoisonFlag,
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
            poisoned: super::PoisonFlag::default(),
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
            poisoned: super::PoisonFlag::default(),
        }
    }

    /// Mark this descriptor alone unusable after a caught panic or recovered
    /// lock poison.
    ///
    /// An implicit descriptor is poisoned together with its parent statement
    /// through `HandleObject::poison`, which also clears the statement's
    /// need-data and streamed-output state; this method never reaches the
    /// parent, so `Statement::poison` can call it without recursing.
    pub(crate) fn poison_own(&self) {
        self.poisoned.poison();
    }

    /// Whether this descriptor was poisoned directly or through its parent
    /// connection (explicit) or statement (implicit).
    pub(crate) fn is_poisoned(&self) -> bool {
        if self.poisoned.is_poisoned() {
            return true;
        }
        match &self.parent {
            DescriptorParent::Connection(dbc) => dbc.is_poisoned(),
            // An implicit descriptor is poisoned together with its parent
            // statement (and the statement with its connection), so the
            // descriptor's own flag is the whole answer here.
            DescriptorParent::Statement(_) => false,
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

/// Validate and store `SQL_ATTR_ROW_BIND_TYPE` in the statement's ARD header
/// `SQL_DESC_BIND_TYPE`.
///
/// `SQL_BIND_BY_COLUMN` (0) selects column-wise binding and any positive value
/// is a row-wise element size; a negative value is `HY024` and leaves the
/// stored header unchanged.
pub(crate) fn set_row_bind_type(
    ard: &Descriptor,
    value: isize,
) -> Result<AttributeSet, AttributeError> {
    if value < 0 {
        return Err(AttributeError::InvalidValue(
            "SQL_ATTR_ROW_BIND_TYPE must be SQL_BIND_BY_COLUMN or a row size".to_owned(),
        ));
    }
    ard.set_bind_type(value as SQLLEN);
    Ok(AttributeSet::Applied)
}

/// Store `SQL_ATTR_ROW_BIND_OFFSET_PTR` in the statement's ARD header
/// `SQL_DESC_BIND_OFFSET_PTR`; a null pointer clears it.
pub(crate) fn set_row_bind_offset_ptr(ard: &Descriptor, pointer: usize) {
    ard.set_bind_offset_ptr(pointer);
}

/// Validate and store `SQL_ATTR_ROW_ARRAY_SIZE` in the statement's ARD header
/// `SQL_DESC_ARRAY_SIZE`.
///
/// A native value in `1..=MAX_ROW_ARRAY_SIZE` is honored; 0 (including a null
/// `ValuePtr`), a negative value, and a value above the host cap are `HY024`
/// and leave the stored header unchanged.
pub(crate) fn set_row_array_size(
    ard: &Descriptor,
    value: isize,
) -> Result<AttributeSet, AttributeError> {
    if value < 1 {
        return Err(AttributeError::InvalidValue(
            "SQL_ATTR_ROW_ARRAY_SIZE must be at least 1".to_owned(),
        ));
    }
    if value > MAX_ROW_ARRAY_SIZE as isize {
        return Err(AttributeError::InvalidValue(format!(
            "SQL_ATTR_ROW_ARRAY_SIZE must not exceed {MAX_ROW_ARRAY_SIZE}"
        )));
    }
    ard.set_array_size(value as SQLLEN);
    Ok(AttributeSet::Applied)
}

/// Store `SQL_ATTR_ROW_STATUS_PTR` in the statement's IRD header
/// `SQL_DESC_ARRAY_STATUS_PTR`; any address, including null, is accepted.
pub(crate) fn set_row_status_ptr(ird: &Descriptor, pointer: usize) {
    ird.set_array_status_ptr(pointer);
}

/// Store `SQL_ATTR_ROW_OPERATION_PTR` in the statement's effective ARD header
/// `SQL_DESC_ARRAY_STATUS_PTR` (ADR 0040); any address, including null, is
/// accepted.
pub(crate) fn set_row_operation_ptr(ard: &Descriptor, pointer: usize) {
    ard.set_array_status_ptr(pointer);
}

/// Store `SQL_ATTR_ROWS_FETCHED_PTR` in the statement's IRD header
/// `SQL_DESC_ROWS_PROCESSED_PTR`; any address, including null, is accepted.
pub(crate) fn set_rows_fetched_ptr(ird: &Descriptor, pointer: usize) {
    ird.set_rows_processed_ptr(pointer);
}

/// Validate and store `SQL_ATTR_PARAM_BIND_TYPE` in the statement's APD header
/// `SQL_DESC_BIND_TYPE` (ADR 0029).
///
/// `SQL_PARAM_BIND_BY_COLUMN` (0) selects column-wise binding and any positive
/// value is a row-wise element size; a negative value is `HY024` and leaves the
/// stored header unchanged.
pub(crate) fn set_param_bind_type(
    apd: &Descriptor,
    value: isize,
) -> Result<AttributeSet, AttributeError> {
    if value < 0 {
        return Err(AttributeError::InvalidValue(
            "SQL_ATTR_PARAM_BIND_TYPE must be SQL_PARAM_BIND_BY_COLUMN or a row size".to_owned(),
        ));
    }
    apd.set_bind_type(value as SQLLEN);
    Ok(AttributeSet::Applied)
}

/// Store `SQL_ATTR_PARAM_BIND_OFFSET_PTR` in the statement's APD header
/// `SQL_DESC_BIND_OFFSET_PTR`; a null pointer clears it.
pub(crate) fn set_param_bind_offset_ptr(apd: &Descriptor, pointer: usize) {
    apd.set_bind_offset_ptr(pointer);
}

/// Store `SQL_ATTR_PARAM_OPERATION_PTR` in the statement's APD header
/// `SQL_DESC_ARRAY_STATUS_PTR`; a null pointer means every set proceeds.
pub(crate) fn set_param_operation_ptr(apd: &Descriptor, pointer: usize) {
    apd.set_array_status_ptr(pointer);
}

/// Store `SQL_ATTR_PARAM_STATUS_PTR` in the statement's IPD header
/// `SQL_DESC_ARRAY_STATUS_PTR`; a null pointer means no status values.
pub(crate) fn set_param_status_ptr(ipd: &Descriptor, pointer: usize) {
    ipd.set_array_status_ptr(pointer);
}

/// Store `SQL_ATTR_PARAMS_PROCESSED_PTR` in the statement's IPD header
/// `SQL_DESC_ROWS_PROCESSED_PTR` at `SQLULEN *` width (ADR 0029).
pub(crate) fn set_param_processed_ptr(ipd: &Descriptor, pointer: usize) {
    ipd.set_rows_processed_ptr(pointer);
}

/// Validate and store `SQL_ATTR_PARAMSET_SIZE` in the statement's APD header
/// `SQL_DESC_ARRAY_SIZE` (ADR 0029).
///
/// A value in `1..=MAX_ROW_ARRAY_SIZE` is honored; 0, a negative value, and a
/// value above the host cap are `HY024` and leave the stored size unchanged. A
/// value above one against a sidecar without `supports_parameter_arrays` is
/// `HYC00` and also leaves the stored size unchanged.
pub(crate) fn set_param_set_size(
    apd: &Descriptor,
    value: isize,
    supported: bool,
) -> Result<AttributeSet, AttributeError> {
    if value < 1 {
        return Err(AttributeError::InvalidValue(
            "SQL_ATTR_PARAMSET_SIZE must be at least 1".to_owned(),
        ));
    }
    if value > MAX_ROW_ARRAY_SIZE as isize {
        return Err(AttributeError::InvalidValue(format!(
            "SQL_ATTR_PARAMSET_SIZE must not exceed {MAX_ROW_ARRAY_SIZE}"
        )));
    }
    if value > 1 && !supported {
        return Err(AttributeError::Unsupported(
            "parameter arrays are not supported by this sidecar",
        ));
    }
    apd.set_array_size(value as SQLLEN);
    Ok(AttributeSet::Applied)
}

/// The ARD interval precision overrides for one column: the
/// `SQL_DESC_DATETIME_INTERVAL_PRECISION` leading precision and the
/// `SQL_DESC_PRECISION` seconds precision, or the conversion defaults when
/// unset.
pub(crate) fn ard_interval_precision(ard: &Descriptor, column_number: usize) -> IntervalPrecision {
    u16::try_from(column_number)
        .ok()
        .and_then(|column| ard.record(column))
        .map(|record| interval_precision_of(&record))
        .unwrap_or_default()
}

/// The ARD interval precision overrides for all records, indexed by 1-based
/// column number minus one.
pub(crate) fn ard_interval_precisions(ard: &Descriptor) -> Vec<IntervalPrecision> {
    (1..=ard.record_count())
        .map(|column| {
            u16::try_from(column)
                .ok()
                .and_then(|column| ard.record(column))
                .map(|record| interval_precision_of(&record))
                .unwrap_or_default()
        })
        .collect()
}

fn interval_precision_of(record: &DescriptorRecord) -> IntervalPrecision {
    IntervalPrecision {
        leading: record
            .interval_leading_precision()
            .and_then(|value| usize::try_from(value).ok())
            .filter(|&precision| precision > 0),
        seconds: record
            .interval_seconds_precision()
            .and_then(|value| usize::try_from(value).ok()),
    }
}

impl ParameterArray {
    /// The array state when the APD `SQL_DESC_ARRAY_SIZE` is above one; a size
    /// of 0 or 1 is the single-row path.
    pub fn from_descriptors(apd: &Descriptor, ipd: &Descriptor) -> Option<Self> {
        let size = apd.array_size();
        if size <= 1 {
            return None;
        }
        let set_count = usize::try_from(size).ok()?;
        Some(Self {
            set_count,
            bind_type: apd.bind_type(),
            bind_offset_ptr: apd.bind_offset_ptr(),
            operation_ptr: apd.array_status_ptr(),
            status_ptr: ipd.array_status_ptr(),
            processed_ptr: ipd.rows_processed_ptr(),
            processed_width: ipd.rows_processed_width(),
        })
    }
}
