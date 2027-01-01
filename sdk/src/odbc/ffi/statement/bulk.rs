use super::fetch::{CursorGuard, read_row_status, set_pos_lock, write_row_status};
use super::*;

use std::sync::Arc;

use crate::odbc::convert::types::{SQL_C_BINARY, SQL_C_CHAR, SQL_C_WCHAR};
use crate::odbc::domain::Column;
use crate::odbc::handles::Descriptor;

use crate::ipc::grpc::MAX_MESSAGE_SIZE;
use crate::odbc::diag::{DiagRecord, DiagSink, INVALID_LENGTH_MESSAGE, MAX_RECORDS};

/// Which bulk operation a request carries.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BulkKind {
    Add,
    UpdateByBookmark,
    DeleteByBookmark,
    FetchByBookmark,
    RefreshRows,
    UpdateRows,
    DeleteRows,
}

impl BulkKind {
    fn from_sql_bulk_operation(operation: SQLUSMALLINT) -> Option<Self> {
        match operation {
            SQL_ADD => Some(Self::Add),
            SQL_UPDATE_BY_BOOKMARK => Some(Self::UpdateByBookmark),
            SQL_DELETE_BY_BOOKMARK => Some(Self::DeleteByBookmark),
            SQL_FETCH_BY_BOOKMARK => Some(Self::FetchByBookmark),
            _ => None,
        }
    }

    fn from_set_pos_operation(operation: SetPosOperation) -> Option<Self> {
        match operation {
            SetPosOperation::Refresh => Some(Self::RefreshRows),
            SetPosOperation::Update => Some(Self::UpdateRows),
            SetPosOperation::Delete => Some(Self::DeleteRows),
            _ => None,
        }
    }

    fn wire(self) -> BulkOperation {
        match self {
            Self::Add => BulkOperation::Add,
            Self::UpdateByBookmark => BulkOperation::UpdateByBookmark,
            Self::DeleteByBookmark => BulkOperation::DeleteByBookmark,
            Self::FetchByBookmark => BulkOperation::FetchByBookmark,
            Self::RefreshRows => BulkOperation::RefreshRows,
            Self::UpdateRows => BulkOperation::UpdateRows,
            Self::DeleteRows => BulkOperation::DeleteRows,
        }
    }

    fn collects_values(self) -> bool {
        matches!(self, Self::Add | Self::UpdateByBookmark | Self::UpdateRows)
    }

    fn needs_merge_values(self) -> bool {
        matches!(self, Self::UpdateByBookmark | Self::UpdateRows)
    }

    fn needs_bookmark(self) -> bool {
        matches!(
            self,
            Self::UpdateByBookmark | Self::DeleteByBookmark | Self::FetchByBookmark
        )
    }

    fn is_write(self) -> bool {
        matches!(
            self,
            Self::Add | Self::UpdateByBookmark | Self::DeleteByBookmark
        )
    }
}

/// One row that may be sent in a bulk request.
struct RunTarget {
    /// 0-based rowset element index.
    element_index: usize,
    /// 1-based absolute snapshot row for multirow `SQLSetPos`.
    absolute: Option<usize>,
}

/// One row's outcome class for the return-code rule.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RowClass {
    Success,
    Warning,
    Error,
}

/// One row's status and outcome class.
#[derive(Clone, Copy)]
struct RowMark {
    status: SQLUSMALLINT,
    class: RowClass,
}

/// A per-row validation failure (or sidecar row failure) before status map.
struct RowFailure {
    state: &'static str,
    message: String,
}

impl RowFailure {
    fn new(state: &'static str, message: impl Into<String>) -> Self {
        Self {
            state,
            message: message.into(),
        }
    }
}

/// The ARD bindings and bookmark layout snapshotted for one bulk call.
struct BulkLayout {
    ard: Arc<Descriptor>,
    interval_precisions: Vec<crate::odbc::convert::interval::IntervalPrecision>,
    bindings: Vec<(usize, ColumnBinding)>,
    columns: Vec<Column>,
    bind_type: SQLLEN,
    bind_offset: isize,
    bookmark_binding: Option<ColumnBinding>,
    bookmark_mode: BookmarkMode,
    retrieve_data: bool,
}

impl BulkLayout {
    fn capture(stmt: &handles::Statement) -> Self {
        let ard = stmt.effective_ard();
        let interval_precisions = handles::ard_interval_precisions(&ard);
        let bindings = ard.bound_columns();
        let bind_type = ard.bind_type();
        let bind_offset = if bind_type > 0 && !bindings.is_empty() {
            // SAFETY: in row-wise mode the application owns the offset cell and
            // the reference makes the resulting buffer addresses its
            // responsibility.
            unsafe { result_set::bind_offset(bind_type, ard.bind_offset_ptr()) }
        } else {
            0
        };
        let bookmark_mode = stmt.attributes().bookmark_mode();
        let bookmark_binding = ard.bookmark_binding(bookmark_mode);
        Self {
            ard,
            interval_precisions,
            bindings,
            columns: stmt.result_columns(),
            bind_type,
            bind_offset,
            bookmark_binding,
            bookmark_mode,
            retrieve_data: stmt.attributes().retrieve_data(),
        }
    }
}

/// One sent row's host-side metadata, aligned with the reply's `bulk_rows`.
struct SentRow {
    element_index: usize,
    bookmark: u64,
    absolute: Option<usize>,
    values: Vec<SetPosValue>,
}

/// The inputs to [`run_bulk`].
struct BulkJob<'a> {
    stmt: &'a handles::Statement,
    dbc: &'a handles::Connection,
    stmt_id: handles::StmtId,
    kind: BulkKind,
    targets: Vec<RunTarget>,
    outcomes: Vec<Option<RowMark>>,
    set_undefined: bool,
    request_name: &'static str,
    assembled: Option<&'a handles::ColumnDaeValues>,
}

