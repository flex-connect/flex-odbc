use super::*;

use std::sync::Arc;

use crate::odbc::convert::types::{SQL_C_BINARY, SQL_C_CHAR, SQL_C_DEFAULT, SQL_C_WCHAR};
use crate::odbc::descriptor::Descriptor;
use crate::odbc::diag::DiagSink;
use crate::odbc::domain::{Column, ValueKind};
use crate::odbc::result_set::{ParameterReadTarget, RowSource};

/// The output destinations and 2.x quirks of one fetch call.
///
/// `SQLFetch` and `SQLFetchScroll` read their outputs from the statement's IRD
/// and honor the ARD bind offset; `SQLExtendedFetch` takes its own row-count
/// and row-status buffers and ignores the bind offset (ADR 0010 decision 7).
#[derive(Clone, Copy)]
enum FetchContract {
    /// `SQLFetch` or `SQLFetchScroll`.
    Standard,
    /// `SQLExtendedFetch` with the call's own output buffers.
    Extended { row_count: usize, row_status: usize },
}

impl FetchContract {
    fn is_extended(self) -> bool {
        matches!(self, FetchContract::Extended { .. })
    }

    fn row_count_pointer(self, stmt: &handles::Statement) -> usize {
        match self {
            FetchContract::Standard => stmt.ird().rows_processed_ptr(),
            FetchContract::Extended { row_count, .. } => row_count,
        }
    }

    fn row_status_pointer(self, stmt: &handles::Statement) -> usize {
        match self {
            FetchContract::Standard => stmt.ird().array_status_ptr(),
            FetchContract::Extended { row_status, .. } => row_status,
        }
    }
}

/// The rowset attributes and bound-buffer layout read once for one fetch call.
struct FetchPlan<'a> {
    statement: &'a handles::Statement,
    rowset_size: usize,
    status_pointer: usize,
    rows_fetched_pointer: usize,
    ard: Arc<Descriptor>,
    bindings: Vec<(usize, ColumnBinding)>,
    bookmark_binding: Option<ColumnBinding>,
    bind_type: SQLLEN,
    retrieve_data: bool,
    bind_offset: isize,
    extended: bool,
}

impl<'a> FetchPlan<'a> {
    /// Snapshot the rowset attributes and bound-buffer layout for one fetch.
    fn new(stmt: &'a handles::Statement, contract: FetchContract) -> Self {
        let ard = stmt.effective_ard();
        let header = ard.header_snapshot();
        let rowset_size = usize::try_from(header.array_size).unwrap_or(1).max(1);
        let status_pointer = contract.row_status_pointer(stmt);
        let rows_fetched_pointer = contract.row_count_pointer(stmt);
        let mut bindings = stmt.take_fetch_bindings();
        ard.bound_columns_into(&mut bindings);
        // A record-0 pointer stored while bookmarks were off is not an active
        // fetch binding (ADR 0010 decision 14).
        let bookmark_binding = ard.bookmark_binding(stmt.attributes().bookmark_mode());
        let bind_type = header.bind_type;
        // `SQL_RD_OFF` positions without retrieving data, so no bound buffer
        // (and not even the bind-offset cell) is read or written.
        let retrieve_data = stmt.attributes().retrieve_data();
        // `SQLExtendedFetch` ignores the row-wise bind offset (ADR 0010
        // decision 7). Otherwise the offset is read once per fetch and never
        // held under a lock. A column-wise binding (0) or no binding at all
        // contributes no offset and does not dereference the pointer.
        let bind_offset = if !retrieve_data || contract.is_extended() || bindings.is_empty() {
            0
        } else {
            // SAFETY: in row-wise mode the application owns the offset cell and
            // the reference makes the resulting buffer addresses its
            // responsibility.
            unsafe { result_set::bind_offset(bind_type, header.bind_offset_ptr) }
        };
        Self {
            statement: stmt,
            rowset_size,
            status_pointer,
            rows_fetched_pointer,
            ard,
            bindings,
            bookmark_binding,
            bind_type,
            retrieve_data,
            bind_offset,
            extended: contract.is_extended(),
        }
    }

    /// The bound-buffer placement and ARD snapshot for one row of this fetch.
    fn bound_layout(&self, row_index: usize) -> BoundRowLayout<'_> {
        BoundRowLayout {
            bind_type: self.bind_type,
            offset: self.bind_offset,
            row_index,
            bookmark: self.bookmark_binding,
            ard: Some(&self.ard),
        }
    }
}

impl Drop for FetchPlan<'_> {
    fn drop(&mut self) {
        self.statement
            .restore_fetch_bindings(std::mem::take(&mut self.bindings));
    }
}

/// Write one row's bound columns and collect its diagnostics.
///
/// Every per-row record carries the 1-based rowset element in `row_number`,
/// stamped before it reaches the statement sink's row-number/rank ordering.
/// `SQLExtendedFetch` puts a failed row's error record before `01S01` (Error in
/// row) and a warning-only row's `01S01` before its warning detail; the 3.x
/// entrypoints post the row's records in their collected order (ADR 0010
/// decision 7).
///
/// # Safety
///
/// Each binding's target buffer must be writable for the C type's size
/// (fixed targets) or `BufferLength` bytes (character targets), and a
/// non-zero indicator address must be writable for an `SQLLEN`.
pub(super) unsafe fn write_row(
    stmt: &handles::Statement,
    result_set: &ResultSet,
    row: &Row,
    bindings: &[(usize, ColumnBinding)],
    layout: BoundRowLayout<'_>,
    extended: bool,
    row_diags: &DiagSink,
) -> BoundRow {
    let bound_columns = bindings.len() + usize::from(layout.bookmark.is_some());
    row_diags.reset_for_row(bound_columns.saturating_mul(2).saturating_add(1));
    // SAFETY: forwarded from the caller.
    let outcome = unsafe {
        result_set.write_bound_row(
            row_diags,
            row,
            bindings,
            layout,
            stmt.attributes().max_length(),
        )
    };
    let records = row_diags.take_records();
    let is_row = matches!(outcome, BoundRow::Row(_));
    let row_number = if is_row {
        (layout.row_index + 1) as i64
    } else {
        0
    };
    // A whole-function error is not a row group; only a row whose conversion
    // warned or failed gets the `01S01` record.
    if extended && is_row && !records.is_empty() {
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        for record in records {
            if record.state_str().starts_with("01") {
                warnings.push(record);
            } else {
                errors.push(record);
            }
        }
        for mut record in errors {
            record.row_number = row_number;
            stmt.diags().push_record(Severity::Error, record);
        }
        let mut error_in_row =
            crate::odbc::diag::DiagRecord::new(SqlState::ErrorInRow, 0, "Error in row");
        error_in_row.row_number = row_number;
        stmt.diags().push_record(Severity::Warning, error_in_row);
        for mut record in warnings {
            record.row_number = row_number;
            stmt.diags().push_record(Severity::Warning, record);
        }
    } else {
        for mut record in records {
            if is_row {
                record.row_number = row_number;
            }
            let severity = if record.state_str().starts_with("01") {
                Severity::Warning
            } else {
                Severity::Error
            };
            stmt.diags().push_record(severity, record);
        }
    }
    outcome
}

/// Read the `SQL_ATTR_ROW_STATUS_PTR` element for a 1-based rowset row.
///
/// A null status pointer is not an error and yields `None`.
///
/// # Safety
///
/// A non-zero status pointer must address a `SQLUSMALLINT` array with at least
/// `row_number` writable elements (the application's rowset contract).
pub(super) unsafe fn read_row_status(
    stmt: &handles::Statement,
    row_number: usize,
) -> Option<SQLUSMALLINT> {
    let pointer = stmt.ird().array_status_ptr();
    if pointer == 0 || row_number == 0 {
        return None;
    }
    // SAFETY: forwarded from the caller.
    Some(unsafe { *(pointer as *const SQLUSMALLINT).add(row_number - 1) })
}

/// Write one `SQL_ATTR_ROW_STATUS_PTR` element for a 1-based rowset row.
///
/// # Safety
///
/// As [`read_row_status`], with a writable element.
pub(super) unsafe fn write_row_status(
    stmt: &handles::Statement,
    row_number: usize,
    status: SQLUSMALLINT,
) {
    let pointer = stmt.ird().array_status_ptr();
    if pointer == 0 || row_number == 0 {
        return;
    }
    // SAFETY: forwarded from the caller.
    unsafe {
        (pointer as *mut SQLUSMALLINT)
            .add(row_number - 1)
            .write_unaligned(status);
    }
}

/// Build the `SQL_UPDATE` values from the bound ARD columns at rowset element
/// `row_index` (0-based, `RowNumber - 1`).
///
/// Column-wise, row-wise, and `SQL_ATTR_ROW_BIND_OFFSET_PTR` placement follows
/// the fetch path's `binding_element_size`/`bound_address` rules.
/// `SQL_COLUMN_IGNORE` omits a column, `SQL_NULL_DATA` sends a NULL cell,
/// `SQL_NTS` reads NUL-terminated character/binary data, and a non-negative
/// length is converted through the parameter path. A data-at-execution marker
/// is `HYC00`; a null data pointer with a non-zero length is `HY090` and with
/// length 0 is `HY009`; any other negative length is `HY090`. A
/// data-at-execution marker enters the column data-at-execution flow (ADR 0040
/// decision 8). No updatable column is `21S02`.
///
/// Resolve the value and indicator addresses of one bound column at rowset
/// element `row_index` (0-based).
fn update_binding_element(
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
        ..binding
    }
}

/// A rejected `SQLSetPos` UPDATE value collection.
struct UpdateError {
    return_code: SQLRETURN,
    /// A conversion failure sets the target row status `SQL_ROW_ERROR`.
    mark_row_error: bool,
}

/// One `SQLSetPos` UPDATE value collection.
struct UpdateCollection {
    values: Vec<SetPosValue>,
    /// Data-at-execution cells awaiting their values, in ascending column
    /// order.
    dae: Vec<handles::DataAtExecutionColumn>,
}

/// Per-column inputs for one `SQLSetPos` UPDATE data-at-execution cell.
struct UpdateDaeColumn<'a> {
    stmt: &'a handles::Statement,
    element: ColumnBinding,
    column: &'a Column,
    number: usize,
    row_index: usize,
    column_size: SQLLEN,
    target_decimal_digits: SQLLEN,
    source_precision: SQLLEN,
    source_scale: SQLLEN,
}

/// One data-at-execution `SQLSetPos` UPDATE cell outcome.
enum UpdateDaeCell {
    Value(SetPosValue),
    Pending(handles::DataAtExecutionColumn),
}

/// Collect or convert one `SQLSetPos` UPDATE data-at-execution cell.
fn collect_update_dae_cell(
    context: &UpdateDaeColumn<'_>,
    assembled: Option<&handles::ColumnDaeValues>,
) -> Result<UpdateDaeCell, UpdateError> {
    let parameter_binding = parameter::bound_column_parameter_binding(
        &context.element,
        context.column.type_code as SQLSMALLINT,
        context.column_size,
        context.target_decimal_digits,
        context.source_precision,
        context.source_scale,
    );
    let Some(assembled) = assembled else {
        return Ok(UpdateDaeCell::Pending(handles::DataAtExecutionColumn {
            row_index: context.row_index,
            column: context.number,
            token: context.element.target_value,
            binding: parameter_binding,
        }));
    };
    let Some(bytes) = assembled.get(&(context.row_index, context.number)) else {
        context.stmt.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: missing data-at-execution value",
        );
        return Err(UpdateError {
            return_code: SQL_ERROR,
            mark_row_error: true,
        });
    };
    // SAFETY: the state machine validated each chunk and the binding contract
    // keeps fixed-width chunk sizes.
    match unsafe { parameter::bound_column_assembled_value(&parameter_binding, bytes.as_deref()) } {
        Ok(cell) => Ok(UpdateDaeCell::Value(SetPosValue {
            column: context.number as u32,
            value: Some(cell.into()),
        })),
        Err(error) => {
            context.stmt.diags().set(error.sql_state, 0, error.message);
            Err(UpdateError {
                return_code: SQL_ERROR,
                mark_row_error: true,
            })
        }
    }
}

/// Validate the value pointer and negative length of one `SQLSetPos` UPDATE
/// cell before conversion.
fn validate_update_value_pointer(
    stmt: &handles::Statement,
    element: &ColumnBinding,
    indicator: Option<SQLLEN>,
) -> Result<(), UpdateError> {
    if element.target_value == 0 {
        if matches!(indicator, Some(length) if length != 0) {
            stmt.diags().invalid_length();
        } else {
            stmt.diags().set(
                SqlState::InvalidUseOfNullPointer,
                0,
                "Invalid use of null pointer",
            );
        }
        return Err(UpdateError {
            return_code: SQL_ERROR,
            mark_row_error: false,
        });
    }
    if let Some(length) = indicator
        && length < 0
    {
        let nts_allowed = length == SQLLEN::from(SQL_NTS)
            && matches!(element.target_type, SQL_C_CHAR | SQL_C_WCHAR | SQL_C_BINARY);
        if !nts_allowed {
            stmt.diags().invalid_length();
            return Err(UpdateError {
                return_code: SQL_ERROR,
                mark_row_error: false,
            });
        }
    }
    Ok(())
}

