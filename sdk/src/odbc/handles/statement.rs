//! Statement handle.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use flex_odbc_proto::{
    Column, GetColumnsRequest, GetForeignKeysRequest, GetPrimaryKeysRequest, GetTablesRequest,
    Page, Result as ResultMeta,
};

use super::lock;
use crate::odbc::descriptor::{Descriptor, DescriptorKind};
use crate::odbc::diag::DiagSink;
use crate::odbc::result_set::ResultSet;
use crate::odbc::{SQLLEN, SQLSMALLINT};

/// The row count reported when the number of affected or returned rows is not
/// available, as the reference defines it for DML and as the capture reports
/// for a non-empty SELECT and a successful non-query.
pub const UNKNOWN_ROW_COUNT: SQLLEN = -1;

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

impl TableFilters {
    /// Build the wire request for one catalog call.
    pub fn request(
        &self,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
    ) -> GetTablesRequest {
        GetTablesRequest {
            connection_id,
            statement_id,
            catalog: self.catalog.clone(),
            schema: self.schema.clone(),
            table: self.table.clone(),
            table_type: self.table_type.clone(),
            max_rows,
        }
    }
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

impl ColumnFilters {
    /// Build the wire request for one catalog call.
    pub fn request(
        &self,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
    ) -> GetColumnsRequest {
        GetColumnsRequest {
            connection_id,
            statement_id,
            catalog: self.catalog.clone(),
            schema: self.schema.clone(),
            table: self.table.clone(),
            column: self.column.clone(),
            max_rows,
        }
    }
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

impl PrimaryKeyFilters {
    /// Build the wire request for one catalog call.
    pub fn request(
        &self,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
    ) -> GetPrimaryKeysRequest {
        GetPrimaryKeysRequest {
            connection_id,
            statement_id,
            catalog: self.catalog.clone(),
            schema: self.schema.clone(),
            table: self.table.clone(),
            max_rows,
        }
    }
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

impl ForeignKeyFilters {
    /// Build the wire request for one catalog call.
    pub fn request(
        &self,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
    ) -> GetForeignKeysRequest {
        GetForeignKeysRequest {
            connection_id,
            statement_id,
            pk_catalog: self.pk_catalog.clone(),
            pk_schema: self.pk_schema.clone(),
            pk_table: self.pk_table.clone(),
            fk_catalog: self.fk_catalog.clone(),
            fk_schema: self.fk_schema.clone(),
            fk_table: self.fk_table.clone(),
            max_rows,
        }
    }
}

pub struct Statement {
    pub connection: usize,
    /// The most recent result set. `None` means nothing has been executed or
    /// the statement has no result set.
    pub result: Mutex<Option<ResultSet>>,
    /// The most recent execute completed successfully. A successful non-query
    /// execute sets this even though it installs no result set, which
    /// distinguishes it from a never-executed or closed statement.
    executed: AtomicBool,
    /// The row count cached by that execute. It is fixed when the result is
    /// installed, so later fetches do not change it.
    row_count: AtomicIsize,
    /// A successful prepare installed the query and its IRD; no cursor or row
    /// count exists until an execute runs it.
    prepared: AtomicBool,
    /// The SQL text installed by the last successful prepare. The sidecar
    /// stores the query that `SQLExecute` re-runs; the host keeps the text as
    /// part of the statement's prepared state.
    prepared_query: Mutex<Option<String>>,
    /// The column metadata the prepare reply installed. Closing an executed
    /// prepared statement's cursor restores the IRD from these columns.
    prepared_columns: Mutex<Vec<Column>>,
    /// Application row descriptor.
    pub ard: Descriptor,
    /// Application parameter descriptor.
    pub apd: Descriptor,
    /// Implementation row descriptor.
    pub ird: Descriptor,
    /// Implementation parameter descriptor.
    pub ipd: Descriptor,
    /// Host-local `SQLSetStmtAttr`/`SQLGetStmtAttr` state.
    pub attributes: crate::odbc::attributes::StatementAttributes,
    pub diags: DiagSink,
}

impl Statement {
    pub(super) fn new(handle: usize, connection: usize) -> Self {
        Self {
            connection,
            result: Mutex::new(None),
            executed: AtomicBool::new(false),
            row_count: AtomicIsize::new(UNKNOWN_ROW_COUNT),
            prepared: AtomicBool::new(false),
            prepared_query: Mutex::new(None),
            prepared_columns: Mutex::new(Vec::new()),
            ard: Descriptor::implicit(DescriptorKind::Ard, handle),
            apd: Descriptor::implicit(DescriptorKind::Apd, handle),
            ird: Descriptor::implicit(DescriptorKind::Ird, handle),
            ipd: Descriptor::implicit(DescriptorKind::Ipd, handle),
            attributes: crate::odbc::attributes::StatementAttributes::new(),
            diags: DiagSink::new(),
        }
    }

