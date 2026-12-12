use std::collections::{HashMap, HashSet};
use std::path::Path;

use flex_odbc_proto::{
    AttributeResponse, AuthMaterial, DescribeParamResponse, GetInfoResponse, OAuth2Auth,
    OperationResponse, Parameter, RefreshAuthResponse, SetPosOperation, SetPosRequest,
    auth_material, set_attribute_request,
};

use crate::data::CsvDataSource;
use crate::model::{
    CancelFlag, ColumnCatalog, ColumnFilters, ColumnPrivilegeFilters, ColumnPrivilegesCatalog,
    DataCell, DataPage, ForeignKeyCatalog, ForeignKeyFilters, PrimaryKeyCatalog, PrimaryKeyFilters,
    ProcedureColumnFilters, ProcedureColumnsCatalog, ProceduresCatalog, ProceduresFilters,
    QueryCatalog, QueryEvaluator, QueryKind, QueryNormalizer, RowCursor, SampleData,
    SpecialColumnFilters, SpecialColumnsCatalog, StatisticsCatalog, StatisticsFilters,
    TableCatalog, TableFilters, TablePrivilegeFilters, TablePrivilegesCatalog,
    attach_output_parameters, substitute_parameters,
};
use crate::view::{ResponseFactory, ResultProjection};

use super::Backend;
use super::held_token::HeldToken;

const SQL_ATTR_ODBC_VERSION: i32 = 200;

/// The forwarded statement attribute identifiers and discrete values the
/// sample policy recognizes (ADR 0012 decision 3).
const SQL_ATTR_NOSCAN: i32 = 2;
const SQL_ATTR_MAX_LENGTH: i32 = 3;
const SQL_ATTR_ASYNC_ENABLE: i32 = 4;
const SQL_ATTR_KEYSET_SIZE: i32 = 8;
const SQL_ATTR_SIMULATE_CURSOR: i32 = 10;
const SQL_ATTR_USE_BOOKMARKS: i32 = 12;
const SQL_ATTR_ENABLE_AUTO_IPD: i32 = 15;
const SQL_ATTR_FETCH_BOOKMARK_PTR: i32 = 16;
const SQL_ATTR_PARAM_BIND_OFFSET_PTR: i32 = 17;
const SQL_ATTR_PARAM_BIND_TYPE: i32 = 18;
const SQL_ATTR_PARAM_OPERATION_PTR: i32 = 19;
const SQL_ATTR_PARAM_STATUS_PTR: i32 = 20;
const SQL_ATTR_PARAMS_PROCESSED_PTR: i32 = 21;
const SQL_ATTR_PARAMSET_SIZE: i32 = 22;
const SQL_ATTR_ROW_OPERATION_PTR: i32 = 24;
const SQL_ATTR_METADATA_ID: i32 = 10014;

/// The forwarded connection attribute identifiers and discrete values the
/// sample policy recognizes (ADR 0012 decision 3).
const SQL_ATTR_ACCESS_MODE: i32 = 101;
const SQL_ATTR_AUTOCOMMIT: i32 = 102;
const SQL_ATTR_LOGIN_TIMEOUT: i32 = 103;
const SQL_ATTR_TRACE: i32 = 104;
const SQL_ATTR_TRACEFILE: i32 = 105;
const SQL_ATTR_TRANSLATE_LIB: i32 = 106;
const SQL_ATTR_TRANSLATE_OPTION: i32 = 107;
const SQL_ATTR_TXN_ISOLATION: i32 = 108;
const SQL_ATTR_CURRENT_CATALOG: i32 = 109;
const SQL_ATTR_ODBC_CURSORS: i32 = 110;
const SQL_ATTR_QUIET_MODE: i32 = 111;
const SQL_ATTR_PACKET_SIZE: i32 = 112;
const SQL_ATTR_CONNECTION_TIMEOUT: i32 = 113;
const SQL_ATTR_DISCONNECT_BEHAVIOR: i32 = 114;
const SQL_ATTR_ENLIST_IN_DTC: i32 = 1207;
const SQL_ATTR_ENLIST_IN_XA: i32 = 1208;
const SQL_ATTR_AUTO_IPD: i32 = 10001;

const SQL_MODE_READ_WRITE: u64 = 0;
const SQL_MODE_READ_ONLY: u64 = 1;
const SQL_AUTOCOMMIT_OFF: u64 = 0;
const SQL_AUTOCOMMIT_ON: u64 = 1;
const SQL_TXN_READ_UNCOMMITTED: u64 = 1;
const SQL_TXN_READ_COMMITTED: u64 = 2;
const SQL_TXN_REPEATABLE_READ: u64 = 4;
const SQL_TXN_SERIALIZABLE: u64 = 8;
const SQL_DRIVER_NOPROMPT: u64 = 0;
const SQL_DRIVER_COMPLETE: u64 = 1;
const SQL_DRIVER_PROMPT: u64 = 2;
const SQL_DRIVER_COMPLETE_REQUIRED: u64 = 3;

const SQL_NOSCAN_OFF: u64 = 0;
const SQL_NOSCAN_ON: u64 = 1;
const SQL_ASYNC_ENABLE_OFF: u64 = 0;
const SQL_ASYNC_ENABLE_ON: u64 = 1;
const SQL_UB_OFF: u64 = 0;
const SQL_UB_ON: u64 = 1;
const SQL_UB_VARIABLE: u64 = 2;

/// The remaining results of an executed batch. The immediate first result has
/// already been returned; `more_results` serves these in order.
#[derive(Debug, Clone)]
enum BatchItem {
    /// A statement whose result set is materialized when it is reached.
    Select(String),
    /// A row-count-only searched DML.
    Count(u64),
}

/// Split an executed batch at semicolons. The fixture batches contain no
/// semicolon inside a literal, quoted identifier, or comment.
fn split_statements(query: &str) -> Vec<&str> {
    query
        .split(';')
        .map(str::trim)
        .filter(|statement| !statement.is_empty())
        .collect()
}

/// A CSV-backed backend with an in-memory connection table.
#[derive(Debug)]
pub struct CsvBackend {
    next_connection_id: u64,
    connections: HashMap<u64, bool>,
    evaluator: QueryEvaluator,
    cursors: HashMap<(u64, u64), RowCursor>,
    prepared: HashMap<(u64, u64), String>,
    /// The original text of a successful `exec_direct`, before parameter
    /// substitution, kept while its cursor is live for `describe_param`.
    direct_executed: HashMap<(u64, u64), String>,
    /// The remaining result sets and row counts of an executed batch, in
    /// order. The first result was returned by the execute itself.
    batch_results: HashMap<(u64, u64), Vec<BatchItem>>,
    /// The one statement on a connection with results pending (the sample
    /// reports SQL_MAX_CONCURRENT_ACTIVITIES 1).
    active_statement: HashMap<u64, u64>,
    /// Connections on which `set nocount on` suppresses affected-row counts.
    nocount: HashSet<u64>,
    /// The access token held per open connection after a refresh.
    tokens: HashMap<u64, HeldToken>,
    /// Forwarded statement attribute values stored by the sample policy, keyed
    /// by statement and raw `SQL_ATTR_*` identifier.
    statement_attributes: HashMap<(u64, u64), HashMap<i32, u64>>,
    /// Forwarded connection attribute values, created with the connection and
    /// cleared by `free_connect`; it survives connect and disconnect.
    connection_attributes: HashMap<u64, ConnectionAttributeStore>,
    /// The `allow_ui` value each connection acknowledged from an integrated
    /// marker. The CSV sample records it and runs no SSPI exchange.
    integrated_allow_ui: HashMap<u64, bool>,
    /// The cancellation check for the operation currently in flight. The
    /// router installs one per call; the default is never cancelled.
    cancel: CancelFlag,
}

/// The per-connection forwarded attribute store: integer/pointer values plus
/// the one character-valued attribute.
#[derive(Debug, Default)]
struct ConnectionAttributeStore {
    integers: HashMap<i32, u64>,
    catalog: Option<String>,
}

impl CsvBackend {
    /// Load the fixture data from `FLEX_ODBC_SAMPLE_DATA`.
    pub fn load() -> Result<Self, String> {
        Ok(Self::from_data(CsvDataSource::load()?))
    }

    /// Load the fixture data from an explicit directory (used by unit tests).
    pub fn load_from(dir: &Path) -> Result<Self, String> {
        Ok(Self::from_data(CsvDataSource::load_from(dir)?))
    }

    fn from_data(data: SampleData) -> Self {
        Self {
            next_connection_id: 1,
            connections: HashMap::new(),
            evaluator: QueryEvaluator::new(data),
            cursors: HashMap::new(),
            prepared: HashMap::new(),
            direct_executed: HashMap::new(),
            batch_results: HashMap::new(),
            active_statement: HashMap::new(),
            nocount: HashSet::new(),
            tokens: HashMap::new(),
            statement_attributes: HashMap::new(),
            connection_attributes: HashMap::new(),
            integrated_allow_ui: HashMap::new(),
            cancel: CancelFlag::default(),
        }
    }

    /// Whether another statement on the connection already has results
    /// pending, so this one may not open a cursor.
    fn is_busy(&self, connection_id: u64, statement_id: u64) -> bool {
        matches!(
            self.active_statement.get(&connection_id),
            Some(active) if *active != statement_id
        )
    }

    /// Record that this statement now has results pending.
    fn activate(&mut self, connection_id: u64, statement_id: u64) {
        self.active_statement.insert(connection_id, statement_id);
    }

    /// Release the slot when this statement is the one holding it.
    fn deactivate(&mut self, connection_id: u64, statement_id: u64) {
        if self.active_statement.get(&connection_id) == Some(&statement_id) {
            self.active_statement.remove(&connection_id);
        }
    }

    /// Drop the active statement on a connection (disconnect/free_connect).
    fn clear_active_connection(&mut self, connection_id: u64) {
        self.active_statement.remove(&connection_id);
    }

    /// Drop one statement's remaining batch results.
    fn clear_batch_results(&mut self, connection_id: u64, statement_id: u64) {
        self.batch_results.remove(&(connection_id, statement_id));
    }

    /// Drop every remaining batch result on one connection.
    fn clear_batch_results_connection(&mut self, connection_id: u64) {
        self.batch_results
            .retain(|(batch_connection, _), _| *batch_connection != connection_id);
    }

    /// Classify the non-first statements of a batch into the results
    /// `more_results` serves in order. Unknown SQL is `None`.
    fn plan_batch(&self, statements: &[&str]) -> Option<Vec<BatchItem>> {
        let mut items = Vec::new();
        for statement in &statements[1..] {
            let spec = QueryCatalog::lookup(&QueryNormalizer::normalize(statement))?;
            items.push(match spec.kind {
                QueryKind::AffectedRows(rows) => BatchItem::Count(rows),
                // A searched DML that matched no rows still advances with
                // SQL_SUCCESS in a batch; SQLRowCount reports SQL_NO_DATA.
                QueryKind::NoRowsAffected | QueryKind::NonQuery | QueryKind::Empty => {
                    BatchItem::Count(0)
                }
                _ => BatchItem::Select((*statement).to_owned()),
            });
        }
        Some(items)
    }

    /// Execute a multi-statement batch: return the first result and retain the
    /// rest for `more_results`.
    fn execute_batch(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        statements: &[&str],
        max_rows: u32,
    ) -> OperationResponse {
        if self.is_busy(connection_id, statement_id) {
            return busy_failure();
        }
        let Some(items) = self.plan_batch(statements) else {
            return ResponseFactory::failure("HY000", "unknown query");
        };
        let spec = match QueryCatalog::lookup(&QueryNormalizer::normalize(statements[0])) {
            Some(spec) => spec,
            None => return ResponseFactory::failure("HY000", "unknown query"),
        };
        // A result set scans and builds its page before the batch state is
        // replaced, so a cancel leaves the prior state untouched.
        if matches!(
            spec.kind,
            QueryKind::AffectedRows(_)
                | QueryKind::NoRowsAffected
                | QueryKind::NonQuery
                | QueryKind::Empty
        ) {
            self.cursors.remove(&(connection_id, statement_id));
            self.batch_results
                .insert((connection_id, statement_id), items);
            self.activate(connection_id, statement_id);
            return match spec.kind {
                QueryKind::AffectedRows(rows) => {
                    if self.nocount.contains(&connection_id) {
                        ResponseFactory::success_with_unavailable_affected_rows(connection_id)
                    } else {
                        ResponseFactory::success_with_affected_rows(connection_id, rows)
                    }
                }
                QueryKind::NoRowsAffected => ResponseFactory::no_data(connection_id),
                _ => ResponseFactory::success(connection_id),
            };
        }
        let Some(selection) = self.evaluator.evaluate_checked(&spec, &self.cancel) else {
            return ResponseFactory::cancelled();
        };
        let mut cursor = RowCursor::new(selection.rows);
        let Some(page) = cursor.try_take_page(max_rows, &self.cancel) else {
            return ResponseFactory::cancelled();
        };
        self.cursors.remove(&(connection_id, statement_id));
        self.batch_results
            .insert((connection_id, statement_id), items);
        self.activate(connection_id, statement_id);
        self.cursors.insert((connection_id, statement_id), cursor);
        ResponseFactory::success_with_result(
            connection_id,
            ResultProjection::result(&selection.schema),
            ResultProjection::page(&page),
        )
    }

    /// The SQL text prepared on a statement, if any.
    pub fn prepared_query(&self, connection_id: u64, statement_id: u64) -> Option<&str> {
        self.prepared
            .get(&(connection_id, statement_id))
            .map(String::as_str)
    }

    /// The `allow_ui` value recorded for a connection's integrated marker.
    pub fn integrated_allow_ui(&self, connection_id: u64) -> Option<bool> {
        self.integrated_allow_ui.get(&connection_id).copied()
    }
}

/// Validate a received `AuthMaterial` exactly as the wire-shape rules do.
fn validate_material(material: &AuthMaterial) -> Result<(), String> {
    let Some(kind) = &material.kind else {
        return Err("auth material carries no kind".to_owned());
    };
    match kind {
        auth_material::Kind::Anonymous(_) => Ok(()),
        auth_material::Kind::Basic(basic) => {
            if basic.user.is_empty() {
                return Err("Basic.user is empty".to_owned());
            }
            Ok(())
        }
        auth_material::Kind::UidOnly(uid_only) => {
            if uid_only.user.is_empty() {
                return Err("UidOnly.user is empty".to_owned());
            }
            Ok(())
        }
        auth_material::Kind::Bearer(bearer) => {
            if bearer.token.is_empty() {
                return Err("Bearer.token is empty".to_owned());
            }
            Ok(())
        }
        auth_material::Kind::ApiKey(api_key) => {
            if api_key.value.is_empty() {
                return Err("ApiKey.value is empty".to_owned());
            }
            Ok(())
        }
        auth_material::Kind::Oauth2(oauth2) => {
            if oauth2.access_token.is_empty() {
                return Err("OAuth2.access_token is empty".to_owned());
            }
            if oauth2.token_type.is_empty() {
                return Err("OAuth2.token_type is empty".to_owned());
            }
            if !oauth2.token_type.eq_ignore_ascii_case("Bearer") {
                return Err("OAuth2.token_type is not Bearer".to_owned());
            }
            Ok(())
        }
        // The marker is acknowledged, not authenticated: the CSV sample runs
        // no SSPI exchange.
        auth_material::Kind::Integrated(_) => Ok(()),
    }
}

/// Validate a received refresh material: an access token and a `Bearer`
/// token type are required.
fn validate_refresh(auth: &OAuth2Auth) -> Result<(), String> {
    if auth.access_token.is_empty() {
        return Err("OAuth2.access_token is empty".to_owned());
    }
    if !auth.token_type.eq_ignore_ascii_case("Bearer") {
        return Err("OAuth2.token_type is not Bearer".to_owned());
    }
    Ok(())
}

/// The captured SQL Server busy error for a connection whose one active
/// statement already has results pending.
fn busy_failure() -> OperationResponse {
    ResponseFactory::failure("HY000", "Connection is busy with results for another hstmt")
}