/// Collect the bound column values for one `SQLSetPos` UPDATE row; no updatable
/// column is `21S02`.
///
/// With `assembled` `None` a data-at-execution indicator is collected into the
/// returned `dae` list; with `Some` the collected bytes are converted instead.
fn collect_update_values(
    stmt: &handles::Statement,
    row_index: usize,
    assembled: Option<&handles::ColumnDaeValues>,
) -> Result<UpdateCollection, UpdateError> {
    let ard = stmt.effective_ard();
    let bindings = ard.bound_columns();
    let columns = stmt.result_columns();
    let bind_type = ard.bind_type();
    let bind_offset = if bindings.is_empty() {
        0
    } else {
        // SAFETY: in row-wise mode the application owns the offset cell and
        // the reference makes the resulting addresses its responsibility.
        unsafe { result_set::bind_offset(bind_type, ard.bind_offset_ptr()) }
    };
    let mut values = Vec::new();
    let mut dae = Vec::new();
    for (number, binding) in bindings {
        if number == 0 || number > columns.len() {
            stmt.diags().set(
                SqlState::InvalidDescriptorIndex,
                0,
                "Invalid descriptor index",
            );
            return Err(UpdateError {
                return_code: SQL_ERROR,
                mark_row_error: false,
            });
        }
        // Read the indicator and data from this row's rowset element, matching
        // `write_bound_column`'s address formula.
        let element = update_binding_element(binding, bind_type, bind_offset, row_index);
        let indicator = if element.indicator == 0 {
            None
        } else {
            // SAFETY: SQLBindCol validated a non-zero indicator as a writable
            // SQLLEN, and the application keeps it valid while the binding is
            // live.
            Some(unsafe { *(element.indicator as *const SQLLEN) })
        };
        let column = &columns[number - 1];
        let column_size = SQLLEN::try_from(column.column_size).unwrap_or(SQLLEN::MAX);
        let target_decimal_digits = SQLLEN::try_from(column.decimal_digits).unwrap_or(0);
        let (source_precision, source_scale) = u16::try_from(number)
            .ok()
            .and_then(|column| ard.record(column))
            .map_or(
                (crate::odbc::descriptor::NUMERIC_SOURCE_PRECISION_DEFAULT, 0),
                |record| (record.source_precision(), record.source_scale()),
            );
        match indicator {
            Some(SQL_NULL_DATA) => {
                values.push(SetPosValue {
                    column: number as u32,
                    value: Some(Cell {
                        null: true,
                        value: None,
                    }),
                });
                continue;
            }
            Some(SQL_COLUMN_IGNORE) => continue,
            Some(length) if length == SQL_DATA_AT_EXEC || length <= SQL_LEN_DATA_AT_EXEC_OFFSET => {
                let context = UpdateDaeColumn {
                    stmt,
                    element,
                    column,
                    number,
                    row_index,
                    column_size,
                    target_decimal_digits,
                    source_precision,
                    source_scale,
                };
                match collect_update_dae_cell(&context, assembled)? {
                    UpdateDaeCell::Value(value) => values.push(value),
                    UpdateDaeCell::Pending(column) => dae.push(column),
                }
                continue;
            }
            _ => {}
        }
        validate_update_value_pointer(stmt, &element, indicator)?;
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
                column: number as u32,
                value: Some(cell.into()),
            }),
            Err(error) => {
                stmt.diags().set(error.sql_state, 0, error.message);
                return Err(UpdateError {
                    return_code: SQL_ERROR,
                    mark_row_error: true,
                });
            }
        }
    }
    if values.is_empty() && dae.is_empty() {
        stmt.diags().set(
            SqlState::DegreeOfDerivedTableDoesNotMatch,
            0,
            "The number of columns does not match the number of updatable columns",
        );
        return Err(UpdateError {
            return_code: SQL_ERROR,
            mark_row_error: false,
        });
    }
    Ok(UpdateCollection { values, dae })
}

/// Validate and run `SQLSetPos` (ADR 0010 decision 13).
///
/// Validation order: open cursor, operation, lock, positioned rowset, rowset
/// bounds, target-row status, concurrency, capability, and update values.
/// `SQL_POSITION` is host-local; the other operations send one `set_pos`
/// request. A row-level failure marks the target status `SQL_ROW_ERROR`.
///
/// # Safety
///
/// The handle is the caller's live statement token; the bound ARD buffers and
/// the row status array are the application's ODBC contract.
pub(super) unsafe fn set_pos(
    statement_handle: SQLHSTMT,
    row_number: SQLSETPOSIROW,
    operation: SQLUSMALLINT,
    lock_type: SQLUSMALLINT,
) -> SQLRETURN {
    let Ok(StmtCtx { stmt_id, stmt, dbc }) = StmtCtx::resolve_connected(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    clear_statement_diags(&stmt);
    if let Some(return_code) = active_phase_gate(&stmt) {
        return return_code;
    }
    // A wire-reaching `SQLBulkOperations` leaves the block position undefined
    // until the next fetch, cursor close, execute, or prepare (ADR 0040).
    if stmt.bulk_position_undefined() {
        stmt.diags().set(
            SqlState::InvalidCursorPosition,
            0,
            "Invalid cursor position: the cursor position is undefined after SQLBulkOperations",
        );
        return SQL_ERROR;
    }

    // 1. An open cursor at a positioned rowset.
    let Some((cursor_type, position)) = set_pos_cursor_shape(&stmt) else {
        return set_pos_no_cursor(&stmt);
    };

    // The ODBC 3.x backward-compatibility alias for SQLBulkOperations(SQL_ADD)
    // is routed before the positioned-rowset checks (ADR 0040).
    if operation == SQL_ADD {
        // SAFETY: forwarded from the caller; bound ARD buffers and output
        // arrays are the application's ODBC contract.
        return unsafe { bulk::set_pos_add_alias(&stmt, &dbc, stmt_id, row_number, lock_type) };
    }

    // 2. Operation and lock.
    let wire_operation = match set_pos_operation(&stmt, operation) {
        Ok(operation) => operation,
        Err(return_code) => return return_code,
    };
    if let Err(return_code) = set_pos_lock(&stmt, lock_type) {
        return return_code;
    }
    // A `SQL_POSITION` carrying a lock change crosses the wire as a Position
    // request; a plain `SQL_POSITION` stays host-local.
    let wire_operation = match wire_operation {
        None if lock_type != SQL_LOCK_NO_CHANGE => Some(SetPosOperation::Position),
        other => other,
    };

    // 3./4. A forward-only cursor cannot be positioned; a static cursor that
    // has not positioned a rowset (or has run past its end) is 24000.
    if let Err(return_code) = set_pos_check_cursor(&stmt, cursor_type, position) {
        return return_code;
    }

    // 5. RowNumber 0 is multirow SQLSetPos, except SQL_POSITION (HY109).
    if row_number == 0 {
        if operation == SQL_POSITION {
            return match set_pos_check_row_number(&stmt, row_number, None) {
                Err(return_code) => return_code,
                Ok(()) => SQL_ERROR,
            };
        }
        // SAFETY: forwarded from the caller; bound ARD buffers and output
        // arrays are the application's ODBC contract.
        return unsafe {
            bulk::set_pos_multirow(
                &stmt,
                &dbc,
                stmt_id,
                wire_operation.unwrap_or(SetPosOperation::Refresh),
                position,
                lock_type,
            )
        };
    }

    // 6. RowNumber must name an element of the current rowset.
    let (index, absolute) = match set_pos_row_bounds(&stmt, row_number, position) {
        Ok(bounds) => bounds,
        Err(return_code) => return return_code,
    };

    // 7. A target row that was not fetched, was deleted, or lies past the
    // snapshot cannot be positioned for a row operation.
    if let Err(return_code) = set_pos_check_target(&stmt, row_number, wire_operation, absolute) {
        return return_code;
    }

    // 8. Update and delete require an updatable concurrency.
    if let Err(return_code) = set_pos_check_concurrency(&stmt, wire_operation) {
        return return_code;
    }

    // 9. Refresh, update, and delete need the sidecar capability.
    if let Err(return_code) = set_pos_check_capability(&stmt, wire_operation) {
        return return_code;
    }

    if wire_operation.is_none() {
        return set_pos_position(&stmt, absolute);
    }

    // 10. `SQL_UPDATE` sends the bound row values at the target rowset element.
    let operation_code = wire_operation.unwrap_or(SetPosOperation::Position);
    let values = if operation_code == SetPosOperation::Update {
        match collect_update_values(&stmt, index, None) {
            Ok(collection) => {
                if !collection.dae.is_empty() {
                    stmt.begin_data_at_execution(handles::DataAtExecutionState::new_columns(
                        handles::ColumnDaeCompletion::SetPosUpdate {
                            row_number,
                            index,
                            absolute,
                            lock_type,
                        },
                        collection.dae,
                    ));
                    return SQL_NEED_DATA;
                }
                collection.values
            }
            Err(error) => {
                if error.mark_row_error {
                    // SAFETY: the status array is the application's contract.
                    unsafe { write_row_status(&stmt, row_number, SQL_ROW_ERROR) };
                }
                return error.return_code;
            }
        }
    } else {
        Vec::new()
    };
    let target = SetPosTarget {
        row_number,
        index,
        absolute,
        lock_type,
    };
    set_pos_execute(&stmt, &dbc, stmt_id, operation_code, target, &values)
}

/// The target row and lock of one `SQLSetPos` request.
#[derive(Clone, Copy)]
pub(super) struct SetPosTarget {
    pub(super) row_number: SQLSETPOSIROW,
    pub(super) index: usize,
    pub(super) absolute: usize,
    pub(super) lock_type: SQLUSMALLINT,
}

/// Complete a single-row `SQLSetPos(SQL_UPDATE)` column data-at-execution
/// session.
pub(super) fn complete_set_pos_update(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    target: SetPosTarget,
    assembled: &handles::ColumnDaeValues,
) -> SQLRETURN {
    let values = match collect_update_values(stmt, target.index, Some(assembled)) {
        Ok(collection) => collection.values,
        Err(error) => {
            if error.mark_row_error {
                // SAFETY: the status array is the application's contract.
                unsafe { write_row_status(stmt, target.row_number, SQL_ROW_ERROR) };
            }
            return error.return_code;
        }
    };
    set_pos_execute(stmt, dbc, stmt_id, SetPosOperation::Update, target, &values)
}

/// Send one `SetPosRequest` and map its reply onto the target row.
fn set_pos_execute(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    operation_code: SetPosOperation,
    target: SetPosTarget,
    values: &[SetPosValue],
) -> SQLRETURN {
    let env = dbc.env().clone();
    let query_deadline = stmt.attributes().query_timeout();
    let request_values = values.to_vec();
    let reply = env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::SetPos(SetPosRequest {
                connection_id,
                statement_id: WireStmtId::from(stmt_id).get(),
                row_number: target.absolute as u64,
                operation: operation_code as i32,
                lock_type: u32::from(target.lock_type),
                values: request_values,
            })
        },
        query_deadline,
    );

    set_pos_reply(SetPosReply {
        stmt,
        stmt_id,
        env: &env,
        dbc,
        reply,
        operation_code,
        row_number: target.row_number,
        index: target.index,
        absolute: target.absolute,
        values,
    })
}

/// Snapshot the cursor type and positioned rowset for `SQLSetPos`.
fn set_pos_cursor_shape(stmt: &handles::Statement) -> Option<(CursorType, RowsetPosition)> {
    stmt.cursor_shape()
}

/// Report the no-open-cursor error for `SQLSetPos`.
fn set_pos_no_cursor(stmt: &handles::Statement) -> SQLRETURN {
    if stmt.is_executed() {
        stmt.diags().set(
            SqlState::InvalidCursorState,
            0,
            "Invalid cursor state: the statement has no open cursor",
        );
    } else {
        stmt.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: the statement has no open cursor",
        );
    }
    SQL_ERROR
}

/// Map the `SQLSetPos` operation to its wire operation, rejecting unsupported
/// operations.
fn set_pos_operation(
    stmt: &handles::Statement,
    operation: SQLUSMALLINT,
) -> Result<Option<SetPosOperation>, SQLRETURN> {
    match operation {
        SQL_POSITION => Ok(None),
        SQL_REFRESH => Ok(Some(SetPosOperation::Refresh)),
        SQL_UPDATE => Ok(Some(SetPosOperation::Update)),
        SQL_DELETE => Ok(Some(SetPosOperation::Delete)),
        SQL_ADD => {
            stmt.diags().set(
                SqlState::OptionalFeatureNotImplemented,
                0,
                "Optional feature not implemented: SQL_ADD is not supported",
            );
            Err(SQL_ERROR)
        }
        _ => {
            stmt.diags().set(
                SqlState::InvalidAttributeIdentifier,
                0,
                "Invalid attribute or option identifier",
            );
            Err(SQL_ERROR)
        }
    }
}

/// Validate the `SQLSetPos` lock type.
pub(super) fn set_pos_lock(
    stmt: &handles::Statement,
    lock_type: SQLUSMALLINT,
) -> Result<(), SQLRETURN> {
    match lock_type {
        SQL_LOCK_NO_CHANGE => Ok(()),
        SQL_LOCK_EXCLUSIVE | SQL_LOCK_UNLOCK => {
            if stmt.supports_set_pos() {
                Ok(())
            } else {
                stmt.diags().set(
                    SqlState::OptionalFeatureNotImplemented,
                    0,
                    "Optional feature not implemented: row locks are not supported",
                );
                Err(SQL_ERROR)
            }
        }
        _ => {
            stmt.diags().set(
                SqlState::InvalidAttributeIdentifier,
                0,
                "Invalid attribute or option identifier",
            );
            Err(SQL_ERROR)
        }
    }
}

/// Reject a forward-only cursor and a static cursor with no positioned rowset.
fn set_pos_check_cursor(
    stmt: &handles::Statement,
    cursor_type: CursorType,
    position: RowsetPosition,
) -> Result<(), SQLRETURN> {
    match cursor_type {
        CursorType::ForwardOnly => {
            stmt.diags().set(
                SqlState::InvalidCursorPosition,
                0,
                "Invalid cursor position: the cursor is not scrollable",
            );
            Err(SQL_ERROR)
        }
        CursorType::Static => {
            if matches!(
                position,
                RowsetPosition::BeforeStart | RowsetPosition::AfterEnd
            ) {
                stmt.diags().set(
                    SqlState::InvalidCursorState,
                    0,
                    "Invalid cursor state: no rowset is positioned",
                );
                return Err(SQL_ERROR);
            }
            Ok(())
        }
    }
}

