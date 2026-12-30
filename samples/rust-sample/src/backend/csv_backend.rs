//! The reduced CSV starter backend: the `customer_types` and `longvarchar_20kb`
//! fixture queries and `HYC00` for every other data operation (ADR 0015
//! decision 6).

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use flex_odbc_proto::{
    AttributeResponse, AuthConfigRequest, AuthConfigResponse, AuthMaterial, BulkRequest,
    CertificateStore, ConnectRequest, DescribeParamRequest, DescribeParamResponse,
    DisconnectRequest, ExecDirectRequest, ExecuteRequest, FetchRequest, FreeConnectRequest,
    FreeCursorRequest, FreeStmtRequest, GetAttributeRequest, GetColumnPrivilegesRequest,
    GetColumnsRequest, GetForeignKeysRequest, GetInfoRequest, GetInfoResponse,
    GetPrimaryKeysRequest, GetProcedureColumnsRequest, GetProceduresRequest,
    GetSpecialColumnsRequest, GetStatisticsRequest, GetTablePrivilegesRequest, GetTablesRequest,
    GetTypeInfoRequest, MoreResultsRequest, OAuth2Auth, OperationResponse, PrepareRequest,
    RefreshAuthRequest, RefreshAuthResponse, SetAttributeRequest, SetEnvAttrRequest, SetPosRequest,
    auth_material, certificate_auth,
};
use flex_odbc_server::{
    AttributeBackend, AuthConfigBackend, AuthRefreshBackend, BulkBackend, CancelToken,
    CatalogBackend, ConnectionBackend, EnvironmentBackend, InfoBackend, SetPosBackend,
    StatementBackend, TypeInfoBackend,
};

use crate::data::CsvDataSource;
use crate::model::{
    CancelFlag, ColumnSpec, DataPage, QueryNormalizer, ResultSchema, RowCursor, SampleData,
    marker_positions,
};
use crate::view::{ResponseFactory, ResultProjection};

use super::customer_snapshot::{self, BaseRow, SnapshotRows};
use super::customer_types_provider::CustomerTypesPageProvider;
use super::held_token::HeldToken;
use super::longvarchar_20kb_provider::LongVarchar20KbPageProvider;
use super::type_info::{TypeInfoPageProvider, filtered_type_info, type_info_schema};

const SQL_ATTR_ODBC_VERSION: i32 = 200;

/// The all-types fixture query the starter implements.
pub const CUSTOMER_TYPES_SQL: &str = "select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id";

/// The 20 KB LONGVARCHAR fixture query, folded by `QueryNormalizer`.
pub const LONGVARCHAR_20KB_SQL: &str = "select long_text from longvarchar_fixture";

/// The diagnostic every unimplemented data operation carries.
const STARTER_GAP: &str =
    "the Rust starter sample implements only the customer_types and longvarchar_20kb queries";

/// A CSV-backed starter backend with an in-memory connection table.
#[derive(Debug)]
pub struct CsvBackend {
    next_connection_id: u64,
    connections: HashMap<u64, bool>,
    data: Arc<SampleData>,
    /// The CSV sample's base table, shared by statements for re-execute
    /// visibility.
    base_rows: Vec<BaseRow>,
    cursors: HashMap<(u64, u64), RowCursor>,
    /// The static snapshot shared between a statement's cursor and its
    /// `SQLSetPos`/`SQLBulkOperations` mutations.
    snapshots: HashMap<(u64, u64), Arc<Mutex<SnapshotRows>>>,
    /// The `?` marker count recorded by `prepare` for each statement.
    prepared_markers: HashMap<(u64, u64), usize>,
    /// The access token held per open connection after a refresh.
    tokens: HashMap<u64, HeldToken>,
    /// The `allow_ui` value each connection acknowledged from an integrated
    /// marker. The starter records it and runs no SSPI exchange.
    integrated_allow_ui: HashMap<u64, bool>,
    /// The certificate source kind each connection acknowledged (`store` or
    /// `file`). The starter records it and loads no real certificate.
    certificate_source: HashMap<u64, &'static str>,
    /// The effective ODBC version family (`2` for `SQL_OV_ODBC2`, otherwise
    /// `3`, the host default). `get_type_info` uses it to pick the datetime
    /// code family (ADR 0026 decision 4).
    odbc_version: i32,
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
        let base_rows = customer_snapshot::base_rows(&data);
        Self {
            next_connection_id: 1,
            connections: HashMap::new(),
            data: Arc::new(data),
            base_rows,
            cursors: HashMap::new(),
            snapshots: HashMap::new(),
            prepared_markers: HashMap::new(),
            tokens: HashMap::new(),
            integrated_allow_ui: HashMap::new(),
            certificate_source: HashMap::new(),
            odbc_version: 3,
        }
    }

    /// The `allow_ui` value recorded for a connection's integrated marker.
    pub fn integrated_allow_ui(&self, connection_id: u64) -> Option<bool> {
        self.integrated_allow_ui.get(&connection_id).copied()
    }

    /// The certificate source kind recorded for a connection's marker.
    pub fn certificate_source(&self, connection_id: u64) -> Option<&'static str> {
        self.certificate_source.get(&connection_id).copied()
    }

    fn is_connected(&self, connection_id: u64) -> bool {
        self.connections.get(&connection_id) == Some(&true)
    }

    /// Release every per-connection cursor except those of an open connection.
    fn retain_connection_cursors(&mut self, connection_id: u64) {
        self.cursors
            .retain(|(cursor_connection, _), _| *cursor_connection != connection_id);
        self.snapshots
            .retain(|(snapshot_connection, _), _| *snapshot_connection != connection_id);
    }
}

/// An unimplemented data operation: `SQL_ERROR`/`HYC00` with a diagnostic,
/// never `IM001` (the Driver Manager's classification) and never `HY000`.
fn starter_gap(feature: &str) -> OperationResponse {
    ResponseFactory::failure("HYC00", &format!("{STARTER_GAP}: {feature}"))
}

/// The `customer_types` query's ordered columns.
fn customer_types_schema() -> ResultSchema {
    ResultSchema::new(vec![
        ColumnSpec::new("customer_id", 4, 10, 0, false),
        ColumnSpec::new("name", -9, 64, 0, false),
        ColumnSpec::new("country", 12, 2, 0, false),
        ColumnSpec::new("created_at", 93, 23, 3, false),
        ColumnSpec::new("credit_limit", 3, 10, 2, false),
        ColumnSpec::new("active", -7, 1, 0, false),
        ColumnSpec::new("rating", 6, 53, 0, false),
    ])
}

/// The `longvarchar_20kb` query's one ordered column.
fn longvarchar_20kb_schema() -> ResultSchema {
    ResultSchema::new(vec![ColumnSpec::new(
        "long_text",
        -1,
        2_147_483_647,
        0,
        true,
    )])
}

/// Whether the text names the all-types fixture query. Whitespace and casing do
/// not distinguish two spellings of the same fixture query.
fn is_customer_types(query: &str) -> bool {
    QueryNormalizer::normalize(query) == CUSTOMER_TYPES_SQL
}