impl Backend for CsvBackend {
    fn set_cancel(&mut self, cancel: CancelFlag) {
        self.cancel = cancel;
    }

    fn free_env(&mut self) {
        self.tokens.clear();
    }

    fn set_env_attr(&mut self, attribute: i32, value: i64) -> OperationResponse {
        if attribute != SQL_ATTR_ODBC_VERSION {
            return ResponseFactory::failure("HY092", "unsupported environment attribute");
        }
        if value != 2 && value != 3 {
            return ResponseFactory::failure("HY024", "invalid SQL_ATTR_ODBC_VERSION value");
        }
        ResponseFactory::success(0)
    }

    fn alloc_connect(&mut self) -> OperationResponse {
        let connection_id = self.next_connection_id;
        self.next_connection_id += 1;
        self.connections.insert(connection_id, false);
        self.connection_attributes
            .insert(connection_id, ConnectionAttributeStore::default());
        ResponseFactory::success(connection_id)
    }

    fn connect(
        &mut self,
        connection_id: u64,
        connection_string: &str,
        auth: Option<&AuthMaterial>,
    ) -> OperationResponse {
        if !self.connections.contains_key(&connection_id) {
            return ResponseFactory::failure("HY000", "unknown connection id");
        }
        if let Some(material) = auth {
            if let Err(message) = validate_material(material) {
                return ResponseFactory::failure("HY000", &message);
            }
            match material.kind.as_ref() {
                Some(
                    auth_material::Kind::Anonymous(_)
                    | auth_material::Kind::Basic(_)
                    | auth_material::Kind::Integrated(_),
                ) => {}
                _ => {
                    return ResponseFactory::failure(
                        "28000",
                        "the sample accepts only anonymous, Basic, or integrated authentication",
                    );
                }
            }
            if let Some(auth_material::Kind::Integrated(integrated)) = material.kind.as_ref() {
                // Recorded only: the CSV sample never prompts or runs SSPI.
                self.integrated_allow_ui
                    .insert(connection_id, integrated.allow_ui);
            }
            self.connections.insert(connection_id, true);
            return ResponseFactory::success(connection_id);
        }
        if connection_string.trim().is_empty() {
            return ResponseFactory::failure("08001", "the connection string is empty");
        }
        // Makes the failure path easy to exercise end to end.
        if connection_string.contains("FAIL") {
            return ResponseFactory::failure(
                "28000",
                "the CSV backend rejects connection strings containing FAIL",
            );
        }
        self.connections.insert(connection_id, true);
        ResponseFactory::success(connection_id)
    }

    fn disconnect(&mut self, connection_id: u64) -> OperationResponse {
        match self.connections.get_mut(&connection_id) {
            Some(connected) if *connected => {
                *connected = false;
                self.cursors
                    .retain(|(cursor_connection, _), _| *cursor_connection != connection_id);
                self.prepared
                    .retain(|(prepared_connection, _), _| *prepared_connection != connection_id);
                self.direct_executed
                    .retain(|(executed_connection, _), _| *executed_connection != connection_id);
                self.clear_batch_results_connection(connection_id);
                self.statement_attributes
                    .retain(|(attribute_connection, _), _| *attribute_connection != connection_id);
                self.clear_active_connection(connection_id);
                self.nocount.remove(&connection_id);
                self.tokens.remove(&connection_id);
                self.integrated_allow_ui.remove(&connection_id);
                ResponseFactory::success(connection_id)
            }
            _ => ResponseFactory::failure("08003", "connection not open"),
        }
    }

    fn free_connect(&mut self, connection_id: u64) -> OperationResponse {
        self.connections.remove(&connection_id);
        self.cursors
            .retain(|(cursor_connection, _), _| *cursor_connection != connection_id);
        self.prepared
            .retain(|(prepared_connection, _), _| *prepared_connection != connection_id);
        self.direct_executed
            .retain(|(executed_connection, _), _| *executed_connection != connection_id);
        self.clear_batch_results_connection(connection_id);
        self.statement_attributes
            .retain(|(attribute_connection, _), _| *attribute_connection != connection_id);
        self.connection_attributes.remove(&connection_id);
        self.clear_active_connection(connection_id);
        self.nocount.remove(&connection_id);
        self.tokens.remove(&connection_id);
        self.integrated_allow_ui.remove(&connection_id);
        ResponseFactory::success(connection_id)
    }