/// Reject the deferred bulk form (`RowNumber` 0).
fn set_pos_check_row_number(
    stmt: &handles::Statement,
    row_number: SQLSETPOSIROW,
    wire_operation: Option<SetPosOperation>,
) -> Result<(), SQLRETURN> {
    if row_number != 0 {
        return Ok(());
    }
    if wire_operation.is_none() {
        stmt.diags().set(
            SqlState::InvalidCursorPosition,
            0,
            "Invalid cursor position: SQL_POSITION requires RowNumber 1",
        );
    } else {
        stmt.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: multirow SQLSetPos is not supported",
        );
    }
    Err(SQL_ERROR)
}

/// Resolve the rowset index and absolute row for `RowNumber`.
fn set_pos_row_bounds(
    stmt: &handles::Statement,
    row_number: SQLSETPOSIROW,
    position: RowsetPosition,
) -> Result<(usize, usize), SQLRETURN> {
    let rowset_size = usize::try_from(stmt.effective_ard().array_size())
        .unwrap_or(1)
        .max(1);
    let index = row_number - 1;
    if index >= rowset_size {
        stmt.diags().set(
            SqlState::RowValueOutOfRange,
            0,
            "Row value out of range: RowNumber is beyond the rowset",
        );
        return Err(SQL_ERROR);
    }
    let start = match position {
        RowsetPosition::At(start) => start,
        // Both other positions were rejected above.
        RowsetPosition::BeforeStart | RowsetPosition::AfterEnd => 0,
    };
    Ok((index, start.saturating_add(index)))
}

/// Reject a target row that was not fetched, was deleted, or lies past the
/// snapshot.
fn set_pos_check_target(
    stmt: &handles::Statement,
    row_number: SQLSETPOSIROW,
    wire_operation: Option<SetPosOperation>,
    absolute: usize,
) -> Result<(), SQLRETURN> {
    if wire_operation.is_none() {
        return Ok(());
    }
    // SAFETY: the status array is the application's rowset contract.
    let status = unsafe { read_row_status(stmt, row_number) };
    let positioned = stmt.cursor_contains_row(absolute);
    let deleted = stmt.cursor_row_is_deleted(absolute);
    // A lock-carrying `SQL_POSITION` must target a row buffered in the current
    // rowset, not merely one present in the snapshot.
    let unbuffered_position =
        wire_operation == Some(SetPosOperation::Position) && stmt.cursor_row_at(absolute).is_none();
    if status == Some(SQL_ROW_NOROW)
        || status == Some(SQL_ROW_DELETED)
        || deleted
        || !positioned
        || unbuffered_position
    {
        // SAFETY: write the failing element within the same array.
        unsafe { write_row_status(stmt, row_number, SQL_ROW_ERROR) };
        stmt.diags().set(
            SqlState::InvalidCursorPosition,
            0,
            "Invalid cursor position: the target row is not positioned",
        );
        return Err(SQL_ERROR);
    }
    Ok(())
}

/// Reject update and delete on a read-only cursor.
fn set_pos_check_concurrency(
    stmt: &handles::Statement,
    wire_operation: Option<SetPosOperation>,
) -> Result<(), SQLRETURN> {
    if matches!(
        wire_operation,
        Some(SetPosOperation::Update | SetPosOperation::Delete)
    ) && stmt.attributes().concurrency() == SQL_CONCUR_READ_ONLY
    {
        stmt.diags().set(
            SqlState::InvalidAttributeIdentifier,
            0,
            "Invalid attribute or option identifier: the cursor is read-only",
        );
        return Err(SQL_ERROR);
    }
    Ok(())
}

/// Reject a row operation the sidecar does not support.
fn set_pos_check_capability(
    stmt: &handles::Statement,
    wire_operation: Option<SetPosOperation>,
) -> Result<(), SQLRETURN> {
    if wire_operation.is_some() && !stmt.supports_set_pos() {
        stmt.diags().set(
            SqlState::OptionalFeatureNotImplemented,
            0,
            "Optional feature not implemented: the sidecar does not support SQLSetPos",
        );
        return Err(SQL_ERROR);
    }
    Ok(())
}

/// `SQL_POSITION` is host-local: make the row the cursor's current row.
fn set_pos_position(stmt: &handles::Statement, absolute: usize) -> SQLRETURN {
    match stmt.position_cursor_row(absolute) {
        None => {
            stmt.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: the statement has no open cursor",
            );
            SQL_ERROR
        }
        Some(true) => SQL_SUCCESS,
        Some(false) => {
            stmt.diags().set(
                SqlState::InvalidCursorPosition,
                0,
                "Invalid cursor position: the target row is not buffered",
            );
            SQL_ERROR
        }
    }
}

/// The inputs to [`set_pos_reply`].
struct SetPosReply<'a> {
    stmt: &'a handles::Statement,
    stmt_id: handles::StmtId,
    env: &'a handles::Environment,
    dbc: &'a handles::Connection,
    reply: Result<response::Body, crate::error::IpcError>,
    operation_code: SetPosOperation,
    row_number: SQLSETPOSIROW,
    index: usize,
    absolute: usize,
    values: &'a [SetPosValue],
}

/// Map the `SQLSetPos` reply and write the target row's status.
fn set_pos_reply(reply: SetPosReply<'_>) -> SQLRETURN {
    let SetPosReply {
        stmt,
        stmt_id,
        env,
        dbc,
        reply,
        operation_code,
        row_number,
        index,
        absolute,
        values,
    } = reply;
    match reply {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            let return_code = handle_operation(stmt.diags(), &operation);
            let mut result_code = return_code;
            if operation_code == SetPosOperation::Position {
                // A lock-carrying SQL_POSITION positions the cursor and never
                // writes the row status array.
                let position_code = set_pos_position(stmt, absolute);
                if position_code != SQL_SUCCESS {
                    return position_code;
                }
                return result_code;
            }
            if operation_code == SetPosOperation::Refresh {
                let page = operation.page.unwrap_or_default();
                let Some(row) = page.rows.first().cloned() else {
                    // SAFETY: the status array is the application's contract.
                    unsafe { write_row_status(stmt, row_number, SQL_ROW_ERROR) };
                    stmt.diags().set(
                        SqlState::GeneralError,
                        0,
                        "The sidecar returned no row for SQLSetPos refresh",
                    );
                    return SQL_ERROR;
                };
                // SAFETY: the bound ARD buffers are the application's
                // SQLBindCol contract.
                let refresh_code =
                    unsafe { set_pos_refresh_row(stmt, row_number, index, absolute, row) };
                if refresh_code == SQL_ERROR {
                    return SQL_ERROR;
                }
                if refresh_code == SQL_SUCCESS_WITH_INFO {
                    result_code = SQL_SUCCESS_WITH_INFO;
                }
                stmt.clear_cursor_row_updated(absolute);
            }
            if operation_code == SetPosOperation::Update {
                // SAFETY: the statement's cursor is open and the bound ARD
                // buffers are the application's SQLBindCol contract.
                let update_code =
                    unsafe { set_pos_update_row(stmt, env, dbc, stmt_id, absolute, values) };
                if !matches!(update_code, SQL_SUCCESS | SQL_SUCCESS_WITH_INFO) {
                    // SAFETY: the status array is the application's contract.
                    unsafe { write_row_status(stmt, row_number, SQL_ROW_ERROR) };
                    return SQL_ERROR;
                }
                if update_code == SQL_SUCCESS_WITH_INFO {
                    result_code = SQL_SUCCESS_WITH_INFO;
                }
                stmt.mark_cursor_row_updated(absolute);
            }
            let status = match operation_code {
                SetPosOperation::Update => SQL_ROW_UPDATED,
                SetPosOperation::Delete => SQL_ROW_DELETED,
                _ => SQL_ROW_SUCCESS,
            };
            // SAFETY: the status array is the application's contract.
            unsafe { write_row_status(stmt, row_number, status) };
            if operation_code == SetPosOperation::Delete {
                stmt.mark_cursor_row_deleted(absolute);
            }
            result_code
        }
        Ok(response::Body::Operation(operation)) => {
            // SAFETY: the status array is the application's contract.
            unsafe { write_row_status(stmt, row_number, SQL_ROW_ERROR) };
            handle_statement_operation(stmt, &operation)
        }
        Ok(_) => {
            // SAFETY: the status array is the application's contract.
            unsafe { write_row_status(stmt, row_number, SQL_ROW_ERROR) };
            stmt.diags()
                .unexpected_reply(SqlState::GeneralError, "SQLSetPos");
            SQL_ERROR
        }
        Err(error) => {
            // SAFETY: the status array is the application's contract.
            unsafe { write_row_status(stmt, row_number, SQL_ROW_ERROR) };
            finish_dbc(
                stmt.diags(),
                env,
                dbc,
                Err(request_failure(
                    error,
                    SqlState::TimeoutExpired,
                    SqlState::CommunicationLinkFailure,
                    "",
                )),
            )
        }
    }
}

/// Write a refreshed row into the bound buffers and make it the cursor's
/// current row.
///
/// # Safety
///
/// The bound ARD buffers are the application's SQLBindCol contract.
unsafe fn set_pos_refresh_row(
    stmt: &handles::Statement,
    row_number: SQLSETPOSIROW,
    index: usize,
    absolute: usize,
    row: Row,
) -> SQLRETURN {
    let ard = stmt.effective_ard();
    let bindings = ard.bound_columns();
    // A record-0 pointer stored while bookmarks were off is not an active
    // fetch binding (ADR 0010 decision 14).
    let bookmark_binding = ard.bookmark_binding(stmt.attributes().bookmark_mode());
    let bind_type = ard.bind_type();
    let retrieve_data = stmt.attributes().retrieve_data();
    let bind_offset = if !retrieve_data || bindings.is_empty() {
        0
    } else {
        // SAFETY: in row-wise mode the application owns the offset cell and
        // the reference makes the resulting addresses its responsibility.
        unsafe { result_set::bind_offset(bind_type, ard.bind_offset_ptr()) }
    };
    let mut result_code = SQL_SUCCESS;
    if retrieve_data {
        let cursor = CursorGuard::take(stmt);
        let Some(result_set) = cursor.as_ref() else {
            stmt.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: the statement has no open cursor",
            );
            return SQL_ERROR;
        };
        let row_diags = DiagSink::new();
        // SAFETY: forwarded from the caller.
        let outcome = unsafe {
            write_row(
                stmt,
                result_set,
                &row,
                &bindings,
                BoundRowLayout {
                    bind_type,
                    offset: bind_offset,
                    row_index: index,
                    bookmark: bookmark_binding,
                    ard: Some(&ard),
                },
                false,
                &row_diags,
            )
        };
        match outcome {
            BoundRow::FunctionError => {
                // SAFETY: the status array is the application's.
                unsafe { write_row_status(stmt, row_number, SQL_ROW_ERROR) };
                return SQL_ERROR;
            }
            BoundRow::Row(RowOutcome::Error) => {
                // SAFETY: the status array is the application's.
                unsafe { write_row_status(stmt, row_number, SQL_ROW_ERROR) };
                return SQL_ERROR;
            }
            BoundRow::Row(RowOutcome::SuccessWithInfo) => {
                result_code = SQL_SUCCESS_WITH_INFO;
            }
            BoundRow::Row(RowOutcome::Success) => {}
        }
    }
    // The refreshed row becomes the cursor's current row and replaces the
    // buffered page slot when the page covers it, so a following
    // `SQL_POSITION` does not revert to the pre-refresh row.
    stmt.replace_cursor_rowset_row(row, absolute);
    result_code
}

