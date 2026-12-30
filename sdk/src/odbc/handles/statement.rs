//! Statement handle.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};

use flex_odbc_proto::{OutputParameter, Page, Result as ResultMeta, Row, SetPosOperation};

use super::connection::Connection;
use super::ids::{DescId, StmtId};
use super::{Descriptor, lock};
use crate::odbc::binding::{ColumnBinding, ParameterBinding};
use crate::odbc::convert::parameter::ParameterArray;
use crate::odbc::descriptor::{DescriptorKind, ParameterMetadata};
use crate::odbc::diag::{DiagSink, SqlState};
use crate::odbc::domain::{Cell, Column};
use crate::odbc::entry_function::EntryFunction;
use crate::odbc::result_set::{
    BookmarkMode, CursorType, FetchMode, FetchOrientation, FetchScratch, ReadState, ResultSet,
    RowsetPosition,
};
use crate::odbc::{
    SQL_ATTR_APP_PARAM_DESC, SQL_ATTR_APP_ROW_DESC, SQL_ATTR_IMP_PARAM_DESC, SQL_ATTR_IMP_ROW_DESC,
    SQL_ERROR, SQL_SUCCESS, SQLINTEGER, SQLLEN, SQLRETURN, SQLSETPOSIROW, SQLSMALLINT,
    SQLUSMALLINT,
};

/// The row count reported when the number of affected or returned rows is not
/// available, as the reference defines it for DML and as the capture reports
/// for a non-empty SELECT and a successful non-query.
pub const UNKNOWN_ROW_COUNT: SQLLEN = -1;

/// The maximum cursor name the captured SQL Server driver accepts. A longer
/// name is rejected with `34000`; the driver never truncates it.
const MAX_CURSOR_NAME_LENGTH: usize = 128;

/// The four `SQLTables` filter arguments as forwarded to the sidecar.
///
/// `None` is the application's null pointer (unconstrained); `Some` carries the
/// application's text, including a valid zero-length string. The host does not
/// interpret the patterns; the backend owns the wildcard and value-list
/// semantics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: Option<String>,
    pub table_type: Option<String>,
}

/// The four `SQLColumns` filter arguments as forwarded to the sidecar.
///
/// `None` is the application's null pointer (unconstrained); `Some` carries the
/// application's text, including a valid zero-length string. The host does not
/// interpret the patterns; the backend owns the literal and wildcard semantics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: Option<String>,
    pub column: Option<String>,
}

/// The three `SQLPrimaryKeys` filter arguments as forwarded to the sidecar.
///
/// `None` is the application's null pointer (unconstrained) for catalog and
/// schema. `table` is required, so it always carries the application's text
/// (including a valid zero-length string). All three are literal values; the
/// backend does not interpret `%` or `_` as wildcards.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrimaryKeyFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: String,
}

/// The three `SQLStatistics` filter arguments plus its `Unique`/`Reserved`
/// options as forwarded to the sidecar.
///
/// `None` is the application's null pointer (unconstrained) for catalog and
/// schema. `table` is required, so it always carries the application's text
/// (including a valid zero-length string). All three are literal values; the
/// backend does not interpret `%` or `_` as wildcards. `unique` and `reserved`
/// carry the `SQL_INDEX_UNIQUE`/`SQL_INDEX_ALL` and `SQL_QUICK`/`SQL_ENSURE`
/// values verbatim.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatisticsFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: String,
    pub unique: u16,
    pub reserved: u16,
}

/// The three `SQLSpecialColumns` name filters plus its `IdentifierType`,
/// `Scope`, and `Nullable` options as forwarded to the sidecar.
///
/// `None` is the application's null pointer (unconstrained) for catalog and
/// schema. `table` is required, so it always carries the application's text
/// (including a valid zero-length string). All three are literal values; the
/// backend does not interpret `%` or `_` as wildcards. `identifier_type`,
/// `scope`, and `nullable` carry the `SQL_BEST_ROWID`/`SQL_ROWVER`,
/// `SQL_SCOPE_*`, and `SQL_NO_NULLS`/`SQL_NULLABLE` values verbatim.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpecialColumnFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: String,
    pub identifier_type: u16,
    pub scope: u16,
    pub nullable: u16,
}

/// The three `SQLProcedures` filter arguments as forwarded to the sidecar.
///
/// `None` is the application's null pointer (unconstrained); `Some` carries the
/// application's text, including a valid zero-length string. The catalog is a
/// literal value while the schema and procedure names are string search
/// patterns; the host does not interpret either, and the backend owns the
/// semantics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProceduresFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub proc: Option<String>,
}

/// The four `SQLProcedureColumns` filter arguments as forwarded to the sidecar.
///
/// `None` is the application's null pointer (unconstrained); `Some` carries the
/// application's text, including a valid zero-length string. The catalog is a
/// literal value while the schema, procedure, and column names are string
/// search patterns; the host does not interpret either, and the backend owns
/// the semantics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcedureColumnFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub proc: Option<String>,
    pub column: Option<String>,
}

/// The three `SQLTablePrivileges` filter arguments as forwarded to the sidecar.
///
/// `None` is the application's null pointer (unconstrained); `Some` carries the
/// application's text, including a valid zero-length string. The catalog is a
/// literal value while the schema and table names are string search patterns;
/// the host does not interpret either, and the backend owns the semantics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TablePrivilegeFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: Option<String>,
}

/// The four `SQLColumnPrivileges` filter arguments as forwarded to the sidecar.
///
/// `None` is the application's null pointer (unconstrained) for catalog, schema,
/// and column. `table` is required, so it always carries the application's text
/// (including a valid zero-length string). The catalog, schema, and table names
/// are literal values while the column name is a string search pattern; the
/// host does not interpret either, and the backend owns the semantics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnPrivilegeFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: String,
    pub column: Option<String>,
}

/// The six `SQLForeignKeys` filter arguments as forwarded to the sidecar.
///
/// `None` is the application's null pointer (unconstrained); `Some` carries the
/// application's text, including a valid zero-length string. The host rejects
/// both table names being null, so at least one table is `Some`. All six are
/// literal values; the backend does not interpret `%` or `_` as wildcards.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForeignKeyFilters {
    pub pk_catalog: Option<String>,
    pub pk_schema: Option<String>,
    pub pk_table: Option<String>,
    pub fk_catalog: Option<String>,
    pub fk_schema: Option<String>,
    pub fk_table: Option<String>,
}

/// An explicitly allocated descriptor associated with an application
/// descriptor attribute, with the registry token `SQLGetStmtAttr` reports.
struct AssociatedDescriptor {
    handle: DescId,
    descriptor: Arc<Descriptor>,
}

/// The execution a data-at-execution parameter set runs when the last value
/// arrives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataAtExecutionTarget {
    /// `SQLExecDirect`: the text is retained until the final `SQLParamData`.
    Direct(String),
    /// `SQLExecute`: the sidecar already holds the prepared text.
    Prepared,
    /// A bound result column's data-at-execution flow (`SQLBulkOperations` or
    /// `SQLSetPos`); the operation runs when the last cell's value arrives.
    Columns(ColumnDaeCompletion),
}

/// One bound result column carrying a data-at-execution value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataAtExecutionColumn {
    /// 0-based rowset element index.
    pub row_index: usize,
    /// 1-based bound result column number.
    pub column: usize,
    /// The bound `TargetValuePtr` token `SQLParamData` reports.
    pub token: usize,
    /// The binding snapshot used for `SQLPutData` chunking and conversion.
    pub binding: ParameterBinding,
}

/// The operation a column data-at-execution session runs when its last value
/// arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnDaeCompletion {
    /// `SQLBulkOperations` with its original operation id.
    Bulk { operation: SQLUSMALLINT },
    /// `SQLSetPos(SQL_ADD)` with the original `RowNumber` and `LockType`.
    SetPosAdd {
        row_number: SQLSETPOSIROW,
        lock_type: SQLUSMALLINT,
    },
    /// Multirow `SQLSetPos(RowNumber = 0)` with the original operation,
    /// rowset position, and lock type.
    SetPosMultirow {
        operation: SetPosOperation,
        position: RowsetPosition,
        lock_type: SQLUSMALLINT,
    },
    /// Single-row `SQLSetPos(SQL_UPDATE)` at the resolved target.
    SetPosUpdate {
        row_number: SQLSETPOSIROW,
        index: usize,
        absolute: usize,
        lock_type: SQLUSMALLINT,
    },
}

/// Assembled column data-at-execution values keyed by
/// `(0-based rowset element, 1-based column number)`; `None` is `SQL_NULL_DATA`.
pub type ColumnDaeValues = BTreeMap<(usize, usize), Option<Vec<u8>>>;

/// One data-at-execution target in an array execute: the original set number
/// and the parameter number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataAtExecutionParameter {
    pub set: usize,
    pub number: usize,
}

/// The host state between a `SQL_NEED_DATA` execute and the final
/// `SQLParamData`.
///
/// No request is sent while this state exists: `SQLParamData` reports each
/// parameter's bound `ParameterValuePtr` token and `SQLPutData` accumulates the
/// value. The final `SQLParamData` builds the parameters and runs the execution.
pub struct DataAtExecutionState {
    /// The execute entrypoint to run at completion.
    pub target: DataAtExecutionTarget,
    /// The APD snapshot taken when the execute returned `SQL_NEED_DATA`.
    pub bindings: Vec<(usize, ParameterBinding)>,
    /// The data-at-execution targets in ascending set and parameter order.
    pub parameters: Vec<DataAtExecutionParameter>,
    /// The parameter-array header state for an array execute.
    pub array: Option<ParameterArray>,
    /// The original set numbers that proceed, in ascending order.
    pub proceeded: Vec<usize>,
    /// The bound result columns in data-at-execution order for a column
    /// session; empty for an execute session.
    pub columns: Vec<DataAtExecutionColumn>,
    /// The position in `parameters` whose value is being supplied.
    current: usize,
    /// Whether the current parameter's token has been returned.
    reported: bool,
    /// The raw bytes accumulated for the current parameter.
    chunks: Vec<u8>,
    /// The current parameter's value is NULL (a `SQL_NULL_DATA` chunk).
    null: bool,
    /// At least one chunk was supplied for the current parameter.
    supplied: bool,
    /// Finalized bytes per parameter (`None` is `SQL_NULL_DATA`), aligned with
    /// `parameters`.
    assembled: Vec<Option<Vec<u8>>>,
    /// Total wire-size lower bound of the parameters finalized so far.
    assembled_wire: usize,
    /// Wire-size lower bound of the current parameter's chunks.
    chunks_wire: usize,
}

/// What one `SQLParamData` call must do.
#[derive(Debug, PartialEq, Eq)]
pub enum ParamDataStep {
    /// Return this parameter's token and wait for its `SQLPutData` chunks.
    NeedData(usize),
    /// Every value is supplied; the caller runs the execution.
    Execute,
}

impl DataAtExecutionState {
    /// Start a single-row data-at-execution session. `parameters` must be
    /// non-empty.
    pub fn new(
        target: DataAtExecutionTarget,
        bindings: Vec<(usize, ParameterBinding)>,
        parameters: Vec<usize>,
    ) -> Self {
        let parameters = parameters
            .into_iter()
            .map(|number| DataAtExecutionParameter { set: 1, number })
            .collect();
        Self::with_parameters(target, bindings, parameters, None, Vec::new())
    }

    /// Start an array data-at-execution session.
    pub fn new_array(
        target: DataAtExecutionTarget,
        bindings: Vec<(usize, ParameterBinding)>,
        parameters: Vec<DataAtExecutionParameter>,
        array: ParameterArray,
        proceeded: Vec<usize>,
    ) -> Self {
        Self::with_parameters(target, bindings, parameters, Some(array), proceeded)
    }

    fn with_parameters(
        target: DataAtExecutionTarget,
        bindings: Vec<(usize, ParameterBinding)>,
        parameters: Vec<DataAtExecutionParameter>,
        array: Option<ParameterArray>,
        proceeded: Vec<usize>,
    ) -> Self {
        let count = parameters.len();
        Self {
            target,
            bindings,
            parameters,
            array,
            proceeded,
            columns: Vec::new(),
            current: 0,
            reported: false,
            chunks: Vec::new(),
            null: false,
            supplied: false,
            assembled: vec![None; count],
            assembled_wire: 0,
            chunks_wire: 0,
        }
    }

    /// Start a column data-at-execution session for a bulk or `SQLSetPos`
    /// operation. `columns` must be non-empty and in token order.
    pub fn new_columns(
        completion: ColumnDaeCompletion,
        columns: Vec<DataAtExecutionColumn>,
    ) -> Self {
        let count = columns.len();
        Self {
            target: DataAtExecutionTarget::Columns(completion),
            bindings: Vec::new(),
            parameters: Vec::new(),
            array: None,
            proceeded: Vec::new(),
            columns,
            current: 0,
            reported: false,
            chunks: Vec::new(),
            null: false,
            supplied: false,
            assembled: vec![None; count],
            assembled_wire: 0,
            chunks_wire: 0,
        }
    }

    /// Report the next token, or switch to execution after the last value.
    pub fn advance(&mut self) -> ParamDataStep {
        if !self.reported {
            self.reported = true;
            return ParamDataStep::NeedData(self.current_token());
        }
        // The application signalled that every chunk for the current parameter
        // has been sent. A NULL value assembles as `None`.
        self.assembled[self.current] = if self.null {
            None
        } else {
            let chunks = std::mem::take(&mut self.chunks);
            self.assembled_wire += self.chunks_wire;
            Some(chunks)
        };
        self.current += 1;
        self.chunks = Vec::new();
        self.chunks_wire = 0;
        self.null = false;
        self.supplied = false;
        if self.current < self.target_count() {
            ParamDataStep::NeedData(self.current_token())
        } else {
            ParamDataStep::Execute
        }
    }

    /// The number of values in the session.
    fn target_count(&self) -> usize {
        if self.columns.is_empty() {
            self.parameters.len()
        } else {
            self.columns.len()
        }
    }

    /// The token for the current target.
    fn current_token(&self) -> usize {
        if let Some(column) = self.columns.get(self.current) {
            return column.token;
        }
        self.token(self.parameters[self.current])
    }

    /// The application's bound `ParameterValuePtr` token for a target.
    ///
    /// For an array execute this is the scalar array address, not an element
    /// (ADR 0029).
    fn token(&self, parameter: DataAtExecutionParameter) -> usize {
        self.bindings
            .iter()
            .find(|(bound, _)| *bound == parameter.number)
            .map_or(0, |(_, binding)| binding.value)
    }

    /// Whether this is a bound-column data-at-execution session.
    pub fn is_column_session(&self) -> bool {
        !self.columns.is_empty()
    }

    /// The assembled column values keyed by `(rowset element, column)`.
    pub fn column_values(&self) -> ColumnDaeValues {
        self.columns
            .iter()
            .zip(self.assembled.iter().cloned())
            .map(|(column, value)| ((column.row_index, column.column), value))
            .collect()
    }

    /// The original set number of the current target.
    pub fn current_set(&self) -> Option<usize> {
        self.parameters
            .get(self.current)
            .map(|parameter| parameter.set)
    }

    /// The parameter-array context, when this is an array execute.
    pub fn array_context(&self) -> Option<(ParameterArray, &[usize])> {
        self.array.map(|array| (array, self.proceeded.as_slice()))
    }

