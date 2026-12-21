//! The reduced CSV starter backend: the `customer_types` and `longvarchar_200kb`
//! fixture queries and `HYC00` for every other data operation (ADR 0015
//! decision 6).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use flex_odbc_proto::{
    AttributeResponse, AuthMaterial, CertificateStore, DescribeParamResponse, GetInfoResponse,
    OAuth2Auth, OperationResponse, Parameter, RefreshAuthResponse, auth_material, certificate_auth,
    set_attribute_request,
};

use crate::data::CsvDataSource;
use crate::model::{
    CancelFlag, ColumnFilters, ColumnPrivilegeFilters, ColumnSpec, DataPage, ForeignKeyFilters,
    PrimaryKeyFilters, ProcedureColumnFilters, ProceduresFilters, QueryNormalizer, ResultSchema,
    RowCursor, SampleData, SpecialColumnFilters, StatisticsFilters, TableFilters,
    TablePrivilegeFilters, marker_positions,
};
use crate::view::{ResponseFactory, ResultProjection};

use super::Backend;
use super::customer_types_provider::CustomerTypesPageProvider;
use super::held_token::HeldToken;
use super::longvarchar_200kb_provider::LongVarchar200KbPageProvider;
use super::type_info::{TypeInfoPageProvider, filtered_type_info, type_info_schema};

const SQL_ATTR_ODBC_VERSION: i32 = 200;

/// The all-types fixture query the starter implements.
pub const CUSTOMER_TYPES_SQL: &str = "select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id";

/// The 200 KB LONGVARCHAR fixture query, folded by `QueryNormalizer`.
pub const LONGVARCHAR_200KB_SQL: &str =
    "select cast(repeat(cast('a' as varchar(max)), 200000) as text) as long_text";

/// The diagnostic every unimplemented data operation carries.
const STARTER_GAP: &str =
    "the Rust starter sample implements only the customer_types and longvarchar_200kb queries";

/// A CSV-backed starter backend with an in-memory connection table.
#[derive(Debug)]
pub struct CsvBackend {
    next_connection_id: u64,
    connections: HashMap<u64, bool>,
    data: Arc<SampleData>,
    cursors: HashMap<(u64, u64), RowCursor>,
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
    /// The cancellation check for the operation currently in flight. The
    /// router installs one per call; the default is never cancelled.
    cancel: CancelFlag,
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
            data: Arc::new(data),
            cursors: HashMap::new(),
            prepared_markers: HashMap::new(),
            tokens: HashMap::new(),
            integrated_allow_ui: HashMap::new(),
            certificate_source: HashMap::new(),
            odbc_version: 3,
            cancel: CancelFlag::default(),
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

    /// The number of connections currently open.
    pub fn connected_count(&self) -> usize {
        self.connections
            .values()
            .filter(|connected| **connected)
            .count()
    }

