//! Sidecar mode and wire-operation parsing.
//!
//! `MOCK_SIDECAR_MODE` is parsed once into [`Mode`] at startup; the dispatch
//! and handler code matches the enum instead of comparing strings.

use flex_odbc_proto::request;

/// A wire operation name, used by the mode suffix families and the report
/// request name mapping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operation {
    Hello,
    AllocEnv,
    FreeEnv,
    SetEnvAttr,
    AllocConnect,
    Connect,
    BrowseConnect,
    Disconnect,
    FreeConnect,
    GetInfo,
    GetTypeInfo,
    GetTables,
    GetColumns,
    GetPrimaryKeys,
    GetForeignKeys,
    GetStatistics,
    GetSpecialColumns,
    GetProcedures,
    GetProcedureColumns,
    GetTablePrivileges,
    GetColumnPrivileges,
    AuthConfig,
    RefreshAuth,
    DescribeParam,
    SetAttribute,
    GetAttribute,
    ExecDirect,
    Prepare,
    Execute,
    Fetch,
    FreeStmt,
    FreeCursor,
    MoreResults,
    SetPos,
    Bulk,
    Enumerate,
    EndTran,
    Cancel,
    Unknown,
}

impl Operation {
    /// Parse a mode suffix, whose words use hyphens (`get-tables`), to the
    /// wire operation name (`get_tables`). An unknown suffix names no
    /// operation.
    fn parse_mode_suffix(suffix: &str) -> Self {
        match suffix.replace('-', "_").as_str() {
            "hello" => Self::Hello,
            "alloc_env" => Self::AllocEnv,
            "free_env" => Self::FreeEnv,
            "set_env_attr" => Self::SetEnvAttr,
            "alloc_connect" => Self::AllocConnect,
            "connect" => Self::Connect,
            "browse_connect" => Self::BrowseConnect,
            "disconnect" => Self::Disconnect,
            "free_connect" => Self::FreeConnect,
            "get_info" => Self::GetInfo,
            "get_type_info" => Self::GetTypeInfo,
            "get_tables" => Self::GetTables,
            "get_columns" => Self::GetColumns,
            "get_primary_keys" => Self::GetPrimaryKeys,
            "get_foreign_keys" => Self::GetForeignKeys,
            "get_statistics" => Self::GetStatistics,
            "get_special_columns" => Self::GetSpecialColumns,
            "get_procedures" => Self::GetProcedures,
            "get_procedure_columns" => Self::GetProcedureColumns,
            "get_table_privileges" => Self::GetTablePrivileges,
            "get_column_privileges" => Self::GetColumnPrivileges,
            "auth_config" => Self::AuthConfig,
            "refresh_auth" => Self::RefreshAuth,
            "describe_param" => Self::DescribeParam,
            "set_attribute" => Self::SetAttribute,
            "get_attribute" => Self::GetAttribute,
            "exec_direct" => Self::ExecDirect,
            "prepare" => Self::Prepare,
            "execute" => Self::Execute,
            "fetch" => Self::Fetch,
            "free_stmt" => Self::FreeStmt,
            "free_cursor" => Self::FreeCursor,
            "more_results" => Self::MoreResults,
            "set_pos" => Self::SetPos,
            "bulk" => Self::Bulk,
            "enumerate" => Self::Enumerate,
            "end_tran" => Self::EndTran,
            "cancel" => Self::Cancel,
            _ => Self::Unknown,
        }
    }

