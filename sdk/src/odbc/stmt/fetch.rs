//! The statement fetch domain: rowset positioning, bound-buffer writes, and
//! the forward-only and static-snapshot page requests. The FFI fetch
//! entrypoints in `odbc::ffi::statement::fetch` are thin adapters over
//! [`fetch_rowset`].

use std::sync::Arc;

use flex_odbc_proto::{FetchRequest, Page, Row, request, response};

use crate::odbc::binding::ColumnBinding;
use crate::odbc::convert::interval::IntervalPrecision;
use crate::odbc::diag::{DiagSink, Severity, SqlState, unexpected_reply_message};
use crate::odbc::error::{OdbcError, SqlOk};
use crate::odbc::handles::{self, WireStmtId};
use crate::odbc::response::{handle_operation, operation_succeeded, request_failure};
use crate::odbc::result_set::{
    self, BookmarkMode, BoundRow, BoundRowLayout, CursorType, FetchMode, FetchOrientation,
    ResultSet, RowOutcome, RowSource, RowsetPosition, RowsetStep, rowset_return_code,
};
use crate::odbc::stmt::{
    active_phase_gate, clear_statement_diags, handle_statement_operation, map_catalog_page,
};
use crate::odbc::{
    HOST_PAGE_BYTES, SQL_ERROR, SQL_FETCH_ABSOLUTE, SQL_FETCH_BOOKMARK, SQL_FETCH_FIRST,
    SQL_FETCH_LAST, SQL_FETCH_NEXT, SQL_FETCH_PRIOR, SQL_FETCH_RELATIVE, SQL_NO_DATA,
    SQL_ROW_DELETED, SQL_ROW_UPDATED, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQLLEN, SQLRETURN,
    SQLSMALLINT, SQLULEN, SQLUSMALLINT,
};

/// The output destinations and 2.x quirks of one fetch call.
///
/// `SQLFetch` and `SQLFetchScroll` read their outputs from the statement's IRD
/// and honor the ARD bind offset; `SQLExtendedFetch` takes its own row-count
/// and row-status buffers and ignores the bind offset (ADR 0010 decision 7).
#[derive(Clone, Copy)]
pub(crate) enum FetchContract {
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

/// The typed inputs of one fetch call.
#[derive(Clone, Copy)]
pub(crate) struct FetchInput<'a> {
    pub(crate) statement: &'a Arc<handles::Statement>,
    pub(crate) connection: &'a Arc<handles::Connection>,
    pub(crate) statement_id: handles::StmtId,
    pub(crate) orientation: SQLSMALLINT,
    pub(crate) offset: SQLLEN,
    pub(crate) contract: FetchContract,
}

/// A fetch failure whose diagnostics are already posted on the statement, or
/// a typed error the FFI edge must finish.
enum FetchFailure {
    /// Diagnostics and the return code are already on the statement's sink.
    Posted(SQLRETURN),
    /// A single-record typed failure.
    Error(OdbcError),
}

impl FetchFailure {
    fn posted(return_code: SQLRETURN) -> Self {
        Self::Posted(return_code)
    }

    fn into_result(self) -> Result<SqlOk, OdbcError> {
        match self {
            Self::Posted(return_code) => Ok(SqlOk::Recorded(return_code)),
            Self::Error(error) => Err(error),
        }
    }
}

fn missing_cursor_error() -> OdbcError {
    OdbcError::new(
        SqlState::FunctionSequenceError,
        0,
        "Function sequence error: the statement has no open cursor",
    )
}

/// The rowset attributes and bound-buffer layout read once for one fetch call.
struct FetchPlan<'a> {
    statement: &'a handles::Statement,
    rowset_size: usize,
    status_pointer: usize,
    rows_fetched_pointer: usize,
    interval_precisions: Vec<IntervalPrecision>,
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
        let interval_precisions = handles::ard_interval_precisions(&ard);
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
            interval_precisions,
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
            interval_precisions: Some(&self.interval_precisions),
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
pub(crate) unsafe fn write_row(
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
pub(crate) struct CursorGuard<'a> {
    statement: &'a handles::Statement,
    cursor: Option<ResultSet>,
    generation: u64,
}