    /// Release every per-connection cursor except those of an open connection.
    fn retain_connection_cursors(&mut self, connection_id: u64) {
        self.cursors
            .retain(|(cursor_connection, _), _| *cursor_connection != connection_id);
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

/// The `longvarchar_200kb` query's one ordered column.
fn longvarchar_200kb_schema() -> ResultSchema {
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

/// Whether the text names the 200 KB LONGVARCHAR fixture query.
fn is_longvarchar_200kb(query: &str) -> bool {
    QueryNormalizer::normalize(query) == LONGVARCHAR_200KB_SQL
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

impl Backend for CsvBackend {
    fn set_cancel(&mut self, cancel: CancelFlag) {
        self.cancel = cancel;
    }

    fn free_env(&mut self) {
        self.cursors.clear();
        self.tokens.clear();
    }

    fn set_env_attr(&mut self, attribute: i32, value: i64) -> OperationResponse {
        if attribute != SQL_ATTR_ODBC_VERSION {
            return ResponseFactory::failure("HY092", "unsupported environment attribute");
        }
        if value != 2 && value != 3 {
            return ResponseFactory::failure("HY024", "invalid SQL_ATTR_ODBC_VERSION value");
        }
        self.odbc_version = if value == 2 { 2 } else { 3 };
        ResponseFactory::success(0)
    }

    fn alloc_connect(&mut self) -> OperationResponse {
        let connection_id = self.next_connection_id;
        self.next_connection_id += 1;
        self.connections.insert(connection_id, false);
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

    fn free_connect(&mut self, connection_id: u64) -> OperationResponse {
        self.connections.remove(&connection_id);
        self.retain_connection_cursors(connection_id);
        self.prepared_markers
            .retain(|(prepared_connection, _), _| *prepared_connection != connection_id);
        self.tokens.remove(&connection_id);
        self.integrated_allow_ui.remove(&connection_id);
        self.certificate_source.remove(&connection_id);
        ResponseFactory::success(connection_id)
    }

    fn refresh_auth(
        &mut self,
        connection_id: u64,
        auth: Option<&OAuth2Auth>,
    ) -> RefreshAuthResponse {
        if !self.is_connected(connection_id) {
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
        if !self.is_connected(connection_id) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        // Preparation succeeds for any text; the lifecycle tier probes it and
        // `describe_param` reports the recorded markers.
        self.prepared_markers
            .insert((connection_id, statement_id), marker_positions(query).len());
        ResponseFactory::success(connection_id)
    }

    fn describe_param(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        parameter_number: u32,
    ) -> DescribeParamResponse {
        if !self.is_connected(connection_id) {
            return ResponseFactory::describe_param_failure("08003", "connection not open");
        }
        let Some(markers) = self.prepared_markers.get(&(connection_id, statement_id)) else {
            return ResponseFactory::describe_param_failure("HY010", "statement is not prepared");
        };
        if parameter_number == 0 || parameter_number as usize > *markers {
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
        _parameters: &[Parameter],
        max_rows: u32,
        static_cursor: bool,
        row_limit: u64,
    ) -> OperationResponse {
        if !self.is_connected(connection_id) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        // A new execution replaces the statement's cursor, including when the
        // text is not one of the implemented queries.
        self.cursors.remove(&(connection_id, statement_id));
        let (schema, provider): (ResultSchema, Box<dyn crate::model::PageProvider>) =
            if is_customer_types(query) {
                (
                    customer_types_schema(),
                    Box::new(CustomerTypesPageProvider::new(Arc::clone(&self.data))),
                )
            } else if is_longvarchar_200kb(query) {
                (
                    longvarchar_200kb_schema(),
                    Box::new(LongVarchar200KbPageProvider::new()),
                )
            } else {
                return starter_gap("this statement");
            };
        // Build the page before committing the cursor, so a cancel leaves the
        // prior state untouched.
        let mut cursor = RowCursor::new(provider);
        if static_cursor && row_limit > 0 {
            cursor.truncate(usize::try_from(row_limit).unwrap_or(usize::MAX));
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
        self.cursors.insert((connection_id, statement_id), cursor);
        ResponseFactory::success_with_result(
            connection_id,
            ResultProjection::result(&schema),
            ResultProjection::page(&page),
        )
    }

    fn execute_with(
        &mut self,
        connection_id: u64,
        _statement_id: u64,
        _parameters: &[Parameter],
        _max_rows: u32,
        _static_cursor: bool,
        _row_limit: u64,
    ) -> OperationResponse {
        if !self.is_connected(connection_id) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        // The reduced starter never executes prepared text; the lifecycle never
        // probes execute.
        starter_gap("SQLExecute")
    }

    fn more_results(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        _max_rows: u32,
    ) -> OperationResponse {
        if !self.is_connected(connection_id) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        // No statement is a batch: an exhausted batch is SQL_NO_DATA and
        // releases the statement's cursor.
        self.cursors.remove(&(connection_id, statement_id));
        ResponseFactory::no_data(connection_id)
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
        if !self.is_connected(connection_id) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        let cancel = &self.cancel;
        let Some(cursor) = self.cursors.get_mut(&(connection_id, statement_id)) else {
            return starter_gap("SQLFetch without an open cursor");
        };
        if bookmark != 0 && bookmark > cursor.row_count() as u64 {
            // The native error mirrors the SQLSTATE's numeric part, and the
            // record names the row the invalid bookmark targeted.
            return ResponseFactory::failure_with_record(
                "HY111",
                "invalid bookmark value",
                111,
                bookmark as i64,
                0,
                "",
            );
        }
        let total = cursor.row_count() as u64;
        let page = if bookmark != 0 {
            let target = i64::try_from(bookmark)
                .unwrap_or(i64::MAX)
                .saturating_add(bookmark_offset);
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
                cursor.try_take_static_page(max_rows, target as u64, total, cancel)
            }
        } else if start_row > 0 {
            cursor.try_take_static_page(max_rows, start_row, total, cancel)
        } else {
            cursor.try_take_page(max_rows, cancel)
        };
        let Some(page) = page else {
            return ResponseFactory::cancelled();
        };
        ResponseFactory::success_with_page(connection_id, ResultProjection::page(&page))
    }

    fn get_type_info(
        &mut self,
        connection_id: u64,
        statement_id: u64,
        data_type: i32,
        max_rows: u32,
    ) -> OperationResponse {
        if !self.is_connected(connection_id) {
            return ResponseFactory::failure("08003", "connection not open");
        }
        let rows = match filtered_type_info(data_type, self.odbc_version) {
            Ok(rows) => rows,
            Err(()) => return ResponseFactory::failure("HY004", "Invalid SQL data type"),
        };
        let total = rows.len() as u64;
        let mut cursor = RowCursor::new(Box::new(TypeInfoPageProvider::new(rows)));
        let page = cursor.try_take_static_page(max_rows, 0, total, &self.cancel);
        let Some(page) = page else {
            return ResponseFactory::cancelled();
        };
        self.cursors.insert((connection_id, statement_id), cursor);
        self.prepared_markers.remove(&(connection_id, statement_id));
        ResponseFactory::success_with_result(
            connection_id,
            ResultProjection::result(&type_info_schema()),
            ResultProjection::page(&page),
        )
    }

    fn get_tables(
        &mut self,
        connection_id: u64,
        _statement_id: u64,
        _filters: &TableFilters,
        _max_rows: u32,
    ) -> OperationResponse {
        self.catalog_gap(connection_id, "SQLTables")
    }

    fn get_columns(
        &mut self,
        connection_id: u64,
        _statement_id: u64,
        _filters: &ColumnFilters,
        _max_rows: u32,
    ) -> OperationResponse {
        self.catalog_gap(connection_id, "SQLColumns")
    }

    fn get_primary_keys(
        &mut self,
        connection_id: u64,
        _statement_id: u64,
        _filters: &PrimaryKeyFilters,
        _max_rows: u32,
    ) -> OperationResponse {
        self.catalog_gap(connection_id, "SQLPrimaryKeys")
    }

    fn get_statistics(
        &mut self,
        connection_id: u64,
        _statement_id: u64,
        _filters: &StatisticsFilters,
        _max_rows: u32,
    ) -> OperationResponse {
        self.catalog_gap(connection_id, "SQLStatistics")
    }

    fn get_special_columns(
        &mut self,
        connection_id: u64,
        _statement_id: u64,
        _filters: &SpecialColumnFilters,
        _max_rows: u32,
    ) -> OperationResponse {
        self.catalog_gap(connection_id, "SQLSpecialColumns")
    }

    fn get_procedures(
        &mut self,
        connection_id: u64,
        _statement_id: u64,
        _filters: &ProceduresFilters,
        _max_rows: u32,
    ) -> OperationResponse {
        self.catalog_gap(connection_id, "SQLProcedures")
    }

    fn get_procedure_columns(
        &mut self,
        connection_id: u64,
        _statement_id: u64,
        _filters: &ProcedureColumnFilters,
        _max_rows: u32,
    ) -> OperationResponse {
        self.catalog_gap(connection_id, "SQLProcedureColumns")
    }

    fn get_table_privileges(
        &mut self,
        connection_id: u64,
        _statement_id: u64,
        _filters: &TablePrivilegeFilters,
        _max_rows: u32,
    ) -> OperationResponse {
        self.catalog_gap(connection_id, "SQLTablePrivileges")
    }

    fn get_column_privileges(
        &mut self,
        connection_id: u64,
        _statement_id: u64,
        _filters: &ColumnPrivilegeFilters,
        _max_rows: u32,
    ) -> OperationResponse {
        self.catalog_gap(connection_id, "SQLColumnPrivileges")
    }

    fn get_foreign_keys(
        &mut self,
        connection_id: u64,
        _statement_id: u64,
        _filters: &ForeignKeyFilters,
        _max_rows: u32,
    ) -> OperationResponse {
        self.catalog_gap(connection_id, "SQLForeignKeys")
    }

    fn free_cursor(&mut self, connection_id: u64, statement_id: u64) -> OperationResponse {
        // A cursor close discards the cursor but is cleanup, not an optional
        // feature; the host's close path sends it.
        self.cursors.remove(&(connection_id, statement_id));
        ResponseFactory::success(connection_id)
    }

    fn free_stmt(&mut self, connection_id: u64, statement_id: u64) -> OperationResponse {
        self.cursors.remove(&(connection_id, statement_id));
        self.prepared_markers.remove(&(connection_id, statement_id));
        ResponseFactory::success(connection_id)
    }

    fn set_attribute(
        &mut self,
        connection_id: u64,
        _statement_id: u64,
        _attribute: i32,
        _value: Option<set_attribute_request::Value>,
    ) -> AttributeResponse {
        if !self.is_connected(connection_id) {
            return ResponseFactory::attribute_failure("08003", "connection not open");
        }
        ResponseFactory::attribute_failure("HYC00", STARTER_GAP)
    }

    fn get_attribute(
        &mut self,
        connection_id: u64,
        _statement_id: u64,
        _attribute: i32,
    ) -> AttributeResponse {
        if !self.is_connected(connection_id) {
            return ResponseFactory::attribute_failure("08003", "connection not open");
        }
        ResponseFactory::attribute_failure("HYC00", STARTER_GAP)
    }

    fn set_connection_attribute(
        &mut self,
        connection_id: u64,
        _attribute: i32,
        _value: Option<set_attribute_request::Value>,
    ) -> AttributeResponse {
        if !self.is_connected(connection_id) {
            return ResponseFactory::attribute_failure("08003", "connection not open");
        }
        ResponseFactory::attribute_failure("HYC00", STARTER_GAP)
    }

    fn get_connection_attribute(
        &mut self,
        connection_id: u64,
        _attribute: i32,
    ) -> AttributeResponse {
        if !self.is_connected(connection_id) {
            return ResponseFactory::attribute_failure("08003", "connection not open");
        }
        ResponseFactory::attribute_failure("HYC00", STARTER_GAP)
    }

    fn get_info(&mut self, connection_id: u64, info_type: u32) -> GetInfoResponse {
        if !self.is_connected(connection_id) {
            return ResponseFactory::info_failure("08003", "connection not open");
        }
        match info_type {
            17 => ResponseFactory::info_text("flex-odbc CSV sample"),
            18 => ResponseFactory::info_text("0.1.0"),
            _ => ResponseFactory::info_failure("HYC00", "unsupported information type"),
        }
    }
}

impl CsvBackend {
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
        Cell, OAuth2Auth, OperationResponse, OperationStatus, Page, get_info_response,
        set_attribute_request, value,
    };

    use super::{
        Backend, CUSTOMER_TYPES_SQL, CsvBackend, LONGVARCHAR_200KB_SQL, SQL_ATTR_ODBC_VERSION,
    };
    use crate::model::{
        CancelCheck, CancelFlag, Customer, Decimal, PageProvider, SampleData, Timestamp,
    };
    use crate::test_support::{backend, connected};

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
        let reply = backend.exec_direct(id, 1, CUSTOMER_TYPES_SQL, &[], 0);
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

        let second = backend.fetch(id, 1, 0).page.expect("the second page");
        assert_eq!(second.rows.len(), 2);
        assert!(second.has_more);
        let third = backend.fetch(id, 1, 0).page.expect("the third page");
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

        let exhausted = backend.fetch(id, 1, 0).page.expect("the empty page");
        assert!(exhausted.rows.is_empty());
        assert!(!exhausted.has_more);
    }

    #[test]
    fn longvarchar_200kb_result_matches_the_query_baseline() {
        let (mut backend, id) = connected();
        // The host sends the normalized text with REPEAT in upper case; the
        // sample's fold matches it to the lowercase catalog key.
        let host_sql =
            "select cast(REPEAT(cast('a' as varchar(max)), 200000) as text) as long_text";
        for (statement, text) in [(1, LONGVARCHAR_200KB_SQL), (2, host_sql)] {
            let reply = backend.exec_direct(id, statement, text, &[], 0);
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
            assert_eq!(text.len(), 200_000);
            assert!(text.bytes().all(|byte| byte == b'a'));

            let exhausted = backend
                .fetch(id, statement, 0)
                .page
                .expect("the empty page");
            assert!(exhausted.rows.is_empty());
            assert!(!exhausted.has_more);
        }
    }

    #[test]
    fn longvarchar_200kb_provider_handles_cancel_and_empty_pages() {
        use super::super::longvarchar_200kb_provider::LongVarchar200KbPageProvider;
        let mut provider = LongVarchar200KbPageProvider::new();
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

        // The first page carries the one 200,000-byte cell.
        let first = provider.fetch_page(0, 2, &never).expect("not cancelled");
        assert_eq!(first.rows.len(), 1);
        assert!(!first.has_more);
    }

    #[test]
    fn longvarchar_200kb_static_cursor_and_prepare() {
        let (mut backend, id) = connected();
        let reply = backend.exec_direct_with(id, 1, LONGVARCHAR_200KB_SQL, &[], 0, true, 0);
        assert!(reply.success, "{}", reply.error_message);
        let page = reply.page.expect("the static initial page");
        assert_eq!(page.first_row, 1);
        assert_eq!(page.row_count, 1);
        assert_eq!(page.rows.len(), 1);
        assert!(!page.has_more);

        assert!(backend.prepare(id, 2, LONGVARCHAR_200KB_SQL).success);
        let described = backend.describe_param(id, 2, 1);
        assert!(!described.success);
        assert_eq!(described.sql_state, "07009");
    }

    #[test]
    fn static_exec_direct_returns_a_static_page() {
        let (mut backend, id) = connected();
        let reply = backend.exec_direct_with(id, 1, CUSTOMER_TYPES_SQL, &[], 0, true, 0);
        assert!(reply.success, "{}", reply.error_message);
        let page = reply.page.expect("the static initial page");
        assert_eq!(page.first_row, 1);
        assert_eq!(page.row_count, 6);
        assert_eq!(page.rows.len(), 2);
        assert!(page.has_more);

        let limited = backend.exec_direct_with(id, 2, CUSTOMER_TYPES_SQL, &[], 0, true, 3);
        assert!(limited.success, "{}", limited.error_message);
        let page = limited.page.expect("the limited static page");
        assert_eq!(page.first_row, 1);
        assert_eq!(page.row_count, 3);
        assert_eq!(page.rows.len(), 2);
        assert!(page.has_more);
        let next = backend
            .fetch(id, 2, 0)
            .page
            .expect("the second limited page");
        assert_eq!(next.rows.len(), 1);
        assert!(!next.has_more);
    }

    #[test]
    fn describe_param_excludes_nested_comments_and_bracket_escapes() {
        let (mut backend, id) = connected();
        let cases = [
            ("select ? -- and a ?\nfrom t /* ? /* nested ? */ ? */", true),
            ("select 'it''s ?' , \"a\"\"?\" , [a]]?] , ?", true),
            ("select /* unterminated ?", false),
        ];
        for (index, (text, has_marker)) in cases.iter().enumerate() {
            let statement = index as u64 + 1;
            assert!(backend.prepare(id, statement, text).success);
            let reply = backend.describe_param(id, statement, 1);
            assert_eq!(reply.success, *has_marker, "{text}");
            if !has_marker {
                assert_eq!(reply.sql_state, "07009", "{text}");
            }
        }
    }

    #[test]
    fn exec_direct_unknown_query_is_hyc00() {
        let (mut backend, id) = connected();
        let reply = backend.exec_direct(id, 1, "select * from nowhere", &[], 0);
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HYC00");
        assert!(!reply.error_message.is_empty());
        assert_ne!(reply.sql_state, "IM001");
        assert_ne!(reply.sql_state, "HY000");
    }

    #[test]
    fn exec_direct_matches_only_the_normalized_catalog() {
        let (mut backend, id) = connected();
        let reply = backend.exec_direct(id, 1, CUSTOMER_TYPES_SQL, &[], 0);
        assert!(reply.success, "{}", reply.error_message);
        let result = reply.result.expect("result metadata");
        assert_eq!(result.columns.len(), 7);
        let page = reply.page.expect("the first page");
        assert_eq!(page.rows.len(), 2);
        assert!(page.has_more);

        // T-SQL-only spellings reach the backend unnormalized here and match no
        // catalog key: there are two normalized keys and no raw fallback.
        let raw_variants = [
            "select top 6 customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id",
            "select [customer_id], name, country, created_at, credit_limit, active, rating from customers order by customer_id",
            "select { fn convert(name, SQL_VARCHAR) } from customers order by customer_id",
        ];
        for (index, text) in raw_variants.iter().enumerate() {
            let statement = index as u64 + 2;
            let reply = backend.exec_direct(id, statement, text, &[], 0);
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
        assert!(backend.prepare(id, 1, marker_query).success);
        assert!(backend.prepare(id, 2, "select * from nowhere").success);

        let first = backend.describe_param(id, 1, 1);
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
        let second = backend.describe_param(id, 1, 2);
        assert!(second.success, "{}", second.error_message);
        assert_eq!(second.parameter.expect("the second record").column_size, 20);

        for number in [0, 3] {
            let past = backend.describe_param(id, 1, number);
            assert!(!past.success, "parameter {number}");
            assert_eq!(past.sql_state, "07009", "parameter {number}");
        }

        // Markerless text prepares, but has no parameter to describe.
        assert!(backend.prepare(id, 3, "select 1").success);
        let markerless = backend.describe_param(id, 3, 1);
        assert!(!markerless.success);
        assert_eq!(markerless.sql_state, "07009");

        // Nothing prepared for this statement.
        let unprepared = backend.describe_param(id, 9, 1);
        assert!(!unprepared.success);
        assert_eq!(unprepared.sql_state, "HY010");
    }

    #[test]
    fn catalog_calls_are_hyc00() {
        let (mut backend, id) = connected();
        let replies = [
            backend.get_tables(id, 1, &Default::default(), 0),
            backend.get_columns(id, 1, &Default::default(), 0),
            backend.get_primary_keys(id, 1, &Default::default(), 0),
            backend.get_foreign_keys(id, 1, &Default::default(), 0),
            backend.get_statistics(id, 1, &Default::default(), 0),
            backend.get_special_columns(id, 1, &Default::default(), 0),
            backend.get_procedures(id, 1, &Default::default(), 0),
            backend.get_procedure_columns(id, 1, &Default::default(), 0),
            backend.get_table_privileges(id, 1, &Default::default(), 0),
            backend.get_column_privileges(id, 1, &Default::default(), 0),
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
            let reply = backend.set_attribute(id, 1, attribute, value.clone());
            assert!(!reply.success, "statement set {attribute}");
            assert_eq!(reply.sql_state, "HYC00", "statement set {attribute}");
            assert!(!reply.error_message.is_empty(), "statement set {attribute}");

            let reply = backend.get_attribute(id, 1, attribute);
            assert!(!reply.success, "statement get {attribute}");
            assert_eq!(reply.sql_state, "HYC00", "statement get {attribute}");
            assert!(!reply.error_message.is_empty(), "statement get {attribute}");

            let reply = backend.set_connection_attribute(id, attribute, value.clone());
            assert!(!reply.success, "connection set {attribute}");
            assert_eq!(reply.sql_state, "HYC00", "connection set {attribute}");
            assert!(
                !reply.error_message.is_empty(),
                "connection set {attribute}"
            );

            let reply = backend.get_connection_attribute(id, attribute);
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
        let reply = backend.fetch(id, 1, 0);
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HYC00");
        assert!(!reply.error_message.is_empty());
    }

    #[test]
    fn lifecycle_get_info_reports_dbms_name_and_version() {
        let (mut backend, id) = connected();
        for (info_type, expected) in [(17, "flex-odbc CSV sample"), (18, "0.1.0")] {
            let reply = backend.get_info(id, info_type);
            assert!(reply.success, "info type {info_type}");
            match reply.value {
                Some(get_info_response::Value::Text(text)) => assert_eq!(text, expected),
                other => panic!("expected text for info type {info_type}, got {other:?}"),
            }
        }
        let reply = backend.get_info(id, 9999);
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HYC00");

        let mut unconnected = crate::test_support::backend();
        let id = unconnected.alloc_connect().connection_id;
        assert_eq!(unconnected.get_info(id, 17).sql_state, "08003");
        assert_eq!(unconnected.get_info(99, 17).sql_state, "08003");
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
    fn free_cursor_and_free_stmt_release_the_cursor() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .exec_direct(id, 1, CUSTOMER_TYPES_SQL, &[], 0)
                .success
        );
        assert!(backend.free_cursor(id, 1).success);
        assert_eq!(backend.fetch(id, 1, 0).sql_state, "HYC00");
        assert!(backend.free_stmt(id, 1).success);
        assert_eq!(backend.fetch(id, 1, 0).sql_state, "HYC00");
    }

    #[test]
    fn more_results_is_no_data_and_releases_the_cursor() {
        let (mut backend, id) = connected();
        assert!(
            backend
                .exec_direct(id, 1, CUSTOMER_TYPES_SQL, &[], 0)
                .success
        );
        let reply = backend.more_results(id, 1, 0);
        assert_eq!(reply.status, OperationStatus::NoData as i32);
        assert_eq!(backend.fetch(id, 1, 0).sql_state, "HYC00");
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
        let reply = backend.exec_direct(id, 1, CUSTOMER_TYPES_SQL, &[], 1000);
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
        backend.set_cancel(token.flag());

        let reply = backend.exec_direct(id, 1, CUSTOMER_TYPES_SQL, &[], 1000);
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
            let reply = backend.fetch(id, statement, 0);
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
        let reply = backend.get_type_info(id, 1, 0, 0);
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

        let integer = backend.get_type_info(id, 2, 4, 0);
        assert!(integer.success);
        let page = integer.page.expect("the integer row");
        assert_eq!(page.rows.len(), 1);
        assert!(!page.has_more);
        assert_eq!(text_cell(&page.rows[0].cells[0]), "integer");

        let unsupported = backend.get_type_info(id, 3, -11, 0);
        assert!(unsupported.success);
        let result = unsupported.result.expect("empty result metadata");
        assert_eq!(result.columns.len(), 19);
        let page = unsupported.page.expect("the empty page");
        assert!(page.rows.is_empty());
        assert_eq!(page.row_count, 0);

        let invalid = backend.get_type_info(id, 4, 9999, 0);
        assert!(!invalid.success);
        assert_eq!(invalid.sql_state, "HY004");

        let disconnected = backend.get_type_info(999, 5, 0, 0);
        assert!(!disconnected.success);
        assert_eq!(disconnected.sql_state, "08003");
    }

    #[test]
    fn get_type_info_odbc2_family() {
        let (mut backend, id) = connected();
        assert!(backend.set_env_attr(SQL_ATTR_ODBC_VERSION, 2).success);
        let reply = backend.get_type_info(id, 1, 0, 0);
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
        let reply = backend.get_type_info(id, 1, 0, 4);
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

        let bookmarked = backend.fetch_at(id, 1, 2, 0, 3, 0);
        assert!(bookmarked.success, "{}", bookmarked.error_message);
        let page = bookmarked.page.expect("the bookmarked page");
        assert_eq!(page.first_row, 3);
        assert_eq!(page.rows.len(), 2);
        assert!(page.has_more);
        assert_eq!(
            page.rows.iter().map(|row| row.bookmark).collect::<Vec<_>>(),
            vec![3, 4]
        );

        let invalid = backend.fetch_at(id, 1, 2, 0, 99, 0);
        assert!(!invalid.success);
        assert_eq!(invalid.sql_state, "HY111");

        // A successful type-info call clears the prepared marker.
        assert!(backend.prepare(id, 2, "select ?").success);
        assert!(backend.get_type_info(id, 2, 0, 0).success);
        let describe = backend.describe_param(id, 2, 1);
        assert!(!describe.success);
        assert_eq!(describe.sql_state, "HY010");
    }
}