/// `SQLBulkOperations`: add, update, delete, or fetch rows by bookmark, or
/// perform the multirow `SQLSetPos` row operations (ADR 0040 decisions 3 and 4).
///
/// # Safety
///
/// The handle is the caller's live statement token; the bound ARD buffers, row
/// status array, row operation array, and rows-fetched cell are the
/// application's ODBC contract.
unsafe fn bulk_operations(statement_handle: SQLHSTMT, operation: SQLUSMALLINT) -> SQLRETURN {
    let Ok(StmtCtx { stmt_id, stmt, dbc }) = StmtCtx::resolve_connected(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    bulk_operations_body(&stmt, &dbc, stmt_id, operation, None)
}

/// Run `SQLBulkOperations`; `assembled` carries the collected column values
/// when a data-at-execution session completes.
fn bulk_operations_body(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    operation: SQLUSMALLINT,
    assembled: Option<&handles::ColumnDaeValues>,
) -> SQLRETURN {
    clear_statement_diags(stmt);
    if let Some(return_code) = active_phase_gate(stmt) {
        return return_code;
    }

    // 2. The statement must have executed; a never-executed or prepared-only
    // statement is HY010.
    if !stmt.is_executed() && !stmt.closed_after_execute() {
        stmt.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: the statement has not been executed",
        );
        return SQL_ERROR;
    }

    // 3. An executed statement with no open cursor (non-query, or a closed
    // cursor) is 24000.
    let Some((cursor_type, fetch_mode, _bookmark_mode)) = stmt.cursor_summary() else {
        stmt.diags().set(
            SqlState::InvalidCursorState,
            0,
            "Invalid cursor state: the statement has no open cursor",
        );
        return SQL_ERROR;
    };

    // Mixing with SQLExtendedFetch on one cursor is HY010.
    if fetch_mode == FetchMode::Extended {
        stmt.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: SQLExtendedFetch and SQLBulkOperations cannot be mixed",
        );
        return SQL_ERROR;
    }

    // 4. The operation must be one of the four SQLBulkOperations values.
    let Some(kind) = BulkKind::from_sql_bulk_operation(operation) else {
        stmt.diags().set(
            SqlState::InvalidAttributeIdentifier,
            0,
            "Invalid attribute or option identifier: unknown SQLBulkOperations operation",
        );
        return SQL_ERROR;
    };

    // 5. A forward-only cursor is HYC00, not HY109.
    if cursor_type == CursorType::ForwardOnly {
        stmt.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: SQLBulkOperations requires a static cursor",
        );
        return SQL_ERROR;
    }

    // 6. The sidecar must advertise effective bulk support. A sidecar with
    // bulk read but no supports_set_pos always substitutes READ_ONLY
    // concurrency, so write operations still refuse with HY092 at step 7.
    if !dbc.capabilities().bulk_read() {
        stmt.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: the sidecar does not support SQLBulkOperations",
        );
        return SQL_ERROR;
    }

    // 7. Writes require an updatable concurrency; FETCH_BY_BOOKMARK is allowed
    // on a read-only cursor.
    if kind.is_write() && stmt.attributes().concurrency() == SQL_CONCUR_READ_ONLY {
        stmt.diags().set(
            SqlState::InvalidAttributeIdentifier,
            0,
            "Invalid attribute or option identifier: the cursor is read-only",
        );
        return SQL_ERROR;
    }

    // 8. By-bookmark operations need bookmarks on and column 0 bound.
    let layout = BulkLayout::capture(stmt);
    if kind.needs_bookmark()
        && (layout.bookmark_mode == BookmarkMode::Off || layout.bookmark_binding.is_none())
    {
        stmt.diags().set(
            SqlState::InvalidAttributeIdentifier,
            0,
            "Invalid attribute or option identifier: bookmarks are off or column 0 is unbound",
        );
        return SQL_ERROR;
    }

    // 9. SQL_ADD validates bound columns against the result shape whole-call.
    if kind == BulkKind::Add
        && let Err(return_code) = validate_add_bound_columns(stmt, &layout)
    {
        return return_code;
    }

    // 10. UPDATE_BY_BOOKMARK needs at least one bound updatable column;
    // otherwise the whole call is 21S02.
    if kind == BulkKind::UpdateByBookmark && !has_updatable_bound_column(&layout) {
        stmt.diags().set(
            SqlState::DegreeOfDerivedTableDoesNotMatch,
            0,
            "The number of columns does not match the number of updatable columns",
        );
        return SQL_ERROR;
    }

    // 11. Each rowset element is a target for the operation.
    let rowset_size = usize::try_from(stmt.effective_ard().array_size())
        .unwrap_or(1)
        .max(1);
    let targets: Vec<RunTarget> = (0..rowset_size)
        .map(|element_index| RunTarget {
            element_index,
            absolute: None,
        })
        .collect();

    // 12. A value-carrying operation with a data-at-execution cell enters the
    // column data-at-execution flow before any status or request is written.
    if assembled.is_none() && kind.collects_values() {
        let columns = collect_dae_columns(&layout, &targets);
        if !columns.is_empty() {
            stmt.begin_data_at_execution(handles::DataAtExecutionState::new_columns(
                handles::ColumnDaeCompletion::Bulk { operation },
                columns,
            ));
            return SQL_NEED_DATA;
        }
    }

    let outcomes = vec![None; rowset_size];
    run_bulk(BulkJob {
        stmt,
        dbc,
        stmt_id,
        kind,
        targets,
        outcomes,
        set_undefined: true,
        request_name: "SQLBulkOperations",
        assembled,
    })
}

/// Complete a `SQLBulkOperations` column data-at-execution session.
pub(super) fn complete_bulk_operations(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    operation: SQLUSMALLINT,
    assembled: &handles::ColumnDaeValues,
) -> SQLRETURN {
    bulk_operations_body(stmt, dbc, stmt_id, operation, Some(assembled))
}

/// Validate that `SQL_ADD` has no ordinary bound column past the result.
fn validate_add_bound_columns(
    stmt: &handles::Statement,
    layout: &BulkLayout,
) -> Result<(), SQLRETURN> {
    for (number, _) in &layout.bindings {
        if *number > layout.columns.len() {
            stmt.diags().set(
                SqlState::InvalidDescriptorIndex,
                0,
                "Invalid descriptor index: a bound column is past the result set",
            );
            return Err(SQL_ERROR);
        }
    }
    Ok(())
}

/// Whether at least one bound ordinary column is updatable (absent detail is
/// treated as updatable; `SQL_DESC_UPDATABLE` 0 is read-only).
fn has_updatable_bound_column(layout: &BulkLayout) -> bool {
    layout.bindings.iter().any(|(number, _)| {
        number
            .checked_sub(1)
            .and_then(|index| layout.columns.get(index))
            .is_some_and(|column| {
                column.detail.as_ref().and_then(|detail| detail.updatable) != Some(0)
            })
    })
}

/// Push one per-row failure diagnostic with `SQL_DIAG_ROW_NUMBER`.
fn push_row_failure(stmt: &handles::Statement, failure: RowFailure, row_number: usize) {
    let mut record = DiagRecord::new(failure.state, 0, failure.message);
    record.row_number = row_number as i64;
    stmt.diags().push_record(Severity::Error, record);
}

/// The ARD element addresses for one binding at `row_index`.
fn binding_at(
    binding: ColumnBinding,
    bind_type: SQLLEN,
    bind_offset: isize,
    row_index: usize,
) -> ColumnBinding {
    let data_element = result_set::binding_element_size(
        bind_type,
        binding.target_type,
        binding.buffer_length,
        false,
    );
    let indicator_element = result_set::binding_element_size(
        bind_type,
        binding.target_type,
        binding.buffer_length,
        true,
    );
    ColumnBinding {
        target_value: result_set::bound_address(
            binding.target_value,
            bind_offset,
            data_element,
            row_index,
        ),
        indicator: result_set::bound_address(
            binding.indicator,
            bind_offset,
            indicator_element,
            row_index,
        ),
        octet_length: result_set::bound_address(
            binding.octet_length,
            bind_offset,
            indicator_element,
            row_index,
        ),
        ..binding
    }
}