/// Apply a successful `SQL_UPDATE` to the cursor: merge the updated cells into
/// the buffered row at `absolute` and make that row the cursor's current row,
/// so a following `SQLGetData` reads the new value without `SQL_REFRESH`
/// (ADR 0010 decision 13).
///
/// The host keeps only one page (ADR 0010 decision 9), so a target row of a
/// block rowset that spans sidecar pages may be outside the buffered page and
/// not the current row. In that case the mutated row is fetched with the
/// existing `set_pos` REFRESH operation for the target absolute row; the
/// cursor is not held across the round trip, and the application's bound
/// buffers are left alone (they already hold the values it supplied for the
/// UPDATE). A follow-up failure maps like any other `set_pos` reply: a
/// `NoData` reply (the target row left the snapshot) is `HY109`, an operation
/// error goes through `handle_statement_operation`/`handle_operation`, and a
/// transport or timeout failure goes through `request_failure`/`finish_dbc`;
/// the caller marks the row status `SQL_ROW_ERROR` and returns `SQL_ERROR`.
///
/// # Safety
///
/// The statement's cursor is open and the bound buffers were validated by
/// [`collect_update_values`].
unsafe fn set_pos_update_row(
    stmt: &handles::Statement,
    env: &handles::Environment,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    absolute: usize,
    values: &[SetPosValue],
) -> SQLRETURN {
    {
        let mut cursor = CursorGuard::take(stmt);
        let Some(result_set) = cursor.as_mut() else {
            // Defensive: `set_pos` validated the open cursor before the round trip.
            stmt.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: the statement has no open cursor",
            );
            return SQL_ERROR;
        };
        if let Some(mut row) = result_set.cursor.row_at(absolute) {
            for value in values {
                // `collect_update_values` validated the column range and always
                // supplies a cell; the lookups keep this defensive.
                if let Some(cell) = value.value.clone()
                    && let Some(slot) = (value.column as usize)
                        .checked_sub(1)
                        .and_then(|index| row.cells.get_mut(index))
                {
                    *slot = cell;
                }
            }
            result_set.cursor.replace_rowset_row(row, absolute);
            return SQL_SUCCESS;
        }
    }

    // The target row is outside the buffered page and is not the current row.
    // Obtain the mutated row through the existing `set_pos` REFRESH operation
    // for the target absolute row, with the cursor released across the trip.
    let query_deadline = stmt.attributes().query_timeout();
    let reply = env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::SetPos(SetPosRequest {
                connection_id,
                statement_id: WireStmtId::from(stmt_id).get(),
                row_number: absolute as u64,
                operation: SetPosOperation::Refresh as i32,
                lock_type: u32::from(SQL_LOCK_NO_CHANGE),
                values: Vec::new(),
            })
        },
        query_deadline,
    );
    match reply {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            let return_code = handle_operation(stmt.diags(), &operation);
            let page = operation.page.unwrap_or_default();
            let Some(row) = page.rows.first().cloned() else {
                stmt.diags().set(
                    SqlState::GeneralError,
                    0,
                    "The sidecar returned no row for SQLSetPos update refresh",
                );
                return SQL_ERROR;
            };
            let mut cursor = CursorGuard::take(stmt);
            let Some(result_set) = cursor.as_mut() else {
                stmt.diags().set(
                    SqlState::FunctionSequenceError,
                    0,
                    "Function sequence error: the statement has no open cursor",
                );
                return SQL_ERROR;
            };
            // Do not rewrite the bound buffers: they already hold the updated
            // values. Only the cursor's current row is replaced.
            result_set.cursor.replace_rowset_row(row, absolute);
            return_code
        }
        Ok(response::Body::Operation(operation)) => {
            if operation_status(&operation) == OperationStatus::NoData {
                stmt.diags().set(
                    SqlState::InvalidCursorPosition,
                    0,
                    "Invalid cursor position: the target row is no longer in the snapshot",
                );
                SQL_ERROR
            } else {
                handle_statement_operation(stmt, &operation)
            }
        }
        Ok(_) => {
            stmt.diags()
                .unexpected_reply(SqlState::GeneralError, "SQLSetPos");
            SQL_ERROR
        }
        Err(error) => finish_dbc(
            stmt.diags(),
            env,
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

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
/// `SQLSetPos`: position, refresh, update, or delete one row of a static
/// snapshot cursor (ADR 0010 decision 13). ANSI only; it carries no text.
pub unsafe extern "system" fn SQLSetPos(
    statement_handle: SQLHSTMT,
    row_number: SQLSETPOSIROW,
    operation: SQLUSMALLINT,
    lock_type: SQLUSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLSetPos",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller; the call has no output buffers and
                // the bound ARD buffers are the application's ODBC contract.
                unsafe { set_pos(statement_handle, row_number, operation, lock_type) }
            })
        },
        move || format!("row_number={row_number} operation={operation} lock_type={lock_type}"),
    )
}

/// Returns a statement's reusable per-fetch buffers when the fetch returns,
/// including on an early return, so a later fetch reuses the allocations.
struct FetchScratchGuard<'a> {
    statement: &'a handles::Statement,
    scratch: result_set::FetchScratch,
}

impl<'a> FetchScratchGuard<'a> {
    fn new(statement: &'a handles::Statement) -> Self {
        Self {
            statement,
            scratch: statement.take_fetch_scratch(),
        }
    }
}

impl std::ops::Deref for FetchScratchGuard<'_> {
    type Target = result_set::FetchScratch;

    fn deref(&self) -> &Self::Target {
        &self.scratch
    }
}

impl std::ops::DerefMut for FetchScratchGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.scratch
    }
}

impl Drop for FetchScratchGuard<'_> {
    fn drop(&mut self) {
        self.statement
            .restore_fetch_scratch(std::mem::take(&mut self.scratch));
    }
}

/// Holds the statement's open cursor out of the statement state for the
/// duration of an operation, returning it on drop so no state lock is held
/// across I/O.
pub(super) struct CursorGuard<'a> {
    statement: &'a handles::Statement,
    cursor: Option<ResultSet>,
    generation: u64,
}

impl<'a> CursorGuard<'a> {
    pub(super) fn take(statement: &'a handles::Statement) -> Self {
        let (cursor, generation) = statement.take_cursor();
        Self {
            statement,
            cursor,
            generation,
        }
    }
}

impl std::ops::Deref for CursorGuard<'_> {
    type Target = Option<ResultSet>;

    fn deref(&self) -> &Self::Target {
        &self.cursor
    }
}

impl std::ops::DerefMut for CursorGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.cursor
    }
}

impl Drop for CursorGuard<'_> {
    fn drop(&mut self) {
        self.statement
            .restore_cursor(self.cursor.take(), self.generation);
    }
}

/// The forward-only positioning path: consume the next rowset from the
/// sequential page model. `SQLFetch` and `SQLFetchScroll(SQL_FETCH_NEXT)` share
/// this through [`fetch_rowset`].
unsafe fn fetch_forward_only(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    plan: &FetchPlan<'_>,
) -> SQLRETURN {
    // A disconnected connection has no live statement handles; the same
    // condition SQLDisconnect leaves behind after invalidating them.
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }

    // Consume up to `rowset_size` rows, writing each row into the
    // application's bound buffers as it is consumed. Only the rowset's
    // first row is retained for `SQLGetData`; the rowset itself is never
    // buffered as owned rows (ADR 0010 decision 9). A page is requested
    // only while the rowset still needs rows and the buffered page reports
    // more; the result lock is released before each sidecar round trip.
    let mut scratch = FetchScratchGuard::new(stmt);
    let row_diags = DiagSink::new();
    let mut cursor = CursorGuard::take(stmt);
    let mut first_row: Option<Arc<Row>> = None;
    let mut first_number = 0usize;
    // A warning carried by a successful page reply is posted by
    // `handle_operation`; it survives the row writes below and only
    // upgrades an otherwise successful rowset outcome.
    let mut fetch_return = SQL_SUCCESS;
    loop {
        {
            let Some(result_set) = cursor.as_mut() else {
                stmt.diags().set(
                    SqlState::FunctionSequenceError,
                    0,
                    "Function sequence error: the statement has no open cursor",
                );
                return SQL_ERROR;
            };
            // SAFETY: the application guarantees every bound target is
            // writable for the size its C type selects; SQLBindCol validated
            // the binding.
            if let Err(return_code) = unsafe {
                write_forward_rows(
                    stmt,
                    result_set,
                    plan,
                    &mut scratch,
                    &mut first_row,
                    &mut first_number,
                    &row_diags,
                )
            } {
                return return_code;
            }
        }

        let next_start_row = {
            let Some(result_set) = cursor.as_mut() else {
                stmt.diags().set(
                    SqlState::FunctionSequenceError,
                    0,
                    "Function sequence error: the statement has no open cursor",
                );
                return SQL_ERROR;
            };
            let next_start_row = result_set.cursor.needs_page(
                CursorType::ForwardOnly,
                0,
                scratch.outcomes.len(),
                plan.rowset_size,
            );
            if next_start_row.is_some() {
                // Drop the consumed forward-only rows before the sidecar round
                // trip so the old page buffer is not held alongside the new one.
                result_set.cursor.release_consumed_page();
            }
            next_start_row
        };
        let Some(next_start_row) = next_start_row else {
            break;
        };

        let env = dbc.env().clone();
        let forward_page = match request_forward_page(stmt, &env, dbc, stmt_id, next_start_row) {
            Ok(result) => result,
            Err(return_code) => return return_code,
        };
        let page = forward_page.page;
        if forward_page.return_code == SQL_SUCCESS_WITH_INFO {
            fetch_return = SQL_SUCCESS_WITH_INFO;
        }

        let Some(result_set) = cursor.as_mut() else {
            stmt.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: the statement has no open cursor",
            );
            return SQL_ERROR;
        };
        match absorb_forward_page(stmt, result_set, &env, page, next_start_row) {
            Ok(true) => {}
            Ok(false) => break,
            Err(return_code) => return return_code,
        }
    }

    // A fetch whose first row is past the end is SQL_NO_DATA; the status
    // array is left untouched and the rows-fetched buffer is set to 0.
    if scratch.outcomes.is_empty() {
        return fetch_no_data(stmt, plan);
    }

    // The current row becomes the first row of the new rowset, not the last
    // one written.
    if let Some(first) = first_row {
        let Some(result_set) = cursor.as_mut() else {
            stmt.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: the statement has no open cursor",
            );
            return SQL_ERROR;
        };
        result_set
            .cursor
            .install_rowset_current_shared(first, first_number);
        if matches!(scratch.outcomes.first(), Some(RowOutcome::Error)) {
            result_set.cursor.mark_current_invalid();
        }
    }

    // SAFETY: the application supplied the rowset output buffers.
    unsafe { write_fetch_outputs(plan, &mut scratch) };

    let mut return_code = rowset_return_code(&scratch.outcomes, plan.extended);
    // A sidecar warning on the page reply is not lost when every bound row
    // converted cleanly; an error or richer warning still wins.
    if return_code == SQL_SUCCESS {
        return_code = fetch_return;
    }
    stmt.diags().record_return(return_code);
    return_code
}

/// Consume forward-only rows into the bound buffers until the rowset is full
/// or the buffered page is exhausted.
///
/// # Safety
///
/// The application guarantees every bound target is writable for the size its
/// C type selects; SQLBindCol validated the binding.
unsafe fn write_forward_rows(
    stmt: &handles::Statement,
    result_set: &mut ResultSet,
    plan: &FetchPlan<'_>,
    scratch: &mut FetchScratchGuard<'_>,
    first_row: &mut Option<Arc<Row>>,
    first_number: &mut usize,
    row_diags: &DiagSink,
) -> Result<(), SQLRETURN> {
    while scratch.outcomes.len() < plan.rowset_size {
        match result_set
            .cursor
            .next_rowset(CursorType::ForwardOnly, 0, scratch.outcomes.len())
        {
            RowsetStep::Row { row, number, index } => {
                let row = match row {
                    RowSource::Owned(row) => row,
                    RowSource::Buffered(page_index) => {
                        let Some(buffered) = result_set.cursor.buffered_row(page_index) else {
                            return Err(SQL_ERROR);
                        };
                        Arc::new(buffered.clone())
                    }
                };
                if index == 0 {
                    *first_number = number;
                }
                // `SQL_RD_OFF` consumes the row without touching the bound
                // buffers (or the bind-offset cell).
                let outcome = if plan.retrieve_data {
                    // SAFETY: forwarded from the caller.
                    unsafe {
                        write_row(
                            stmt,
                            result_set,
                            &row,
                            &plan.bindings,
                            plan.bound_layout(index),
                            plan.extended,
                            row_diags,
                        )
                    }
                } else {
                    BoundRow::Row(RowOutcome::Success)
                };
                match outcome {
                    BoundRow::Row(outcome) => {
                        if first_row.is_none() {
                            *first_row = Some(row);
                        }
                        scratch.marks.push(None);
                        scratch.outcomes.push(outcome);
                    }
                    BoundRow::FunctionError => {
                        result_set.cursor.install_rowset_current_shared(row, number);
                        result_set.cursor.mark_current_invalid();
                        return Err(SQL_ERROR);
                    }
                }
            }
            RowsetStep::NeedPage { .. } | RowsetStep::Done => break,
        }
    }
    Ok(())
}

/// Absorb one forward-only page into the cursor.
fn absorb_forward_page(
    stmt: &handles::Statement,
    result_set: &mut ResultSet,
    env: &handles::Environment,
    mut page: Page,
    next_start_row: u64,
) -> Result<bool, SQLRETURN> {
    // An empty page ends the rowset even if the sidecar claimed more:
    // otherwise the next advance would report `More` again and the
    // page loop would never terminate. The rows collected so far (or
    // none) are handled below.
    if result_set.catalog_map {
        let column_names: Vec<&str> = result_set.column_names().collect();
        map_catalog_page(env, &column_names, &mut page);
    }
    match result_set
        .cursor
        .absorb(page, result_set.cursor_type, next_start_row as usize)
    {
        Ok(absorbed) => Ok(absorbed),
        Err(error) => {
            stmt.diags().set(
                SqlState::GeneralError,
                0,
                format!("Malformed static cursor page: {}", error.message),
            );
            Err(SQL_ERROR)
        }
    }
}

/// A forward-only page and the return code its operation reply produced.
struct ForwardPage {
    page: Page,
    return_code: SQLRETURN,
}

/// Request the next forward-only page from the sidecar.
fn request_forward_page(
    stmt: &handles::Statement,
    env: &handles::Environment,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    start_row: u64,
) -> Result<ForwardPage, SQLRETURN> {
    let query_deadline = stmt.attributes().query_timeout();
    match env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::Fetch(FetchRequest {
                connection_id,
                statement_id: WireStmtId::from(stmt_id).get(),
                // The host drives bulk reads with a bounded page size.
                max_rows: stmt.page_rows(),
                max_bytes: HOST_PAGE_BYTES,
                start_row,
                bookmark: 0,
                bookmark_offset: 0,
            })
        },
        query_deadline,
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            let page_return = handle_operation(stmt.diags(), &operation);
            match operation.page {
                Some(page) => Ok(ForwardPage {
                    page,
                    return_code: page_return,
                }),
                None => {
                    stmt.diags().set(
                        SqlState::GeneralError,
                        0,
                        "The sidecar returned no page for fetch",
                    );
                    Err(SQL_ERROR)
                }
            }
        }
        Ok(response::Body::Operation(operation)) => {
            Err(handle_statement_operation(stmt, &operation))
        }
        Ok(_) => {
            stmt.diags()
                .unexpected_reply(SqlState::GeneralError, "fetch");
            Err(SQL_ERROR)
        }
        Err(error) => Err(finish_dbc(
            stmt.diags(),
            env,
            dbc,
            Err(request_failure(
                error,
                SqlState::TimeoutExpired,
                SqlState::CommunicationLinkFailure,
                "",
            )),
        )),
    }
}