    /// The binding accepted by the `SQLParamData` call just returned, if any.
    pub fn current_binding(&self) -> Option<ParameterBinding> {
        if let Some(column) = self.columns.get(self.current) {
            return Some(column.binding);
        }
        let number = self.parameters.get(self.current)?.number;
        self.bindings
            .iter()
            .find(|(bound, _)| *bound == number)
            .map(|(_, binding)| *binding)
    }

    /// Whether the current parameter's token has been returned.
    pub fn is_reported(&self) -> bool {
        self.reported
    }

    /// Whether at least one chunk was supplied for the current parameter.
    pub fn is_supplied(&self) -> bool {
        self.supplied
    }

    /// Whether the current parameter's value is NULL.
    pub fn is_null(&self) -> bool {
        self.null
    }

    /// The number of raw bytes accumulated for the current parameter.
    pub fn chunks_len(&self) -> usize {
        self.chunks.len()
    }

    /// The total wire-size lower bound of the parameters finalized so far.
    pub fn assembled_wire_len(&self) -> usize {
        self.assembled_wire
    }

    /// The wire-size lower bound of the current parameter's chunks.
    pub fn chunks_wire_len(&self) -> usize {
        self.chunks_wire
    }

    /// Account for a chunk's wire-size lower bound.
    pub fn add_chunk_wire(&mut self, wire: usize) {
        self.chunks_wire += wire;
    }

    /// Append a non-NULL chunk's bytes to the current parameter.
    pub fn append_chunk(&mut self, bytes: &[u8]) {
        self.chunks.extend_from_slice(bytes);
        self.supplied = true;
    }

    /// Record that the current parameter's value is NULL.
    pub fn set_null(&mut self) {
        self.null = true;
        self.supplied = true;
    }

    /// Record a zero-length non-NULL chunk.
    pub fn mark_supplied(&mut self) {
        self.supplied = true;
    }

    /// The assembled values keyed by parameter number; `None` is NULL.
    pub fn assembled_values(&self) -> BTreeMap<usize, Option<Vec<u8>>> {
        self.parameters
            .iter()
            .zip(self.assembled.iter().cloned())
            .map(|(parameter, value)| (parameter.number, value))
            .collect()
    }

    /// The assembled array values keyed by `(original set, parameter number)`.
    pub fn assembled_array_values(&self) -> BTreeMap<(usize, usize), Option<Vec<u8>>> {
        self.parameters
            .iter()
            .zip(self.assembled.iter().cloned())
            .map(|(parameter, value)| ((parameter.set, parameter.number), value))
            .collect()
    }

    /// Whether the current parameter is the last one in the session.
    pub fn is_last_parameter(&self) -> bool {
        self.current + 1 >= self.target_count()
    }

    /// The assembled values including the current parameter's pending chunks.
    pub fn pending_assembled_values(&self) -> BTreeMap<usize, Option<Vec<u8>>> {
        let mut values = self.assembled_values();
        if let Some(parameter) = self.parameters.get(self.current) {
            let value = if self.null {
                None
            } else {
                Some(self.chunks.clone())
            };
            values.insert(parameter.number, value);
        }
        values
    }

    /// The assembled array values including the current parameter's pending
    /// chunks.
    pub fn pending_assembled_array_values(&self) -> BTreeMap<(usize, usize), Option<Vec<u8>>> {
        let mut values = self.assembled_array_values();
        if let Some(parameter) = self.parameters.get(self.current) {
            let value = if self.null {
                None
            } else {
                Some(self.chunks.clone())
            };
            values.insert((parameter.set, parameter.number), value);
        }
        values
    }
}

/// Where an executed statement's result came from.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ExecutedOrigin {
    /// A direct `SQLExecDirect`; the original text is retained while the
    /// cursor is live so `SQLDescribeParam` can parse its markers.
    Direct { query: String },
    /// A prepared `SQLExecute`; the prepared query and columns are retained
    /// so closing the cursor restores the prepared state.
    Prepared { query: String, columns: Vec<Column> },
    /// A catalog call (`SQLTables`, `SQLGetTypeInfo`, ...).
    Catalog,
}

/// The row count cached by an execute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowCount {
    /// A known count, including the driver-defined unknown value.
    Known(SQLLEN),
    /// `SQLMoreResults` positioned on a zero-row searched DML; `SQLRowCount`
    /// reports `SQL_NO_DATA`.
    ZeroRowSearchedDml,
}

impl RowCount {
    fn value(self) -> SQLLEN {
        match self {
            RowCount::Known(count) => count,
            RowCount::ZeroRowSearchedDml => 0,
        }
    }
}

/// The remaining parameter-array sets for `SQLMoreResults` (ADR 0029).
#[derive(Debug, Clone)]
struct ArrayBatch {
    /// Original set numbers in ascending order, including the first set.
    proceeded: Vec<usize>,
    /// The index in `proceeded` of the next set `SQLMoreResults` steps to.
    next: usize,
}

/// The lifecycle state kinds of a statement.
mod lifecycle {
    use super::{Column, DataAtExecutionState, ExecutedOrigin, ResultSet, RowCount};

    /// One lifecycle state of a statement (ODBC Appendix B S1-S10).
    // The state lives behind the statement's mutex and is moved only on a state
    // transition; the executed result set is the dominant state, so boxing it
    // would add an indirection on every access for no benefit.
    #[allow(clippy::large_enum_variant)]
    pub(super) enum StmtState {
        /// Allocated, not prepared or executed.
        Allocated,
        /// A successful prepare installed the query and its IRD; no cursor or
        /// row count exists until an execute runs it.
        Prepared { query: String, columns: Vec<Column> },
        /// A successful execute installed the row count and, for a result set,
        /// the cursor. `cursor_checked_out` is set while a fetch holds the
        /// cursor outside the statement lock; the cursor stays open.
        Executed {
            origin: ExecutedOrigin,
            row_count: RowCount,
            cursor: Option<ResultSet>,
            cursor_checked_out: bool,
        },
        /// An execute request is in flight; `prior` is the state to restore
        /// when the request finishes. Cancel is allowed in this state.
        Executing { prior: Box<StmtState> },
        /// A prepare request is in flight; `prior` is the state to restore
        /// when the request finishes.
        Preparing { prior: Box<StmtState> },
        /// A data-at-execution session is active; `prior` is the state to
        /// restore when the session ends without executing.
        NeedData {
            prior: Box<StmtState>,
            dae: DataAtExecutionState,
        },
    }

    impl StmtState {
        /// The state beneath any active data-at-execution session.
        pub(super) fn effective(&self) -> &StmtState {
            match self {
                StmtState::NeedData { prior, .. } => prior.effective(),
                other => other,
            }
        }

        /// The mutable state beneath any active data-at-execution session.
        pub(super) fn effective_mut(&mut self) -> &mut StmtState {
            match self {
                StmtState::NeedData { prior, .. } => prior.effective_mut(),
                other => other,
            }
        }

        /// The state beneath any active in-flight wrapper (`NeedData`,
        /// `Executing`, or `Preparing`), so the prior cursor stays visible
        /// while a request is in flight.
        pub(super) fn underlying(&self) -> &StmtState {
            match self {
                StmtState::NeedData { prior, .. }
                | StmtState::Executing { prior }
                | StmtState::Preparing { prior } => prior.underlying(),
                other => other,
            }
        }
    }
}

use lifecycle::StmtState as StmtStateKind;

/// The statement lifecycle state (ODBC Appendix B S1-S10) plus a generation
/// that advances on every mutation, so a cursor checked out for I/O restores
/// only into the state it was taken from (DP1).
struct StmtState {
    state: StmtStateKind,
    generation: u64,
}

impl StmtState {
    fn new(state: StmtStateKind) -> Self {
        Self {
            state,
            generation: 0,
        }
    }

    /// Advance the generation after a state mutation.
    fn bump(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    /// Replace the lifecycle state and advance the generation.
    fn set(&mut self, state: StmtStateKind) {
        self.state = state;
        self.bump();
    }
}

impl std::ops::Deref for StmtState {
    type Target = StmtStateKind;

    fn deref(&self) -> &StmtStateKind {
        &self.state
    }
}

/// Apply `f` to the state beneath any active data-at-execution session,
/// preserving the session wrapper.
fn update_effective(state: &mut StmtState, f: impl FnOnce(StmtStateKind) -> StmtStateKind) {
    update_effective_inner(&mut state.state, f);
    state.bump();
}

fn update_effective_inner(
    state: &mut StmtStateKind,
    f: impl FnOnce(StmtStateKind) -> StmtStateKind,
) {
    let current = std::mem::replace(state, StmtStateKind::Allocated);
    *state = match current {
        StmtStateKind::NeedData { prior, dae } => {
            let mut inner = *prior;
            update_effective_inner(&mut inner, f);
            StmtStateKind::NeedData {
                prior: Box::new(inner),
                dae,
            }
        }
        other => f(other),
    };
}

/// Reset the execution fields of `state`, keeping any prepared query.
fn reset_state(state: StmtStateKind) -> StmtStateKind {
    match state {
        StmtStateKind::NeedData { prior, .. }
        | StmtStateKind::Executing { prior }
        | StmtStateKind::Preparing { prior } => reset_state(*prior),
        StmtStateKind::Executed {
            origin: ExecutedOrigin::Prepared { query, columns },
            ..
        } => StmtStateKind::Prepared { query, columns },
        StmtStateKind::Executed { .. } => StmtStateKind::Allocated,
        other @ StmtStateKind::Prepared { .. } => other,
        StmtStateKind::Allocated => StmtStateKind::Allocated,
    }
}

/// What one `SQLParamData` call must do after advancing the session.
pub enum ParamDataOutcome {
    /// Return this parameter's token and wait for its `SQLPutData` chunks.
    NeedData(usize),
    /// Every value is supplied; the caller runs the execution with this state.
    Execute(Box<DataAtExecutionState>),
}

/// The `SQL_ATTR_ROW_NUMBER` report for the open cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowNumberState {
    /// No cursor is open, or the cursor is before the first row or past the
    /// end of the result set (`24000`).
    NotPositioned,
    /// The current row was deleted or could not be fetched (`HY109`).
    Invalid,
    /// The cursor is positioned on this 1-based row.
    Positioned(usize),
}

/// One pending streamed output parameter and its read state.
#[derive(Debug, Clone)]
pub struct StreamedParameter {
    pub number: usize,
    pub token: usize,
    pub value_type: SQLSMALLINT,
    pub parameter_type: SQLSMALLINT,
    pub decimal_digits: SQLLEN,
    pub value: Option<Cell>,
    pub read_state: Option<ReadState>,
}

/// One result set's (or parameter set's) pending streamed outputs and the
/// deferred bound output write-back for that set.
#[derive(Debug, Clone)]
pub struct StreamedSet {
    pub parameters: Vec<StreamedParameter>,
    pub current: Option<usize>,
    pub completed: bool,
    pub bound_bindings: Vec<(usize, ParameterBinding)>,
    pub bound_outputs: Vec<OutputParameter>,
}

/// The pending streamed-output phase of a statement.
#[derive(Debug)]
pub(super) struct StreamedState {
    pub sets: Vec<StreamedSet>,
    pub set_index: usize,
    pub active: bool,
}

/// The result of one streamed `SQLParamData` step.
pub enum StreamedParamDataStep {
    /// Report the token for this parameter; its value can now be read.
    Token { number: usize, token: usize },
    /// The set's final `SQLParamData`: write these deferred bound outputs.
    Complete {
        bindings: Vec<(usize, ParameterBinding)>,
        outputs: Vec<OutputParameter>,
        last: bool,
    },
    /// No active streamed parameter is awaiting a call.
    SequenceError,
}

/// Where a requested parameter number sits relative to the active streamed
/// phase.
pub enum StreamedOrdinal {
    Current,
    Passed,
    Future,
    NotIssued,
}

/// The state of a statement's asynchronous operation, as observed by a poll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AsyncPoll {
    /// No asynchronous operation is in progress.
    None,
    /// The worker is still running.
    Running,
    /// The worker finished with this return code; the record was cleared.
    Done(SQLRETURN),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AsyncStatus {
    running: bool,
    return_code: SQLRETURN,
}

/// One statement-level asynchronous operation.
#[derive(Debug, Clone, Copy)]
struct AsyncOperation {
    tag: EntryFunction,
    status: AsyncStatus,
}

/// Per-statement cache of successful `SQLDescribeParam` metadata, keyed by
/// 1-based parameter number for the current prepared or direct-executed query.
/// The generation rejects a reply that arrives after an invalidation.
#[derive(Default)]
struct DescribeParamCache {
    generation: u64,
    entries: HashMap<SQLUSMALLINT, ParameterMetadata>,
}

pub struct Statement {
    connection: Arc<Connection>,
    /// This statement's registry token.
    handle: StmtId,
    /// The statement lifecycle state (ODBC Appendix B S1-S10).
    state: Mutex<StmtState>,
    /// Application row descriptor.
    ard: Arc<Descriptor>,
    /// Application parameter descriptor.
    apd: Arc<Descriptor>,
    /// Implementation row descriptor.
    ird: Arc<Descriptor>,
    /// Implementation parameter descriptor.
    ipd: Arc<Descriptor>,
    /// The registry tokens for the four implicit descriptors, or zero before
    /// the registry assigns them. They are read by `SQLGetStmtAttr` and removed
    /// from the registry when the statement goes away.
    descriptor_handles: [AtomicUsize; 4],
    /// The explicit descriptor associated with `SQL_ATTR_APP_ROW_DESC`, if any.
    /// The implicit ARD stays in `ard` so the statement can revert to it.
    app_row_desc: Mutex<Option<AssociatedDescriptor>>,
    /// The explicit descriptor associated with `SQL_ATTR_APP_PARAM_DESC`, if
    /// any. The implicit APD stays in `apd` for the same revert.
    app_param_desc: Mutex<Option<AssociatedDescriptor>>,
    /// Host-local `SQLSetStmtAttr`/`SQLGetStmtAttr` state.
    attributes: crate::odbc::attributes::StatementAttributes,
    /// The cursor name set by `SQLSetCursorName`. It survives prepare,
    /// execute, and cursor close, and is replaced by a rename; the statement
    /// free drops it.
    cursor_name: Mutex<Option<String>>,
    /// The driver-generated `SQL_CUR`-prefixed name `SQLGetCursorName` reports
    /// when `SQLSetCursorName` has not set one. It is fixed for the statement's
    /// lifetime, so a later call returns the same name, and freeing the
    /// statement drops it.
    generated_cursor_name: String,
    /// The per-fetch outcome and row-status buffers, reused across calls. A
    /// fetch takes them out for its duration and returns them, so the lock is
    /// never held across I/O.
    fetch_scratch: Mutex<FetchScratch>,
    /// The per-fetch bound-column list, reused across calls. A fetch takes it
    /// out, fills it from the ARD, and returns it, so the lock is never held
    /// across the fetch.
    fetch_bindings: Mutex<Vec<(usize, ColumnBinding)>>,
    /// Successful `SQLDescribeParam` metadata for the current query. The lock
    /// guards only the map and generation, never a round trip.
    describe_param_cache: Mutex<DescribeParamCache>,
    /// The `SQL_DIAG_ROW_COUNT` header field: the last execute's row count,
    /// reset to 0 at the start of every nondiagnostic statement call.
    diag_row_count: AtomicIsize,
    /// The parameter-array sets remaining for `SQLMoreResults` (ADR 0029).
    array_batch: Mutex<Option<ArrayBatch>>,
    /// The ODBC 3.8 streamed-output parameter phase.
    streamed: Mutex<Option<StreamedState>>,
    /// Set after a wire-reaching `SQLBulkOperations` until the next fetch,
    /// cursor close, execute, or prepare (ADR 0040).
    bulk_position_undefined: AtomicBool,
    /// Whether an executed statement's cursor was closed, so a later
    /// `SQLBulkOperations` reports `24000` instead of `HY010` (ADR 0040 step 3).
    closed_after_execute: AtomicBool,
    /// The statement-level asynchronous operation in flight, if any.
    async_op: Mutex<Option<AsyncOperation>>,
    diags: DiagSink,
}