/// Whether an indicator is a data-at-execution marker.
fn is_dae_indicator(length: SQLLEN) -> bool {
    length == SQL_DATA_AT_EXEC || length <= SQL_LEN_DATA_AT_EXEC_OFFSET
}

/// Collect the data-at-execution cells of the targeted rows in token order:
/// targeted rowset elements ascending, then bound columns ascending.
fn collect_dae_columns(
    layout: &BulkLayout,
    targets: &[RunTarget],
) -> Vec<handles::DataAtExecutionColumn> {
    let mut columns = Vec::new();
    for target in targets {
        for (number, binding) in &layout.bindings {
            if *number == 0 {
                continue;
            }
            let Some(column) = number
                .checked_sub(1)
                .and_then(|index| layout.columns.get(index))
            else {
                continue;
            };
            let element = binding_at(
                *binding,
                layout.bind_type,
                layout.bind_offset,
                target.element_index,
            );
            let indicator = if element.indicator == 0 {
                None
            } else {
                // SAFETY: SQLBindCol validated a non-zero indicator as a
                // writable SQLLEN, and the application keeps it valid while the
                // binding is live.
                Some(unsafe { (element.indicator as *const SQLLEN).read_unaligned() })
            };
            let Some(length) = indicator else { continue };
            if !is_dae_indicator(length) {
                continue;
            }
            let column_size = SQLLEN::try_from(column.column_size).unwrap_or(SQLLEN::MAX);
            let target_decimal_digits = SQLLEN::try_from(column.decimal_digits).unwrap_or(0);
            let (source_precision, source_scale) = u16::try_from(*number)
                .ok()
                .and_then(|column| layout.ard.record(column))
                .map_or(
                    (crate::odbc::descriptor::NUMERIC_SOURCE_PRECISION_DEFAULT, 0),
                    |record| (record.source_precision(), record.source_scale()),
                );
            let parameter_binding = parameter::bound_column_parameter_binding(
                &element,
                column.type_code as SQLSMALLINT,
                column_size,
                target_decimal_digits,
                source_precision,
                source_scale,
            );
            columns.push(handles::DataAtExecutionColumn {
                row_index: target.element_index,
                column: *number,
                token: element.target_value,
                binding: parameter_binding,
            });
        }
    }
    columns
}

/// Collect the bound column values for one bulk row.
fn collect_bulk_values(
    layout: &BulkLayout,
    row_index: usize,
    assembled: Option<&handles::ColumnDaeValues>,
) -> Result<Vec<SetPosValue>, RowFailure> {
    let mut values = Vec::new();
    for (number, binding) in &layout.bindings {
        if *number == 0 {
            continue;
        }
        let Some(column) = number
            .checked_sub(1)
            .and_then(|index| layout.columns.get(index))
        else {
            return Err(RowFailure::new(
                "07009",
                "Invalid descriptor index: a bound column is past the result set",
            ));
        };
        let element = binding_at(*binding, layout.bind_type, layout.bind_offset, row_index);
        let indicator = if element.indicator == 0 {
            None
        } else {
            // SAFETY: SQLBindCol validated a non-zero indicator as a writable
            // SQLLEN, and the application keeps it valid while the binding is
            // live.
            Some(unsafe { (element.indicator as *const SQLLEN).read_unaligned() })
        };
        let column_size = SQLLEN::try_from(column.column_size).unwrap_or(SQLLEN::MAX);
        let target_decimal_digits = SQLLEN::try_from(column.decimal_digits).unwrap_or(0);
        let (source_precision, source_scale) = u16::try_from(*number)
            .ok()
            .and_then(|column| layout.ard.record(column))
            .map_or(
                (crate::odbc::descriptor::NUMERIC_SOURCE_PRECISION_DEFAULT, 0),
                |record| (record.source_precision(), record.source_scale()),
            );
        match indicator {
            Some(SQL_NULL_DATA) => {
                values.push(SetPosValue {
                    column: *number as u32,
                    value: Some(Cell {
                        null: true,
                        value: None,
                    }),
                });
                continue;
            }
            Some(SQL_COLUMN_IGNORE) => continue,
            Some(length) if is_dae_indicator(length) => {
                let Some(assembled) = assembled else {
                    return Err(RowFailure::new(
                        "HY010",
                        "Function sequence error: missing data-at-execution value",
                    ));
                };
                let Some(bytes) = assembled.get(&(row_index, *number)) else {
                    return Err(RowFailure::new(
                        "HY010",
                        "Function sequence error: missing data-at-execution value",
                    ));
                };
                let parameter_binding = parameter::bound_column_parameter_binding(
                    &element,
                    column.type_code as SQLSMALLINT,
                    column_size,
                    target_decimal_digits,
                    source_precision,
                    source_scale,
                );
                // SAFETY: the state machine validated each chunk and the
                // binding contract keeps fixed-width chunk sizes.
                match unsafe {
                    parameter::bound_column_assembled_value(&parameter_binding, bytes.as_deref())
                } {
                    Ok(cell) => values.push(SetPosValue {
                        column: *number as u32,
                        value: Some(cell.into()),
                    }),
                    Err(error) => return Err(RowFailure::new(error.sql_state, error.message)),
                }
                continue;
            }
            _ => {}
        }
        if element.target_value == 0 {
            return Err(RowFailure::new("HY009", "Invalid use of null pointer"));
        }
        if let Some(length) = indicator
            && length < 0
        {
            let nts_allowed = length == SQLLEN::from(SQL_NTS)
                && matches!(binding.target_type, SQL_C_CHAR | SQL_C_WCHAR | SQL_C_BINARY);
            if !nts_allowed {
                return Err(RowFailure::new("HY090", INVALID_LENGTH_MESSAGE));
            }
        }
        // SAFETY: the binding's target buffer and indicator are the
        // application's live SQLBindCol contract.
        match unsafe {
            parameter::bound_column_value(
                &element,
                column.type_code as SQLSMALLINT,
                column_size,
                target_decimal_digits,
                source_precision,
                source_scale,
            )
        } {
            Ok(cell) => values.push(SetPosValue {
                column: *number as u32,
                value: Some(cell.into()),
            }),
            Err(error) => return Err(RowFailure::new(error.sql_state, error.message)),
        }
    }
    Ok(values)
}