/// Request one static-snapshot page from the sidecar.
fn request_static_page(
    stmt: &handles::Statement,
    env: &handles::Environment,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    start_row: u64,
    bookmark: u64,
    bookmark_offset: i64,
) -> Result<Page, SQLRETURN> {
    let query_deadline = stmt.attributes().query_timeout();
    match env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::Fetch(FetchRequest {
                connection_id,
                statement_id: WireStmtId::from(stmt_id).get(),
                max_rows: stmt.page_rows(),
                max_bytes: HOST_PAGE_BYTES,
                start_row,
                bookmark,
                bookmark_offset,
            })
        },
        query_deadline,
    ) {
        Ok(response::Body::Operation(operation)) if operation.success => match operation.page {
            Some(page) => Ok(page),
            None => {
                stmt.diags().set(
                    SqlState::GeneralError,
                    0,
                    "The sidecar returned no page for fetch",
                );
                Err(SQL_ERROR)
            }
        },
        Ok(response::Body::Operation(operation)) => {
            Err(handle_statement_operation(stmt, &operation))
        }
        Ok(_) => {
            stmt.diags()
                .unexpected_reply(SqlState::GeneralError, "fetch");
            Err(SQL_ERROR)
        }
        Err(error) => Err(finish_dbc(
            stmt.diags(),
            env,
            dbc,
            Err(request_failure(
                error,
                SqlState::TimeoutExpired,
                SqlState::CommunicationLinkFailure,
                "",
            )),
        )),
    }
}

/// Write the rowset's status array and rows-fetched count into the
/// application's buffers.
///
/// # Safety
///
/// A non-zero status pointer must address a `SQLUSMALLINT` array with at least
/// `rowset_size` elements, and a non-zero rows-fetched pointer must be writable
/// for a `SQLULEN`.
unsafe fn write_fetch_outputs(plan: &FetchPlan<'_>, scratch: &mut FetchScratchGuard<'_>) {
    if plan.status_pointer != 0 {
        let result_set::FetchScratch {
            outcomes,
            statuses,
            marks,
        } = &mut **scratch;
        result_set::fill_rowset_statuses(
            outcomes,
            marks,
            plan.rowset_size,
            plan.extended,
            statuses,
        );
        // SAFETY: the application supplied a SQLUSMALLINT array with at least
        // `rowset_size` elements.
        unsafe {
            std::ptr::copy_nonoverlapping(
                scratch.statuses.as_ptr(),
                plan.status_pointer as *mut SQLUSMALLINT,
                scratch.statuses.len(),
            );
        }
    }
    if plan.rows_fetched_pointer != 0 {
        // SAFETY: the application supplied a writable SQLULEN.
        unsafe { *(plan.rows_fetched_pointer as *mut SQLULEN) = scratch.outcomes.len() as SQLULEN };
    }
}

/// Record `SQL_NO_DATA` for a fetch that produced no rows, writing 0 to the
/// rows-fetched buffer.
fn fetch_no_data(stmt: &handles::Statement, plan: &FetchPlan<'_>) -> SQLRETURN {
    if plan.rows_fetched_pointer != 0 {
        // SAFETY: the application supplied a writable SQLULEN.
        unsafe { *(plan.rows_fetched_pointer as *mut SQLULEN) = 0 };
    }
    stmt.diags().record_return(SQL_NO_DATA);
    SQL_NO_DATA
}

/// `SQLFetch`: `SQLFetchScroll(SQL_FETCH_NEXT)` for an open cursor.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLFetch(statement_handle: SQLHSTMT) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLFetch",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    fetch_rowset(statement_handle, SQL_FETCH_NEXT, 0, FetchContract::Standard)
                }
            })
        },
        String::new,
    )
}

/// `SQLFetchScroll`: position the cursor at a rowset selected by
/// `FetchOrientation`/`FetchOffset` and fetch it (ADR 0010 decision 6).
///
/// The host resolves the reference's orientation rules; the sidecar only slices
/// its static snapshot by absolute row. A non-NEXT orientation on a
/// forward-only or non-scrollable cursor, `SQL_FETCH_BOOKMARK` with bookmarks
/// off, `SQL_FETCH_RESUME`, and any undefined orientation are `HY106`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLFetchScroll(
    statement_handle: SQLHSTMT,
    fetch_orientation: SQLSMALLINT,
    fetch_offset: SQLLEN,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLFetchScroll",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    fetch_rowset(
                        statement_handle,
                        fetch_orientation,
                        fetch_offset,
                        FetchContract::Standard,
                    )
                }
            })
        },
        move || format!("fetch_orientation={fetch_orientation} fetch_offset={fetch_offset}"),
    )
}

/// `SQLExtendedFetch`: the ODBC 2.x rowset fetch (ADR 0010 decision 7).
///
/// It shares `SQLFetchScroll`'s positioning engine but returns the row count in
/// `RowCountPtr`, the row statuses in `RowStatusArray`, ignores
/// `SQL_ATTR_ROW_BIND_OFFSET_PTR`, and applies the 2.x error-handling rules. It
/// cannot be mixed with `SQLFetch`/`SQLFetchScroll` on the same cursor.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLExtendedFetch(
    statement_handle: SQLHSTMT,
    fetch_orientation: SQLUSMALLINT,
    fetch_offset: SQLLEN,
    row_count: *mut SQLULEN,
    row_status_array: *mut SQLUSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLExtendedFetch",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    fetch_rowset(
                        statement_handle,
                        fetch_orientation as SQLSMALLINT,
                        fetch_offset,
                        FetchContract::Extended {
                            row_count: row_count as usize,
                            row_status: row_status_array as usize,
                        },
                    )
                }
            })
        },
        move || {
            format!(
                "fetch_orientation={fetch_orientation} fetch_offset={fetch_offset} row_count={} row_status_array={}",
                crate::odbc::ffi::trace::pointer(row_count),
                crate::odbc::ffi::trace::pointer(row_status_array),
            )
        },
    )
}

/// Shared validation and dispatch for `SQLFetch`, `SQLFetchScroll`, and
/// `SQLExtendedFetch`.
#[allow(clippy::too_many_lines)]
unsafe fn fetch_rowset(
    statement_handle: SQLHSTMT,
    orientation_code: SQLSMALLINT,
    offset: SQLLEN,
    contract: FetchContract,
) -> SQLRETURN {
    let Ok(StmtCtx { stmt_id, stmt, dbc }) = StmtCtx::resolve_connected(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    clear_statement_diags(&stmt);
    if let Some(return_code) = active_phase_gate(&stmt) {
        return return_code;
    }

    // A statement that has not executed is HY010. An executed statement
    // without a result set (a successful non-query) is 24000, per the
    // reference's invalid-cursor-state row.
    let (cursor_open, cursor_type, fetch_mode, bookmark_mode) = match stmt.cursor_summary() {
        Some((cursor_type, fetch_mode, bookmark_mode)) => {
            (true, cursor_type, fetch_mode, bookmark_mode)
        }
        None => (
            false,
            CursorType::ForwardOnly,
            FetchMode::None,
            result_set::BookmarkMode::Off,
        ),
    };
    if !cursor_open {
        if stmt.row_count().is_some() {
            stmt.diags().set(
                SqlState::InvalidCursorState,
                0,
                "Invalid cursor state: the statement has no result set",
            );
        } else {
            stmt.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: the statement has no open cursor",
            );
        }
        return SQL_ERROR;
    }

    // `SQLExtendedFetch` cannot be mixed with `SQLFetch`/`SQLFetchScroll` on
    // the same cursor until it is closed (ADR 0010 decision 7).
    let mixed = match fetch_mode {
        FetchMode::None => false,
        FetchMode::Extended => !contract.is_extended(),
        FetchMode::Standard => contract.is_extended(),
    };
    if mixed {
        stmt.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: the fetch entrypoints cannot be mixed",
        );
        return SQL_ERROR;
    }

    // The fetch family is recorded on the first call regardless of outcome:
    // once either family has been called on this cursor, the other family is
    // HY010 until SQLFreeStmt(SQL_CLOSE) closes the cursor, even when the
    // first call failed validation or the fetch itself.
    let mode = if contract.is_extended() {
        FetchMode::Extended
    } else {
        FetchMode::Standard
    };
    stmt.set_fetch_mode(mode);

    let orientation = match orientation_code {
        SQL_FETCH_NEXT => FetchOrientation::Next,
        SQL_FETCH_PRIOR => FetchOrientation::Prior,
        SQL_FETCH_FIRST => FetchOrientation::First,
        SQL_FETCH_LAST => FetchOrientation::Last,
        SQL_FETCH_ABSOLUTE => FetchOrientation::Absolute(offset),
        SQL_FETCH_RELATIVE => FetchOrientation::Relative(offset),
        SQL_FETCH_BOOKMARK => {
            // The orientation gate precedes the bookmark read: a forward-only
            // cursor or bookmarks off is HY106 whatever the pointer holds
            // (ADR 0010 decision 12).
            if cursor_type == CursorType::ForwardOnly
                || bookmark_mode == result_set::BookmarkMode::Off
            {
                stmt.diags().set(
                    SqlState::FetchTypeOutOfRange,
                    0,
                    "Fetch type out of range: SQL_FETCH_BOOKMARK requires a static cursor with bookmarks",
                );
                return SQL_ERROR;
            }
            let bookmark = if contract.is_extended() {
                // `SQLExtendedFetch` takes the fixed bookmark by value in
                // FetchOffset; a non-positive value is invalid.
                match u64::try_from(offset) {
                    Ok(value) if value > 0 => value,
                    _ => {
                        stmt.diags().set(
                            SqlState::InvalidBookmarkValue,
                            0,
                            "Invalid bookmark value",
                        );
                        return SQL_ERROR;
                    }
                }
            } else {
                let pointer = stmt.attributes().fetch_bookmark_ptr();
                if pointer == 0 {
                    stmt.diags().set(
                        SqlState::InvalidBookmarkValue,
                        0,
                        "Invalid bookmark value: the bookmark pointer is null",
                    );
                    return SQL_ERROR;
                }
                match bookmark_mode {
                    result_set::BookmarkMode::Variable => {
                        // SAFETY: `SQL_ATTR_FETCH_BOOKMARK_PTR` names an
                        // application-owned 8-byte bookmark cell.
                        unsafe { (pointer as *const u64).read_unaligned() }
                    }
                    result_set::BookmarkMode::Fixed => {
                        // SAFETY: a fixed bookmark is a 4-byte SQL_C_BOOKMARK
                        // cell owned by the application.
                        unsafe { u64::from((pointer as *const u32).read_unaligned()) }
                    }
                    result_set::BookmarkMode::Off => unreachable!(),
                }
            };
            let valid = stmt.cursor_contains_bookmark(bookmark);
            if !valid {
                stmt.diags()
                    .set(SqlState::InvalidBookmarkValue, 0, "Invalid bookmark value");
                return SQL_ERROR;
            }
            let bookmark_offset = if contract.is_extended() {
                0
            } else {
                offset as i64
            };
            FetchOrientation::Bookmark {
                bookmark,
                offset: bookmark_offset,
            }
        }
        _ => {
            stmt.diags().set(
                SqlState::FetchTypeOutOfRange,
                0,
                "Fetch type out of range: the orientation is invalid",
            );
            return SQL_ERROR;
        }
    };
    if cursor_type == CursorType::ForwardOnly && orientation != FetchOrientation::Next {
        stmt.diags().set(
            SqlState::FetchTypeOutOfRange,
            0,
            "Fetch type out of range: the cursor is not scrollable",
        );
        return SQL_ERROR;
    }

    let plan = FetchPlan::new(&stmt, contract);
    let bound_columns = plan.bindings.len() + usize::from(plan.bookmark_binding.is_some());
    stmt.diags()
        .set_record_cap(crate::odbc::diag::fetch_record_cap(
            plan.rowset_size,
            bound_columns,
        ));
    // A fetch that reaches the cursor clears the undefined-position marker
    // even when it returns SQL_NO_DATA (ADR 0040).
    stmt.clear_bulk_position_undefined();
    if !contract.is_extended()
        && crate::odbc::async_exec::should_start(&stmt, &dbc)
        && match cursor_type {
            CursorType::ForwardOnly => stmt.forward_fetch_needs_page(plan.rowset_size),
            CursorType::Static => stmt.static_fetch_needs_page(orientation, plan.rowset_size),
        }
    {
        let handle_bits = statement_handle as usize;
        let function = crate::odbc::async_exec::current_function()
            .unwrap_or(crate::odbc::async_exec::EntryFunction::SqlFetch);
        return crate::odbc::async_exec::start_worker(&stmt, function, move || {
            // SAFETY: the handle and arguments forwarded from the caller are
            // unchanged for the duration of the call.
            unsafe { fetch_rowset(handle_bits as SQLHSTMT, orientation_code, offset, contract) }
        });
    }
    if cursor_type == CursorType::Static {
        // SAFETY: the statement, connection, and environment are live.
        unsafe { fetch_static(&stmt, &dbc, stmt_id, orientation, &plan) }
    } else {
        // SAFETY: the statement, connection, and environment are live.
        unsafe { fetch_forward_only(&stmt, &dbc, stmt_id, &plan) }
    }
}