    /// The request name logged in `request <name>` report lines.
    pub(crate) fn wire_name(self) -> &'static str {
        match self {
            Self::Hello => "hello",
            Self::AllocEnv => "alloc_env",
            Self::FreeEnv => "free_env",
            Self::SetEnvAttr => "set_env_attr",
            Self::AllocConnect => "alloc_connect",
            Self::Connect => "connect",
            Self::BrowseConnect => "browse_connect",
            Self::Disconnect => "disconnect",
            Self::FreeConnect => "free_connect",
            Self::GetInfo => "get_info",
            Self::GetTypeInfo => "get_type_info",
            Self::GetTables => "get_tables",
            Self::GetColumns => "get_columns",
            Self::GetPrimaryKeys => "get_primary_keys",
            Self::GetForeignKeys => "get_foreign_keys",
            Self::GetStatistics => "get_statistics",
            Self::GetSpecialColumns => "get_special_columns",
            Self::GetProcedures => "get_procedures",
            Self::GetProcedureColumns => "get_procedure_columns",
            Self::GetTablePrivileges => "get_table_privileges",
            Self::GetColumnPrivileges => "get_column_privileges",
            Self::AuthConfig => "auth_config",
            Self::RefreshAuth => "refresh_auth",
            Self::DescribeParam => "describe_param",
            Self::SetAttribute => "set_attribute",
            Self::GetAttribute => "get_attribute",
            Self::ExecDirect => "exec_direct",
            Self::Prepare => "prepare",
            Self::Execute => "execute",
            Self::Fetch => "fetch",
            Self::FreeStmt => "free_stmt",
            Self::FreeCursor => "free_cursor",
            Self::MoreResults => "more_results",
            Self::SetPos => "set_pos",
            Self::Bulk => "bulk",
            Self::Enumerate => "enumerate",
            Self::EndTran => "end_tran",
            Self::Cancel => "cancel",
            Self::Unknown => "",
        }
    }

    /// Whether the operation is one an `async-hold` mode may hold.
    fn is_async_capable(self) -> bool {
        ASYNC_HOLD_OPERATIONS.contains(&self)
    }
}

/// The request names an `async-hold` mode may hold: the async-capable
/// operations from the host specification.
pub(crate) const ASYNC_HOLD_OPERATIONS: [Operation; 16] = [
    Operation::ExecDirect,
    Operation::Prepare,
    Operation::Execute,
    Operation::MoreResults,
    Operation::Fetch,
    Operation::DescribeParam,
    Operation::GetTables,
    Operation::GetColumns,
    Operation::GetPrimaryKeys,
    Operation::GetForeignKeys,
    Operation::GetStatistics,
    Operation::GetSpecialColumns,
    Operation::GetProcedures,
    Operation::GetProcedureColumns,
    Operation::GetTablePrivileges,
    Operation::GetColumnPrivileges,
];

/// Map a request body to its wire operation.
pub(crate) fn request_operation(body: &request::Body) -> Operation {
    match body {
        request::Body::Hello(_) => Operation::Hello,
        request::Body::AllocEnv(_) => Operation::AllocEnv,
        request::Body::FreeEnv(_) => Operation::FreeEnv,
        request::Body::SetEnvAttr(_) => Operation::SetEnvAttr,
        request::Body::AllocConnect(_) => Operation::AllocConnect,
        request::Body::Connect(_) => Operation::Connect,
        request::Body::BrowseConnect(_) => Operation::BrowseConnect,
        request::Body::Disconnect(_) => Operation::Disconnect,
        request::Body::FreeConnect(_) => Operation::FreeConnect,
        request::Body::GetInfo(_) => Operation::GetInfo,
        request::Body::GetTypeInfo(_) => Operation::GetTypeInfo,
        request::Body::GetTables(_) => Operation::GetTables,
        request::Body::GetColumns(_) => Operation::GetColumns,
        request::Body::GetPrimaryKeys(_) => Operation::GetPrimaryKeys,
        request::Body::GetForeignKeys(_) => Operation::GetForeignKeys,
        request::Body::GetStatistics(_) => Operation::GetStatistics,
        request::Body::GetSpecialColumns(_) => Operation::GetSpecialColumns,
        request::Body::GetProcedures(_) => Operation::GetProcedures,
        request::Body::GetProcedureColumns(_) => Operation::GetProcedureColumns,
        request::Body::GetTablePrivileges(_) => Operation::GetTablePrivileges,
        request::Body::GetColumnPrivileges(_) => Operation::GetColumnPrivileges,
        request::Body::AuthConfig(_) => Operation::AuthConfig,
        request::Body::RefreshAuth(_) => Operation::RefreshAuth,
        request::Body::DescribeParam(_) => Operation::DescribeParam,
        request::Body::SetAttribute(_) => Operation::SetAttribute,
        request::Body::GetAttribute(_) => Operation::GetAttribute,
        request::Body::ExecDirect(_) => Operation::ExecDirect,
        request::Body::Prepare(_) => Operation::Prepare,
        request::Body::Execute(_) => Operation::Execute,
        request::Body::Fetch(_) => Operation::Fetch,
        request::Body::FreeStmt(_) => Operation::FreeStmt,
        request::Body::FreeCursor(_) => Operation::FreeCursor,
        request::Body::MoreResults(_) => Operation::MoreResults,
        request::Body::SetPos(_) => Operation::SetPos,
        request::Body::Bulk(_) => Operation::Bulk,
        request::Body::Enumerate(_) => Operation::Enumerate,
        request::Body::EndTran(_) => Operation::EndTran,
        request::Body::Cancel(_) => Operation::Cancel,
    }
}