/// Read the column-0 bookmark at one rowset element.
fn read_bookmark(layout: &BulkLayout, row_index: usize) -> Result<u64, RowFailure> {
    let Some(binding) = layout.bookmark_binding else {
        return Err(RowFailure::new(
            "HY092",
            "Invalid attribute or option identifier: column 0 is unbound",
        ));
    };
    let element = binding_at(binding, layout.bind_type, layout.bind_offset, row_index);
    if element.indicator != 0 {
        // SAFETY: SQLBindCol validated a non-zero indicator as a readable
        // SQLLEN, and the application keeps it valid while the binding is
        // live.
        let indicator = unsafe { (element.indicator as *const SQLLEN).read_unaligned() };
        if indicator == SQL_NULL_DATA {
            return Err(RowFailure::new(
                "HY111",
                "Invalid bookmark value: the bookmark is NULL",
            ));
        }
    }
    if element.target_value == 0 {
        return Err(RowFailure::new(
            "HY111",
            "Invalid bookmark value: the bookmark buffer is NULL",
        ));
    }
    let bookmark = match layout.bookmark_mode {
        BookmarkMode::Variable => {
            // SAFETY: SQLBindCol validated the variable bookmark buffer as
            // eight writable bytes.
            unsafe { std::ptr::read_unaligned(element.target_value as *const u64) }
        }
        BookmarkMode::Fixed => {
            // SAFETY: SQLBindCol validated the fixed bookmark buffer as four
            // writable bytes.
            let value = unsafe { std::ptr::read_unaligned(element.target_value as *const u32) };
            u64::from(value)
        }
        BookmarkMode::Off => {
            return Err(RowFailure::new(
                "HY092",
                "Invalid attribute or option identifier: bookmarks are off",
            ));
        }
    };
    if bookmark == 0 {
        return Err(RowFailure::new(
            "HY111",
            "Invalid bookmark value: the bookmark is zero",
        ));
    }
    Ok(bookmark)
}

/// Write an inserted row's new bookmark back to bound column 0 in variable
/// bookmark mode. Fixed mode and an unbound column 0 write nothing.
fn write_bookmark_back(layout: &BulkLayout, row_index: usize, bookmark: u64) {
    if layout.bookmark_mode != BookmarkMode::Variable {
        return;
    }
    let Some(binding) = layout.bookmark_binding else {
        return;
    };
    let element = binding_at(binding, layout.bind_type, layout.bind_offset, row_index);
    if element.target_value == 0 {
        return;
    }
    let bytes = bookmark.to_le_bytes();
    let capacity = usize::try_from(binding.buffer_length.max(0))
        .unwrap_or(0)
        .min(8);
    if capacity > 0 {
        // SAFETY: SQLBindCol validated the variable bookmark buffer as eight
        // writable bytes; copying up to the buffer length is defensive.
        unsafe {
            std::ptr::copy_nonoverlapping(
                bytes.as_ptr(),
                element.target_value as *mut u8,
                capacity,
            );
        }
    }
    if element.indicator != 0 || element.octet_length != 0 {
        let separate = element.octet_length != 0 && element.octet_length != element.indicator;
        // SAFETY: SQLBindCol validated non-zero indicator/octet-length cells
        // as writable SQLLENs.
        unsafe {
            if separate {
                if element.indicator != 0 {
                    (element.indicator as *mut SQLLEN).write_unaligned(0);
                }
                (element.octet_length as *mut SQLLEN).write_unaligned(8);
            } else {
                let cell = if element.indicator != 0 {
                    element.indicator
                } else {
                    element.octet_length
                };
                (cell as *mut SQLLEN).write_unaligned(8);
            }
        }
    }
}

/// Post a successful row's diagnostics and report whether any was a `01xxx`
/// warning.
fn post_success_diagnostics(
    stmt: &handles::Statement,
    result: &BulkRowResult,
    row_number: usize,
) -> bool {
    let mut warning = false;
    if !result.diagnostics.is_empty() {
        for diagnostic in &result.diagnostics {
            let mut record = DiagRecord::from_reply(diagnostic);
            record.row_number = row_number as i64;
            // `from_reply` holds the sanitized state until insertion; classify
            // the raw sidecar SQLSTATE so a `01xxx` warning keeps its severity.
            let is_warning = diagnostic.sql_state.starts_with("01");
            warning |= is_warning;
            let severity = if is_warning {
                Severity::Warning
            } else {
                Severity::Error
            };
            stmt.diags().push_record(severity, record);
        }
    } else if !result.sql_state.is_empty() {
        let is_warning = result.sql_state.starts_with("01");
        if is_warning || !result.error_message.is_empty() {
            let message = if result.error_message.is_empty() {
                "The sidecar reported a row warning"
            } else {
                result.error_message.as_str()
            };
            let mut record = DiagRecord::new(result.sql_state.as_str(), 0, message);
            record.row_number = row_number as i64;
            warning |= is_warning;
            let severity = if is_warning {
                Severity::Warning
            } else {
                Severity::Error
            };
            stmt.diags().push_record(severity, record);
        }
    }
    warning
}

/// Post a failed row's sidecar diagnostics with `SQL_DIAG_ROW_NUMBER`.
fn post_failure_diagnostics(stmt: &handles::Statement, result: &BulkRowResult, row_number: usize) {
    if result.diagnostics.is_empty() {
        let state = if result.sql_state.is_empty() {
            "HY000"
        } else {
            result.sql_state.as_str()
        };
        let message = if result.error_message.is_empty() {
            "The sidecar rejected the row"
        } else {
            result.error_message.as_str()
        };
        let mut record = DiagRecord::new(state, 0, message);
        record.row_number = row_number as i64;
        stmt.diags().push_record(Severity::Error, record);
        return;
    }
    let mut had_error = false;
    for diagnostic in &result.diagnostics {
        let mut record = DiagRecord::from_reply(diagnostic);
        record.row_number = row_number as i64;
        let is_warning = diagnostic.sql_state.starts_with("01");
        if !is_warning {
            had_error = true;
        }
        let severity = if is_warning {
            Severity::Warning
        } else {
            Severity::Error
        };
        stmt.diags().push_record(severity, record);
    }
    if !had_error {
        let state = if result.sql_state.is_empty() {
            "HY000"
        } else {
            result.sql_state.as_str()
        };
        let message = if result.error_message.is_empty() {
            "The sidecar rejected the row"
        } else {
            result.error_message.as_str()
        };
        let mut record = DiagRecord::new(state, 0, message);
        record.row_number = row_number as i64;
        stmt.diags().push_record(Severity::Error, record);
    }
}

/// Write one fetched row into the bound ARD buffers at `element_index`.
fn write_fetched_row(
    stmt: &handles::Statement,
    layout: &BulkLayout,
    row: &Row,
    element_index: usize,
    row_number: usize,
    row_diags: &DiagSink,
) -> RowOutcome {
    if !layout.retrieve_data {
        return RowOutcome::Success;
    }
    let bind_offset = if layout.bindings.is_empty() {
        0
    } else {
        layout.bind_offset
    };
    let outcome = {
        let cursor = CursorGuard::take(stmt);
        let Some(result_set) = cursor.as_ref() else {
            stmt.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: the statement has no open cursor",
            );
            return RowOutcome::Error;
        };
        row_diags.reset_for_row(MAX_RECORDS);
        // SAFETY: the bound buffers are the application's SQLBindCol contract.
        unsafe {
            result_set.write_bound_row(
                row_diags,
                row,
                &layout.bindings,
                BoundRowLayout {
                    bind_type: layout.bind_type,
                    offset: bind_offset,
                    row_index: element_index,
                    bookmark: layout.bookmark_binding,
                    interval_precisions: Some(&layout.interval_precisions),
                },
                stmt.attributes().max_length(),
            )
        }
    };
    for mut record in row_diags.take_records() {
        record.row_number = row_number as i64;
        let severity = if record.state_str().starts_with("01") {
            Severity::Warning
        } else {
            Severity::Error
        };
        stmt.diags().push_record(severity, record);
    }
    match outcome {
        BoundRow::Row(outcome) => outcome,
        BoundRow::FunctionError => RowOutcome::Error,
    }
}