/// The scrollable (static snapshot) fetch path (ADR 0010 decisions 3-5).
unsafe fn fetch_static(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    orientation: FetchOrientation,
    plan: &FetchPlan<'_>,
) -> SQLRETURN {
    // Resolve the new rowset start from the positioned state.
    let bookmark_request = match orientation {
        FetchOrientation::Bookmark { bookmark, offset } => Some((bookmark, offset)),
        _ => None,
    };
    let mut cursor = CursorGuard::take(stmt);
    let outcome = {
        let Some(result_set) = cursor.as_ref() else {
            stmt.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: the statement has no open cursor",
            );
            return SQL_ERROR;
        };
        result_set::resolve_orientation(
            orientation,
            result_set.cursor.position(),
            result_set.cursor.previous_rowset_size(),
            plan.rowset_size,
            result_set.cursor.last_result_row(),
        )
    };

    let (start, overlap_start) = match outcome {
        result_set::OrientationOutcome::Start {
            start,
            overlap_start,
        } => (start, overlap_start),
        result_set::OrientationOutcome::BeforeStart => {
            if let Some(result_set) = cursor.as_mut() {
                result_set.cursor.set_position(RowsetPosition::BeforeStart);
                result_set.cursor.clear_current();
            }
            return fetch_no_data(stmt, plan);
        }
        result_set::OrientationOutcome::AfterEnd => {
            if let Some(result_set) = cursor.as_mut() {
                result_set.cursor.set_position(RowsetPosition::AfterEnd);
                result_set.cursor.clear_current();
            }
            return fetch_no_data(stmt, plan);
        }
    };

    // Serve one page at a time starting at the resolved row, writing each row
    // into the application's bound buffers as it arrives. A host-built catalog
    // is already entirely in the buffered page; a sidecar snapshot is requested
    // by absolute row. Only the rowset's first row is retained for `SQLGetData`
    // (ADR 0010 decision 9). The result lock is released before every request.
    //
    // A host-local result set never sent its rows to the sidecar, so it never
    // receives a `FetchRequest`; every orientation is served from the page.
    let host_local = cursor
        .as_ref()
        .is_some_and(|result_set| result_set.host_local);
    let mut state = StaticFetch {
        plan,
        start,
        bookmark_request,
        scratch: FetchScratchGuard::new(stmt),
        row_diags: DiagSink::new(),
        first_row: None,
    };
    if host_local {
        let Some(result_set) = cursor.as_mut() else {
            stmt.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: the statement has no open cursor",
            );
            return SQL_ERROR;
        };
        // SAFETY: the application guarantees every bound target is writable
        // for the size its C type selects.
        let served = unsafe { serve_static_buffered_rows(stmt, result_set, &mut state) };
        if let Err(return_code) = served {
            return return_code;
        }
    } else {
        let Some(result_set) = cursor.as_mut() else {
            stmt.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: the statement has no open cursor",
            );
            return SQL_ERROR;
        };
        // SAFETY: the application guarantees every bound target is writable
        // for the size its C type selects.
        let fetched = unsafe { fetch_static_remote(stmt, result_set, dbc, stmt_id, &mut state) };
        if let Err(return_code) = fetched {
            return return_code;
        }
    }

    if state.scratch.outcomes.is_empty() {
        if let Some(result_set) = cursor.as_mut() {
            result_set.cursor.set_position(RowsetPosition::AfterEnd);
            result_set.cursor.clear_current();
        }
        return fetch_no_data(stmt, plan);
    }

    // The current row becomes the first row of the new rowset.
    if let Some(first) = state.first_row {
        let Some(result_set) = cursor.as_mut() else {
            stmt.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: the statement has no open cursor",
            );
            return SQL_ERROR;
        };
        result_set.cursor.set_position(RowsetPosition::At(start));
        result_set.cursor.set_previous_rowset_size(plan.rowset_size);
        result_set
            .cursor
            .install_rowset_current_shared(first, start);
        if matches!(state.scratch.outcomes.first(), Some(RowOutcome::Error)) {
            result_set.cursor.mark_current_invalid();
        }
    }

    // SAFETY: the application supplied the rowset output buffers.
    unsafe { write_fetch_outputs(plan, &mut state.scratch) };

    let mut return_code = rowset_return_code(&state.scratch.outcomes, plan.extended);
    if overlap_start {
        stmt.diags().push(
            Severity::Warning,
            SqlState::AttemptToFetchBeforeFirst,
            0,
            "Attempt to fetch before the result set returned the first rowset",
        );
        if return_code == SQL_SUCCESS {
            return_code = SQL_SUCCESS_WITH_INFO;
        }
    }
    stmt.diags().record_return(return_code);
    return_code
}

/// The per-call state of a static fetch: the rowset plan, the resolved start
/// row, and the rows written so far.
struct StaticFetch<'a, 'p> {
    plan: &'a FetchPlan<'p>,
    start: usize,
    bookmark_request: Option<(u64, i64)>,
    scratch: FetchScratchGuard<'a>,
    /// Scratch diagnostic sink reused for every row of the fetch.
    row_diags: DiagSink,
    first_row: Option<Arc<Row>>,
}

/// Serve buffered static rows into the rowset until it is full or the
/// buffered page has no row for the next absolute position.
///
/// # Safety
///
/// The application guarantees every bound target is writable for the size its
/// C type selects.
unsafe fn serve_static_buffered_rows(
    stmt: &handles::Statement,
    result_set: &mut ResultSet,
    state: &mut StaticFetch<'_, '_>,
) -> Result<(), SQLRETURN> {
    while state.scratch.outcomes.len() < state.plan.rowset_size {
        // Serve only rows in the buffered page, not the current row when
        // `SQL_REFRESH` left it outside the page.
        let absolute = state.start.saturating_add(state.scratch.outcomes.len());
        if !result_set.cursor.row_in_buffered_page(absolute) {
            break;
        }
        match result_set.cursor.next_rowset(
            CursorType::Static,
            state.start,
            state.scratch.outcomes.len(),
        ) {
            RowsetStep::Row { row, number, index } => {
                let deleted = result_set.cursor.row_is_deleted(number);
                let updated = result_set.cursor.row_is_updated(number);
                // `SQL_RD_OFF` consumes the row without touching the bound
                // buffers (or the bind-offset cell); an own-deleted row also
                // leaves its bound buffers untouched.
                let outcome = if deleted || !state.plan.retrieve_data {
                    BoundRow::Row(RowOutcome::Success)
                } else {
                    let row_ref = match &row {
                        RowSource::Owned(row) => row.as_ref(),
                        RowSource::Buffered(page_index) => {
                            let Some(buffered) = result_set.cursor.buffered_row(*page_index) else {
                                return Err(SQL_ERROR);
                            };
                            buffered
                        }
                    };
                    // SAFETY: forwarded from the caller.
                    unsafe {
                        write_row(
                            stmt,
                            result_set,
                            row_ref,
                            &state.plan.bindings,
                            state.plan.bound_layout(index),
                            state.plan.extended,
                            &state.row_diags,
                        )
                    }
                };
                match outcome {
                    BoundRow::Row(outcome) => {
                        if state.first_row.is_none() {
                            state.first_row = Some(match row {
                                RowSource::Owned(row) => row,
                                RowSource::Buffered(page_index) => {
                                    let Some(buffered) = result_set.cursor.buffered_row(page_index)
                                    else {
                                        return Err(SQL_ERROR);
                                    };
                                    Arc::new(buffered.clone())
                                }
                            });
                        }
                        let mark = if deleted {
                            Some(SQL_ROW_DELETED)
                        } else if updated {
                            Some(SQL_ROW_UPDATED)
                        } else {
                            None
                        };
                        // The fetch that includes the row consumes its updated
                        // mark, regardless of the row's outcome; the deleted
                        // mark persists.
                        result_set.cursor.clear_row_updated(number);
                        state.scratch.marks.push(mark);
                        state.scratch.outcomes.push(outcome);
                    }
                    BoundRow::FunctionError => {
                        let row = match row {
                            RowSource::Owned(row) => row,
                            RowSource::Buffered(page_index) => {
                                let Some(buffered) = result_set.cursor.buffered_row(page_index)
                                else {
                                    return Err(SQL_ERROR);
                                };
                                Arc::new(buffered.clone())
                            }
                        };
                        result_set.cursor.install_rowset_current_shared(row, number);
                        result_set.cursor.mark_current_invalid();
                        return Err(SQL_ERROR);
                    }
                }
            }
            RowsetStep::NeedPage { .. } | RowsetStep::Done => break,
        }
    }
    Ok(())
}

/// Serve a static rowset from the sidecar snapshot, requesting one page at a
/// time.
///
/// # Safety
///
/// The application guarantees every bound target is writable for the size its
/// C type selects.
unsafe fn fetch_static_remote(
    stmt: &handles::Statement,
    result_set: &mut ResultSet,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    state: &mut StaticFetch<'_, '_>,
) -> Result<(), SQLRETURN> {
    let env = dbc.env().clone();
    // A bookmark fetch names its bookmark on the first page request when no
    // buffered row was consumed; later pages of the rowset use the absolute
    // start row.
    let mut first_request = true;
    loop {
        // SAFETY: forwarded from the caller; the application guarantees every
        // bound target is writable for the size its C type selects.
        unsafe { serve_static_buffered_rows(stmt, result_set, state)? };
        if state.scratch.outcomes.len() >= state.plan.rowset_size {
            break;
        }
        let Some(next) = result_set.cursor.needs_page(
            CursorType::Static,
            state.start,
            state.scratch.outcomes.len(),
            state.plan.rowset_size,
        ) else {
            break;
        };
        // Bookmark only when no buffered row was consumed: a bookmark fetch
        // whose row is already buffered must request the next page by
        // absolute start_row, not by bookmark.
        let (bookmark, bookmark_offset) = match state.bookmark_request {
            Some((bookmark, offset)) if first_request && state.scratch.outcomes.is_empty() => {
                (bookmark, offset)
            }
            _ => (0, 0),
        };
        let start_row = if bookmark != 0 { 0 } else { next };
        let mut page = request_static_page(
            stmt,
            &env,
            dbc,
            stmt_id,
            start_row,
            bookmark,
            bookmark_offset,
        )?;
        first_request = false;
        if result_set.catalog_map {
            let column_names: Vec<&str> = result_set.column_names().collect();
            map_catalog_page(&env, &column_names, &mut page);
        }
        match result_set
            .cursor
            .absorb(page, CursorType::Static, next as usize)
        {
            Ok(true) => {}
            Ok(false) => break,
            Err(error) => {
                stmt.diags().set(
                    SqlState::GeneralError,
                    0,
                    format!("Malformed static cursor page: {}", error.message),
                );
                return Err(SQL_ERROR);
            }
        }
    }
    Ok(())
}

/// Read the current streamed output parameter with the `SQLGetData`
/// conversion matrix.
///
/// # Safety
///
/// `target_value` must be writable for the bytes the chosen C target writes
/// (the C type's size for fixed targets, `buffer_length` for character
/// targets), and `length_or_indicator` must be null or writable.
unsafe fn streamed_parameter_get_data(
    stmt: &handles::Statement,
    column_number: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    target_value: SQLPOINTER,
    buffer_length: SQLLEN,
    length_or_indicator: *mut SQLLEN,
) -> SQLRETURN {
    match stmt.streamed_lookup(usize::from(column_number)) {
        Some(handles::StreamedOrdinal::Current) => {}
        Some(handles::StreamedOrdinal::Passed) => {
            stmt.diags().record_return(SQL_NO_DATA);
            return SQL_NO_DATA;
        }
        Some(handles::StreamedOrdinal::NotIssued) | None => {
            stmt.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: SQLParamData has not reported a parameter",
            );
            return SQL_ERROR;
        }
        Some(handles::StreamedOrdinal::Future) => {
            stmt.diags().set(
                SqlState::InvalidDescriptorIndex,
                0,
                "Invalid descriptor index",
            );
            return SQL_ERROR;
        }
    }

    let result = stmt.with_streamed_parameter(|param| {
        let resolved = match target_type {
            SQL_APD_TYPE => param.value_type,
            SQL_ARD_TYPE => {
                stmt.diags().set(
                    SqlState::InvalidApplicationBufferType,
                    0,
                    "Invalid application buffer type: SQL_ARD_TYPE is not a parameter target",
                );
                return SQL_ERROR;
            }
            other => other,
        };
        if CType::try_from(resolved).is_err() {
            stmt.diags().set(
                SqlState::InvalidApplicationBufferType,
                0,
                format!("Invalid application buffer type: C type {resolved}"),
            );
            return SQL_ERROR;
        }
        if buffer_length < 0 {
            stmt.diags().invalid_length();
            return SQL_ERROR;
        }
        if target_value.is_null() {
            stmt.diags().set(
                SqlState::InvalidUseOfNullPointer,
                0,
                "Invalid use of null pointer",
            );
            return SQL_ERROR;
        }
        let mut column = Column {
            name: format!("parameter {}", param.number),
            type_code: i32::from(param.parameter_type),
            decimal_digits: i32::try_from(param.decimal_digits).unwrap_or(0),
            ..Default::default()
        };
        if let Some(cell) = param.value.as_ref()
            && let Some(value) = cell.value.as_ref()
            && let Some(ValueKind::DecimalValue(decimal)) = value.kind.as_ref()
            && matches!(param.parameter_type, SQL_NUMERIC | SQL_DECIMAL)
        {
            column.decimal_digits = decimal.scale;
        }
        // SAFETY: forwarded from the caller with the SQLGetData target buffer
        // contract.
        unsafe {
            ResultSet::read_parameter_data(
                stmt.diags(),
                &mut param.read_state,
                &column,
                param.value.as_ref(),
                ParameterReadTarget {
                    target_type: resolved,
                    target_value,
                    buffer_length,
                    length_or_indicator,
                },
            )
        }
    });
    match result {
        Some(return_code) => return_code,
        None => {
            stmt.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: no streamed parameter is available",
            );
            SQL_ERROR
        }
    }
}