/// The fixture mode, parsed once from `MOCK_SIDECAR_MODE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Ok,
    RawSql,
    Bench,
    BenchFloor,
    Fail,
    ConnectFailOnce,
    ConnectSuccessWithInfo,
    ExecFail,
    ExecNoData,
    ExecSuccessWithInfo,
    ExecSuccessWithInfoAffected,
    ExecAffectedRowsOverflow,
    ExecuteFail,
    ExecuteNoData,
    ExecuteMalformedStaticPage,
    PrepareFail,
    StaticMalformedRowCount,
    StaticMalformedFirstRow,
    ExecMalformedCell,
    TablesFail,
    TablesNoResult,
    TablesNoResultWithInfo,
    TablesNoPage,
    ColumnsFail,
    ColumnsNoResult,
    ColumnsNoResultWithInfo,
    ColumnsNoPage,
    ColumnsBatches,
    PrimaryKeysFail,
    ForeignKeysFail,
    StatisticsFail,
    SpecialColumnsFail,
    ProceduresFail,
    TablePrivilegesFail,
    ColumnPrivilegesFail,
    ProcedureColumnsFail,
    TypeInfoFail,
    TypeInfoNoResult,
    TypeInfoNoPage,
    TypeInfoMalformedPage,
    TypeInfoMalformedStaticPage,
    TypeInfoWrongBody,
    TypeInfoDistinct,
    TypeInfoStatic,
    TypeInfoExtraColumn,
    TypeInfoWarn,
    GetInfoFail,
    GetInfoMalformed,
    BrowseFail,
    BrowseWrongBody,
    BrowseDie,
    WrongRequestId,
    NoResponseBody,
    AllocEnvFail,
    BadVersion,
    DieAfterEnv,
    DieAfterConnect,
    DieAfterPrepare,
    DieAfterExecute,
    MoreResultsFail,
    MoreResultsWrongBody,
    MoreResultsEmpty,
    FreeStmtFail,
    FreeCursorFail,
    FreeConnectFail,
    DisconnectAndFreeConnectFail,
    DisconnectWrongBody,
    DisconnectFail,
    FetchBatches,
    FetchWrongBody,
    FetchSuccessNoPage,
    ExecDirectWrongBody,
    DescribeParamMalformed,
    Slow,
    SetAttributeFail,
    GetAttributeFail,
    EndTranFail,
    NoStaticCursor,
    NoBookmarks,
    NoOutputParameters,
    SetPos,
    Bulk,
    CancelHang,
    CancelScan,
    Cancel(Operation),
    Hang(Option<Operation>),
    AsyncHold(Option<Operation>),
    AuthNone,
    AuthMaterialOnly,
    AuthConfigOnly,
    AuthBoth,
    AuthConfigEmpty,
    AuthConfigFail,
    AuthConfigMalformed,
    AuthConfigHang,
    AuthReject,
    AuthRecord,
    AuthRejectNoRefresh,
    AuthRefresh,
    AuthRefreshReject,
    AuthRefreshMalformed,
    AuthRefreshClosed,
    AuthRefreshHang,
    AuthRefreshCancel,
    AuthUnknown { refresh: bool },
    Close,
}