/// Whether the text names the 20 KB LONGVARCHAR fixture query.
fn is_longvarchar_20kb(query: &str) -> bool {
    QueryNormalizer::normalize(query) == LONGVARCHAR_20KB_SQL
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
        // The marker is routed only: the CSV sample opens no store or file.
        auth_material::Kind::Certificate(certificate) => match &certificate.source {
            Some(certificate_auth::Source::Store(store)) => {
                if !matches!(
                    CertificateStore::try_from(store.store),
                    Ok(CertificateStore::Unspecified
                        | CertificateStore::CurrentUser
                        | CertificateStore::LocalMachine)
                ) {
                    return Err("StoreCertificate.store is not a known value".to_owned());
                }
                Ok(())
            }
            Some(certificate_auth::Source::File(file)) => {
                if file.certificate_file.is_empty() {
                    return Err("FileCertificate.certificate_file is empty".to_owned());
                }
                Ok(())
            }
            None => Err("CertificateAuth carries no source".to_owned()),
        },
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

impl EnvironmentBackend for CsvBackend {
    fn alloc_env(&mut self) -> OperationResponse {
        ResponseFactory::success(0)
    }

    fn free_env(&mut self) {
        self.cursors.clear();
        self.snapshots.clear();
        self.tokens.clear();
    }

    fn set_env_attr(&mut self, request: SetEnvAttrRequest) -> OperationResponse {
        if request.attribute != SQL_ATTR_ODBC_VERSION {
            return ResponseFactory::failure("HY092", "unsupported environment attribute");
        }
        if request.value != 2 && request.value != 3 {
            return ResponseFactory::failure("HY024", "invalid SQL_ATTR_ODBC_VERSION value");
        }
        self.odbc_version = if request.value == 2 { 2 } else { 3 };
        ResponseFactory::success(0)
    }
}

impl ConnectionBackend for CsvBackend {
    fn alloc_connect(&mut self) -> OperationResponse {
        let connection_id = self.next_connection_id;
        self.next_connection_id += 1;
        self.connections.insert(connection_id, false);
        ResponseFactory::success(connection_id)
    }

    fn connect(&mut self, request: ConnectRequest) -> OperationResponse {
        let connection_id = request.connection_id;
        if !self.connections.contains_key(&connection_id) {
            return ResponseFactory::failure("HY000", "unknown connection id");
        }
        if let Some(material) = request.auth.as_ref() {
            if let Err(message) = validate_material(material) {
                return ResponseFactory::failure("HY000", &message);
            }
            match material.kind.as_ref() {
                Some(
                    auth_material::Kind::Anonymous(_)
                    | auth_material::Kind::Basic(_)
                    | auth_material::Kind::Integrated(_)
                    | auth_material::Kind::Certificate(_),
                ) => {}
                _ => {
                    return ResponseFactory::failure(
                        "28000",
                        "the sample accepts only anonymous, Basic, integrated, or certificate authentication",
                    );
                }
            }
            if let Some(auth_material::Kind::Integrated(integrated)) = material.kind.as_ref() {
                // Recorded only: the CSV sample never prompts or runs SSPI.
                self.integrated_allow_ui
                    .insert(connection_id, integrated.allow_ui);
            }
            if let Some(auth_material::Kind::Certificate(certificate)) = material.kind.as_ref() {
                // Recorded only: the CSV sample loads no real certificate.
                let source = match certificate.source {
                    Some(certificate_auth::Source::Store(_)) => "store",
                    Some(certificate_auth::Source::File(_)) => "file",
                    None => return ResponseFactory::failure("HY000", "no certificate source"),
                };
                self.certificate_source.insert(connection_id, source);
            }
            self.connections.insert(connection_id, true);
            return ResponseFactory::success(connection_id);
        }
        if request.connection_string.trim().is_empty() {
            return ResponseFactory::failure("08001", "the connection string is empty");
        }
        // Makes the failure path easy to exercise end to end.
        if request.connection_string.contains("FAIL") {
            return ResponseFactory::failure(
                "28000",
                "the CSV backend rejects connection strings containing FAIL",
            );
        }
        self.connections.insert(connection_id, true);
        ResponseFactory::success(connection_id)
    }

    fn disconnect(&mut self, request: DisconnectRequest) -> OperationResponse {
        let connection_id = request.connection_id;
        match self.connections.get_mut(&connection_id) {
            Some(connected) if *connected => {
                *connected = false;
                self.retain_connection_cursors(connection_id);
                self.prepared_markers
                    .retain(|(prepared_connection, _), _| *prepared_connection != connection_id);
                self.tokens.remove(&connection_id);
                self.integrated_allow_ui.remove(&connection_id);
                self.certificate_source.remove(&connection_id);
                ResponseFactory::success(connection_id)
            }
            _ => ResponseFactory::failure("08003", "connection not open"),
        }
    }

    fn free_connect(&mut self, request: FreeConnectRequest) -> OperationResponse {
        let connection_id = request.connection_id;
        self.connections.remove(&connection_id);
        self.retain_connection_cursors(connection_id);
        self.prepared_markers
            .retain(|(prepared_connection, _), _| *prepared_connection != connection_id);
        self.tokens.remove(&connection_id);
        self.integrated_allow_ui.remove(&connection_id);
        self.certificate_source.remove(&connection_id);
        ResponseFactory::success(connection_id)
    }

    fn connected_count(&self) -> usize {
        self.connections
            .values()
            .filter(|connected| **connected)
            .count()
    }
}

impl AuthRefreshBackend for CsvBackend {
    fn refresh_auth(&mut self, request: RefreshAuthRequest) -> RefreshAuthResponse {
        let connection_id = request.connection_id;
        if !self.is_connected(connection_id) {
            return ResponseFactory::refresh_auth_failure("08003", "connection not open");
        }
        let Some(auth) = request.auth.as_ref() else {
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
}

impl AuthConfigBackend for CsvBackend {
    fn auth_config(&mut self, _request: AuthConfigRequest) -> AuthConfigResponse {
        ResponseFactory::auth_config()
    }
}

impl StatementBackend for CsvBackend {
    fn prepare(&mut self, request: PrepareRequest, _cancel: &CancelToken) -> OperationResponse {
        let connection_id = request.connection_id;
        if !self.is_connected(connection_id) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        // Preparation succeeds for any text; the lifecycle tier probes it and
        // `describe_param` reports the recorded markers.
        self.prepared_markers.insert(
            (connection_id, request.statement_id),
            marker_positions(&request.query).len(),
        );
        ResponseFactory::success(connection_id)
    }

    fn describe_param(&mut self, request: DescribeParamRequest) -> DescribeParamResponse {
        let connection_id = request.connection_id;
        if !self.is_connected(connection_id) {
            return ResponseFactory::describe_param_failure("08003", "connection not open");
        }
        let Some(markers) = self
            .prepared_markers
            .get(&(connection_id, request.statement_id))
        else {
            return ResponseFactory::describe_param_failure("HY010", "statement is not prepared");
        };
        if request.parameter_number == 0 || request.parameter_number as usize > *markers {
            return ResponseFactory::describe_param_failure("07009", "invalid parameter number");
        }
        // The fixture database has no parameter metadata, so report the same
        // deterministic shape as the mock: VARCHAR(10 * n), nullable.
        ResponseFactory::describe_param_metadata(12, 10 * u64::from(request.parameter_number), 0, 1)
    }

    fn exec_direct(
        &mut self,
        request: ExecDirectRequest,
        cancel: &CancelToken,
    ) -> OperationResponse {
        let cancel = CancelFlag::new(Arc::new(cancel.clone()));
        self.exec_direct_cancellable(&request, &cancel)
    }

    fn execute(&mut self, request: ExecuteRequest, _cancel: &CancelToken) -> OperationResponse {
        if !self.is_connected(request.connection_id) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        // The reduced starter never executes prepared text; the lifecycle never
        // probes execute.
        starter_gap("SQLExecute")
    }

    fn fetch(&mut self, request: FetchRequest, cancel: &CancelToken) -> OperationResponse {
        let cancel = CancelFlag::new(Arc::new(cancel.clone()));
        self.fetch_cancellable(request, &cancel)
    }

    fn more_results(
        &mut self,
        request: MoreResultsRequest,
        _cancel: &CancelToken,
    ) -> OperationResponse {
        let connection_id = request.connection_id;
        if !self.is_connected(connection_id) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        // No statement is a batch: an exhausted batch is SQL_NO_DATA and
        // releases the statement's cursor.
        self.cursors.remove(&(connection_id, request.statement_id));
        self.snapshots
            .remove(&(connection_id, request.statement_id));
        ResponseFactory::no_data(connection_id)
    }

    fn free_cursor(&mut self, request: FreeCursorRequest) -> OperationResponse {
        let connection_id = request.connection_id;
        // A cursor close discards the cursor but is cleanup, not an optional
        // feature; the host's close path sends it.
        self.cursors.remove(&(connection_id, request.statement_id));
        self.snapshots
            .remove(&(connection_id, request.statement_id));
        ResponseFactory::success(connection_id)
    }

    fn free_stmt(&mut self, request: FreeStmtRequest) -> OperationResponse {
        let connection_id = request.connection_id;
        self.cursors.remove(&(connection_id, request.statement_id));
        self.snapshots
            .remove(&(connection_id, request.statement_id));
        self.prepared_markers
            .remove(&(connection_id, request.statement_id));
        ResponseFactory::success(connection_id)
    }
}

impl CatalogBackend for CsvBackend {
    fn get_tables(
        &mut self,
        request: GetTablesRequest,
        _cancel: &CancelToken,
    ) -> OperationResponse {
        self.catalog_gap(request.connection_id, "SQLTables")
    }

    fn get_columns(
        &mut self,
        request: GetColumnsRequest,
        _cancel: &CancelToken,
    ) -> OperationResponse {
        self.catalog_gap(request.connection_id, "SQLColumns")
    }

    fn get_primary_keys(
        &mut self,
        request: GetPrimaryKeysRequest,
        _cancel: &CancelToken,
    ) -> OperationResponse {
        self.catalog_gap(request.connection_id, "SQLPrimaryKeys")
    }

    fn get_foreign_keys(
        &mut self,
        request: GetForeignKeysRequest,
        _cancel: &CancelToken,
    ) -> OperationResponse {
        self.catalog_gap(request.connection_id, "SQLForeignKeys")
    }

    fn get_statistics(
        &mut self,
        request: GetStatisticsRequest,
        _cancel: &CancelToken,
    ) -> OperationResponse {
        self.catalog_gap(request.connection_id, "SQLStatistics")
    }

    fn get_procedures(
        &mut self,
        request: GetProceduresRequest,
        _cancel: &CancelToken,
    ) -> OperationResponse {
        self.catalog_gap(request.connection_id, "SQLProcedures")
    }

    fn get_procedure_columns(
        &mut self,
        request: GetProcedureColumnsRequest,
        _cancel: &CancelToken,
    ) -> OperationResponse {
        self.catalog_gap(request.connection_id, "SQLProcedureColumns")
    }

    fn get_table_privileges(
        &mut self,
        request: GetTablePrivilegesRequest,
        _cancel: &CancelToken,
    ) -> OperationResponse {
        self.catalog_gap(request.connection_id, "SQLTablePrivileges")
    }

    fn get_column_privileges(
        &mut self,
        request: GetColumnPrivilegesRequest,
        _cancel: &CancelToken,
    ) -> OperationResponse {
        self.catalog_gap(request.connection_id, "SQLColumnPrivileges")
    }

    fn get_special_columns(
        &mut self,
        request: GetSpecialColumnsRequest,
        _cancel: &CancelToken,
    ) -> OperationResponse {
        self.catalog_gap(request.connection_id, "SQLSpecialColumns")
    }
}

impl AttributeBackend for CsvBackend {
    fn set_statement_attribute(&mut self, request: SetAttributeRequest) -> AttributeResponse {
        if !self.is_connected(request.connection_id) {
            return ResponseFactory::attribute_failure("08003", "connection not open");
        }
        ResponseFactory::attribute_failure("HYC00", STARTER_GAP)
    }

    fn get_statement_attribute(&mut self, request: GetAttributeRequest) -> AttributeResponse {
        if !self.is_connected(request.connection_id) {
            return ResponseFactory::attribute_failure("08003", "connection not open");
        }
        ResponseFactory::attribute_failure("HYC00", STARTER_GAP)
    }

    fn set_connection_attribute(&mut self, request: SetAttributeRequest) -> AttributeResponse {
        if !self.is_connected(request.connection_id) {
            return ResponseFactory::attribute_failure("08003", "connection not open");
        }
        ResponseFactory::attribute_failure("HYC00", STARTER_GAP)
    }

    fn get_connection_attribute(&mut self, request: GetAttributeRequest) -> AttributeResponse {
        if !self.is_connected(request.connection_id) {
            return ResponseFactory::attribute_failure("08003", "connection not open");
        }
        ResponseFactory::attribute_failure("HYC00", STARTER_GAP)
    }
}

impl InfoBackend for CsvBackend {
    fn get_info(&mut self, request: GetInfoRequest) -> GetInfoResponse {
        if !self.is_connected(request.connection_id) {
            return ResponseFactory::info_failure("08003", "connection not open");
        }
        match request.info_type {
            17 => ResponseFactory::info_text("flex-odbc CSV sample"),
            18 => ResponseFactory::info_text("0.1.0"),
            _ => ResponseFactory::info_failure("HYC00", "unsupported information type"),
        }
    }
}

impl TypeInfoBackend for CsvBackend {
    fn get_type_info(
        &mut self,
        request: GetTypeInfoRequest,
        cancel: &CancelToken,
    ) -> OperationResponse {
        let cancel = CancelFlag::new(Arc::new(cancel.clone()));
        self.get_type_info_cancellable(request, &cancel)
    }
}

impl SetPosBackend for CsvBackend {
    fn set_pos(&mut self, request: SetPosRequest) -> OperationResponse {
        match self.connections.get(&request.connection_id) {
            None => return ResponseFactory::failure("HY000", "unknown connection id"),
            Some(false) => return ResponseFactory::failure("08003", "connection not open"),
            Some(true) => {}
        }
        let Some(shared) = self
            .snapshots
            .get(&(request.connection_id, request.statement_id))
            .cloned()
        else {
            return ResponseFactory::failure("HY010", "statement has no static snapshot");
        };
        customer_snapshot::set_pos(&mut self.base_rows, &shared, &request)
    }
}

impl BulkBackend for CsvBackend {
    fn bulk(&mut self, request: BulkRequest) -> OperationResponse {
        match self.connections.get(&request.connection_id) {
            None => return ResponseFactory::failure("HY000", "unknown connection id"),
            Some(false) => return ResponseFactory::failure("08003", "connection not open"),
            Some(true) => {}
        }
        let Some(shared) = self
            .snapshots
            .get(&(request.connection_id, request.statement_id))
            .cloned()
        else {
            return ResponseFactory::failure("HY010", "statement has no static snapshot");
        };
        customer_snapshot::bulk(&mut self.base_rows, &shared, &request)
    }
}

impl CsvBackend {
    fn exec_direct_cancellable(
        &mut self,
        request: &ExecDirectRequest,
        cancel: &CancelFlag,
    ) -> OperationResponse {
        let connection_id = request.connection_id;
        let statement_id = request.statement_id;
        if !self.is_connected(connection_id) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        // A new execution replaces the statement's cursor and snapshot,
        // including when the text is not one of the implemented queries.
        self.cursors.remove(&(connection_id, statement_id));
        self.snapshots.remove(&(connection_id, statement_id));
        let (schema, provider, snapshot): (
            ResultSchema,
            Box<dyn crate::model::PageProvider>,
            Option<Arc<Mutex<SnapshotRows>>>,
        ) = if is_customer_types(&request.query) {
            if request.static_cursor {
                let limit = usize::try_from(request.row_limit).unwrap_or(usize::MAX);
                let width = customer_types_schema().columns.len();
                let shared = customer_snapshot::new_snapshot(&self.base_rows, limit, width);
                (
                    customer_types_schema(),
                    Box::new(customer_snapshot::provider(Arc::clone(&shared))),
                    Some(shared),
                )
            } else {
                (
                    customer_types_schema(),
                    Box::new(CustomerTypesPageProvider::new(Arc::clone(&self.data))),
                    None,
                )
            }
        } else if is_longvarchar_20kb(&request.query) {
            (
                longvarchar_20kb_schema(),
                Box::new(LongVarchar20KbPageProvider::new()),
                None,
            )
        } else {
            return starter_gap("this statement");
        };
        // Build the page before committing the cursor, so a cancel leaves the
        // prior state untouched.
        let mut cursor = RowCursor::new(provider);
        if request.static_cursor && request.row_limit > 0 {
            cursor.truncate(usize::try_from(request.row_limit).unwrap_or(usize::MAX));
        }
        let total = cursor.row_count() as u64;
        let row_len = ResultProjection::row_encoded_len;
        let page = if request.static_cursor {
            cursor.try_take_static_page(
                request.max_rows,
                request.max_bytes,
                0,
                total,
                &row_len,
                cancel,
            )
        } else {
            cursor.try_take_page(request.max_rows, request.max_bytes, &row_len, cancel)
        };
        let Some(page) = page else {
            return ResponseFactory::cancelled();
        };
        self.cursors.insert((connection_id, statement_id), cursor);
        if let Some(shared) = snapshot {
            self.snapshots.insert((connection_id, statement_id), shared);
        }
        ResponseFactory::success_with_result(
            connection_id,
            ResultProjection::result(&schema),
            ResultProjection::page(&page),
        )
    }

    fn fetch_cancellable(
        &mut self,
        request: FetchRequest,
        cancel: &CancelFlag,
    ) -> OperationResponse {
        let connection_id = request.connection_id;
        let statement_id = request.statement_id;
        if !self.is_connected(connection_id) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        let Some(cursor) = self.cursors.get_mut(&(connection_id, statement_id)) else {
            return starter_gap("SQLFetch without an open cursor");
        };
        if request.bookmark != 0 && request.bookmark > cursor.row_count() as u64 {
            // The native error mirrors the SQLSTATE's numeric part, and the
            // record names the row the invalid bookmark targeted.
            return ResponseFactory::failure_with_record(
                "HY111",
                "invalid bookmark value",
                111,
                request.bookmark as i64,
                0,
                "",
            );
        }
        let total = cursor.row_count() as u64;
        let row_len = ResultProjection::row_encoded_len;
        let page = if request.bookmark != 0 {
            let target = i64::try_from(request.bookmark)
                .unwrap_or(i64::MAX)
                .saturating_add(request.bookmark_offset);
            if target < 1 {
                Some(DataPage {
                    first_row: 0,
                    row_count: total,
                    ..Default::default()
                })
            } else if target > total as i64 {
                Some(DataPage {
                    first_row: target as u64,
                    row_count: total,
                    ..Default::default()
                })
            } else {
                cursor.try_take_static_page(
                    request.max_rows,
                    request.max_bytes,
                    target as u64,
                    total,
                    &row_len,
                    cancel,
                )
            }
        } else if request.start_row > 0 || cursor.is_static() {
            cursor.try_take_static_page(
                request.max_rows,
                request.max_bytes,
                request.start_row,
                total,
                &row_len,
                cancel,
            )
        } else {
            cursor.try_take_page(request.max_rows, request.max_bytes, &row_len, cancel)
        };
        let Some(page) = page else {
            return ResponseFactory::cancelled();
        };
        ResponseFactory::success_with_page(connection_id, ResultProjection::page(&page))
    }

    fn get_type_info_cancellable(
        &mut self,
        request: GetTypeInfoRequest,
        cancel: &CancelFlag,
    ) -> OperationResponse {
        let connection_id = request.connection_id;
        let statement_id = request.statement_id;
        if !self.is_connected(connection_id) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        let rows = match filtered_type_info(request.data_type, self.odbc_version) {
            Ok(rows) => rows,
            Err(()) => return ResponseFactory::failure("HY004", "Invalid SQL data type"),
        };
        let total = rows.len() as u64;
        let mut cursor = RowCursor::new(Box::new(TypeInfoPageProvider::new(rows)));
        let row_len = ResultProjection::row_encoded_len;
        let page = cursor.try_take_static_page(
            request.max_rows,
            request.max_bytes,
            0,
            total,
            &row_len,
            cancel,
        );
        let Some(page) = page else {
            return ResponseFactory::cancelled();
        };
        self.cursors.insert((connection_id, statement_id), cursor);
        self.snapshots.remove(&(connection_id, statement_id));
        self.prepared_markers.remove(&(connection_id, statement_id));
        ResponseFactory::success_with_result(
            connection_id,
            ResultProjection::result(&type_info_schema()),
            ResultProjection::page(&page),
        )
    }

    /// The catalog calls share one connection gate and one gap diagnostic.
    fn catalog_gap(&self, connection_id: u64, feature: &str) -> OperationResponse {
        if !self.is_connected(connection_id) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        starter_gap(feature)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use flex_odbc_proto::{
        AuthMaterial, Cell, ConnectRequest, DescribeParamRequest, DisconnectRequest,
        ExecDirectRequest, FetchRequest, FreeConnectRequest, FreeCursorRequest, FreeStmtRequest,
        GetAttributeRequest, GetColumnPrivilegesRequest, GetColumnsRequest, GetForeignKeysRequest,
        GetInfoRequest, GetPrimaryKeysRequest, GetProcedureColumnsRequest, GetProceduresRequest,
        GetSpecialColumnsRequest, GetStatisticsRequest, GetTablePrivilegesRequest,
        GetTablesRequest, GetTypeInfoRequest, MoreResultsRequest, OAuth2Auth, OperationResponse,
        OperationStatus, Page, PrepareRequest, RefreshAuthRequest, SetAttributeRequest,
        SetEnvAttrRequest, SetPosOperation, SetPosRequest, get_info_response,
        set_attribute_request, value,
    };
    use flex_odbc_server::{
        AttributeBackend, AuthRefreshBackend, BulkBackend, CancelToken, CatalogBackend,
        ConnectionBackend, EnvironmentBackend, InfoBackend, SetPosBackend, StatementBackend,
        TypeInfoBackend,
    };

    use super::{CUSTOMER_TYPES_SQL, CsvBackend, LONGVARCHAR_20KB_SQL, SQL_ATTR_ODBC_VERSION};
    use crate::model::{
        CancelCheck, CancelFlag, Customer, Decimal, PageProvider, SampleData, Timestamp,
    };
    use crate::test_support::{backend, connected};

    fn direct(id: u64, statement: u64, query: &str) -> ExecDirectRequest {
        ExecDirectRequest {
            connection_id: id,
            statement_id: statement,
            query: query.to_owned(),
            ..ExecDirectRequest::default()
        }
    }

    fn fetch_request(id: u64, statement: u64) -> FetchRequest {
        FetchRequest {
            connection_id: id,
            statement_id: statement,
            ..FetchRequest::default()
        }
    }

    fn prepare_request(id: u64, statement: u64, query: &str) -> PrepareRequest {
        PrepareRequest {
            connection_id: id,
            statement_id: statement,
            query: query.to_owned(),
        }
    }

    fn describe_request(id: u64, statement: u64, parameter_number: u32) -> DescribeParamRequest {
        DescribeParamRequest {
            connection_id: id,
            statement_id: statement,
            parameter_number,
        }
    }

    fn connect_request(
        id: u64,
        connection_string: &str,
        auth: Option<AuthMaterial>,
    ) -> ConnectRequest {
        ConnectRequest {
            connection_string: connection_string.to_owned(),
            connection_id: id,
            auth,
        }
    }

    fn run_exec_direct(backend: &mut CsvBackend, request: ExecDirectRequest) -> OperationResponse {
        StatementBackend::exec_direct(backend, request, &CancelToken::default())
    }

    fn run_fetch(backend: &mut CsvBackend, request: FetchRequest) -> OperationResponse {
        StatementBackend::fetch(backend, request, &CancelToken::default())
    }

    fn run_prepare(backend: &mut CsvBackend, request: PrepareRequest) -> OperationResponse {
        StatementBackend::prepare(backend, request, &CancelToken::default())
    }

    fn run_describe_param(
        backend: &mut CsvBackend,
        request: DescribeParamRequest,
    ) -> flex_odbc_proto::DescribeParamResponse {
        StatementBackend::describe_param(backend, request)
    }

    fn run_more_results(
        backend: &mut CsvBackend,
        request: MoreResultsRequest,
    ) -> OperationResponse {
        StatementBackend::more_results(backend, request, &CancelToken::default())
    }

    fn run_refresh_auth(
        backend: &mut CsvBackend,
        connection_id: u64,
        auth: Option<&OAuth2Auth>,
    ) -> flex_odbc_proto::RefreshAuthResponse {
        AuthRefreshBackend::refresh_auth(
            backend,
            RefreshAuthRequest {
                connection_id,
                auth: auth.cloned(),
            },
        )
    }

    fn run_get_type_info(
        backend: &mut CsvBackend,
        request: GetTypeInfoRequest,
    ) -> OperationResponse {
        TypeInfoBackend::get_type_info(backend, request, &CancelToken::default())
    }

    fn type_info_request(
        id: u64,
        statement: u64,
        data_type: i32,
        max_rows: u32,
    ) -> GetTypeInfoRequest {
        GetTypeInfoRequest {
            connection_id: id,
            statement_id: statement,
            data_type,
            max_rows,
            ..GetTypeInfoRequest::default()
        }
    }

    fn cell_kind(cell: &Cell) -> value::Kind {
        cell.value
            .as_ref()
            .expect("a non-NULL cell has a value")
            .kind
            .clone()
            .expect("a value has a kind")
    }

    fn text_cell(cell: &Cell) -> &str {
        match cell.value.as_ref().and_then(|value| value.kind.as_ref()) {
            Some(value::Kind::Text(text)) => text.as_str(),
            other => panic!("expected a text cell, got {other:?}"),
        }
    }

    #[test]
    fn customer_types_result_matches_the_query_baseline() {
        let (mut backend, id) = connected();
        let reply = run_exec_direct(&mut backend, direct(id, 1, CUSTOMER_TYPES_SQL));
        assert!(reply.success, "{}", reply.error_message);

        let result = reply.result.expect("result metadata");
        let columns: Vec<_> = result
            .columns
            .iter()
            .map(|column| {
                (
                    column.name.as_str(),
                    column.type_code,
                    column.column_size,
                    column.decimal_digits,
                    column.nullable,
                )
            })
            .collect();
        assert_eq!(
            columns,
            vec![
                ("customer_id", 4, 10, 0, false),
                ("name", -9, 64, 0, false),
                ("country", 12, 2, 0, false),
                ("created_at", 93, 23, 3, false),
                ("credit_limit", 3, 10, 2, false),
                ("active", -7, 1, 0, false),
                ("rating", 6, 53, 0, false),
            ]
        );

        let first = reply.page.expect("the first page");
        assert_eq!(first.rows.len(), 2);
        assert!(first.has_more);
        let row = &first.rows[0].cells;
        assert_eq!(cell_kind(&row[0]), value::Kind::Integer(1));
        assert_eq!(text_cell(&row[1]), "Alice");
        assert_eq!(text_cell(&row[2]), "US");
        assert_eq!(
            cell_kind(&row[3]),
            value::Kind::Timestamp(flex_odbc_proto::TimestampValue {
                year: 2023,
                month: 1,
                day: 15,
                hour: 10,
                minute: 30,
                second: 0,
                nanosecond: 0,
            })
        );
        assert_eq!(
            cell_kind(&row[4]),
            value::Kind::DecimalValue(flex_odbc_proto::DecimalValue {
                unscaled: 500_000,
                scale: 2,
                unscaled_be: Vec::new(),
            })
        );
        assert_eq!(cell_kind(&row[5]), value::Kind::Bit(true));
        assert_eq!(cell_kind(&row[6]), value::Kind::DoubleValue(4.5));

        let second = run_fetch(&mut backend, fetch_request(id, 1))
            .page
            .expect("the second page");
        assert_eq!(second.rows.len(), 2);
        assert!(second.has_more);
        let third = run_fetch(&mut backend, fetch_request(id, 1))
            .page
            .expect("the third page");
        assert_eq!(third.rows.len(), 2);
        assert!(!third.has_more);
        let row = &third.rows[1].cells;
        assert_eq!(cell_kind(&row[0]), value::Kind::Integer(6));
        assert_eq!(text_cell(&row[1]), "Frank");
        assert_eq!(text_cell(&row[2]), "US");
        assert_eq!(
            cell_kind(&row[3]),
            value::Kind::Timestamp(flex_odbc_proto::TimestampValue {
                year: 2023,
                month: 6,
                day: 30,
                hour: 23,
                minute: 59,
                second: 59,
                nanosecond: 0,
            })
        );
        assert_eq!(
            cell_kind(&row[4]),
            value::Kind::DecimalValue(flex_odbc_proto::DecimalValue {
                unscaled: 0,
                scale: 2,
                unscaled_be: Vec::new(),
            })
        );
        assert_eq!(cell_kind(&row[5]), value::Kind::Bit(false));
        assert_eq!(cell_kind(&row[6]), value::Kind::DoubleValue(1.0));

        let exhausted = run_fetch(&mut backend, fetch_request(id, 1))
            .page
            .expect("the empty page");
        assert!(exhausted.rows.is_empty());
        assert!(!exhausted.has_more);
    }

    #[test]
    fn longvarchar_20kb_result_matches_the_query_baseline() {
        let (mut backend, id) = connected();
        // The host sends the normalized text; the sample's fold matches it to
        // the catalog key.
        let host_sql = "select long_text from longvarchar_fixture";
        for (statement, text) in [(1, LONGVARCHAR_20KB_SQL), (2, host_sql)] {
            let reply = run_exec_direct(&mut backend, direct(id, statement, text));
            assert!(reply.success, "{}", reply.error_message);

            let result = reply.result.expect("result metadata");
            assert_eq!(result.columns.len(), 1);
            let column = &result.columns[0];
            assert_eq!(
                (
                    column.name.as_str(),
                    column.type_code,
                    column.column_size,
                    column.decimal_digits,
                    column.nullable,
                ),
                ("long_text", -1, 2_147_483_647, 0, true)
            );

            let first = reply.page.expect("the first page");
            assert_eq!(first.rows.len(), 1);
            assert!(!first.has_more);
            let cells = &first.rows[0].cells;
            assert_eq!(cells.len(), 1);
            let text = text_cell(&cells[0]);
            assert_eq!(text.len(), 20_000);
            assert!(text.bytes().all(|byte| byte == b'a'));

            let exhausted = run_fetch(&mut backend, fetch_request(id, statement))
                .page
                .expect("the empty page");
            assert!(exhausted.rows.is_empty());
            assert!(!exhausted.has_more);
        }
    }

    #[test]
    fn longvarchar_20kb_provider_handles_cancel_and_empty_pages() {
        use super::super::longvarchar_20kb_provider::LongVarchar20KbPageProvider;
        let mut provider = LongVarchar20KbPageProvider::new();
        assert_eq!(provider.row_count(), Some(1));

        // A cancel observed before the row is built returns None.
        let cancelled = CountingCancel::new(1).flag();
        assert!(provider.fetch_page(0, 2, &cancelled).is_none());

        // A cancel observed before the page is committed also returns None.
        let late_cancel = CountingCancel::new(2).flag();
        assert!(provider.fetch_page(0, 2, &late_cancel).is_none());

        // start > 0 and size == 0 both build an empty page.
        let never = CancelFlag::default();
        let past_start = provider.fetch_page(1, 2, &never).expect("not cancelled");
        assert!(past_start.rows.is_empty());
        assert!(!past_start.has_more);
        let zero_size = provider.fetch_page(0, 0, &never).expect("not cancelled");
        assert!(zero_size.rows.is_empty());
        assert!(!zero_size.has_more);

        // The first page carries the one 20,000-byte cell.
        let first = provider.fetch_page(0, 2, &never).expect("not cancelled");
        assert_eq!(first.rows.len(), 1);
        assert!(!first.has_more);
    }

    #[test]
    fn longvarchar_20kb_static_cursor_and_prepare() {
        let (mut backend, id) = connected();
        let reply = run_exec_direct(
            &mut backend,
            ExecDirectRequest {
                static_cursor: true,
                ..direct(id, 1, LONGVARCHAR_20KB_SQL)
            },
        );
        assert!(reply.success, "{}", reply.error_message);
        let page = reply.page.expect("the static initial page");
        assert_eq!(page.first_row, 1);
        assert_eq!(page.row_count, 1);
        assert_eq!(page.rows.len(), 1);
        assert!(!page.has_more);

        assert!(run_prepare(&mut backend, prepare_request(id, 2, LONGVARCHAR_20KB_SQL)).success);
        let described = run_describe_param(&mut backend, describe_request(id, 2, 1));
        assert!(!described.success);
        assert_eq!(described.sql_state, "07009");
    }

    #[test]
    fn static_exec_direct_returns_a_static_page() {
        let (mut backend, id) = connected();
        let reply = run_exec_direct(
            &mut backend,
            ExecDirectRequest {
                static_cursor: true,
                ..direct(id, 1, CUSTOMER_TYPES_SQL)
            },
        );
        assert!(reply.success, "{}", reply.error_message);
        let page = reply.page.expect("the static initial page");
        assert_eq!(page.first_row, 1);
        assert_eq!(page.row_count, 6);
        assert_eq!(page.rows.len(), 2);
        assert!(page.has_more);

        let limited = run_exec_direct(
            &mut backend,
            ExecDirectRequest {
                static_cursor: true,
                row_limit: 3,
                ..direct(id, 2, CUSTOMER_TYPES_SQL)
            },
        );
        assert!(limited.success, "{}", limited.error_message);
        let page = limited.page.expect("the limited static page");
        assert_eq!(page.first_row, 1);
        assert_eq!(page.row_count, 3);
        assert_eq!(page.rows.len(), 2);
        assert!(page.has_more);
        let next = run_fetch(&mut backend, fetch_request(id, 2))
            .page
            .expect("the second limited page");
        assert_eq!(next.rows.len(), 1);
        assert!(!next.has_more);
    }

    #[test]
    fn describe_param_excludes_nested_comments_and_quotes() {
        let (mut backend, id) = connected();
        let cases = [
            ("select ? -- and a ?\nfrom t /* ? /* nested ? */ ? */", true),
            ("select 'it''s ?' , \"a\"\"?\" , [a]]?] , ?", true),
            ("select [?]", true),
            ("select /* unterminated ?", false),
        ];
        for (index, (text, has_marker)) in cases.iter().enumerate() {
            let statement = index as u64 + 1;
            assert!(run_prepare(&mut backend, prepare_request(id, statement, text)).success);
            let reply = run_describe_param(&mut backend, describe_request(id, statement, 1));
            assert_eq!(reply.success, *has_marker, "{text}");
            if !has_marker {
                assert_eq!(reply.sql_state, "07009", "{text}");
            }
        }
    }

    #[test]
    fn exec_direct_unknown_query_is_hyc00() {
        let (mut backend, id) = connected();
        let reply = run_exec_direct(&mut backend, direct(id, 1, "select * from nowhere"));
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HYC00");
        assert!(!reply.error_message.is_empty());
        assert_ne!(reply.sql_state, "IM001");
        assert_ne!(reply.sql_state, "HY000");
    }

    #[test]
    fn exec_direct_matches_only_the_normalized_catalog() {
        let (mut backend, id) = connected();
        let reply = run_exec_direct(&mut backend, direct(id, 1, CUSTOMER_TYPES_SQL));
        assert!(reply.success, "{}", reply.error_message);
        let result = reply.result.expect("result metadata");
        assert_eq!(result.columns.len(), 7);
        let page = reply.page.expect("the first page");
        assert_eq!(page.rows.len(), 2);
        assert!(page.has_more);

        // T-SQL-only spellings reach the backend normalized and match no
        // catalog key: there are two normalized keys and no raw fallback.
        let raw_variants = [
            "select top 6 customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id",
            "select [customer_id], name, country, created_at, credit_limit, active, rating from customers order by customer_id",
            "select convert(name, SQL_VARCHAR) from customers order by customer_id",
        ];
        for (index, text) in raw_variants.iter().enumerate() {
            let statement = index as u64 + 2;
            let reply = run_exec_direct(&mut backend, direct(id, statement, text));
            assert!(!reply.success, "{text}");
            assert_eq!(reply.sql_state, "HYC00", "{text}");
            assert!(!reply.error_message.is_empty(), "{text}");
            assert_ne!(reply.sql_state, "IM001", "{text}");
            assert_ne!(reply.sql_state, "HY000", "{text}");
        }
    }

    #[test]
    fn prepare_and_describe_param_report_markers() {
        let (mut backend, id) = connected();
        let marker_query = "select customer_id from customers where customer_id = ? and name = ?";
        assert!(run_prepare(&mut backend, prepare_request(id, 1, marker_query)).success);
        assert!(
            run_prepare(
                &mut backend,
                prepare_request(id, 2, "select * from nowhere")
            )
            .success
        );

        let first = run_describe_param(&mut backend, describe_request(id, 1, 1));
        assert!(first.success, "{}", first.error_message);
        let parameter = first.parameter.expect("the first marker's record");
        // VARCHAR(10 * n), zero decimals, SQL_NULLABLE.
        assert_eq!(
            (
                parameter.data_type,
                parameter.column_size,
                parameter.decimal_digits,
                parameter.nullable
            ),
            (12, 10, 0, 1)
        );
        let second = run_describe_param(&mut backend, describe_request(id, 1, 2));
        assert!(second.success, "{}", second.error_message);
        assert_eq!(second.parameter.expect("the second record").column_size, 20);

        for number in [0, 3] {
            let past = run_describe_param(&mut backend, describe_request(id, 1, number));
            assert!(!past.success, "parameter {number}");
            assert_eq!(past.sql_state, "07009", "parameter {number}");
        }

        // Markerless text prepares, but has no parameter to describe.
        assert!(run_prepare(&mut backend, prepare_request(id, 3, "select 1")).success);
        let markerless = run_describe_param(&mut backend, describe_request(id, 3, 1));
        assert!(!markerless.success);
        assert_eq!(markerless.sql_state, "07009");

        // Nothing prepared for this statement.
        let unprepared = run_describe_param(&mut backend, describe_request(id, 9, 1));
        assert!(!unprepared.success);
        assert_eq!(unprepared.sql_state, "HY010");
    }

    #[test]
    fn catalog_calls_are_hyc00() {
        let (mut backend, id) = connected();
        let cancel = CancelToken::default();
        let replies = [
            CatalogBackend::get_tables(
                &mut backend,
                GetTablesRequest {
                    connection_id: id,
                    statement_id: 1,
                    ..GetTablesRequest::default()
                },
                &cancel,
            ),
            CatalogBackend::get_columns(
                &mut backend,
                GetColumnsRequest {
                    connection_id: id,
                    statement_id: 1,
                    ..GetColumnsRequest::default()
                },
                &cancel,
            ),
            CatalogBackend::get_primary_keys(
                &mut backend,
                GetPrimaryKeysRequest {
                    connection_id: id,
                    statement_id: 1,
                    ..GetPrimaryKeysRequest::default()
                },
                &cancel,
            ),
            CatalogBackend::get_foreign_keys(
                &mut backend,
                GetForeignKeysRequest {
                    connection_id: id,
                    statement_id: 1,
                    ..GetForeignKeysRequest::default()
                },
                &cancel,
            ),
            CatalogBackend::get_statistics(
                &mut backend,
                GetStatisticsRequest {
                    connection_id: id,
                    statement_id: 1,
                    ..GetStatisticsRequest::default()
                },
                &cancel,
            ),
            CatalogBackend::get_special_columns(
                &mut backend,
                GetSpecialColumnsRequest {
                    connection_id: id,
                    statement_id: 1,
                    ..GetSpecialColumnsRequest::default()
                },
                &cancel,
            ),
            CatalogBackend::get_procedures(
                &mut backend,
                GetProceduresRequest {
                    connection_id: id,
                    statement_id: 1,
                    ..GetProceduresRequest::default()
                },
                &cancel,
            ),
            CatalogBackend::get_procedure_columns(
                &mut backend,
                GetProcedureColumnsRequest {
                    connection_id: id,
                    statement_id: 1,
                    ..GetProcedureColumnsRequest::default()
                },
                &cancel,
            ),
            CatalogBackend::get_table_privileges(
                &mut backend,
                GetTablePrivilegesRequest {
                    connection_id: id,
                    statement_id: 1,
                    ..GetTablePrivilegesRequest::default()
                },
                &cancel,
            ),
            CatalogBackend::get_column_privileges(
                &mut backend,
                GetColumnPrivilegesRequest {
                    connection_id: id,
                    statement_id: 1,
                    ..GetColumnPrivilegesRequest::default()
                },
                &cancel,
            ),
        ];
        for (index, reply) in replies.iter().enumerate() {
            assert!(!reply.success, "catalog call {index}");
            assert_eq!(reply.sql_state, "HYC00", "catalog call {index}");
            assert!(!reply.error_message.is_empty(), "catalog call {index}");
        }
    }

    #[test]
    fn forwarded_attributes_are_hyc00() {
        let (mut backend, id) = connected();
        let value = Some(set_attribute_request::Value::Integer(1));
        for attribute in [2, 109, 9999] {
            let reply = AttributeBackend::set_statement_attribute(
                &mut backend,
                SetAttributeRequest {
                    connection_id: id,
                    statement_id: 1,
                    attribute,
                    value: value.clone(),
                    ..SetAttributeRequest::default()
                },
            );
            assert!(!reply.success, "statement set {attribute}");
            assert_eq!(reply.sql_state, "HYC00", "statement set {attribute}");
            assert!(!reply.error_message.is_empty(), "statement set {attribute}");

            let reply = AttributeBackend::get_statement_attribute(
                &mut backend,
                GetAttributeRequest {
                    connection_id: id,
                    statement_id: 1,
                    attribute,
                    ..GetAttributeRequest::default()
                },
            );
            assert!(!reply.success, "statement get {attribute}");
            assert_eq!(reply.sql_state, "HYC00", "statement get {attribute}");
            assert!(!reply.error_message.is_empty(), "statement get {attribute}");

            let reply = AttributeBackend::set_connection_attribute(
                &mut backend,
                SetAttributeRequest {
                    connection_id: id,
                    attribute,
                    value: value.clone(),
                    ..SetAttributeRequest::default()
                },
            );
            assert!(!reply.success, "connection set {attribute}");
            assert_eq!(reply.sql_state, "HYC00", "connection set {attribute}");
            assert!(
                !reply.error_message.is_empty(),
                "connection set {attribute}"
            );

            let reply = AttributeBackend::get_connection_attribute(
                &mut backend,
                GetAttributeRequest {
                    connection_id: id,
                    attribute,
                    ..GetAttributeRequest::default()
                },
            );
            assert!(!reply.success, "connection get {attribute}");
            assert_eq!(reply.sql_state, "HYC00", "connection get {attribute}");
            assert!(
                !reply.error_message.is_empty(),
                "connection get {attribute}"
            );
        }
    }

    #[test]
    fn fetch_without_a_cursor_is_hyc00() {
        let (mut backend, id) = connected();
        let reply = run_fetch(&mut backend, fetch_request(id, 1));
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HYC00");
        assert!(!reply.error_message.is_empty());
    }

    #[test]
    fn lifecycle_get_info_reports_dbms_name_and_version() {
        let (mut backend, id) = connected();
        for (info_type, expected) in [(17, "flex-odbc CSV sample"), (18, "0.1.0")] {
            let reply = InfoBackend::get_info(
                &mut backend,
                GetInfoRequest {
                    connection_id: id,
                    info_type,
                },
            );
            assert!(reply.success, "info type {info_type}");
            match reply.value {
                Some(get_info_response::Value::Text(text)) => assert_eq!(text, expected),
                other => panic!("expected text for info type {info_type}, got {other:?}"),
            }
        }
        let reply = InfoBackend::get_info(
            &mut backend,
            GetInfoRequest {
                connection_id: id,
                info_type: 9999,
            },
        );
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HYC00");

        let mut unconnected = crate::test_support::backend();
        let id = ConnectionBackend::alloc_connect(&mut unconnected).connection_id;
        for connection_id in [id, 99] {
            assert_eq!(
                InfoBackend::get_info(
                    &mut unconnected,
                    GetInfoRequest {
                        connection_id,
                        info_type: 17,
                    },
                )
                .sql_state,
                "08003"
            );
        }
    }

    #[test]
    fn allocates_connects_and_disconnects() {
        let (mut backend, id) = connected();
        assert!(
            ConnectionBackend::disconnect(&mut backend, DisconnectRequest { connection_id: id })
                .success
        );
        assert_eq!(
            ConnectionBackend::disconnect(&mut backend, DisconnectRequest { connection_id: id })
                .sql_state,
            "08003"
        );
        assert!(
            ConnectionBackend::free_connect(&mut backend, FreeConnectRequest { connection_id: id })
                .success
        );
    }

    #[test]
    fn rejects_empty_and_failing_connection_strings() {
        let mut backend = backend();
        let id = ConnectionBackend::alloc_connect(&mut backend).connection_id;
        assert_eq!(
            ConnectionBackend::connect(&mut backend, connect_request(id, "  ", None)).sql_state,
            "08001"
        );
        assert_eq!(
            ConnectionBackend::connect(&mut backend, connect_request(id, "DSN=FAIL", None))
                .sql_state,
            "28000"
        );
    }

    #[test]
    fn rejects_unknown_connections() {
        let mut backend = backend();
        assert_eq!(
            ConnectionBackend::connect(&mut backend, connect_request(99, "DSN=mock", None))
                .sql_state,
            "HY000"
        );
        assert_eq!(
            ConnectionBackend::disconnect(&mut backend, DisconnectRequest { connection_id: 99 })
                .sql_state,
            "08003"
        );
    }

    #[test]
    fn validates_environment_attributes() {
        let mut backend = backend();
        assert!(
            EnvironmentBackend::set_env_attr(
                &mut backend,
                SetEnvAttrRequest {
                    attribute: SQL_ATTR_ODBC_VERSION,
                    value: 3,
                },
            )
            .success
        );
        assert_eq!(
            EnvironmentBackend::set_env_attr(
                &mut backend,
                SetEnvAttrRequest {
                    attribute: SQL_ATTR_ODBC_VERSION,
                    value: 99,
                },
            )
            .sql_state,
            "HY024"
        );
        assert_eq!(
            EnvironmentBackend::set_env_attr(
                &mut backend,
                SetEnvAttrRequest {
                    attribute: 1234,
                    value: 3,
                },
            )
            .sql_state,
            "HY092"
        );
    }

    #[test]
    fn free_cursor_and_free_stmt_release_the_cursor() {
        let (mut backend, id) = connected();
        assert!(run_exec_direct(&mut backend, direct(id, 1, CUSTOMER_TYPES_SQL)).success);
        assert!(
            StatementBackend::free_cursor(
                &mut backend,
                FreeCursorRequest {
                    connection_id: id,
                    statement_id: 1,
                }
            )
            .success
        );
        assert_eq!(
            run_fetch(&mut backend, fetch_request(id, 1)).sql_state,
            "HYC00"
        );
        assert!(
            StatementBackend::free_stmt(
                &mut backend,
                FreeStmtRequest {
                    connection_id: id,
                    statement_id: 1,
                }
            )
            .success
        );
        assert_eq!(
            run_fetch(&mut backend, fetch_request(id, 1)).sql_state,
            "HYC00"
        );
    }

    #[test]
    fn more_results_is_no_data_and_releases_the_cursor() {
        let (mut backend, id) = connected();
        assert!(run_exec_direct(&mut backend, direct(id, 1, CUSTOMER_TYPES_SQL)).success);
        let reply = run_more_results(
            &mut backend,
            MoreResultsRequest {
                connection_id: id,
                statement_id: 1,
                ..MoreResultsRequest::default()
            },
        );
        assert_eq!(reply.status, OperationStatus::NoData as i32);
        assert_eq!(
            run_fetch(&mut backend, fetch_request(id, 1)).sql_state,
            "HYC00"
        );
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

        let first = run_refresh_auth(&mut backend, id, Some(&oauth2("first", "Bearer")));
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

        let second = run_refresh_auth(&mut backend, id, Some(&oauth2("second", "bearer")));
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
            run_refresh_auth(&mut backend, 99, Some(&oauth2("token", "Bearer"))).sql_state,
            "08003"
        );
        assert!(
            ConnectionBackend::disconnect(&mut backend, DisconnectRequest { connection_id: id })
                .success
        );
        assert_eq!(
            run_refresh_auth(&mut backend, id, Some(&oauth2("token", "Bearer"))).sql_state,
            "08003"
        );

        let other = ConnectionBackend::alloc_connect(&mut backend).connection_id;
        assert!(
            ConnectionBackend::connect(&mut backend, connect_request(other, "DSN=mock", None))
                .success
        );
        assert!(
            ConnectionBackend::free_connect(
                &mut backend,
                FreeConnectRequest {
                    connection_id: other
                }
            )
            .success
        );
        assert_eq!(
            run_refresh_auth(&mut backend, other, Some(&oauth2("token", "Bearer"))).sql_state,
            "08003"
        );
    }

    #[test]
    fn refresh_auth_rejects_malformed_material_and_keeps_the_held_token() {
        let (mut backend, id) = connected();
        assert!(run_refresh_auth(&mut backend, id, Some(&oauth2("kept", "Bearer"))).success);

        for malformed in [
            None,
            Some(oauth2("", "Bearer")),
            Some(oauth2("replacement", "")),
            Some(oauth2("replacement", "Basic")),
        ] {
            let reply = run_refresh_auth(&mut backend, id, malformed.as_ref());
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
        assert!(run_refresh_auth(&mut backend, id, Some(&oauth2("first", "Bearer"))).success);

        let probe = Arc::new(AtomicBool::new(false));
        backend
            .tokens
            .get_mut(&id)
            .expect("a held token")
            .zeroize_probe = Some(Arc::clone(&probe));

        assert!(
            ConnectionBackend::disconnect(&mut backend, DisconnectRequest { connection_id: id },)
                .success
        );
        assert!(probe.load(Ordering::SeqCst), "the held token is zeroized");
        assert!(!backend.tokens.contains_key(&id));
    }

    #[test]
    fn free_connect_drops_and_zeroizes_the_held_token() {
        let (mut backend, id) = connected();
        assert!(run_refresh_auth(&mut backend, id, Some(&oauth2("first", "Bearer"))).success);

        let probe = Arc::new(AtomicBool::new(false));
        backend
            .tokens
            .get_mut(&id)
            .expect("a held token")
            .zeroize_probe = Some(Arc::clone(&probe));

        assert!(
            ConnectionBackend::free_connect(
                &mut backend,
                FreeConnectRequest { connection_id: id },
            )
            .success
        );
        assert!(probe.load(Ordering::SeqCst), "the held token is zeroized");
        assert!(!backend.tokens.contains_key(&id));
    }

    #[test]
    fn a_replaced_token_is_zeroized() {
        let (mut backend, id) = connected();
        assert!(run_refresh_auth(&mut backend, id, Some(&oauth2("first", "Bearer"))).success);

        let probe = Arc::new(AtomicBool::new(false));
        backend
            .tokens
            .get_mut(&id)
            .expect("a held token")
            .zeroize_probe = Some(Arc::clone(&probe));

        assert!(run_refresh_auth(&mut backend, id, Some(&oauth2("second", "Bearer"))).success);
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
        assert!(run_refresh_auth(&mut backend, first, Some(&oauth2("first", "Bearer"))).success);
        let second = ConnectionBackend::alloc_connect(&mut backend).connection_id;
        assert!(
            ConnectionBackend::connect(&mut backend, connect_request(second, "DSN=mock", None))
                .success
        );
        assert!(run_refresh_auth(&mut backend, second, Some(&oauth2("second", "Bearer"))).success);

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

        EnvironmentBackend::free_env(&mut backend);
        assert!(backend.tokens.is_empty());
        assert!(first_probe.load(Ordering::SeqCst));
        assert!(second_probe.load(Ordering::SeqCst));
    }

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
        let connection_id = ConnectionBackend::alloc_connect(&mut backend).connection_id;
        assert!(
            ConnectionBackend::connect(
                &mut backend,
                connect_request(connection_id, "DSN=mock", None)
            )
            .success,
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
        let reply =
            backend.exec_direct_cancellable(&direct(id, 1, CUSTOMER_TYPES_SQL), &token.flag());
        assert_cancelled(&reply);
        assert!(
            token.observations() <= 6,
            "exec_direct stops within one check interval"
        );
    }

    #[test]
    fn untripped_token_returns_the_normal_page() {
        let (mut backend, id) = connected_large();
        let token = CountingCancel::new(usize::MAX);

        let reply =
            backend.exec_direct_cancellable(&direct(id, 1, CUSTOMER_TYPES_SQL), &token.flag());
        assert!(reply.success);
        assert!(reply.result.is_some());
        let page: Page = reply.page.expect("the normal page");
        assert_eq!(page.rows.len(), 2, "the normal two-row page");
        assert!(page.has_more);
        assert!(
            token.observations() >= LARGE_ROWS,
            "the scan ran over every source row"
        );
    }

    fn integer_cell(cell: &Cell) -> i64 {
        match cell_kind(cell) {
            value::Kind::Integer(value) => value,
            other => panic!("expected an integer cell, got {other:?}"),
        }
    }

    fn data_types(page: &Page) -> Vec<i64> {
        page.rows
            .iter()
            .map(|row| integer_cell(&row.cells[1]))
            .collect()
    }

    fn collect_type_info_pages(
        backend: &mut CsvBackend,
        id: u64,
        statement: u64,
        first: Page,
    ) -> (Vec<Page>, Vec<i64>) {
        let mut pages = vec![first];
        let mut types = data_types(&pages[0]);
        while pages.last().expect("a page").has_more {
            let reply = run_fetch(backend, fetch_request(id, statement));
            assert!(reply.success, "{}", reply.error_message);
            let page = reply.page.expect("a continuation page");
            types.extend(data_types(&page));
            pages.push(page);
        }
        (pages, types)
    }

    #[test]
    fn get_type_info_odbc3_table_and_filtering() {
        let (mut backend, id) = connected();
        let reply = run_get_type_info(&mut backend, type_info_request(id, 1, 0, 0));
        assert!(reply.success, "{}", reply.error_message);
        let result = reply.result.expect("result metadata");
        assert_eq!(result.columns.len(), 19);
        assert_eq!(result.columns[0].name, "TYPE_NAME");
        assert_eq!(result.columns[18].name, "INTERVAL_PRECISION");
        let page = reply.page.expect("the first page");
        assert_eq!(page.first_row, 1);
        assert_eq!(page.row_count, 15);
        assert_eq!(page.rows.len(), 2);
        assert!(page.has_more);
        let (pages, types) = collect_type_info_pages(&mut backend, id, 1, page);
        assert_eq!(
            types,
            vec![-9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 12, 91, 92, 93]
        );
        assert_eq!(pages.len(), 8);
        assert_eq!(pages.last().expect("the last page").rows.len(), 1);

        let first = &pages[0].rows[0].cells;
        assert_eq!(text_cell(&first[0]), "wvarchar");
        assert_eq!(integer_cell(&first[1]), -9);
        assert_eq!(integer_cell(&first[2]), 4000);
        assert_eq!(text_cell(&first[3]), "'");
        assert_eq!(text_cell(&first[4]), "'");
        assert_eq!(text_cell(&first[5]), "length");
        assert_eq!(integer_cell(&first[6]), 1);
        assert_eq!(integer_cell(&first[7]), 0);
        assert_eq!(integer_cell(&first[8]), 3);
        assert!(first[9].value.is_none(), "UNSIGNED_ATTRIBUTE is NULL");
        assert_eq!(integer_cell(&first[10]), 0);
        assert!(first[11].value.is_none(), "AUTO_UNIQUE_VALUE is NULL");
        assert_eq!(text_cell(&first[12]), "wvarchar");
        assert!(first[13].value.is_none(), "MINIMUM_SCALE is NULL");
        assert!(first[14].value.is_none(), "MAXIMUM_SCALE is NULL");
        assert_eq!(integer_cell(&first[15]), -9);
        assert!(first[16].value.is_none(), "SQL_DATETIME_SUB is NULL");
        assert!(first[17].value.is_none(), "NUM_PREC_RADIX is NULL");
        assert!(first[18].value.is_none(), "INTERVAL_PRECISION is NULL");

        let integer = run_get_type_info(&mut backend, type_info_request(id, 2, 4, 0));
        assert!(integer.success);
        let page = integer.page.expect("the integer row");
        assert_eq!(page.rows.len(), 1);
        assert!(!page.has_more);
        assert_eq!(text_cell(&page.rows[0].cells[0]), "integer");

        let unsupported = run_get_type_info(&mut backend, type_info_request(id, 3, -11, 0));
        assert!(unsupported.success);
        let result = unsupported.result.expect("empty result metadata");
        assert_eq!(result.columns.len(), 19);
        let page = unsupported.page.expect("the empty page");
        assert!(page.rows.is_empty());
        assert_eq!(page.row_count, 0);

        let invalid = run_get_type_info(&mut backend, type_info_request(id, 4, 9999, 0));
        assert!(!invalid.success);
        assert_eq!(invalid.sql_state, "HY004");

        let disconnected = run_get_type_info(&mut backend, type_info_request(999, 5, 0, 0));
        assert!(!disconnected.success);
        assert_eq!(disconnected.sql_state, "08003");
    }

    #[test]
    fn get_type_info_odbc2_family() {
        let (mut backend, id) = connected();
        assert!(
            EnvironmentBackend::set_env_attr(
                &mut backend,
                SetEnvAttrRequest {
                    attribute: SQL_ATTR_ODBC_VERSION,
                    value: 2,
                },
            )
            .success
        );
        let reply = run_get_type_info(&mut backend, type_info_request(id, 1, 0, 0));
        assert!(reply.success, "{}", reply.error_message);
        let page = reply.page.expect("the ODBC 2.x page");
        let (pages, types) = collect_type_info_pages(&mut backend, id, 1, page);
        assert_eq!(
            types,
            vec![-9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 9, 10, 11, 12]
        );
        let date = &pages[5].rows[1].cells;
        assert_eq!(text_cell(&date[0]), "date");
        assert_eq!(integer_cell(&date[1]), 9);
        assert_eq!(integer_cell(&date[15]), 9, "SQL_DATA_TYPE is SQL_DATETIME");
        assert_eq!(
            integer_cell(&date[16]),
            1,
            "SQL_DATETIME_SUB is SQL_CODE_DATE"
        );
    }

    #[test]
    fn get_type_info_static_bookmarks_and_state() {
        let (mut backend, id) = connected();
        let reply = run_get_type_info(&mut backend, type_info_request(id, 1, 0, 4));
        assert!(reply.success, "{}", reply.error_message);
        let page = reply.page.expect("the first page");
        assert_eq!(page.first_row, 1);
        assert_eq!(page.row_count, 15);
        assert_eq!(page.rows.len(), 2);
        assert!(page.has_more);
        assert_eq!(
            page.rows.iter().map(|row| row.bookmark).collect::<Vec<_>>(),
            vec![1, 2]
        );

        let bookmarked = run_fetch(
            &mut backend,
            FetchRequest {
                connection_id: id,
                statement_id: 1,
                max_rows: 2,
                bookmark: 3,
                ..FetchRequest::default()
            },
        );
        assert!(bookmarked.success, "{}", bookmarked.error_message);
        let page = bookmarked.page.expect("the bookmarked page");
        assert_eq!(page.first_row, 3);
        assert_eq!(page.rows.len(), 2);
        assert!(page.has_more);
        assert_eq!(
            page.rows.iter().map(|row| row.bookmark).collect::<Vec<_>>(),
            vec![3, 4]
        );

        let invalid = run_fetch(
            &mut backend,
            FetchRequest {
                connection_id: id,
                statement_id: 1,
                max_rows: 2,
                bookmark: 99,
                ..FetchRequest::default()
            },
        );
        assert!(!invalid.success);
        assert_eq!(invalid.sql_state, "HY111");

        // A successful type-info call clears the prepared marker.
        assert!(run_prepare(&mut backend, prepare_request(id, 2, "select ?")).success);
        assert!(run_get_type_info(&mut backend, type_info_request(id, 2, 0, 0)).success);
        let describe = run_describe_param(&mut backend, describe_request(id, 2, 1));
        assert!(!describe.success);
        assert_eq!(describe.sql_state, "HY010");
    }

    fn proto_integer(value: i64) -> Cell {
        Cell {
            null: false,
            value: Some(flex_odbc_proto::Value {
                kind: Some(value::Kind::Integer(value)),
            }),
        }
    }

    fn proto_text(value: &str) -> Cell {
        Cell {
            null: false,
            value: Some(flex_odbc_proto::Value {
                kind: Some(value::Kind::Text(value.to_owned())),
            }),
        }
    }

    fn value(column: u32, cell: Cell) -> flex_odbc_proto::SetPosValue {
        flex_odbc_proto::SetPosValue {
            column,
            value: Some(cell),
        }
    }

    fn bulk(
        backend: &mut CsvBackend,
        id: u64,
        operation: flex_odbc_proto::BulkOperation,
        rows: Vec<flex_odbc_proto::BulkRow>,
    ) -> OperationResponse {
        BulkBackend::bulk(
            backend,
            flex_odbc_proto::BulkRequest {
                connection_id: id,
                statement_id: 1,
                operation: operation as i32,
                rows,
            },
        )
    }

    fn fetch_by_bookmark(backend: &mut CsvBackend, id: u64, bookmark: u64) -> OperationResponse {
        bulk(
            backend,
            id,
            flex_odbc_proto::BulkOperation::FetchByBookmark,
            vec![flex_odbc_proto::BulkRow {
                bookmark,
                row_number: 0,
                values: Vec::new(),
            }],
        )
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn bulk_operations_mutate_the_csv_snapshot_and_re_execute_sees_the_base() {
        let (mut backend, id) = connected();
        let started = run_exec_direct(
            &mut backend,
            ExecDirectRequest {
                static_cursor: true,
                ..direct(id, 1, CUSTOMER_TYPES_SQL)
            },
        );
        assert!(started.success, "{}", started.error_message);
        let initial_rows = started.page.expect("initial page").row_count;
        assert!(initial_rows >= 4, "fixture needs rows for every operation");

        // FETCH_BY_BOOKMARK reads the first row.
        let fetched = fetch_by_bookmark(&mut backend, id, 1);
        assert!(fetched.success, "{}", fetched.error_message);
        let fetched = fetched.bulk_rows.into_iter().next().expect("one row");
        assert!(fetched.success, "{}", fetched.error_message);
        assert_eq!(fetched.bookmark, 1);
        let row = fetched.row.expect("fetched row");
        assert_eq!(integer_cell(&row.cells[0]), 1);

        // UPDATE_BY_BOOKMARK updates the first row.
        let updated = bulk(
            &mut backend,
            id,
            flex_odbc_proto::BulkOperation::UpdateByBookmark,
            vec![flex_odbc_proto::BulkRow {
                bookmark: 1,
                row_number: 0,
                values: vec![value(3, proto_text("ZZ"))],
            }],
        );
        assert!(
            updated.bulk_rows[0].success,
            "{}",
            updated.bulk_rows[0].error_message
        );
        let fetched = fetch_by_bookmark(&mut backend, id, 1);
        assert_eq!(
            text_cell(&fetched.bulk_rows[0].row.as_ref().expect("row").cells[2]),
            "ZZ"
        );

        // SQLSetPos shares the snapshot and is no longer HYC00.
        let refreshed = SetPosBackend::set_pos(
            &mut backend,
            SetPosRequest {
                connection_id: id,
                statement_id: 1,
                row_number: 1,
                operation: SetPosOperation::Refresh as i32,
                lock_type: 0,
                values: Vec::new(),
            },
        );
        assert!(refreshed.success, "{}", refreshed.error_message);
        assert_eq!(
            text_cell(&refreshed.page.expect("refresh page").rows[0].cells[2]),
            "ZZ"
        );
        let set_updated = SetPosBackend::set_pos(
            &mut backend,
            SetPosRequest {
                connection_id: id,
                statement_id: 1,
                row_number: 1,
                operation: SetPosOperation::Update as i32,
                lock_type: 0,
                values: vec![value(3, proto_text("YY"))],
            },
        );
        assert!(set_updated.success, "{}", set_updated.error_message);

        // ADD inserts two rows with bookmarks after the snapshot.
        let added = bulk(
            &mut backend,
            id,
            flex_odbc_proto::BulkOperation::Add,
            vec![
                flex_odbc_proto::BulkRow {
                    bookmark: 0,
                    row_number: 0,
                    values: vec![
                        value(1, proto_integer(901)),
                        value(2, proto_text("Bulk One")),
                        value(3, proto_text("US")),
                    ],
                },
                flex_odbc_proto::BulkRow {
                    bookmark: 0,
                    row_number: 0,
                    values: vec![
                        value(1, proto_integer(902)),
                        value(2, proto_text("Bulk Two")),
                        value(3, proto_text("US")),
                    ],
                },
            ],
        );
        assert!(added.success, "{}", added.error_message);
        assert_eq!(added.bulk_rows.len(), 2);
        assert!(added.bulk_rows.iter().all(|row| row.success));
        assert_eq!(added.bulk_rows[0].bookmark, initial_rows + 1);
        assert_eq!(added.bulk_rows[1].bookmark, initial_rows + 2);
        let fetched = fetch_by_bookmark(&mut backend, id, initial_rows + 1);
        assert_eq!(
            text_cell(&fetched.bulk_rows[0].row.as_ref().expect("row").cells[1]),
            "Bulk One"
        );

        // UPDATE_ROWS and REFRESH_ROWS use absolute snapshot positions.
        let rows_updated = bulk(
            &mut backend,
            id,
            flex_odbc_proto::BulkOperation::UpdateRows,
            vec![flex_odbc_proto::BulkRow {
                bookmark: 0,
                row_number: 3,
                values: vec![value(2, proto_text("Rows Updated"))],
            }],
        );
        assert!(rows_updated.bulk_rows[0].success);
        let rows_refreshed = bulk(
            &mut backend,
            id,
            flex_odbc_proto::BulkOperation::RefreshRows,
            vec![flex_odbc_proto::BulkRow {
                bookmark: 0,
                row_number: 3,
                values: Vec::new(),
            }],
        );
        assert_eq!(
            text_cell(&rows_refreshed.bulk_rows[0].row.as_ref().expect("row").cells[1]),
            "Rows Updated"
        );

        // DELETE_BY_BOOKMARK and DELETE_ROWS tombstone rows, and later
        // address by bookmark fails with HY109.
        let deleted = bulk(
            &mut backend,
            id,
            flex_odbc_proto::BulkOperation::DeleteByBookmark,
            vec![flex_odbc_proto::BulkRow {
                bookmark: 2,
                row_number: 0,
                values: Vec::new(),
            }],
        );
        assert!(deleted.bulk_rows[0].success);
        assert_eq!(
            fetch_by_bookmark(&mut backend, id, 2).bulk_rows[0].sql_state,
            "HY109"
        );
        let rows_deleted = bulk(
            &mut backend,
            id,
            flex_odbc_proto::BulkOperation::DeleteRows,
            vec![flex_odbc_proto::BulkRow {
                bookmark: 0,
                row_number: 4,
                values: Vec::new(),
            }],
        );
        assert!(rows_deleted.bulk_rows[0].success);
        assert_eq!(
            fetch_by_bookmark(&mut backend, id, 4).bulk_rows[0].sql_state,
            "HY109"
        );

        // Re-execute rebuilds the snapshot from the mutated base table.
        let reexecuted = run_exec_direct(
            &mut backend,
            ExecDirectRequest {
                static_cursor: true,
                ..direct(id, 1, CUSTOMER_TYPES_SQL)
            },
        );
        assert!(reexecuted.success, "{}", reexecuted.error_message);
        let page = reexecuted.page.expect("reexecuted page");
        assert_eq!(page.row_count, initial_rows - 2 + 2);
        let mut rows = page.rows.clone();
        let mut has_more = page.has_more;
        while has_more {
            let next = run_fetch(&mut backend, fetch_request(id, 1));
            assert!(next.success, "{}", next.error_message);
            let next_page = next.page.expect("reexecuted continuation");
            has_more = next_page.has_more;
            rows.extend(next_page.rows);
        }
        assert_eq!(rows.len() as u64, initial_rows);
        assert_eq!(text_cell(&rows[0].cells[2]), "YY");
        assert_eq!(text_cell(&rows[1].cells[1]), "Rows Updated");
        assert!(
            rows.iter()
                .any(|row| text_cell(&row.cells[1]) == "Bulk Two")
        );
        assert!(!rows.iter().any(|row| integer_cell(&row.cells[0]) == 2));
    }

    #[test]
    fn bulk_add_on_empty_snapshot_uses_schema_width() {
        let (mut backend, id) = connected();
        let started = run_exec_direct(
            &mut backend,
            ExecDirectRequest {
                static_cursor: true,
                ..direct(id, 1, CUSTOMER_TYPES_SQL)
            },
        );
        assert!(started.success, "{}", started.error_message);
        let initial_rows = started.page.expect("initial page").row_count;
        let deletes = (1..=initial_rows)
            .map(|row_number| flex_odbc_proto::BulkRow {
                bookmark: 0,
                row_number,
                values: Vec::new(),
            })
            .collect();
        let deleted = bulk(
            &mut backend,
            id,
            flex_odbc_proto::BulkOperation::DeleteRows,
            deletes,
        );
        assert!(deleted.success, "{}", deleted.error_message);
        assert!(deleted.bulk_rows.iter().all(|row| row.success));

        let added = bulk(
            &mut backend,
            id,
            flex_odbc_proto::BulkOperation::Add,
            vec![flex_odbc_proto::BulkRow {
                bookmark: 0,
                row_number: 0,
                values: vec![
                    value(1, proto_integer(901)),
                    value(2, proto_text("Empty Snapshot")),
                    value(3, proto_text("US")),
                ],
            }],
        );
        assert!(added.success, "{}", added.error_message);
        assert!(
            added.bulk_rows[0].success,
            "{}",
            added.bulk_rows[0].error_message
        );
        let bookmark = added.bulk_rows[0].bookmark;
        assert_eq!(bookmark, initial_rows + 1);
        let fetched = fetch_by_bookmark(&mut backend, id, bookmark);
        let inserted = fetched.bulk_rows[0].row.as_ref().expect("inserted row");
        assert_eq!(inserted.cells.len(), 7);

        let reexecuted = run_exec_direct(
            &mut backend,
            ExecDirectRequest {
                static_cursor: true,
                ..direct(id, 1, CUSTOMER_TYPES_SQL)
            },
        );
        assert!(reexecuted.success, "{}", reexecuted.error_message);
        let page = reexecuted.page.expect("reexecuted page");
        assert_eq!(page.row_count, 1);
        assert_eq!(page.rows.len(), 1);
        assert_eq!(page.rows[0].cells.len(), 7);
        assert_eq!(integer_cell(&page.rows[0].cells[0]), 901);
    }
}