/// Which in-flight state an [`InFlightGuard`] wraps.
#[derive(Clone, Copy)]
enum InFlightKind {
    Executing,
    Preparing,
}

/// Restores the statement state wrapped by
/// [`Statement::begin_executing_guard`] or
/// [`Statement::begin_preparing_guard`]. Dropping an active guard restores the
/// prior state; [`Self::finish`] restores it explicitly and disarms the drop.
pub(crate) struct InFlightGuard<'a> {
    statement: &'a Statement,
    kind: InFlightKind,
    active: bool,
}

impl InFlightGuard<'_> {
    /// Restore the prior state and disarm the guard.
    pub(crate) fn finish(mut self) {
        self.restore();
    }

    fn restore(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        match self.kind {
            InFlightKind::Executing => {
                self.statement.finish_executing();
            }
            InFlightKind::Preparing => {
                self.statement.finish_preparing();
            }
        }
    }
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        self.restore();
    }
}

impl Statement {
    pub(crate) fn new(handle: StmtId, connection: Arc<Connection>) -> Self {
        Self {
            connection,
            handle,
            state: Mutex::new(StmtState::new(StmtStateKind::Allocated)),
            ard: Arc::new(Descriptor::implicit(DescriptorKind::Ard, handle)),
            apd: Arc::new(Descriptor::implicit(DescriptorKind::Apd, handle)),
            ird: Arc::new(Descriptor::implicit(DescriptorKind::Ird, handle)),
            ipd: Arc::new(Descriptor::implicit(DescriptorKind::Ipd, handle)),
            descriptor_handles: std::array::from_fn(|_| AtomicUsize::new(0)),
            app_row_desc: Mutex::new(None),
            app_param_desc: Mutex::new(None),
            attributes: crate::odbc::attributes::StatementAttributes::new(),
            cursor_name: Mutex::new(None),
            generated_cursor_name: generated_cursor_name(handle.get()),
            fetch_scratch: Mutex::new(FetchScratch::default()),
            fetch_bindings: Mutex::new(Vec::new()),
            describe_param_cache: Mutex::new(DescribeParamCache::default()),
            diag_row_count: AtomicIsize::new(0),
            array_batch: Mutex::new(None),
            streamed: Mutex::new(None),
            bulk_position_undefined: AtomicBool::new(false),
            closed_after_execute: AtomicBool::new(false),
            async_op: Mutex::new(None),
            diags: DiagSink::new(),
        }
    }

    /// Whether this statement has an asynchronous operation in flight.
    pub(crate) fn has_async_in_flight(&self) -> bool {
        lock(&self.async_op).is_some()
    }

    /// The original function of the in-flight asynchronous operation.
    pub(crate) fn async_tag(&self) -> Option<EntryFunction> {
        lock(&self.async_op).map(|operation| operation.tag)
    }

    /// Record the start of an asynchronous operation. Returns false when one
    /// is already in flight.
    pub(crate) fn begin_async(&self, tag: EntryFunction) -> bool {
        let mut slot = lock(&self.async_op);
        if slot.is_some() {
            return false;
        }
        *slot = Some(AsyncOperation {
            tag,
            status: AsyncStatus {
                running: true,
                return_code: 0,
            },
        });
        true
    }

    /// Undo [`Self::begin_async`] when the worker could not be started.
    pub(crate) fn clear_async(&self) {
        *lock(&self.async_op) = None;
    }

    /// Record the worker's final return code.
    pub(crate) fn finish_async(&self, return_code: SQLRETURN) {
        if let Some(operation) = lock(&self.async_op).as_mut() {
            operation.status = AsyncStatus {
                running: false,
                return_code,
            };
        }
    }

    /// Poll the in-flight asynchronous operation. A completed operation is
    /// removed on first delivery.
    pub(crate) fn poll_async(&self) -> AsyncPoll {
        let mut slot = lock(&self.async_op);
        let Some(operation) = slot.as_ref() else {
            return AsyncPoll::None;
        };
        if operation.status.running {
            return AsyncPoll::Running;
        }
        let code = operation.status.return_code;
        *slot = None;
        AsyncPoll::Done(code)
    }

    /// The connection this statement belongs to.
    pub(crate) fn connection(&self) -> &Arc<Connection> {
        &self.connection
    }

    /// This statement's registry token.
    pub(crate) fn handle(&self) -> StmtId {
        self.handle
    }

    /// The application row descriptor.
    pub fn ard(&self) -> &Arc<Descriptor> {
        &self.ard
    }

    /// The application parameter descriptor.
    pub fn apd(&self) -> &Arc<Descriptor> {
        &self.apd
    }

    /// The implementation row descriptor.
    pub fn ird(&self) -> &Arc<Descriptor> {
        &self.ird
    }

    /// The implementation parameter descriptor.
    pub fn ipd(&self) -> &Arc<Descriptor> {
        &self.ipd
    }

    /// Host-local `SQLSetStmtAttr`/`SQLGetStmtAttr` state.
    pub fn attributes(&self) -> &crate::odbc::attributes::StatementAttributes {
        &self.attributes
    }

    /// The statement's diagnostic sink.
    pub fn diags(&self) -> &DiagSink {
        &self.diags
    }

    /// Reset the `SQL_DIAG_ROW_COUNT` header field to 0. Called at the start
    /// of every nondiagnostic statement call.
    pub fn reset_diag_row_count(&self) {
        self.diag_row_count.store(0, Ordering::Relaxed);
    }

    /// Record the `SQL_DIAG_ROW_COUNT` header field after an execute.
    fn set_diag_row_count(&self, value: SQLLEN) {
        self.diag_row_count.store(value, Ordering::Relaxed);
    }

    /// The `SQL_DIAG_ROW_COUNT` header field: the last execute's row count
    /// while the statement is in S4/S5 (Executed), `None` in S1/S2/S3/S8-S10.
    pub fn diag_row_count(&self) -> Option<SQLLEN> {
        match &lock(&self.state).state {
            StmtStateKind::Executed { .. } => Some(self.diag_row_count.load(Ordering::Relaxed)),
            _ => None,
        }
    }

    /// Whether a cursor is open on the statement. The cursor stays open while
    /// a request is in flight or a data-at-execution session is active.
    pub fn has_open_cursor(&self) -> bool {
        matches!(
            lock(&self.state).state.underlying(),
            StmtStateKind::Executed {
                cursor: Some(_),
                ..
            } | StmtStateKind::Executed {
                cursor_checked_out: true,
                ..
            }
        )
    }

    /// Return `SQL_ERROR`/`24000` when a cursor is open, otherwise
    /// `SQL_SUCCESS`.
    pub fn ensure_no_open_cursor(&self) -> SQLRETURN {
        if self.has_open_cursor() {
            self.diags.open_cursor();
            SQL_ERROR
        } else {
            SQL_SUCCESS
        }
    }

    /// Take the open cursor out of the statement so the caller can do I/O
    /// without holding the state lock. The caller returns it with
    /// [`Self::restore_cursor`] and the generation captured here.
    pub fn take_cursor(&self) -> (Option<ResultSet>, u64) {
        let mut state = lock(&self.state);
        let cursor = match state.state.effective_mut() {
            StmtStateKind::Executed {
                cursor,
                cursor_checked_out,
                ..
            } => {
                let taken = cursor.take();
                if taken.is_some() {
                    *cursor_checked_out = true;
                }
                taken
            }
            _ => None,
        };
        if cursor.is_some() {
            state.bump();
        }
        (cursor, state.generation)
    }

    /// Discard the open cursor instead of checking it out for I/O. Returns
    /// whether a cursor was dropped. Unlike [`Self::take_cursor`], the cursor
    /// is not restored with [`Self::restore_cursor`].
    pub fn drop_cursor(&self) -> bool {
        let mut state = lock(&self.state);
        let dropped = match state.state.effective_mut() {
            StmtStateKind::Executed {
                cursor,
                cursor_checked_out,
                ..
            } if cursor.is_some() || *cursor_checked_out => {
                *cursor = None;
                *cursor_checked_out = false;
                true
            }
            _ => false,
        };
        if dropped {
            state.bump();
        }
        dropped
    }

    /// Return a cursor taken by [`Self::take_cursor`] at `generation`. When the
    /// state changed while the cursor was out, the cursor is dropped instead
    /// of overwriting the newer state.
    pub fn restore_cursor(&self, cursor: Option<ResultSet>, generation: u64) {
        let Some(cursor) = cursor else {
            return;
        };
        let mut state = lock(&self.state);
        if state.generation != generation {
            return;
        }
        let restored = match state.state.effective_mut() {
            StmtStateKind::Executed { cursor: slot, .. } => {
                *slot = Some(cursor);
                true
            }
            _ => false,
        };
        if restored {
            state.bump();
        }
    }

    /// Install a cursor on the statement, replacing any current cursor.
    pub fn install_cursor(&self, cursor: ResultSet) {
        let mut state = lock(&self.state);
        update_effective(&mut state, |current| match current {
            StmtStateKind::Executed {
                origin, row_count, ..
            } => StmtStateKind::Executed {
                origin,
                row_count,
                cursor: Some(cursor),
                cursor_checked_out: false,
            },
            StmtStateKind::Prepared { query, columns } => StmtStateKind::Executed {
                origin: ExecutedOrigin::Prepared { query, columns },
                row_count: RowCount::Known(UNKNOWN_ROW_COUNT),
                cursor: Some(cursor),
                cursor_checked_out: false,
            },
            StmtStateKind::Allocated => StmtStateKind::Executed {
                origin: ExecutedOrigin::Catalog,
                row_count: RowCount::Known(UNKNOWN_ROW_COUNT),
                cursor: Some(cursor),
                cursor_checked_out: false,
            },
            StmtStateKind::NeedData { .. } => unreachable!("effective state is never NeedData"),
            StmtStateKind::Executing { .. } | StmtStateKind::Preparing { .. } => {
                unreachable!("effective state is never Executing or Preparing")
            }
        });
    }

    /// Record the registry tokens for the four implicit descriptors. The
    /// registry assigns them immediately after the statement is registered.
    pub fn set_descriptor_handles(&self, handles: [usize; 4]) {
        for (slot, handle) in self.descriptor_handles.iter().zip(handles) {
            slot.store(handle, Ordering::Release);
        }
    }

    /// The capacity and address of the reused per-fetch outcome and row-status
    /// scratch buffers, as `((capacity, address), (capacity, address))`. A test
    /// observes that a later fetch keeps both.
    pub fn fetch_scratch_snapshot(&self) -> ((usize, usize), (usize, usize)) {
        let scratch = lock(&self.fetch_scratch);
        (
            (
                scratch.outcomes.capacity(),
                scratch.outcomes.as_ptr() as usize,
            ),
            (
                scratch.statuses.capacity(),
                scratch.statuses.as_ptr() as usize,
            ),
        )
    }

    /// Take the per-fetch scratch buffers for one fetch, clearing them for
    /// reuse. The caller returns them with [`Self::restore_fetch_scratch`].
    pub(crate) fn take_fetch_scratch(&self) -> FetchScratch {
        let mut scratch = lock(&self.fetch_scratch);
        let mut taken = std::mem::take(&mut *scratch);
        taken.outcomes.clear();
        taken.statuses.clear();
        taken.marks.clear();
        taken
    }

    /// Return the scratch buffers after a fetch so a later fetch reuses them.
    pub(crate) fn restore_fetch_scratch(&self, scratch: FetchScratch) {
        *lock(&self.fetch_scratch) = scratch;
    }

    /// The capacity and address of the reused per-fetch binding buffer. A test
    /// observes that a later fetch keeps both.
    pub fn fetch_bindings_snapshot(&self) -> (usize, usize) {
        let bindings = lock(&self.fetch_bindings);
        (bindings.capacity(), bindings.as_ptr() as usize)
    }

    /// Take the per-fetch binding buffer for one fetch, clearing it for reuse.
    /// The caller returns it with [`Self::restore_fetch_bindings`].
    pub(crate) fn take_fetch_bindings(&self) -> Vec<(usize, ColumnBinding)> {
        let mut bindings = lock(&self.fetch_bindings);
        let mut taken = std::mem::take(&mut *bindings);
        taken.clear();
        taken
    }

    /// Return the binding buffer after a fetch so a later fetch reuses it.
    pub(crate) fn restore_fetch_bindings(&self, bindings: Vec<(usize, ColumnBinding)>) {
        *lock(&self.fetch_bindings) = bindings;
    }

    /// The implicit descriptor token for `SQL_ATTR_APP_ROW_DESC`,
    /// `SQL_ATTR_APP_PARAM_DESC`, `SQL_ATTR_IMP_ROW_DESC`, or
    /// `SQL_ATTR_IMP_PARAM_DESC`; `None` for any other attribute.
    pub fn implicit_descriptor_handle(&self, attribute: SQLINTEGER) -> Option<usize> {
        let index = match attribute {
            SQL_ATTR_APP_ROW_DESC => 0,
            SQL_ATTR_APP_PARAM_DESC => 1,
            SQL_ATTR_IMP_ROW_DESC => 2,
            SQL_ATTR_IMP_PARAM_DESC => 3,
            _ => return None,
        };
        let handle = self.descriptor_handles[index].load(Ordering::Acquire);
        (handle != 0).then_some(handle)
    }

    /// The descriptor token `SQLGetStmtAttr` reports for one of the four
    /// descriptor attributes: the associated explicit token for an application
    /// descriptor, otherwise the implicit token.
    pub fn descriptor_handle(&self, attribute: SQLINTEGER) -> Option<usize> {
        let associated = match attribute {
            SQL_ATTR_APP_ROW_DESC => lock(&self.app_row_desc).as_ref().map(|a| a.handle.get()),
            SQL_ATTR_APP_PARAM_DESC => lock(&self.app_param_desc).as_ref().map(|a| a.handle.get()),
            _ => None,
        };
        associated.or_else(|| self.implicit_descriptor_handle(attribute))
    }

    /// The descriptor the statement currently uses for `SQL_ATTR_APP_ROW_DESC`:
    /// the associated explicit ARD when one is set, otherwise the implicit ARD.
    pub fn effective_ard(&self) -> Arc<Descriptor> {
        lock(&self.app_row_desc).as_ref().map_or_else(
            || self.ard.clone(),
            |associated| associated.descriptor.clone(),
        )
    }

    /// The descriptor the statement currently uses for `SQL_ATTR_APP_PARAM_DESC`:
    /// the associated explicit APD when one is set, otherwise the implicit APD.
    pub fn effective_apd(&self) -> Arc<Descriptor> {
        lock(&self.app_param_desc).as_ref().map_or_else(
            || self.apd.clone(),
            |associated| associated.descriptor.clone(),
        )
    }