    fn refresh_auth(
        &mut self,
        connection_id: u64,
        auth: Option<&OAuth2Auth>,
    ) -> RefreshAuthResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::refresh_auth_failure("08003", "connection not open");
        }
        let Some(auth) = auth else {
            return ResponseFactory::refresh_auth_failure(
                "HY000",
                "refresh_auth carries no OAuth2 material",
            );
        };
        if let Err(message) = validate_refresh(auth) {
            return ResponseFactory::refresh_auth_failure("HY000", &message);
        }
        self.tokens.entry(connection_id).or_default().replace(auth);
        ResponseFactory::refresh_auth_success()
    }

    fn prepare(&mut self, connection_id: u64, statement_id: u64, query: &str) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        // A new statement operation replaces the statement's catalog cursor.
        self.cursors.remove(&(connection_id, statement_id));
        // A prepared batch reports the first statement's metadata; the
        // remaining statements run when SQLMoreResults advances.
        let statements = split_statements(query);
        let first = statements.first().copied().unwrap_or(query);
        let normalized = QueryNormalizer::normalize(first);
        let result = match QueryCatalog::lookup(&normalized) {
            Some(spec) if spec.kind != QueryKind::NonQuery && !spec.kind.is_searched_dml() => {
                Some(ResultProjection::result(&spec.schema))
            }
            // A non-query prepares without a result set, and unknown SQL also
            // succeeds with no metadata because validation is deferred to
            // execute.
            _ => None,
        };
        self.prepared
            .insert((connection_id, statement_id), query.to_owned());
        match result {
            Some(result) => ResponseFactory::success_with_result_only(connection_id, result),
            None => ResponseFactory::success(connection_id),
        }
    }

    fn describe_param(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        parameter_number: u32,
    ) -> DescribeParamResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::describe_param_failure("08003", "connection not open");
        }
        let Some(query) = self
            .prepared
            .get(&(connection_id, statement_id))
            .or_else(|| self.direct_executed.get(&(connection_id, statement_id)))
        else {
            return ResponseFactory::describe_param_failure("HY010", "statement is not prepared");
        };
        let markers = parameter_marker_count(query);
        if parameter_number == 0 || parameter_number as usize > markers {
            return ResponseFactory::describe_param_failure("07009", "invalid parameter number");
        }
        // The fixture database has no parameter metadata, so report the same
        // deterministic shape as the mock: VARCHAR(10 * n), nullable.
        ResponseFactory::describe_param_metadata(12, 10 * u64::from(parameter_number), 0, 1)
    }

    #[allow(clippy::too_many_arguments)]
    fn exec_direct_with(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        query: &str,
        parameters: &[Parameter],
        max_rows: u32,
        static_cursor: bool,
        row_limit: u64,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        let original_query = query;
        let query = match substitute_parameters(query, parameters) {
            Ok(query) => query,
            Err(error) => {
                // A failed substitution replaces the statement's prepared and
                // retained text, before any scan observes the cancel token.
                self.prepared.remove(&(connection_id, statement_id));
                self.direct_executed.remove(&(connection_id, statement_id));
                return ResponseFactory::failure(error.sql_state, &error.message);
            }
        };
        let statements = split_statements(&query);
        if statements.len() > 1 {
            let reply = self.execute_batch(connection_id, statement_id, &statements, max_rows);
            if reply.success {
                self.prepared.remove(&(connection_id, statement_id));
                self.direct_executed
                    .insert((connection_id, statement_id), original_query.to_owned());
            }
            return attach_output_parameters(reply, original_query, parameters);
        }
        let normalized = QueryNormalizer::normalize(&query);
        let Some(spec) = QueryCatalog::lookup(&normalized) else {
            // Unknown SQL still replaces the prepared and direct-execute state.
            self.prepared.remove(&(connection_id, statement_id));
            self.direct_executed.remove(&(connection_id, statement_id));
            self.batch_results.remove(&(connection_id, statement_id));
            return ResponseFactory::failure("HY000", "unknown query");
        };
        // A searched DML succeeds without a result set; its cursor is replaced
        // by no result, so it releases the connection's slot. NOCOUNT suppresses
        // the affected-row count.
        match spec.kind {
            QueryKind::AffectedRows(rows) => {
                self.batch_results.remove(&(connection_id, statement_id));
                self.prepared.remove(&(connection_id, statement_id));
                self.cursors.remove(&(connection_id, statement_id));
                self.deactivate(connection_id, statement_id);
                self.direct_executed
                    .insert((connection_id, statement_id), original_query.to_owned());
                return attach_output_parameters(
                    if self.nocount.contains(&connection_id) {
                        ResponseFactory::success_with_unavailable_affected_rows(connection_id)
                    } else {
                        ResponseFactory::success_with_affected_rows(connection_id, rows)
                    },
                    original_query,
                    parameters,
                );
            }
            QueryKind::NoRowsAffected => {
                self.batch_results.remove(&(connection_id, statement_id));
                self.prepared.remove(&(connection_id, statement_id));
                self.cursors.remove(&(connection_id, statement_id));
                self.deactivate(connection_id, statement_id);
                return ResponseFactory::no_data(connection_id);
            }
            _ => {}
        }
        // A non-query succeeds without a result set or page; its cursor is
        // replaced by no result, so it releases the connection's slot.
        if spec.kind == QueryKind::NonQuery {
            self.batch_results.remove(&(connection_id, statement_id));
            self.prepared.remove(&(connection_id, statement_id));
            self.cursors.remove(&(connection_id, statement_id));
            self.deactivate(connection_id, statement_id);
            if normalized == "set nocount on" {
                self.nocount.insert(connection_id);
            }
            self.direct_executed
                .insert((connection_id, statement_id), original_query.to_owned());
            return attach_output_parameters(
                ResponseFactory::success(connection_id),
                original_query,
                parameters,
            );
        }
        if self.is_busy(connection_id, statement_id) {
            return busy_failure();
        }
        // Scan and build the page before replacing any statement state, so a
        // cancel leaves the prior cursor and text untouched.
        let Some(selection) = self.evaluator.evaluate_checked(&spec, &self.cancel) else {
            return ResponseFactory::cancelled();
        };
        let mut cursor = RowCursor::new(selection.rows);
        if static_cursor {
            cursor.truncate(row_limit);
        }
        let total = cursor.row_count() as u64;
        let page = if static_cursor {
            cursor.try_take_static_page(max_rows, 0, total, &self.cancel)
        } else {
            cursor.try_take_page(max_rows, &self.cancel)
        };
        let Some(page) = page else {
            return ResponseFactory::cancelled();
        };
        self.batch_results.remove(&(connection_id, statement_id));
        self.prepared.remove(&(connection_id, statement_id));
        self.cursors.remove(&(connection_id, statement_id));
        self.activate(connection_id, statement_id);
        self.cursors.insert((connection_id, statement_id), cursor);
        self.direct_executed
            .insert((connection_id, statement_id), original_query.to_owned());
        attach_output_parameters(
            ResponseFactory::success_with_result(
                connection_id,
                ResultProjection::result(&selection.schema),
                ResultProjection::page(&page),
            ),
            original_query,
            parameters,
        )
    }

    fn execute_with(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        parameters: &[Parameter],
        max_rows: u32,
        static_cursor: bool,
        row_limit: u64,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        let Some(prepared_query) = self.prepared.get(&(connection_id, statement_id)).cloned()
        else {
            return ResponseFactory::failure("HY010", "statement is not prepared");
        };
        let query = match substitute_parameters(&prepared_query, parameters) {
            Ok(query) => query,
            Err(error) => return ResponseFactory::failure(error.sql_state, &error.message),
        };
        let statements = split_statements(&query);
        if statements.len() > 1 {
            return attach_output_parameters(
                self.execute_batch(connection_id, statement_id, &statements, max_rows),
                &prepared_query,
                parameters,
            );
        }
        // Executing the prepared statement replaces the statement's catalog
        // cursor, including when the statement is a non-query.
        let normalized = QueryNormalizer::normalize(&query);
        let Some(spec) = QueryCatalog::lookup(&normalized) else {
            self.batch_results.remove(&(connection_id, statement_id));
            self.cursors.remove(&(connection_id, statement_id));
            return ResponseFactory::failure("HY000", "unknown query");
        };
        // A searched DML reports its affected-row outcome and opens no cursor;
        // the prepared query is kept for a later re-execution.
        match spec.kind {
            QueryKind::AffectedRows(rows) => {
                self.batch_results.remove(&(connection_id, statement_id));
                self.cursors.remove(&(connection_id, statement_id));
                self.deactivate(connection_id, statement_id);
                return attach_output_parameters(
                    if self.nocount.contains(&connection_id) {
                        ResponseFactory::success_with_unavailable_affected_rows(connection_id)
                    } else {
                        ResponseFactory::success_with_affected_rows(connection_id, rows)
                    },
                    &prepared_query,
                    parameters,
                );
            }
            QueryKind::NoRowsAffected => {
                self.batch_results.remove(&(connection_id, statement_id));
                self.cursors.remove(&(connection_id, statement_id));
                self.deactivate(connection_id, statement_id);
                return ResponseFactory::no_data(connection_id);
            }
            _ => {}
        }
        // A non-query and an empty statement succeed without a result or page;
        // the prepared query is kept for a later re-execution.
        if matches!(spec.kind, QueryKind::NonQuery | QueryKind::Empty) {
            self.batch_results.remove(&(connection_id, statement_id));
            self.cursors.remove(&(connection_id, statement_id));
            self.deactivate(connection_id, statement_id);
            if normalized == "set nocount on" {
                self.nocount.insert(connection_id);
            }
            return attach_output_parameters(
                ResponseFactory::success(connection_id),
                &prepared_query,
                parameters,
            );
        }
        if self.is_busy(connection_id, statement_id) {
            return busy_failure();
        }
        // The prepared query is kept, so a closed cursor can execute it again.
        // Scan and build the page before replacing the cursor, so a cancel
        // leaves the prior cursor and prepared text untouched.
        let Some(selection) = self.evaluator.evaluate_checked(&spec, &self.cancel) else {
            return ResponseFactory::cancelled();
        };
        let mut cursor = RowCursor::new(selection.rows);
        if static_cursor {
            cursor.truncate(row_limit);
        }
        let total = cursor.row_count() as u64;
        let page = if static_cursor {
            cursor.try_take_static_page(max_rows, 0, total, &self.cancel)
        } else {
            cursor.try_take_page(max_rows, &self.cancel)
        };
        let Some(page) = page else {
            return ResponseFactory::cancelled();
        };
        self.batch_results.remove(&(connection_id, statement_id));
        self.cursors.remove(&(connection_id, statement_id));
        self.activate(connection_id, statement_id);
        self.cursors.insert((connection_id, statement_id), cursor);
        attach_output_parameters(
            ResponseFactory::success_with_result(
                connection_id,
                ResultProjection::result(&selection.schema),
                ResultProjection::page(&page),
            ),
            &prepared_query,
            parameters,
        )
    }

    fn more_results(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        let key = (connection_id, statement_id);
        let available = self
            .batch_results
            .get(&key)
            .is_some_and(|items| !items.is_empty());
        if !available {
            // No batch remains (a single-statement execute or an exhausted
            // batch). The statement releases the connection's slot.
            self.batch_results.remove(&key);
            self.cursors.remove(&key);
            self.deactivate(connection_id, statement_id);
            return ResponseFactory::no_data(connection_id);
        }
        let (item, exhausted) = {
            let items = self
                .batch_results
                .get(&key)
                .expect("the batch has a remaining item");
            let item = items
                .first()
                .cloned()
                .expect("the batch has a remaining item");
            (item, items.len() == 1)
        };
        let reply = match &item {
            BatchItem::Select(statement) => {
                let normalized = QueryNormalizer::normalize(statement);
                let Some(spec) = QueryCatalog::lookup(&normalized) else {
                    return ResponseFactory::failure("HY000", "unknown query");
                };
                // Build the next result before consuming the batch item, so a
                // cancel leaves the prior result and the batch untouched.
                let Some(selection) = self.evaluator.evaluate_checked(&spec, &self.cancel) else {
                    return ResponseFactory::cancelled();
                };
                let mut cursor = RowCursor::new(selection.rows);
                let Some(page) = cursor.try_take_page(max_rows, &self.cancel) else {
                    return ResponseFactory::cancelled();
                };
                // Advancing discards the current result set and its fetch state.
                self.batch_results
                    .get_mut(&key)
                    .expect("the batch has a remaining item")
                    .remove(0);
                self.cursors.remove(&key);
                self.cursors.insert(key, cursor);
                ResponseFactory::success_with_result(
                    connection_id,
                    ResultProjection::result(&selection.schema),
                    ResultProjection::page(&page),
                )
            }
            BatchItem::Count(rows) => {
                self.batch_results
                    .get_mut(&key)
                    .expect("the batch has a remaining item")
                    .remove(0);
                // Advancing discards the current result set and its fetch state.
                self.cursors.remove(&key);
                if self.nocount.contains(&connection_id) {
                    ResponseFactory::success_with_unavailable_affected_rows(connection_id)
                } else {
                    ResponseFactory::success_with_affected_rows(connection_id, *rows)
                }
            }
        };
        if exhausted {
            self.batch_results.remove(&key);
            self.deactivate(connection_id, statement_id);
        }
        reply
    }

    fn fetch_at(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        max_rows: u32,
        start_row: u64,
        bookmark: u64,
        bookmark_offset: i64,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        if bookmark != 0
            && self
                .cursors
                .get(&(connection_id, statement_id))
                .is_some_and(|cursor| bookmark > cursor.row_count() as u64)
        {
            return ResponseFactory::failure("HY111", "invalid bookmark value");
        }
        let cancel = &self.cancel;
        let page = self
            .cursors
            .get_mut(&(connection_id, statement_id))
            .map(|cursor| {
                let total = cursor.row_count() as u64;
                if bookmark != 0 {
                    let target = i64::try_from(bookmark)
                        .unwrap_or(i64::MAX)
                        .saturating_add(bookmark_offset);
                    if target < 1 {
                        return Some(DataPage {
                            first_row: 0,
                            row_count: total,
                            ..Default::default()
                        });
                    }
                    if target > total as i64 {
                        return Some(DataPage {
                            first_row: target as u64,
                            row_count: total,
                            ..Default::default()
                        });
                    }
                    cursor.try_take_static_page(max_rows, target as u64, total, cancel)
                } else if start_row > 0 {
                    cursor.try_take_static_page(max_rows, start_row, total, cancel)
                } else {
                    cursor.try_take_page(max_rows, cancel)
                }
            })
            .unwrap_or_else(|| Some(DataPage::default()));
        let Some(page) = page else {
            return ResponseFactory::cancelled();
        };
        ResponseFactory::success_with_page(connection_id, ResultProjection::page(&page))
    }

    fn set_pos(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        request: &SetPosRequest,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        let Some(cursor) = self.cursors.get_mut(&(connection_id, statement_id)) else {
            return ResponseFactory::failure("HY010", "statement has no cursor");
        };
        if request.row_number == 0 {
            return ResponseFactory::failure("HY109", "row number 0 is not a positioned row");
        }
        if cursor.row(request.row_number).is_none() {
            return ResponseFactory::failure("HY109", "row number is beyond the snapshot");
        }
        if cursor.is_deleted(request.row_number) {
            return ResponseFactory::failure("HY109", "the target row was deleted");
        }
        match SetPosOperation::try_from(request.operation) {
            Ok(SetPosOperation::Refresh) => {
                let Some(row) = cursor.row(request.row_number).cloned() else {
                    return ResponseFactory::failure("HY109", "row number is beyond the snapshot");
                };
                let page = DataPage {
                    rows: vec![row],
                    has_more: false,
                    first_row: request.row_number,
                    row_count: cursor.row_count() as u64,
                };
                ResponseFactory::success_with_page(connection_id, ResultProjection::page(&page))
            }
            Ok(SetPosOperation::Update) => {
                for value in &request.values {
                    let column = usize::try_from(value.column).unwrap_or(usize::MAX);
                    if column == 0 {
                        return ResponseFactory::failure("HY090", "invalid column number");
                    }
                    let cell = value
                        .value
                        .as_ref()
                        .map(ResultProjection::data_cell)
                        .unwrap_or(DataCell::Null);
                    if !cursor.set_cell(request.row_number, column - 1, cell) {
                        return ResponseFactory::failure("HY090", "invalid column number");
                    }
                }
                ResponseFactory::success(connection_id)
            }
            Ok(SetPosOperation::Delete) => {
                cursor.mark_deleted(request.row_number);
                ResponseFactory::success(connection_id)
            }
            Ok(SetPosOperation::Position) | Ok(SetPosOperation::Unspecified) | Err(_) => {
                ResponseFactory::failure("HY092", "invalid SQLSetPos operation")
            }
        }
    }

    fn get_tables(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &TableFilters,
        max_rows: u32,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        if self.is_busy(connection_id, statement_id) {
            return busy_failure();
        }
        let (schema, rows) = TableCatalog::select(filters);
        let mut cursor = RowCursor::new(rows);
        let Some(page) = cursor.try_take_catalog_page(max_rows, &self.cancel) else {
            return ResponseFactory::cancelled();
        };
        self.activate(connection_id, statement_id);
        // A catalog call replaces the statement's query state.
        self.prepared.remove(&(connection_id, statement_id));
        self.cursors.insert((connection_id, statement_id), cursor);
        ResponseFactory::success_with_result(
            connection_id,
            ResultProjection::result(&schema),
            ResultProjection::page(&page),
        )
    }

    fn get_columns(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &ColumnFilters,
        max_rows: u32,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        if self.is_busy(connection_id, statement_id) {
            return busy_failure();
        }
        let (schema, rows) = ColumnCatalog::select(filters);
        let mut cursor = RowCursor::new(rows);
        let Some(page) = cursor.try_take_catalog_page(max_rows, &self.cancel) else {
            return ResponseFactory::cancelled();
        };
        self.activate(connection_id, statement_id);
        // A catalog call replaces the statement's query state.
        self.prepared.remove(&(connection_id, statement_id));
        self.cursors.insert((connection_id, statement_id), cursor);
        ResponseFactory::success_with_result(
            connection_id,
            ResultProjection::result(&schema),
            ResultProjection::page(&page),
        )
    }

    fn get_primary_keys(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &PrimaryKeyFilters,
        max_rows: u32,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        if self.is_busy(connection_id, statement_id) {
            return busy_failure();
        }
        let (schema, rows) = PrimaryKeyCatalog::select(filters);
        let mut cursor = RowCursor::new(rows);
        let Some(page) = cursor.try_take_catalog_page(max_rows, &self.cancel) else {
            return ResponseFactory::cancelled();
        };
        self.activate(connection_id, statement_id);
        // A catalog call replaces the statement's query state.
        self.prepared.remove(&(connection_id, statement_id));
        self.cursors.insert((connection_id, statement_id), cursor);
        ResponseFactory::success_with_result(
            connection_id,
            ResultProjection::result(&schema),
            ResultProjection::page(&page),
        )
    }

    fn get_special_columns(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &SpecialColumnFilters,
        max_rows: u32,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        if self.is_busy(connection_id, statement_id) {
            return busy_failure();
        }
        let (schema, rows) = SpecialColumnsCatalog::select(filters);
        let mut cursor = RowCursor::new(rows);
        let Some(page) = cursor.try_take_catalog_page(max_rows, &self.cancel) else {
            return ResponseFactory::cancelled();
        };
        self.activate(connection_id, statement_id);
        // A catalog call replaces the statement's query state.
        self.prepared.remove(&(connection_id, statement_id));
        self.cursors.insert((connection_id, statement_id), cursor);
        ResponseFactory::success_with_result(
            connection_id,
            ResultProjection::result(&schema),
            ResultProjection::page(&page),
        )
    }

    fn get_statistics(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &StatisticsFilters,
        max_rows: u32,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        if self.is_busy(connection_id, statement_id) {
            return busy_failure();
        }
        let (schema, rows) = StatisticsCatalog::select(filters);
        let mut cursor = RowCursor::new(rows);
        let Some(page) = cursor.try_take_catalog_page(max_rows, &self.cancel) else {
            return ResponseFactory::cancelled();
        };
        self.activate(connection_id, statement_id);
        // A catalog call replaces the statement's query state.
        self.prepared.remove(&(connection_id, statement_id));
        self.cursors.insert((connection_id, statement_id), cursor);
        ResponseFactory::success_with_result(
            connection_id,
            ResultProjection::result(&schema),
            ResultProjection::page(&page),
        )
    }

    fn get_procedures(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &ProceduresFilters,
        max_rows: u32,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        if self.is_busy(connection_id, statement_id) {
            return busy_failure();
        }
        let (schema, rows) = ProceduresCatalog::select(filters);
        let mut cursor = RowCursor::new(rows);
        let Some(page) = cursor.try_take_catalog_page(max_rows, &self.cancel) else {
            return ResponseFactory::cancelled();
        };
        self.activate(connection_id, statement_id);
        // A catalog call replaces the statement's query state.
        self.prepared.remove(&(connection_id, statement_id));
        self.cursors.insert((connection_id, statement_id), cursor);
        ResponseFactory::success_with_result(
            connection_id,
            ResultProjection::result(&schema),
            ResultProjection::page(&page),
        )
    }

    fn get_procedure_columns(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &ProcedureColumnFilters,
        max_rows: u32,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        if self.is_busy(connection_id, statement_id) {
            return busy_failure();
        }
        let (schema, rows) = ProcedureColumnsCatalog::select(filters);
        let mut cursor = RowCursor::new(rows);
        let Some(page) = cursor.try_take_catalog_page(max_rows, &self.cancel) else {
            return ResponseFactory::cancelled();
        };
        self.activate(connection_id, statement_id);
        // A catalog call replaces the statement's query state.
        self.prepared.remove(&(connection_id, statement_id));
        self.cursors.insert((connection_id, statement_id), cursor);
        ResponseFactory::success_with_result(
            connection_id,
            ResultProjection::result(&schema),
            ResultProjection::page(&page),
        )
    }

    fn get_table_privileges(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &TablePrivilegeFilters,
        max_rows: u32,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        if self.is_busy(connection_id, statement_id) {
            return busy_failure();
        }
        let (schema, rows) = TablePrivilegesCatalog::select(filters);
        let mut cursor = RowCursor::new(rows);
        let Some(page) = cursor.try_take_catalog_page(max_rows, &self.cancel) else {
            return ResponseFactory::cancelled();
        };
        self.activate(connection_id, statement_id);
        // A catalog call replaces the statement's query state.
        self.prepared.remove(&(connection_id, statement_id));
        self.cursors.insert((connection_id, statement_id), cursor);
        ResponseFactory::success_with_result(
            connection_id,
            ResultProjection::result(&schema),
            ResultProjection::page(&page),
        )
    }

    fn get_column_privileges(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &ColumnPrivilegeFilters,
        max_rows: u32,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        if self.is_busy(connection_id, statement_id) {
            return busy_failure();
        }
        let (schema, rows) = ColumnPrivilegesCatalog::select(filters);
        let mut cursor = RowCursor::new(rows);
        let Some(page) = cursor.try_take_catalog_page(max_rows, &self.cancel) else {
            return ResponseFactory::cancelled();
        };
        self.activate(connection_id, statement_id);
        // A catalog call replaces the statement's query state.
        self.prepared.remove(&(connection_id, statement_id));
        self.cursors.insert((connection_id, statement_id), cursor);
        ResponseFactory::success_with_result(
            connection_id,
            ResultProjection::result(&schema),
            ResultProjection::page(&page),
        )
    }

    fn get_foreign_keys(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        filters: &ForeignKeyFilters,
        max_rows: u32,
    ) -> OperationResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        if self.is_busy(connection_id, statement_id) {
            return busy_failure();
        }
        let (schema, rows) = ForeignKeyCatalog::select(filters);
        let mut cursor = RowCursor::new(rows);
        let Some(page) = cursor.try_take_catalog_page(max_rows, &self.cancel) else {
            return ResponseFactory::cancelled();
        };
        self.activate(connection_id, statement_id);
        // A catalog call replaces the statement's query state.
        self.prepared.remove(&(connection_id, statement_id));
        self.cursors.insert((connection_id, statement_id), cursor);
        ResponseFactory::success_with_result(
            connection_id,
            ResultProjection::result(&schema),
            ResultProjection::page(&page),
        )
    }

    fn free_cursor(&mut self, connection_id: u64, statement_id: u64) -> OperationResponse {
        // A cursor close discards the cursor and pending results but keeps the
        // prepared text, retained direct-execute text, and attributes.
        self.cursors.remove(&(connection_id, statement_id));
        self.clear_batch_results(connection_id, statement_id);
        self.deactivate(connection_id, statement_id);
        ResponseFactory::success(connection_id)
    }

    fn free_stmt(&mut self, connection_id: u64, statement_id: u64) -> OperationResponse {
        self.cursors.remove(&(connection_id, statement_id));
        self.clear_batch_results(connection_id, statement_id);
        self.prepared.remove(&(connection_id, statement_id));
        self.direct_executed.remove(&(connection_id, statement_id));
        self.statement_attributes
            .remove(&(connection_id, statement_id));
        self.deactivate(connection_id, statement_id);
        ResponseFactory::success(connection_id)
    }

    fn set_attribute(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        attribute: i32,
        value: Option<set_attribute_request::Value>,
    ) -> AttributeResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::attribute_failure("08003", "connection not open");
        }
        let value = match value {
            Some(set_attribute_request::Value::Integer(value)) => value,
            _ => return ResponseFactory::attribute_failure("HY024", "invalid attribute value"),
        };
        let store = self
            .statement_attributes
            .entry((connection_id, statement_id))
            .or_default();
        set_attribute_policy(store, attribute, value)
    }

    fn get_attribute(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        attribute: i32,
    ) -> AttributeResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::attribute_failure("08003", "connection not open");
        }
        let store = self
            .statement_attributes
            .get(&(connection_id, statement_id));
        let empty = HashMap::new();
        get_attribute_policy(store.unwrap_or(&empty), attribute)
    }

    fn set_connection_attribute(
        &mut self,
        connection_id: u64,
        attribute: i32,
        value: Option<set_attribute_request::Value>,
    ) -> AttributeResponse {
        let Some(store) = self.connection_attributes.get_mut(&connection_id) else {
            return ResponseFactory::attribute_failure("HY000", "unknown connection id");
        };
        let value = value.unwrap_or(set_attribute_request::Value::Null(true));
        set_connection_attribute_policy(store, attribute, value)
    }

    fn get_connection_attribute(
        &mut self,
        connection_id: u64,
        attribute: i32,
    ) -> AttributeResponse {
        let Some(store) = self.connection_attributes.get(&connection_id) else {
            return ResponseFactory::attribute_failure("HY000", "unknown connection id");
        };
        get_connection_attribute_policy(store, attribute)
    }

    fn get_info(&mut self, connection_id: u64, info_type: u32) -> GetInfoResponse {
        if self.connections.get(&connection_id) != Some(&true) {
            return ResponseFactory::info_failure("08003", "connection not open");
        }
        match info_type {
            17 => ResponseFactory::info_text("flex-odbc CSV sample"),
            18 => ResponseFactory::info_text("0.1.0"),
            _ => ResponseFactory::info_failure("HYC00", "unsupported information type"),
        }
    }
}