impl Mode {
    /// Parse `MOCK_SIDECAR_MODE`. An unrecognized mode behaves like `ok`
    /// except that the `hang-`, `async-hold-`, `cancel-`, and `auth-` prefix
    /// families keep matching as before.
    pub(crate) fn parse(value: &str) -> Self {
        match value {
            "ok" => Self::Ok,
            "raw-sql" => Self::RawSql,
            "bench" => Self::Bench,
            "bench-floor" => Self::BenchFloor,
            "fail" => Self::Fail,
            "connect-fail-once" => Self::ConnectFailOnce,
            "connect-success-with-info" => Self::ConnectSuccessWithInfo,
            "exec-fail" => Self::ExecFail,
            "exec-no-data" => Self::ExecNoData,
            "exec-success-with-info" => Self::ExecSuccessWithInfo,
            "exec-success-with-info-affected" => Self::ExecSuccessWithInfoAffected,
            "exec-affected-rows-overflow" => Self::ExecAffectedRowsOverflow,
            "execute-fail" => Self::ExecuteFail,
            "execute-no-data" => Self::ExecuteNoData,
            "execute-malformed-static-page" => Self::ExecuteMalformedStaticPage,
            "prepare-fail" => Self::PrepareFail,
            "static-malformed-row-count" => Self::StaticMalformedRowCount,
            "static-malformed-first-row" => Self::StaticMalformedFirstRow,
            "exec-malformed-cell" => Self::ExecMalformedCell,
            "tables-fail" => Self::TablesFail,
            "tables-no-result" => Self::TablesNoResult,
            "tables-no-result-with-info" => Self::TablesNoResultWithInfo,
            "tables-no-page" => Self::TablesNoPage,
            "columns-fail" => Self::ColumnsFail,
            "columns-no-result" => Self::ColumnsNoResult,
            "columns-no-result-with-info" => Self::ColumnsNoResultWithInfo,
            "columns-no-page" => Self::ColumnsNoPage,
            "columns-batches" => Self::ColumnsBatches,
            "primary-keys-fail" => Self::PrimaryKeysFail,
            "foreign-keys-fail" => Self::ForeignKeysFail,
            "statistics-fail" => Self::StatisticsFail,
            "special-columns-fail" => Self::SpecialColumnsFail,
            "procedures-fail" => Self::ProceduresFail,
            "table-privileges-fail" => Self::TablePrivilegesFail,
            "column-privileges-fail" => Self::ColumnPrivilegesFail,
            "procedure-columns-fail" => Self::ProcedureColumnsFail,
            "type-info-fail" => Self::TypeInfoFail,
            "type-info-no-result" => Self::TypeInfoNoResult,
            "type-info-no-page" => Self::TypeInfoNoPage,
            "type-info-malformed-page" => Self::TypeInfoMalformedPage,
            "type-info-malformed-static-page" => Self::TypeInfoMalformedStaticPage,
            "type-info-wrong-body" => Self::TypeInfoWrongBody,
            "type-info-distinct" => Self::TypeInfoDistinct,
            "type-info-static" => Self::TypeInfoStatic,
            "type-info-extra-column" => Self::TypeInfoExtraColumn,
            "type-info-warn" => Self::TypeInfoWarn,
            "get-info-fail" => Self::GetInfoFail,
            "get-info-malformed" => Self::GetInfoMalformed,
            "browse-fail" => Self::BrowseFail,
            "browse-wrong-body" => Self::BrowseWrongBody,
            "browse-die" => Self::BrowseDie,
            "wrong-request-id" => Self::WrongRequestId,
            "no-response-body" => Self::NoResponseBody,
            "alloc-env-fail" => Self::AllocEnvFail,
            "bad-version" => Self::BadVersion,
            "die-after-env" => Self::DieAfterEnv,
            "die-after-connect" => Self::DieAfterConnect,
            "die-after-prepare" => Self::DieAfterPrepare,
            "die-after-execute" => Self::DieAfterExecute,
            "more-results-fail" => Self::MoreResultsFail,
            "more-results-wrong-body" => Self::MoreResultsWrongBody,
            "more-results-empty" => Self::MoreResultsEmpty,
            "free-stmt-fail" => Self::FreeStmtFail,
            "free-cursor-fail" => Self::FreeCursorFail,
            "free-connect-fail" => Self::FreeConnectFail,
            "disconnect-and-free-connect-fail" => Self::DisconnectAndFreeConnectFail,
            "disconnect-wrong-body" => Self::DisconnectWrongBody,
            "disconnect-fail" => Self::DisconnectFail,
            "fetch-batches" => Self::FetchBatches,
            "fetch-wrong-body" => Self::FetchWrongBody,
            "fetch-success-no-page" => Self::FetchSuccessNoPage,
            "exec-direct-wrong-body" => Self::ExecDirectWrongBody,
            "describe-param-malformed" => Self::DescribeParamMalformed,
            "slow" => Self::Slow,
            "set-attribute-fail" => Self::SetAttributeFail,
            "get-attribute-fail" => Self::GetAttributeFail,
            "end-tran-fail" => Self::EndTranFail,
            "no-static-cursor" => Self::NoStaticCursor,
            "no-bookmarks" => Self::NoBookmarks,
            "no-output-parameters" => Self::NoOutputParameters,
            "set-pos" => Self::SetPos,
            "bulk" => Self::Bulk,
            "cancel-hang" => Self::CancelHang,
            "cancel-scan" => Self::CancelScan,
            "hang" => Self::Hang(None),
            "async-hold" => Self::AsyncHold(None),
            "auth-none" => Self::AuthNone,
            "auth-material-only" => Self::AuthMaterialOnly,
            "auth-config-only" => Self::AuthConfigOnly,
            "auth-both" => Self::AuthBoth,
            "auth-config-empty" => Self::AuthConfigEmpty,
            "auth-config-fail" => Self::AuthConfigFail,
            "auth-config-malformed" => Self::AuthConfigMalformed,
            "auth-config-hang" => Self::AuthConfigHang,
            "auth-reject" => Self::AuthReject,
            "auth-record" => Self::AuthRecord,
            "auth-reject-no-refresh" => Self::AuthRejectNoRefresh,
            "auth-refresh" => Self::AuthRefresh,
            "auth-refresh-reject" => Self::AuthRefreshReject,
            "auth-refresh-malformed" => Self::AuthRefreshMalformed,
            "auth-refresh-closed" => Self::AuthRefreshClosed,
            "auth-refresh-hang" => Self::AuthRefreshHang,
            "auth-refresh-cancel" => Self::AuthRefreshCancel,
            "close" => Self::Close,
            _ => {
                if let Some(suffix) = value.strip_prefix("hang-") {
                    Self::Hang(Some(Operation::parse_mode_suffix(suffix)))
                } else if let Some(suffix) = value.strip_prefix("async-hold-") {
                    Self::AsyncHold(Some(Operation::parse_mode_suffix(suffix)))
                } else if let Some(suffix) = value.strip_prefix("cancel-") {
                    Self::Cancel(Operation::parse_mode_suffix(suffix))
                } else if value.starts_with("auth-refresh") {
                    Self::AuthUnknown { refresh: true }
                } else if value.starts_with("auth-") {
                    Self::AuthUnknown { refresh: false }
                } else {
                    Self::Ok
                }
            }
        }
    }