    /// The page size the host requests from the sidecar.
    ///
    /// It is the larger of the application's row-array size and `PAGE_SIZE`, so
    /// a single-row fetch still buffers a full page, clamped to the protocol
    /// maximum.
    pub fn page_rows(&self) -> u32 {
        let array_size = self.effective_ard().array_size();
        let rows = u32::try_from(array_size).unwrap_or(u32::MAX);
        rows.max(crate::odbc::PAGE_SIZE)
            .clamp(1, flex_odbc_proto::PROTOCOL_MAX_ROWS)
    }

    /// Associate an explicitly allocated descriptor with one application
    /// descriptor attribute.
    ///
    /// The descriptor token's liveness is re-checked under the association
    /// slot lock, so a concurrent `free_desc` either removes the token first
    /// (this returns `false` and stores nothing) or dissociates the statement
    /// after this store. Returns `false` when the descriptor is not live.
    pub fn associate_app_descriptor(
        &self,
        attribute: SQLINTEGER,
        handle: DescId,
        descriptor: Arc<Descriptor>,
    ) -> bool {
        let slot = match attribute {
            SQL_ATTR_APP_ROW_DESC => &self.app_row_desc,
            SQL_ATTR_APP_PARAM_DESC => &self.app_param_desc,
            _ => return false,
        };
        let mut association = lock(slot);
        if !super::registry::is_live(handle.get()) {
            return false;
        }
        *association = Some(AssociatedDescriptor { handle, descriptor });
        true
    }

    /// Revert one application descriptor attribute to its implicit descriptor.
    pub fn clear_app_descriptor(&self, attribute: SQLINTEGER) {
        let slot = match attribute {
            SQL_ATTR_APP_ROW_DESC => &self.app_row_desc,
            SQL_ATTR_APP_PARAM_DESC => &self.app_param_desc,
            _ => return,
        };
        *lock(slot) = None;
    }

    /// Drop this statement's association to the descriptor token `handle`,
    /// reverting the affected attribute to its implicit descriptor. Called when
    /// an explicit descriptor is freed while the statement is still live.
    pub fn dissociate_descriptor(&self, handle: DescId) {
        for slot in [&self.app_row_desc, &self.app_param_desc] {
            let mut association = lock(slot);
            if association
                .as_ref()
                .is_some_and(|associated| associated.handle == handle)
            {
                *association = None;
            }
        }
    }

    /// Every non-zero implicit descriptor token, for registry teardown.
    pub fn descriptor_handles(&self) -> [usize; 4] {
        std::array::from_fn(|index| self.descriptor_handles[index].load(Ordering::Acquire))
    }

    /// Mark the statement unexecuted before a new execution starts or when the
    /// cursor is closed, discarding the cached row count.
    pub fn reset_execution(&self) {
        let mut state = lock(&self.state);
        let current = std::mem::replace(&mut state.state, StmtStateKind::Allocated);
        state.set(reset_state(current));
        *lock(&self.array_batch) = None;
        self.bulk_position_undefined.store(false, Ordering::Release);
        self.closed_after_execute.store(false, Ordering::Release);
    }

    /// Wrap the current state in `Executing` for the duration of an execute
    /// request. Returns false and leaves the state unchanged when already
    /// executing.
    pub fn begin_executing(&self) -> bool {
        let mut state = lock(&self.state);
        if matches!(state.state.effective(), StmtStateKind::Executing { .. }) {
            return false;
        }
        let prior = std::mem::replace(&mut state.state, StmtStateKind::Allocated);
        state.set(StmtStateKind::Executing {
            prior: Box::new(prior),
        });
        true
    }

    /// Restore the state wrapped by [`Self::begin_executing`]. Returns false
    /// when the statement is not executing.
    pub fn finish_executing(&self) -> bool {
        let mut state = lock(&self.state);
        match std::mem::replace(&mut state.state, StmtStateKind::Allocated) {
            StmtStateKind::Executing { prior } => {
                state.set(*prior);
                true
            }
            other => {
                state.state = other;
                false
            }
        }
    }

    /// Whether an execute request is in flight.
    pub fn is_executing(&self) -> bool {
        matches!(
            lock(&self.state).effective(),
            StmtStateKind::Executing { .. }
        )
    }

    /// Wrap the current state in `Preparing` for the duration of a prepare
    /// request. Returns false and leaves the state unchanged when already
    /// preparing.
    pub fn begin_preparing(&self) -> bool {
        let mut state = lock(&self.state);
        if matches!(state.state.effective(), StmtStateKind::Preparing { .. }) {
            return false;
        }
        let prior = std::mem::replace(&mut state.state, StmtStateKind::Allocated);
        state.set(StmtStateKind::Preparing {
            prior: Box::new(prior),
        });
        true
    }

    /// Restore the state wrapped by [`Self::begin_preparing`]. Returns false
    /// when the statement is not preparing.
    pub fn finish_preparing(&self) -> bool {
        let mut state = lock(&self.state);
        match std::mem::replace(&mut state.state, StmtStateKind::Allocated) {
            StmtStateKind::Preparing { prior } => {
                state.set(*prior);
                true
            }
            other => {
                state.state = other;
                false
            }
        }
    }

    /// Whether a prepare request is in flight.
    pub fn is_preparing(&self) -> bool {
        matches!(
            lock(&self.state).effective(),
            StmtStateKind::Preparing { .. }
        )
    }