    /// Mark the statement unexecuted before a new execution starts or when the
    /// cursor is closed, discarding the cached row count.
    pub fn reset_execution(&self) {
        self.row_count.store(UNKNOWN_ROW_COUNT, Ordering::Release);
        self.executed.store(false, Ordering::Release);
    }

    /// Record a successful execute and the row count it cached, with or
    /// without a result set.
    pub fn mark_executed(&self, row_count: SQLLEN) {
        self.row_count.store(row_count, Ordering::Release);
        self.executed.store(true, Ordering::Release);
    }

    /// The 1-based row number of the cursor's current row, or 0 before the
    /// first row of the current result set.
    pub fn row_number(&self) -> usize {
        let result = lock(&self.result);
        result
            .as_ref()
            .map_or(0, |result_set| result_set.cursor.row_number())
    }

    /// The row count cached by the last successful execute, or `None` when the
    /// statement has not completed one. A prepare installs no count.
    pub fn row_count(&self) -> Option<SQLLEN> {
        if !self.executed.load(Ordering::Acquire) {
            return None;
        }
        Some(self.row_count.load(Ordering::Acquire))
    }

    /// Record a successful prepare: the query text and the columns the prepare
    /// reply installed. Preparing replaces the statement, so any prior
    /// execution state is cleared.
    pub fn mark_prepared(&self, query: String, columns: Vec<Column>) {
        *lock(&self.prepared_query) = Some(query);
        *lock(&self.prepared_columns) = columns;
        self.prepared.store(true, Ordering::Release);
        self.reset_execution();
    }

    /// Discard the prepared query, returning the statement to the idle state.
    pub fn clear_prepared(&self) {
        *lock(&self.prepared_query) = None;
        *lock(&self.prepared_columns) = Vec::new();
        self.prepared.store(false, Ordering::Release);
    }

    /// Return the statement to the state a cursor close leaves it in. A
    /// prepared statement goes back to the prepared state with its prepare-time
    /// IRD restored, so it can be executed again; a directly executed
    /// statement becomes idle with no IRD.
    pub fn close_cursor(&self) {
        self.reset_execution();
        if self.is_prepared() {
            let columns = lock(&self.prepared_columns);
            self.ird.materialize(&columns);
        } else {
            self.ird.clear_records();
        }
    }

    /// Discard the statement's query and result state before a catalog call.
    ///
    /// A catalog call replaces the statement's query state: the prepared query,
    /// the prior result, the cached row count, and the IRD are all cleared.
    pub fn begin_catalog_call(&self) {
        self.reset_execution();
        self.clear_prepared();
        *lock(&self.result) = None;
        self.ird.clear_records();
    }

    /// Install a successful catalog reply, returning the row count to cache.
    ///
    /// The IRD is materialized from the reply's columns so the metadata
    /// functions read the catalog result like any other result set. The count
    /// follows the execute install rule: `0` for an empty initial page and
    /// "not available" otherwise.
    pub fn install_catalog_result(&self, result: ResultMeta, page: Page) -> SQLLEN {
        let row_count = if page.rows.is_empty() && !page.has_more {
            0
        } else {
            UNKNOWN_ROW_COUNT
        };
        self.ird.materialize(&result.columns);
        *lock(&self.result) = Some(ResultSet::with_limit(
            result,
            page,
            self.attributes.max_rows(),
        ));
        self.mark_executed(row_count);
        row_count
    }