    pub(crate) fn is_close(self) -> bool {
        matches!(self, Self::Close)
    }

    /// Whether this is the generic `hang` mode (all post-handshake requests).
    pub(crate) fn is_hang_all(self) -> bool {
        matches!(self, Self::Hang(None))
    }

    /// Whether a `hang-<operation>` mode names `operation`.
    pub(crate) fn hang_matches(self, operation: Operation) -> bool {
        matches!(self, Self::Hang(Some(target)) if target == operation)
    }

    /// Whether this is `async-hold` or `async-hold-<operation>`.
    pub(crate) fn is_async_hold(self) -> bool {
        matches!(self, Self::AsyncHold(_))
    }

    /// Whether an `async-hold` mode holds `operation`. Non-async-capable
    /// operations are never held; a malformed suffix names a mode but matches
    /// no operation.
    pub(crate) fn async_hold_matches(self, operation: Operation) -> bool {
        if !operation.is_async_capable() {
            return false;
        }
        match self {
            Self::AsyncHold(None) => true,
            Self::AsyncHold(Some(target)) => target == operation,
            _ => false,
        }
    }

    /// The operation named by a `cancel-<operation>` mode, if any.
    pub(crate) fn cancel_operation(self) -> Option<Operation> {
        match self {
            Self::Cancel(operation) => Some(operation),
            _ => None,
        }
    }

    pub(crate) fn is_cancel_hang(self) -> bool {
        matches!(self, Self::CancelHang)
    }

    pub(crate) fn is_cancel_scan(self) -> bool {
        matches!(self, Self::CancelScan)
    }

    /// Whether the mode is any `cancel-*` mode.
    pub(crate) fn is_cancel_mode(self) -> bool {
        matches!(self, Self::CancelHang | Self::CancelScan | Self::Cancel(_))
    }

    /// Whether the mode is any `auth-*` mode.
    pub(crate) fn is_auth_mode(self) -> bool {
        matches!(
            self,
            Self::AuthNone
                | Self::AuthMaterialOnly
                | Self::AuthConfigOnly
                | Self::AuthBoth
                | Self::AuthConfigEmpty
                | Self::AuthConfigFail
                | Self::AuthConfigMalformed
                | Self::AuthConfigHang
                | Self::AuthReject
                | Self::AuthRecord
                | Self::AuthRejectNoRefresh
                | Self::AuthRefresh
                | Self::AuthRefreshReject
                | Self::AuthRefreshMalformed
                | Self::AuthRefreshClosed
                | Self::AuthRefreshHang
                | Self::AuthRefreshCancel
                | Self::AuthUnknown { .. }
        )
    }