impl<'a> CursorGuard<'a> {
    pub(crate) fn take(statement: &'a handles::Statement) -> Self {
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
fn fetch_forward_only(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    plan: &FetchPlan<'_>,
) -> Result<SqlOk, OdbcError> {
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
                return Err(missing_cursor_error());
            };
            // SAFETY: the application guarantees every bound target is
            // writable for the size its C type selects; SQLBindCol validated
            // the binding.
            if let Err(failure) = unsafe {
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
                return failure.into_result();
            }
        }

        let next_start_row = {
            let Some(result_set) = cursor.as_mut() else {
                return Err(missing_cursor_error());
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
            Err(failure) => return failure.into_result(),
        };
        let page = forward_page.page;
        if forward_page.return_code == SQL_SUCCESS_WITH_INFO {
            fetch_return = SQL_SUCCESS_WITH_INFO;
        }

        let Some(result_set) = cursor.as_mut() else {
            return Err(missing_cursor_error());
        };
        match absorb_forward_page(result_set, &env, page, next_start_row) {
            Ok(true) => {}
            Ok(false) => break,
            Err(failure) => return failure.into_result(),
        }
    }

    // A fetch whose first row is past the end is SQL_NO_DATA; the status
    // array is left untouched and the rows-fetched buffer is set to 0.
    if scratch.outcomes.is_empty() {
        return Ok(SqlOk::Recorded(fetch_no_data(stmt, plan)));
    }