/// Apply the forwarded set policy to one stored statement attribute.
fn set_attribute_policy(
    store: &mut HashMap<i32, u64>,
    attribute: i32,
    value: u64,
) -> AttributeResponse {
    match attribute {
        SQL_ATTR_NOSCAN => match value {
            SQL_NOSCAN_OFF | SQL_NOSCAN_ON => {
                store.insert(attribute, value);
                ResponseFactory::attribute_success(None)
            }
            _ => ResponseFactory::attribute_failure("HY024", "invalid SQL_ATTR_NOSCAN value"),
        },
        SQL_ATTR_USE_BOOKMARKS => match value {
            SQL_UB_OFF => {
                store.insert(attribute, value);
                ResponseFactory::attribute_success(None)
            }
            SQL_UB_ON | SQL_UB_VARIABLE => {
                ResponseFactory::attribute_failure("HYC00", "bookmarks are not implemented")
            }
            _ => {
                ResponseFactory::attribute_failure("HY024", "invalid SQL_ATTR_USE_BOOKMARKS value")
            }
        },
        SQL_ATTR_ASYNC_ENABLE => match value {
            SQL_ASYNC_ENABLE_OFF => {
                store.insert(attribute, value);
                ResponseFactory::attribute_success(None)
            }
            SQL_ASYNC_ENABLE_ON => ResponseFactory::attribute_failure(
                "HYC00",
                "asynchronous execution is not implemented",
            ),
            _ => ResponseFactory::attribute_failure("HY024", "invalid SQL_ATTR_ASYNC_ENABLE value"),
        },
        SQL_ATTR_KEYSET_SIZE => {
            let signed = value as i64;
            if signed < 0 {
                ResponseFactory::attribute_failure(
                    "HY024",
                    "SQL_ATTR_KEYSET_SIZE must not be negative",
                )
            } else {
                store.insert(attribute, 0);
                if signed == 0 {
                    ResponseFactory::attribute_success(None)
                } else {
                    ResponseFactory::attribute_warning(0)
                }
            }
        }
        SQL_ATTR_ENABLE_AUTO_IPD => match value {
            0 => {
                store.insert(attribute, value);
                ResponseFactory::attribute_success(None)
            }
            1 => ResponseFactory::attribute_failure(
                "HYC00",
                "automatic IPD population is not implemented",
            ),
            _ => ResponseFactory::attribute_failure(
                "HY024",
                "invalid SQL_ATTR_ENABLE_AUTO_IPD value",
            ),
        },
        SQL_ATTR_METADATA_ID => {
            ResponseFactory::attribute_failure("HYC00", "metadata identifiers are not implemented")
        }
        SQL_ATTR_MAX_LENGTH => {
            ResponseFactory::attribute_failure("HYC00", "SQL_ATTR_MAX_LENGTH is not implemented")
        }
        SQL_ATTR_SIMULATE_CURSOR => {
            ResponseFactory::attribute_failure("HYC00", "cursor simulation is not implemented")
        }
        SQL_ATTR_FETCH_BOOKMARK_PTR
        | SQL_ATTR_PARAM_BIND_OFFSET_PTR
        | SQL_ATTR_PARAM_BIND_TYPE
        | SQL_ATTR_PARAM_OPERATION_PTR
        | SQL_ATTR_PARAM_STATUS_PTR
        | SQL_ATTR_PARAMS_PROCESSED_PTR
        | SQL_ATTR_PARAMSET_SIZE
        | SQL_ATTR_ROW_OPERATION_PTR => ResponseFactory::attribute_failure(
            "HYC00",
            "parameter arrays and bookmark pointers are not implemented",
        ),
        _ => ResponseFactory::attribute_failure("HY092", "invalid attribute/option identifier"),
    }
}

/// Apply the forwarded get policy to one stored statement attribute.
fn get_attribute_policy(store: &HashMap<i32, u64>, attribute: i32) -> AttributeResponse {
    match attribute {
        SQL_ATTR_NOSCAN => ResponseFactory::attribute_success(Some(
            store.get(&attribute).copied().unwrap_or(SQL_NOSCAN_OFF),
        )),
        SQL_ATTR_USE_BOOKMARKS => ResponseFactory::attribute_success(Some(SQL_UB_OFF)),
        SQL_ATTR_ASYNC_ENABLE => ResponseFactory::attribute_success(Some(SQL_ASYNC_ENABLE_OFF)),
        SQL_ATTR_KEYSET_SIZE | SQL_ATTR_ENABLE_AUTO_IPD => {
            ResponseFactory::attribute_success(Some(0))
        }
        SQL_ATTR_METADATA_ID => {
            ResponseFactory::attribute_failure("HYC00", "metadata identifiers are not implemented")
        }
        SQL_ATTR_MAX_LENGTH => {
            ResponseFactory::attribute_failure("HYC00", "SQL_ATTR_MAX_LENGTH is not implemented")
        }
        SQL_ATTR_SIMULATE_CURSOR => {
            ResponseFactory::attribute_failure("HYC00", "cursor simulation is not implemented")
        }
        SQL_ATTR_FETCH_BOOKMARK_PTR
        | SQL_ATTR_PARAM_BIND_OFFSET_PTR
        | SQL_ATTR_PARAM_BIND_TYPE
        | SQL_ATTR_PARAM_OPERATION_PTR
        | SQL_ATTR_PARAM_STATUS_PTR
        | SQL_ATTR_PARAMS_PROCESSED_PTR
        | SQL_ATTR_PARAMSET_SIZE
        | SQL_ATTR_ROW_OPERATION_PTR => ResponseFactory::attribute_failure(
            "HYC00",
            "parameter arrays and bookmark pointers are not implemented",
        ),
        _ => ResponseFactory::attribute_failure("HY092", "invalid attribute/option identifier"),
    }
}

/// Apply the forwarded set policy to one stored connection attribute.
fn set_connection_attribute_policy(
    store: &mut ConnectionAttributeStore,
    attribute: i32,
    value: set_attribute_request::Value,
) -> AttributeResponse {
    if attribute == SQL_ATTR_CURRENT_CATALOG {
        return match value {
            set_attribute_request::Value::Text(text) => {
                store.catalog = Some(text);
                ResponseFactory::attribute_success(None)
            }
            set_attribute_request::Value::Null(_) => {
                ResponseFactory::attribute_failure("HY009", "Invalid use of null pointer")
            }
            set_attribute_request::Value::Integer(_) => {
                ResponseFactory::attribute_failure("HY024", "invalid attribute value")
            }
        };
    }
    let integer = match value {
        set_attribute_request::Value::Integer(value) => value,
        _ => return ResponseFactory::attribute_failure("HY024", "invalid attribute value"),
    };
    let signed = integer as i64;
    match attribute {
        SQL_ATTR_ACCESS_MODE => match integer {
            SQL_MODE_READ_WRITE | SQL_MODE_READ_ONLY => {
                store.integers.insert(attribute, integer);
                ResponseFactory::attribute_success(None)
            }
            _ => ResponseFactory::attribute_failure("HY024", "invalid SQL_ATTR_ACCESS_MODE value"),
        },
        SQL_ATTR_AUTOCOMMIT => match integer {
            SQL_AUTOCOMMIT_ON => {
                store.integers.insert(attribute, integer);
                ResponseFactory::attribute_success(None)
            }
            SQL_AUTOCOMMIT_OFF => ResponseFactory::attribute_failure(
                "HYC00",
                "transaction support is not implemented",
            ),
            _ => ResponseFactory::attribute_failure("HY024", "invalid SQL_ATTR_AUTOCOMMIT value"),
        },
        SQL_ATTR_LOGIN_TIMEOUT | SQL_ATTR_CONNECTION_TIMEOUT | SQL_ATTR_PACKET_SIZE => {
            if signed < 0 {
                ResponseFactory::attribute_failure("HY024", "the attribute must not be negative")
            } else {
                store.integers.insert(attribute, integer);
                ResponseFactory::attribute_success(None)
            }
        }
        SQL_ATTR_QUIET_MODE => {
            store.integers.insert(attribute, integer);
            ResponseFactory::attribute_success(None)
        }
        SQL_ATTR_TXN_ISOLATION => match integer {
            SQL_TXN_READ_COMMITTED => {
                store.integers.insert(attribute, integer);
                ResponseFactory::attribute_success(None)
            }
            SQL_TXN_READ_UNCOMMITTED | SQL_TXN_REPEATABLE_READ | SQL_TXN_SERIALIZABLE => {
                ResponseFactory::attribute_failure(
                    "HYC00",
                    "transaction isolation levels are not implemented",
                )
            }
            _ => {
                ResponseFactory::attribute_failure("HY024", "invalid SQL_ATTR_TXN_ISOLATION value")
            }
        },
        SQL_ATTR_ASYNC_ENABLE => match integer {
            SQL_ASYNC_ENABLE_OFF => {
                store.integers.insert(attribute, integer);
                ResponseFactory::attribute_success(None)
            }
            SQL_ASYNC_ENABLE_ON => ResponseFactory::attribute_failure(
                "HYC00",
                "asynchronous execution is not implemented",
            ),
            _ => ResponseFactory::attribute_failure("HY024", "invalid SQL_ATTR_ASYNC_ENABLE value"),
        },
        SQL_ATTR_DISCONNECT_BEHAVIOR => match integer {
            SQL_DRIVER_NOPROMPT => {
                store.integers.insert(attribute, integer);
                ResponseFactory::attribute_success(None)
            }
            SQL_DRIVER_COMPLETE | SQL_DRIVER_PROMPT | SQL_DRIVER_COMPLETE_REQUIRED => {
                ResponseFactory::attribute_failure(
                    "HYC00",
                    "disconnect prompting is not implemented",
                )
            }
            _ => ResponseFactory::attribute_failure(
                "HY024",
                "invalid SQL_ATTR_DISCONNECT_BEHAVIOR value",
            ),
        },
        SQL_ATTR_AUTO_IPD => ResponseFactory::attribute_failure(
            "HY092",
            "invalid attribute/option identifier: the attribute is read-only",
        ),
        SQL_ATTR_METADATA_ID => {
            ResponseFactory::attribute_failure("HYC00", "metadata identifiers are not implemented")
        }
        SQL_ATTR_TRACE
        | SQL_ATTR_TRACEFILE
        | SQL_ATTR_TRANSLATE_LIB
        | SQL_ATTR_TRANSLATE_OPTION
        | SQL_ATTR_ODBC_CURSORS
        | SQL_ATTR_ENLIST_IN_DTC
        | SQL_ATTR_ENLIST_IN_XA => ResponseFactory::attribute_failure(
            "HYC00",
            "this attribute is managed by the Driver Manager or the environment",
        ),
        _ => ResponseFactory::attribute_failure("HY092", "invalid attribute/option identifier"),
    }
}

/// Apply the forwarded get policy to one stored connection attribute.
fn get_connection_attribute_policy(
    store: &ConnectionAttributeStore,
    attribute: i32,
) -> AttributeResponse {
    let integer = |value: u64| ResponseFactory::attribute_success(Some(value));
    match attribute {
        SQL_ATTR_ACCESS_MODE => integer(
            store
                .integers
                .get(&attribute)
                .copied()
                .unwrap_or(SQL_MODE_READ_WRITE),
        ),
        SQL_ATTR_LOGIN_TIMEOUT
        | SQL_ATTR_CONNECTION_TIMEOUT
        | SQL_ATTR_PACKET_SIZE
        | SQL_ATTR_QUIET_MODE => integer(store.integers.get(&attribute).copied().unwrap_or(0)),
        SQL_ATTR_CURRENT_CATALOG => match &store.catalog {
            Some(text) => ResponseFactory::attribute_text_success(text.clone()),
            None => ResponseFactory::attribute_no_data(),
        },
        SQL_ATTR_AUTOCOMMIT => integer(SQL_AUTOCOMMIT_ON),
        SQL_ATTR_TXN_ISOLATION => integer(SQL_TXN_READ_COMMITTED),
        SQL_ATTR_ASYNC_ENABLE => integer(SQL_ASYNC_ENABLE_OFF),
        SQL_ATTR_DISCONNECT_BEHAVIOR => integer(SQL_DRIVER_NOPROMPT),
        SQL_ATTR_AUTO_IPD => integer(0),
        SQL_ATTR_METADATA_ID => {
            ResponseFactory::attribute_failure("HYC00", "metadata identifiers are not implemented")
        }
        SQL_ATTR_TRACE
        | SQL_ATTR_TRACEFILE
        | SQL_ATTR_TRANSLATE_LIB
        | SQL_ATTR_TRANSLATE_OPTION
        | SQL_ATTR_ODBC_CURSORS
        | SQL_ATTR_ENLIST_IN_DTC
        | SQL_ATTR_ENLIST_IN_XA => ResponseFactory::attribute_failure(
            "HYC00",
            "this attribute is managed by the Driver Manager or the environment",
        ),
        _ => ResponseFactory::attribute_failure("HY092", "invalid attribute/option identifier"),
    }
}