    /// Wrap the state in `Executing` for the duration of an execute request;
    /// dropping the returned guard restores the prior state. The guard is
    /// inactive when an execute is already in flight.
    pub(crate) fn begin_executing_guard(&self) -> InFlightGuard<'_> {
        let active = self.begin_executing();
        InFlightGuard {
            statement: self,
            kind: InFlightKind::Executing,
            active,
        }
    }

    /// Wrap the state in `Preparing` for the duration of a prepare request;
    /// dropping the returned guard restores the prior state. The guard is
    /// inactive when a prepare is already in flight.
    pub(crate) fn begin_preparing_guard(&self) -> InFlightGuard<'_> {
        let active = self.begin_preparing();
        InFlightGuard {
            statement: self,
            kind: InFlightKind::Preparing,
            active,
        }
    }

    /// Whether an executed statement's cursor was closed and no new execution
    /// or prepare has reset it (ADR 0040 step 3).
    pub fn closed_after_execute(&self) -> bool {
        self.closed_after_execute.load(Ordering::Acquire)
    }

    /// Whether a wire-reaching bulk operation left the block position
    /// undefined (ADR 0040).
    pub fn bulk_position_undefined(&self) -> bool {
        self.bulk_position_undefined.load(Ordering::Acquire)
    }

    /// Record that a wire-reaching bulk operation left the position undefined.
    pub fn set_bulk_position_undefined(&self) {
        self.bulk_position_undefined.store(true, Ordering::Release);
    }

    /// Clear the undefined-position marker (a fetch or cursor close).
    pub fn clear_bulk_position_undefined(&self) {
        self.bulk_position_undefined.store(false, Ordering::Release);
    }

    /// Record the proceeded sets of a successful parameter-array execute so
    /// `SQLMoreResults` can map each batch item to its original set number.
    pub fn set_array_batch(&self, proceeded: Vec<usize>) {
        *lock(&self.array_batch) = if proceeded.len() > 1 {
            Some(ArrayBatch { proceeded, next: 1 })
        } else {
            None
        };
    }

    /// The original set number of the next parameter-array batch item, if any.
    pub fn advance_array_batch(&self) -> Option<usize> {
        let mut batch = lock(&self.array_batch);
        let batch = batch.as_mut()?;
        let set = *batch.proceeded.get(batch.next)?;
        batch.next += 1;
        Some(set)
    }

    /// Discard the parameter-array batch tracking.
    pub fn clear_array_batch(&self) {
        *lock(&self.array_batch) = None;
    }

    /// Install the pending streamed-output sets for a successful execute. An
    /// empty list clears any previous state.
    pub fn install_streamed_outputs(&self, sets: Vec<StreamedSet>, active: bool) {
        *lock(&self.streamed) = if sets.is_empty() {
            None
        } else {
            Some(StreamedState {
                sets,
                set_index: 0,
                active,
            })
        };
    }

    /// Whether the statement is currently in the streamed-output phase.
    pub fn has_streamed_phase(&self) -> bool {
        lock(&self.streamed)
            .as_ref()
            .is_some_and(|state| state.active)
    }

    /// Whether streamed outputs are pending, active or waiting for
    /// `SQLMoreResults` to finish the batch.
    pub fn has_streamed_pending(&self) -> bool {
        lock(&self.streamed).is_some()
    }

    /// Activate a pending streamed phase after the batch is drained.
    pub fn activate_streamed(&self) -> bool {
        let mut guard = lock(&self.streamed);
        let Some(state) = guard.as_mut() else {
            return false;
        };
        state.active = true;
        !state.sets.is_empty()
    }

    /// Discard the pending streamed outputs without writing bindings back.
    pub fn discard_streamed(&self) {
        *lock(&self.streamed) = None;
    }

    /// Advance one streamed `SQLParamData` step: report the next parameter
    /// token, or complete the current set.
    pub fn streamed_param_data_step(&self) -> StreamedParamDataStep {
        let mut guard = lock(&self.streamed);
        let Some(state) = guard.as_mut() else {
            return StreamedParamDataStep::SequenceError;
        };
        if !state.active {
            return StreamedParamDataStep::SequenceError;
        }
        let set_index = state.set_index;
        let set_count = state.sets.len();
        let Some(set) = state.sets.get_mut(set_index) else {
            return StreamedParamDataStep::SequenceError;
        };
        if set.completed {
            return StreamedParamDataStep::SequenceError;
        }
        match set.current {
            None => {
                let Some(param) = set.parameters.first_mut() else {
                    return StreamedParamDataStep::SequenceError;
                };
                param.read_state = None;
                set.current = Some(0);
                StreamedParamDataStep::Token {
                    number: param.number,
                    token: param.token,
                }
            }
            Some(index) => {
                if let Some(param) = set.parameters.get_mut(index) {
                    param.read_state = None;
                }
                if index + 1 < set.parameters.len() {
                    let next = index + 1;
                    set.current = Some(next);
                    let param = &set.parameters[next];
                    StreamedParamDataStep::Token {
                        number: param.number,
                        token: param.token,
                    }
                } else {
                    set.completed = true;
                    StreamedParamDataStep::Complete {
                        bindings: set.bound_bindings.clone(),
                        outputs: set.bound_outputs.clone(),
                        last: set_index + 1 >= set_count,
                    }
                }
            }
        }
    }

    /// Advance the active streamed phase to the next parameter set after
    /// discarding the current one. Returns whether a next set exists.
    pub fn streamed_advance_set(&self) -> bool {
        let mut guard = lock(&self.streamed);
        let Some(state) = guard.as_mut() else {
            return false;
        };
        if !state.active || state.set_index + 1 >= state.sets.len() {
            return false;
        }
        state.set_index += 1;
        if let Some(set) = state.sets.get_mut(state.set_index) {
            set.current = None;
            set.completed = false;
        }
        true
    }

    /// Locate a requested parameter number in the active streamed phase.
    pub fn streamed_lookup(&self, number: usize) -> Option<StreamedOrdinal> {
        let guard = lock(&self.streamed);
        let state = guard.as_ref()?;
        if !state.active {
            return None;
        }
        let set = state.sets.get(state.set_index)?;
        let Some(index) = set.current else {
            return Some(StreamedOrdinal::NotIssued);
        };
        let current = set.parameters.get(index)?;
        if current.number == number {
            Some(StreamedOrdinal::Current)
        } else if set.parameters[..index]
            .iter()
            .any(|param| param.number == number)
        {
            Some(StreamedOrdinal::Passed)
        } else {
            Some(StreamedOrdinal::Future)
        }
    }

    /// Run `body` against the current streamed parameter.
    pub fn with_streamed_parameter<R>(
        &self,
        body: impl FnOnce(&mut StreamedParameter) -> R,
    ) -> Option<R> {
        let mut guard = lock(&self.streamed);
        let state = guard.as_mut()?;
        if !state.active {
            return None;
        }
        let set = state.sets.get_mut(state.set_index)?;
        let index = set.current?;
        let param = set.parameters.get_mut(index)?;
        Some(body(param))
    }

    /// Enter the data-at-execution state returned by `SQL_NEED_DATA`.
    ///
    /// A `SQLExecDirect` session cancels back to S1 (Allocated), discarding any
    /// prior prepared state; a `SQLExecute` session restores the prepared
    /// state it wrapped.
    pub fn begin_data_at_execution(&self, state: DataAtExecutionState) {
        let mut current = lock(&self.state);
        let prior = match &state.target {
            DataAtExecutionTarget::Direct(_) => Box::new(StmtStateKind::Allocated),
            DataAtExecutionTarget::Prepared | DataAtExecutionTarget::Columns(_) => {
                match std::mem::replace(&mut current.state, StmtStateKind::Allocated) {
                    StmtStateKind::NeedData { prior, .. } => prior,
                    other => Box::new(other),
                }
            }
        };
        current.set(StmtStateKind::NeedData { prior, dae: state });
    }

    /// Run `body` against the active data-at-execution session, holding the
    /// state lock only for the in-memory update. The caller must not do I/O
    /// inside `body`.
    pub fn with_data_at_execution<T>(
        &self,
        body: impl FnOnce(&mut DataAtExecutionState) -> T,
    ) -> Option<T> {
        let mut state = lock(&self.state);
        match &mut state.state {
            StmtStateKind::NeedData { dae, .. } => Some(body(dae)),
            _ => None,
        }
    }

    /// Advance the active data-at-execution session. On the final step the
    /// session is removed and the prior state restored, returning the state to
    /// run.
    pub fn advance_data_at_execution(&self) -> Option<ParamDataOutcome> {
        let mut state = lock(&self.state);
        if !matches!(state.state, StmtStateKind::NeedData { .. }) {
            return None;
        }
        let current = std::mem::replace(&mut state.state, StmtStateKind::Allocated);
        match current {
            StmtStateKind::NeedData { prior, mut dae } => match dae.advance() {
                ParamDataStep::NeedData(token) => {
                    state.set(StmtStateKind::NeedData { prior, dae });
                    Some(ParamDataOutcome::NeedData(token))
                }
                ParamDataStep::Execute => {
                    state.set(*prior);
                    Some(ParamDataOutcome::Execute(Box::new(dae)))
                }
            },
            other => {
                state.state = other;
                None
            }
        }
    }

    /// Whether a data-at-execution session is active.
    pub fn has_data_at_execution(&self) -> bool {
        let state = lock(&self.state);
        matches!(&state.state, StmtStateKind::NeedData { .. })
    }

    /// End the data-at-execution state, restoring the state it wrapped. A
    /// statement without an active data-at-execution session is unchanged and
    /// does not advance its generation.
    pub fn clear_data_at_execution(&self) {
        let mut state = lock(&self.state);
        if !matches!(state.state, StmtStateKind::NeedData { .. }) {
            return;
        }
        let current = std::mem::replace(&mut state.state, StmtStateKind::Allocated);
        state.set(match current {
            StmtStateKind::NeedData { prior, .. } => *prior,
            other => other,
        });
    }

    /// Record a successful execute and the row count it cached, with or
    /// without a result set.
    pub fn mark_executed(&self, row_count: SQLLEN) {
        self.set_diag_row_count(row_count);
        let mut state = lock(&self.state);
        update_effective(&mut state, |current| match current {
            StmtStateKind::Executed {
                origin,
                cursor,
                cursor_checked_out,
                ..
            } => StmtStateKind::Executed {
                origin,
                row_count: RowCount::Known(row_count),
                cursor,
                cursor_checked_out,
            },
            StmtStateKind::Prepared { query, columns } => StmtStateKind::Executed {
                origin: ExecutedOrigin::Prepared { query, columns },
                row_count: RowCount::Known(row_count),
                cursor: None,
                cursor_checked_out: false,
            },
            StmtStateKind::Allocated => StmtStateKind::Executed {
                origin: ExecutedOrigin::Catalog,
                row_count: RowCount::Known(row_count),
                cursor: None,
                cursor_checked_out: false,
            },
            StmtStateKind::NeedData { .. } => unreachable!("effective state is never NeedData"),
            StmtStateKind::Executing { .. } | StmtStateKind::Preparing { .. } => {
                unreachable!("effective state is never Executing or Preparing")
            }
        });
    }

    /// Record the row count a successful `SQLMoreResults` positioned on for a
    /// row-count-only result. A zero-row searched DML sets the state
    /// `SQLRowCount` reports as `SQL_NO_DATA`.
    pub fn mark_more_results_count(&self, row_count: SQLLEN) {
        self.set_diag_row_count(row_count);
        let count = if row_count == 0 {
            RowCount::ZeroRowSearchedDml
        } else {
            RowCount::Known(row_count)
        };
        let mut state = lock(&self.state);
        update_effective(&mut state, |current| match current {
            StmtStateKind::Executed {
                origin,
                cursor,
                cursor_checked_out,
                ..
            } => StmtStateKind::Executed {
                origin,
                row_count: count,
                cursor,
                cursor_checked_out,
            },
            StmtStateKind::Prepared { query, columns } => StmtStateKind::Executed {
                origin: ExecutedOrigin::Prepared { query, columns },
                row_count: count,
                cursor: None,
                cursor_checked_out: false,
            },
            StmtStateKind::Allocated => StmtStateKind::Executed {
                origin: ExecutedOrigin::Catalog,
                row_count: count,
                cursor: None,
                cursor_checked_out: false,
            },
            StmtStateKind::NeedData { .. } => unreachable!("effective state is never NeedData"),
            StmtStateKind::Executing { .. } | StmtStateKind::Preparing { .. } => {
                unreachable!("effective state is never Executing or Preparing")
            }
        });
    }

    /// Whether `SQLMoreResults` positioned on a zero-row searched DML, so
    /// `SQLRowCount` answers `SQL_NO_DATA`.
    pub fn row_count_no_data(&self) -> bool {
        matches!(
            lock(&self.state).effective(),
            StmtStateKind::Executed {
                row_count: RowCount::ZeroRowSearchedDml,
                ..
            }
        )
    }

    /// Whether a successful execute has run since the last reset, with or
    /// without a result set.
    pub fn is_executed(&self) -> bool {
        matches!(
            lock(&self.state).effective(),
            StmtStateKind::Executed { .. }
        )
    }

    /// Retain the original text of a successful direct execute so its
    /// parameter markers stay describable while the cursor is live. A direct
    /// execute replaces the prepared query, so it invalidates the
    /// `SQLDescribeParam` cache (including the all-ignored parameter-array
    /// path, which sends no execute request and never reaches
    /// `begin_exec_direct`).
    pub fn mark_direct_executed(&self, query: String) {
        {
            let mut state = lock(&self.state);
            update_effective(&mut state, |current| match current {
                StmtStateKind::Executed {
                    row_count,
                    cursor,
                    cursor_checked_out,
                    ..
                } => StmtStateKind::Executed {
                    origin: ExecutedOrigin::Direct { query },
                    row_count,
                    cursor,
                    cursor_checked_out,
                },
                other => other,
            });
        }
        self.invalidate_describe_param_cache();
    }

    /// Whether `SQLDescribeParam` may run: a successful prepare installed a
    /// query, or a successful direct execute retained its text while the
    /// cursor is live.
    pub fn can_describe(&self) -> bool {
        matches!(
            lock(&self.state).effective(),
            StmtStateKind::Prepared { .. }
                | StmtStateKind::Executed {
                    origin: ExecutedOrigin::Direct { .. } | ExecutedOrigin::Prepared { .. },
                    ..
                }
        )
    }

    /// The `SQL_ATTR_ROW_NUMBER` report for the open cursor.
    pub fn row_number_state(&self) -> RowNumberState {
        let state = lock(&self.state);
        let StmtStateKind::Executed {
            cursor: Some(result_set),
            ..
        } = state.effective()
        else {
            return RowNumberState::NotPositioned;
        };
        if result_set.cursor.current_row().is_none() {
            return RowNumberState::NotPositioned;
        }
        if result_set.cursor.current_is_valid() {
            RowNumberState::Positioned(result_set.cursor.row_number())
        } else {
            RowNumberState::Invalid
        }
    }

    /// The row count cached by the last successful execute, or `None` when the
    /// statement has not completed one. A prepare installs no count.
    pub fn row_count(&self) -> Option<SQLLEN> {
        match lock(&self.state).effective() {
            StmtStateKind::Executed { row_count, .. } => Some(row_count.value()),
            _ => None,
        }
    }

    /// The `SQL_DIAG_CURSOR_ROW_COUNT` header field: an open static cursor's
    /// exact effective count (the snapshot `row_count` clamped by
    /// `SQL_ATTR_MAX_ROWS`), or the driver-defined unknown value for a
    /// forward-only cursor, a statement before execute, and a closed cursor.
    pub fn cursor_row_count(&self) -> SQLLEN {
        let state = lock(&self.state);
        match state.effective() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } if result_set.cursor_type == CursorType::Static => {
                SQLLEN::try_from(result_set.cursor.last_result_row()).unwrap_or(SQLLEN::MAX)
            }
            _ => UNKNOWN_ROW_COUNT,
        }
    }

    /// The current `SQLDescribeParam` cache generation. A cache insert is
    /// accepted only while the generation it was captured at is unchanged.
    pub fn describe_param_generation(&self) -> u64 {
        lock(&self.describe_param_cache).generation
    }

    /// Look up a cached `SQLDescribeParam` record for a 1-based parameter.
    pub fn cached_describe_param(
        &self,
        parameter_number: SQLUSMALLINT,
    ) -> Option<ParameterMetadata> {
        lock(&self.describe_param_cache)
            .entries
            .get(&parameter_number)
            .copied()
    }

    /// Store a successful, well-formed `SQLDescribeParam` record for the
    /// current query. A record captured at a stale generation is rejected.
    pub fn cache_describe_param(
        &self,
        parameter_number: SQLUSMALLINT,
        metadata: ParameterMetadata,
        generation: u64,
    ) -> bool {
        let mut cache = lock(&self.describe_param_cache);
        if cache.generation != generation {
            return false;
        }
        cache.entries.insert(parameter_number, metadata);
        true
    }

    /// Drop every cached `SQLDescribeParam` record and bump the generation, so
    /// a reply that arrived before this transition cannot install stale data.
    fn invalidate_describe_param_cache(&self) {
        let mut cache = lock(&self.describe_param_cache);
        cache.generation = cache.generation.wrapping_add(1);
        cache.entries.clear();
    }

    /// Record a successful prepare: the query text and the columns the prepare
    /// reply installed. Preparing replaces the statement, so any prior
    /// execution state is cleared.
    pub fn mark_prepared(&self, query: String, columns: Vec<Column>) {
        lock(&self.state).set(StmtStateKind::Prepared { query, columns });
        *lock(&self.array_batch) = None;
        self.bulk_position_undefined.store(false, Ordering::Release);
        self.closed_after_execute.store(false, Ordering::Release);
        self.invalidate_describe_param_cache();
    }

    /// Discard the prepared query, returning the statement to the idle state.
    pub fn clear_prepared(&self) {
        self.invalidate_describe_param_cache();
        let mut state = lock(&self.state);
        update_effective(&mut state, |current| match current {
            StmtStateKind::Prepared { .. } => StmtStateKind::Allocated,
            StmtStateKind::Executed {
                origin: ExecutedOrigin::Prepared { .. },
                row_count,
                cursor,
                cursor_checked_out,
            } => StmtStateKind::Executed {
                origin: ExecutedOrigin::Catalog,
                row_count,
                cursor,
                cursor_checked_out,
            },
            other => other,
        });
    }

    /// Whether the connected sidecar advertised positioned update/delete/
    /// refresh on its static snapshot (ADR 0010 decision 13). A disconnected
    /// statement reports false.
    pub fn supports_set_pos(&self) -> bool {
        self.connection.capabilities().supports_set_pos
    }

    /// Return the statement to the state a cursor close leaves it in. A
    /// prepared statement goes back to the prepared state with its prepare-time
    /// IRD restored, so it can be executed again; a directly executed
    /// statement becomes idle with no IRD.
    pub fn close_cursor(&self) {
        self.invalidate_describe_param_cache();
        let was_executed = self.is_executed();
        self.reset_execution();
        if was_executed {
            self.closed_after_execute.store(true, Ordering::Release);
        }
        // A `01S02` cursor substitute is valid only until the cursor closes;
        // restore the application's requested value (ADR 0010 decision 2).
        self.attributes.restore_requested();
        let columns = match &lock(&self.state).state {
            StmtStateKind::Prepared { columns, .. } => Some(columns.clone()),
            _ => None,
        };
        if let Some(columns) = columns {
            // The prepare reply's columns were validated when they were
            // installed, so they restore unchanged.
            let installed = self.ird.materialize(&columns).is_ok();
            debug_assert!(installed);
        } else {
            self.ird.clear_records();
        }
    }

    /// Discard the statement's query and result state before a direct
    /// execute.
    ///
    /// `SQLExecDirect` replaces an open cursor, so the replacement behaves as
    /// a cursor close followed by a new open: the application's requested
    /// attribute values are reinstated and the cursor-type substitute is
    /// re-applied, so the new cursor is installed from the request rather
    /// than the closed cursor's `01S02` substitute.
    pub fn begin_exec_direct(&self, static_supported: bool) {
        self.reset_execution();
        self.clear_prepared();
        self.ird.clear_records();
        self.attributes.restore_requested();
        self.attributes
            .substitute_cursor_type_for_open_cursor(static_supported);
    }

    /// Discard the statement's query and result state before a catalog call.
    ///
    /// A catalog call replaces the statement's query state: the prepared query,
    /// the prior result, the cached row count, and the IRD are all cleared.
    pub fn begin_catalog_call(&self) {
        self.reset_execution();
        self.clear_prepared();
        self.ird.clear_records();
    }

    /// Install a successful catalog reply.
    ///
    /// The IRD is materialized from the reply's columns so the metadata
    /// functions read the catalog result like any other result set. The count
    /// follows the execute install rule: `0` for an empty initial page and
    /// "not available" otherwise.
    ///
    /// The cursor type is snapshotted from the statement's effective
    /// `SQL_ATTR_CURSOR_TYPE`. A static catalog cursor validates the reply's
    /// `row_count`/`first_row` like an execute page; a forward-only catalog
    /// result keeps the sequential model and ignores those fields.
    pub fn install_catalog_result(
        &self,
        result: ResultMeta,
        page: Page,
        static_supported: bool,
    ) -> SQLRETURN {
        self.install_catalog_result_with(result, page, static_supported, true)
    }

    /// Install a successful sidecar-backed type-info reply.
    ///
    /// Like [`Self::install_catalog_result`] but the rows are installed
    /// verbatim: the backend owns the ODBC version code family (ADR 0026
    /// decision 4), so fetched pages skip the host's catalog version map.
    pub fn install_type_info_result(
        &self,
        result: ResultMeta,
        page: Page,
        static_supported: bool,
    ) -> SQLRETURN {
        self.install_catalog_result_with(result, page, static_supported, false)
    }

    fn install_catalog_result_with(
        &self,
        result: ResultMeta,
        page: Page,
        static_supported: bool,
        map_catalog: bool,
    ) -> SQLRETURN {
        let row_count = if page.rows.is_empty() && !page.has_more {
            0
        } else {
            UNKNOWN_ROW_COUNT
        };
        let cursor_type = if static_supported && self.attributes.cursor_type() == CursorType::Static
        {
            CursorType::Static
        } else {
            CursorType::ForwardOnly
        };
        let columns: Vec<Column> = result.columns.iter().cloned().map(Column::from).collect();
        match ResultSet::from_page(result, page, self.attributes.max_rows(), cursor_type) {
            Ok(result_set) => {
                if let Err(error) = self.ird.materialize(&columns) {
                    self.diags.set(SqlState::GeneralError, 0, error.message());
                    return SQL_ERROR;
                }
                self.attributes.substitute_for_open_cursor_with_capability(
                    cursor_type == CursorType::Static && self.supports_set_pos(),
                );
                let mut result_set = result_set;
                result_set.bookmark_mode = self.attributes.bookmark_mode();
                result_set.catalog = true;
                result_set.catalog_map = map_catalog;
                self.set_diag_row_count(row_count);
                let mut state = lock(&self.state);
                update_effective(&mut state, |_| StmtStateKind::Executed {
                    origin: ExecutedOrigin::Catalog,
                    row_count: RowCount::Known(row_count),
                    cursor: Some(result_set),
                    cursor_checked_out: false,
                });
                SQL_SUCCESS
            }
            Err(error) => {
                self.diags.set(
                    SqlState::GeneralError,
                    0,
                    format!("Malformed static cursor page: {}", error.message),
                );
                SQL_ERROR
            }
        }
    }

    /// Whether a successful prepare installed a query that has not been
    /// replaced. Executing a prepared statement keeps this true so it can be
    /// re-executed after its cursor is closed.
    pub fn is_prepared(&self) -> bool {
        matches!(
            lock(&self.state).effective(),
            StmtStateKind::Prepared { .. }
                | StmtStateKind::Executed {
                    origin: ExecutedOrigin::Prepared { .. },
                    ..
                }
        )
    }

    /// The SQL text installed by the last successful prepare.
    pub fn prepared_query(&self) -> Option<String> {
        match lock(&self.state).effective() {
            StmtStateKind::Prepared { query, .. } => Some(query.clone()),
            StmtStateKind::Executed {
                origin: ExecutedOrigin::Prepared { query, .. },
                ..
            } => Some(query.clone()),
            _ => None,
        }
    }

    /// The cursor name set by `SQLSetCursorName`, or `None` when the statement
    /// has none.
    pub fn cursor_name(&self) -> Option<String> {
        lock(&self.cursor_name).clone()
    }

    /// The cursor name `SQLGetCursorName` reports: the name stored by
    /// `SQLSetCursorName`, or the generated `SQL_CUR`-prefixed default when the
    /// application has not set one. The generated name is fixed for the
    /// statement's lifetime and never exceeds 18 characters.
    pub fn effective_cursor_name(&self) -> String {
        lock(&self.cursor_name)
            .clone()
            .unwrap_or_else(|| self.generated_cursor_name.clone())
    }

    /// Store a cursor name after applying the captured driver-defined rules.
    ///
    /// The caller has already validated the handle, the connection state, the
    /// null pointer, the length, and decoded the ANSI text to `name`.
    ///
    /// An executed (including a successful non-query execute) or
    /// cursor-positioned statement is `24000`; a prepared or allocated
    /// statement is settable. An empty name, a name longer than 128 characters,
    /// or a name that starts with `SQLCUR`/`SQL_CUR` (ASCII case-insensitive)
    /// is `34000`. A name already held by another live statement on the
    /// connection is `3C000`: a name whose first character is the double-quote
    /// identifier delimiter is a quoted identifier, so a duplicate check with a
    /// quoted name on either side compares the stored names exactly
    /// (case-sensitively), while two bare names compare ASCII
    /// case-insensitively. A successful rename replaces the statement's
    /// previous name; a failed call leaves it unchanged.
    ///
    /// Lock order: the connection's `cursor_name_lock` serializes the whole
    /// duplicate check and store, then the statement-id snapshot is taken under
    /// `Connection.statements` and released, then each sibling is read through
    /// the registry (which releases the registry lock before the statement is
    /// locked) and its `cursor_name`. The registry lock and the statements lock
    /// are never held while another statement's lock is taken.
    pub fn set_cursor_name(&self, dbc: &Connection, statement_id: usize, name: &str) -> SQLRETURN {
        self.set_cursor_name_by_length(dbc, statement_id, name, name.chars().count())
    }

    /// Store a wide cursor name after applying the captured driver-defined
    /// rules.
    ///
    /// This shares [`Self::set_cursor_name`]'s state, content, and duplicate
    /// checks; only the length metric differs. The driver maximum counts
    /// `SQLWCHAR` (16-bit) units, so a non-BMP character is two units and the
    /// 128-unit maximum admits 127 code points.
    pub fn set_cursor_name_wide(
        &self,
        dbc: &Connection,
        statement_id: usize,
        name: &str,
    ) -> SQLRETURN {
        self.set_cursor_name_by_length(dbc, statement_id, name, name.encode_utf16().count())
    }

    /// Store a cursor name after applying the captured driver-defined rules
    /// and the reference's quoted-identifier comparison rule.
    ///
    /// Both entrypoints funnel here; `length` is the entrypoint's length metric
    /// (characters for [`Self::set_cursor_name`], `SQLWCHAR` units for
    /// [`Self::set_cursor_name_wide`]). A duplicate check compares the stored
    /// names case-sensitively when either starts with `"`, and ASCII
    /// case-insensitively otherwise.
    fn set_cursor_name_by_length(
        &self,
        dbc: &Connection,
        statement_id: usize,
        name: &str,
        length: usize,
    ) -> SQLRETURN {
        if self.row_count().is_some() {
            self.diags.set(
                SqlState::InvalidCursorState,
                0,
                "Invalid cursor state: the statement has been executed",
            );
            return SQL_ERROR;
        }

        if name.is_empty()
            || length > MAX_CURSOR_NAME_LENGTH
            || starts_with_reserved_cursor_prefix(name)
        {
            self.diags
                .set(SqlState::InvalidCursorName, 0, "Invalid cursor name");
            return SQL_ERROR;
        }

        // Serialize the check-and-store so two concurrent sets cannot both
        // observe the name as free. The snapshot is taken and released before
        // any sibling statement is locked.
        let _serialized = lock(dbc.cursor_name_lock());
        let siblings: Vec<(usize, Weak<Statement>)> = lock(dbc.statements())
            .iter()
            .map(|(id, weak)| (*id, weak.clone()))
            .collect();
        for (id, weak) in siblings {
            if id == statement_id {
                continue;
            }
            let Some(sibling) = weak.upgrade() else {
                continue;
            };
            if !super::registry::is_live(id) {
                continue;
            }
            if let Some(existing) = sibling.cursor_name()
                && duplicates_cursor_name(&existing, name)
            {
                self.diags
                    .set(SqlState::DuplicateCursorName, 0, "Duplicate cursor name");
                return SQL_ERROR;
            }
        }

        *lock(&self.cursor_name) = Some(name.to_owned());
        SQL_SUCCESS
    }

    /// The number of columns in the implementation row descriptor, or `None`
    /// when the statement is neither prepared nor executed.
    pub fn num_result_cols(&self) -> Option<SQLSMALLINT> {
        if !self.is_executed() && !self.is_prepared() {
            return None;
        }
        // A descriptor cannot realistically exceed SQLSMALLINT, but the count
        // is not bounded by the wire, so clamp rather than wrap.
        Some(SQLSMALLINT::try_from(self.ird().records().len()).unwrap_or(SQLSMALLINT::MAX))
    }

    /// The columns of the open cursor's result set, or an empty vector when no
    /// cursor is open.
    pub fn result_columns(&self) -> Vec<Column> {
        let state = lock(&self.state);
        match state.effective() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } => result_set.columns(),
            _ => Vec::new(),
        }
    }

    /// The open cursor's type and positioned rowset.
    pub fn cursor_shape(&self) -> Option<(CursorType, RowsetPosition)> {
        let state = lock(&self.state);
        match state.effective() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } => Some((result_set.cursor_type, result_set.cursor.position())),
            _ => None,
        }
    }

    /// Whether the open cursor contains the absolute row.
    pub fn cursor_contains_row(&self, absolute: usize) -> bool {
        let state = lock(&self.state);
        match state.effective() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } => result_set.cursor.contains_row(absolute),
            _ => false,
        }
    }

    /// Make the absolute row the cursor's current row without moving the
    /// positioned rowset. `None` means no cursor is open; `Some(false)` means
    /// the row is not buffered.
    pub fn position_cursor_row(&self, absolute: usize) -> Option<bool> {
        let mut state = lock(&self.state);
        let positioned = match state.state.effective_mut() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } => Some(result_set.cursor.take_positioned_row(absolute).is_some()),
            _ => None,
        };
        if positioned.is_some() {
            state.bump();
        }
        positioned
    }

    /// Record that the absolute row was deleted through `SQLSetPos`.
    pub fn mark_cursor_row_deleted(&self, absolute: usize) {
        let mut state = lock(&self.state);
        let applied = match state.state.effective_mut() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } => {
                result_set.cursor.mark_row_deleted(absolute);
                true
            }
            _ => false,
        };
        if applied {
            state.bump();
        }
    }

    /// Record that the absolute row was updated through `SQLSetPos`.
    pub fn mark_cursor_row_updated(&self, absolute: usize) {
        let mut state = lock(&self.state);
        let applied = match state.state.effective_mut() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } => {
                result_set.cursor.mark_row_updated(absolute);
                true
            }
            _ => false,
        };
        if applied {
            state.bump();
        }
    }

    /// Clear an own-updated mark after a successful `SQL_REFRESH`.
    pub fn clear_cursor_row_updated(&self, absolute: usize) {
        let mut state = lock(&self.state);
        let applied = match state.state.effective_mut() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } => {
                result_set.cursor.clear_row_updated(absolute);
                true
            }
            _ => false,
        };
        if applied {
            state.bump();
        }
    }

    /// Whether the open cursor's own `SQLSetPos(SQL_DELETE)` deleted the row.
    pub fn cursor_row_is_deleted(&self, absolute: usize) -> bool {
        let state = lock(&self.state);
        match state.effective() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } => result_set.cursor.row_is_deleted(absolute),
            _ => false,
        }
    }

    /// Tombstone `absolute` after a bulk delete without moving the current row
    /// (ADR 0040).
    pub fn mark_cursor_row_deleted_in_place(&self, absolute: usize) {
        let mut state = lock(&self.state);
        let applied = match state.state.effective_mut() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } => {
                result_set.cursor.mark_row_deleted_in_place(absolute);
                true
            }
            _ => false,
        };
        if applied {
            state.bump();
        }
    }

    /// Merge updated cells into the buffered row at `absolute` without moving
    /// the current row (ADR 0040).
    pub fn merge_cursor_row_in_place(&self, row: Row, absolute: usize) {
        let mut state = lock(&self.state);
        let applied = match state.state.effective_mut() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } => {
                result_set.cursor.merge_rowset_row_in_place(row, absolute);
                true
            }
            _ => false,
        };
        if applied {
            state.bump();
        }
    }

    /// The buffered row at `absolute`, when the page or current row covers it.
    pub fn cursor_row_at(&self, absolute: usize) -> Option<Row> {
        let state = lock(&self.state);
        match state.effective() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } => result_set.cursor.row_at(absolute),
            _ => None,
        }
    }

    /// Replace the open cursor's buffered row at `absolute` with `row`
    /// (updating the page slot when it covers the row) and make it the current
    /// row.
    pub fn replace_cursor_rowset_row(&self, row: Row, absolute: usize) {
        let mut state = lock(&self.state);
        let applied = match state.state.effective_mut() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } => {
                result_set.cursor.replace_rowset_row(row, absolute);
                true
            }
            _ => false,
        };
        if applied {
            state.bump();
        }
    }

    /// The open cursor's type, fetch mode, and bookmark mode.
    pub fn cursor_summary(&self) -> Option<(CursorType, FetchMode, BookmarkMode)> {
        let state = lock(&self.state);
        match state.effective() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } => Some((
                result_set.cursor_type,
                result_set.fetch_mode,
                result_set.bookmark_mode,
            )),
            _ => None,
        }
    }

    /// Whether the open cursor contains the bookmark.
    pub fn cursor_contains_bookmark(&self, bookmark: u64) -> bool {
        let state = lock(&self.state);
        match state.effective() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } => result_set.cursor.contains_bookmark(bookmark),
            _ => false,
        }
    }

    /// Record which fetch entrypoint family positioned the open cursor.
    pub fn set_fetch_mode(&self, mode: FetchMode) {
        let mut state = lock(&self.state);
        let applied = match state.state.effective_mut() {
            StmtStateKind::Executed {
                cursor: Some(result_set),
                ..
            } => {
                result_set.fetch_mode = mode;
                true
            }
            _ => false,
        };
        if applied {
            state.bump();
        }
    }

    /// Whether a forward-only fetch of `rowset_size` rows will need a sidecar
    /// page request after consuming the buffered rows.
    pub fn forward_fetch_needs_page(&self, rowset_size: usize) -> bool {
        let state = lock(&self.state);
        let StmtStateKind::Executed {
            cursor: Some(result_set),
            ..
        } = state.effective()
        else {
            return false;
        };
        result_set.cursor.forward_fetch_needs_page(rowset_size)
    }

    /// Whether a static-cursor fetch in `orientation` will need a sidecar page
    /// request (rather than a host-local NO_DATA result or a host-built page).
    pub fn static_fetch_needs_page(
        &self,
        orientation: FetchOrientation,
        rowset_size: usize,
    ) -> bool {
        let state = lock(&self.state);
        let StmtStateKind::Executed {
            cursor: Some(result_set),
            ..
        } = state.effective()
        else {
            return false;
        };
        if result_set.host_local {
            return false;
        }
        let outcome = crate::odbc::result_set::resolve_orientation(
            orientation,
            result_set.cursor.position(),
            result_set.cursor.previous_rowset_size(),
            rowset_size,
            result_set.cursor.last_result_row(),
        );
        matches!(
            outcome,
            crate::odbc::result_set::OrientationOutcome::Start { start, .. }
                if !result_set
                    .cursor
                    .static_rowset_buffered(start, rowset_size)
        )
    }
}