    /// Whether the mode advertises and answers mid-session `refresh_auth`.
    pub(crate) fn is_refresh_mode(self) -> bool {
        matches!(
            self,
            Self::AuthRefresh
                | Self::AuthRefreshReject
                | Self::AuthRefreshMalformed
                | Self::AuthRefreshClosed
                | Self::AuthRefreshHang
                | Self::AuthRefreshCancel
                | Self::AuthUnknown { refresh: true }
        )
    }

    pub(crate) fn is_auth_none(self) -> bool {
        matches!(self, Self::AuthNone)
    }

    /// The hello capability bits each auth mode advertises (README auth
    /// modes).
    pub(crate) fn auth_bits(self) -> (bool, bool) {
        match self {
            Self::AuthNone => (false, false),
            Self::AuthMaterialOnly => (true, false),
            Self::AuthConfigOnly => (false, true),
            Self::AuthBoth
            | Self::AuthConfigEmpty
            | Self::AuthConfigFail
            | Self::AuthConfigMalformed
            | Self::AuthConfigHang
            | Self::AuthReject
            | Self::AuthRecord
            | Self::AuthRejectNoRefresh
            | Self::AuthRefresh
            | Self::AuthRefreshReject
            | Self::AuthRefreshMalformed
            | Self::AuthRefreshClosed
            | Self::AuthRefreshHang
            | Self::AuthRefreshCancel
            | Self::AuthUnknown { .. } => (true, true),
            // Every non-auth mode advertises material only; `auth-none` above
            // is the no-bits mode. Certificate and integrated bits still
            // require an `auth-*` mode in the hello handler.
            _ => (true, false),
        }
    }

    /// Whether an auth config reply carries the scripted methods.
    pub(crate) fn auth_config_methods(self) -> bool {
        matches!(
            self,
            Self::AuthBoth
                | Self::AuthReject
                | Self::AuthRecord
                | Self::AuthRejectNoRefresh
                | Self::AuthRefresh
                | Self::AuthRefreshReject
                | Self::AuthRefreshMalformed
                | Self::AuthRefreshClosed
                | Self::AuthRefreshHang
                | Self::AuthRefreshCancel
                | Self::AuthUnknown { refresh: true }
        )
    }

    /// Whether the mock advertises `HelloResponse.supports_raw_sql`: only the
    /// `raw-sql` mode opts out of host normalization (ADR 0022 §4).
    pub(crate) fn raw_sql_advertised(self) -> bool {
        matches!(self, Self::RawSql)
    }
}

/// How often `async-hold` polls for the release file or cancellation.
const ASYNC_HOLD_POLL: std::time::Duration = std::time::Duration::from_millis(5);
/// The longest an `async-hold` operation is withheld so teardown cannot hang.
pub(crate) const ASYNC_HOLD_CAP: std::time::Duration = std::time::Duration::from_secs(10);
/// The default `async-hold` hold when no release path is configured.
pub(crate) const ASYNC_HOLD_DEFAULT_DELAY: std::time::Duration =
    std::time::Duration::from_millis(500);

/// The report line appended when an `async-hold` operation is entered.
pub(crate) fn async_hold_entered_line(operation: &str) -> String {
    format!("async-hold entered {operation}")
}

/// The report line appended when an `async-hold` operation is released.
pub(crate) fn async_hold_released_line(operation: &str) -> String {
    format!("async-hold released {operation}")
}

/// Parse `MOCK_SIDECAR_ASYNC_DELAY_MS`; absent, empty, or invalid uses the
/// 500 ms default.
pub(crate) fn async_hold_delay(configured: Option<&str>) -> std::time::Duration {
    configured
        .and_then(|value| value.parse::<u64>().ok())
        .map(std::time::Duration::from_millis)
        .unwrap_or(ASYNC_HOLD_DEFAULT_DELAY)
}

/// Wait for an `async-hold` release: the release file when one is configured
/// (the delay is then ignored), otherwise the delay, bounded by `cap` and
/// stopped as soon as `cancelled` reports true.
pub(crate) fn wait_async_hold(
    release_path: Option<&std::path::Path>,
    delay: std::time::Duration,
    cap: std::time::Duration,
    cancelled: &dyn Fn() -> bool,
) {
    let started = std::time::Instant::now();
    loop {
        if cancelled() {
            return;
        }
        let released = match release_path {
            Some(path) => path.exists(),
            None => started.elapsed() >= delay,
        };
        if released || started.elapsed() >= cap {
            return;
        }
        std::thread::sleep(ASYNC_HOLD_POLL);
    }
}