/// Count `?` parameter markers with the same literal/comment scan the
/// substitution uses ([`crate::model::marker_positions`]).
fn parameter_marker_count(query: &str) -> usize {
    crate::model::marker_positions(query).len()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use flex_odbc_proto::{
        Cell, DecimalValue, OAuth2Auth, OperationResponse, OperationStatus, Parameter,
        SetPosOperation, SetPosRequest, SetPosValue, Value, get_info_response, value,
    };

    use super::{
        Backend, ColumnFilters, ColumnPrivilegeFilters, CsvBackend, ForeignKeyFilters,
        PrimaryKeyFilters, ProcedureColumnFilters, ProceduresFilters, SQL_ATTR_ODBC_VERSION,
        SpecialColumnFilters, StatisticsFilters, TableFilters, TablePrivilegeFilters,
    };
    use crate::model::{CancelCheck, CancelFlag, Customer, Decimal, SampleData, Timestamp};
    use crate::test_support::{backend, connected};

    fn drain_columns(
        mut page: flex_odbc_proto::Page,
        backend: &mut impl Backend,
        connection_id: u64,
        statement_id: u64,
    ) -> Vec<flex_odbc_proto::Row> {
        let mut rows = page.rows;
        while page.has_more {
            page = backend
                .fetch(connection_id, statement_id, 0)
                .page
                .expect("page");
            rows.extend(page.rows);
        }
        rows
    }

    fn kind(cell: &Cell) -> value::Kind {
        cell.value
            .as_ref()
            .expect("a non-NULL cell has a value")
            .kind
            .clone()
            .expect("a value has a kind")
    }

    fn integer_parameter(integer: i64) -> Parameter {
        Parameter {
            number: 1,
            sql_type: 4,
            value: Some(Cell {
                null: false,
                value: Some(Value {
                    kind: Some(value::Kind::Integer(integer)),
                }),
            }),
            input_output_type: 0,
        }
    }

    #[test]
    fn static_execute_retains_a_bounded_snapshot_and_pages_by_start_row() {
        let (mut backend, id) = connected();
        let response = backend.exec_direct_with(
            id,
            1,
            "select customer_id from customers order by customer_id",
            &[],
            0,
            true,
            3,
        );
        assert!(response.success, "static execute: {}", response.sql_state);
        let page = response.page.expect("page");
        assert_eq!(page.rows.len(), 2);
        assert_eq!(page.first_row, 1);
        assert_eq!(page.row_count, 3);
        assert!(page.has_more);

        let page = backend.fetch_at(id, 1, 0, 3, 0, 0).page.expect("page");
        assert_eq!(page.rows.len(), 1);
        assert_eq!(page.first_row, 3);
        assert_eq!(page.row_count, 3);
        assert!(!page.has_more);

        // A request past the end echoes the requested start.
        let page = backend.fetch_at(id, 1, 0, 4, 0, 0).page.expect("page");
        assert!(page.rows.is_empty());
        assert_eq!(page.first_row, 4);
        assert_eq!(page.row_count, 3);
    }

    #[test]
    fn set_pos_updates_and_refreshes_the_static_snapshot() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .exec_direct_with(
                    id,
                    1,
                    "select customer_id from customers order by customer_id",
                    &[],
                    0,
                    true,
                    0,
                )
                .success
        );

        let update = SetPosRequest {
            connection_id: id,
            statement_id: 1,
            row_number: 1,
            operation: SetPosOperation::Update as i32,
            lock_type: 0,
            values: vec![SetPosValue {
                column: 1,
                value: Some(Cell {
                    null: false,
                    value: Some(Value {
                        kind: Some(value::Kind::Integer(42)),
                    }),
                }),
            }],
        };
        assert!(backend.set_pos(id, 1, &update).success);

        let refresh = SetPosRequest {
            connection_id: id,
            statement_id: 1,
            row_number: 1,
            operation: SetPosOperation::Refresh as i32,
            lock_type: 0,
            values: Vec::new(),
        };
        let reply = backend.set_pos(id, 1, &refresh);
        assert!(reply.success, "refresh: {}", reply.sql_state);
        let page = reply.page.expect("page");
        assert_eq!(page.rows.len(), 1);
        assert_eq!(kind(&page.rows[0].cells[0]), value::Kind::Integer(42));
    }

    #[test]
    fn static_pages_carry_bookmarks_and_fetch_by_bookmark() {
        let (mut backend, id) = connected();
        let response = backend.exec_direct_with(
            id,
            1,
            "select customer_id from customers order by customer_id",
            &[],
            2,
            true,
            0,
        );
        assert!(response.success, "static execute: {}", response.sql_state);
        let page = response.page.expect("page");
        assert_eq!(page.first_row, 1);
        assert_eq!(page.rows[0].bookmark, 1);
        assert_eq!(page.rows[1].bookmark, 2);

        // A bookmark fetch resolves the named row plus its offset.
        let page = backend.fetch_at(id, 1, 2, 0, 2, 0).page.expect("page");
        assert_eq!(page.first_row, 2);
        assert_eq!(page.rows[0].bookmark, 2);
        let page = backend.fetch_at(id, 1, 2, 0, 1, 1).page.expect("page");
        assert_eq!(page.first_row, 2);
        assert_eq!(page.rows[0].bookmark, 2);

        // A bookmark past the snapshot is the reference's invalid bookmark.
        let response = backend.fetch_at(id, 1, 2, 0, 99, 0);
        assert!(!response.success);
        assert_eq!(response.sql_state, "HY111");
    }

    #[test]
    fn catalog_pages_report_the_snapshot_and_slice_by_start_row() {
        let (mut backend, id) = connected();
        let response = backend.get_tables(id, 1, &TableFilters::default(), 1);
        let first = response.page.expect("page");
        assert_eq!(first.rows.len(), 1);
        assert_eq!(first.first_row, 1);
        assert_eq!(first.row_count, 2);
        assert!(first.has_more);

        let second = backend.fetch_at(id, 1, 1, 2, 0, 0).page.expect("page");
        assert_eq!(second.rows.len(), 1);
        assert_eq!(second.first_row, 2);
        assert_eq!(second.row_count, 2);
        assert!(!second.has_more);
    }

    #[test]
    fn exec_direct_substitutes_bound_parameters() {
        let (mut backend, id) = connected();
        let response = backend.exec_direct(
            id,
            1,
            "select name from customers where customer_id = ?",
            &[integer_parameter(2)],
            0,
        );
        assert!(response.success, "execute: {}", response.sql_state);
        let page = response.page.expect("page");
        assert_eq!(page.rows.len(), 1);
        assert_eq!(
            kind(&page.rows[0].cells[0]),
            value::Kind::Text("Bob".to_owned())
        );
    }

    #[test]
    fn execute_substitutes_the_current_parameter_values() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .prepare(id, 1, "select name from customers where customer_id = ?")
                .success
        );

        let first = backend.execute(id, 1, &[integer_parameter(1)], 0);
        assert!(first.success, "execute 1: {}", first.sql_state);
        assert_eq!(
            kind(&first.page.expect("page").rows[0].cells[0]),
            value::Kind::Text("Alice".to_owned())
        );

        // The prepared text keeps its marker; the next execute substitutes the
        // values the application binds now.
        let second = backend.execute(id, 1, &[integer_parameter(2)], 0);
        assert!(second.success, "execute 2: {}", second.sql_state);
        assert_eq!(
            kind(&second.page.expect("page").rows[0].cells[0]),
            value::Kind::Text("Bob".to_owned())
        );
    }

    fn output_parameter(number: u32, sql_type: i32) -> Parameter {
        Parameter {
            number,
            sql_type,
            value: None,
            input_output_type: 4,
        }
    }

    #[test]
    fn exec_direct_attaches_deterministic_output_parameters() {
        let (mut backend, id) = connected();
        // An input/output integer both selects the row and returns output 41.
        let input_output = Parameter {
            number: 1,
            sql_type: 4,
            value: Some(Cell {
                null: false,
                value: Some(Value {
                    kind: Some(value::Kind::Integer(1)),
                }),
            }),
            input_output_type: 2,
        };
        let response = backend.exec_direct(
            id,
            1,
            "select name from customers where customer_id = ?",
            &[input_output],
            0,
        );
        assert!(response.success, "execute: {}", response.sql_state);
        assert_eq!(
            kind(&response.page.expect("page").rows[0].cells[0]),
            value::Kind::Text("Alice".to_owned())
        );
        let outputs = response.output_parameters;
        assert_eq!(outputs.len(), 1);
        assert_eq!(outputs[0].number, 1);
        assert_eq!(
            kind(outputs[0].value.as_ref().expect("value")),
            value::Kind::Integer(41)
        );

        // An input-only binding supplies a value and returns nothing.
        let response = backend.exec_direct(
            id,
            1,
            "select name from customers where customer_id = ?",
            &[integer_parameter(2)],
            0,
        );
        assert!(response.output_parameters.is_empty());
    }

    #[test]
    fn output_only_bindings_are_not_substituted_and_output_null_is_a_null_cell() {
        let (mut backend, id) = connected();
        // The prepared text carries the OUTPUT_NULL token; an output-only
        // binding takes no part in marker substitution.
        assert!(
            backend
                .prepare(id, 1, "select name from customers where customer_id = 1")
                .success
        );
        let response = backend.execute(id, 1, &[output_parameter(1, 12)], 0);
        assert!(response.success, "execute: {}", response.sql_state);
        let outputs = response.output_parameters;
        assert_eq!(outputs.len(), 1);
        assert_eq!(
            kind(outputs[0].value.as_ref().expect("value")),
            value::Kind::Text("output-1".to_owned())
        );

        assert!(
            backend
                .prepare(
                    id,
                    1,
                    "select name from customers where customer_id = 1 -- OUTPUT_NULL"
                )
                .success
        );
        let response = backend.execute(id, 1, &[output_parameter(1, 12)], 0);
        assert!(response.success, "execute: {}", response.sql_state);
        let outputs = response.output_parameters;
        assert_eq!(outputs.len(), 1);
        assert!(outputs[0].value.as_ref().expect("value").null);
    }

    #[test]
    fn a_failed_execute_attaches_no_output_parameters() {
        let (mut backend, id) = connected();
        let response = backend.exec_direct(id, 1, "not modeled", &[output_parameter(1, 12)], 0);
        assert!(!response.success);
        assert!(response.output_parameters.is_empty());
    }

    #[test]
    fn a_marker_count_mismatch_is_07002() {
        let (mut backend, id) = connected();
        let response = backend.exec_direct(
            id,
            1,
            "select name from customers where customer_id = ? and customer_id = ?",
            &[integer_parameter(1)],
            0,
        );
        assert_eq!(response.sql_state, "07002");
    }

    #[test]
    fn allocates_connects_and_disconnects() {
        let (mut backend, id) = connected();
        assert!(backend.disconnect(id).success);
        assert_eq!(backend.disconnect(id).sql_state, "08003");
        assert!(backend.free_connect(id).success);
    }

    #[test]
    fn rejects_empty_and_failing_connection_strings() {
        let mut backend = backend();
        let id = backend.alloc_connect().connection_id;
        assert_eq!(backend.connect(id, "  ", None).sql_state, "08001");
        assert_eq!(backend.connect(id, "DSN=FAIL", None).sql_state, "28000");
    }

    #[test]
    fn rejects_unknown_connections() {
        let mut backend = backend();
        assert_eq!(backend.connect(99, "DSN=mock", None).sql_state, "HY000");
        assert_eq!(backend.disconnect(99).sql_state, "08003");
    }

    #[test]
    fn validates_environment_attributes() {
        let mut backend = backend();
        assert!(backend.set_env_attr(SQL_ATTR_ODBC_VERSION, 3).success);
        assert_eq!(
            backend.set_env_attr(SQL_ATTR_ODBC_VERSION, 99).sql_state,
            "HY024"
        );
        assert_eq!(backend.set_env_attr(1234, 3).sql_state, "HY092");
    }

    #[test]
    fn exec_direct_returns_the_first_page() {
        let (mut backend, id) = connected();
        let response = backend.exec_direct(
            id,
            1,
            "select customer_id from customers order by customer_id",
            &[],
            0,
        );

        assert!(response.success);
        let result = response.result.expect("result");
        let page = response.page.expect("page");
        assert_eq!(result.columns[0].name, "customer_id");
        assert_eq!(page.rows.len(), 2);
        assert!(page.has_more);
        assert_eq!(kind(&page.rows[0].cells[0]), value::Kind::Integer(1));
        assert_eq!(kind(&page.rows[1].cells[0]), value::Kind::Integer(2));
    }

    #[test]
    fn pages_continue_until_no_rows_remain() {
        let (mut backend, id) = connected();
        let response = backend.exec_direct(
            id,
            1,
            "select customer_id from customers order by customer_id",
            &[],
            0,
        );
        assert_eq!(response.page.expect("page").rows.len(), 2);

        let second = backend.fetch(id, 1, 0);
        assert_eq!(second.page.expect("page").rows.len(), 2);
        let third = backend.fetch(id, 1, 0);
        let third_page = third.page.expect("page");
        assert_eq!(third_page.rows.len(), 2);
        assert!(!third_page.has_more);
        let empty = backend.fetch(id, 1, 0);
        assert!(empty.page.expect("page").rows.is_empty());
    }

    #[test]
    fn exec_direct_returns_no_rows_for_an_empty_result_set() {
        let (mut backend, id) = connected();
        let response = backend.exec_direct(
            id,
            1,
            "select customer_id from customers where 1 = 0",
            &[],
            0,
        );
        assert!(response.success);
        assert_eq!(response.result.expect("result").columns.len(), 1);
        assert!(response.page.expect("page").rows.is_empty());
    }

    #[test]
    fn fetch_returns_an_empty_page_for_an_open_connection() {
        let (mut backend, id) = connected();
        let response = backend.fetch(id, 1, 0);
        assert!(response.success);
        assert!(response.page.expect("page").rows.is_empty());
    }

    #[test]
    fn fetch_requires_a_connected_connection() {
        let mut backend = backend();
        let id = backend.alloc_connect().connection_id;
        assert_eq!(backend.fetch(id, 1, 0).sql_state, "08003");
        assert_eq!(backend.fetch(99, 1, 0).sql_state, "08003");
    }

    #[test]
    fn exec_direct_requires_a_connected_connection() {
        let mut backend = backend();
        let id = backend.alloc_connect().connection_id;
        assert_eq!(
            backend.exec_direct(id, 1, "select 1", &[], 0).sql_state,
            "08003"
        );
        assert_eq!(
            backend.exec_direct(99, 1, "select 1", &[], 0).sql_state,
            "08003"
        );
    }

    #[test]
    fn exec_direct_rejects_unknown_queries() {
        let (mut backend, id) = connected();
        let response = backend.exec_direct(id, 1, "select * from nowhere", &[], 0);
        assert!(!response.success);
        assert_eq!(response.sql_state, "HY000");
    }

    #[test]
    fn a_non_query_succeeds_without_a_result_or_page() {
        let (mut backend, id) = connected();
        let response = backend.exec_direct(id, 1, "set nocount on", &[], 0);

        assert!(response.success);
        assert!(response.result.is_none());
        assert!(response.page.is_none());

        // A DDL non-query's count does not apply, so it carries no
        // unavailable-count flag.
        let ddl = backend.exec_direct(
            id,
            1,
            "create table #row_count_temp (id int not null, name varchar(20) null)",
            &[],
            0,
        );
        assert!(ddl.success);
        assert_eq!(ddl.affected_rows, None);
        assert_eq!(ddl.affected_rows_unavailable, None);
    }

    #[test]
    fn a_searched_dml_reports_its_affected_row_count() {
        let (mut backend, id) = connected();

        let update = backend.exec_direct(
            id,
            1,
            "update customers set name = name where customer_id <= 2",
            &[],
            0,
        );
        assert!(update.success);
        assert_eq!(update.affected_rows, Some(2));
        assert!(update.result.is_none());
        assert!(update.page.is_none());

        let insert = backend.exec_direct(
            id,
            1,
            "insert into #row_count_temp (id, name) values (1, 'a')",
            &[],
            0,
        );
        assert_eq!(insert.affected_rows, Some(1));

        let delete =
            backend.exec_direct(id, 1, "delete from #row_count_temp where id <= 2", &[], 0);
        assert_eq!(delete.affected_rows, Some(2));

        // NOCOUNT is connection-scoped and suppresses the count.
        assert!(backend.exec_direct(id, 1, "set nocount on", &[], 0).success);
        let suppressed = backend.exec_direct(
            id,
            1,
            "update customers set name = name where customer_id <= 2",
            &[],
            0,
        );
        assert!(suppressed.success);
        assert_eq!(suppressed.affected_rows, None);
        assert_eq!(suppressed.affected_rows_unavailable, Some(true));

        // A different connection still reports its count.
        let other = backend.alloc_connect().connection_id;
        assert!(backend.connect(other, "DSN=mock", None).success);
        let counted = backend.exec_direct(
            other,
            1,
            "update customers set name = name where customer_id <= 2",
            &[],
            0,
        );
        assert_eq!(counted.affected_rows, Some(2));
    }

    #[test]
    fn disconnect_clears_nocount() {
        let (mut backend, id) = connected();
        assert!(backend.exec_direct(id, 1, "set nocount on", &[], 0).success);
        let suppressed = backend.exec_direct(
            id,
            1,
            "update customers set name = name where customer_id <= 2",
            &[],
            0,
        );
        assert!(suppressed.success);
        assert_eq!(suppressed.affected_rows, None);

        // Disconnecting resets the connection-scoped session state. A reconnect
        // reuses the same connection id, so NOCOUNT must not survive it.
        assert!(backend.disconnect(id).success);
        assert!(backend.connect(id, "DSN=mock", None).success);
        let counted = backend.exec_direct(
            id,
            1,
            "update customers set name = name where customer_id <= 2",
            &[],
            0,
        );
        assert!(counted.success);
        assert_eq!(counted.affected_rows, Some(2));
    }

    #[test]
    fn a_zero_row_searched_dml_is_no_data() {
        let (mut backend, id) = connected();

        let update = backend.exec_direct(
            id,
            1,
            "update #row_count_temp set name = name where id = 99",
            &[],
            0,
        );
        assert!(!update.success);
        assert_eq!(
            update.status,
            flex_odbc_proto::OperationStatus::NoData as i32
        );
        assert!(update.result.is_none());
        assert!(update.page.is_none());

        let delete =
            backend.exec_direct(id, 1, "delete from #row_count_temp where id = 99", &[], 0);
        assert!(!delete.success);
        assert_eq!(
            delete.status,
            flex_odbc_proto::OperationStatus::NoData as i32
        );
    }

    #[test]
    fn a_prepared_searched_dml_reports_its_affected_row_count() {
        let (mut backend, id) = connected();

        assert!(
            backend
                .prepare(
                    id,
                    1,
                    "update customers set name = name where customer_id <= 2"
                )
                .success
        );
        let executed = backend.execute(id, 1, &[], 0);
        assert!(executed.success);
        assert_eq!(executed.affected_rows, Some(2));
        assert!(executed.result.is_none());
        assert!(executed.page.is_none());
    }

    #[test]
    fn a_prepared_searched_dml_under_nocount_reports_an_unavailable_count() {
        let (mut backend, id) = connected();

        assert!(
            backend
                .prepare(
                    id,
                    1,
                    "update customers set name = name where customer_id <= 2"
                )
                .success
        );
        assert!(backend.exec_direct(id, 2, "set nocount on", &[], 0).success);

        let executed = backend.execute(id, 1, &[], 0);
        assert!(executed.success);
        assert_eq!(executed.affected_rows, None);
        assert_eq!(executed.affected_rows_unavailable, Some(true));
        assert!(executed.result.is_none());
        assert!(executed.page.is_none());

        // A prepared DDL non-query does not set the flag.
        assert!(
            backend
                .prepare(
                    id,
                    1,
                    "create table #row_count_temp (id int not null, name varchar(20) null)"
                )
                .success
        );
        let ddl = backend.execute(id, 1, &[], 0);
        assert!(ddl.success);
        assert_eq!(ddl.affected_rows, None);
        assert_eq!(ddl.affected_rows_unavailable, None);
    }

    #[test]
    fn query_cases_return_the_expected_shapes() {
        let (mut backend, id) = connected();

        let customers = backend.exec_direct(
            id,
            1,
            "select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id",
            &[],
            0,
        );
        let result = customers.result.expect("result");
        assert_eq!(result.columns.len(), 7);
        assert_eq!(result.columns[1].name, "name");
        let page = customers.page.expect("page");
        assert_eq!(page.rows.len(), 2);
        assert_eq!(
            kind(&page.rows[0].cells[1]),
            value::Kind::Text("Alice".to_owned())
        );
        assert_eq!(
            kind(&page.rows[0].cells[4]),
            value::Kind::DecimalValue(DecimalValue {
                unscaled: 500_000,
                scale: 2,
            })
        );
        assert_eq!(kind(&page.rows[0].cells[5]), value::Kind::Bit(true));

        // The connection allows one active statement at a time.
        assert!(backend.free_stmt(id, 1).success);
        let revenue = backend.exec_direct(
            id,
            2,
            "select c.country, sum(o.revenue) as revenue from customers c join orders o on c.customer_id = o.customer_id group by c.country order by c.country",
            &[],
            0,
        );
        let page = revenue.page.expect("page");
        assert_eq!(page.rows.len(), 2);
        assert_eq!(
            kind(&page.rows[0].cells[0]),
            value::Kind::Text("CA".to_owned())
        );
        assert_eq!(
            kind(&page.rows[0].cells[1]),
            value::Kind::DecimalValue(DecimalValue {
                unscaled: 5_025,
                scale: 2,
            })
        );
    }

    #[test]
    fn prepare_returns_the_catalog_metadata_for_a_known_select() {
        let (mut backend, id) = connected();
        let response = backend.prepare(
            id,
            1,
            "select customer_id, name from customers order by customer_id",
        );

        assert!(response.success);
        let result = response.result.expect("result");
        assert_eq!(result.columns.len(), 2);
        assert_eq!(result.columns[0].name, "customer_id");
        assert_eq!(result.columns[1].name, "name");
        assert!(response.page.is_none());
        assert_eq!(
            backend.prepared_query(id, 1),
            Some("select customer_id, name from customers order by customer_id")
        );
    }

    #[test]
    fn prepare_succeeds_without_metadata_for_a_non_query_or_unknown_sql() {
        let (mut backend, id) = connected();

        let non_query = backend.prepare(id, 1, "set nocount on");
        assert!(non_query.success);
        assert!(non_query.result.is_none());
        assert!(non_query.page.is_none());

        // Server-side validation is deferred: unknown SQL still prepares.
        let unknown = backend.prepare(id, 2, "select * from missing_table");
        assert!(unknown.success);
        assert!(unknown.result.is_none());
    }

    #[test]
    fn prepare_clears_the_catalog_cursor() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .get_tables(id, 1, &TableFilters::default(), 1)
                .success
        );
        assert!(!backend.fetch(id, 1, 0).page.expect("page").rows.is_empty());

        assert!(
            backend
                .prepare(
                    id,
                    1,
                    "select customer_id from customers order by customer_id"
                )
                .success
        );
        assert!(backend.fetch(id, 1, 0).page.expect("page").rows.is_empty());
    }

    #[test]
    fn prepare_requires_a_connected_connection() {
        let mut backend = backend();
        let id = backend.alloc_connect().connection_id;
        assert_eq!(backend.prepare(id, 1, "select 1").sql_state, "08003");
        assert_eq!(backend.prepare(99, 1, "select 1").sql_state, "08003");
    }

    #[test]
    fn describe_param_reports_each_marker() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .prepare(
                    id,
                    1,
                    "select customer_id from customers where customer_id = ? and name = ?",
                )
                .success
        );

        let first = backend.describe_param(id, 1, 1);
        assert!(first.success);
        let parameter = first.parameter.expect("parameter");
        assert_eq!(parameter.data_type, 12);
        assert_eq!(parameter.column_size, 10);
        assert_eq!(parameter.decimal_digits, 0);
        assert_eq!(parameter.nullable, 1);

        let second = backend.describe_param(id, 1, 2);
        assert!(second.success);
        assert_eq!(second.parameter.expect("parameter").column_size, 20);
    }

    #[test]
    fn describe_param_rejects_a_missing_statement_or_parameter() {
        let mut backend = backend();
        let id = backend.alloc_connect().connection_id;
        assert_eq!(backend.describe_param(id, 1, 1).sql_state, "08003");
        assert_eq!(backend.describe_param(99, 1, 1).sql_state, "08003");

        assert!(backend.connect(id, "DSN=mock", None).success);
        // Nothing is prepared on statement 1 yet.
        assert_eq!(backend.describe_param(id, 1, 1).sql_state, "HY010");

        assert!(
            backend
                .prepare(
                    id,
                    1,
                    "select customer_id from customers where customer_id = ?"
                )
                .success
        );
        assert_eq!(backend.describe_param(id, 1, 0).sql_state, "07009");
        assert_eq!(backend.describe_param(id, 1, 2).sql_state, "07009");
    }

    #[test]
    fn describe_param_ignores_a_marker_inside_a_string_literal() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .prepare(id, 1, "select '?' from customers where customer_id = ?")
                .success
        );

        assert!(backend.describe_param(id, 1, 1).success);
        assert_eq!(backend.describe_param(id, 1, 2).sql_state, "07009");
    }

    #[test]
    fn describe_param_answers_after_a_successful_direct_execute() {
        let (mut backend, id) = connected();
        // A prior prepare on the same statement must not answer the describe:
        // its two markers would otherwise make parameter 2 valid.
        assert!(
            backend
                .prepare(
                    id,
                    1,
                    "select customer_id from customers where customer_id = ? and name = ?",
                )
                .success
        );
        let executed = backend.exec_direct(
            id,
            1,
            "select name from customers where customer_id = ?",
            &[integer_parameter(2)],
            0,
        );
        assert!(executed.success, "execute: {}", executed.sql_state);

        let first = backend.describe_param(id, 1, 1);
        assert!(first.success);
        assert_eq!(first.parameter.expect("parameter").column_size, 10);
        // The retained text is the original query, so its single marker
        // answers parameter 1 and a number past it is 07009.
        assert_eq!(backend.describe_param(id, 1, 2).sql_state, "07009");

        // Freeing the statement drops the retained direct-execute text.
        assert!(backend.free_stmt(id, 1).success);
        assert_eq!(backend.describe_param(id, 1, 1).sql_state, "HY010");
    }

    #[test]
    fn execute_runs_the_prepared_query() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .prepare(
                    id,
                    1,
                    "select customer_id, name from customers order by customer_id",
                )
                .success
        );

        let response = backend.execute(id, 1, &[], 0);

        assert!(response.success);
        let result = response.result.expect("result");
        assert_eq!(result.columns.len(), 2);
        assert_eq!(result.columns[0].name, "customer_id");
        let page = response.page.expect("page");
        assert_eq!(page.rows.len(), 2);
        assert!(page.has_more);
        assert_eq!(kind(&page.rows[0].cells[0]), value::Kind::Integer(1));
        // The prepared query is kept for a later re-execution.
        assert_eq!(
            backend.prepared_query(id, 1),
            Some("select customer_id, name from customers order by customer_id")
        );
    }

    #[test]
    fn execute_can_run_the_prepared_query_again() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .prepare(
                    id,
                    1,
                    "select customer_id from customers order by customer_id",
                )
                .success
        );

        let first = backend.execute(id, 1, &[], 0);
        assert!(first.success);
        assert_eq!(first.page.expect("page").rows.len(), 2);

        let second = backend.execute(id, 1, &[], 0);
        assert!(second.success);
        let second_page = second.page.expect("page");
        assert_eq!(second_page.rows.len(), 2);
        assert_eq!(kind(&second_page.rows[0].cells[0]), value::Kind::Integer(1));
    }

    #[test]
    fn execute_succeeds_without_a_result_for_a_non_query_or_empty_statement() {
        let (mut backend, id) = connected();

        assert!(backend.prepare(id, 1, "set nocount on").success);
        let non_query = backend.execute(id, 1, &[], 0);
        assert!(non_query.success);
        assert!(non_query.result.is_none());
        assert!(non_query.page.is_none());
        // A non-query has no cursor, so it executes again.
        assert!(backend.execute(id, 1, &[], 0).success);

        assert!(backend.prepare(id, 2, "").success);
        let empty = backend.execute(id, 2, &[], 0);
        assert!(empty.success);
        assert!(empty.result.is_none());
        assert!(empty.page.is_none());
    }

    #[test]
    fn exec_direct_clears_the_catalog_cursor_for_a_non_query() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .get_tables(id, 1, &TableFilters::default(), 1)
                .success
        );
        assert!(backend.exec_direct(id, 1, "set nocount on", &[], 0).success);
        assert!(backend.fetch(id, 1, 0).page.expect("page").rows.is_empty());
    }

    #[test]
    fn exec_direct_clears_the_prepared_statement() {
        let (mut backend, id) = connected();
        assert!(backend.prepare(id, 1, "set nocount on").success);
        // A direct execution replaces the prepared state, so a later execute
        // is HY010 even though a direct cursor is open.
        assert!(
            backend
                .exec_direct(
                    id,
                    1,
                    "select customer_id from customers order by customer_id",
                    &[],
                    1,
                )
                .success
        );
        assert!(!backend.fetch(id, 1, 0).page.expect("page").rows.is_empty());

        assert_eq!(backend.execute(id, 1, &[], 0).sql_state, "HY010");
    }

    #[test]
    fn execute_requires_a_prepared_statement() {
        let (mut backend, id) = connected();

        assert_eq!(backend.execute(id, 1, &[], 0).sql_state, "HY010");

        // Unknown SQL is stored by prepare and surfaces its deferred error at
        // execute.
        assert!(
            backend
                .prepare(id, 1, "select * from missing_table")
                .success
        );
        let response = backend.execute(id, 1, &[], 0);
        assert!(!response.success);
        assert_eq!(response.sql_state, "HY000");
    }

    #[test]
    fn execute_requires_a_connected_connection() {
        let mut backend = backend();
        let id = backend.alloc_connect().connection_id;

        assert_eq!(backend.execute(id, 1, &[], 0).sql_state, "08003");
        assert_eq!(backend.execute(99, 1, &[], 0).sql_state, "08003");
    }

    #[test]
    fn free_and_disconnect_clear_prepared_statements() {
        let (mut backend, id) = connected();
        assert!(backend.prepare(id, 1, "select 1").success);
        assert!(backend.free_stmt(id, 1).success);
        assert_eq!(backend.prepared_query(id, 1), None);

        assert!(backend.prepare(id, 2, "select 1").success);
        assert!(backend.disconnect(id).success);
        assert_eq!(backend.prepared_query(id, 2), None);
    }

    #[test]
    fn frees_a_statement_and_its_cursor() {
        let (mut backend, id) = connected();
        let response = backend.exec_direct(
            id,
            7,
            "select customer_id from customers order by customer_id",
            &[],
            0,
        );
        assert!(response.success);

        let response = backend.free_stmt(id, 7);
        assert!(response.success);
        assert_eq!(response.connection_id, id);
        assert!(backend.fetch(id, 7, 0).page.expect("page").rows.is_empty());
    }

    #[test]
    fn one_statement_per_connection_has_results_pending() {
        let (mut backend, id) = connected();
        let select = "select customer_id from customers order by customer_id";

        assert!(backend.exec_direct(id, 1, select, &[], 0).success);
        // Re-executing the same statement replaces its own cursor.
        assert!(backend.exec_direct(id, 1, select, &[], 0).success);

        // A second statement cannot open a cursor while the first holds the
        // connection, and the failed call leaves the second statement idle.
        let busy = backend.exec_direct(id, 2, select, &[], 0);
        assert!(!busy.success);
        assert_eq!(busy.sql_state, "HY000");
        assert_eq!(
            busy.error_message,
            "Connection is busy with results for another hstmt"
        );
        assert!(backend.fetch(id, 2, 0).page.expect("page").rows.is_empty());

        // Freeing the first statement releases the connection.
        assert!(backend.free_stmt(id, 1).success);
        assert!(backend.exec_direct(id, 2, select, &[], 0).success);
    }

    #[test]
    fn free_cursor_releases_the_slot_and_keeps_the_prepared_text() {
        let (mut backend, id) = connected();
        let select = "select customer_id from customers order by customer_id";

        assert!(backend.exec_direct(id, 1, select, &[], 0).success);
        assert!(!backend.exec_direct(id, 2, select, &[], 0).success);

        // A cursor close releases the connection so a second statement can
        // execute, without freeing the first statement.
        assert!(backend.free_cursor(id, 1).success);
        assert!(backend.exec_direct(id, 2, select, &[], 0).success);
        assert!(backend.free_cursor(id, 2).success);

        // Prepared text and attributes survive a cursor close (close is not
        // free); the statement is still executable.
        assert!(backend.prepare(id, 3, select).success);
        assert!(backend.free_cursor(id, 3).success);
        assert_eq!(backend.prepared_query(id, 3), Some(select));
        assert!(backend.free_cursor(id, 3).success);
    }

    #[test]
    fn get_tables_returns_the_sample_catalog() {
        let (mut backend, id) = connected();
        let response = backend.get_tables(id, 1, &TableFilters::default(), 0);

        assert!(response.success);
        let result = response.result.expect("result");
        let names: Vec<&str> = result.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "TABLE_CAT",
                "TABLE_SCHEM",
                "TABLE_NAME",
                "TABLE_TYPE",
                "REMARKS"
            ]
        );
        let page = response.page.expect("page");
        assert_eq!(page.rows.len(), 2);
        assert!(!page.has_more);
        assert!(page.rows[0].cells[0].null);
        assert!(page.rows[0].cells[1].null);
        assert_eq!(
            kind(&page.rows[0].cells[2]),
            value::Kind::Text("customers".to_owned())
        );
        assert_eq!(
            kind(&page.rows[0].cells[3]),
            value::Kind::Text("TABLE".to_owned())
        );
        assert!(page.rows[0].cells[4].null);
        assert_eq!(
            kind(&page.rows[1].cells[2]),
            value::Kind::Text("orders".to_owned())
        );
    }

    #[test]
    fn get_tables_applies_the_pattern_and_value_list_filters() {
        let (mut backend, id) = connected();

        let exact = TableFilters {
            table: Some("customers".to_owned()),
            ..Default::default()
        };
        let response = backend.get_tables(id, 1, &exact, 0);
        let page = response.page.expect("page");
        assert_eq!(page.rows.len(), 1);
        assert_eq!(
            kind(&page.rows[0].cells[2]),
            value::Kind::Text("customers".to_owned())
        );
        // The connection allows one active statement at a time.
        assert!(backend.free_stmt(id, 1).success);

        let wildcard = TableFilters {
            table: Some("c%".to_owned()),
            ..Default::default()
        };
        assert_eq!(
            backend
                .get_tables(id, 2, &wildcard, 0)
                .page
                .expect("page")
                .rows
                .len(),
            1
        );
        assert!(backend.free_stmt(id, 2).success);

        let no_match = TableFilters {
            table: Some("no_such_table_xyz".to_owned()),
            ..Default::default()
        };
        let response = backend.get_tables(id, 3, &no_match, 0);
        assert!(response.success);
        assert!(response.page.expect("page").rows.is_empty());
        assert!(backend.free_stmt(id, 3).success);

        // An empty TableType applies no restriction in the sample backend.
        let empty_type = TableFilters {
            table_type: Some(String::new()),
            ..Default::default()
        };
        assert_eq!(
            backend
                .get_tables(id, 4, &empty_type, 0)
                .page
                .expect("page")
                .rows
                .len(),
            2
        );
        assert!(backend.free_stmt(id, 4).success);

        let view = TableFilters {
            table_type: Some("'VIEW'".to_owned()),
            ..Default::default()
        };
        assert!(
            backend
                .get_tables(id, 5, &view, 0)
                .page
                .expect("page")
                .rows
                .is_empty()
        );
    }

    #[test]
    fn get_tables_treats_an_empty_filter_as_the_empty_string() {
        let (mut backend, id) = connected();

        let empty_table = TableFilters {
            table: Some(String::new()),
            ..Default::default()
        };
        assert!(
            backend
                .get_tables(id, 1, &empty_table, 0)
                .page
                .expect("page")
                .rows
                .is_empty()
        );
        // The connection allows one active statement at a time.
        assert!(backend.free_stmt(id, 1).success);

        // The sample has NULL catalog/schema, so any non-null filter is no
        // match.
        for filters in [
            TableFilters {
                catalog: Some(String::new()),
                ..Default::default()
            },
            TableFilters {
                schema: Some("%".to_owned()),
                ..Default::default()
            },
        ] {
            assert!(
                backend
                    .get_tables(id, 2, &filters, 0)
                    .page
                    .expect("page")
                    .rows
                    .is_empty()
            );
        }
    }

    #[test]
    fn get_tables_pages_with_fetch() {
        let (mut backend, id) = connected();
        let response = backend.get_tables(id, 1, &TableFilters::default(), 1);
        let first = response.page.expect("page");
        assert_eq!(first.rows.len(), 1);
        assert!(first.has_more);

        let second = backend.fetch(id, 1, 1).page.expect("page");
        assert_eq!(second.rows.len(), 1);
        assert!(!second.has_more);
        assert!(backend.fetch(id, 1, 1).page.expect("page").rows.is_empty());
    }

    #[test]
    fn get_tables_requires_a_connected_connection() {
        let mut backend = backend();
        let id = backend.alloc_connect().connection_id;
        assert_eq!(
            backend
                .get_tables(id, 1, &TableFilters::default(), 0)
                .sql_state,
            "08003"
        );
        assert_eq!(
            backend
                .get_tables(99, 1, &TableFilters::default(), 0)
                .sql_state,
            "08003"
        );
    }

    #[test]
    fn get_tables_clears_the_prepared_statement() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .prepare(
                    id,
                    1,
                    "select customer_id from customers order by customer_id",
                )
                .success
        );
        assert!(
            backend
                .get_tables(id, 1, &TableFilters::default(), 0)
                .success
        );
        assert_eq!(backend.execute(id, 1, &[], 0).sql_state, "HY010");
    }

    #[test]
    fn get_columns_returns_the_sample_catalog() {
        let (mut backend, id) = connected();
        let response = backend.get_columns(id, 1, &ColumnFilters::default(), 0);

        assert!(response.success);
        let result = response.result.expect("result");
        assert_eq!(result.columns.len(), 18);
        assert_eq!(result.columns[0].name, "TABLE_CAT");
        assert_eq!(result.columns[3].name, "COLUMN_NAME");
        assert_eq!(result.columns[17].name, "IS_NULLABLE");

        let rows = drain_columns(response.page.expect("page"), &mut backend, id, 1);
        assert_eq!(rows.len(), 14);
        assert!(rows[0].cells[0].null);
        assert!(rows[0].cells[1].null);
        assert_eq!(
            kind(&rows[0].cells[2]),
            value::Kind::Text("customers".to_owned())
        );
        assert_eq!(
            kind(&rows[0].cells[3]),
            value::Kind::Text("customer_id".to_owned())
        );
        assert_eq!(kind(&rows[0].cells[4]), value::Kind::Integer(4));
        assert_eq!(kind(&rows[0].cells[5]), value::Kind::Text("int".to_owned()));
        assert_eq!(kind(&rows[0].cells[17]), value::Kind::Text("NO".to_owned()));
    }

    #[test]
    fn get_columns_applies_the_table_and_column_filters() {
        let (mut backend, id) = connected();

        let table = ColumnFilters {
            table: Some("customers".to_owned()),
            ..Default::default()
        };
        let response = backend.get_columns(id, 1, &table, 0);
        assert_eq!(
            drain_columns(response.page.expect("page"), &mut backend, id, 1).len(),
            7
        );
        // The connection allows one active statement at a time.
        assert!(backend.free_stmt(id, 1).success);

        let wildcard = ColumnFilters {
            table: Some("c%".to_owned()),
            ..Default::default()
        };
        let response = backend.get_columns(id, 2, &wildcard, 0);
        assert_eq!(
            drain_columns(response.page.expect("page"), &mut backend, id, 2).len(),
            7
        );
        assert!(backend.free_stmt(id, 2).success);

        let column = ColumnFilters {
            table: Some("customers".to_owned()),
            column: Some("name".to_owned()),
            ..Default::default()
        };
        let response = backend.get_columns(id, 3, &column, 0);
        let rows = drain_columns(response.page.expect("page"), &mut backend, id, 3);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            kind(&rows[0].cells[3]),
            value::Kind::Text("name".to_owned())
        );
        assert!(backend.free_stmt(id, 3).success);

        let infix = ColumnFilters {
            table: Some("customers".to_owned()),
            column: Some("%e%".to_owned()),
            ..Default::default()
        };
        let response = backend.get_columns(id, 4, &infix, 0);
        assert_eq!(
            drain_columns(response.page.expect("page"), &mut backend, id, 4).len(),
            5
        );
        assert!(backend.free_stmt(id, 4).success);

        let no_match = ColumnFilters {
            table: Some("no_such_table_xyz".to_owned()),
            ..Default::default()
        };
        let response = backend.get_columns(id, 5, &no_match, 0);
        assert!(response.success);
        assert!(response.page.expect("page").rows.is_empty());
    }

    #[test]
    fn get_columns_treats_an_empty_filter_as_the_empty_string() {
        let (mut backend, id) = connected();
        for filters in [
            ColumnFilters {
                table: Some(String::new()),
                ..Default::default()
            },
            ColumnFilters {
                table: Some("customers".to_owned()),
                column: Some(String::new()),
                ..Default::default()
            },
            // The sample has NULL catalog/schema, so any non-null filter is no
            // match.
            ColumnFilters {
                catalog: Some(String::new()),
                ..Default::default()
            },
            ColumnFilters {
                schema: Some("%".to_owned()),
                ..Default::default()
            },
        ] {
            assert!(
                backend
                    .get_columns(id, 1, &filters, 0)
                    .page
                    .expect("page")
                    .rows
                    .is_empty()
            );
        }
    }

    #[test]
    fn get_columns_pages_with_fetch() {
        let (mut backend, id) = connected();
        let first = backend
            .get_columns(id, 1, &ColumnFilters::default(), 1)
            .page
            .expect("page");
        assert_eq!(first.rows.len(), 1);
        assert!(first.has_more);

        let second = backend.fetch(id, 1, 1).page.expect("page");
        assert_eq!(second.rows.len(), 1);
        assert!(second.has_more);
        assert!(backend.fetch(id, 1, 0).page.expect("page").has_more);
    }

    #[test]
    fn get_primary_keys_returns_the_sample_keys() {
        let (mut backend, id) = connected();
        let response = backend.get_primary_keys(
            id,
            1,
            &PrimaryKeyFilters {
                table: "customers".to_owned(),
                ..Default::default()
            },
            0,
        );

        assert!(response.success);
        let result = response.result.expect("result");
        assert_eq!(result.columns.len(), 6);
        let rows = response.page.expect("page").rows;
        assert_eq!(rows.len(), 1);
        assert_eq!(
            kind(&rows[0].cells[3]),
            value::Kind::Text("customer_id".to_owned())
        );
        assert_eq!(kind(&rows[0].cells[4]), value::Kind::Integer(1));
        assert_eq!(
            kind(&rows[0].cells[5]),
            value::Kind::Text("PK_customers".to_owned())
        );
    }

    #[test]
    fn get_statistics_returns_the_table_statistic_and_index() {
        let (mut backend, id) = connected();
        let response = backend.get_statistics(
            id,
            1,
            &StatisticsFilters {
                table: "customers".to_owned(),
                unique: 1,
                ..Default::default()
            },
            0,
        );

        assert!(response.success);
        let result = response.result.expect("result");
        assert_eq!(result.columns.len(), 13);
        let rows = response.page.expect("page").rows;
        assert_eq!(rows.len(), 2);
        assert_eq!(kind(&rows[0].cells[6]), value::Kind::Integer(0));
        assert_eq!(kind(&rows[0].cells[10]), value::Kind::Integer(6));
        assert_eq!(
            kind(&rows[1].cells[5]),
            value::Kind::Text("PK_customers".to_owned())
        );
        assert_eq!(
            kind(&rows[1].cells[8]),
            value::Kind::Text("customer_id".to_owned())
        );
    }

    #[test]
    fn get_special_columns_returns_the_primary_key_column() {
        let (mut backend, id) = connected();
        let response = backend.get_special_columns(
            id,
            1,
            &SpecialColumnFilters {
                table: "customers".to_owned(),
                identifier_type: 1,
                ..Default::default()
            },
            0,
        );

        assert!(response.success);
        let result = response.result.expect("result");
        assert_eq!(result.columns.len(), 8);
        let rows = response.page.expect("page").rows;
        assert_eq!(rows.len(), 1);
        assert_eq!(kind(&rows[0].cells[0]), value::Kind::Integer(0));
        assert_eq!(
            kind(&rows[0].cells[1]),
            value::Kind::Text("customer_id".to_owned())
        );
        assert_eq!(kind(&rows[0].cells[2]), value::Kind::Integer(4));
        assert_eq!(
            kind(&rows[0].cells[3]),
            value::Kind::Text("INTEGER".to_owned())
        );
        assert_eq!(kind(&rows[0].cells[7]), value::Kind::Integer(1));
    }

    #[test]
    fn get_special_columns_rowver_is_empty() {
        let (mut backend, id) = connected();
        let response = backend.get_special_columns(
            id,
            1,
            &SpecialColumnFilters {
                table: "customers".to_owned(),
                identifier_type: 2,
                ..Default::default()
            },
            0,
        );

        assert!(response.success);
        assert!(response.page.expect("page").rows.is_empty());
    }

    #[test]
    fn get_procedures_returns_the_sample_catalog() {
        let (mut backend, id) = connected();
        let response = backend.get_procedures(
            id,
            1,
            &ProceduresFilters {
                schema: Some("d%".to_owned()),
                proc: Some("usp_%".to_owned()),
                ..Default::default()
            },
            0,
        );

        assert!(response.success);
        let result = response.result.expect("result");
        assert_eq!(result.columns.len(), 8);
        let rows = response.page.expect("page").rows;
        assert_eq!(rows.len(), 2);
        assert_eq!(kind(&rows[0].cells[1]), value::Kind::Text("dbo".to_owned()));
        assert_eq!(
            kind(&rows[0].cells[2]),
            value::Kind::Text("usp_customers".to_owned())
        );
        assert_eq!(kind(&rows[0].cells[7]), value::Kind::Integer(2));

        // The catalog is literal; the sample has no catalog.
        let response = backend.get_procedures(
            id,
            1,
            &ProceduresFilters {
                catalog: Some("fl%".to_owned()),
                ..Default::default()
            },
            0,
        );
        assert!(response.success);
        assert!(response.page.expect("page").rows.is_empty());
    }

    #[test]
    fn get_table_privileges_returns_the_sample_catalog() {
        let (mut backend, id) = connected();
        let response = backend.get_table_privileges(
            id,
            1,
            &TablePrivilegeFilters {
                schema: Some("d%".to_owned()),
                table: Some("customer_".to_owned()),
                ..Default::default()
            },
            0,
        );

        assert!(response.success);
        let result = response.result.expect("result");
        assert_eq!(result.columns.len(), 7);
        let rows = response.page.expect("page").rows;
        // The sample's default page holds two rows; the catalog itself has
        // five privileges for `customers`.
        assert_eq!(rows.len(), 2);
        assert!(rows[0].cells[0].null, "TABLE_CAT is NULL");
        assert_eq!(kind(&rows[0].cells[1]), value::Kind::Text("dbo".to_owned()));
        assert_eq!(
            kind(&rows[0].cells[2]),
            value::Kind::Text("customers".to_owned())
        );
        assert_eq!(kind(&rows[0].cells[3]), value::Kind::Text("dbo".to_owned()));
        assert_eq!(kind(&rows[0].cells[4]), value::Kind::Text("dbo".to_owned()));
        assert_eq!(
            kind(&rows[0].cells[5]),
            value::Kind::Text("DELETE".to_owned())
        );
        assert_eq!(kind(&rows[0].cells[6]), value::Kind::Text("YES".to_owned()));

        // The catalog is literal; the sample has no catalog.
        let response = backend.get_table_privileges(
            id,
            1,
            &TablePrivilegeFilters {
                catalog: Some("fl%".to_owned()),
                ..Default::default()
            },
            0,
        );
        assert!(response.success);
        assert!(response.page.expect("page").rows.is_empty());
    }

    #[test]
    fn get_column_privileges_returns_the_sample_catalog() {
        let (mut backend, id) = connected();
        let response = backend.get_column_privileges(
            id,
            1,
            &ColumnPrivilegeFilters {
                schema: Some("dbo".to_owned()),
                table: "customers".to_owned(),
                column: Some("name".to_owned()),
                ..Default::default()
            },
            0,
        );

        assert!(response.success);
        let result = response.result.expect("result");
        assert_eq!(result.columns.len(), 8);
        let rows = response.page.expect("page").rows;
        // The sample's default page holds two rows; the catalog itself has
        // four privileges for `customers.name`.
        assert_eq!(rows.len(), 2);
        assert!(rows[0].cells[0].null, "TABLE_CAT is NULL");
        assert_eq!(kind(&rows[0].cells[1]), value::Kind::Text("dbo".to_owned()));
        assert_eq!(
            kind(&rows[0].cells[2]),
            value::Kind::Text("customers".to_owned())
        );
        assert_eq!(
            kind(&rows[0].cells[3]),
            value::Kind::Text("name".to_owned())
        );
        assert_eq!(kind(&rows[0].cells[4]), value::Kind::Text("dbo".to_owned()));
        assert_eq!(kind(&rows[0].cells[5]), value::Kind::Text("dbo".to_owned()));
        assert_eq!(
            kind(&rows[0].cells[6]),
            value::Kind::Text("INSERT".to_owned())
        );
        assert_eq!(kind(&rows[0].cells[7]), value::Kind::Text("YES".to_owned()));

        // The catalog and table names are literal; `%` matches itself.
        let response = backend.get_column_privileges(
            id,
            1,
            &ColumnPrivilegeFilters {
                catalog: Some("fl%".to_owned()),
                table: "customers".to_owned(),
                ..Default::default()
            },
            0,
        );
        assert!(response.success);
        assert!(response.page.expect("page").rows.is_empty());
        let response = backend.get_column_privileges(
            id,
            1,
            &ColumnPrivilegeFilters {
                table: "custom%".to_owned(),
                ..Default::default()
            },
            0,
        );
        assert!(response.success);
        assert!(response.page.expect("page").rows.is_empty());
    }

    #[test]
    fn get_procedure_columns_returns_the_sample_catalog() {
        let (mut backend, id) = connected();
        let response = backend.get_procedure_columns(
            id,
            1,
            &ProcedureColumnFilters {
                schema: Some("d%".to_owned()),
                proc: Some("usp_%".to_owned()),
                column: Some("@RETURN%".to_owned()),
                ..Default::default()
            },
            0,
        );

        assert!(response.success);
        let result = response.result.expect("result");
        assert_eq!(result.columns.len(), 19);
        let rows = response.page.expect("page").rows;
        assert_eq!(rows.len(), 2);
        assert_eq!(kind(&rows[0].cells[1]), value::Kind::Text("dbo".to_owned()));
        assert_eq!(
            kind(&rows[0].cells[2]),
            value::Kind::Text("usp_customers".to_owned())
        );
        assert_eq!(
            kind(&rows[0].cells[3]),
            value::Kind::Text("@RETURN_VALUE".to_owned())
        );
        assert_eq!(kind(&rows[0].cells[4]), value::Kind::Integer(5));

        // The catalog is literal; the sample has no catalog.
        let response = backend.get_procedure_columns(
            id,
            1,
            &ProcedureColumnFilters {
                catalog: Some("fl%".to_owned()),
                ..Default::default()
            },
            0,
        );
        assert!(response.success);
        assert!(response.page.expect("page").rows.is_empty());
    }

    #[test]
    fn get_foreign_keys_returns_the_sample_pair() {
        let (mut backend, id) = connected();
        let response = backend.get_foreign_keys(
            id,
            1,
            &ForeignKeyFilters {
                pk_table: Some("customers".to_owned()),
                ..Default::default()
            },
            0,
        );

        assert!(response.success);
        let result = response.result.expect("result");
        assert_eq!(result.columns.len(), 14);
        let rows = response.page.expect("page").rows;
        assert_eq!(rows.len(), 1);
        assert_eq!(
            kind(&rows[0].cells[2]),
            value::Kind::Text("customers".to_owned())
        );
        assert_eq!(
            kind(&rows[0].cells[6]),
            value::Kind::Text("orders".to_owned())
        );
        assert_eq!(kind(&rows[0].cells[8]), value::Kind::Integer(1));
        assert_eq!(
            kind(&rows[0].cells[11]),
            value::Kind::Text("FK_orders_customers".to_owned())
        );
        assert_eq!(
            kind(&rows[0].cells[12]),
            value::Kind::Text("PK_customers".to_owned())
        );
    }

    #[test]
    fn get_columns_requires_a_connected_connection() {
        let mut backend = backend();
        let id = backend.alloc_connect().connection_id;
        assert_eq!(
            backend
                .get_columns(id, 1, &ColumnFilters::default(), 0)
                .sql_state,
            "08003"
        );
        assert_eq!(
            backend
                .get_columns(99, 1, &ColumnFilters::default(), 0)
                .sql_state,
            "08003"
        );
    }

    #[test]
    fn get_columns_clears_the_prepared_and_table_state() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .prepare(
                    id,
                    1,
                    "select customer_id from customers order by customer_id",
                )
                .success
        );
        assert!(
            backend
                .get_tables(id, 1, &TableFilters::default(), 1)
                .success
        );
        let response = backend.get_columns(id, 1, &ColumnFilters::default(), 0);
        assert!(response.success);
        assert_eq!(backend.execute(id, 1, &[], 0).sql_state, "HY010");
        // The table cursor was replaced by the column cursor.
        assert_eq!(
            drain_columns(response.page.expect("page"), &mut backend, id, 1).len(),
            14
        );
    }

    #[test]
    fn answers_connection_information() {
        let (mut backend, id) = connected();

        let name = backend.get_info(id, 17);
        assert!(name.success);
        assert!(matches!(
            name.value,
            Some(get_info_response::Value::Text(_))
        ));

        let version = backend.get_info(id, 18);
        assert!(version.success);
        assert!(matches!(
            version.value,
            Some(get_info_response::Value::Text(_))
        ));

        assert_eq!(backend.get_info(id, 9999).sql_state, "HYC00");
    }

    #[test]
    fn get_info_requires_a_connected_connection() {
        let mut backend = backend();
        let id = backend.alloc_connect().connection_id;
        assert_eq!(backend.get_info(id, 17).sql_state, "08003");
        assert_eq!(backend.get_info(99, 17).sql_state, "08003");
    }

    fn oauth2(token: &str, token_type: &str) -> OAuth2Auth {
        OAuth2Auth {
            access_token: token.to_owned(),
            token_type: token_type.to_owned(),
            expires_at_unix_seconds: 1_800,
            scope: "read".to_owned(),
            issuer: "issuer".to_owned(),
        }
    }

    #[test]
    fn refresh_auth_accepts_and_replaces_the_held_token() {
        let (mut backend, id) = connected();

        let first = backend.refresh_auth(id, Some(&oauth2("first", "Bearer")));
        assert!(first.success);
        assert!(first.sql_state.is_empty());
        assert!(first.error_message.is_empty());
        assert_eq!(
            backend
                .tokens
                .get(&id)
                .expect("a held token")
                .access_token(),
            "first"
        );

        let second = backend.refresh_auth(id, Some(&oauth2("second", "bearer")));
        assert!(second.success);
        assert_eq!(
            backend
                .tokens
                .get(&id)
                .expect("a held token")
                .access_token(),
            "second"
        );
    }

    #[test]
    fn refresh_auth_rejects_an_unknown_closed_or_freed_connection() {
        let (mut backend, id) = connected();

        assert_eq!(
            backend
                .refresh_auth(99, Some(&oauth2("token", "Bearer")))
                .sql_state,
            "08003"
        );
        assert!(backend.disconnect(id).success);
        assert_eq!(
            backend
                .refresh_auth(id, Some(&oauth2("token", "Bearer")))
                .sql_state,
            "08003"
        );

        let other = backend.alloc_connect().connection_id;
        assert!(backend.connect(other, "DSN=mock", None).success);
        assert!(backend.free_connect(other).success);
        assert_eq!(
            backend
                .refresh_auth(other, Some(&oauth2("token", "Bearer")))
                .sql_state,
            "08003"
        );
    }

    #[test]
    fn refresh_auth_rejects_malformed_material_and_keeps_the_held_token() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .refresh_auth(id, Some(&oauth2("kept", "Bearer")))
                .success
        );

        for malformed in [
            None,
            Some(oauth2("", "Bearer")),
            Some(oauth2("replacement", "")),
            Some(oauth2("replacement", "Basic")),
        ] {
            let reply = backend.refresh_auth(id, malformed.as_ref());
            assert!(!reply.success);
            assert_eq!(reply.sql_state, "HY000");
            assert_eq!(
                backend
                    .tokens
                    .get(&id)
                    .expect("the held token survives")
                    .access_token(),
                "kept"
            );
        }
    }

    #[test]
    fn disconnect_drops_and_zeroizes_the_held_token() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .refresh_auth(id, Some(&oauth2("first", "Bearer")))
                .success
        );

        let probe = Arc::new(AtomicBool::new(false));
        backend
            .tokens
            .get_mut(&id)
            .expect("a held token")
            .zeroize_probe = Some(Arc::clone(&probe));

        assert!(backend.disconnect(id).success);
        assert!(probe.load(Ordering::SeqCst), "the held token is zeroized");
        assert!(!backend.tokens.contains_key(&id));
    }

    #[test]
    fn free_connect_drops_and_zeroizes_the_held_token() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .refresh_auth(id, Some(&oauth2("first", "Bearer")))
                .success
        );

        let probe = Arc::new(AtomicBool::new(false));
        backend
            .tokens
            .get_mut(&id)
            .expect("a held token")
            .zeroize_probe = Some(Arc::clone(&probe));

        assert!(backend.free_connect(id).success);
        assert!(probe.load(Ordering::SeqCst), "the held token is zeroized");
        assert!(!backend.tokens.contains_key(&id));
    }

    #[test]
    fn a_replaced_token_is_zeroized() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .refresh_auth(id, Some(&oauth2("first", "Bearer")))
                .success
        );

        let probe = Arc::new(AtomicBool::new(false));
        backend
            .tokens
            .get_mut(&id)
            .expect("a held token")
            .zeroize_probe = Some(Arc::clone(&probe));

        assert!(
            backend
                .refresh_auth(id, Some(&oauth2("second", "Bearer")))
                .success
        );
        assert!(
            probe.load(Ordering::SeqCst),
            "the previous copy is zeroized"
        );
        assert_eq!(
            backend
                .tokens
                .get(&id)
                .expect("a held token")
                .access_token(),
            "second"
        );
    }

    #[test]
    fn free_env_drops_every_held_token() {
        let (mut backend, first) = connected();
        assert!(
            backend
                .refresh_auth(first, Some(&oauth2("first", "Bearer")))
                .success
        );
        let second = backend.alloc_connect().connection_id;
        assert!(backend.connect(second, "DSN=mock", None).success);
        assert!(
            backend
                .refresh_auth(second, Some(&oauth2("second", "Bearer")))
                .success
        );

        let first_probe = Arc::new(AtomicBool::new(false));
        let second_probe = Arc::new(AtomicBool::new(false));
        backend
            .tokens
            .get_mut(&first)
            .expect("a held token")
            .zeroize_probe = Some(Arc::clone(&first_probe));
        backend
            .tokens
            .get_mut(&second)
            .expect("a held token")
            .zeroize_probe = Some(Arc::clone(&second_probe));

        backend.free_env();
        assert!(backend.tokens.is_empty());
        assert!(first_probe.load(Ordering::SeqCst));
        assert!(second_probe.load(Ordering::SeqCst));
    }

    /// The fixture query the cancellation tests scan.
    const CUSTOMER_IDS: &str = "select customer_id from customers order by customer_id";
    const CUSTOMER_NAMES: &str = "select name from customers order by customer_id";
    const LARGE_ROWS: usize = 200;

    /// A deterministic token double: counts `is_cancelled` observations and
    /// reports cancelled once the count reaches `trip_at`.
    struct CountingCancel {
        observations: AtomicUsize,
        trip_at: usize,
    }

    impl CountingCancel {
        fn new(trip_at: usize) -> Arc<Self> {
            Arc::new(Self {
                observations: AtomicUsize::new(0),
                trip_at,
            })
        }

        fn flag(self: &Arc<Self>) -> CancelFlag {
            let check = Arc::clone(self) as Arc<dyn CancelCheck>;
            CancelFlag::new(check)
        }

        fn observations(&self) -> usize {
            self.observations.load(Ordering::SeqCst)
        }
    }

    impl CancelCheck for CountingCancel {
        fn is_cancelled(&self) -> bool {
            self.observations.fetch_add(1, Ordering::SeqCst) + 1 >= self.trip_at
        }
    }

    /// A backend with a synthetic customer table larger than any trip point
    /// under test, so the scan cannot finish before the token trips.
    fn connected_large() -> (CsvBackend, u64) {
        let customers = (1..=LARGE_ROWS)
            .map(|number| Customer {
                customer_id: number as i64,
                name: format!("customer-{number}"),
                country: "US".to_owned(),
                created_at: Timestamp {
                    year: 2023,
                    month: 1,
                    day: 1,
                    hour: 0,
                    minute: 0,
                    second: 0,
                    nanosecond: 0,
                },
                credit_limit: Decimal::new(10_000, 2),
                active: true,
                rating: 1.0,
            })
            .collect();
        let mut backend = CsvBackend::from_data(SampleData {
            customers,
            orders: Vec::new(),
        });
        let connection_id = backend.alloc_connect().connection_id;
        assert!(
            backend.connect(connection_id, "DSN=mock", None).success,
            "the synthetic connection opens"
        );
        (backend, connection_id)
    }

    fn assert_cancelled(reply: &OperationResponse) {
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HY008");
        assert_eq!(reply.error_message, "the operation was cancelled");
        assert_eq!(reply.status, OperationStatus::Error as i32);
        assert!(reply.result.is_none(), "a cancelled call returns no result");
        assert!(reply.page.is_none(), "a cancelled call returns no page");
    }

    #[test]
    fn cancelled_scan_returns_hy008_with_no_page() {
        let (mut backend, id) = connected_large();

        let token = CountingCancel::new(5);
        backend.set_cancel(token.flag());
        let reply = backend.exec_direct(id, 1, CUSTOMER_IDS, &[], 1000);
        assert_cancelled(&reply);
        assert!(
            token.observations() <= 6,
            "exec_direct stops within one check interval"
        );

        backend.set_cancel(CancelFlag::default());
        assert!(backend.prepare(id, 2, CUSTOMER_IDS).success);
        let token = CountingCancel::new(5);
        backend.set_cancel(token.flag());
        let reply = backend.execute(id, 2, &[], 1000);
        assert_cancelled(&reply);
        assert!(
            token.observations() <= 6,
            "execute stops within one check interval"
        );

        backend.set_cancel(CancelFlag::default());
        let first = backend.exec_direct(id, 3, CUSTOMER_IDS, &[], 10);
        assert!(first.success);
        // A page is at most the sample's two-row page, so the page loop can
        // only observe a handful of rows per call.
        let token = CountingCancel::new(3);
        backend.set_cancel(token.flag());
        let reply = backend.fetch(id, 3, 1000);
        assert_cancelled(&reply);
        assert!(
            token.observations() <= 4,
            "fetch stops within one check interval"
        );

        // A catalog page loop observes the token too: one check per row and
        // one before committing the page.
        backend.set_cancel(CancelFlag::default());
        let token = CountingCancel::new(2);
        backend.set_cancel(token.flag());
        assert_cancelled(&backend.get_tables(id, 3, &TableFilters::default(), 1000));
        assert!(
            token.observations() <= 3,
            "the catalog page stops within one check interval"
        );
    }

    #[test]
    fn untripped_token_returns_the_normal_page() {
        let (mut backend, id) = connected_large();
        let token = CountingCancel::new(usize::MAX);
        backend.set_cancel(token.flag());

        let reply = backend.exec_direct(id, 1, CUSTOMER_IDS, &[], 1000);
        assert!(reply.success);
        assert!(reply.result.is_some());
        let page = reply.page.expect("the normal page");
        assert_eq!(page.rows.len(), 2, "the normal two-row page");
        assert!(page.has_more);
        assert!(
            token.observations() >= LARGE_ROWS,
            "the scan ran over every source row"
        );
    }

    #[test]
    fn cancel_leaves_the_prior_statement_state_unchanged() {
        let (mut backend, id) = connected_large();
        backend.set_cancel(CancelFlag::default());
        let first = backend.exec_direct(id, 1, CUSTOMER_IDS, &[], 10);
        assert!(first.success);
        assert_eq!(first.page.expect("page").rows.len(), 2);

        // The cancelled execution would replace the open cursor.
        let token = CountingCancel::new(3);
        backend.set_cancel(token.flag());
        assert_cancelled(&backend.exec_direct(id, 1, CUSTOMER_NAMES, &[], 10));
        assert!(
            token.observations() <= 4,
            "the walk stops within one check interval"
        );

        // The prior cursor is still fetchable from where it stopped.
        backend.set_cancel(CancelFlag::default());
        let page = backend.fetch(id, 1, 10).page.expect("the prior cursor");
        assert_eq!(page.rows.len(), 2, "the prior cursor still pages");
        assert!(page.has_more);

        // A cancelled catalog page leaves the same cursor untouched.
        backend.set_cancel(CountingCancel::new(2).flag());
        assert_cancelled(&backend.get_tables(id, 1, &TableFilters::default(), 1000));
        backend.set_cancel(CancelFlag::default());
        let page = backend.fetch(id, 1, 10).page.expect("the prior cursor");
        assert_eq!(page.rows.len(), 2, "the prior cursor still pages");
        assert!(page.has_more);

        // A cancelled execute keeps the prepared text, so a later execute works.
        let (mut backend, id) = connected_large();
        assert!(backend.prepare(id, 1, CUSTOMER_IDS).success);
        backend.set_cancel(CountingCancel::new(3).flag());
        assert_cancelled(&backend.execute(id, 1, &[], 10));
        backend.set_cancel(CancelFlag::default());
        assert!(backend.execute(id, 1, &[], 10).success);
    }
}