/// Apply updated cells to the buffered row at `absolute` without moving the
/// cursor's current row.
fn apply_update_in_place(stmt: &handles::Statement, absolute: usize, values: &[SetPosValue]) {
    let Some(mut row) = stmt.cursor_row_at(absolute) else {
        return;
    };
    for value in values {
        if let Some(cell) = value.value.clone()
            && let Some(slot) = (value.column as usize)
                .checked_sub(1)
                .and_then(|index| row.cells.get_mut(index))
        {
            *slot = cell;
        }
    }
    stmt.merge_cursor_row_in_place(row, absolute);
}

/// The encoded wire length of one `BulkRequest.rows` field element.
fn bulk_row_wire_len(row: &BulkRow) -> usize {
    let encoded = row.encoded_len();
    // Field 4 (rows), wire type 2: tag 0x22 is one byte, then the length
    // varint, then the message bytes.
    1usize
        .saturating_add(encoded_len_varint(encoded as u64))
        .saturating_add(encoded)
}

/// The protobuf varint length of `value`.
fn encoded_len_varint(mut value: u64) -> usize {
    let mut length = 1;
    while value >= 0x80 {
        value >>= 7;
        length += 1;
    }
    length
}

/// The encoded skeleton length of a bulk request with no rows.
fn bulk_request_reserve(
    connection_id: u64,
    stmt_id: handles::StmtId,
    operation: BulkOperation,
) -> usize {
    parameter_reserve(request::Body::Bulk(BulkRequest {
        connection_id,
        statement_id: WireStmtId::from(stmt_id).get(),
        operation: operation as i32,
        rows: Vec::new(),
    }))
}

/// Whether adding one row keeps the encoded request within the message bound.
fn bulk_budget_allows(reserve: usize, rows_wire_len: usize, row_len: usize, limit: usize) -> bool {
    reserve
        .checked_add(rows_wire_len)
        .and_then(|used| used.checked_add(row_len))
        .is_some_and(|total| total <= limit)
}

/// Build the wire rows for one bulk request, validating each row and
/// enforcing the incremental message budget. Returns `None` after recording
/// `HY000` when the budget is exceeded.
fn build_bulk_rows(
    stmt: &handles::Statement,
    layout: &BulkLayout,
    kind: BulkKind,
    targets: Vec<RunTarget>,
    outcomes: &mut [Option<RowMark>],
    reserve: usize,
    assembled: Option<&handles::ColumnDaeValues>,
) -> Option<(Vec<BulkRow>, Vec<SentRow>)> {
    let mut rows = Vec::new();
    let mut sent = Vec::new();
    let mut rows_wire_len = 0usize;

    for target in targets {
        let row_number = target.element_index + 1;
        let bookmark = if kind.needs_bookmark() {
            match read_bookmark(layout, target.element_index) {
                Ok(bookmark) => bookmark,
                Err(failure) => {
                    outcomes[target.element_index] = Some(RowMark {
                        status: SQL_ROW_ERROR,
                        class: RowClass::Error,
                    });
                    push_row_failure(stmt, failure, row_number);
                    continue;
                }
            }
        } else {
            0
        };
        let values = if kind.collects_values() {
            match collect_bulk_values(layout, target.element_index, assembled) {
                Ok(values) => {
                    if kind != BulkKind::Add && values.is_empty() {
                        outcomes[target.element_index] = Some(RowMark {
                            status: SQL_ROW_ERROR,
                            class: RowClass::Error,
                        });
                        push_row_failure(
                            stmt,
                            RowFailure::new(
                                "21S02",
                                "The number of columns does not match the number of updatable columns",
                            ),
                            row_number,
                        );
                        continue;
                    }
                    values
                }
                Err(failure) => {
                    outcomes[target.element_index] = Some(RowMark {
                        status: SQL_ROW_ERROR,
                        class: RowClass::Error,
                    });
                    push_row_failure(stmt, failure, row_number);
                    continue;
                }
            }
        } else {
            Vec::new()
        };
        let row_number_wire = match kind {
            BulkKind::RefreshRows | BulkKind::UpdateRows | BulkKind::DeleteRows => {
                target.absolute.unwrap_or(0) as u64
            }
            _ => 0,
        };
        // ADD, UPDATE_BY_BOOKMARK, and UPDATE_ROWS all carry bound values;
        // `values` is already empty for the other operations.
        let row = BulkRow {
            bookmark,
            row_number: row_number_wire,
            values: values.clone(),
        };
        let row_len = bulk_row_wire_len(&row);
        if !bulk_budget_allows(reserve, rows_wire_len, row_len, MAX_MESSAGE_SIZE) {
            stmt.diags().set(
                SqlState::GeneralError,
                0,
                "The bulk request exceeds the 64 MiB message bound",
            );
            return None;
        }
        rows_wire_len += row_len;
        rows.push(row);
        sent.push(SentRow {
            element_index: target.element_index,
            bookmark,
            absolute: target.absolute,
            values: if kind.needs_merge_values() {
                values
            } else {
                Vec::new()
            },
        });
    }
    Some((rows, sent))
}

/// Validate per-row inputs, enforce the budget, send one bulk request, and map
/// its per-row reply.
fn run_bulk(job: BulkJob<'_>) -> SQLRETURN {
    let BulkJob {
        stmt,
        dbc,
        stmt_id,
        kind,
        targets,
        mut outcomes,
        set_undefined,
        request_name,
        assembled,
    } = job;
    let layout = BulkLayout::capture(stmt);
    let reserve = bulk_request_reserve(dbc.connection_id().get(), stmt_id, kind.wire());
    let Some((rows, sent)) = build_bulk_rows(
        stmt,
        &layout,
        kind,
        targets,
        &mut outcomes,
        reserve,
        assembled,
    ) else {
        return SQL_ERROR;
    };

    // A call whose rows all failed pre-request validation (or a multirow call
    // with zero targeted rows) sends nothing.
    if rows.is_empty() {
        return finish_bulk(stmt, &outcomes, false);
    }

    let env = dbc.env().clone();
    let query_deadline = stmt.attributes().query_timeout();
    let reply = env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::Bulk(BulkRequest {
                connection_id,
                statement_id: WireStmtId::from(stmt_id).get(),
                operation: kind.wire() as i32,
                rows,
            })
        },
        query_deadline,
    );

    // A host-built oversize request refused before enqueue did not reach the
    // wire; every other outcome leaves the block position undefined.
    let reached_wire = !matches!(&reply, Err(crate::error::IpcError::OversizeRequest { .. }));
    if set_undefined && reached_wire {
        stmt.set_bulk_position_undefined();
    }

    match reply {
        Ok(response::Body::Operation(operation)) => {
            apply_bulk_operation(stmt, &layout, kind, &sent, &operation, &mut outcomes)
        }
        Ok(_) => {
            stmt.diags()
                .unexpected_reply(SqlState::GeneralError, request_name);
            SQL_ERROR
        }
        Err(error) => finish_dbc(
            stmt.diags(),
            &env,
            dbc,
            Err(request_failure(
                error,
                SqlState::TimeoutExpired,
                SqlState::CommunicationLinkFailure,
                "",
            )),
        ),
    }
}