/// The driver-generated cursor name for a statement: `SQL_CUR` followed by the
/// statement token as eight uppercase hex digits, giving 15 characters. The
/// token is monotonic for the process, so the name is unique across statements.
fn generated_cursor_name(handle: usize) -> String {
    format!("SQL_CUR{:08X}", handle as u32)
}

/// Whether a cursor name starts with one of the driver-reserved prefixes
/// `SQLCUR` or `SQL_CUR`, compared ASCII case-insensitively.
fn starts_with_reserved_cursor_prefix(name: &str) -> bool {
    let prefix: String = name
        .chars()
        .take(7)
        .map(|character| character.to_ascii_uppercase())
        .collect();
    prefix.starts_with("SQLCUR") || prefix.starts_with("SQL_CUR")
}

/// Whether `candidate` duplicates the stored cursor name `existing`.
///
/// The reference treats a quoted cursor name, whose first character is the
/// double-quote identifier delimiter, case-sensitively. If either name is
/// quoted the stored names must match exactly, so the delimiter is part of the
/// name; two bare names compare ASCII case-insensitively.
fn duplicates_cursor_name(existing: &str, candidate: &str) -> bool {
    if existing.starts_with('"') || candidate.starts_with('"') {
        existing == candidate
    } else {
        existing.eq_ignore_ascii_case(candidate)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{
        Connection, CursorType, DataAtExecutionState, DataAtExecutionTarget,
        MAX_CURSOR_NAME_LENGTH, ParamDataStep, ParameterBinding, ParameterMetadata, ResultSet,
        RowNumberState, RowsetPosition, Statement, UNKNOWN_ROW_COUNT,
    };
    use crate::odbc::domain::Column;
    use crate::odbc::handles::ids::{DbcId, StmtId, WireConnId};

    #[test]
    fn a_new_statement_is_unexecuted() {
        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));

        assert_eq!(statement.num_result_cols(), None);
        assert_eq!(statement.row_count(), None);
    }

    #[test]
    fn data_at_execution_reports_tokens_in_order_and_assembles_values() {
        let binding = |value: usize| ParameterBinding {
            value_type: 1,
            parameter_type: 12,
            parameter_kind: 1,
            value,
            buffer_length: 0,
            indicator: 1,
            column_size: 0,
            decimal_digits: 0,
            source_precision: 38,
            source_scale: 0,
        };
        let mut state = DataAtExecutionState::new(
            DataAtExecutionTarget::Prepared,
            vec![(1, binding(11)), (2, binding(22))],
            vec![1, 2],
        );

        // Each SQLParamData reports one token in ascending number order.
        assert_eq!(state.advance(), ParamDataStep::NeedData(11));
        state.append_chunk(b"a");
        assert_eq!(state.advance(), ParamDataStep::NeedData(22));
        state.set_null();
        assert_eq!(state.advance(), ParamDataStep::Execute);

        let values = state.assembled_values();
        assert_eq!(values.get(&1), Some(&Some(b"a".to_vec())));
        assert_eq!(values.get(&2), Some(&None));
    }

    #[test]
    fn resetting_execution_clears_the_data_at_execution_state() {
        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));
        let state = DataAtExecutionState::new(
            DataAtExecutionTarget::Direct("select ?".to_owned()),
            Vec::new(),
            vec![1],
        );
        statement.begin_data_at_execution(state);
        assert!(statement.has_data_at_execution());

        statement.reset_execution();
        assert!(!statement.has_data_at_execution());
    }

    #[test]
    fn the_cursor_row_count_is_the_static_snapshot_clamped_by_max_rows() {
        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));
        assert_eq!(statement.cursor_row_count(), UNKNOWN_ROW_COUNT);

        let static_page = || flex_odbc_proto::Page {
            rows: Vec::new(),
            row_count: 6,
            first_row: 0,
            has_more: false,
        };
        statement.install_cursor(
            ResultSet::from_page(Default::default(), static_page(), 0, CursorType::Static)
                .expect("a static page"),
        );
        assert_eq!(statement.cursor_row_count(), 6);

        statement.install_cursor(
            ResultSet::from_page(Default::default(), static_page(), 3, CursorType::Static)
                .expect("a static page"),
        );
        assert_eq!(statement.cursor_row_count(), 3);

        statement.install_cursor(ResultSet::new(Default::default(), static_page()));
        assert_eq!(statement.cursor_row_count(), UNKNOWN_ROW_COUNT);
    }

    fn cursor_statement() -> Statement {
        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));
        let page = flex_odbc_proto::Page {
            rows: vec![flex_odbc_proto::Row::default()],
            row_count: 1,
            first_row: 1,
            has_more: false,
        };
        statement.install_cursor(ResultSet::new(Default::default(), page));
        statement
    }

    #[test]
    fn restoring_a_cursor_at_its_own_generation_reinstalls_it() {
        let statement = cursor_statement();
        let (cursor, generation) = statement.take_cursor();
        assert!(cursor.is_some());
        // The cursor is only checked out for I/O; it is still open.
        assert!(statement.has_open_cursor());

        statement.restore_cursor(cursor, generation);

        assert!(statement.has_open_cursor());
        assert!(statement.cursor_summary().is_some());
    }

    #[test]
    fn dropping_a_checked_out_cursor_clears_it_and_bumps_the_generation() {
        let statement = cursor_statement();
        let (cursor, generation) = statement.take_cursor();
        assert!(cursor.is_some());
        assert!(statement.has_open_cursor());

        assert!(statement.drop_cursor());
        assert!(!statement.has_open_cursor());
        assert!(statement.cursor_summary().is_none());

        // The generation was bumped, so the old checked-out cursor is dropped
        // instead of reviving a closed cursor.
        statement.restore_cursor(cursor, generation);
        assert!(!statement.has_open_cursor());
        assert!(statement.cursor_summary().is_none());
    }

    #[test]
    fn executing_guard_restores_the_prior_state_on_drop_and_finish() {
        let statement = cursor_statement();
        {
            let _guard = statement.begin_executing_guard();
            assert!(statement.is_executing());
            assert!(statement.has_open_cursor());
        }
        assert!(!statement.is_executing());
        assert!(statement.has_open_cursor());
        assert!(statement.is_executed());

        let guard = statement.begin_executing_guard();
        assert!(statement.is_executing());
        guard.finish();
        assert!(!statement.is_executing());
        assert!(statement.has_open_cursor());
        assert!(statement.is_executed());

        // After finish the guard is disarmed and a new guard works normally.
        let guard = statement.begin_executing_guard();
        assert!(statement.is_executing());
        guard.finish();
        assert!(!statement.is_executing());
        assert!(statement.is_executed());
    }

    #[test]
    fn preparing_guard_restores_the_prior_state_on_drop_and_finish() {
        let statement = cursor_statement();
        {
            let _guard = statement.begin_preparing_guard();
            assert!(statement.is_preparing());
            assert!(statement.has_open_cursor());
        }
        assert!(!statement.is_preparing());
        assert!(statement.has_open_cursor());
        assert!(statement.is_executed());

        let guard = statement.begin_preparing_guard();
        assert!(statement.is_preparing());
        guard.finish();
        assert!(!statement.is_preparing());
        assert!(statement.has_open_cursor());
        assert!(statement.is_executed());
    }

    #[test]
    fn an_inactive_guard_leaves_the_outer_state_active() {
        let statement = cursor_statement();
        let outer = statement.begin_executing_guard();
        let inner = statement.begin_executing_guard();
        assert!(statement.is_executing());
        drop(inner);
        assert!(statement.is_executing());
        assert!(statement.has_open_cursor());
        outer.finish();
        assert!(!statement.is_executing());
        assert!(statement.is_executed());

        let outer = statement.begin_preparing_guard();
        let inner = statement.begin_preparing_guard();
        assert!(statement.is_preparing());
        drop(inner);
        assert!(statement.is_preparing());
        outer.finish();
        assert!(!statement.is_preparing());
        assert!(statement.is_executed());
    }

    #[test]
    fn clear_data_at_execution_while_a_cursor_is_checked_out_does_not_disturb_it() {
        let statement = cursor_statement();
        let (cursor, generation) = statement.take_cursor();
        assert!(cursor.is_some());
        assert!(statement.has_open_cursor());

        statement.clear_data_at_execution();

        assert!(statement.has_open_cursor());
        statement.restore_cursor(cursor, generation);
        assert!(statement.has_open_cursor());
        assert!(statement.cursor_summary().is_some());
    }

    #[test]
    fn advance_data_at_execution_while_a_cursor_is_checked_out_does_not_disturb_it() {
        let statement = cursor_statement();
        let (cursor, generation) = statement.take_cursor();
        assert!(cursor.is_some());
        assert!(statement.has_open_cursor());

        assert!(statement.advance_data_at_execution().is_none());

        assert!(statement.has_open_cursor());
        statement.restore_cursor(cursor, generation);
        assert!(statement.has_open_cursor());
        assert!(statement.cursor_summary().is_some());
    }

    #[test]
    fn executing_transitions_restore_the_prior_state() {
        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));
        statement.mark_prepared("select 1".to_owned(), Vec::new());
        assert!(!statement.is_executing());
        assert!(statement.begin_executing());
        assert!(statement.is_executing());
        // A second begin is refused and leaves the state unchanged.
        assert!(!statement.begin_executing());
        assert!(statement.is_executing());
        assert!(statement.finish_executing());
        assert!(!statement.is_executing());
        assert!(statement.is_prepared());
        // Finishing outside the executing state is refused.
        assert!(!statement.finish_executing());
    }

    #[test]
    fn preparing_transitions_restore_the_prior_state() {
        let statement = cursor_statement();
        assert!(!statement.is_preparing());
        assert!(statement.begin_preparing());
        assert!(statement.is_preparing());
        assert!(!statement.begin_preparing());
        assert!(statement.is_preparing());
        assert!(statement.finish_preparing());
        assert!(!statement.is_preparing());
        assert!(statement.is_executed());
        assert!(statement.has_open_cursor());
        assert!(!statement.finish_preparing());
    }

    #[test]
    fn resetting_execution_resets_the_prior_state_of_an_executing_statement() {
        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));
        statement.mark_prepared("select 1".to_owned(), Vec::new());
        assert!(statement.begin_executing());
        statement.reset_execution();
        assert!(!statement.is_executing());
        assert!(statement.is_prepared());
    }

    #[test]
    fn resetting_execution_resets_the_prior_state_of_a_preparing_statement() {
        let statement = cursor_statement();
        assert!(statement.begin_preparing());
        statement.reset_execution();
        assert!(!statement.is_preparing());
        assert!(!statement.is_executed());
        assert!(!statement.has_open_cursor());
    }

    #[test]
    fn restoring_a_cursor_after_a_state_change_drops_it() {
        let statement = cursor_statement();
        let (cursor, generation) = statement.take_cursor();
        assert!(cursor.is_some());
        statement.reset_execution();

        statement.restore_cursor(cursor, generation);

        assert!(!statement.is_executed());
        assert!(!statement.has_open_cursor());
    }

    #[test]
    fn restoring_a_cursor_does_not_overwrite_a_prepare() {
        let statement = cursor_statement();
        let (cursor, generation) = statement.take_cursor();
        assert!(cursor.is_some());
        statement.mark_prepared("select 1".to_owned(), Vec::new());

        statement.restore_cursor(cursor, generation);

        assert!(statement.is_prepared());
        assert!(!statement.is_executed());
        assert!(!statement.has_open_cursor());
    }

    #[test]
    fn dropping_a_cursor_discards_it_without_restoring() {
        let statement = cursor_statement();
        assert!(statement.drop_cursor());
        assert!(!statement.has_open_cursor());
        assert!(!statement.drop_cursor());
    }

    #[test]
    fn positioning_the_cursor_keeps_the_rowset_start() {
        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));
        let page = flex_odbc_proto::Page {
            rows: vec![flex_odbc_proto::Row::default(); 3],
            row_count: 3,
            first_row: 1,
            has_more: false,
        };
        let mut result_set = ResultSet::from_page(Default::default(), page, 0, CursorType::Static)
            .expect("a static page");
        result_set.cursor.set_position(RowsetPosition::At(1));
        result_set
            .cursor
            .install_rowset_current(flex_odbc_proto::Row::default(), 1);
        statement.install_cursor(result_set);

        // SQL_POSITION on row 2 makes absolute row 2 current but leaves the
        // rowset start at row 1.
        assert_eq!(statement.position_cursor_row(2), Some(true));
        assert_eq!(
            statement.cursor_shape(),
            Some((CursorType::Static, RowsetPosition::At(1)))
        );
        assert_eq!(statement.row_number_state(), RowNumberState::Positioned(2));

        // A refresh of rowset row 1 makes absolute row 1 current without
        // moving the rowset start.
        statement.replace_cursor_rowset_row(flex_odbc_proto::Row::default(), 1);
        assert_eq!(statement.row_number_state(), RowNumberState::Positioned(1));
        assert_eq!(
            statement.cursor_shape(),
            Some((CursorType::Static, RowsetPosition::At(1)))
        );
    }

    #[test]
    fn a_successful_execute_reports_the_descriptor_count_until_it_is_reset() {
        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));
        statement
            .ird()
            .materialize(&[
                Column {
                    name: "customer_id".to_owned(),
                    ..Default::default()
                },
                Column {
                    name: "name".to_owned(),
                    ..Default::default()
                },
            ])
            .expect("materialize");

        // A non-query execute sets the state without installing a descriptor.
        statement.mark_executed(UNKNOWN_ROW_COUNT);
        assert_eq!(statement.num_result_cols(), Some(2));

        statement.ird().clear_records();
        assert_eq!(statement.num_result_cols(), Some(0));

        statement.reset_execution();
        assert_eq!(statement.num_result_cols(), None);
    }

    #[test]
    fn a_prepared_statement_reports_its_descriptor_without_a_row_count() {
        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));
        statement
            .ird()
            .materialize(&[
                Column {
                    name: "customer_id".to_owned(),
                    ..Default::default()
                },
                Column {
                    name: "name".to_owned(),
                    ..Default::default()
                },
            ])
            .expect("materialize");

        statement.mark_prepared(
            "select customer_id, name".to_owned(),
            vec![
                Column {
                    name: "customer_id".to_owned(),
                    ..Default::default()
                },
                Column {
                    name: "name".to_owned(),
                    ..Default::default()
                },
            ],
        );

        assert!(statement.is_prepared());
        assert_eq!(
            statement.prepared_query().as_deref(),
            Some("select customer_id, name")
        );
        assert_eq!(statement.num_result_cols(), Some(2));
        assert_eq!(statement.row_count(), None);

        statement.clear_prepared();
        assert!(!statement.is_prepared());
        assert_eq!(statement.prepared_query(), None);
        assert_eq!(statement.num_result_cols(), None);
    }

    #[test]
    fn preparing_replaces_the_previous_execution_state() {
        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));
        statement.mark_executed(UNKNOWN_ROW_COUNT);

        statement.mark_prepared("select 1".to_owned(), Vec::new());

        assert_eq!(statement.row_count(), None);
        assert_eq!(statement.prepared_query().as_deref(), Some("select 1"));
    }

    #[test]
    fn closing_a_prepared_cursor_restores_the_prepare_time_ird() {
        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));
        let prepared = vec![
            Column {
                name: "customer_id".to_owned(),
                ..Default::default()
            },
            Column {
                name: "name".to_owned(),
                ..Default::default()
            },
        ];
        statement.ird().materialize(&prepared).expect("materialize");
        statement.mark_prepared("select customer_id, name".to_owned(), prepared);

        // An execution installs the executed IRD and a row count.
        statement.ird().clear_records();
        statement
            .ird()
            .materialize(&[Column {
                name: "customer_id".to_owned(),
                ..Default::default()
            }])
            .expect("materialize");
        statement.mark_executed(UNKNOWN_ROW_COUNT);
        assert_eq!(statement.num_result_cols(), Some(1));
        assert_eq!(statement.row_count(), Some(UNKNOWN_ROW_COUNT));

        statement.close_cursor();

        // The prepared state is restored: the prepare-time IRD is back, the
        // execution state is cleared, and the statement can run again.
        assert!(statement.is_prepared());
        assert_eq!(statement.num_result_cols(), Some(2));
        assert_eq!(statement.row_count(), None);
    }

    #[test]
    fn closing_a_direct_cursor_clears_the_ird() {
        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));
        statement
            .ird()
            .materialize(&[Column {
                name: "customer_id".to_owned(),
                ..Default::default()
            }])
            .expect("materialize");
        statement.mark_executed(UNKNOWN_ROW_COUNT);

        statement.close_cursor();

        assert!(!statement.is_prepared());
        assert_eq!(statement.num_result_cols(), None);
        assert_eq!(statement.row_count(), None);
    }

    #[test]
    fn the_row_count_is_fixed_by_the_execute_until_the_statement_resets() {
        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));

        statement.mark_executed(0);
        assert_eq!(statement.row_count(), Some(0));

        // A later execute replaces the cached count.
        statement.reset_execution();
        assert_eq!(statement.row_count(), None);
        statement.mark_executed(UNKNOWN_ROW_COUNT);
        assert_eq!(statement.row_count(), Some(UNKNOWN_ROW_COUNT));

        // Closing the cursor or a new execution discards it.
        statement.reset_execution();
        assert_eq!(statement.row_count(), None);
    }

    fn statement_and_connection() -> (Statement, Connection) {
        (
            Statement::new(StmtId::from(1), Connection::for_test(2)),
            Connection::new(
                Arc::new(crate::odbc::handles::Environment::new()),
                DbcId::from(3),
                WireConnId::new(4),
            ),
        )
    }

    /// A connection with two registered statements, for the connection-wide
    /// duplicate check.
    fn connection_with_two_statements() -> (
        Arc<Statement>,
        usize,
        Arc<Statement>,
        usize,
        Arc<Connection>,
    ) {
        let env = crate::odbc::handles::alloc_env();
        let dbc_id = crate::odbc::handles::alloc_dbc(env, WireConnId::new(1)).expect("dbc");
        let first_id = crate::odbc::handles::alloc_stmt(dbc_id).expect("first statement");
        let second_id = crate::odbc::handles::alloc_stmt(dbc_id).expect("second statement");
        let dbc = crate::odbc::handles::get_dbc(dbc_id).expect("dbc");
        let first = crate::odbc::handles::get_stmt(first_id).expect("first statement");
        let second = crate::odbc::handles::get_stmt(second_id).expect("second statement");
        (first, first_id.get(), second, second_id.get(), dbc)
    }

    #[test]
    fn a_new_statement_reports_a_generated_sql_cur_name() {
        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));
        let name = statement.effective_cursor_name();
        assert!(name.starts_with("SQL_CUR"), "unexpected name {name:?}");
        assert!(name.len() <= 18, "generated name {name:?} is too long");
        assert_eq!(statement.effective_cursor_name(), name);

        // A second statement gets a different generated name.
        let other = Statement::new(StmtId::from(2), Connection::for_test(2));
        assert_ne!(other.effective_cursor_name(), name);
    }

    #[test]
    fn a_set_cursor_name_wins_over_the_generated_default() {
        let (statement, connection) = statement_and_connection();
        assert!(statement.effective_cursor_name().starts_with("SQL_CUR"));

        assert_eq!(
            statement.set_cursor_name(&connection, 1, "read_back_name"),
            crate::odbc::SQL_SUCCESS
        );
        assert_eq!(
            statement.effective_cursor_name(),
            "read_back_name".to_owned()
        );
    }

    #[test]
    fn a_cursor_name_is_stored_and_a_rename_replaces_it() {
        let (statement, connection) = statement_and_connection();

        assert_eq!(
            statement.set_cursor_name(&connection, 1, "first_name"),
            crate::odbc::SQL_SUCCESS
        );
        assert_eq!(statement.cursor_name().as_deref(), Some("first_name"));

        assert_eq!(
            statement.set_cursor_name(&connection, 1, "second_name"),
            crate::odbc::SQL_SUCCESS
        );
        assert_eq!(statement.cursor_name().as_deref(), Some("second_name"));
    }

    #[test]
    fn an_invalid_cursor_name_is_rejected_and_leaves_the_previous_name() {
        let (statement, connection) = statement_and_connection();
        assert_eq!(
            statement.set_cursor_name(&connection, 1, "kept"),
            crate::odbc::SQL_SUCCESS
        );

        let too_long = "c".repeat(MAX_CURSOR_NAME_LENGTH + 1);
        for invalid in [
            "",
            "SQLCURprobe",
            "sql_curprobe",
            "SQL_CUR",
            too_long.as_str(),
        ] {
            assert_eq!(
                statement.set_cursor_name(&connection, 1, invalid),
                crate::odbc::SQL_ERROR,
                "name {invalid:?} should be rejected"
            );
            assert_eq!(statement.cursor_name().as_deref(), Some("kept"));
            let records = statement.diags().records();
            assert_eq!(records[0].state_str(), "34000");
        }

        // The 128-character maximum is accepted.
        let maximum = "c".repeat(MAX_CURSOR_NAME_LENGTH);
        assert_eq!(
            statement.set_cursor_name(&connection, 1, &maximum),
            crate::odbc::SQL_SUCCESS
        );
        assert_eq!(statement.cursor_name().as_deref(), Some(maximum.as_str()));
    }

    #[test]
    fn a_wide_cursor_name_maximum_counts_sqlwchar_units() {
        let (statement, connection) = statement_and_connection();

        // 128 non-ASCII units succeed and 129 are rejected.
        let maximum = "é".repeat(MAX_CURSOR_NAME_LENGTH);
        assert_eq!(
            statement.set_cursor_name_wide(&connection, 1, &maximum),
            crate::odbc::SQL_SUCCESS
        );
        let too_long = "é".repeat(MAX_CURSOR_NAME_LENGTH + 1);
        assert_eq!(
            statement.set_cursor_name_wide(&connection, 1, &too_long),
            crate::odbc::SQL_ERROR
        );
        let records = statement.diags().records();
        assert_eq!(records[0].state_str(), "34000");

        // A surrogate pair is two units: 126 ASCII units plus one non-BMP
        // character is 128 units (127 code points) and succeeds, while 127
        // ASCII units plus that character is 129 units and is rejected.
        let pair_maximum = format!("{}😀", "x".repeat(126));
        assert_eq!(
            statement.set_cursor_name_wide(&connection, 1, &pair_maximum),
            crate::odbc::SQL_SUCCESS
        );
        let pair_too_long = format!("{}😀", "x".repeat(127));
        assert_eq!(
            statement.set_cursor_name_wide(&connection, 1, &pair_too_long),
            crate::odbc::SQL_ERROR
        );
        let records = statement.diags().records();
        assert_eq!(records[0].state_str(), "34000");
    }

    #[test]
    fn an_executed_statement_rejects_a_cursor_name() {
        let (statement, connection) = statement_and_connection();
        statement.mark_executed(UNKNOWN_ROW_COUNT);

        assert_eq!(
            statement.set_cursor_name(&connection, 1, "after_execute"),
            crate::odbc::SQL_ERROR
        );
        assert_eq!(statement.cursor_name(), None);
        let records = statement.diags().records();
        assert_eq!(records[0].state_str(), "24000");

        // A cursor close returns the statement to an unexecuted, settable
        // state.
        statement.close_cursor();
        assert_eq!(
            statement.set_cursor_name(&connection, 1, "after_close"),
            crate::odbc::SQL_SUCCESS
        );
    }

    #[test]
    fn quoted_cursor_name_case_variants_are_distinct() {
        let (first, first_id, second, second_id, connection) = connection_with_two_statements();

        assert_eq!(
            first.set_cursor_name(&connection, first_id, "\"Foo\""),
            crate::odbc::SQL_SUCCESS
        );
        assert_eq!(
            second.set_cursor_name(&connection, second_id, "\"foo\""),
            crate::odbc::SQL_SUCCESS
        );
        assert_eq!(second.cursor_name().as_deref(), Some("\"foo\""));
    }

    #[test]
    fn wide_quoted_cursor_name_case_variants_are_distinct() {
        let (first, first_id, second, second_id, connection) = connection_with_two_statements();

        assert_eq!(
            first.set_cursor_name_wide(&connection, first_id, "\"Foo\""),
            crate::odbc::SQL_SUCCESS
        );
        assert_eq!(
            second.set_cursor_name_wide(&connection, second_id, "\"foo\""),
            crate::odbc::SQL_SUCCESS
        );
        assert_eq!(second.cursor_name().as_deref(), Some("\"foo\""));
    }

    #[test]
    fn bare_cursor_name_case_variants_are_duplicates() {
        let (first, first_id, second, second_id, connection) = connection_with_two_statements();

        assert_eq!(
            first.set_cursor_name(&connection, first_id, "CursorCase"),
            crate::odbc::SQL_SUCCESS
        );
        assert_eq!(
            second.set_cursor_name(&connection, second_id, "cursorcase"),
            crate::odbc::SQL_ERROR
        );
        assert_eq!(second.cursor_name(), None);
        let records = second.diags().records();
        assert_eq!(records[0].state_str(), "3C000");
    }

    #[test]
    fn identical_quoted_cursor_names_are_duplicates() {
        let (first, first_id, second, second_id, connection) = connection_with_two_statements();

        assert_eq!(
            first.set_cursor_name(&connection, first_id, "\"Foo\""),
            crate::odbc::SQL_SUCCESS
        );
        assert_eq!(
            second.set_cursor_name(&connection, second_id, "\"Foo\""),
            crate::odbc::SQL_ERROR
        );
        assert_eq!(second.cursor_name(), None);
        let records = second.diags().records();
        assert_eq!(records[0].state_str(), "3C000");
    }

    #[test]
    fn quoted_and_bare_cursor_names_are_distinct() {
        let (first, first_id, second, second_id, connection) = connection_with_two_statements();

        assert_eq!(
            first.set_cursor_name(&connection, first_id, "\"Foo\""),
            crate::odbc::SQL_SUCCESS
        );
        assert_eq!(
            second.set_cursor_name(&connection, second_id, "Foo"),
            crate::odbc::SQL_SUCCESS
        );
        assert_eq!(second.cursor_name().as_deref(), Some("Foo"));
    }

    #[test]
    fn a_quoted_cursor_name_may_contain_a_blank() {
        let (statement, connection) = statement_and_connection();

        assert_eq!(
            statement.set_cursor_name(&connection, 1, "\"cursor name\""),
            crate::odbc::SQL_SUCCESS
        );
        assert_eq!(statement.cursor_name().as_deref(), Some("\"cursor name\""));
    }

    #[test]
    fn page_rows_takes_the_larger_of_row_array_size_and_page_size() {
        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));
        assert_eq!(statement.page_rows(), crate::odbc::PAGE_SIZE);

        statement.effective_ard().set_array_size(1_000);
        assert_eq!(statement.page_rows(), 1_000);

        statement.effective_ard().set_array_size(20_000);
        assert_eq!(statement.page_rows(), flex_odbc_proto::PROTOCOL_MAX_ROWS);
    }

    #[test]
    fn an_async_operation_keeps_its_entry_function_tag_until_delivered() {
        use super::AsyncPoll;
        use crate::odbc::async_exec::EntryFunction;

        let statement = Statement::new(StmtId::from(1), Connection::for_test(2));
        assert_eq!(statement.async_tag(), None);
        assert!(statement.begin_async(EntryFunction::SqlExecDirect));
        assert!(!statement.begin_async(EntryFunction::SqlExecute));
        assert_eq!(statement.async_tag(), Some(EntryFunction::SqlExecDirect));
        assert_eq!(statement.poll_async(), AsyncPoll::Running);
        statement.finish_async(crate::odbc::SQL_SUCCESS_WITH_INFO);
        assert_eq!(
            statement.poll_async(),
            AsyncPoll::Done(crate::odbc::SQL_SUCCESS_WITH_INFO)
        );
        assert_eq!(statement.async_tag(), None);
    }

    #[test]
    fn a_describe_param_cache_entry_is_reused_and_invalidated() {
        fn metadata(column_size: isize) -> ParameterMetadata {
            ParameterMetadata {
                data_type: 12,
                column_size,
                decimal_digits: 0,
                nullable: 1,
            }
        }

        let connection = Connection::for_test(2);
        connection.mark_connected();
        let statement = Statement::new(StmtId::from(1), connection);

        assert_eq!(statement.cached_describe_param(1), None);
        let generation = statement.describe_param_generation();
        assert!(statement.cache_describe_param(1, metadata(10), generation));
        assert_eq!(statement.cached_describe_param(1), Some(metadata(10)));
        assert_eq!(
            statement.describe_param_generation(),
            generation,
            "storing a record does not change the generation"
        );
        assert!(statement.cache_describe_param(1, metadata(30), generation));
        assert_eq!(
            statement.cached_describe_param(1),
            Some(metadata(30)),
            "a newer record replaces the earlier one"
        );

        // A record captured at a stale generation is rejected.
        let stale_generation = statement.describe_param_generation();
        statement.mark_prepared("select ?".to_owned(), Vec::new());
        assert_eq!(statement.cached_describe_param(1), None);
        assert!(!statement.cache_describe_param(1, metadata(10), stale_generation));
        assert_eq!(statement.cached_describe_param(1), None);

        let check_transition = |transition: &dyn Fn(&Statement)| {
            let generation = statement.describe_param_generation();
            assert!(statement.cache_describe_param(1, metadata(10), generation));
            assert_eq!(statement.cached_describe_param(1), Some(metadata(10)));
            transition(&statement);
            assert_eq!(
                statement.describe_param_generation(),
                generation.wrapping_add(1),
                "the transition bumps the generation"
            );
            assert_eq!(
                statement.cached_describe_param(1),
                None,
                "the transition clears the cache"
            );
        };
        check_transition(&|statement| {
            statement.mark_prepared("select ?".to_owned(), Vec::new());
        });
        check_transition(&|statement| statement.clear_prepared());
        check_transition(&|statement| statement.close_cursor());
        check_transition(&|statement| statement.begin_exec_direct(false));
        check_transition(&|statement| statement.begin_catalog_call());
        check_transition(&|statement| {
            statement.mark_executed(0);
            statement.mark_direct_executed("select ?".to_owned());
        });

        // Two threads store with captured generations while invalidating and
        // looking up; a surviving entry always belongs to the current
        // generation, and a stale insert is rejected after an invalidation.
        let statement = Arc::new(statement);
        let writer = Arc::clone(&statement);
        let writer = std::thread::spawn(move || {
            for iteration in 0..2_000u64 {
                let generation = writer.describe_param_generation();
                writer.cache_describe_param(1, metadata(generation as isize), generation);
                if iteration % 3 == 0 {
                    writer.clear_prepared();
                    assert!(!writer.cache_describe_param(
                        1,
                        metadata(generation as isize),
                        generation
                    ));
                }
            }
            writer.clear_prepared();
        });
        let reader = Arc::clone(&statement);
        let reader = std::thread::spawn(move || {
            for _ in 0..2_000 {
                let _ = reader.cached_describe_param(1);
                let cache = crate::odbc::handles::lock(&reader.describe_param_cache);
                for record in cache.entries.values() {
                    assert_eq!(
                        record.column_size, cache.generation as isize,
                        "a record from an old generation must never be visible"
                    );
                }
            }
        });
        writer.join().expect("writer thread");
        reader.join().expect("reader thread");
        assert_eq!(statement.cached_describe_param(1), None);
    }

    #[test]
    fn associating_a_freed_descriptor_is_rejected() {
        use crate::odbc::handles;
        use crate::odbc::{
            SQL_ATTR_APP_PARAM_DESC, SQL_ATTR_APP_ROW_DESC, SQL_HANDLE_DBC, SQL_HANDLE_DESC,
            SQL_HANDLE_ENV, SQL_HANDLE_STMT, SQL_SUCCESS,
        };

        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let stmt_id = handles::alloc_stmt(dbc).expect("stmt");
        let desc_id = handles::alloc_desc(dbc).expect("desc");
        let descriptor = handles::get_desc(desc_id).expect("descriptor");
        let statement = handles::get_stmt(stmt_id).expect("statement");

        assert_eq!(
            handles::free(SQL_HANDLE_DESC, handles::to_handle(desc_id.get())),
            SQL_SUCCESS
        );
        assert!(!handles::is_live(desc_id.get()));

        for attribute in [SQL_ATTR_APP_ROW_DESC, SQL_ATTR_APP_PARAM_DESC] {
            // A fixed `associate_app_descriptor` may report rejection with a
            // return value; the association slot is the observable contract.
            let _ = statement.associate_app_descriptor(attribute, desc_id, Arc::clone(&descriptor));
        }

        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );

        for attribute in [SQL_ATTR_APP_ROW_DESC, SQL_ATTR_APP_PARAM_DESC] {
            assert_ne!(
                statement.descriptor_handle(attribute),
                Some(desc_id.get()),
                "a freed descriptor handle must not be associated with the statement"
            );
            assert_eq!(
                statement.descriptor_handle(attribute),
                statement.implicit_descriptor_handle(attribute),
                "the statement keeps its implicit descriptor after the rejected association"
            );
        }
    }

    #[test]
    fn descriptor_free_removes_the_token_before_dissociating_statements() {
        use crate::odbc::handles;
        use crate::odbc::{
            SQL_ATTR_APP_ROW_DESC, SQL_HANDLE_DBC, SQL_HANDLE_DESC, SQL_HANDLE_ENV,
            SQL_HANDLE_STMT, SQL_SUCCESS,
        };
        use std::time::{Duration, Instant};

        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let stmt_id = handles::alloc_stmt(dbc).expect("stmt");
        let desc_id = handles::alloc_desc(dbc).expect("desc");
        let descriptor = handles::get_desc(desc_id).expect("descriptor");
        let statement = handles::get_stmt(stmt_id).expect("statement");

        statement.associate_app_descriptor(SQL_ATTR_APP_ROW_DESC, desc_id, descriptor);
        assert_eq!(
            statement.descriptor_handle(SQL_ATTR_APP_ROW_DESC),
            Some(desc_id.get())
        );

        // Hold the statement's association lock so the free's dissociate step
        // must wait on it. The token must leave the registry before that wait.
        let guard = crate::odbc::handles::lock(&statement.app_row_desc);
        let free_thread = std::thread::spawn(move || {
            handles::free(SQL_HANDLE_DESC, handles::to_handle(desc_id.get()))
        });

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut removed_while_locked = false;
        while Instant::now() < deadline {
            if !handles::is_live(desc_id.get()) {
                removed_while_locked = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(guard);
        let free_result = free_thread.join().expect("free thread");

        // Clean up before asserting so a red run leaves no live handles.
        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );

        assert!(
            removed_while_locked,
            "the descriptor token must leave the registry before the free waits on the statement association lock"
        );
        assert_eq!(free_result, SQL_SUCCESS);
        assert_eq!(
            statement.descriptor_handle(SQL_ATTR_APP_ROW_DESC),
            statement.implicit_descriptor_handle(SQL_ATTR_APP_ROW_DESC),
            "free clears the statement's association to the descriptor"
        );
    }
}