/// Resolve `SQLGetData`'s descriptor pseudo C targets and the ARD interval
/// precision overrides.
fn resolve_get_data_target(
    stmt: &handles::Statement,
    column_number: SQLUSMALLINT,
    requested_target_type: SQLSMALLINT,
    column_type_code: Option<i32>,
) -> Result<
    (
        SQLSMALLINT,
        crate::odbc::convert::interval::IntervalPrecision,
    ),
    SQLRETURN,
> {
    use crate::odbc::convert::interval::{self, IntervalPrecision};
    use crate::odbc::convert::types::SqlType;
    // `SQL_ARD_TYPE` uses the ARD record's concise type for column data;
    // `SQL_APD_TYPE` selects a parameter binding, so it is invalid here
    // (HY003). An unset or zero concise type is HY003; a column past the ARD
    // count is 07009.
    let target_type = match requested_target_type {
        SQL_APD_TYPE => {
            stmt.diags().set(
                SqlState::InvalidApplicationBufferType,
                0,
                "Invalid application buffer type: SQL_APD_TYPE is not a column target",
            );
            return Err(SQL_ERROR);
        }
        SQL_ARD_TYPE => {
            let ard = stmt.effective_ard();
            let resolved = if column_number == 0 {
                ard.bookmark_numeric(stmt.attributes().bookmark_mode(), SQL_DESC_CONCISE_TYPE)
            } else {
                if usize::from(column_number) > ard.record_count() {
                    stmt.diags().set(
                        SqlState::InvalidDescriptorIndex,
                        0,
                        "Invalid descriptor index",
                    );
                    return Err(SQL_ERROR);
                }
                ard.record(column_number).and_then(|record| {
                    record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_CONCISE_TYPE)
                })
            };
            match resolved.and_then(|value| SQLSMALLINT::try_from(value).ok()) {
                Some(0) | None => {
                    stmt.diags().set(
                        SqlState::InvalidApplicationBufferType,
                        0,
                        "Invalid application buffer type: the ARD record has no concise type",
                    );
                    return Err(SQL_ERROR);
                }
                Some(resolved) => resolved,
            }
        }
        other => other,
    };
    let default_is_interval = column_type_code
        .and_then(|code| i16::try_from(code).ok())
        .and_then(|code| SqlType::try_from(code).ok())
        .is_some_and(|sql_type| {
            interval::interval_type(sql_type.default_c_type() as i16).is_some()
        });
    let interval_precision = if column_number > 0
        && (requested_target_type == SQL_ARD_TYPE
            || (requested_target_type == SQL_C_DEFAULT && default_is_interval))
    {
        let ard = stmt.effective_ard();
        crate::odbc::result_set::ard_interval_precision(&ard, usize::from(column_number))
    } else {
        IntervalPrecision::default()
    };
    Ok((target_type, interval_precision))
}

/// Read one unbound column of the current row into the C target the
/// application requested. `SQLBindCol` and wide entrypoints are not
/// implemented; the ANSI entrypoint supports the character and fixed C
/// targets listed in `docs/test-specs/phase-2/sql-get-data-c-data-types.md`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetData(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    target_value: SQLPOINTER,
    buffer_length: SQLLEN,
    length_or_indicator: *mut SQLLEN,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLGetData",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(StmtCtx { stmt, .. }) = StmtCtx::resolve_connected(statement_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                clear_statement_diags(&stmt);
                if let Some(return_code) = need_data_gate(&stmt) {
                    return return_code;
                }

                // During a streamed-output phase, SQLGetData reads the current
                // output parameter rather than a result column.
                if stmt.has_streamed_phase() {
                    // SAFETY: forwarded from the caller with the SQLGetData
                    // target buffer contract.
                    return unsafe {
                        streamed_parameter_get_data(
                            &stmt,
                            column_number,
                            target_type,
                            target_value,
                            buffer_length,
                            length_or_indicator,
                        )
                    };
                }

                let mut cursor = CursorGuard::take(&stmt);
                let Some(result_set) = cursor.as_mut() else {
                    // A successful non-query execute leaves the statement in the
                    // executed state without a result set: 24000. A never-executed or
                    // prepared-not-executed statement is HY010.
                    if stmt.row_count().is_some() {
                        stmt.diags().set(
                            SqlState::InvalidCursorState,
                            0,
                            "Invalid cursor state: the statement has no result set",
                        );
                    } else {
                        stmt.diags().set(
                            SqlState::FunctionSequenceError,
                            0,
                            "Function sequence error: the statement has no result set",
                        );
                    }
                    return SQL_ERROR;
                };

                // A forward-only cursor with a rowset larger than one cannot read a
                // positioned row (HY109). A scrollable block rowset reads the
                // positioned row (ADR 0010 decision 15). The gate runs after the
                // executed-state checks but before the column and C-type checks.
                let rowset_size =
                    usize::try_from(stmt.effective_ard().header_snapshot().array_size).unwrap_or(1);
                if result_set.getdata_blocked(rowset_size) {
                    stmt.diags().set(
                SqlState::InvalidCursorPosition,
                0,
                "Invalid cursor position: SQLGetData is not valid for a forward-only block rowset",
            );
                    return SQL_ERROR;
                }

                // Resolve the descriptor-driven pseudo C targets and interval
                // precision overrides.
                let column_type_code = usize::from(column_number)
                    .checked_sub(1)
                    .and_then(|index| result_set.column_type_code(index));
                let (target_type, interval_precision) = match resolve_get_data_target(
                    &stmt,
                    column_number,
                    target_type,
                    column_type_code,
                ) {
                    Ok(resolved) => resolved,
                    Err(return_code) => return return_code,
                };

                // SAFETY: the caller guarantees `target_value` is writable for the
                // target the driver selects and `length_or_indicator` is null or
                // writable, as documented on the export.
                unsafe {
                    result_set.get_data(
                        stmt.diags(),
                        column_number,
                        ParameterReadTarget {
                            target_type,
                            target_value,
                            buffer_length,
                            length_or_indicator,
                        },
                        interval_precision,
                        stmt.attributes().max_length(),
                    )
                }
            })
        },
        move || {
            format!(
                "column_number={column_number} target_type={target_type} target_value={} buffer_length={buffer_length} length_or_indicator={}",
                crate::odbc::ffi::trace::pointer(target_value),
                crate::odbc::ffi::trace::pointer(length_or_indicator),
            )
        },
    )
}

/// Report the number of columns in the statement's result set.
///
/// This is host-local: the count is the implementation row descriptor's record
/// count and no request is sent to the sidecar. A statement that has not
/// completed a successful execute, or whose cursor was closed, is
/// `SQL_ERROR`/`HY010`; a successful non-query execute reports 0. A null
/// `ColumnCountPtr` is `SQL_ERROR`/`HY009` after the state check.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLNumResultCols(
    statement_handle: SQLHSTMT,
    column_count_ptr: *mut SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLNumResultCols",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(StmtCtx { stmt, .. }) = StmtCtx::resolve_connected(statement_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                clear_statement_diags(&stmt);
                if let Some(return_code) = active_phase_gate(&stmt) {
                    return return_code;
                }

                let Some(count) = stmt.num_result_cols() else {
                    stmt.diags().set(
                        SqlState::FunctionSequenceError,
                        0,
                        "Function sequence error: the statement has not been executed",
                    );
                    return SQL_ERROR;
                };

                // The reference is silent on a null ColumnCountPtr; the direct-FFI
                // host policy is `HY009` (the general ODBC null-output rule). The
                // state check above runs first, so a never-executed statement with a
                // null pointer is `HY010`.
                if column_count_ptr.is_null() {
                    stmt.diags().set(
                        SqlState::InvalidUseOfNullPointer,
                        0,
                        "Invalid use of null pointer: ColumnCountPtr is null",
                    );
                    return SQL_ERROR;
                }
                // SAFETY: the caller supplies a writable SQLSMALLINT output buffer.
                unsafe { *column_count_ptr = count };
                SQL_SUCCESS
            })
        },
        move || {
            format!(
                "column_count={}",
                crate::odbc::ffi::trace::pointer(column_count_ptr)
            )
        },
    )
}

/// Report one result column's name, concise type, size, decimal digits, and
/// nullability.
///
/// This is host-local: the values come from the statement's implementation row
/// descriptor and no request is sent to the sidecar. A statement that has not
/// completed a successful execute, or whose cursor was closed, is
/// `SQL_ERROR`/`HY010`; a successful non-query execute is `SQL_ERROR`/`07005`
/// (no result set); column 0 (bookmarks off) and numbers past the end are
/// `SQL_ERROR`/`07009`; a negative `BufferLength` is `SQL_ERROR`/`HY090`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLDescribeCol(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    column_name: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    name_length_ptr: *mut SQLSMALLINT,
    data_type_ptr: *mut SQLSMALLINT,
    column_size_ptr: *mut SQLULEN,
    decimal_digits_ptr: *mut SQLSMALLINT,
    nullable_ptr: *mut SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLDescribeCol",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: the caller guarantees `column_name` is writable for
                // `buffer_length` bytes and each non-null output pointer is writable.
                unsafe {
                    describe_col(
                        statement_handle,
                        column_number,
                        buffer_length,
                        data_type_ptr,
                        column_size_ptr,
                        decimal_digits_ptr,
                        nullable_ptr,
                        // SAFETY: forwarded from the caller and checked above.
                        |column| {
                            write_output_string(
                                column_name,
                                buffer_length,
                                &column.name,
                                name_length_ptr,
                            )
                        },
                    )
                }
            })
        },
        move || {
            format!(
                "column_number={column_number} column_name={} buffer_length={buffer_length} name_length={} data_type={} column_size={} decimal_digits={} nullable={}",
                crate::odbc::ffi::trace::pointer(column_name),
                crate::odbc::ffi::trace::pointer(name_length_ptr),
                crate::odbc::ffi::trace::pointer(data_type_ptr),
                crate::odbc::ffi::trace::pointer(column_size_ptr),
                crate::odbc::ffi::trace::pointer(decimal_digits_ptr),
                crate::odbc::ffi::trace::pointer(nullable_ptr),
            )
        },
    )
}

/// The wide form of [`SQLDescribeCol`]: `ColumnName` is UTF-16LE and
/// `BufferLength`/`NameLengthPtr` count `SQLWCHAR` units.
///
/// Every other argument and the validation order are the ANSI entrypoint's;
/// `ColumnSizePtr` remains a character count. Truncation is pair-safe and
/// returns `SQL_SUCCESS_WITH_INFO`/`01004`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLDescribeColW(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    column_name: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    name_length_ptr: *mut SQLSMALLINT,
    data_type_ptr: *mut SQLSMALLINT,
    column_size_ptr: *mut SQLULEN,
    decimal_digits_ptr: *mut SQLSMALLINT,
    nullable_ptr: *mut SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLDescribeColW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: the caller guarantees `column_name` is writable for
                // `buffer_length` units and each non-null output pointer is writable.
                unsafe {
                    describe_col(
                        statement_handle,
                        column_number,
                        buffer_length,
                        data_type_ptr,
                        column_size_ptr,
                        decimal_digits_ptr,
                        nullable_ptr,
                        // SAFETY: forwarded from the caller and checked above.
                        |column| {
                            write_wide_output_string(
                                column_name,
                                buffer_length,
                                &column.name,
                                name_length_ptr,
                            )
                        },
                    )
                }
            })
        },
        move || {
            format!(
                "column_number={column_number} column_name={} buffer_length={buffer_length} name_length={} data_type={} column_size={} decimal_digits={} nullable={}",
                crate::odbc::ffi::trace::pointer(column_name),
                crate::odbc::ffi::trace::pointer(name_length_ptr),
                crate::odbc::ffi::trace::pointer(data_type_ptr),
                crate::odbc::ffi::trace::pointer(column_size_ptr),
                crate::odbc::ffi::trace::pointer(decimal_digits_ptr),
                crate::odbc::ffi::trace::pointer(nullable_ptr),
            )
        },
    )
}