    /// Whether a successful prepare installed a query that has not been
    /// replaced. Executing a prepared statement keeps this true so it can be
    /// re-executed after its cursor is closed.
    pub fn is_prepared(&self) -> bool {
        self.prepared.load(Ordering::Acquire)
    }

    /// The SQL text installed by the last successful prepare.
    pub fn prepared_query(&self) -> Option<String> {
        lock(&self.prepared_query).clone()
    }

    /// The number of columns in the implementation row descriptor, or `None`
    /// when the statement is neither prepared nor executed.
    pub fn num_result_cols(&self) -> Option<SQLSMALLINT> {
        if !self.executed.load(Ordering::Acquire) && !self.prepared.load(Ordering::Acquire) {
            return None;
        }
        // A descriptor cannot realistically exceed SQLSMALLINT, but the count
        // is not bounded by the wire, so clamp rather than wrap.
        Some(SQLSMALLINT::try_from(self.ird.records().len()).unwrap_or(SQLSMALLINT::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::{Statement, UNKNOWN_ROW_COUNT};

    #[test]
    fn a_new_statement_is_unexecuted() {
        let statement = Statement::new(1, 2);

        assert_eq!(statement.num_result_cols(), None);
        assert_eq!(statement.row_count(), None);
    }

    #[test]
    fn a_successful_execute_reports_the_descriptor_count_until_it_is_reset() {
        let statement = Statement::new(1, 2);
        statement.ird.materialize(&[
            flex_odbc_proto::Column {
                name: "customer_id".to_owned(),
                ..Default::default()
            },
            flex_odbc_proto::Column {
                name: "name".to_owned(),
                ..Default::default()
            },
        ]);

        // A non-query execute sets the state without installing a descriptor.
        statement.mark_executed(UNKNOWN_ROW_COUNT);
        assert_eq!(statement.num_result_cols(), Some(2));

        statement.ird.clear_records();
        assert_eq!(statement.num_result_cols(), Some(0));

        statement.reset_execution();
        assert_eq!(statement.num_result_cols(), None);
    }

    #[test]
    fn a_prepared_statement_reports_its_descriptor_without_a_row_count() {
        let statement = Statement::new(1, 2);
        statement.ird.materialize(&[
            flex_odbc_proto::Column {
                name: "customer_id".to_owned(),
                ..Default::default()
            },
            flex_odbc_proto::Column {
                name: "name".to_owned(),
                ..Default::default()
            },
        ]);

        statement.mark_prepared(
            "select customer_id, name".to_owned(),
            vec![
                flex_odbc_proto::Column {
                    name: "customer_id".to_owned(),
                    ..Default::default()
                },
                flex_odbc_proto::Column {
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
        let statement = Statement::new(1, 2);
        statement.mark_executed(UNKNOWN_ROW_COUNT);

        statement.mark_prepared("select 1".to_owned(), Vec::new());

        assert_eq!(statement.row_count(), None);
        assert_eq!(statement.prepared_query().as_deref(), Some("select 1"));
    }

    #[test]
    fn closing_a_prepared_cursor_restores_the_prepare_time_ird() {
        let statement = Statement::new(1, 2);
        let prepared = vec![
            flex_odbc_proto::Column {
                name: "customer_id".to_owned(),
                ..Default::default()
            },
            flex_odbc_proto::Column {
                name: "name".to_owned(),
                ..Default::default()
            },
        ];
        statement.ird.materialize(&prepared);
        statement.mark_prepared("select customer_id, name".to_owned(), prepared);

        // An execution installs the executed IRD and a row count.
        statement.ird.clear_records();
        statement.ird.materialize(&[flex_odbc_proto::Column {
            name: "customer_id".to_owned(),
            ..Default::default()
        }]);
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
        let statement = Statement::new(1, 2);
        statement.ird.materialize(&[flex_odbc_proto::Column {
            name: "customer_id".to_owned(),
            ..Default::default()
        }]);
        statement.mark_executed(UNKNOWN_ROW_COUNT);

        statement.close_cursor();

        assert!(!statement.is_prepared());
        assert_eq!(statement.num_result_cols(), None);
        assert_eq!(statement.row_count(), None);
    }

    #[test]
    fn the_row_count_is_fixed_by_the_execute_until_the_statement_resets() {
        let statement = Statement::new(1, 2);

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
}