/// Map one `OperationResponse` (with its `bulk_rows`) onto the host state and
/// per-row statuses.
fn apply_bulk_operation(
    stmt: &handles::Statement,
    layout: &BulkLayout,
    kind: BulkKind,
    sent: &[SentRow],
    operation: &flex_odbc_proto::OperationResponse,
    outcomes: &mut [Option<RowMark>],
) -> SQLRETURN {
    if !operation_succeeded(operation) {
        let _ = handle_statement_operation(stmt, operation);
        return SQL_ERROR;
    }
    let top_warning = operation_status(operation) == OperationStatus::SuccessWithInfo;
    if top_warning {
        let _ = handle_operation(stmt.diags(), operation);
    }
    // One scratch sink serves every fetched row of this operation.
    let row_diags = DiagSink::new();
    if operation.bulk_rows.len() != sent.len() {
        stmt.diags().set(
            SqlState::GeneralError,
            0,
            format!(
                "The sidecar returned {} bulk row results for {} rows",
                operation.bulk_rows.len(),
                sent.len()
            ),
        );
        return SQL_ERROR;
    }
    for (sent_row, result) in sent.iter().zip(operation.bulk_rows.iter()) {
        let row_number = sent_row.element_index + 1;
        if !result.success {
            post_failure_diagnostics(stmt, result, row_number);
            outcomes[sent_row.element_index] = Some(RowMark {
                status: SQL_ROW_ERROR,
                class: RowClass::Error,
            });
            continue;
        }
        let result_warning = post_success_diagnostics(stmt, result, row_number);
        let row_context = RowResultContext {
            stmt,
            layout,
            kind,
            row_diags: &row_diags,
        };
        let Some(mark) =
            row_result_mark(&row_context, sent_row, result, row_number, result_warning)
        else {
            outcomes[sent_row.element_index] = Some(RowMark {
                status: SQL_ROW_ERROR,
                class: RowClass::Error,
            });
            continue;
        };
        // A fetched or refreshed row replaces the buffered page slot in place,
        // preserving the cursor's current row and position.
        if matches!(mark.class, RowClass::Success | RowClass::Warning)
            && matches!(kind, BulkKind::FetchByBookmark | BulkKind::RefreshRows)
            && let Some(row) = result.row.as_ref()
        {
            let absolute = if kind == BulkKind::FetchByBookmark {
                sent_row.bookmark as usize
            } else {
                sent_row.absolute.unwrap_or(0)
            };
            stmt.merge_cursor_row_in_place(row.clone(), absolute);
        }
        outcomes[sent_row.element_index] = Some(mark);
    }
    finish_bulk(stmt, outcomes, top_warning)
}

/// A successful per-row mark, carrying the warning class when a per-row
/// `01xxx` warning was recorded.
fn row_mark(status: SQLUSMALLINT, warning: bool) -> RowMark {
    RowMark {
        status,
        class: if warning {
            RowClass::Warning
        } else {
            RowClass::Success
        },
    }
}

/// Shared inputs for mapping one successful bulk row result.
struct RowResultContext<'a> {
    stmt: &'a handles::Statement,
    layout: &'a BulkLayout,
    kind: BulkKind,
    row_diags: &'a DiagSink,
}

/// Apply one successful `BulkRowResult` to the host state and return its row
/// status mark. Returns `None` after recording `HY000` when a refresh result
/// omits its row.
fn row_result_mark(
    context: &RowResultContext<'_>,
    sent_row: &SentRow,
    result: &BulkRowResult,
    row_number: usize,
    result_warning: bool,
) -> Option<RowMark> {
    let RowResultContext {
        stmt,
        layout,
        kind,
        row_diags,
    } = *context;
    match kind {
        BulkKind::Add => {
            write_bookmark_back(layout, sent_row.element_index, result.bookmark);
            Some(row_mark(SQL_ROW_ADDED, result_warning))
        }
        BulkKind::UpdateByBookmark => {
            let absolute = sent_row.bookmark as usize;
            apply_update_in_place(stmt, absolute, &sent_row.values);
            stmt.mark_cursor_row_updated(absolute);
            Some(row_mark(SQL_ROW_UPDATED, result_warning))
        }
        BulkKind::DeleteByBookmark => {
            stmt.mark_cursor_row_deleted_in_place(sent_row.bookmark as usize);
            Some(row_mark(SQL_ROW_DELETED, result_warning))
        }
        BulkKind::FetchByBookmark | BulkKind::RefreshRows => {
            let Some(row) = result.row.as_ref() else {
                stmt.diags().set(
                    SqlState::GeneralError,
                    0,
                    "The sidecar returned no row for a bulk refresh",
                );
                return None;
            };
            match write_fetched_row(
                stmt,
                layout,
                row,
                sent_row.element_index,
                row_number,
                row_diags,
            ) {
                RowOutcome::Error => {
                    let absolute = if kind == BulkKind::FetchByBookmark {
                        sent_row.bookmark as usize
                    } else {
                        sent_row.absolute.unwrap_or(0)
                    };
                    stmt.clear_cursor_row_updated(absolute);
                    Some(RowMark {
                        status: SQL_ROW_ERROR,
                        class: RowClass::Error,
                    })
                }
                RowOutcome::SuccessWithInfo => {
                    let absolute = if kind == BulkKind::FetchByBookmark {
                        sent_row.bookmark as usize
                    } else {
                        sent_row.absolute.unwrap_or(0)
                    };
                    stmt.clear_cursor_row_updated(absolute);
                    Some(row_mark(SQL_ROW_SUCCESS_WITH_INFO, true))
                }
                RowOutcome::Success => {
                    let absolute = if kind == BulkKind::FetchByBookmark {
                        sent_row.bookmark as usize
                    } else {
                        sent_row.absolute.unwrap_or(0)
                    };
                    stmt.clear_cursor_row_updated(absolute);
                    Some(row_mark(
                        if result_warning {
                            SQL_ROW_SUCCESS_WITH_INFO
                        } else {
                            SQL_ROW_SUCCESS
                        },
                        result_warning,
                    ))
                }
            }
        }
        BulkKind::UpdateRows => {
            let absolute = sent_row.absolute.unwrap_or(0);
            apply_update_in_place(stmt, absolute, &sent_row.values);
            stmt.mark_cursor_row_updated(absolute);
            Some(row_mark(
                if result_warning {
                    SQL_ROW_SUCCESS_WITH_INFO
                } else {
                    SQL_ROW_UPDATED
                },
                result_warning,
            ))
        }
        BulkKind::DeleteRows => {
            let absolute = sent_row.absolute.unwrap_or(0);
            stmt.mark_cursor_row_deleted_in_place(absolute);
            Some(row_mark(SQL_ROW_DELETED, result_warning))
        }
    }
}