    // The current row becomes the first row of the new rowset, not the last
    // one written.
    if let Some(first) = first_row {
        let Some(result_set) = cursor.as_mut() else {
            return Err(missing_cursor_error());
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
    Ok(SqlOk::Recorded(return_code))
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
) -> Result<(), FetchFailure> {
    while scratch.outcomes.len() < plan.rowset_size {
        match result_set
            .cursor
            .next_rowset(CursorType::ForwardOnly, 0, scratch.outcomes.len())
        {
            RowsetStep::Row { row, number, index } => {
                let RowSource::Owned(row) = row else {
                    unreachable!("forward-only rows are owned");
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
                        return Err(FetchFailure::posted(SQL_ERROR));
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
    result_set: &mut ResultSet,
    env: &handles::Environment,
    mut page: Page,
    next_start_row: u64,
) -> Result<bool, FetchFailure> {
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
        Err(error) => Err(FetchFailure::Error(OdbcError::new(
            SqlState::GeneralError,
            0,
            format!("Malformed static cursor page: {}", error.message),
        ))),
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
) -> Result<ForwardPage, FetchFailure> {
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
                None => Err(FetchFailure::Error(OdbcError::new(
                    SqlState::GeneralError,
                    0,
                    "The sidecar returned no page for fetch",
                ))),
            }
        }
        Ok(response::Body::Operation(operation)) => Err(FetchFailure::Posted(
            handle_statement_operation(stmt, &operation),
        )),
        Ok(_) => Err(FetchFailure::Error(OdbcError::new(
            SqlState::GeneralError,
            0,
            unexpected_reply_message("fetch"),
        ))),
        Err(error) => Err(FetchFailure::Error(request_failure(
            error,
            SqlState::TimeoutExpired,
            SqlState::CommunicationLinkFailure,
            "",
        ))),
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
) -> Result<Page, FetchFailure> {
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
            None => Err(FetchFailure::Error(OdbcError::new(
                SqlState::GeneralError,
                0,
                "The sidecar returned no page for fetch",
            ))),
        },
        Ok(response::Body::Operation(operation)) => Err(FetchFailure::Posted(
            handle_statement_operation(stmt, &operation),
        )),
        Ok(_) => Err(FetchFailure::Error(OdbcError::new(
            SqlState::GeneralError,
            0,
            unexpected_reply_message("fetch"),
        ))),
        Err(error) => Err(FetchFailure::Error(request_failure(
            error,
            SqlState::TimeoutExpired,
            SqlState::CommunicationLinkFailure,
            "",
        ))),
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
        // `rowset_size` elements. Copying as bytes tolerates a destination
        // that is not aligned for `SQLUSMALLINT`. A zero-length copy is
        // skipped because `copy_nonoverlapping` still requires alignment.
        unsafe {
            let count = scratch.statuses.len();
            if count > 0 {
                std::ptr::copy_nonoverlapping(
                    scratch.statuses.as_ptr().cast::<u8>(),
                    (plan.status_pointer as *mut SQLUSMALLINT).cast::<u8>(),
                    count * std::mem::size_of::<SQLUSMALLINT>(),
                );
            }
        }
    }
    if plan.rows_fetched_pointer != 0 {
        // SAFETY: the application supplied a writable SQLULEN. The cell may
        // be unaligned.
        unsafe {
            (plan.rows_fetched_pointer as *mut SQLULEN)
                .write_unaligned(scratch.outcomes.len() as SQLULEN);
        }
    }
}

/// Record `SQL_NO_DATA` for a fetch that produced no rows, writing 0 to the
/// rows-fetched buffer.
fn fetch_no_data(stmt: &handles::Statement, plan: &FetchPlan<'_>) -> SQLRETURN {
    if plan.rows_fetched_pointer != 0 {
        // SAFETY: the application supplied a writable SQLULEN. The cell may
        // be unaligned.
        unsafe { (plan.rows_fetched_pointer as *mut SQLULEN).write_unaligned(0) };
    }
    stmt.diags().record_return(SQL_NO_DATA);
    SQL_NO_DATA
}

/// Shared validation and dispatch for `SQLFetch`, `SQLFetchScroll`, and
/// `SQLExtendedFetch`.
#[allow(clippy::too_many_lines)]
pub(crate) fn fetch_rowset(
    input: FetchInput<'_>,
    async_reentry: impl FnOnce() -> SQLRETURN + Send + 'static,
) -> Result<SqlOk, OdbcError> {
    let FetchInput {
        statement,
        connection,
        statement_id,
        orientation: orientation_code,
        offset,
        contract,
    } = input;
    let stmt = statement.as_ref();
    let dbc = connection.as_ref();
    clear_statement_diags(stmt);
    if let Some(return_code) = active_phase_gate(stmt) {
        return Ok(SqlOk::Recorded(return_code));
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
            return Err(OdbcError::new(
                SqlState::InvalidCursorState,
                0,
                "Invalid cursor state: the statement has no result set",
            ));
        }
        return Err(missing_cursor_error());
    }

    // `SQLExtendedFetch` cannot be mixed with `SQLFetch`/`SQLFetchScroll` on
    // the same cursor until it is closed (ADR 0010 decision 7).
    let mixed = match fetch_mode {
        FetchMode::None => false,
        FetchMode::Extended => !contract.is_extended(),
        FetchMode::Standard => contract.is_extended(),
    };
    if mixed {
        return Err(OdbcError::new(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: the fetch entrypoints cannot be mixed",
        ));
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
            if cursor_type == CursorType::ForwardOnly || bookmark_mode == BookmarkMode::Off {
                return Err(OdbcError::new(
                    SqlState::FetchTypeOutOfRange,
                    0,
                    "Fetch type out of range: SQL_FETCH_BOOKMARK requires a static cursor with bookmarks",
                ));
            }
            let bookmark = if contract.is_extended() {
                // `SQLExtendedFetch` takes the fixed bookmark by value in
                // FetchOffset; a non-positive value is invalid.
                match u64::try_from(offset) {
                    Ok(value) if value > 0 => value,
                    _ => {
                        return Err(OdbcError::new(
                            SqlState::InvalidBookmarkValue,
                            0,
                            "Invalid bookmark value",
                        ));
                    }
                }
            } else {
                let pointer = stmt.attributes().fetch_bookmark_ptr();
                if pointer == 0 {
                    return Err(OdbcError::new(
                        SqlState::InvalidBookmarkValue,
                        0,
                        "Invalid bookmark value: the bookmark pointer is null",
                    ));
                }
                match bookmark_mode {
                    BookmarkMode::Variable => {
                        // SAFETY: `SQL_ATTR_FETCH_BOOKMARK_PTR` names an
                        // application-owned 8-byte bookmark cell.
                        unsafe { (pointer as *const u64).read_unaligned() }
                    }
                    BookmarkMode::Fixed => {
                        // SAFETY: a fixed bookmark is a 4-byte SQL_C_BOOKMARK
                        // cell owned by the application.
                        unsafe { u64::from((pointer as *const u32).read_unaligned()) }
                    }
                    BookmarkMode::Off => unreachable!(),
                }
            };
            let valid = stmt.cursor_contains_bookmark(bookmark);
            if !valid {
                return Err(OdbcError::new(
                    SqlState::InvalidBookmarkValue,
                    0,
                    "Invalid bookmark value",
                ));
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
            return Err(OdbcError::new(
                SqlState::FetchTypeOutOfRange,
                0,
                "Fetch type out of range: the orientation is invalid",
            ));
        }
    };
    if cursor_type == CursorType::ForwardOnly && orientation != FetchOrientation::Next {
        return Err(OdbcError::new(
            SqlState::FetchTypeOutOfRange,
            0,
            "Fetch type out of range: the cursor is not scrollable",
        ));
    }

    let plan = FetchPlan::new(stmt, contract);
    let bound_columns = plan.bindings.len() + usize::from(plan.bookmark_binding.is_some());
    stmt.diags()
        .set_record_cap(crate::odbc::diag::fetch_record_cap(
            plan.rowset_size,
            bound_columns,
        ));
    // A fetch that reaches the cursor clears the undefined-position marker
    // even when it returns SQL_NO_DATA (ADR 0040 decision 3).
    stmt.clear_bulk_position_undefined();
    if !contract.is_extended()
        && crate::odbc::async_exec::should_start(stmt, dbc)
        && match cursor_type {
            CursorType::ForwardOnly => stmt.forward_fetch_needs_page(plan.rowset_size),
            CursorType::Static => stmt.static_fetch_needs_page(orientation, plan.rowset_size),
        }
    {
        let function = crate::odbc::async_exec::current_function()
            .unwrap_or(crate::odbc::async_exec::EntryFunction::SqlFetch);
        let return_code = crate::odbc::async_exec::start_worker(statement, function, async_reentry);
        return Ok(SqlOk::Recorded(return_code));
    }
    if cursor_type == CursorType::Static {
        fetch_static(stmt, dbc, statement_id, orientation, &plan)
    } else {
        fetch_forward_only(stmt, dbc, statement_id, &plan)
    }
}

/// The scrollable (static snapshot) fetch path (ADR 0010 decisions 3-5).
fn fetch_static(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    orientation: FetchOrientation,
    plan: &FetchPlan<'_>,
) -> Result<SqlOk, OdbcError> {
    // Resolve the new rowset start from the positioned state.
    let bookmark_request = match orientation {
        FetchOrientation::Bookmark { bookmark, offset } => Some((bookmark, offset)),
        _ => None,
    };
    let mut cursor = CursorGuard::take(stmt);
    let outcome = {
        let Some(result_set) = cursor.as_ref() else {
            return Err(missing_cursor_error());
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
            return Ok(SqlOk::Recorded(fetch_no_data(stmt, plan)));
        }
        result_set::OrientationOutcome::AfterEnd => {
            if let Some(result_set) = cursor.as_mut() {
                result_set.cursor.set_position(RowsetPosition::AfterEnd);
                result_set.cursor.clear_current();
            }
            return Ok(SqlOk::Recorded(fetch_no_data(stmt, plan)));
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
            return Err(missing_cursor_error());
        };
        // SAFETY: the application guarantees every bound target is writable
        // for the size its C type selects.
        if let Err(failure) = unsafe { serve_static_buffered_rows(stmt, result_set, &mut state) } {
            return failure.into_result();
        }
    } else {
        let Some(result_set) = cursor.as_mut() else {
            return Err(missing_cursor_error());
        };
        // SAFETY: the application guarantees every bound target is writable
        // for the size its C type selects.
        let fetched = unsafe { fetch_static_remote(stmt, result_set, dbc, stmt_id, &mut state) };
        if let Err(failure) = fetched {
            return failure.into_result();
        }
    }

    if state.scratch.outcomes.is_empty() {
        if let Some(result_set) = cursor.as_mut() {
            result_set.cursor.set_position(RowsetPosition::AfterEnd);
            result_set.cursor.clear_current();
        }
        return Ok(SqlOk::Recorded(fetch_no_data(stmt, plan)));
    }

    // The current row becomes the first row of the new rowset.
    if let Some(first) = state.first_row {
        let Some(result_set) = cursor.as_mut() else {
            return Err(missing_cursor_error());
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
    Ok(SqlOk::Recorded(return_code))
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
) -> Result<(), FetchFailure> {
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
                            result_set.cursor.buffered_row(*page_index)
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
                            let RowSource::Owned(row) = row else {
                                unreachable!("a rowset's first static row is owned");
                            };
                            state.first_row = Some(row);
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
                                Arc::new(result_set.cursor.buffered_row(page_index).clone())
                            }
                        };
                        result_set.cursor.install_rowset_current_shared(row, number);
                        result_set.cursor.mark_current_invalid();
                        return Err(FetchFailure::posted(SQL_ERROR));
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
) -> Result<(), FetchFailure> {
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
                return Err(FetchFailure::Error(OdbcError::new(
                    SqlState::GeneralError,
                    0,
                    format!("Malformed static cursor page: {}", error.message),
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::odbc::handles::EnvReady;
    use crate::odbc::{SQL_HANDLE_DBC, SQL_HANDLE_STMT};
    use crate::sidecar::SidecarConnector;
    use crate::sidecar::test_support::{FakeSidecarClient, FakeSidecarConnector};
    use crate::transport::GrpcClientPlan;
    use flex_odbc_proto::{Cell, HelloResponse, OperationResponse, Value, value};

    fn plan() -> GrpcClientPlan {
        GrpcClientPlan {
            uri_host: "127.0.0.1".to_owned(),
            port: 443,
            server_name: "localhost".to_owned(),
            loopback: true,
            cert_pem: None,
            key_pem: None,
            token: None,
            token_property: None,
            idle_timeout: None,
            pin: None,
            launch: None,
        }
    }

    #[test]
    fn fetch_forward_only_requests_the_next_page_through_the_fake_sidecar() {
        let client = Arc::new(FakeSidecarClient::new());
        client.push_reply(response::Body::Hello(HelloResponse {
            version: crate::ipc::PROTOCOL_VERSION,
            ..Default::default()
        }));
        client.push_reply(response::Body::Operation(OperationResponse {
            success: true,
            ..Default::default()
        }));
        client.push_reply(response::Body::Operation(OperationResponse {
            success: true,
            page: Some(Page {
                rows: vec![Row {
                    bookmark: 0,
                    cells: vec![Cell {
                        null: false,
                        value: Some(Value {
                            kind: Some(value::Kind::Integer(7)),
                        }),
                    }],
                }],
                has_more: false,
                ..Default::default()
            }),
            ..Default::default()
        }));
        let connector: Arc<dyn SidecarConnector> =
            Arc::new(FakeSidecarConnector::new(client.clone()));
        let env_id = handles::alloc_env_with_connector(connector);
        let env = handles::env_object(env_id).expect("env");
        assert_eq!(
            env.establish_with_plan(plan()).expect("establish"),
            EnvReady::Connected
        );
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(1)).expect("dbc");
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        dbc.mark_connected();
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
        let stmt = handles::get_stmt(stmt_id).expect("stmt");
        let mut rows_fetched: SQLULEN = 99;
        let mut row_status = [0 as SQLUSMALLINT; 1];
        stmt.ird()
            .set_rows_processed_ptr(std::ptr::addr_of_mut!(rows_fetched) as usize);
        stmt.ird().set_array_status_ptr(
            std::ptr::addr_of_mut!(row_status).cast::<SQLUSMALLINT>() as usize
        );
        let page = Page {
            rows: Vec::new(),
            has_more: true,
            ..Default::default()
        };
        stmt.install_cursor(ResultSet::new(Default::default(), page));

        let input = FetchInput {
            statement: &stmt,
            connection: &dbc,
            statement_id: stmt_id,
            orientation: SQL_FETCH_NEXT,
            offset: 0,
            contract: FetchContract::Standard,
        };
        let outcome = fetch_rowset(input, || SQL_ERROR).expect("fetch outcome");
        assert!(matches!(outcome, SqlOk::Recorded(SQL_SUCCESS)));
        assert_eq!(rows_fetched, 1);

        let requests = client.requests();
        let fetch = requests
            .iter()
            .find_map(|(_, body)| match body {
                request::Body::Fetch(fetch) => Some(fetch),
                _ => None,
            })
            .expect("fetch request");
        assert_eq!(fetch.connection_id, 1);
        assert_eq!(fetch.statement_id, handles::WireStmtId::from(stmt_id).get());
        assert_eq!(fetch.max_bytes, HOST_PAGE_BYTES);
        assert!(fetch.max_rows > 0);

        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        handles::free_environment_object(&env);
    }
}