/// Shared implementation of the ANSI and wide `SQLDescribeCol` entrypoints.
///
/// Validates in the reference's order: handle and connection state
/// (`SQL_INVALID_HANDLE`), cleared diagnostics, prepared-or-executed state
/// (`HY010`), non-query (`07005`) before the column index, column 0 or past the
/// count (`07009`) before `BufferLength`, a negative `BufferLength` (`HY090`),
/// then the IRD record. `write_name` writes the name in the entrypoint's
/// encoding and units; a `SQL_SUCCESS_WITH_INFO` from it posts `01004`.
#[allow(clippy::too_many_arguments)]
unsafe fn describe_col(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    buffer_length: SQLSMALLINT,
    data_type_ptr: *mut SQLSMALLINT,
    column_size_ptr: *mut SQLULEN,
    decimal_digits_ptr: *mut SQLSMALLINT,
    nullable_ptr: *mut SQLSMALLINT,
    write_name: impl FnOnce(&Column) -> SQLRETURN,
) -> SQLRETURN {
    let Ok(StmtCtx { stmt, dbc, .. }) = StmtCtx::resolve_connected(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    clear_statement_diags(&stmt);
    if let Some(return_code) = active_phase_gate(&stmt) {
        return return_code;
    }

    let Some(count) = stmt.num_result_cols() else {
        stmt.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: the statement has not been executed",
        );
        return SQL_ERROR;
    };

    // A successful non-query execute has no result set; report that before the
    // descriptor-index check so a non-query is `07005`.
    if count == 0 {
        stmt.diags().set(
            SqlState::PreparedStatementNotCursorSpec,
            0,
            "Prepared statement is not a cursor-specification",
        );
        return SQL_ERROR;
    }

    let count = SQLUSMALLINT::try_from(count).unwrap_or(SQLUSMALLINT::MAX);
    // Column 0 is the bookmark column (ADR 0010 decision 14). It is describeable
    // once the statement has a result set and is `07009` only while bookmarks
    // are off.
    let bookmark_mode = stmt.attributes().bookmark_mode();
    if column_number == 0 && bookmark_mode == BookmarkMode::Off {
        stmt.diags().set(
            SqlState::InvalidDescriptorIndex,
            0,
            "Invalid descriptor index",
        );
        return SQL_ERROR;
    }
    if column_number > count {
        stmt.diags().set(
            SqlState::InvalidDescriptorIndex,
            0,
            "Invalid descriptor index",
        );
        return SQL_ERROR;
    }

    if buffer_length < 0 {
        stmt.diags().invalid_length();
        return SQL_ERROR;
    }

    let record = if column_number == 0 {
        stmt.ird().bookmark_record(bookmark_mode)
    } else {
        let Some(record) = stmt.ird().record(column_number) else {
            stmt.diags().set(
                SqlState::InvalidDescriptorIndex,
                0,
                "Invalid descriptor index",
            );
            return SQL_ERROR;
        };
        record
    };
    // The IRD's SQL_DESC_NULLABLE is the single source for the tri-state; the
    // readers do not derive it from the legacy bool.
    let nullability = record.nullability();
    let column = record.column;

    // The reference does not define null output pointers; guard each one so a
    // null is never dereferenced. A null `ColumnName` writes no name but still
    // receives the full `NameLengthPtr`.
    // SAFETY: the caller guarantees the name buffer is writable for
    // `buffer_length` units and each non-null output pointer is writable.
    let return_code = write_name(&column);

    if !data_type_ptr.is_null() {
        // The ODBC 2.x environment reports the 2.x datetime concise codes.
        let data_type = dbc
            .env()
            .sql_type_for_app(saturate_to_smallint(column.type_code));
        // SAFETY: checked non-null above.
        unsafe { *data_type_ptr = data_type };
    }
    if !column_size_ptr.is_null() {
        // SAFETY: checked non-null above.
        unsafe {
            *column_size_ptr = SQLULEN::try_from(column.column_size).unwrap_or(SQLULEN::MAX);
        }
    }
    if !decimal_digits_ptr.is_null() {
        // SAFETY: checked non-null above.
        unsafe { *decimal_digits_ptr = saturate_to_smallint(column.decimal_digits) };
    }
    if !nullable_ptr.is_null() {
        // SAFETY: checked non-null above.
        unsafe { *nullable_ptr = nullability };
    }

    if return_code == SQL_SUCCESS_WITH_INFO {
        stmt.diags().truncated();
    }
    return_code
}

/// Narrow a wire `int32` metadata value to `SQLSMALLINT`, clamping rather than
/// wrapping values the descriptor can never hold.
fn saturate_to_smallint(value: i32) -> SQLSMALLINT {
    value.clamp(SQLSMALLINT::MIN as i32, SQLSMALLINT::MAX as i32) as SQLSMALLINT
}

/// Report one implementation-row-descriptor field, or the `SQL_DESC_COUNT`
/// header field.
///
/// This is host-local: the value comes from the statement's implementation row
/// descriptor and no request is sent to the sidecar. A statement that has not
/// completed a successful execute, or whose cursor was closed, is
/// `SQL_ERROR`/`HY010`. A successful non-query is `SQL_ERROR`/`07005` for every
/// field except `SQL_DESC_COUNT`, which reports 0 and succeeds. `SQL_DESC_COUNT`
/// ignores `ColumnNumber`; for other fields column 0 (bookmarks off) and numbers
/// past the result columns are `SQL_ERROR`/`07009`. An unknown field identifier
/// is `SQL_ERROR`/`HY091`, and a negative `BufferLength` on a character field
/// (including `SQL_NTS`, for which the reference defines no other outcome) is
/// `SQL_ERROR`/`HY090` (a numeric field ignores the character arguments). The
/// unused output pointer and length arguments are ignored.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLColAttribute(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    field_identifier: SQLUSMALLINT,
    character_attribute: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length_ptr: *mut SQLSMALLINT,
    numeric_attribute_ptr: *mut SQLLEN,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLColAttribute",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: the caller guarantees `character_attribute` is writable for
                // `buffer_length` bytes (or null) and each non-null output pointer is
                // writable.
                unsafe {
                    col_attribute::<Ansi>(
                        statement_handle,
                        column_number,
                        field_identifier,
                        character_attribute,
                        buffer_length,
                        string_length_ptr,
                        numeric_attribute_ptr,
                    )
                }
            })
        },
        move || {
            format!(
                "column_number={column_number} field={field_identifier} character_attribute={} buffer_length={buffer_length} string_length={} numeric_attribute={}",
                crate::odbc::ffi::trace::pointer(character_attribute),
                crate::odbc::ffi::trace::pointer(string_length_ptr),
                crate::odbc::ffi::trace::pointer(numeric_attribute_ptr),
            )
        },
    )
}

/// The wide form of [`SQLColAttribute`]: `CharacterAttributePtr` is UTF-16LE
/// and `BufferLength`/`StringLengthPtr` count **bytes**, not `SQLWCHAR` units.
///
/// `BufferLength` is the byte size of the character buffer and must be even;
/// an odd or negative value on a character field is `SQL_ERROR`/`HY090`. A
/// numeric field (including `SQL_DESC_COUNT`) ignores the character arguments
/// entirely. The validation order and the remaining behavior are the ANSI
/// entrypoint's; truncation is pair-safe and returns
/// `SQL_SUCCESS_WITH_INFO`/`01004`. `"customer_id"` reports a 22-byte length.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLColAttributeW(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    field_identifier: SQLUSMALLINT,
    character_attribute: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length_ptr: *mut SQLSMALLINT,
    numeric_attribute_ptr: *mut SQLLEN,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLColAttributeW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: the caller guarantees `character_attribute` is writable for
                // `buffer_length` bytes (or null) and each non-null output pointer is
                // writable.
                unsafe {
                    col_attribute::<Wide>(
                        statement_handle,
                        column_number,
                        field_identifier,
                        character_attribute,
                        buffer_length,
                        string_length_ptr,
                        numeric_attribute_ptr,
                    )
                }
            })
        },
        move || {
            format!(
                "column_number={column_number} field={field_identifier} character_attribute={} buffer_length={buffer_length} string_length={} numeric_attribute={}",
                crate::odbc::ffi::trace::pointer(character_attribute),
                crate::odbc::ffi::trace::pointer(string_length_ptr),
                crate::odbc::ffi::trace::pointer(numeric_attribute_ptr),
            )
        },
    )
}

/// Shared implementation of the ANSI and wide `SQLColAttribute` entrypoints.
///
/// Validates in the reference's order: handle and connection state
/// (`SQL_INVALID_HANDLE`), cleared diagnostics, prepared-or-executed state
/// (`HY010`), the `SQL_DESC_COUNT` header field, non-query (`07005`) before the
/// column index, column 0 or past the count (`07009`), an unknown field
/// (`HY091`), then the buffer length (`HY090`) and the output. Both forms
/// ignore the character arguments for a numeric field. The ANSI form counts
/// character bytes and rejects a negative `BufferLength` only for a character
/// field; the wide form writes UTF-16LE, counts bytes, and also rejects an odd
/// `BufferLength` for a character field. A `SQL_SUCCESS_WITH_INFO` output posts
/// `01004`.
#[allow(clippy::too_many_arguments)]
unsafe fn col_attribute<E: OdbcText>(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    field_identifier: SQLUSMALLINT,
    character_attribute: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length_ptr: *mut SQLSMALLINT,
    numeric_attribute_ptr: *mut SQLLEN,
) -> SQLRETURN {
    let Ok(StmtCtx { stmt, dbc, .. }) = StmtCtx::resolve_connected(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    clear_statement_diags(&stmt);
    if let Some(return_code) = active_phase_gate(&stmt) {
        return return_code;
    }

    let Some(count) = stmt.num_result_cols() else {
        stmt.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: the statement has not been executed",
        );
        return SQL_ERROR;
    };

    // SQL_DESC_COUNT is the IRD header field. It ignores ColumnNumber, and
    // a successful non-query reports 0 rather than `07005`.
    if field_identifier == SQL_DESC_COUNT {
        if !numeric_attribute_ptr.is_null() {
            // SAFETY: checked non-null above.
            unsafe { *numeric_attribute_ptr = SQLLEN::from(count) };
        }
        return SQL_SUCCESS;
    }

    // A successful non-query execute has no result set; report that before
    // the descriptor-index check so a non-query is `07005`.
    if count == 0 {
        stmt.diags().set(
            SqlState::PreparedStatementNotCursorSpec,
            0,
            "Prepared statement is not a cursor-specification",
        );
        return SQL_ERROR;
    }

    let count = SQLUSMALLINT::try_from(count).unwrap_or(SQLUSMALLINT::MAX);
    // Column 0 is the bookmark column (ADR 0010 decision 14); it is `07009`
    // only while bookmarks are off.
    let bookmark_mode = stmt.attributes().bookmark_mode();
    if column_number == 0 && bookmark_mode == BookmarkMode::Off {
        stmt.diags().set(
            SqlState::InvalidDescriptorIndex,
            0,
            "Invalid descriptor index",
        );
        return SQL_ERROR;
    }
    if column_number > count {
        stmt.diags().set(
            SqlState::InvalidDescriptorIndex,
            0,
            "Invalid descriptor index",
        );
        return SQL_ERROR;
    }

    let record = if column_number == 0 {
        stmt.ird().bookmark_record(bookmark_mode)
    } else {
        let Some(record) = stmt.ird().record(column_number) else {
            stmt.diags().set(
                SqlState::InvalidDescriptorIndex,
                0,
                "Invalid descriptor index",
            );
            return SQL_ERROR;
        };
        record
    };

    let numeric = record.numeric_attribute(field_identifier).map(|value| {
        // The ODBC 2.x environment reports the 2.x datetime concise code.
        if field_identifier == SQL_DESC_CONCISE_TYPE
            && let Ok(sql_type) = SQLSMALLINT::try_from(value)
        {
            let mapped = dbc.env().sql_type_for_app(sql_type);
            return SQLLEN::from(mapped);
        }
        value
    });
    let character = if numeric.is_none() {
        record.character_attribute(field_identifier)
    } else {
        None
    };
    if numeric.is_none() && character.is_none() {
        stmt.diags().set(
            SqlState::InvalidDescriptorFieldIdentifier,
            0,
            "Invalid descriptor field identifier",
        );
        return SQL_ERROR;
    }

    // Numeric fields use NumericAttributePtr and ignore the character
    // output; character fields use CharacterAttributePtr/BufferLength and
    // ignore the numeric output.
    if let Some(value) = numeric {
        if !numeric_attribute_ptr.is_null() {
            // SAFETY: checked non-null above.
            unsafe { *numeric_attribute_ptr = value };
        }
        return SQL_SUCCESS;
    }

    // SAFETY: the caller guarantees `character_attribute` is writable for
    // `buffer_length` bytes (or null) and `string_length_ptr` is null or
    // writable. A null `CharacterAttributePtr` writes no text but still
    // receives the full length.
    let return_code = unsafe {
        E::write(
            character_attribute.cast::<E::Unit>(),
            SQLINTEGER::from(buffer_length),
            character.as_deref().unwrap_or_default(),
            string_length_ptr,
        )
    };
    if return_code == SQL_ERROR {
        stmt.diags().invalid_length();
        return SQL_ERROR;
    }
    if return_code == SQL_SUCCESS_WITH_INFO {
        stmt.diags().truncated();
    }
    return_code
}

/// Report the row count cached by the last execute.
///
/// This is host-local: the count is fixed when the result is installed and no
/// request is sent to the sidecar. The cached count is the reply's
/// `affected_rows` when present (an explicit `0` after `SQL_NO_DATA`); when the
/// reply instead marks the count unavailable (`affected_rows_unavailable`), it
/// is `-1`; otherwise it is `-1` for a non-empty result page or a direct
/// non-query, and `0` for an empty initial page or a prepared non-query. A
/// statement that has not completed a successful execute, or whose cursor was
/// closed, is `SQL_ERROR`/`HY010`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLRowCount(
    statement_handle: SQLHSTMT,
    row_count_ptr: *mut SQLLEN,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLRowCount",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(StmtCtx { stmt, .. }) = StmtCtx::resolve_connected(statement_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                clear_statement_diags(&stmt);
                if let Some(return_code) = active_phase_gate(&stmt) {
                    return return_code;
                }

                let Some(row_count) = stmt.row_count() else {
                    stmt.diags().set(
                        SqlState::FunctionSequenceError,
                        0,
                        "Function sequence error: the statement has not been executed",
                    );
                    return SQL_ERROR;
                };

                // The reference does not define a null RowCountPtr; guard it rather
                // than dereferencing it.
                if stmt.row_count_no_data() {
                    // `SQLMoreResults` positioned on a zero-row searched DML: the
                    // reference requires SQL_NO_DATA and posts no diagnostic.
                    if !row_count_ptr.is_null() {
                        // SAFETY: the caller supplies a writable SQLLEN output buffer.
                        unsafe { *row_count_ptr = 0 };
                    }
                    stmt.diags().record_return(SQL_NO_DATA);
                    return SQL_NO_DATA;
                }
                if !row_count_ptr.is_null() {
                    // SAFETY: the caller supplies a writable SQLLEN output buffer.
                    unsafe { *row_count_ptr = row_count };
                }
                SQL_SUCCESS
            })
        },
        move || {
            format!(
                "row_count={}",
                crate::odbc::ffi::trace::pointer(row_count_ptr)
            )
        },
    )
}