/// Write the per-row status array and rows-fetched count, then compute the
/// bulk return code.
fn finish_bulk(
    stmt: &handles::Statement,
    outcomes: &[Option<RowMark>],
    top_warning: bool,
) -> SQLRETURN {
    let rows_fetched = outcomes.iter().filter(|outcome| outcome.is_some()).count();
    for (index, outcome) in outcomes.iter().enumerate() {
        if let Some(mark) = outcome {
            // SAFETY: the status array is the application's rowset contract.
            unsafe { write_row_status(stmt, index + 1, mark.status) };
        }
    }
    let rows_pointer = stmt.ird().rows_processed_ptr();
    if rows_pointer != 0 {
        // SAFETY: SQLSetStmtAttr validated the non-null rows-fetched pointer as
        // a writable SQLULEN.
        unsafe {
            (rows_pointer as *mut SQLULEN).write_unaligned(rows_fetched as SQLULEN);
        }
    }
    let return_code = bulk_return_code(outcomes, top_warning);
    stmt.diags().record_return(return_code);
    return_code
}

/// The SQLBulkOperations/SQLSetPos multirow return code rule.
fn bulk_return_code(outcomes: &[Option<RowMark>], top_warning: bool) -> SQLRETURN {
    let mut targeted = 0usize;
    let mut errors = 0usize;
    let mut warning = top_warning;
    for mark in outcomes.iter().flatten() {
        targeted += 1;
        match mark.class {
            RowClass::Warning => warning = true,
            RowClass::Error => errors += 1,
            RowClass::Success => {}
        }
    }
    if targeted == 0 {
        return SQL_SUCCESS;
    }
    if warning {
        return SQL_SUCCESS_WITH_INFO;
    }
    if errors == 0 {
        return SQL_SUCCESS;
    }
    if errors < targeted {
        SQL_SUCCESS_WITH_INFO
    } else {
        SQL_ERROR
    }
}

/// The ODBC 3.x compatibility alias `SQLSetPos(SQL_ADD)` (ADR 0040 decision 1).
///
/// # Safety
///
/// The statement's cursor is open; bound ARD buffers, the status array, the
/// rows-fetched cell, and the extra element buffers are the application's
/// ODBC contract.
pub(super) unsafe fn set_pos_add_alias(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    row_number: SQLSETPOSIROW,
    lock_type: SQLUSMALLINT,
) -> SQLRETURN {
    set_pos_add_alias_body(stmt, dbc, stmt_id, row_number, lock_type, None)
}

/// Complete a `SQLSetPos(SQL_ADD)` column data-at-execution session.
pub(super) fn complete_set_pos_add_alias(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    row_number: SQLSETPOSIROW,
    lock_type: SQLUSMALLINT,
    assembled: &handles::ColumnDaeValues,
) -> SQLRETURN {
    set_pos_add_alias_body(stmt, dbc, stmt_id, row_number, lock_type, Some(assembled))
}

fn set_pos_add_alias_body(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    row_number: SQLSETPOSIROW,
    lock_type: SQLUSMALLINT,
    assembled: Option<&handles::ColumnDaeValues>,
) -> SQLRETURN {
    let cursor_type = stmt.cursor_shape().map(|(cursor_type, _)| cursor_type);
    if !dbc.capabilities().bulk_write() {
        stmt.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: the sidecar does not support SQLSetPos(SQL_ADD)",
        );
        return SQL_ERROR;
    }
    if cursor_type == Some(CursorType::ForwardOnly) {
        stmt.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: SQLSetPos(SQL_ADD) requires a static cursor",
        );
        return SQL_ERROR;
    }
    if let Err(return_code) = set_pos_lock(stmt, lock_type) {
        return return_code;
    }
    if lock_type != SQL_LOCK_NO_CHANGE {
        stmt.diags().set(
            SqlState::InvalidAttributeIdentifier,
            0,
            "Invalid attribute or option identifier: SQL_ADD requires SQL_LOCK_NO_CHANGE",
        );
        return SQL_ERROR;
    }
    if stmt.attributes().concurrency() == SQL_CONCUR_READ_ONLY {
        stmt.diags().set(
            SqlState::InvalidAttributeIdentifier,
            0,
            "Invalid attribute or option identifier: the cursor is read-only",
        );
        return SQL_ERROR;
    }
    let rowset_size = usize::try_from(stmt.effective_ard().array_size())
        .unwrap_or(1)
        .max(1);
    let (outcomes, targets) = if row_number == 0 {
        (
            vec![None; rowset_size],
            (0..rowset_size)
                .map(|element_index| RunTarget {
                    element_index,
                    absolute: None,
                })
                .collect::<Vec<_>>(),
        )
    } else {
        let element_index = row_number - 1;
        if element_index > rowset_size {
            stmt.diags().set(
                SqlState::RowValueOutOfRange,
                0,
                "Row value out of range: RowNumber is beyond the rowset",
            );
            return SQL_ERROR;
        }
        // The reference's extra-row convention allows element `rowset_size`;
        // status writes for that element use the matching array index.
        (
            vec![None; element_index + 1],
            vec![RunTarget {
                element_index,
                absolute: None,
            }],
        )
    };
    let layout = BulkLayout::capture(stmt);
    if let Err(return_code) = validate_add_bound_columns(stmt, &layout) {
        return return_code;
    }
    if assembled.is_none() {
        let columns = collect_dae_columns(&layout, &targets);
        if !columns.is_empty() {
            stmt.begin_data_at_execution(handles::DataAtExecutionState::new_columns(
                handles::ColumnDaeCompletion::SetPosAdd {
                    row_number,
                    lock_type,
                },
                columns,
            ));
            return SQL_NEED_DATA;
        }
    }
    run_bulk(BulkJob {
        stmt,
        dbc,
        stmt_id,
        kind: BulkKind::Add,
        targets,
        outcomes,
        set_undefined: true,
        request_name: "SQLSetPos",
        assembled,
    })
}

/// The targeted rows and deferred row failures of one multirow `SQLSetPos`.
struct MultirowPlan {
    outcomes: Vec<Option<RowMark>>,
    targets: Vec<RunTarget>,
    failures: Vec<(usize, RowFailure)>,
}

/// Classify each rowset element for a multirow `SQLSetPos` without recording
/// diagnostics or writing statuses.
fn multirow_plan(
    stmt: &handles::Statement,
    kind: BulkKind,
    position: RowsetPosition,
) -> MultirowPlan {
    let start = match position {
        RowsetPosition::At(start) => start,
        RowsetPosition::BeforeStart | RowsetPosition::AfterEnd => 0,
    };
    let rowset_size = usize::try_from(stmt.effective_ard().array_size())
        .unwrap_or(1)
        .max(1);
    let operation_pointer = stmt.effective_ard().array_status_ptr();
    let mut outcomes = vec![None; rowset_size];
    let mut targets = Vec::new();
    let mut failures = Vec::new();
    for (element_index, outcome) in outcomes.iter_mut().enumerate() {
        let row_number = element_index + 1;
        let absolute = start.saturating_add(element_index);
        // SAFETY: the status array is the application's rowset contract.
        let status = unsafe { read_row_status(stmt, row_number) };
        match kind {
            BulkKind::RefreshRows => {
                if status == Some(SQL_ROW_NOROW) || status == Some(SQL_ROW_DELETED) {
                    continue;
                }
                targets.push(RunTarget {
                    element_index,
                    absolute: Some(absolute),
                });
            }
            BulkKind::UpdateRows | BulkKind::DeleteRows => {
                let ignore = operation_pointer != 0
                    // SAFETY: the row operation array is the application's
                    // contract and covers the rowset size.
                    && unsafe {
                        (operation_pointer as *const SQLUSMALLINT)
                            .add(element_index)
                            .read_unaligned()
                            == SQL_ROW_IGNORE
                    };
                if ignore {
                    continue;
                }
                if matches!(
                    status,
                    Some(SQL_ROW_NOROW) | Some(SQL_ROW_DELETED) | Some(SQL_ROW_ERROR)
                ) || !stmt.cursor_contains_row(absolute)
                {
                    *outcome = Some(RowMark {
                        status: SQL_ROW_ERROR,
                        class: RowClass::Error,
                    });
                    failures.push((
                        row_number,
                        RowFailure::new(
                            "HY109",
                            "Invalid cursor position: the target row is not positioned",
                        ),
                    ));
                    continue;
                }
                targets.push(RunTarget {
                    element_index,
                    absolute: Some(absolute),
                });
            }
            _ => {}
        }
    }
    MultirowPlan {
        outcomes,
        targets,
        failures,
    }
}

/// Multirow `SQLSetPos(RowNumber = 0)` for `SQL_REFRESH`, `SQL_UPDATE`, and
/// `SQL_DELETE` (ADR 0040 decision 4).
///
/// # Safety
///
/// The statement's cursor is open and positioned; bound ARD buffers, the status
/// array, the row operation array, and the rows-fetched cell are the
/// application's ODBC contract.
pub(super) unsafe fn set_pos_multirow(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    operation: SetPosOperation,
    position: RowsetPosition,
    lock_type: SQLUSMALLINT,
) -> SQLRETURN {
    set_pos_multirow_body(stmt, dbc, stmt_id, operation, position, lock_type, None)
}

/// Complete a multirow `SQLSetPos` column data-at-execution session.
pub(super) fn complete_set_pos_multirow(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    operation: SetPosOperation,
    position: RowsetPosition,
    lock_type: SQLUSMALLINT,
    assembled: &handles::ColumnDaeValues,
) -> SQLRETURN {
    set_pos_multirow_body(
        stmt,
        dbc,
        stmt_id,
        operation,
        position,
        lock_type,
        Some(assembled),
    )
}

fn set_pos_multirow_body(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    operation: SetPosOperation,
    position: RowsetPosition,
    lock_type: SQLUSMALLINT,
    assembled: Option<&handles::ColumnDaeValues>,
) -> SQLRETURN {
    if lock_type != SQL_LOCK_NO_CHANGE {
        stmt.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: row locks are not supported for multirow SQLSetPos",
        );
        return SQL_ERROR;
    }
    let Some(kind) = BulkKind::from_set_pos_operation(operation) else {
        stmt.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: multirow SQLSetPos operation is not supported",
        );
        return SQL_ERROR;
    };
    if !dbc.capabilities().bulk_read() || !stmt.supports_set_pos() {
        stmt.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: the sidecar does not support multirow SQLSetPos",
        );
        return SQL_ERROR;
    }
    if matches!(kind, BulkKind::UpdateRows | BulkKind::DeleteRows)
        && stmt.attributes().concurrency() == SQL_CONCUR_READ_ONLY
    {
        stmt.diags().set(
            SqlState::InvalidAttributeIdentifier,
            0,
            "Invalid attribute or option identifier: the cursor is read-only",
        );
        return SQL_ERROR;
    }
    let plan = multirow_plan(stmt, kind, position);
    if assembled.is_none() && kind.collects_values() {
        let layout = BulkLayout::capture(stmt);
        let columns = collect_dae_columns(&layout, &plan.targets);
        if !columns.is_empty() {
            stmt.begin_data_at_execution(handles::DataAtExecutionState::new_columns(
                handles::ColumnDaeCompletion::SetPosMultirow {
                    operation,
                    position,
                    lock_type,
                },
                columns,
            ));
            return SQL_NEED_DATA;
        }
    }
    for (row_number, failure) in plan.failures {
        push_row_failure(stmt, failure, row_number);
    }
    run_bulk(BulkJob {
        stmt,
        dbc,
        stmt_id,
        kind,
        targets: plan.targets,
        outcomes: plan.outcomes,
        set_undefined: false,
        request_name: "SQLSetPos",
        assembled,
    })
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
/// `SQLBulkOperations`: perform bulk add, update, delete, or fetch by bookmark
/// (ADR 0040 decision 3). ANSI only; it carries no text.
pub unsafe extern "system" fn SQLBulkOperations(
    statement_handle: SQLHSTMT,
    operation: SQLUSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLBulkOperations",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller; the bound ARD buffers and
                // output arrays are the application's ODBC contract.
                unsafe { bulk_operations(statement_handle, operation) }
            })
        },
        move || format!("operation={operation}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use flex_odbc_proto::value;
    use flex_odbc_proto::{Request, Value};

    #[test]
    fn bulk_budget_stops_before_the_row_that_exceeds_the_limit() {
        assert!(bulk_budget_allows(10, 0, 40, 100));
        assert!(bulk_budget_allows(10, 40, 40, 100));
        assert!(!bulk_budget_allows(10, 80, 40, 100));
        assert!(!bulk_budget_allows(usize::MAX, 0, 1, MAX_MESSAGE_SIZE));
    }

    #[test]
    fn bulk_request_reserve_and_row_lengths_match_the_encoded_envelope() {
        let reserve = bulk_request_reserve(42, handles::StmtId::from(7), BulkOperation::Add);
        let row = BulkRow {
            bookmark: 0,
            row_number: 0,
            values: vec![SetPosValue {
                column: 1,
                value: Some(Cell {
                    null: false,
                    value: Some(Value {
                        kind: Some(value::Kind::Text("abc".to_owned())),
                    }),
                }),
            }],
        };
        let row_len = bulk_row_wire_len(&row);
        let request = Request {
            protocol_version: crate::ipc::PROTOCOL_VERSION,
            request_id: 0,
            body: Some(request::Body::Bulk(BulkRequest {
                connection_id: 42,
                statement_id: 7,
                operation: BulkOperation::Add as i32,
                rows: vec![row],
            })),
        };
        assert_eq!(request.encoded_len(), reserve + row_len);
        assert!(bulk_budget_allows(reserve, 0, row_len, MAX_MESSAGE_SIZE));
        assert!(!bulk_budget_allows(
            reserve,
            0,
            row_len,
            reserve + row_len - 1
        ));
    }
}
