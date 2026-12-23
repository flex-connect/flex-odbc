//! Replays captured function baselines against a driver through `DriverApi`.
//!
//! The checked-in captures (`test-data/expected/function-baselines.json`) describe
//! call sequences as steps. This module turns a scenario back into the same
//! calls against flex-odbc — the linked library or a built DLL — and asserts
//! the outcomes with [`step_matches`].
//!
//! Replay policy (roadmap, orchestration protocol): only scenarios with
//! `replay == "flex" && portability == "portable"` run. `portability == "dm"`
//! captures are reference-only, because the Driver Manager screens those calls
//! before the driver sees them; `replay == "capture-only"` captures assert
//! server-specific behavior. A flex/portable scenario that cannot replay yet
//! must be listed in [`PENDING_REPLAY`] with a reason, or contain a call the
//! runner does not map yet; the classification tests in this module and the
//! coverage test in `test-harness/tests` fail otherwise.

use std::collections::BTreeSet;

use flex_odbc::odbc::convert::types::{
    SQL_C_BINARY, SQL_C_BIT, SQL_C_CHAR, SQL_C_DEFAULT, SQL_C_DOUBLE, SQL_C_FLOAT, SQL_C_GUID,
    SQL_C_INTERVAL_DAY, SQL_C_INTERVAL_DAY_TO_HOUR, SQL_C_INTERVAL_DAY_TO_MINUTE,
    SQL_C_INTERVAL_DAY_TO_SECOND, SQL_C_INTERVAL_HOUR, SQL_C_INTERVAL_HOUR_TO_MINUTE,
    SQL_C_INTERVAL_HOUR_TO_SECOND, SQL_C_INTERVAL_MINUTE, SQL_C_INTERVAL_MINUTE_TO_SECOND,
    SQL_C_INTERVAL_MONTH, SQL_C_INTERVAL_SECOND, SQL_C_INTERVAL_YEAR, SQL_C_INTERVAL_YEAR_TO_MONTH,
    SQL_C_NUMERIC, SQL_C_SBIGINT, SQL_C_SLONG, SQL_C_SSHORT, SQL_C_STINYINT, SQL_C_TYPE_DATE,
    SQL_C_TYPE_TIME, SQL_C_TYPE_TIMESTAMP, SQL_C_UBIGINT, SQL_C_ULONG, SQL_C_USHORT,
    SQL_C_UTINYINT, SQL_C_WCHAR,
};

use crate::function_baselines::{ActualOutcome, BaselineDocument, Scenario, Step, step_matches};
use crate::functions::{
    SQL_API_ALL_FUNCTIONS, SQL_API_ODBC3_ALL_FUNCTIONS, SQL_API_ODBC3_ALL_FUNCTIONS_SIZE,
    SQL_FALSE, SQL_TRUE, sql_func_exists,
};
use crate::parameter_baselines::{ParameterBinding, ParameterValue};
use crate::{
    BoundValue, DriverApi, FetchBookmarkSource, FilterArg, ParameterValuePointer,
    SQL_ATTR_APP_PARAM_DESC, SQL_ATTR_APP_ROW_DESC, SQL_ATTR_CONCURRENCY,
    SQL_ATTR_CURSOR_SCROLLABLE, SQL_ATTR_CURSOR_SENSITIVITY, SQL_ATTR_CURSOR_TYPE,
    SQL_ATTR_IMP_PARAM_DESC, SQL_ATTR_IMP_ROW_DESC, SQL_ATTR_MAX_ROWS, SQL_ATTR_ROW_ARRAY_SIZE,
    SQL_ATTR_ROW_BIND_TYPE, SQL_ATTR_ROW_NUMBER, SQL_ATTR_USE_BOOKMARKS, SQL_CLOSE,
    SQL_COLUMN_LENGTH, SQL_COLUMN_PRECISION, SQL_COLUMN_SCALE, SQL_DESC_ALLOC_TYPE,
    SQL_DESC_ARRAY_SIZE, SQL_DESC_ARRAY_STATUS_PTR, SQL_DESC_AUTO_UNIQUE_VALUE,
    SQL_DESC_BASE_COLUMN_NAME, SQL_DESC_BASE_TABLE_NAME, SQL_DESC_BIND_OFFSET_PTR,
    SQL_DESC_BIND_TYPE, SQL_DESC_CASE_SENSITIVE, SQL_DESC_CATALOG_NAME, SQL_DESC_CONCISE_TYPE,
    SQL_DESC_COUNT, SQL_DESC_DATA_PTR, SQL_DESC_DATETIME_INTERVAL_CODE, SQL_DESC_DISPLAY_SIZE,
    SQL_DESC_FIXED_PREC_SCALE, SQL_DESC_INDICATOR_PTR, SQL_DESC_LABEL, SQL_DESC_LENGTH,
    SQL_DESC_LITERAL_PREFIX, SQL_DESC_LITERAL_SUFFIX, SQL_DESC_LOCAL_TYPE_NAME, SQL_DESC_NAME,
    SQL_DESC_NULLABLE, SQL_DESC_NUM_PREC_RADIX, SQL_DESC_OCTET_LENGTH, SQL_DESC_OCTET_LENGTH_PTR,
    SQL_DESC_PARAMETER_TYPE, SQL_DESC_PRECISION, SQL_DESC_ROWS_PROCESSED_PTR, SQL_DESC_SCALE,
    SQL_DESC_SCHEMA_NAME, SQL_DESC_SEARCHABLE, SQL_DESC_TABLE_NAME, SQL_DESC_TYPE,
    SQL_DESC_TYPE_NAME, SQL_DESC_UNNAMED, SQL_DESC_UNSIGNED, SQL_DESC_UPDATABLE, SQL_DROP,
    SQL_ERROR, SQL_HANDLE_DBC, SQL_HANDLE_DESC, SQL_HANDLE_ENV, SQL_HANDLE_STMT, SQL_NEED_DATA,
    SQL_NULL_DATA, SQL_PARAM_INPUT, SQL_RESET_PARAMS, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO,
    SQL_UNBIND, SQLHANDLE, SQLHDBC, SQLHDESC, SQLHENV, SQLHSTMT, SQLINTEGER, SQLLEN, SQLPOINTER,
    SQLRETURN, SQLSMALLINT, SQLULEN, SQLUSMALLINT,
};

/// The connection string the replay uses for "default"/"given" connect steps.
/// The capture never records the SQL Server connection string (credentials),
/// so replay connects with its own; setup steps are not asserted, and every
/// assert step checks return code and SQLSTATE, not the string.
const DEFAULT_REPLAY_CONNECTION_STRING: &str = crate::DEFAULT_REPLAY_CONNECTION_STRING;

/// The scenario whose connect needs a registered `replay` user DSN so that
/// `DSN=replay;` resolves to a completed string longer than its output buffer.
#[cfg(windows)]
const REPLAY_DSN_SCENARIO: &str = "driver_connect_registered_dsn_truncated_output";

/// A temporary user DSN seeded under [`ODBCINI_ROOT_ENV`] for one scenario.
///
/// The fixture is installed before the scenario runs and restores the previous
/// root (and removes its registry tree) when it drops, so no other scenario
/// observes the data source.
#[cfg(windows)]
mod dsn_fixture {
    use std::collections::BTreeMap;
    use std::ffi::OsString;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use flex_odbc::platform::registry::{self, Root};
    use flex_odbc::setup_engine::dsn::ConnectionString;
    use flex_odbc::setup_engine::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};

    const DEFAULT_NAME: &str = "replay";
    const DEFAULT_DRIVER: &str = "flex-odbc";

    pub(crate) struct Fixture {
        previous: Option<OsString>,
        root: String,
    }

    impl Fixture {
        // Test fixture setup: a failure to seed the throwaway DSN means the
        // test environment is broken, so panicking is the intended report.
        #[allow(clippy::expect_used, clippy::panic)]
        pub(crate) fn install(configured: &str) -> Option<Self> {
            let parsed = ConnectionString::parse_lenient(configured);
            let name = parsed
                .get("DSN")
                .filter(|value| !value.is_empty())
                .unwrap_or(DEFAULT_NAME)
                .to_owned();
            let driver = parsed
                .get("DRIVER")
                .filter(|value| !value.is_empty())
                .unwrap_or(DEFAULT_DRIVER)
                .to_owned();
            let values: BTreeMap<String, String> = parsed
                .iter()
                .filter(|(key, _)| {
                    !key.eq_ignore_ascii_case("DSN") && !key.eq_ignore_ascii_case("DRIVER")
                })
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect();
            if OdbcIni::from_env().read_dsn(&name).ok().flatten().is_some() {
                return None;
            }

            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let root = format!(
                r"SOFTWARE\FlexOdbcTests\replay-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let previous = std::env::var_os(ODBCINI_ROOT_ENV);
            // SAFETY: the replay runner executes one scenario at a time in this
            // process, and the fixture restores the variable when it drops.
            unsafe { std::env::set_var(ODBCINI_ROOT_ENV, &root) };

            if OdbcIni::from_env()
                .write_dsn(Scope::User, &name, &driver, &values)
                .is_err()
            {
                registry::delete(Root::CurrentUser, &root).unwrap_or(());
                // SAFETY: as in the set above.
                unsafe {
                    match previous.as_ref() {
                        Some(value) => std::env::set_var(ODBCINI_ROOT_ENV, value),
                        None => std::env::remove_var(ODBCINI_ROOT_ENV),
                    }
                }
                panic!("could not seed the replay DSN");
            }

            Some(Self { previous, root })
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            registry::delete(Root::CurrentUser, &self.root).unwrap_or(());
            // SAFETY: as in `install`.
            unsafe {
                match self.previous.take() {
                    Some(value) => std::env::set_var(ODBCINI_ROOT_ENV, value),
                    None => std::env::remove_var(ODBCINI_ROOT_ENV),
                }
            }
        }
    }
}

/// Calls the runner can execute against today's `DriverApi` surface.
const SUPPORTED_CALLS: &[&str] = &[
    "SQLAllocHandle",
    "SQLSetEnvAttr",
    "SQLDriverConnect",
    "SQLConnect",
    "SQLDisconnect",
    "SQLFreeHandle",
    "SQLPrepare",
    "SQLExecDirect",
    "SQLExecDirectW",
    "SQLExecute",
    "SQLFreeStmt",
    "SQLMoreResults",
    "SQLCloseCursor",
    "SQLSetCursorName",
    "SQLSetCursorNameW",
    "SQLGetCursorName",
    "SQLGetCursorNameW",
    "SQLFetch",
    "SQLFetchScroll",
    "SQLExtendedFetch",
    "SQLBindCol",
    "SQLGetData",
    "SQLNumResultCols",
    "SQLNumParams",
    "SQLDescribeCol",
    "SQLDescribeParam",
    "SQLColAttribute",
    "SQLRowCount",
    "SQLGetInfo",
    "SQLGetFunctions",
    "SQLGetTypeInfo",
    "SQLTables",
    "SQLColumns",
    "SQLPrimaryKeys",
    "SQLForeignKeys",
    "SQLStatistics",
    "SQLSpecialColumns",
    "SQLProcedures",
    "SQLProcedureColumns",
    "SQLTablePrivileges",
    "SQLColumnPrivileges",
    "SQLNativeSql",
    "SQLNativeSqlW",
    "SQLGetDiagRec",
    "SQLGetDiagField",
    "SQLGetDescField",
    "SQLGetDescFieldW",
    "SQLGetDescRec",
    "SQLGetDescRecW",
    "SQLSetDescField",
    "SQLSetDescFieldW",
    "SQLSetDescRec",
    "SQLCopyDesc",
    "SQLGetStmtAttr",
    "SQLSetStmtAttr",
    "SQLBindParameter",
    "SQLParamData",
    "SQLPutData",
];

/// Every call name the capture catalog may contain. A flex/portable scenario
/// using a call outside `SUPPORTED_CALLS` is pending on that call landing;
/// anything not in this list at all is a catalog or runner bug.
const KNOWN_CALLS: &[&str] = &[
    "SQLAllocHandle",
    "SQLSetEnvAttr",
    "SQLDriverConnect",
    "SQLConnect",
    "SQLDisconnect",
    "SQLFreeHandle",
    "SQLGetDiagRec",
    "SQLGetDiagField",
    "SQLPrepare",
    "SQLExecDirect",
    "SQLExecDirectW",
    "SQLExecute",
    "SQLFreeStmt",
    "SQLMoreResults",
    "SQLFetch",
    "SQLFetchScroll",
    "SQLExtendedFetch",
    "SQLBindCol",
    "SQLGetData",
    "SQLCloseCursor",
    "SQLNumResultCols",
    "SQLNumParams",
    "SQLDescribeCol",
    "SQLDescribeParam",
    "SQLColAttribute",
    "SQLRowCount",
    "SQLGetInfo",
    "SQLGetFunctions",
    "SQLGetTypeInfo",
    "SQLTables",
    "SQLColumns",
    "SQLPrimaryKeys",
    "SQLForeignKeys",
    "SQLStatistics",
    "SQLProcedures",
    "SQLProcedureColumns",
    "SQLTablePrivileges",
    "SQLColumnPrivileges",
    "SQLSpecialColumns",
    "SQLSetCursorName",
    "SQLGetCursorName",
    "SQLSetCursorNameW",
    "SQLGetCursorNameW",
    "SQLNativeSql",
    "SQLNativeSqlW",
    // Descriptor field access, the implicit-descriptor handles, and parameter
    // binding: known call names the catalog may contain.
    "SQLGetDescField",
    "SQLGetDescFieldW",
    "SQLGetDescRec",
    "SQLGetDescRecW",
    "SQLGetStmtAttr",
    "SQLSetStmtAttr",
    "SQLBindParameter",
    "SQLSetDescField",
    "SQLSetDescFieldW",
    "SQLSetDescRec",
    "SQLCopyDesc",
    // Data-at-execution input parameters: known call names the catalog may
    // contain.
    "SQLParamData",
    "SQLPutData",
];

/// Every `SQLGetData` target type symbol the capture catalog may contain. A
/// flex/portable scenario using a target type outside this list is a catalog
/// or runner bug, not a pending conversion.
const KNOWN_TARGET_TYPES: &[&str] = &[
    "SQL_C_CHAR",
    "SQL_C_WCHAR",
    "SQL_C_BIT",
    "SQL_C_STINYINT",
    "SQL_C_UTINYINT",
    "SQL_C_SSHORT",
    "SQL_C_USHORT",
    "SQL_C_SLONG",
    "SQL_C_ULONG",
    "SQL_C_SBIGINT",
    "SQL_C_UBIGINT",
    "SQL_C_FLOAT",
    "SQL_C_DOUBLE",
    "SQL_C_TYPE_DATE",
    "SQL_C_TYPE_TIME",
    "SQL_C_TYPE_TIMESTAMP",
    "SQL_C_DEFAULT",
    "SQL_C_BINARY",
    "SQL_C_NUMERIC",
    "SQL_C_GUID",
    "SQL_C_INTERVAL_YEAR",
    "SQL_C_INTERVAL_MONTH",
    "SQL_C_INTERVAL_DAY",
    "SQL_C_INTERVAL_HOUR",
    "SQL_C_INTERVAL_MINUTE",
    "SQL_C_INTERVAL_SECOND",
    "SQL_C_INTERVAL_YEAR_TO_MONTH",
    "SQL_C_INTERVAL_DAY_TO_HOUR",
    "SQL_C_INTERVAL_DAY_TO_MINUTE",
    "SQL_C_INTERVAL_DAY_TO_SECOND",
    "SQL_C_INTERVAL_HOUR_TO_MINUTE",
    "SQL_C_INTERVAL_HOUR_TO_SECOND",
    "SQL_C_INTERVAL_MINUTE_TO_SECOND",
];

/// Flex/portable scenarios that cannot replay yet, with the reason the
/// coverage test reports. Every entry must name a real catalog scenario.
pub const PENDING_REPLAY: &[(&str, &str)] = &[
    (
        "set_env_attr_invalid_attribute",
        "known capture/host deviation: HY011 vs HY092 (docs/deferred.md)",
    ),
    (
        "connect_empty_connection_string",
        "known capture/host deviation: IM002 vs 08001 (docs/deferred.md)",
    ),
    (
        "diag_rec_iteration",
        "known capture/host deviation: HY011 vs HY092 on the invalid attribute step (docs/deferred.md)",
    ),
    (
        "get_desc_field_character_truncation",
        "SQLSRV32 reports the UTF-16 byte count (16) for a truncated ANSI SQL_DESC_TYPE_NAME; the host follows the reference and SQLColAttribute (8 ANSI bytes) (docs/deferred.md)",
    ),
    (
        "get_desc_field_header_defaults",
        "known capture/host deviation: SQL_DESC_ROWS_PROCESSED_PTR is IRD/IPD R/W with a null default in the reference; SQLSRV32 returns HY091 on the IPD and the host follows the reference (docs/deferred.md)",
    ),
    (
        "get_desc_field_header_with_rec_number",
        "known capture/host deviation: the reference says RecNumber is ignored for header fields; SQLSRV32 returns SQL_NO_DATA for ARD RecNumber 7 / SQL_DESC_COUNT and the host follows the reference and returns the header value (docs/deferred.md)",
    ),
    (
        "get_desc_field_w_header_defaults",
        "known capture/host deviation: SQL_DESC_ROWS_PROCESSED_PTR is IRD/IPD R/W with a null default in the reference; SQLSRV32 returns HY091 on the IPD and the host follows the reference (docs/deferred.md)",
    ),
    (
        "get_desc_field_w_header_with_rec_number",
        "known capture/host deviation: the reference says RecNumber is ignored for header fields; SQLSRV32 returns SQL_NO_DATA for ARD RecNumber 7 / SQL_DESC_COUNT and the host follows the reference and returns the header value (docs/deferred.md)",
    ),
    (
        "set_desc_field_ipd_name_character",
        "known capture/host deviation: SQLSRV32 rejects IPD SQL_DESC_NAME with HY092; the host follows the ODBC 3.5 reference and accepts the R/W field (docs/deferred.md)",
    ),
    (
        "set_desc_field_rows_processed_ptr_ird",
        "known capture/host deviation: SQLSRV32 rejects IRD SQL_DESC_ROWS_PROCESSED_PTR with HY016; the host follows the ODBC 3.5 reference and accepts the R/W field (docs/deferred.md)",
    ),
    (
        "set_desc_field_data_ptr_inconsistent_length",
        "known capture/host deviation: SQLSRV32 accepts an explicit application record's inconsistent SQL_DESC_DATA_PTR with SQL_SUCCESS; the host follows the ODBC 3.5 reference and returns HY021 (docs/deferred.md)",
    ),
    (
        "set_desc_field_ipd_data_ptr_inconsistent",
        "known capture/host deviation: SQLSRV32 accepts an inconsistent IPD record's SQL_DESC_DATA_PTR with SQL_SUCCESS; the host follows the ODBC 3.5 reference and returns HY021 (docs/deferred.md)",
    ),
    (
        "copy_desc_apd_to_ipd_data_ptr_inconsistent",
        "known capture/host deviation: SQLSRV32 accepts an APD SQL_C_SLONG (-16) record copied into an IPD with SQL_SUCCESS; the host follows the ODBC 3.5 reference's target SQL_DESC_DATA_PTR consistency check and returns HY021 (docs/deferred.md)",
    ),
    (
        "set_desc_field_w_ipd_name_bmp_accent",
        "known capture/host deviation: SQLSRV32 rejects wide IPD SQL_DESC_NAME with HY092; the host follows the ODBC 3.5 reference and stores the UTF-16LE BMP text (docs/deferred.md)",
    ),
    (
        "set_desc_field_w_ipd_name_surrogate_pair",
        "known capture/host deviation: SQLSRV32 rejects wide IPD SQL_DESC_NAME with HY092; the host follows the ODBC 3.5 reference and stores the UTF-16LE surrogate pair (docs/deferred.md)",
    ),
    (
        "set_desc_field_w_ipd_name_nts",
        "known capture/host deviation: SQLSRV32 rejects wide IPD SQL_DESC_NAME with HY092; the host follows the ODBC 3.5 reference and accepts SQL_NTS (docs/deferred.md)",
    ),
    (
        "set_desc_field_w_odd_character_buffer_length",
        "known capture/host deviation: SQLSRV32 rejects wide IPD SQL_DESC_NAME with HY092; the host follows the SQLGetDescFieldW byte-count precedent and accepts an odd byte BufferLength (docs/deferred.md)",
    ),
    (
        "set_desc_field_w_character_buffer_length_includes_terminator",
        "known capture/host deviation: SQLSRV32 rejects wide IPD SQL_DESC_NAME with HY092; the host follows the ODBC 3.5 reference and counts BufferLength in UTF-16LE bytes including the terminator (docs/deferred.md)",
    ),
    (
        "set_desc_field_num_prec_radix_application_descriptors",
        "known capture/host deviation: the reference marks SQL_DESC_NUM_PREC_RADIX R/W on the ARD/APD; SQLSRV32 returns HY091 and the host follows the reference and accepts the field (docs/deferred.md)",
    ),
    (
        "set_desc_field_num_prec_radix_ipd",
        "known capture/host deviation: the reference marks SQL_DESC_NUM_PREC_RADIX R/W on the IPD; SQLSRV32 returns HY091 and the host follows the reference and accepts the field (docs/deferred.md)",
    ),
    (
        "get_desc_rec_ird_after_prepare",
        "known capture/host deviation: SQLSRV32 returns SQL_DESC_LENGTH (10) for LengthPtr on the IRD; the host returns SQL_DESC_OCTET_LENGTH (4) per the reference, matching SQLGetDescField (docs/deferred.md)",
    ),
    (
        "get_desc_rec_ird_after_execute",
        "known capture/host deviation: SQLSRV32 returns SQL_DESC_LENGTH (10) for LengthPtr on the IRD; the host returns SQL_DESC_OCTET_LENGTH (4) per the reference, matching SQLGetDescField (docs/deferred.md)",
    ),
    (
        "get_desc_rec_ird_datetime_subtype",
        "known capture/host deviation: SQLSRV32 returns SQL_DESC_LENGTH (23) for LengthPtr on the IRD; the host returns SQL_DESC_OCTET_LENGTH (16) per the reference, matching SQLGetDescField (docs/deferred.md)",
    ),
    (
        "get_desc_rec_ird_after_prepared_close_cursor",
        "known capture/host deviation: SQLSRV32 returns SQL_DESC_LENGTH (10) for LengthPtr on the IRD; the host returns SQL_DESC_OCTET_LENGTH (4) per the reference, matching SQLGetDescField (docs/deferred.md)",
    ),
    (
        "get_desc_rec_ird_before_prepare",
        "known capture/host deviation: SQLSRV32 returns SQL_NO_DATA with no SQLSTATE for an unpopulated IRD; the host follows the reference and SQLGetDescField and returns HY007 (docs/deferred.md)",
    ),
    (
        "get_desc_rec_ird_after_close_cursor",
        "known capture/host deviation: SQLSRV32 returns SQL_NO_DATA with no SQLSTATE for an unpopulated IRD; the host follows the reference and SQLGetDescField and returns HY007 (docs/deferred.md)",
    ),
    (
        "get_desc_rec_negative_buffer_length",
        "known capture/host deviation: SQLSRV32/the Driver Manager returns HY009 for a negative BufferLength; the host follows the SQLGetDescField parity rule and returns HY090 (docs/deferred.md)",
    ),
    (
        "get_desc_rec_w_ird_metadata_after_execute",
        "known capture/host deviation: SQLSRV32 returns SQL_DESC_LENGTH (10) for LengthPtr on the IRD; the host returns SQL_DESC_OCTET_LENGTH (4) per the reference, matching SQLGetDescField (docs/deferred.md)",
    ),
    (
        "get_desc_rec_w_ird_datetime_subtype",
        "known capture/host deviation: SQLSRV32 returns SQL_DESC_LENGTH (23) for LengthPtr on the IRD; the host returns SQL_DESC_OCTET_LENGTH (16) per the reference, matching SQLGetDescField (docs/deferred.md)",
    ),
    (
        "get_desc_rec_w_ird_after_prepared_close_cursor",
        "known capture/host deviation: SQLSRV32 returns SQL_DESC_LENGTH (10) for LengthPtr on the IRD; the host returns SQL_DESC_OCTET_LENGTH (4) per the reference, matching SQLGetDescField (docs/deferred.md)",
    ),
    (
        "get_desc_rec_w_ird_before_prepare",
        "known capture/host deviation: SQLSRV32 returns SQL_NO_DATA with no SQLSTATE for an unpopulated IRD; the host follows the reference and SQLGetDescField and returns HY007 (docs/deferred.md)",
    ),
    (
        "get_desc_rec_w_ird_after_close_cursor",
        "known capture/host deviation: SQLSRV32 returns SQL_NO_DATA with no SQLSTATE for an unpopulated IRD; the host follows the reference and SQLGetDescField and returns HY007 (docs/deferred.md)",
    ),
    (
        "get_desc_rec_w_negative_buffer_length",
        "known capture/host deviation: SQLSRV32/the Driver Manager returns HY009 for a negative BufferLength; the host follows the SQLGetDescField parity rule and returns HY090 (docs/deferred.md)",
    ),
    (
        "get_desc_rec_bookmark_rec_number_application",
        "known capture/host deviation: SQLSRV32 returns 07009 for record 0 on the populated implicit ARD with bookmarks off; the host follows the ODBC 3.5 reference and ADR 0010 decision 14 and accepts the bookmark record (SQL_SUCCESS), while the APD record-0 07009 and explicit-descriptor SQL_SUCCESS legs still match (docs/deferred.md)",
    ),
    (
        "get_desc_rec_w_bookmark_rec_number_application",
        "known capture/host deviation: SQLSRV32 returns 07009 for record 0 on the populated implicit ARD with bookmarks off; the host follows the ODBC 3.5 reference and ADR 0010 decision 14 and accepts the bookmark record (SQL_SUCCESS), while the APD record-0 07009 and explicit-descriptor SQL_SUCCESS legs still match (docs/deferred.md)",
    ),
    (
        "set_desc_rec_implicit_apd_rec_zero",
        "known capture/host deviation: SQLSRV32 returns 07006 for record 0 on an implicitly allocated APD; the host follows the ODBC 3.5 reference and returns 07009 (docs/deferred.md)",
    ),
    (
        "set_desc_rec_implicit_ard_bookmark_rec_number",
        "known capture/host deviation: SQLSRV32 returns 07006 for record 0 on an implicitly allocated ARD with bookmarks off; the host accepts the bookmark record and returns SQL_SUCCESS (docs/deferred.md)",
    ),
    (
        "set_desc_rec_explicit_bookmark_rec_number",
        "known capture/host deviation: SQLSRV32 returns 07006 for record 0 on an explicitly allocated application descriptor; the host accepts the bookmark record and returns SQL_SUCCESS (docs/deferred.md)",
    ),
    (
        "set_desc_rec_inconsistent_length",
        "known capture/host deviation: SQLSRV32 accepts SQL_C_SLONG with octet length 2; the host follows the reference's SQL_DESC_DATA_PTR consistency check and returns HY021 (docs/deferred.md)",
    ),
    (
        "set_desc_rec_negative_length",
        "known capture/host deviation: SQLSRV32 accepts a negative octet length; the host follows the reference's SQL_DESC_DATA_PTR consistency check and returns HY021 (docs/deferred.md)",
    ),
    (
        "set_desc_rec_ipd_inconsistent_length",
        "known capture/host deviation: SQLSRV32 accepts an IPD SQL_INTEGER record with octet length 2; the host follows the reference's SQL_DESC_DATA_PTR consistency check and returns HY021 (docs/deferred.md)",
    ),
    (
        "set_cursor_type_keyset",
        "permanent capture deviation: SQLSRV32 supports keyset-driven cursors natively; flex per ADR 0010 substitutes the requested keyset-driven type with static when the sidecar supports it and returns 01S02 (docs/deferred.md)",
    ),
    (
        "set_cursor_type_dynamic",
        "permanent capture deviation: SQLSRV32 supports dynamic cursors natively; flex per ADR 0010 substitutes the requested dynamic type with static when the sidecar supports it and returns 01S02 (docs/deferred.md)",
    ),
    (
        "set_cursor_sensitivity_sensitive",
        "permanent capture deviation: SQLSRV32 accepts SQL_SENSITIVITY_SENSITIVE; flex per ADR 0010 returns HYC00 (docs/deferred.md)",
    ),
    (
        "set_concurrency_values",
        "permanent capture deviation: SQLSRV32 supports SQL_CONCUR_VALUES natively; flex per ADR 0010 substitutes read-only with 01S02 (docs/deferred.md)",
    ),
    (
        "set_concurrency_lock",
        "permanent capture deviation: SQLSRV32 supports SQL_CONCUR_LOCK natively; flex per ADR 0010 substitutes read-only with 01S02 (docs/deferred.md)",
    ),
    (
        "get_cursor_attrs_defaults",
        "known capture/host deviation: the default SQL_ATTR_CURSOR_SENSITIVITY is 1 in SQLSRV32 and 0 (SQL_UNSPECIFIED) in the reference; the host follows the reference (docs/deferred.md)",
    ),
    (
        "fetch_scroll_rows_fetched_zero_no_data",
        "permanent capture deviation: SQLSRV32 leaves SQL_ATTR_ROWS_FETCHED_PTR at 2 on SQL_NO_DATA; flex per the reference sets it to 0 (docs/deferred.md)",
    ),
    (
        "extended_fetch_ard_array_size",
        "permanent capture deviation: SQLSRV32 keeps SQL_ROWSET_SIZE separate from SQL_ATTR_ROW_ARRAY_SIZE and fetches one row; flex per ADR 0010 decision 7 aliases them and fetches two (docs/deferred.md)",
    ),
    (
        "extended_fetch_bind_offset_ignored",
        "permanent capture deviation: SQLSRV32 applies SQL_ATTR_ROW_BIND_OFFSET_PTR on SQLExtendedFetch; flex per the reference ignores it and writes customer_id 1 at the binding pointer (docs/deferred.md)",
    ),
    (
        "extended_fetch_all_rows_error",
        "capture deviation: SQLSRV32 reports 01S01 first for each failed row; flex per D4 ranks the row error (22002) before 01S01 (docs/deferred.md)",
    ),
    (
        "get_info_reserved_undefined_info_type",
        "known capture/host deviation: SQLSRV32 returns HYC00 for InfoType 999; the reference requires HY096 because 999 is in the ODBC-reserved low block 0-999 and ODBC 3.5 defines no InfoType 999 (docs/deferred.md)",
    ),
    (
        "set_cursor_name_quoted_case_variant",
        "known capture/host deviation: SQLSRV32 compares quoted cursor names case-insensitively (3C000); the host follows the reference's case-sensitive quoted-identifier rule (docs/deferred.md)",
    ),
    (
        "set_cursor_name_w_quoted_case_variant",
        "known capture/host deviation: SQLSRV32 compares quoted cursor names case-insensitively (3C000); the host follows the reference's case-sensitive quoted-identifier rule (docs/deferred.md)",
    ),
    (
        "get_data_default_wvarchar_deviation",
        "known capture deviation: SQLSRV32 resolves SQL_WVARCHAR's default C type to SQL_C_CHAR (ANSI 'Alice'); the reference default is SQL_C_WCHAR, which the host follows (docs/deferred.md)",
    ),
    (
        "get_data_null_new_targets",
        "known capture deviation: SQLSRV32 returns 07006 for SQL_C_GUID on a NULL INTEGER column; the reference handles NULL data before any conversion, so the host sets SQL_NULL_DATA and returns SQL_SUCCESS for every target (docs/deferred.md)",
    ),
    (
        "get_data_read_state_column_switch",
        "known capture deviation: SQLSRV32 returns 07009 when returning to an earlier column (it does not advertise SQL_GD_ANY_ORDER); the host advertises SQL_GD_ANY_ORDER and follows the reference's column-switch reset (docs/deferred.md)",
    ),
    (
        "get_data_read_state_character_targets",
        "known capture deviation: SQLSRV32 continues a character part read across SQL_C_CHAR -> SQL_C_WCHAR ('ice'); the host restarts per (column, target) as the reference's part-read state requires (docs/deferred.md)",
    ),
    (
        "bind_col_default_wvarchar_deviation",
        "known capture deviation: SQLSRV32 resolves SQL_WVARCHAR's default C type to SQL_C_CHAR (ANSI text); the reference default is SQL_C_WCHAR, which the host follows (docs/deferred.md)",
    ),
    (
        "more_results_zero_row_searched_dml",
        "known capture deviation: after SQLMoreResults positions on a zero-row intermediate searched DML, SQLSRV32 reports SQLRowCount SQL_SUCCESS/0; the reference says SQL_NO_DATA, which the host follows (docs/deferred.md)",
    ),
    (
        "bind_parameter_streamed_output_kinds",
        "capture deviation: SQLSRV32's Driver Manager rejects the ODBC 3.8 streamed kinds with HY105 even though the reference defines them; the host accepts the bind (SQL_SUCCESS) and implements the full streaming slice (SQL_PARAM_DATA_AVAILABLE, SQLParamData, SQLGetData on parameters, SQLMoreResults, deferred bound write-back), but the DM capture remains invalid (docs/deferred.md)",
    ),
    (
        "bind_parameter_null_value_ordinary_indicator",
        "capture/host deviation: SQLSRV32 binds a null ParameterValuePtr with an ordinary length indicator; the host reports HY009 (docs/deferred.md)",
    ),
    (
        "put_data_null_then_data",
        "capture deviation: the second SQLPutData after a SQL_NULL_DATA chunk returns SQL_NEED_DATA on SQLSRV32; the reference defines HY020, which the host follows (docs/deferred.md)",
    ),
    (
        "set_use_bookmarks_open_cursor",
        "capture deviation: SQLSRV32 returns HY024 for an invalid value on an open cursor; the host follows ADR 0010 decision 12 and returns 24000 before the value check (docs/deferred.md)",
    ),
    (
        "bind_bookmark_off",
        "capture deviation: SQLSRV32 accepts SQLBindCol(0) with bookmarks off; the host returns 07009 for column 0 per the plan (docs/deferred.md)",
    ),
    (
        "bind_bookmark_variable_target_mismatch",
        "capture deviation: SQLSRV32 returns HY003 where the reference and decision 12 require 07006 for a wrong column-0 C target (docs/deferred.md)",
    ),
    (
        "bind_bookmark_fixed_target_mismatch",
        "capture deviation: SQLSRV32 returns HY003 where the reference and decision 12 require 07006 for a wrong column-0 C target (docs/deferred.md)",
    ),
    (
        "bind_bookmark_variable_short_length",
        "capture deviation: SQLSRV32 returns 22001 when the bound variable-bookmark buffer is shorter than the bookmark maximum, the reference requires HY090 (docs/deferred.md)",
    ),
    (
        "bind_bookmark_variable_forward_only",
        "capture deviation: SQLSRV32 returns 07009 at fetch on a forward-only cursor, decision 12 writes SQL_NULL_DATA (docs/deferred.md)",
    ),
    (
        "fetch_scroll_static_bookmark_forward_only",
        "capture deviation: SQLSRV32 validates the literal bookmark and returns HY111 before the forward-only gate, the host returns HY106 per ADR 0010 decision 12 (docs/deferred.md)",
    ),
    (
        "get_data_bookmark_wrong_target",
        "capture deviation: SQLSRV32 returns 07006 where the reference's SQLGetData HY003 applies to a non-bookmark C target on column 0 (docs/deferred.md)",
    ),
    (
        "bind_parameter_execute_date",
        "capture deviation: SQLSRV32 rejects the SQL_TYPE_DATE parameter target with HYC00; the reference and the host implement the pair (docs/deferred.md)",
    ),
    (
        "bind_parameter_execute_time",
        "capture deviation: SQLSRV32 rejects the SQL_TYPE_TIME parameter target with HYC00; the reference and the host implement the pair (docs/deferred.md)",
    ),
    (
        "bind_parameter_execute_default_integer",
        "red-first: SQL_C_DEFAULT resolves to the bound SQL type's default C type (D8); the host currently answers HYC00. The coder removes this entry when D8 lands",
    ),
    (
        "bind_parameter_execute_default_varchar",
        "red-first: SQL_C_DEFAULT resolves to SQL_C_CHAR for SQL_VARCHAR (D8); the host currently answers HYC00. The coder removes this entry when D8 lands",
    ),
    (
        "bind_parameter_execute_default_decimal",
        "red-first: SQL_C_DEFAULT resolves to SQL_C_CHAR for SQL_DECIMAL (D8); the host currently answers HYC00. The coder removes this entry when D8 lands",
    ),
    (
        "bind_parameter_execute_default_double",
        "red-first: SQL_C_DEFAULT resolves to SQL_C_DOUBLE for SQL_DOUBLE (D8); the host currently answers HYC00. The coder removes this entry when D8 lands",
    ),
    (
        "bind_parameter_execute_default_float",
        "red-first: SQL_C_DEFAULT resolves to SQL_C_FLOAT for SQL_REAL (D8); the host currently answers HYC00. The coder removes this entry when D8 lands",
    ),
    (
        "bind_parameter_execute_default_timestamp",
        "red-first: SQL_C_DEFAULT resolves to SQL_C_TYPE_TIMESTAMP (D8); the host currently answers HYC00. The coder removes this entry when D8 lands",
    ),
    (
        "bind_parameter_execute_default_input_output",
        "red-first: SQL_C_DEFAULT on an input/output binding resolves before classification and writes back as the default C type (D8); the host currently answers HYC00. The coder removes this entry when D8 lands",
    ),
    (
        "bind_parameter_execute_default_output",
        "red-first: SQL_C_DEFAULT on an output binding resolves to SQL_C_SLONG for SQL_INTEGER and writes back (D8); the host currently answers HYC00. The coder removes this entry when D8 lands",
    ),
    (
        "bind_parameter_execute_output_binary",
        "red-first: the output write-back gate rejects SQL_C_BINARY with HYC00; it defers to to_c::convert, which produces the 4-byte little-endian integer image. The coder removes this entry when the gate lands",
    ),
    (
        "bind_parameter_execute_output_numeric",
        "red-first: the output write-back gate rejects SQL_C_NUMERIC with HYC00; after the gate lands, SQLSRV32 writes SQL_NUMERIC_STRUCT precision 38 for an integer source while the host writes the digit count 1 (driver-defined precision field, docs/deferred.md) — resolve before removing",
    ),
    (
        "bind_parameter_execute_output_guid",
        "red-first: the output write-back gate rejects SQL_C_GUID with HYC00; the mock and Java sample also need the usp_parameter_guid_echo procedure and a SQL_GUID output record before this can replay green",
    ),
];

/// Java-only deviations from the strict acceptance run, with the
/// owner-approved reason. This is a visibility list, not a skip:
/// [`replay_coverage`], the replay, and the strict acceptance path never read
/// it, so it never suppresses a scenario. The global [`PENDING_REPLAY`] holds
/// capture-versus-reference deviations and awaited replay data, never a
/// suppression of an implemented scenario.
pub const JAVA_PENDING: &[(&str, &str)] = &[];

/// Whether the replay policy admits a scenario.
pub fn replay_policy_allows(scenario: &Scenario) -> bool {
    scenario.replay == "flex" && scenario.portability == "portable"
}

/// What the runner will do with a policy-admitted scenario.
#[derive(Debug, PartialEq, Eq)]
pub enum ReplayStatus {
    Replayable,
    Pending(String),
}

/// Classify a policy-admitted scenario without executing it.
pub fn classify_scenario(scenario: &Scenario) -> Result<ReplayStatus, String> {
    if let Some((_, reason)) = PENDING_REPLAY
        .iter()
        .find(|(name, _)| *name == scenario.name)
    {
        return Ok(ReplayStatus::Pending((*reason).to_owned()));
    }
    for step in &scenario.steps {
        if !KNOWN_CALLS.contains(&step.call.as_str()) {
            return Err(format!(
                "step '{}': unknown call '{}' (not a known capture call)",
                step.id, step.call
            ));
        }
        if step.call == "SQLGetData" {
            let target_type = step
                .args
                .get("targetType")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| {
                    format!(
                        "step '{}': SQLGetData has no string targetType argument",
                        step.id
                    )
                })?;
            if !KNOWN_TARGET_TYPES.contains(&target_type) {
                return Err(format!(
                    "step '{}': unknown SQLGetData target type '{target_type}'",
                    step.id
                ));
            }
        }
        if step.call == "SQLBindCol" {
            let target_type = step
                .args
                .get("targetType")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| {
                    format!(
                        "step '{}': SQLBindCol has no string targetType argument",
                        step.id
                    )
                })?;
            bind_target_type_code(target_type)
                .map_err(|error| format!("step '{}': {error}", step.id))?;
        }
        if !SUPPORTED_CALLS.contains(&step.call.as_str()) {
            return Ok(ReplayStatus::Pending(format!(
                "call '{}' has no replay mapping yet (remaining statement, metadata, and close entrypoints land in later phases)",
                step.call
            )));
        }
    }
    Ok(ReplayStatus::Replayable)
}

/// The policy-admitted replayable and pending scenario counts.
#[derive(Debug, PartialEq, Eq)]
pub struct ReplayCoverage {
    pub replayable: usize,
    pub pending: usize,
}

/// Count the policy-admitted scenarios by [`classify_scenario`] without
/// executing anything. A classification error is not counted; the coverage
/// tests report it.
pub fn replay_coverage(document: &BaselineDocument) -> ReplayCoverage {
    let mut coverage = ReplayCoverage {
        replayable: 0,
        pending: 0,
    };
    for scenario in &document.scenarios {
        if !replay_policy_allows(scenario) {
            continue;
        }
        match classify_scenario(scenario) {
            Ok(ReplayStatus::Replayable) => coverage.replayable += 1,
            Ok(ReplayStatus::Pending(_)) => coverage.pending += 1,
            Err(_) => {}
        }
    }
    coverage
}

/// How a replayed call reaches the sidecar, for the `--allow-unsupported` rule.
///
/// Only a [`Sidecar`](CallAttribution::Sidecar) call is a pure forward whose
/// SQLSTATE comes from the sidecar reply, so only it can be attributed to a
/// declared gap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallAttribution {
    /// The host answers without a sidecar call (the default for unlisted calls).
    HostLocal,
    /// The host validates or converts before the wire, so `HYC00`/`IM001` need
    /// not come from the sidecar reply.
    HostPreRoundTrip,
    /// A pure forward whose SQLSTATE comes from the sidecar reply.
    Sidecar,
}

/// Classify a captured call for `--allow-unsupported`.
///
/// The classifier is exhaustive over the capture catalog; an unlisted name is
/// [`CallAttribution::HostLocal`], so a new replay call must be classified
/// deliberately.
pub fn call_attribution(call: &str) -> CallAttribution {
    call_attribution_with_type_info(call, true)
}

/// Classify a captured call for a sidecar whose `supports_type_info`
/// capability is `supports_type_info` (ADR 0026). The default mock advertises
/// it, so [`call_attribution`] uses `true`; with the capability withheld
/// `SQLGetTypeInfo` stays host-local.
pub fn call_attribution_with_type_info(call: &str, supports_type_info: bool) -> CallAttribution {
    match call {
        "SQLGetTypeInfo" if supports_type_info => CallAttribution::Sidecar,
        "SQLPrepare"
        | "SQLDescribeParam"
        | "SQLTables"
        | "SQLColumns"
        | "SQLPrimaryKeys"
        | "SQLForeignKeys"
        | "SQLStatistics"
        | "SQLSpecialColumns"
        | "SQLProcedures"
        | "SQLProcedureColumns"
        | "SQLTablePrivileges"
        | "SQLColumnPrivileges"
        | "SQLSetStmtAttr"
        | "SQLGetStmtAttr"
        | "SQLSetConnectAttr"
        | "SQLGetConnectAttr" => CallAttribution::Sidecar,
        "SQLDriverConnect" | "SQLConnect" | "SQLExecDirect" | "SQLExecDirectW" | "SQLExecute"
        | "SQLFetch" | "SQLFetchScroll" | "SQLExtendedFetch" | "SQLMoreResults" | "SQLGetInfo" => {
            CallAttribution::HostPreRoundTrip
        }
        _ => CallAttribution::HostLocal,
    }
}

/// Whether a captured return code expects the call to succeed.
pub fn baseline_expects_success(return_code: i16) -> bool {
    matches!(return_code, SQL_SUCCESS | SQL_SUCCESS_WITH_INFO)
}

/// Whether one failing step is a declared, sidecar-attributed gap.
///
/// Every condition must hold: the baseline expects success, the live call is
/// `SQL_ERROR`, its SQLSTATE is exactly `HYC00` or `IM001`, the call is a pure
/// sidecar forward, and the sidecar declared the function unimplemented.
pub fn skip_for_unsupported(
    declared: &[String],
    call: &str,
    expects_success: bool,
    return_code: i16,
    sql_state: Option<&str>,
) -> bool {
    expects_success
        && return_code == SQL_ERROR
        && matches!(sql_state, Some("HYC00") | Some("IM001"))
        && call_attribution(call) == CallAttribution::Sidecar
        && declared.iter().any(|function| function == call)
}

/// One declared function's skipped scenario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub name: String,
    pub call: String,
    pub sql_state: String,
}

/// Replay controls for `--allow-unsupported` and connection configuration.
pub struct ReplayOptions<'a> {
    pub allow_unsupported: bool,
    pub declared: &'a [String],
    pub connection_string: &'a str,
}

/// Result of replaying the whole baseline.
#[derive(Debug, Default)]
pub struct ReplaySummary {
    pub passed: Vec<String>,
    pub failed: Vec<(String, String)>,
    pub pending: Vec<(String, String)>,
    pub skipped: Vec<Skipped>,
    pub exercised: BTreeSet<String>,
}

/// Replay every policy-admitted scenario of a document, with skips disabled.
pub fn replay_document(driver: &dyn DriverApi, document: &BaselineDocument) -> ReplaySummary {
    replay_document_with(
        driver,
        document,
        &ReplayOptions {
            allow_unsupported: false,
            declared: &[],
            connection_string: DEFAULT_REPLAY_CONNECTION_STRING,
        },
    )
}

/// Replay every policy-admitted scenario, optionally skipping declared gaps.
///
/// A scenario skips only when its first failing step satisfies
/// [`skip_for_unsupported`]. Every other failure stays a failure.
pub fn replay_document_with(
    driver: &dyn DriverApi,
    document: &BaselineDocument,
    options: &ReplayOptions<'_>,
) -> ReplaySummary {
    let skips_enabled = options.allow_unsupported && !options.declared.is_empty();
    let mut summary = ReplaySummary::default();
    for scenario in &document.scenarios {
        if !replay_policy_allows(scenario) {
            continue;
        }
        match classify_scenario(scenario) {
            Err(error) => summary.failed.push((scenario.name.clone(), error)),
            Ok(ReplayStatus::Pending(reason)) => {
                summary.pending.push((scenario.name.clone(), reason))
            }
            Ok(ReplayStatus::Replayable) => {
                let ScenarioReplay { failure, exercised } =
                    replay_scenario_detailed(driver, scenario, options.connection_string);
                summary.exercised.extend(exercised);
                match failure {
                    None => summary.passed.push(scenario.name.clone()),
                    Some(failure) => {
                        if skips_enabled
                            && let Some(step) = failure.step
                            && skip_for_unsupported(
                                options.declared,
                                &step.call,
                                step.expects_success,
                                step.return_code,
                                step.sql_state.as_deref(),
                            )
                        {
                            summary.skipped.push(Skipped {
                                name: scenario.name.clone(),
                                call: step.call,
                                sql_state: step.sql_state.unwrap_or_default(),
                            });
                            continue;
                        }
                        summary.failed.push((scenario.name.clone(), failure.error));
                    }
                }
            }
        }
    }
    summary
}

/// The handles a replayed scenario holds. Capture scenarios use one env, one
/// dbc, up to two statements, and one explicit descriptor, named
/// "env"/"dbc"/"stmt"/"stmt2"/"desc" in step args.
#[derive(Default)]
struct ReplayState {
    env: SQLHENV,
    dbc: SQLHDBC,
    stmt: SQLHSTMT,
    stmt2: SQLHSTMT,
    desc: SQLHDESC,
    dst: SQLHDESC,
    ard: SQLHDESC,
    ard2: SQLHDESC,
    apd: SQLHDESC,
    ird: SQLHDESC,
    ipd: SQLHDESC,
    ipd2: SQLHDESC,
}

impl ReplayState {
    fn handle(&self, name: &str) -> Result<SQLHANDLE, String> {
        match name {
            "env" => Ok(self.env),
            "dbc" => Ok(self.dbc),
            "stmt" => Ok(self.stmt),
            "stmt2" => Ok(self.stmt2),
            // The first explicit descriptor is "desc" in single-descriptor
            // scenarios and "src" in the copy scenarios; "dst" is the second.
            "desc" | "src" => Ok(self.desc),
            "dst" => Ok(self.dst),
            "ard" => Ok(self.ard),
            "ard2" => Ok(self.ard2),
            "apd" => Ok(self.apd),
            "ird" => Ok(self.ird),
            "ipd" => Ok(self.ipd),
            "ipd2" => Ok(self.ipd2),
            // The capture names null and bogus handles in `dm` scenarios;
            // both go to the driver, which returns SQL_INVALID_HANDLE.
            "null" | "bogus" => Ok(std::ptr::null_mut()),
            other => Err(format!("unknown handle name '{other}'")),
        }
    }

    fn handle_of_type(&self, handle_type: &str) -> Result<SQLHANDLE, String> {
        match handle_type {
            "SQL_HANDLE_ENV" => Ok(self.env),
            "SQL_HANDLE_DBC" => Ok(self.dbc),
            "SQL_HANDLE_STMT" => Ok(self.stmt),
            "SQL_HANDLE_DESC" => Ok(self.desc),
            other => Err(format!("unknown handle type '{other}'")),
        }
    }

    fn remember_env(&mut self, env: SQLHENV) -> Result<(), String> {
        if !self.env.is_null() {
            return Err(self.second_allocation("env"));
        }
        self.env = env;
        Ok(())
    }

    fn remember_dbc(&mut self, dbc: SQLHDBC) -> Result<(), String> {
        if !self.dbc.is_null() {
            return Err(self.second_allocation("dbc"));
        }
        self.dbc = dbc;
        Ok(())
    }

    /// Remember a statement handle in the next free slot. The capture's second
    /// `alloc_stmt` step carries no label, so allocation order decides whether
    /// it is `stmt` or `stmt2`.
    fn remember_stmt(&mut self, stmt: SQLHSTMT) -> Result<(), String> {
        if self.stmt.is_null() {
            self.stmt = stmt;
            return Ok(());
        }
        if self.stmt2.is_null() {
            self.stmt2 = stmt;
            return Ok(());
        }
        Err(self.second_allocation("statement"))
    }

    fn remember_desc(&mut self, desc: SQLHDESC) -> Result<(), String> {
        if self.desc.is_null() {
            self.desc = desc;
            return Ok(());
        }
        if self.dst.is_null() {
            self.dst = desc;
            return Ok(());
        }
        Err(self.second_allocation("descriptor"))
    }

    /// Remember an implicit descriptor token under the captured output name.
    fn remember_descriptor(&mut self, name: &str, descriptor: SQLHDESC) -> Result<(), String> {
        let slot = match name {
            "ard" => &mut self.ard,
            "ard2" => &mut self.ard2,
            "apd" => &mut self.apd,
            "ird" => &mut self.ird,
            "ipd" => &mut self.ipd,
            "ipd2" => &mut self.ipd2,
            other => return Err(format!("unknown descriptor output name '{other}'")),
        };
        *slot = descriptor;
        Ok(())
    }

    fn second_allocation(&self, kind: &str) -> String {
        format!(
            "the scenario allocates a second {kind}; the replay runner supports \
             one env, one dbc, two statements, and two descriptors per scenario \
             (what the capture catalog writes today)"
        )
    }
}

/// Replay one scenario: execute every step in order and assert the `match`
/// fields of each assert step. Handles are torn down afterwards, mirroring
/// the capture tool's `Cleanup()`.
pub fn replay_scenario(driver: &dyn DriverApi, scenario: &Scenario) -> Result<(), String> {
    replay_scenario_detailed(driver, scenario, DEFAULT_REPLAY_CONNECTION_STRING)
        .failure
        .map_or(Ok(()), |failure| Err(failure.error))
}

/// One replayed scenario's outcome, including the calls it exercised.
struct ScenarioReplay {
    failure: Option<ScenarioFailure>,
    exercised: Vec<String>,
}

/// The first failing step of a scenario, when it has one.
struct ScenarioFailure {
    error: String,
    /// Set when the failure came from a matched step, not a runner error.
    step: Option<FailingStep>,
}

/// The call and live outcome of the first failing step.
struct FailingStep {
    call: String,
    expects_success: bool,
    return_code: i16,
    sql_state: Option<String>,
}

/// Replay one scenario, reporting the first failing step and every call the
/// scenario executed.
fn replay_scenario_detailed(
    driver: &dyn DriverApi,
    scenario: &Scenario,
    connection_string: &str,
) -> ScenarioReplay {
    // The DSN-resolution scenario needs a registered `replay` user DSN; the
    // fixture restores the environment and registry when the scenario ends.
    #[cfg(windows)]
    let _dsn_fixture = (scenario.name == REPLAY_DSN_SCENARIO)
        .then(|| dsn_fixture::Fixture::install(connection_string))
        .flatten();

    let connection = ReplayConnection::new(connection_string);
    let mut state = ReplayState::default();
    let mut exercised = Vec::new();
    let failure = (|| {
        for step in &scenario.steps {
            let outcome = match execute_step(driver, &mut state, step, &connection) {
                Ok(outcome) => outcome,
                Err(error) => {
                    return Some(ScenarioFailure { error, step: None });
                }
            };
            exercised.push(step.call.clone());
            if let Err(error) = step_matches(step, &outcome) {
                return Some(ScenarioFailure {
                    error: format!("scenario '{}': {error}", scenario.name),
                    step: Some(FailingStep {
                        call: step.call.clone(),
                        expects_success: baseline_expects_success(step.return_code),
                        return_code: outcome.return_code,
                        sql_state: outcome.sql_state,
                    }),
                });
            }
        }
        None
    })();
    teardown(driver, &state);
    ScenarioReplay { failure, exercised }
}

fn teardown(driver: &dyn DriverApi, state: &ReplayState) {
    if !state.dst.is_null() {
        let _ = driver.free_handle(SQL_HANDLE_DESC, state.dst);
    }
    if !state.desc.is_null() {
        let _ = driver.free_handle(SQL_HANDLE_DESC, state.desc);
    }
    if !state.stmt2.is_null() {
        let _ = driver.free_handle(SQL_HANDLE_STMT, state.stmt2);
    }
    if !state.stmt.is_null() {
        let _ = driver.free_handle(SQL_HANDLE_STMT, state.stmt);
    }
    if !state.dbc.is_null() {
        let _ = driver.free_handle(SQL_HANDLE_DBC, state.dbc);
    }
    if !state.env.is_null() {
        let _ = driver.free_handle(SQL_HANDLE_ENV, state.env);
    }
}

/// The configured replay connection string split into the driver-connect
/// bytes and the SQLConnect `provided` DSN/UID/PWD values.
struct ReplayConnection {
    input: Vec<u8>,
    dsn: String,
    user: String,
    pwd: String,
}

impl ReplayConnection {
    fn new(connection_string: &str) -> Self {
        let parsed =
            flex_odbc::setup_engine::dsn::ConnectionString::parse_lenient(connection_string);
        let mut input = connection_string.as_bytes().to_vec();
        input.push(0);
        Self {
            input,
            dsn: parsed
                .get("DSN")
                .filter(|value| !value.is_empty())
                .unwrap_or("replay")
                .to_owned(),
            user: parsed
                .get("UID")
                .filter(|value| !value.is_empty())
                .unwrap_or("user")
                .to_owned(),
            pwd: parsed
                .get("PWD")
                .filter(|value| !value.is_empty())
                .unwrap_or("secret")
                .to_owned(),
        }
    }

    fn nts(text: &str) -> Vec<u8> {
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        bytes
    }
}

fn execute_step(
    driver: &dyn DriverApi,
    state: &mut ReplayState,
    step: &Step,
    connection: &ReplayConnection,
) -> Result<ActualOutcome, String> {
    let pick = diagnostic_pick(step)?;
    match step.call.as_str() {
        "SQLAllocHandle" => alloc_handle(driver, state, step, pick),
        "SQLSetEnvAttr" => {
            let attribute = arg_i64(step, "attribute")?;
            let value = arg_i64(step, "value")?;
            let return_code = driver.set_env_attr(state.env, attribute as i32, value as SQLLEN);
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_ENV,
                state.env,
                pick,
            ))
        }
        "SQLDriverConnect" => {
            expect_arg(step, "dbc", "dbc")?;
            let mut input = match arg_str(step, "input")? {
                "empty" => b"\0".to_vec(),
                // The capture never records the connection string itself;
                // "default" and "given" both replay with the configured string.
                "default" | "given" => connection.input.clone(),
                other => return Err(format!("unknown connect input kind '{other}'")),
            };
            let output_length = output_length(step)?;
            let mut output = vec![0u8; output_length];
            let (return_code, _) = driver.driver_connect(state.dbc, &mut input, &mut output);
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_DBC,
                state.dbc,
                pick,
            ))
        }
        "SQLConnect" => {
            expect_arg(step, "handle", "dbc")?;
            let return_code = match arg_str(step, "dsn")? {
                "empty" => {
                    let mut server = b"\0".to_vec();
                    driver.connect(state.dbc, &mut server, None, None)
                }
                "provided" => {
                    let mut server = ReplayConnection::nts(&connection.dsn);
                    let mut user = ReplayConnection::nts(&connection.user);
                    let mut auth = ReplayConnection::nts(&connection.pwd);
                    driver.connect(state.dbc, &mut server, Some(&mut user), Some(&mut auth))
                }
                other => return Err(format!("unknown dsn kind '{other}'")),
            };
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_DBC,
                state.dbc,
                pick,
            ))
        }
        "SQLDisconnect" => {
            expect_arg(step, "handle", "dbc")?;
            let return_code = driver.disconnect(state.dbc);
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_DBC,
                state.dbc,
                pick,
            ))
        }
        "SQLFreeHandle" => {
            let handle_type = handle_type_code(arg_str(step, "handleType")?)?;
            let handle = state.handle(arg_str(step, "handle")?)?;
            // A null or bogus handle goes to the driver itself, which
            // returns SQL_INVALID_HANDLE; the runner never fabricates an
            // outcome.
            let return_code = driver.free_handle(handle_type, handle);
            Ok(outcome(driver, return_code, handle_type, handle, pick))
        }
        "SQLPrepare" => {
            expect_arg(step, "handle", "stmt")?;
            let mut text = statement_text(step)?;
            let length = statement_text_length(step)?;
            let return_code = driver.prepare(state.stmt, text.as_deref_mut(), length);
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_STMT,
                state.stmt,
                pick,
            ))
        }
        "SQLExecDirect" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let mut text = statement_text(step)?;
            let length = statement_text_length(step)?;
            let return_code = driver.exec_direct(handle, text.as_deref_mut(), length);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLExecDirectW" => {
            expect_arg(step, "handle", "stmt")?;
            let sql = arg_str(step, "sql")?;
            let units: Vec<u16> = sql.encode_utf16().collect();
            let return_code =
                driver.exec_direct_w(state.stmt, &units, crate::SQL_NTS_LEN as SQLINTEGER);
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_STMT,
                state.stmt,
                pick,
            ))
        }
        "SQLExecute" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let return_code = driver.execute(handle);
            let mut actual = outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick);
            if (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                && let Some(outputs) = expected_output_parameters(step)
            {
                // An input/output or output parameter is written back into
                // the application's value buffer during SQLExecute; record
                // the retained bytes and indicator so the capture's
                // write-back assertion is compared.
                let mut records = Vec::with_capacity(outputs.len());
                for parameter in outputs {
                    let Some((data, indicator)) = driver.parameter_output(handle, parameter) else {
                        continue;
                    };
                    records.push(serde_json::json!({
                        "parameter": parameter,
                        "indicator": indicator,
                        "value": hex_lower(&data),
                    }));
                }
                actual.result = Some(serde_json::json!({ "outputs": records }));
            }
            Ok(actual)
        }
        "SQLMoreResults" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let return_code = driver.more_results(handle);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLParamData" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let (return_code, token) = driver.param_data(handle);
            let mut actual = outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick);
            if return_code == SQL_NEED_DATA {
                actual.result = Some(serde_json::json!({ "valuePtr": token }));
            }
            Ok(actual)
        }
        "SQLPutData" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let length = arg_i64(step, "length")? as SQLLEN;
            let data = put_data_bytes(step)?;
            let return_code = driver.put_data(handle, data.as_deref(), length);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLFreeStmt" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let option = free_stmt_option(step)?;
            let return_code = driver.free_stmt(handle, option);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLCloseCursor" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let return_code = driver.close_cursor(handle);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLSetCursorName" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            // The capture records the text or a JSON null; `appliedName` is
            // reference-only. The buffer is NUL-terminated like the capture
            // tool's, with `nameLength` selecting an explicit prefix.
            let mut name = match step.args.get("cursorName") {
                None | Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::String(text)) => {
                    let mut bytes = text.as_bytes().to_vec();
                    bytes.push(0);
                    Some(bytes)
                }
                Some(other) => {
                    return Err(format!(
                        "step '{}': unsupported cursorName argument {other:?}",
                        step.id
                    ));
                }
            };
            let name_length = match step.args.get("nameLength") {
                None | Some(serde_json::Value::Null) => crate::SQL_NTS_LEN,
                Some(value) => {
                    let length = value
                        .as_i64()
                        .ok_or_else(|| format!("step '{}': nameLength is not a number", step.id))?;
                    SQLSMALLINT::try_from(length).map_err(|_| {
                        format!(
                            "step '{}': nameLength {length} is outside SQLSMALLINT",
                            step.id
                        )
                    })?
                }
            };
            let return_code = driver.set_cursor_name(handle, name.as_deref_mut(), name_length);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLSetCursorNameW" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            // The capture records the text or a JSON null; `appliedName` is
            // reference-only. Decode the text to UTF-16 units (not ANSI bytes)
            // with a trailing NUL unit, and let `nameLength` select an explicit
            // prefix.
            let mut name = match step.args.get("cursorName") {
                None | Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::String(text)) => {
                    let mut units: Vec<u16> = text.encode_utf16().collect();
                    units.push(0);
                    Some(units)
                }
                Some(other) => {
                    return Err(format!(
                        "step '{}': unsupported cursorName argument {other:?}",
                        step.id
                    ));
                }
            };
            let name_length = match step.args.get("nameLength") {
                None | Some(serde_json::Value::Null) => crate::SQL_NTS_LEN,
                Some(value) => {
                    let length = value
                        .as_i64()
                        .ok_or_else(|| format!("step '{}': nameLength is not a number", step.id))?;
                    SQLSMALLINT::try_from(length).map_err(|_| {
                        format!(
                            "step '{}': nameLength {length} is outside SQLSMALLINT",
                            step.id
                        )
                    })?
                }
            };
            let return_code = driver.set_cursor_name_w(handle, name.as_deref_mut(), name_length);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLGetCursorName" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let buffer_length = output_buffer_length(step)?;
            let null_name = match step.args.get("cursorName") {
                None | Some(serde_json::Value::Null) => false,
                Some(serde_json::Value::String(kind)) if kind == "null" => true,
                Some(other) => {
                    return Err(format!(
                        "step '{}': unsupported cursorName argument {other:?}",
                        step.id
                    ));
                }
            };
            let (return_code, name, name_length) =
                driver.get_cursor_name(handle, buffer_length, null_name);
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| serde_json::json!({ "name": name, "nameLength": name_length }));
            // Truncation is a warning (`SQL_SUCCESS_WITH_INFO`/`01004`), so
            // resolve the SQLSTATE for every non-success return.
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetCursorNameW" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let buffer_length = output_buffer_length(step)?;
            let null_name = match step.args.get("cursorName") {
                None | Some(serde_json::Value::Null) => false,
                Some(serde_json::Value::String(kind)) if kind == "null" => true,
                Some(other) => {
                    return Err(format!(
                        "step '{}': unsupported cursorName argument {other:?}",
                        step.id
                    ));
                }
            };
            let (return_code, name, name_length) =
                driver.get_cursor_name_w(handle, buffer_length, null_name);
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| serde_json::json!({ "name": name, "nameLength": name_length }));
            // Truncation is a warning (`SQL_SUCCESS_WITH_INFO`/`01004`), so
            // resolve the SQLSTATE for every non-success return.
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLFetch" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let (return_code, bindings) = driver.fetch_bound(handle);
            // Bound buffers are only meaningful after a successful fetch;
            // `fetch_bound` already withholds them on other returns. A fetch
            // with no retained binding records `result: null`, matching the
            // capture.
            let result = ((return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                && !bindings.is_empty())
            .then(|| bound_result(&bindings));
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLFetchScroll" => {
            expect_arg(step, "handle", "stmt")?;
            let orientation = fetch_orientation_code(arg_str(step, "orientation")?)?;
            let offset = arg_i64(step, "offset")?;
            let offset = SQLLEN::try_from(offset)
                .map_err(|_| format!("step '{}': offset {offset} is outside SQLLEN", step.id))?;
            let (return_code, bindings, rows_fetched, statuses) =
                driver.fetch_scroll(state.stmt, orientation, offset);
            let success = return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO;
            let wants = |field: &str| {
                step.result
                    .as_ref()
                    .is_some_and(|result| result.get(field).is_some())
            };
            let result = success.then(|| {
                let mut object = serde_json::Map::new();
                if wants("bindings") {
                    object.insert("bindings".to_owned(), bound_result(&bindings));
                }
                if wants("rowsFetched") {
                    object.insert(
                        "rowsFetched".to_owned(),
                        serde_json::json!(rows_fetched.unwrap_or(0)),
                    );
                }
                if wants("rowStatus") {
                    object.insert(
                        "rowStatus".to_owned(),
                        serde_json::json!(
                            statuses
                                .iter()
                                .map(|status| row_status_symbol(*status))
                                .collect::<Vec<_>>()
                        ),
                    );
                }
                serde_json::Value::Object(object)
            });
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, state.stmt, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLExtendedFetch" => {
            expect_arg(step, "handle", "stmt")?;
            let orientation = fetch_orientation_code(arg_str(step, "orientation")?)?;
            let offset = arg_i64(step, "offset")?;
            let offset = SQLLEN::try_from(offset)
                .map_err(|_| format!("step '{}': offset {offset} is outside SQLLEN", step.id))?;
            let outcome = driver.extended_fetch(state.stmt, orientation as SQLUSMALLINT, offset);
            let return_code = outcome.return_code;
            let success = return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO;
            let wants = |field: &str| {
                step.result
                    .as_ref()
                    .is_some_and(|result| result.get(field).is_some())
            };
            let result = success.then(|| {
                let mut object = serde_json::Map::new();
                if wants("rowCount") {
                    object.insert("rowCount".to_owned(), serde_json::json!(outcome.row_count));
                }
                if wants("rowStatus") {
                    object.insert(
                        "rowStatus".to_owned(),
                        serde_json::json!(
                            outcome
                                .row_status
                                .iter()
                                .map(|status| row_status_symbol(*status))
                                .collect::<Vec<_>>()
                        ),
                    );
                }
                if wants("bindings") {
                    object.insert("bindings".to_owned(), bound_result(&outcome.bindings));
                }
                if wants("stmtRowsFetched") {
                    object.insert(
                        "stmtRowsFetched".to_owned(),
                        serde_json::json!(outcome.stmt_rows_fetched.unwrap_or(0)),
                    );
                }
                if wants("stmtRowStatus") {
                    object.insert(
                        "stmtRowStatus".to_owned(),
                        serde_json::json!(
                            outcome
                                .stmt_row_status
                                .iter()
                                .map(|status| row_status_symbol(*status))
                                .collect::<Vec<_>>()
                        ),
                    );
                }
                serde_json::Value::Object(object)
            });
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, state.stmt, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLBindCol" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let column = arg_i64(step, "column")?;
            let column = SQLUSMALLINT::try_from(column).map_err(|_| {
                format!(
                    "step '{}': column {column} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            let target_type = bind_target_type_code(arg_str(step, "targetType")?)?;
            let buffer_length = arg_i64(step, "bufferLength")?;
            let buffer_length = SQLLEN::try_from(buffer_length).map_err(|_| {
                format!(
                    "step '{}': bufferLength {buffer_length} is outside SQLLEN",
                    step.id
                )
            })?;
            let target = pointer_mode(step, "target")?;
            let indicator = pointer_mode(step, "indicator")?;
            let return_code = driver.bind_col(
                handle,
                column,
                target_type,
                buffer_length,
                target,
                indicator,
            );
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLGetData" => {
            expect_arg(step, "handle", "stmt")?;
            let column = arg_i64(step, "column")?;
            let column = SQLUSMALLINT::try_from(column).map_err(|_| {
                format!(
                    "step '{}': column {column} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            let target_type = target_type_code(arg_str(step, "targetType")?)?;
            let buffer_length = arg_i64(step, "bufferLength")?;
            let buffer_length = SQLLEN::try_from(buffer_length).map_err(|_| {
                format!(
                    "step '{}': bufferLength {buffer_length} is outside SQLLEN",
                    step.id
                )
            })?;
            let null_indicator = step
                .args
                .get("nullIndicator")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            let (return_code, indicator, bytes) = driver.get_data_bytes(
                state.stmt,
                column,
                target_type,
                buffer_length,
                null_indicator,
            );
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| get_data_result(target_type, indicator, &bytes));
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, state.stmt, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLNumResultCols" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let (return_code, count) = driver.num_result_cols(handle);
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| serde_json::json!({ "columnCount": count }));
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLNumParams" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let (return_code, count) = driver.num_params(handle);
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| serde_json::json!({ "parameterCount": count }));
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLDescribeCol" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let column = arg_i64(step, "column")?;
            let column = SQLUSMALLINT::try_from(column).map_err(|_| {
                format!(
                    "step '{}': column {column} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            let buffer_length = output_buffer_length(step)?;
            let null_name = describe_col_null_name(step)?;
            let (return_code, name, name_length, data_type, column_size, decimal_digits, nullable) =
                driver.describe_col(handle, column, buffer_length, null_name);

            let result = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
                let mut result = serde_json::json!({
                    "name": name,
                    "dataType": data_type_symbol(data_type)?,
                    "dataTypeCode": data_type,
                    "columnSize": column_size,
                    "decimalDigits": decimal_digits,
                    "nullable": nullable,
                });
                // The capture records the untruncated name length only for
                // steps that pass an explicit name buffer.
                if step.args.get("bufferLength").is_some() || step.args.get("columnName").is_some()
                {
                    result["nameLength"] = serde_json::json!(name_length);
                }
                Some(result)
            } else {
                None
            };

            // Truncation is a warning (`SQL_SUCCESS_WITH_INFO`/`01004`), so
            // resolve the SQLSTATE for every non-success return.
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLDescribeParam" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let parameter = arg_i64(step, "parameter")?;
            let parameter = SQLUSMALLINT::try_from(parameter).map_err(|_| {
                format!(
                    "step '{}': parameter {parameter} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            let (return_code, data_type, column_size, decimal_digits, nullable) =
                driver.describe_param(handle, parameter);

            let result = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
                Some(serde_json::json!({
                    "dataType": data_type_symbol(data_type)?,
                    "dataTypeCode": data_type,
                    "parameterSize": column_size,
                    "decimalDigits": decimal_digits,
                    "nullable": nullable,
                }))
            } else {
                None
            };

            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLColAttribute" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let column = arg_i64(step, "column")?;
            let column = SQLUSMALLINT::try_from(column).map_err(|_| {
                format!(
                    "step '{}': column {column} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            let field = field_identifier_code(step, arg_str(step, "field")?)?;

            let (return_code, result) = if step.args.get("characterAttribute").is_some() {
                let buffer_length = output_buffer_length(step)?;
                let null_buffer = attribute_null_buffer(step)?;
                let (return_code, text, string_length) = driver.col_attribute_character(
                    handle,
                    column,
                    field,
                    buffer_length,
                    null_buffer,
                );
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "text": text, "stringLength": string_length }));
                (return_code, result)
            } else {
                let (return_code, value) = driver.col_attribute_numeric(handle, column, field);
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "value": value }));
                (return_code, result)
            };

            // Truncation is a warning (`SQL_SUCCESS_WITH_INFO`/`01004`), so
            // resolve the SQLSTATE for every non-success return.
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetStmtAttr" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let attribute = statement_attribute_code(arg_str(step, "attribute")?)?;
            let (return_code, descriptor) = driver.get_stmt_attr_handle(handle, attribute);
            let success = return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO;
            if success
                && let Some(output) = step.args.get("output").and_then(serde_json::Value::as_str)
            {
                state.remember_descriptor(output, descriptor)?;
            }
            // Descriptor attributes report a handle; integer attributes write
            // their value into the same pointer-sized output buffer.
            let expects_value = step
                .result
                .as_ref()
                .is_some_and(|result| result.get("value").is_some());
            let result = success.then(|| {
                if expects_value {
                    serde_json::json!({ "value": descriptor as usize as i64 })
                } else {
                    serde_json::json!({
                        "handle": if descriptor.is_null() { "null" } else { "non-null" }
                    })
                }
            });
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLSetStmtAttr" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let attribute = statement_attribute_code(arg_str(step, "attribute")?)?;
            // The rowset output pointers and the row-wise bind offset hold
            // host-owned cells the runner must retain and inspect.
            if let Some(serde_json::Value::String(kind)) = step.args.get("value") {
                let return_code = match kind.as_str() {
                    "rowStatus" => driver.set_stmt_attr_row_status_ptr(handle),
                    "rowsFetched" => driver.set_stmt_attr_rows_fetched_ptr(handle),
                    "bindOffset" => {
                        let offset = step
                            .args
                            .get("offset")
                            .and_then(serde_json::Value::as_i64)
                            .unwrap_or(0);
                        let offset = isize::try_from(offset)
                            .map_err(|_| format!("step '{}': offset is outside isize", step.id))?;
                        driver.set_stmt_attr_row_bind_offset_ptr(handle, offset)
                    }
                    "fetchBookmark" => {
                        let column = arg_u64(step, "column")?;
                        let column = u16::try_from(column).map_err(|_| {
                            format!("step '{}': column is outside SQLUSMALLINT", step.id)
                        })? as SQLUSMALLINT;
                        driver.set_stmt_attr_fetch_bookmark_ptr(
                            handle,
                            FetchBookmarkSource::Column(column),
                        )
                    }
                    "fetchBookmarkValue" => {
                        let bookmark = arg_u64(step, "bookmark")?;
                        driver.set_stmt_attr_fetch_bookmark_ptr(
                            handle,
                            FetchBookmarkSource::Value(bookmark),
                        )
                    }
                    _ => {
                        let value = match kind.as_str() {
                            "null" => None,
                            "desc" => Some(state.desc),
                            other => {
                                return Err(format!(
                                    "step '{}': unknown SQLSetStmtAttr value '{other}'",
                                    step.id
                                ));
                            }
                        };
                        driver.set_stmt_attr_handle(handle, attribute, value)
                    }
                };
                return Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick));
            }
            let value = match step.args.get("value") {
                Some(serde_json::Value::Number(number)) => {
                    let number = number.as_i64().ok_or_else(|| {
                        format!("step '{}': SQLSetStmtAttr value is not an integer", step.id)
                    })?;
                    Some(number as usize as SQLHDESC)
                }
                Some(other) => {
                    return Err(format!(
                        "step '{}': unexpected SQLSetStmtAttr value {other}",
                        step.id
                    ));
                }
                None => {
                    return Err(format!("step '{}': SQLSetStmtAttr has no value", step.id));
                }
            };
            let return_code = driver.set_stmt_attr_handle(handle, attribute, value);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLBindParameter" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let parameter = arg_i64(step, "parameter")?;
            let parameter = SQLUSMALLINT::try_from(parameter).map_err(|_| {
                format!(
                    "step '{}': parameter {parameter} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            let input_output_type = parameter_kind_code(arg_str(step, "inputOutputType")?)?;
            let value_type = bind_target_type_code(arg_str(step, "valueType")?)?;
            let parameter_type = sql_type_code(arg_str(step, "parameterType")?)?;
            let column_size = arg_u64(step, "columnSize")?;
            let column_size = SQLULEN::try_from(column_size).map_err(|_| {
                format!(
                    "step '{}': columnSize {column_size} is outside SQLULEN",
                    step.id
                )
            })?;
            let decimal_digits = arg_i64(step, "decimalDigits")?;
            let decimal_digits = SQLSMALLINT::try_from(decimal_digits).map_err(|_| {
                format!(
                    "step '{}': decimalDigits {decimal_digits} is outside SQLSMALLINT",
                    step.id
                )
            })?;
            let value = match step.args.get("value").and_then(serde_json::Value::as_str) {
                Some("buffer") => ParameterValuePointer::Buffer,
                Some("null") => ParameterValuePointer::Null,
                Some("token") => {
                    let token = arg_u64(step, "token")?;
                    ParameterValuePointer::Token(usize::try_from(token).map_err(|_| {
                        format!("step '{}': token {token} does not fit a pointer", step.id)
                    })?)
                }
                _ => {
                    return Err(format!("step '{}': unknown value pointer mode", step.id));
                }
            };
            // The indicator is either a null pointer or a buffer seeded with
            // the captured value (SQL_NULL_DATA, SQL_DATA_AT_EXEC, a length);
            // an ordinary bind's cell is zero.
            let indicator = match step
                .args
                .get("indicator")
                .and_then(serde_json::Value::as_str)
            {
                Some("buffer") => Some(
                    step.args
                        .get("indicatorValue")
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(0) as SQLLEN,
                ),
                Some("null") => None,
                _ => {
                    return Err(format!(
                        "step '{}': unknown indicator pointer mode",
                        step.id
                    ));
                }
            };
            let buffer_length =
                match step.args.get("bufferLength") {
                    Some(value) => Some(value.as_i64().ok_or_else(|| {
                        format!("step '{}': bufferLength is not an integer", step.id)
                    })? as SQLLEN),
                    None => None,
                };
            let return_code = match step.args.get("typedValue") {
                Some(typed) if !typed.is_null() => {
                    // A captured typed value seeds the C buffer with real
                    // bytes so an execute-time conversion runs, rather than a
                    // zeroed probe buffer.
                    let value = ParameterValue::parse(typed)
                        .map_err(|error| format!("step '{}': typedValue: {error}", step.id))?;
                    let binding = ParameterBinding {
                        number: parameter,
                        input_output_type,
                        value_type,
                        parameter_type,
                        column_size,
                        decimal_digits,
                        value,
                    };
                    driver.bind_parameter_value(handle, &binding)
                }
                _ => driver.bind_parameter(
                    handle,
                    parameter,
                    input_output_type,
                    value_type,
                    parameter_type,
                    column_size,
                    decimal_digits,
                    value,
                    buffer_length,
                    indicator,
                ),
            };
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLGetDescField" => {
            let handle_name = arg_str(step, "handle")?;
            let handle = state.handle(handle_name)?;
            let rec = arg_i64(step, "recNumber")?;
            let rec = SQLSMALLINT::try_from(rec).map_err(|_| {
                format!("step '{}': recNumber {rec} is outside SQLSMALLINT", step.id)
            })?;
            let field = field_identifier_code(step, arg_str(step, "field")?)?;
            let field_code = field as SQLSMALLINT;
            let (return_code, result) = if is_character_descriptor_field(field) {
                let buffer_length = SQLINTEGER::from(output_buffer_length(step)?);
                let (return_code, text, string_length) =
                    driver.get_desc_field_character(handle, rec, field_code, buffer_length);
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "text": text, "stringLength": string_length }));
                (return_code, result)
            } else if is_pointer_descriptor_field(field) {
                let (return_code, set) = driver.get_desc_field_pointer(handle, rec, field_code);
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "set": set }));
                (return_code, result)
            } else {
                let (return_code, value) = driver.get_desc_field_numeric(handle, rec, field_code);
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "value": value }));
                (return_code, result)
            };
            let sql_state = if return_code != SQL_SUCCESS {
                // An implicit descriptor's diagnostics live on its owning
                // statement; a standalone explicit descriptor keeps its own.
                let (handle_type, diag_handle) = match handle_name {
                    "ard" | "apd" | "ird" | "ipd" => (SQL_HANDLE_STMT, state.stmt),
                    "ipd2" => (SQL_HANDLE_STMT, state.stmt2),
                    _ => (SQL_HANDLE_DESC, handle),
                };
                resolve_sql_state(driver, handle_type, diag_handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetDescFieldW" => {
            let handle_name = arg_str(step, "handle")?;
            let handle = state.handle(handle_name)?;
            let rec = arg_i64(step, "recNumber")?;
            let rec = SQLSMALLINT::try_from(rec).map_err(|_| {
                format!("step '{}': recNumber {rec} is outside SQLSMALLINT", step.id)
            })?;
            let field = field_identifier_code(step, arg_str(step, "field")?)?;
            let field_code = field as SQLSMALLINT;
            let (return_code, result) = if is_character_descriptor_field(field) {
                let buffer_length = SQLINTEGER::from(output_buffer_length(step)?);
                let null_buffer = matches!(
                    step.args
                        .get("valuePtr")
                        .and_then(serde_json::Value::as_str),
                    Some("null")
                );
                let (return_code, text, string_length) = driver.get_desc_field_character_w(
                    handle,
                    rec,
                    field_code,
                    buffer_length,
                    null_buffer,
                );
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "text": text, "stringLength": string_length }));
                (return_code, result)
            } else if is_pointer_descriptor_field(field) {
                let (return_code, set) = driver.get_desc_field_pointer_w(handle, rec, field_code);
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "set": set }));
                (return_code, result)
            } else {
                let (return_code, value) = driver.get_desc_field_numeric_w(handle, rec, field_code);
                let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                    .then(|| serde_json::json!({ "value": value }));
                (return_code, result)
            };
            let sql_state = if return_code != SQL_SUCCESS {
                // An implicit descriptor's diagnostics live on its owning
                // statement; a standalone explicit descriptor keeps its own.
                let (handle_type, diag_handle) = match handle_name {
                    "ard" | "apd" | "ird" | "ipd" => (SQL_HANDLE_STMT, state.stmt),
                    "ipd2" => (SQL_HANDLE_STMT, state.stmt2),
                    _ => (SQL_HANDLE_DESC, handle),
                };
                resolve_sql_state(driver, handle_type, diag_handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetDescRec" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let rec = arg_i64(step, "recNumber")?;
            let rec = SQLSMALLINT::try_from(rec).map_err(|_| {
                format!("step '{}': recNumber {rec} is outside SQLSMALLINT", step.id)
            })?;
            let buffer_length = output_buffer_length(step)?;
            let has_name = pointer_mode(step, "name")?;
            let has_string_length = pointer_mode(step, "stringLength")?;
            let has_type = pointer_mode(step, "type")?;
            let has_sub_type = pointer_mode(step, "subType")?;
            let has_length = pointer_mode(step, "length")?;
            let has_precision = pointer_mode(step, "precision")?;
            let has_scale = pointer_mode(step, "scale")?;
            let has_nullable = pointer_mode(step, "nullable")?;

            // A recorded pointer keeps a writable buffer even for a zero or
            // negative length, where the driver writes no text.
            let mut name_buffer = vec![0u8; usize::try_from(buffer_length).unwrap_or(0).max(1)];
            let mut string_length: SQLSMALLINT = 0;
            let mut type_: SQLSMALLINT = 0;
            let mut sub_type: SQLSMALLINT = 0;
            let mut length: SQLLEN = 0;
            let mut precision: SQLSMALLINT = 0;
            let mut scale: SQLSMALLINT = 0;
            let mut nullable: SQLSMALLINT = 0;

            let return_code = driver.get_desc_rec(
                handle,
                rec,
                has_name.then_some(name_buffer.as_mut_slice()),
                buffer_length,
                has_string_length.then_some(&mut string_length),
                has_type.then_some(&mut type_),
                has_sub_type.then_some(&mut sub_type),
                has_length.then_some(&mut length),
                has_precision.then_some(&mut precision),
                has_scale.then_some(&mut scale),
                has_nullable.then_some(&mut nullable),
            );

            let success = return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO;
            let result = success.then(|| {
                let mut object = serde_json::Map::new();
                if has_name {
                    let end = name_buffer
                        .iter()
                        .position(|byte| *byte == 0)
                        .unwrap_or(name_buffer.len());
                    object.insert(
                        "text".to_owned(),
                        serde_json::json!(crate::decode_ansi(&name_buffer[..end])),
                    );
                }
                if has_string_length {
                    object.insert("stringLength".to_owned(), serde_json::json!(string_length));
                }
                if has_type {
                    object.insert("type".to_owned(), serde_json::json!(type_));
                }
                if has_sub_type {
                    object.insert("subType".to_owned(), serde_json::json!(sub_type));
                }
                if has_length {
                    object.insert("length".to_owned(), serde_json::json!(length));
                }
                if has_precision {
                    object.insert("precision".to_owned(), serde_json::json!(precision));
                }
                if has_scale {
                    object.insert("scale".to_owned(), serde_json::json!(scale));
                }
                if has_nullable {
                    object.insert("nullable".to_owned(), serde_json::json!(nullable));
                }
                serde_json::Value::Object(object)
            });
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_DESC, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetDescRecW" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let rec = arg_i64(step, "recNumber")?;
            let rec = SQLSMALLINT::try_from(rec).map_err(|_| {
                format!("step '{}': recNumber {rec} is outside SQLSMALLINT", step.id)
            })?;
            let buffer_length = output_buffer_length(step)?;
            let has_name = pointer_mode(step, "name")?;
            let has_string_length = pointer_mode(step, "stringLength")?;
            let has_type = pointer_mode(step, "type")?;
            let has_sub_type = pointer_mode(step, "subType")?;
            let has_length = pointer_mode(step, "length")?;
            let has_precision = pointer_mode(step, "precision")?;
            let has_scale = pointer_mode(step, "scale")?;
            let has_nullable = pointer_mode(step, "nullable")?;

            // A recorded pointer keeps a writable buffer even for a zero or
            // negative length, where the driver writes no text. The length is a
            // SQLWCHAR-unit count.
            let mut name_buffer = vec![0u16; usize::try_from(buffer_length).unwrap_or(0).max(1)];
            let mut string_length: SQLSMALLINT = 0;
            let mut type_: SQLSMALLINT = 0;
            let mut sub_type: SQLSMALLINT = 0;
            let mut length: SQLLEN = 0;
            let mut precision: SQLSMALLINT = 0;
            let mut scale: SQLSMALLINT = 0;
            let mut nullable: SQLSMALLINT = 0;

            let return_code = driver.get_desc_rec_w(
                handle,
                rec,
                has_name.then_some(name_buffer.as_mut_slice()),
                buffer_length,
                has_string_length.then_some(&mut string_length),
                has_type.then_some(&mut type_),
                has_sub_type.then_some(&mut sub_type),
                has_length.then_some(&mut length),
                has_precision.then_some(&mut precision),
                has_scale.then_some(&mut scale),
                has_nullable.then_some(&mut nullable),
            );

            let success = return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO;
            let result = success.then(|| {
                let mut object = serde_json::Map::new();
                if has_name {
                    let end = name_buffer
                        .iter()
                        .position(|unit| *unit == 0)
                        .unwrap_or(name_buffer.len());
                    object.insert(
                        "text".to_owned(),
                        serde_json::json!(String::from_utf16_lossy(&name_buffer[..end])),
                    );
                }
                if has_string_length {
                    object.insert("stringLength".to_owned(), serde_json::json!(string_length));
                }
                if has_type {
                    object.insert("type".to_owned(), serde_json::json!(type_));
                }
                if has_sub_type {
                    object.insert("subType".to_owned(), serde_json::json!(sub_type));
                }
                if has_length {
                    object.insert("length".to_owned(), serde_json::json!(length));
                }
                if has_precision {
                    object.insert("precision".to_owned(), serde_json::json!(precision));
                }
                if has_scale {
                    object.insert("scale".to_owned(), serde_json::json!(scale));
                }
                if has_nullable {
                    object.insert("nullable".to_owned(), serde_json::json!(nullable));
                }
                serde_json::Value::Object(object)
            });
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_DESC, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLSetDescField" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let rec = arg_i64(step, "recNumber")?;
            let rec = SQLSMALLINT::try_from(rec).map_err(|_| {
                format!("step '{}': recNumber {rec} is outside SQLSMALLINT", step.id)
            })?;
            let field = field_identifier_code(step, arg_str(step, "field")?)?;
            let field_code = field as SQLSMALLINT;
            let return_code = if let Some(text) =
                step.args.get("text").and_then(serde_json::Value::as_str)
            {
                let buffer_length = arg_i64(step, "bufferLength")?;
                let buffer_length = SQLINTEGER::try_from(buffer_length).map_err(|_| {
                    format!(
                        "step '{}': bufferLength {buffer_length} is outside SQLINTEGER",
                        step.id
                    )
                })?;
                let mut bytes = text.as_bytes().to_vec();
                bytes.push(0);
                driver.set_desc_field_character(handle, rec, field_code, &bytes, buffer_length)
            } else if let Some(value) = step.args.get("value").and_then(serde_json::Value::as_str) {
                // A record or header pointer field: "buffer" is a real address,
                // "null" is the null pointer. The anchor outlives the call
                // because the host stores the address.
                let mut anchor = [0u8; std::mem::size_of::<usize>()];
                let pointer = match value {
                    "buffer" => {
                        // The address only has to be non-null; the field stores
                        // it and SQLGetDescField reports only whether it is set.
                        Some(anchor.as_mut_ptr().cast::<std::ffi::c_void>())
                    }
                    "null" => None,
                    other => {
                        return Err(format!(
                            "step '{}': unknown SQLSetDescField value '{other}'",
                            step.id
                        ));
                    }
                };
                driver.set_desc_field_pointer(handle, rec, field_code, pointer)
            } else {
                let value = arg_i64(step, "value")?;
                let buffer_length = match step.args.get("bufferLength") {
                    None | Some(serde_json::Value::Null) => 0,
                    Some(value) => value.as_i64().ok_or_else(|| {
                        format!("step '{}': bufferLength is not a number", step.id)
                    })?,
                };
                let buffer_length = SQLINTEGER::try_from(buffer_length).map_err(|_| {
                    format!(
                        "step '{}': bufferLength {buffer_length} is outside SQLINTEGER",
                        step.id
                    )
                })?;
                driver.set_desc_field_numeric(
                    handle,
                    rec,
                    field_code,
                    value as SQLLEN,
                    buffer_length,
                )
            };
            Ok(outcome(driver, return_code, SQL_HANDLE_DESC, handle, pick))
        }
        "SQLSetDescFieldW" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let rec = arg_i64(step, "recNumber")?;
            let rec = SQLSMALLINT::try_from(rec).map_err(|_| {
                format!("step '{}': recNumber {rec} is outside SQLSMALLINT", step.id)
            })?;
            let field = field_identifier_code(step, arg_str(step, "field")?)?;
            let field_code = field as SQLSMALLINT;
            let return_code = if let Some(text) =
                step.args.get("text").and_then(serde_json::Value::as_str)
            {
                let buffer_length = arg_i64(step, "bufferLength")?;
                let buffer_length = SQLINTEGER::try_from(buffer_length).map_err(|_| {
                    format!(
                        "step '{}': bufferLength {buffer_length} is outside SQLINTEGER",
                        step.id
                    )
                })?;
                // The wide capture's `bufferLength` is a UTF-16LE byte count and
                // its text includes the NUL unit.
                let mut units: Vec<u16> = text.encode_utf16().collect();
                units.push(0);
                driver.set_desc_field_character_w(handle, rec, field_code, &units, buffer_length)
            } else if let Some(value) = step.args.get("value").and_then(serde_json::Value::as_str) {
                // A record or header pointer field: "buffer" is a real address,
                // "null" is the null pointer. The anchor outlives the call
                // because the host stores the address.
                let mut anchor = [0u8; std::mem::size_of::<usize>()];
                let pointer = match value {
                    "buffer" => {
                        // The address only has to be non-null; the field stores
                        // it and SQLGetDescField reports only whether it is set.
                        Some(anchor.as_mut_ptr().cast::<std::ffi::c_void>())
                    }
                    "null" => None,
                    other => {
                        return Err(format!(
                            "step '{}': unknown SQLSetDescFieldW value '{other}'",
                            step.id
                        ));
                    }
                };
                driver.set_desc_field_pointer_w(handle, rec, field_code, pointer)
            } else {
                let value = arg_i64(step, "value")?;
                let buffer_length = match step.args.get("bufferLength") {
                    None | Some(serde_json::Value::Null) => 0,
                    Some(value) => value.as_i64().ok_or_else(|| {
                        format!("step '{}': bufferLength is not a number", step.id)
                    })?,
                };
                let buffer_length = SQLINTEGER::try_from(buffer_length).map_err(|_| {
                    format!(
                        "step '{}': bufferLength {buffer_length} is outside SQLINTEGER",
                        step.id
                    )
                })?;
                driver.set_desc_field_numeric_w(
                    handle,
                    rec,
                    field_code,
                    value as SQLLEN,
                    buffer_length,
                )
            };
            Ok(outcome(driver, return_code, SQL_HANDLE_DESC, handle, pick))
        }
        "SQLSetDescRec" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let rec = arg_i64(step, "recNumber")?;
            let rec = SQLSMALLINT::try_from(rec).map_err(|_| {
                format!("step '{}': recNumber {rec} is outside SQLSMALLINT", step.id)
            })?;
            let type_code = bind_target_type_code(arg_str(step, "type")?)?;
            let sub_type = arg_i64(step, "subType")?;
            let sub_type = SQLSMALLINT::try_from(sub_type).map_err(|_| {
                format!(
                    "step '{}': subType {sub_type} is outside SQLSMALLINT",
                    step.id
                )
            })?;
            let length = arg_i64(step, "length")? as SQLLEN;
            let precision = arg_i64(step, "precision")?;
            let precision = SQLSMALLINT::try_from(precision).map_err(|_| {
                format!(
                    "step '{}': precision {precision} is outside SQLSMALLINT",
                    step.id
                )
            })?;
            let scale = arg_i64(step, "scale")?;
            let scale = SQLSMALLINT::try_from(scale)
                .map_err(|_| format!("step '{}': scale {scale} is outside SQLSMALLINT", step.id))?;
            // "buffer" is a real (non-null) anchor address, "null" is the null
            // pointer. The host stores the address and only ever tests it.
            let mut data_anchor = [0u8; std::mem::size_of::<usize>()];
            let mut string_length_anchor = [0u8; std::mem::size_of::<usize>()];
            let mut indicator_anchor = [0u8; std::mem::size_of::<usize>()];
            let pointer = |name: &str,
                           anchor: &mut [u8; std::mem::size_of::<usize>()]|
             -> Result<Option<SQLPOINTER>, String> {
                match arg_str(step, name)? {
                    "buffer" => Ok(Some(anchor.as_mut_ptr().cast::<std::ffi::c_void>())),
                    "null" => Ok(None),
                    other => Err(format!(
                        "step '{}': unknown SQLSetDescRec {name} '{other}'",
                        step.id
                    )),
                }
            };
            let data_ptr = pointer("dataPtr", &mut data_anchor)?;
            let string_length_ptr = pointer("stringLengthPtr", &mut string_length_anchor)?;
            let indicator_ptr = pointer("indicatorPtr", &mut indicator_anchor)?;
            let return_code = driver.set_desc_rec(
                handle,
                rec,
                type_code,
                sub_type,
                length,
                precision,
                scale,
                data_ptr,
                string_length_ptr,
                indicator_ptr,
            );
            Ok(outcome(driver, return_code, SQL_HANDLE_DESC, handle, pick))
        }
        "SQLCopyDesc" => {
            let source = state.handle(arg_str(step, "source")?)?;
            let target = state.handle(arg_str(step, "target")?)?;
            let return_code = driver.copy_desc(source, target);
            // Diagnostics post on the target descriptor; an invalid source
            // posts none, which the capture matches as a null SQLSTATE.
            Ok(outcome(driver, return_code, SQL_HANDLE_DESC, target, pick))
        }
        "SQLRowCount" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let (return_code, row_count) = driver.row_count(handle);
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| serde_json::json!({ "rowCount": row_count }));
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_STMT, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetTypeInfo" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let data_type = arg_i64(step, "dataType")?;
            let data_type = SQLSMALLINT::try_from(data_type).map_err(|_| {
                format!(
                    "step '{}': dataType {data_type} is outside SQLSMALLINT",
                    step.id
                )
            })?;
            // The numeric value is authoritative; the captured symbol is
            // validated when it is present.
            if let Some(name) = step
                .args
                .get("dataTypeName")
                .and_then(serde_json::Value::as_str)
            {
                let named = data_type_code(name)?;
                if named != data_type {
                    return Err(format!(
                        "step '{}': dataTypeName '{name}' is {named}, but dataType is {data_type}",
                        step.id
                    ));
                }
            }
            let all_types = step
                .args
                .get("sqlAllTypes")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            if all_types != (data_type == crate::type_info::SQL_ALL_TYPES) {
                return Err(format!(
                    "step '{}': sqlAllTypes {all_types} does not match dataType {data_type}",
                    step.id
                ));
            }
            let return_code = driver.get_type_info(handle, data_type);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLTables" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let table = filter_arg(step, "table")?;
            let table_type = filter_arg(step, "tableType")?;
            let return_code = driver.tables(handle, catalog, schema, table, table_type);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLColumns" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let table = filter_arg(step, "table")?;
            let column = filter_arg(step, "column")?;
            let return_code = driver.columns(handle, catalog, schema, table, column);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLPrimaryKeys" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let table = filter_arg(step, "table")?;
            let return_code = driver.primary_keys(handle, catalog, schema, table);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLForeignKeys" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let pk_catalog = filter_arg(step, "pkCatalog")?;
            let pk_schema = filter_arg(step, "pkSchema")?;
            let pk_table = filter_arg(step, "pkTable")?;
            let fk_catalog = filter_arg(step, "fkCatalog")?;
            let fk_schema = filter_arg(step, "fkSchema")?;
            let fk_table = filter_arg(step, "fkTable")?;
            let return_code = driver.foreign_keys(
                handle, pk_catalog, pk_schema, pk_table, fk_catalog, fk_schema, fk_table,
            );
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLStatistics" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let table = filter_arg(step, "table")?;
            let unique = index_type_code(arg_str(step, "unique")?)?;
            let reserved = reserved_option_code(arg_str(step, "reserved")?)?;
            let return_code = driver.statistics(handle, catalog, schema, table, unique, reserved);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLSpecialColumns" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let identifier_type = identifier_type_code(arg_str(step, "identifierType")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let table = filter_arg(step, "table")?;
            let scope = scope_code(arg_str(step, "scope")?)?;
            let nullable = nullability_code(arg_str(step, "nullable")?)?;
            let return_code = driver.special_columns(
                handle,
                identifier_type,
                catalog,
                schema,
                table,
                scope,
                nullable,
            );
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLProcedures" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let proc = filter_arg(step, "proc")?;
            let return_code = driver.procedures(handle, catalog, schema, proc);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLProcedureColumns" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let proc = filter_arg(step, "proc")?;
            let column = filter_arg(step, "column")?;
            let return_code = driver.procedure_columns(handle, catalog, schema, proc, column);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLTablePrivileges" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let table = filter_arg(step, "table")?;
            let return_code = driver.table_privileges(handle, catalog, schema, table);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLColumnPrivileges" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let catalog = filter_arg(step, "catalog")?;
            let schema = filter_arg(step, "schema")?;
            let table = filter_arg(step, "table")?;
            let column = filter_arg(step, "column")?;
            let return_code = driver.column_privileges(handle, catalog, schema, table, column);
            Ok(outcome(driver, return_code, SQL_HANDLE_STMT, handle, pick))
        }
        "SQLGetInfo" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let info_type = arg_i64(step, "infoType")?;
            let info_type = SQLUSMALLINT::try_from(info_type).map_err(|_| {
                format!(
                    "step '{}': infoType {info_type} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            let name = arg_str(step, "infoTypeName")?;
            let named = info_type_code(name)?;
            if named != info_type {
                return Err(format!(
                    "step '{}': infoTypeName '{name}' is {named}, but infoType is {info_type}",
                    step.id
                ));
            }
            let buffer_length = output_buffer_length(step)?;
            let null_value = info_value_null(step)?;
            let (return_code, bytes, string_length) =
                driver.get_info(handle, info_type, buffer_length, null_value);
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| get_info_result(info_type, null_value, &bytes, string_length));
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_DBC, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetFunctions" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            let function_id = arg_i64(step, "functionId")?;
            let function_id = SQLUSMALLINT::try_from(function_id).map_err(|_| {
                format!(
                    "step '{}': functionId {function_id} is outside SQLUSMALLINT",
                    step.id
                )
            })?;
            // The numeric id is authoritative; the symbol is validated when
            // the capture records one.
            if let Some(name) = step
                .args
                .get("functionName")
                .and_then(serde_json::Value::as_str)
            {
                let named = function_id_code(name)?;
                if named != function_id {
                    return Err(format!(
                        "step '{}': functionName '{name}' is {named}, but functionId is {function_id}",
                        step.id
                    ));
                }
            }
            let (return_code, words) = driver.get_functions(handle, function_id);
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| get_functions_result(function_id, &words));
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_DBC, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLNativeSql" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            // The capture records the text or a JSON null. The buffer is
            // NUL-terminated like the capture tool's; `textLength` selects an
            // explicit prefix, and `appliedText` is reference-only.
            let mut text = match step.args.get("input") {
                None | Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::String(sql)) => {
                    let mut bytes = sql.as_bytes().to_vec();
                    bytes.push(0);
                    Some(bytes)
                }
                Some(other) => {
                    return Err(format!(
                        "step '{}': unsupported nativeSql input {other:?}",
                        step.id
                    ));
                }
            };
            let text_length = statement_text_length(step)?;
            let buffer_length =
                SQLINTEGER::try_from(arg_i64(step, "bufferLength")?).map_err(|_| {
                    format!(
                        "step '{}': bufferLength is outside the SQLINTEGER range",
                        step.id
                    )
                })?;
            let null_output = match arg_str(step, "outStatementText")? {
                "buffer" => false,
                "null" => true,
                other => {
                    return Err(format!(
                        "step '{}': unknown outStatementText kind '{other}'",
                        step.id
                    ));
                }
            };
            let (return_code, text_out, text_length_2) = driver.native_sql(
                handle,
                text.as_deref_mut(),
                text_length,
                buffer_length,
                null_output,
            );
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| serde_json::json!({ "text": text_out, "textLength": text_length_2 }));
            // Truncation is a warning (`SQL_SUCCESS_WITH_INFO`/`01004`), so
            // resolve the SQLSTATE for every non-success return.
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_DBC, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLNativeSqlW" => {
            let handle = state.handle(arg_str(step, "handle")?)?;
            // The input is decoded from JSON text into UTF-16LE code units and
            // NUL-terminated like the capture tool's; `textLength` selects an
            // explicit unit prefix, and `appliedText` is reference-only.
            let mut text = match step.args.get("input") {
                None | Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::String(sql)) => {
                    let mut units: Vec<u16> = sql.encode_utf16().collect();
                    units.push(0);
                    Some(units)
                }
                Some(other) => {
                    return Err(format!(
                        "step '{}': unsupported nativeSqlW input {other:?}",
                        step.id
                    ));
                }
            };
            let text_length = statement_text_length(step)?;
            let buffer_length =
                SQLINTEGER::try_from(arg_i64(step, "bufferLength")?).map_err(|_| {
                    format!(
                        "step '{}': bufferLength is outside the SQLINTEGER range",
                        step.id
                    )
                })?;
            let null_output = match arg_str(step, "outStatementText")? {
                "buffer" => false,
                "null" => true,
                other => {
                    return Err(format!(
                        "step '{}': unknown outStatementText kind '{other}'",
                        step.id
                    ));
                }
            };
            let (return_code, text_out, text_length_2) = driver.native_sql_w(
                handle,
                text.as_deref_mut(),
                text_length,
                buffer_length,
                null_output,
            );
            let result = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
                .then(|| serde_json::json!({ "text": text_out, "textLength": text_length_2 }));
            let sql_state = if return_code != SQL_SUCCESS {
                resolve_sql_state(driver, SQL_HANDLE_DBC, handle, pick)
            } else {
                None
            };
            Ok(ActualOutcome {
                return_code,
                sql_state,
                native_error: None,
                message: None,
                result,
            })
        }
        "SQLGetDiagRec" => {
            let handle_type_name = arg_str(step, "handleType")?;
            let handle_type = handle_type_code(handle_type_name)?;
            let handle = state.handle_of_type(handle_type_name)?;
            let record = record_number(step)?;
            // The capture records no diagnostics for this step, so the
            // outcome carries only the return code.
            let (return_code, _) = driver.get_diag_rec(handle_type, handle, record);
            Ok(plain(return_code))
        }
        "SQLGetDiagField" => {
            let handle_type_name = arg_str(step, "handleType")?;
            let handle_type = handle_type_code(handle_type_name)?;
            let handle = state.handle_of_type(handle_type_name)?;
            match arg_str(step, "identifier")? {
                "SQL_DIAG_NUMBER" => {
                    let (return_code, count) = driver.get_diag_field(handle_type, handle);
                    Ok(ActualOutcome {
                        return_code,
                        sql_state: None,
                        native_error: None,
                        message: None,
                        result: Some(serde_json::json!({ "count": count })),
                    })
                }
                "SQL_DIAG_CURSOR_ROW_COUNT" => {
                    let (return_code, value) =
                        driver.get_diag_cursor_row_count(handle_type, handle);
                    Ok(ActualOutcome {
                        return_code,
                        sql_state: None,
                        native_error: None,
                        message: None,
                        result: Some(serde_json::json!({ "value": value })),
                    })
                }
                other => Err(format!("unsupported diagnostic identifier '{other}'")),
            }
        }
        other => Err(format!(
            "step '{}': call '{}' is not mapped by the replay runner",
            step.id, other
        )),
    }
}

/// An outcome with no derived diagnostic, for calls whose capture records
/// none (env allocation, diagnostic probes).
fn plain(return_code: i16) -> ActualOutcome {
    ActualOutcome {
        return_code,
        sql_state: None,
        native_error: None,
        message: None,
        result: None,
    }
}

fn outcome(
    driver: &dyn DriverApi,
    return_code: SQLRETURN,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    pick: DiagnosticPick,
) -> ActualOutcome {
    let sql_state = if return_code != crate::SQL_SUCCESS {
        resolve_sql_state(driver, handle_type, handle, pick)
    } else {
        None
    };
    ActualOutcome {
        return_code,
        sql_state,
        native_error: None,
        message: None,
        result: None,
    }
}

/// The parameter numbers a captured execute step records output values for.
fn expected_output_parameters(step: &Step) -> Option<Vec<SQLUSMALLINT>> {
    let outputs = step.result.as_ref()?.get("outputs")?.as_array()?;
    let parameters: Vec<SQLUSMALLINT> = outputs
        .iter()
        .filter_map(|output| output.get("parameter")?.as_u64())
        .filter_map(|parameter| SQLUSMALLINT::try_from(parameter).ok())
        .collect();
    (!parameters.is_empty()).then_some(parameters)
}

/// Lowercase hexadecimal, matching the capture tool's output-buffer encoding.
fn hex_lower(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap_or(());
        text
    })
}

/// Which diagnostic record the capture asserted: the first (default), or the
/// last (multi-record captures, like the connect informational records
/// before a truncation state).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiagnosticPick {
    First,
    Last,
}

fn diagnostic_pick(step: &Step) -> Result<DiagnosticPick, String> {
    match step.args.get("diagnostic") {
        None | Some(serde_json::Value::Null) => Ok(DiagnosticPick::First),
        Some(serde_json::Value::String(value)) if value == "first" => Ok(DiagnosticPick::First),
        Some(serde_json::Value::String(value)) if value == "last" => Ok(DiagnosticPick::Last),
        Some(other) => Err(format!(
            "step '{}': unknown diagnostic selection {other:?}",
            step.id
        )),
    }
}

/// The SQLSTATE of the record the capture selected: record 1 for `First`,
/// the record-count record for `Last`.
fn resolve_sql_state(
    driver: &dyn DriverApi,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    pick: DiagnosticPick,
) -> Option<String> {
    match pick {
        DiagnosticPick::First => driver.get_diag_rec(handle_type, handle, 1).1,
        DiagnosticPick::Last => {
            let (return_code, count) = driver.get_diag_field(handle_type, handle);
            if return_code != crate::SQL_SUCCESS || count < 1 || count > i16::MAX as i32 {
                return None;
            }
            driver
                .get_diag_rec(handle_type, handle, count as SQLSMALLINT)
                .1
        }
    }
}

fn alloc_handle(
    driver: &dyn DriverApi,
    state: &mut ReplayState,
    step: &Step,
    pick: DiagnosticPick,
) -> Result<ActualOutcome, String> {
    match arg_str(step, "handleType")? {
        "SQL_HANDLE_ENV" => {
            let (return_code, env) = driver.alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
            state.remember_env(env)?;
            Ok(plain(return_code))
        }
        "SQL_HANDLE_DBC" => {
            expect_arg(step, "input", "env")?;
            let (return_code, dbc) = driver.alloc_handle(SQL_HANDLE_DBC, state.env);
            state.remember_dbc(dbc)?;
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_ENV,
                state.env,
                pick,
            ))
        }
        "SQL_HANDLE_STMT" => {
            expect_arg(step, "input", "dbc")?;
            let (return_code, stmt) = driver.alloc_handle(SQL_HANDLE_STMT, state.dbc);
            state.remember_stmt(stmt)?;
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_DBC,
                state.dbc,
                pick,
            ))
        }
        "SQL_HANDLE_DESC" => {
            expect_arg(step, "input", "dbc")?;
            let (return_code, desc) = driver.alloc_handle(SQL_HANDLE_DESC, state.dbc);
            state.remember_desc(desc)?;
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_DBC,
                state.dbc,
                pick,
            ))
        }
        other => Err(format!("unsupported handle type '{other}'")),
    }
}

/// Decode one captured `SQLTables` filter argument.
///
/// `kind` is `"null"`, `"nts"`, or `"explicit"`; the matching `<name>Text`
/// carries the ANSI text (including an empty string) and `<name>Length` the
/// explicit length.
fn filter_arg(step: &Step, name: &str) -> Result<FilterArg, String> {
    let kind = arg_str(step, name)?;
    if kind == "null" {
        return Ok(FilterArg::null());
    }
    let text_key = format!("{name}Text");
    let text = step
        .args
        .get(&text_key)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("step '{}': missing string arg '{text_key}'", step.id))?;
    match kind {
        "nts" => Ok(FilterArg::nts(text.as_bytes())),
        "explicit" => {
            let length_key = format!("{name}Length");
            let length = arg_i64(step, &length_key)?;
            let length = SQLSMALLINT::try_from(length).map_err(|_| {
                format!(
                    "step '{}': {length_key} {length} is outside SQLSMALLINT",
                    step.id
                )
            })?;
            Ok(FilterArg::explicit(text.as_bytes(), length))
        }
        other => Err(format!(
            "step '{}': unknown {name} filter kind '{other}'",
            step.id
        )),
    }
}

/// Map a captured `SQLStatistics.Unique` symbol onto its ODBC value.
fn index_type_code(name: &str) -> Result<SQLUSMALLINT, String> {
    match name {
        "SQL_INDEX_UNIQUE" => Ok(0),
        "SQL_INDEX_ALL" => Ok(1),
        other => Err(format!("unknown SQLStatistics Unique option '{other}'")),
    }
}

/// Map a captured `SQLStatistics.Reserved` symbol onto its ODBC value.
fn reserved_option_code(name: &str) -> Result<SQLUSMALLINT, String> {
    match name {
        "SQL_QUICK" => Ok(0),
        "SQL_ENSURE" => Ok(1),
        other => Err(format!("unknown SQLStatistics Reserved option '{other}'")),
    }
}

/// Map a captured `SQLSpecialColumns.IdentifierType` symbol onto its ODBC
/// value.
fn identifier_type_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_BEST_ROWID" => Ok(1),
        "SQL_ROWVER" => Ok(2),
        other => Err(format!(
            "unknown SQLSpecialColumns IdentifierType '{other}'"
        )),
    }
}

/// Map a captured `SQLSpecialColumns.Scope` symbol onto its ODBC value.
fn scope_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_SCOPE_CURROW" => Ok(0),
        "SQL_SCOPE_TRANSACTION" => Ok(1),
        "SQL_SCOPE_SESSION" => Ok(2),
        other => Err(format!("unknown SQLSpecialColumns Scope '{other}'")),
    }
}

/// Map a captured `SQLSpecialColumns.Nullable` symbol onto its ODBC value.
fn nullability_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_NO_NULLS" => Ok(0),
        "SQL_NULLABLE" => Ok(1),
        other => Err(format!("unknown SQLSpecialColumns Nullable '{other}'")),
    }
}

/// Map a captured target-type symbol onto its C type identifier.
fn target_type_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_C_CHAR" => Ok(SQL_C_CHAR),
        "SQL_C_WCHAR" => Ok(SQL_C_WCHAR),
        "SQL_C_BIT" => Ok(SQL_C_BIT),
        "SQL_C_STINYINT" => Ok(SQL_C_STINYINT),
        "SQL_C_UTINYINT" => Ok(SQL_C_UTINYINT),
        "SQL_C_SSHORT" => Ok(SQL_C_SSHORT),
        "SQL_C_USHORT" => Ok(SQL_C_USHORT),
        "SQL_C_SLONG" => Ok(SQL_C_SLONG),
        "SQL_C_ULONG" => Ok(SQL_C_ULONG),
        "SQL_C_SBIGINT" => Ok(SQL_C_SBIGINT),
        "SQL_C_UBIGINT" => Ok(SQL_C_UBIGINT),
        "SQL_C_FLOAT" => Ok(SQL_C_FLOAT),
        "SQL_C_DOUBLE" => Ok(SQL_C_DOUBLE),
        "SQL_C_TYPE_DATE" => Ok(SQL_C_TYPE_DATE),
        "SQL_C_TYPE_TIME" => Ok(SQL_C_TYPE_TIME),
        "SQL_C_TYPE_TIMESTAMP" => Ok(SQL_C_TYPE_TIMESTAMP),
        "SQL_C_DEFAULT" => Ok(SQL_C_DEFAULT),
        "SQL_C_BINARY" => Ok(SQL_C_BINARY),
        "SQL_C_NUMERIC" => Ok(SQL_C_NUMERIC),
        "SQL_C_GUID" => Ok(SQL_C_GUID),
        "SQL_C_INTERVAL_YEAR" => Ok(SQL_C_INTERVAL_YEAR),
        "SQL_C_INTERVAL_MONTH" => Ok(SQL_C_INTERVAL_MONTH),
        "SQL_C_INTERVAL_DAY" => Ok(SQL_C_INTERVAL_DAY),
        "SQL_C_INTERVAL_HOUR" => Ok(SQL_C_INTERVAL_HOUR),
        "SQL_C_INTERVAL_MINUTE" => Ok(SQL_C_INTERVAL_MINUTE),
        "SQL_C_INTERVAL_SECOND" => Ok(SQL_C_INTERVAL_SECOND),
        "SQL_C_INTERVAL_YEAR_TO_MONTH" => Ok(SQL_C_INTERVAL_YEAR_TO_MONTH),
        "SQL_C_INTERVAL_DAY_TO_HOUR" => Ok(SQL_C_INTERVAL_DAY_TO_HOUR),
        "SQL_C_INTERVAL_DAY_TO_MINUTE" => Ok(SQL_C_INTERVAL_DAY_TO_MINUTE),
        "SQL_C_INTERVAL_DAY_TO_SECOND" => Ok(SQL_C_INTERVAL_DAY_TO_SECOND),
        "SQL_C_INTERVAL_HOUR_TO_MINUTE" => Ok(SQL_C_INTERVAL_HOUR_TO_MINUTE),
        "SQL_C_INTERVAL_HOUR_TO_SECOND" => Ok(SQL_C_INTERVAL_HOUR_TO_SECOND),
        "SQL_C_INTERVAL_MINUTE_TO_SECOND" => Ok(SQL_C_INTERVAL_MINUTE_TO_SECOND),
        other => {
            // An unknown C identifier is captured as a bare numeric `SQL_C(n)`
            // so its error path can replay.
            let number = other
                .strip_prefix("SQL_C(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown SQLGetData target type '{other}'"))?;
            number
                .parse::<SQLSMALLINT>()
                .map_err(|_| format!("SQLGetData target type '{other}' is outside SQLSMALLINT"))
        }
    }
}

/// Map a captured `SQLBindCol` target-type symbol onto its C type identifier.
/// Unlike `SQLGetData`, binding accepts the known-but-deferred targets; the
/// capture may also record a bare numeric identifier as `SQL_C(n)`.
fn bind_target_type_code(name: &str) -> Result<SQLSMALLINT, String> {
    let target_type = match name {
        "SQL_C_CHAR" => SQL_C_CHAR,
        "SQL_C_WCHAR" => SQL_C_WCHAR,
        "SQL_C_BIT" => SQL_C_BIT,
        "SQL_C_STINYINT" => SQL_C_STINYINT,
        "SQL_C_UTINYINT" => SQL_C_UTINYINT,
        "SQL_C_SSHORT" => SQL_C_SSHORT,
        "SQL_C_USHORT" => SQL_C_USHORT,
        "SQL_C_SLONG" => SQL_C_SLONG,
        "SQL_C_ULONG" => SQL_C_ULONG,
        "SQL_C_SBIGINT" => SQL_C_SBIGINT,
        "SQL_C_UBIGINT" => SQL_C_UBIGINT,
        "SQL_C_FLOAT" => SQL_C_FLOAT,
        "SQL_C_DOUBLE" => SQL_C_DOUBLE,
        "SQL_C_TYPE_DATE" => SQL_C_TYPE_DATE,
        "SQL_C_TYPE_TIME" => SQL_C_TYPE_TIME,
        "SQL_C_TYPE_TIMESTAMP" => SQL_C_TYPE_TIMESTAMP,
        "SQL_C_DEFAULT" => SQL_C_DEFAULT,
        "SQL_C_BINARY" => SQL_C_BINARY,
        "SQL_C_NUMERIC" => SQL_C_NUMERIC,
        "SQL_C_GUID" => SQL_C_GUID,
        "SQL_C_INTERVAL_YEAR" => SQL_C_INTERVAL_YEAR,
        "SQL_C_INTERVAL_MONTH" => SQL_C_INTERVAL_MONTH,
        "SQL_C_INTERVAL_DAY" => SQL_C_INTERVAL_DAY,
        "SQL_C_INTERVAL_HOUR" => SQL_C_INTERVAL_HOUR,
        "SQL_C_INTERVAL_MINUTE" => SQL_C_INTERVAL_MINUTE,
        "SQL_C_INTERVAL_SECOND" => SQL_C_INTERVAL_SECOND,
        "SQL_C_INTERVAL_YEAR_TO_MONTH" => SQL_C_INTERVAL_YEAR_TO_MONTH,
        "SQL_C_INTERVAL_DAY_TO_HOUR" => SQL_C_INTERVAL_DAY_TO_HOUR,
        "SQL_C_INTERVAL_DAY_TO_MINUTE" => SQL_C_INTERVAL_DAY_TO_MINUTE,
        "SQL_C_INTERVAL_DAY_TO_SECOND" => SQL_C_INTERVAL_DAY_TO_SECOND,
        "SQL_C_INTERVAL_HOUR_TO_MINUTE" => SQL_C_INTERVAL_HOUR_TO_MINUTE,
        "SQL_C_INTERVAL_HOUR_TO_SECOND" => SQL_C_INTERVAL_HOUR_TO_SECOND,
        "SQL_C_INTERVAL_MINUTE_TO_SECOND" => SQL_C_INTERVAL_MINUTE_TO_SECOND,
        other => {
            let number = other
                .strip_prefix("SQL_C(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown SQLBindCol target type '{other}'"))?;
            return number
                .parse::<SQLSMALLINT>()
                .map_err(|_| format!("SQLBindCol target type '{other}' is outside SQLSMALLINT"));
        }
    };
    Ok(target_type)
}

/// `SQL_ATTR_KEYSET_SIZE` and the ODBC 2.x alias `SQL_ROWSET_SIZE`. The host
/// treats both as unknown attributes, but a capture that names them still has
/// to replay so its red outcome can be asserted.
const SQL_ATTR_KEYSET_SIZE: SQLINTEGER = 8;
const SQL_ROWSET_SIZE: SQLINTEGER = 9;

/// Map a captured statement-attribute symbol onto its identifier.
fn statement_attribute_code(name: &str) -> Result<SQLINTEGER, String> {
    match name {
        "SQL_ATTR_APP_ROW_DESC" => Ok(SQL_ATTR_APP_ROW_DESC),
        "SQL_ATTR_APP_PARAM_DESC" => Ok(SQL_ATTR_APP_PARAM_DESC),
        "SQL_ATTR_IMP_ROW_DESC" => Ok(SQL_ATTR_IMP_ROW_DESC),
        "SQL_ATTR_IMP_PARAM_DESC" => Ok(SQL_ATTR_IMP_PARAM_DESC),
        "SQL_ATTR_CURSOR_TYPE" => Ok(SQL_ATTR_CURSOR_TYPE),
        "SQL_ATTR_CONCURRENCY" => Ok(SQL_ATTR_CONCURRENCY),
        "SQL_ATTR_USE_BOOKMARKS" => Ok(SQL_ATTR_USE_BOOKMARKS),
        "SQL_ATTR_ROW_BIND_TYPE" => Ok(SQL_ATTR_ROW_BIND_TYPE),
        "SQL_ATTR_ROW_BIND_OFFSET_PTR" => Ok(crate::SQL_ATTR_ROW_BIND_OFFSET_PTR),
        "SQL_ATTR_FETCH_BOOKMARK_PTR" => Ok(crate::SQL_ATTR_FETCH_BOOKMARK_PTR),
        "SQL_ATTR_ROW_ARRAY_SIZE" => Ok(SQL_ATTR_ROW_ARRAY_SIZE),
        "SQL_ATTR_ROW_STATUS_PTR" => Ok(crate::SQL_ATTR_ROW_STATUS_PTR),
        "SQL_ATTR_ROWS_FETCHED_PTR" => Ok(crate::SQL_ATTR_ROWS_FETCHED_PTR),
        "SQL_ATTR_MAX_ROWS" => Ok(SQL_ATTR_MAX_ROWS),
        "SQL_ATTR_ROW_NUMBER" => Ok(SQL_ATTR_ROW_NUMBER),
        "SQL_ATTR_CURSOR_SCROLLABLE" => Ok(SQL_ATTR_CURSOR_SCROLLABLE),
        "SQL_ATTR_CURSOR_SENSITIVITY" => Ok(SQL_ATTR_CURSOR_SENSITIVITY),
        "SQL_ATTR_KEYSET_SIZE" => Ok(SQL_ATTR_KEYSET_SIZE),
        "SQL_ROWSET_SIZE" => Ok(SQL_ROWSET_SIZE),
        other => Err(format!("unknown statement attribute '{other}'")),
    }
}

/// Map a captured `SQLFetchScroll` orientation symbol onto its value.
fn fetch_orientation_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_FETCH_NEXT" => Ok(crate::SQL_FETCH_NEXT),
        "SQL_FETCH_PRIOR" => Ok(crate::SQL_FETCH_PRIOR),
        "SQL_FETCH_FIRST" => Ok(crate::SQL_FETCH_FIRST),
        "SQL_FETCH_LAST" => Ok(crate::SQL_FETCH_LAST),
        "SQL_FETCH_ABSOLUTE" => Ok(crate::SQL_FETCH_ABSOLUTE),
        "SQL_FETCH_RELATIVE" => Ok(crate::SQL_FETCH_RELATIVE),
        "SQL_FETCH_BOOKMARK" => Ok(crate::SQL_FETCH_BOOKMARK),
        "SQL_FETCH_RESUME" => Ok(crate::SQL_FETCH_RESUME),
        other => {
            let number = other
                .strip_prefix("FetchOrientation(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown fetch orientation '{other}'"))?;
            number
                .parse::<SQLSMALLINT>()
                .map_err(|_| format!("fetch orientation '{other}' is outside SQLSMALLINT"))
        }
    }
}

/// Map a row status value onto its captured symbol.
fn row_status_symbol(status: SQLUSMALLINT) -> &'static str {
    match status {
        crate::SQL_ROW_SUCCESS => "SQL_ROW_SUCCESS",
        crate::SQL_ROW_SUCCESS_WITH_INFO => "SQL_ROW_SUCCESS_WITH_INFO",
        crate::SQL_ROW_ERROR => "SQL_ROW_ERROR",
        _ => "SQL_ROW_NOROW",
    }
}

/// Map a captured `SQLBindParameter` input/output-type symbol. A value outside
/// the defined kinds is captured as a bare numeric `ParameterKind(n)` so its
/// HY105 path can replay.
fn parameter_kind_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_PARAM_INPUT" => Ok(SQL_PARAM_INPUT),
        "SQL_PARAM_INPUT_OUTPUT" => Ok(2),
        "SQL_PARAM_OUTPUT" => Ok(4),
        "SQL_PARAM_INPUT_OUTPUT_STREAM" => Ok(8),
        "SQL_PARAM_OUTPUT_STREAM" => Ok(16),
        other => {
            let number = other
                .strip_prefix("ParameterKind(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown parameter input/output type '{other}'"))?;
            number.parse::<SQLSMALLINT>().map_err(|_| {
                format!("parameter input/output type '{other}' is outside SQLSMALLINT")
            })
        }
    }
}

/// Map a captured `SQLBindParameter` SQL-type symbol.
fn sql_type_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_INTEGER" => Ok(4),
        "SQL_SMALLINT" => Ok(5),
        "SQL_TINYINT" => Ok(-6),
        "SQL_BIGINT" => Ok(-5),
        "SQL_DECIMAL" => Ok(3),
        "SQL_NUMERIC" => Ok(2),
        "SQL_DOUBLE" => Ok(8),
        "SQL_REAL" => Ok(7),
        "SQL_FLOAT" => Ok(6),
        "SQL_BIT" => Ok(-7),
        "SQL_CHAR" => Ok(1),
        "SQL_VARCHAR" => Ok(12),
        "SQL_LONGVARCHAR" => Ok(-1),
        "SQL_BINARY" => Ok(-2),
        "SQL_VARBINARY" => Ok(-3),
        "SQL_LONGVARBINARY" => Ok(-4),
        "SQL_WCHAR" => Ok(-8),
        "SQL_WVARCHAR" => Ok(-9),
        "SQL_WLONGVARCHAR" => Ok(-10),
        "SQL_GUID" => Ok(-11),
        "SQL_TYPE_DATE" => Ok(91),
        "SQL_TYPE_TIME" => Ok(92),
        "SQL_TYPE_TIMESTAMP" => Ok(93),
        other => {
            // An unknown SQL type is captured as a bare numeric `SQL_TYPE(n)`
            // so its HY004 path can replay.
            let number = other
                .strip_prefix("SQL_TYPE(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown SQL type '{other}'"))?;
            number
                .parse::<SQLSMALLINT>()
                .map_err(|_| format!("SQL type '{other}' is outside SQLSMALLINT"))
        }
    }
}

/// Whether a descriptor field carries ANSI character data.
fn is_character_descriptor_field(field: SQLUSMALLINT) -> bool {
    matches!(
        field,
        SQL_DESC_NAME
            | SQL_DESC_LABEL
            | SQL_DESC_TYPE_NAME
            | SQL_DESC_LOCAL_TYPE_NAME
            | SQL_DESC_SCHEMA_NAME
            | SQL_DESC_CATALOG_NAME
            | SQL_DESC_TABLE_NAME
            | SQL_DESC_BASE_COLUMN_NAME
            | SQL_DESC_BASE_TABLE_NAME
            | SQL_DESC_LITERAL_PREFIX
            | SQL_DESC_LITERAL_SUFFIX
    )
}

/// Whether a descriptor field carries a pointer.
fn is_pointer_descriptor_field(field: SQLUSMALLINT) -> bool {
    matches!(
        field,
        SQL_DESC_DATA_PTR
            | SQL_DESC_INDICATOR_PTR
            | SQL_DESC_OCTET_LENGTH_PTR
            | SQL_DESC_ARRAY_STATUS_PTR
            | SQL_DESC_BIND_OFFSET_PTR
            | SQL_DESC_ROWS_PROCESSED_PTR
    )
}

/// Whether a captured pointer argument is a real buffer or a null pointer.
fn pointer_mode(step: &Step, key: &str) -> Result<bool, String> {
    match step.args.get(key).and_then(serde_json::Value::as_str) {
        Some("buffer") => Ok(true),
        Some("null") => Ok(false),
        _ => Err(format!("step '{}': unknown {key} pointer mode", step.id)),
    }
}

/// Encode a captured `SQLPutData` chunk. A JSON null is a null `DataPtr`; a
/// `"value"` is a fixed-width C value written in native byte order and cut to
/// the captured length; otherwise the text is the chunk, with a NUL added for
/// `SQL_NTS`.
fn put_data_bytes(step: &Step) -> Result<Option<Vec<u8>>, String> {
    let length = arg_i64(step, "length")? as SQLLEN;
    match step.args.get("data") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(text)) => {
            if let Some(value) = step.args.get("value").and_then(serde_json::Value::as_i64) {
                let mut bytes = value.to_ne_bytes().to_vec();
                if length >= 0 {
                    bytes.resize(usize::try_from(length).unwrap_or(0), 0);
                }
                Ok(Some(bytes))
            } else {
                let mut bytes = text.as_bytes().to_vec();
                if length == SQLLEN::from(crate::SQL_NTS) {
                    bytes.push(0);
                }
                Ok(Some(bytes))
            }
        }
        Some(other) => Err(format!(
            "step '{}': unsupported SQLPutData data {other:?}",
            step.id
        )),
    }
}

fn is_character_target(target_type: SQLSMALLINT) -> bool {
    matches!(target_type, SQL_C_CHAR | SQL_C_WCHAR)
}

/// Build the captured bound-fetch `result` shape: one entry per bound column,
/// in column order, with `text` for character targets and `hex` for fixed
/// targets. A NULL value reports only the indicator (and `text: null` for a
/// character target, matching the SQLGetData capture convention).
fn bound_result(bindings: &[BoundValue]) -> serde_json::Value {
    let entries: Vec<serde_json::Value> = bindings.iter().map(bound_value_result).collect();
    serde_json::json!({ "bindings": entries })
}

fn bound_value_result(binding: &BoundValue) -> serde_json::Value {
    let mut object = serde_json::Map::new();
    object.insert("column".to_owned(), serde_json::json!(binding.column));
    if let Some(indicator) = binding.indicator {
        object.insert("indicator".to_owned(), serde_json::json!(indicator));
        if indicator == SQL_NULL_DATA {
            if is_character_target(binding.target_type) {
                object.insert("text".to_owned(), serde_json::Value::Null);
            }
            return serde_json::Value::Object(object);
        }
    }
    if binding.column == 0 {
        // A bookmark's bytes and length are driver-defined, so the capture
        // matches only the indicator. SQL Server and flex-odbc write different
        // bookmark bytes for the same row.
        return serde_json::Value::Object(object);
    }
    if is_character_target(binding.target_type) {
        object.insert(
            "text".to_owned(),
            serde_json::json!(decode_target_text(binding.target_type, &binding.bytes)),
        );
    } else if matches!(binding.target_type, SQL_C_BINARY | SQL_C_DEFAULT) {
        // Binary and default targets have no fixed C type: the indicator is
        // the byte count the driver made available, bounded by the buffer.
        let available = available_bytes(binding.bytes.len(), binding.indicator.unwrap_or(0));
        object.insert(
            "hex".to_owned(),
            serde_json::json!(hex_bytes(&binding.bytes[..available])),
        );
    } else if binding.target_type == SQL_C_NUMERIC {
        insert_numeric_fields(&mut object, &binding.bytes);
    } else {
        object.insert(
            "hex".to_owned(),
            serde_json::json!(hex_bytes(&binding.bytes)),
        );
    }
    serde_json::Value::Object(object)
}

/// The leading bytes a binary or default target made available: the
/// non-negative indicator, bounded by the allocation.
fn available_bytes(allocation: usize, indicator: SQLLEN) -> usize {
    if indicator <= 0 {
        return 0;
    }
    usize::try_from(indicator)
        .unwrap_or(usize::MAX)
        .min(allocation)
}

/// Record the reference-defined fields of `SQL_NUMERIC_STRUCT`: the signed
/// scale, the sign (1 positive, 0 negative), and the 16-byte little-endian
/// scaled integer. The precision byte is driver-defined and omitted.
fn insert_numeric_fields(object: &mut serde_json::Map<String, serde_json::Value>, bytes: &[u8]) {
    let scale = bytes.get(1).map_or(0, |byte| i8::from_ne_bytes([*byte]));
    let sign = bytes.get(2).copied().unwrap_or(0);
    let val = bytes.get(3..19).unwrap_or(&[]);
    object.insert("scale".to_owned(), serde_json::json!(scale));
    object.insert("sign".to_owned(), serde_json::json!(sign));
    object.insert("val".to_owned(), serde_json::json!(hex_bytes(val)));
}

/// Build the captured `result` shape: character targets report text, fixed
/// targets report lowercase native bytes, and NULL reports only the indicator
/// (with `text: null` for character targets).
fn get_data_result(target_type: SQLSMALLINT, indicator: SQLLEN, bytes: &[u8]) -> serde_json::Value {
    if indicator == SQL_NULL_DATA {
        return if is_character_target(target_type) {
            serde_json::json!({ "indicator": indicator, "text": null })
        } else {
            serde_json::json!({ "indicator": indicator })
        };
    }
    if is_character_target(target_type) {
        serde_json::json!({
            "indicator": indicator,
            "text": decode_target_text(target_type, bytes),
        })
    } else if matches!(target_type, SQL_C_BINARY | SQL_C_DEFAULT) {
        // The indicator is the byte count the driver made available this call.
        let available = available_bytes(bytes.len(), indicator);
        serde_json::json!({
            "indicator": indicator,
            "hex": hex_bytes(&bytes[..available]),
        })
    } else if target_type == SQL_C_NUMERIC {
        let mut object = serde_json::Map::new();
        object.insert("indicator".to_owned(), serde_json::json!(indicator));
        insert_numeric_fields(&mut object, bytes);
        serde_json::Value::Object(object)
    } else {
        serde_json::json!({
            "indicator": indicator,
            "hex": hex_bytes(bytes),
        })
    }
}

fn decode_target_text(target_type: SQLSMALLINT, bytes: &[u8]) -> String {
    if target_type == SQL_C_WCHAR {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .take_while(|unit| *unit != 0)
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        let length = bytes
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(bytes.len());
        crate::decode_ansi(&bytes[..length])
    }
}

fn hex_bytes(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(text, "{byte:02x}").unwrap_or(());
    }
    text
}

fn handle_type_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_HANDLE_ENV" => Ok(SQL_HANDLE_ENV),
        "SQL_HANDLE_DBC" => Ok(SQL_HANDLE_DBC),
        "SQL_HANDLE_STMT" => Ok(SQL_HANDLE_STMT),
        "SQL_HANDLE_DESC" => Ok(SQL_HANDLE_DESC),
        other => Err(format!("unknown handle type '{other}'")),
    }
}

/// The recorded output buffer length, else the 256-byte buffer the capture
/// tool passes by default.
fn output_buffer_length(step: &Step) -> Result<SQLSMALLINT, String> {
    match step.args.get("bufferLength") {
        None | Some(serde_json::Value::Null) => Ok(256),
        Some(value) => {
            let length = value
                .as_i64()
                .ok_or_else(|| format!("step '{}': bufferLength is not a number", step.id))?;
            SQLSMALLINT::try_from(length).map_err(|_| {
                format!(
                    "step '{}': bufferLength {length} is outside SQLSMALLINT",
                    step.id
                )
            })
        }
    }
}

/// Map a captured information-type symbol onto its numeric value. The capture
/// records `InfoType(n)` for a value it has no symbol for.
fn info_type_code(name: &str) -> Result<SQLUSMALLINT, String> {
    match name {
        "SQL_ACTIVE_STATEMENTS" => Ok(crate::SQL_ACTIVE_STATEMENTS),
        "SQL_MAX_CONCURRENT_ACTIVITIES" => Ok(crate::SQL_MAX_CONCURRENT_ACTIVITIES),
        "SQL_DRIVER_NAME" => Ok(crate::SQL_DRIVER_NAME),
        "SQL_DRIVER_VER" => Ok(crate::SQL_DRIVER_VER),
        "SQL_DBMS_NAME" => Ok(crate::SQL_DBMS_NAME),
        "SQL_DBMS_VER" => Ok(crate::SQL_DBMS_VER),
        "SQL_DRIVER_ODBC_VER" => Ok(crate::SQL_DRIVER_ODBC_VER),
        "SQL_GETDATA_EXTENSIONS" => Ok(crate::SQL_GETDATA_EXTENSIONS),
        // Default-value and range scenarios. The values come from um/sql.h and
        // um/sqlext.h in the Windows SDK, the same source the capture tool
        // uses; the SDK crate does not export these symbols.
        "SQL_MAX_DRIVER_CONNECTIONS" => Ok(0),
        "SQL_DRIVER_HDBC" => Ok(3),
        "SQL_SEARCH_PATTERN_ESCAPE" => Ok(14),
        "SQL_ROW_UPDATES" => Ok(11),
        "SQL_STRING_FUNCTIONS" => Ok(50),
        "SQL_ASYNC_MODE" => Ok(10021),
        // SQL_BOOKMARK_PERSISTENCE (um/sql.h): the SQL_BP_* bookmark-persistence
        // bitmask.
        "SQL_BOOKMARK_PERSISTENCE" => Ok(82),
        "SQL_SCROLL_OPTIONS" => Ok(crate::SQL_SCROLL_OPTIONS),
        "SQL_SCROLL_CONCURRENCY" => Ok(crate::SQL_SCROLL_CONCURRENCY),
        "SQL_FETCH_DIRECTION" => Ok(crate::SQL_FETCH_DIRECTION),
        "SQL_STATIC_SENSITIVITY" => Ok(crate::SQL_STATIC_SENSITIVITY),
        "SQL_CURSOR_COMMIT_BEHAVIOR" => Ok(crate::SQL_CURSOR_COMMIT_BEHAVIOR),
        "SQL_CURSOR_ROLLBACK_BEHAVIOR" => Ok(crate::SQL_CURSOR_ROLLBACK_BEHAVIOR),
        "SQL_DYNAMIC_CURSOR_ATTRIBUTES1" => Ok(crate::SQL_DYNAMIC_CURSOR_ATTRIBUTES1),
        "SQL_DYNAMIC_CURSOR_ATTRIBUTES2" => Ok(crate::SQL_DYNAMIC_CURSOR_ATTRIBUTES2),
        "SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1" => Ok(crate::SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1),
        "SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2" => Ok(crate::SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2),
        "SQL_KEYSET_CURSOR_ATTRIBUTES1" => Ok(crate::SQL_KEYSET_CURSOR_ATTRIBUTES1),
        "SQL_KEYSET_CURSOR_ATTRIBUTES2" => Ok(crate::SQL_KEYSET_CURSOR_ATTRIBUTES2),
        "SQL_STATIC_CURSOR_ATTRIBUTES1" => Ok(crate::SQL_STATIC_CURSOR_ATTRIBUTES1),
        "SQL_STATIC_CURSOR_ATTRIBUTES2" => Ok(crate::SQL_STATIC_CURSOR_ATTRIBUTES2),
        // Capability information types (um/sql.h and um/sqlext.h values).
        "SQL_COLUMN_ALIAS" => Ok(87),
        "SQL_GROUP_BY" => Ok(88),
        "SQL_IDENTIFIER_QUOTE_CHAR" => Ok(29),
        "SQL_MAX_IDENTIFIER_LEN" => Ok(10005),
        "SQL_MAX_COLUMNS_IN_GROUP_BY" => Ok(97),
        "SQL_MAX_COLUMNS_IN_ORDER_BY" => Ok(99),
        "SQL_MAX_COLUMNS_IN_SELECT" => Ok(100),
        "SQL_MAX_CATALOG_NAME_LEN" => Ok(34),
        "SQL_MAX_SCHEMA_NAME_LEN" => Ok(32),
        "SQL_MAX_TABLE_NAME_LEN" => Ok(35),
        "SQL_MAX_COLUMN_NAME_LEN" => Ok(30),
        "SQL_OJ_CAPABILITIES" => Ok(115),
        "SQL_SQL92_RELATIONAL_JOIN_OPERATORS" => Ok(161),
        "SQL_SQL92_VALUE_EXPRESSIONS" => Ok(165),
        "SQL_CONVERT_FUNCTIONS" => Ok(48),
        "SQL_NUMERIC_FUNCTIONS" => Ok(49),
        "SQL_SYSTEM_FUNCTIONS" => Ok(51),
        "SQL_TIMEDATE_FUNCTIONS" => Ok(52),
        "SQL_TIMEDATE_ADD_INTERVALS" => Ok(109),
        "SQL_TIMEDATE_DIFF_INTERVALS" => Ok(110),
        "SQL_ORDER_BY_COLUMNS_IN_SELECT" => Ok(90),
        "SQL_SQL_CONFORMANCE" => Ok(118),
        "SQL_ODBC_INTERFACE_CONFORMANCE" => Ok(152),
        "SQL_CATALOG_NAME" => Ok(10003),
        "SQL_CATALOG_NAME_SEPARATOR" => Ok(41),
        "SQL_CATALOG_LOCATION" => Ok(114),
        "SQL_CATALOG_USAGE" => Ok(92),
        "SQL_SCHEMA_USAGE" => Ok(91),
        "SQL_CATALOG_TERM" => Ok(42),
        "SQL_SCHEMA_TERM" => Ok(39),
        "SQL_TABLE_TERM" => Ok(45),
        // SQL_TXN_CAPABLE (um/sqlext.h; ADR 0027).
        "SQL_TXN_CAPABLE" => Ok(46),
        "SQL_CONVERT_BIGINT" => Ok(53),
        "SQL_CONVERT_BINARY" => Ok(54),
        "SQL_CONVERT_BIT" => Ok(55),
        "SQL_CONVERT_CHAR" => Ok(56),
        "SQL_CONVERT_DATE" => Ok(57),
        "SQL_CONVERT_DECIMAL" => Ok(58),
        "SQL_CONVERT_DOUBLE" => Ok(59),
        "SQL_CONVERT_FLOAT" => Ok(60),
        "SQL_CONVERT_INTEGER" => Ok(61),
        "SQL_CONVERT_LONGVARCHAR" => Ok(62),
        "SQL_CONVERT_NUMERIC" => Ok(63),
        "SQL_CONVERT_REAL" => Ok(64),
        "SQL_CONVERT_SMALLINT" => Ok(65),
        "SQL_CONVERT_TIME" => Ok(66),
        "SQL_CONVERT_TIMESTAMP" => Ok(67),
        "SQL_CONVERT_TINYINT" => Ok(68),
        "SQL_CONVERT_VARBINARY" => Ok(69),
        "SQL_CONVERT_VARCHAR" => Ok(70),
        "SQL_CONVERT_LONGVARBINARY" => Ok(71),
        "SQL_CONVERT_WCHAR" => Ok(122),
        "SQL_CONVERT_INTERVAL_DAY_TIME" => Ok(123),
        "SQL_CONVERT_INTERVAL_YEAR_MONTH" => Ok(124),
        "SQL_CONVERT_WLONGVARCHAR" => Ok(125),
        "SQL_CONVERT_WVARCHAR" => Ok(126),
        "SQL_CONVERT_GUID" => Ok(173),
        other => {
            let number = other
                .strip_prefix("InfoType(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown information type '{other}'"))?;
            number
                .parse::<SQLUSMALLINT>()
                .map_err(|_| format!("information type '{other}' is outside SQLUSMALLINT"))
        }
    }
}

/// Whether a `SQLGetInfo` step passes a null `InfoValuePtr`. The capture
/// records `"null"` for a null pointer and omits the argument for a real one.
fn info_value_null(step: &Step) -> Result<bool, String> {
    match step.args.get("infoValue") {
        None | Some(serde_json::Value::Null) => Ok(false),
        Some(serde_json::Value::String(value)) if value == "null" => Ok(true),
        Some(other) => Err(format!(
            "step '{}': unknown infoValue kind {other:?}",
            step.id
        )),
    }
}

/// Build the captured `SQLGetInfo` result shape: numeric InfoTypes report the
/// value at their C width, character InfoTypes report the decoded text (or
/// just the length for a null `InfoValuePtr`).
fn get_info_result(
    info_type: SQLUSMALLINT,
    null_value: bool,
    bytes: &[u8],
    string_length: SQLSMALLINT,
) -> serde_json::Value {
    match info_type {
        crate::SQL_MAX_CONCURRENT_ACTIVITIES => {
            let value = bytes
                .get(..2)
                .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
                .unwrap_or(0);
            serde_json::json!({ "value": value, "stringLength": string_length })
        }
        crate::SQL_GETDATA_EXTENSIONS => {
            let value = bytes
                .get(..4)
                .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                .unwrap_or(0);
            serde_json::json!({ "value": value, "stringLength": string_length })
        }
        crate::SQL_DRIVER_HDBC => {
            let value = bytes
                .get(..8)
                .map(|bytes| {
                    u64::from_le_bytes([
                        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6],
                        bytes[7],
                    ])
                })
                .unwrap_or(0);
            serde_json::json!({ "value": value, "stringLength": string_length })
        }
        crate::SQL_SCROLL_OPTIONS
        | crate::SQL_SCROLL_CONCURRENCY
        | crate::SQL_FETCH_DIRECTION
        | crate::SQL_STATIC_SENSITIVITY
        | crate::SQL_DYNAMIC_CURSOR_ATTRIBUTES1
        | crate::SQL_DYNAMIC_CURSOR_ATTRIBUTES2
        | crate::SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1
        | crate::SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2
        | crate::SQL_KEYSET_CURSOR_ATTRIBUTES1
        | crate::SQL_KEYSET_CURSOR_ATTRIBUTES2
        | crate::SQL_STATIC_CURSOR_ATTRIBUTES1
        | crate::SQL_STATIC_CURSOR_ATTRIBUTES2
        | 82 => {
            let value = bytes
                .get(..4)
                .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                .unwrap_or(0);
            serde_json::json!({ "value": value, "stringLength": string_length })
        }
        crate::SQL_CURSOR_COMMIT_BEHAVIOR | crate::SQL_CURSOR_ROLLBACK_BEHAVIOR => {
            let value = bytes
                .get(..2)
                .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
                .unwrap_or(0);
            serde_json::json!({ "value": value, "stringLength": string_length })
        }
        _ if null_value => serde_json::json!({ "stringLength": string_length }),
        _ => {
            let length = bytes
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(bytes.len());
            serde_json::json!({
                "text": crate::decode_ansi(&bytes[..length]),
                "stringLength": string_length,
            })
        }
    }
}

/// Map a captured `SQLGetFunctions` id symbol onto its numeric value. The two
/// array selectors have their own symbols; `FunctionId(n)` records an id the
/// capture has no symbol for.
fn function_id_code(name: &str) -> Result<SQLUSMALLINT, String> {
    match name {
        "SQL_API_ALL_FUNCTIONS" => Ok(SQL_API_ALL_FUNCTIONS),
        "SQL_API_ODBC3_ALL_FUNCTIONS" => Ok(SQL_API_ODBC3_ALL_FUNCTIONS),
        other => {
            if let Some(id) = crate::functions::id(other) {
                return Ok(id);
            }
            let number = other
                .strip_prefix("FunctionId(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown function id '{other}'"))?;
            number
                .parse::<SQLUSMALLINT>()
                .map_err(|_| format!("function id '{other}' is outside SQLUSMALLINT"))
        }
    }
}

/// The ODBC symbol for a function id, or its numeric form.
fn function_symbol(function_id: SQLUSMALLINT) -> String {
    crate::functions::name(function_id)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("FunctionId({function_id})"))
}

/// Build the recorded `result` shape for a `SQLGetFunctions` step. The capture
/// matches only the return code, so this is documentation, not an assertion.
fn get_functions_result(function_id: SQLUSMALLINT, words: &[SQLUSMALLINT]) -> serde_json::Value {
    match function_id {
        SQL_API_ALL_FUNCTIONS => {
            let supported: Vec<String> = words
                .iter()
                .enumerate()
                .filter(|(_, value)| **value != 0)
                .map(|(id, _)| function_symbol(id as SQLUSMALLINT))
                .collect();
            serde_json::json!({
                "supportedFunctions": supported,
                "supportedCount": supported.len(),
            })
        }
        SQL_API_ODBC3_ALL_FUNCTIONS => {
            let supported: Vec<String> = (0..SQL_API_ODBC3_ALL_FUNCTIONS_SIZE * 16)
                .filter(|id| sql_func_exists(words, *id as SQLUSMALLINT))
                .map(|id| function_symbol(id as SQLUSMALLINT))
                .collect();
            serde_json::json!({
                "supportedFunctions": supported,
                "supportedCount": supported.len(),
            })
        }
        _ => {
            let value = words.first().copied().unwrap_or(SQL_FALSE);
            let name = if value == SQL_TRUE {
                "SQL_TRUE"
            } else {
                "SQL_FALSE"
            };
            serde_json::json!({ "supported": value, "supportedName": name })
        }
    }
}

/// Whether a `SQLColAttribute` step passes a null `CharacterAttributePtr`.
/// The capture records `"null"` for a null pointer and `"buffer"` for a real
/// one.
fn attribute_null_buffer(step: &Step) -> Result<bool, String> {
    match step.args.get("characterAttribute") {
        Some(serde_json::Value::String(kind)) if kind == "null" => Ok(true),
        Some(serde_json::Value::String(kind)) if kind == "buffer" => Ok(false),
        Some(other) => Err(format!(
            "step '{}': unknown characterAttribute kind {other:?}",
            step.id
        )),
        None => Ok(false),
    }
}

/// Map a captured `SQLColAttribute` field symbol onto its descriptor-field
/// identifier. `FieldIdentifier(n)` records a numeric identifier the capture
/// does not have a symbol for.
fn field_identifier_code(step: &Step, name: &str) -> Result<SQLUSMALLINT, String> {
    let field = match name {
        "SQL_DESC_CONCISE_TYPE" => SQL_DESC_CONCISE_TYPE,
        "SQL_DESC_TYPE" => SQL_DESC_TYPE,
        "SQL_DESC_NULLABLE" => SQL_DESC_NULLABLE,
        "SQL_DESC_PRECISION" => SQL_DESC_PRECISION,
        "SQL_COLUMN_PRECISION" => SQL_COLUMN_PRECISION,
        "SQL_DESC_SCALE" => SQL_DESC_SCALE,
        "SQL_COLUMN_SCALE" => SQL_COLUMN_SCALE,
        "SQL_DESC_LENGTH" => SQL_DESC_LENGTH,
        "SQL_COLUMN_LENGTH" => SQL_COLUMN_LENGTH,
        "SQL_DESC_OCTET_LENGTH" => SQL_DESC_OCTET_LENGTH,
        "SQL_DESC_DISPLAY_SIZE" => SQL_DESC_DISPLAY_SIZE,
        "SQL_DESC_UNSIGNED" => SQL_DESC_UNSIGNED,
        "SQL_DESC_UPDATABLE" => SQL_DESC_UPDATABLE,
        "SQL_DESC_SEARCHABLE" => SQL_DESC_SEARCHABLE,
        "SQL_DESC_CASE_SENSITIVE" => SQL_DESC_CASE_SENSITIVE,
        "SQL_DESC_AUTO_UNIQUE_VALUE" => SQL_DESC_AUTO_UNIQUE_VALUE,
        "SQL_DESC_NUM_PREC_RADIX" => SQL_DESC_NUM_PREC_RADIX,
        "SQL_DESC_FIXED_PREC_SCALE" => SQL_DESC_FIXED_PREC_SCALE,
        "SQL_DESC_UNNAMED" => SQL_DESC_UNNAMED,
        "SQL_DESC_COUNT" => SQL_DESC_COUNT,
        "SQL_DESC_NAME" => SQL_DESC_NAME,
        "SQL_DESC_LABEL" => SQL_DESC_LABEL,
        "SQL_DESC_TYPE_NAME" => SQL_DESC_TYPE_NAME,
        "SQL_DESC_TABLE_NAME" => SQL_DESC_TABLE_NAME,
        "SQL_DESC_BASE_COLUMN_NAME" => SQL_DESC_BASE_COLUMN_NAME,
        "SQL_DESC_BASE_TABLE_NAME" => SQL_DESC_BASE_TABLE_NAME,
        "SQL_DESC_SCHEMA_NAME" => SQL_DESC_SCHEMA_NAME,
        "SQL_DESC_CATALOG_NAME" => SQL_DESC_CATALOG_NAME,
        "SQL_DESC_LITERAL_PREFIX" => SQL_DESC_LITERAL_PREFIX,
        "SQL_DESC_LITERAL_SUFFIX" => SQL_DESC_LITERAL_SUFFIX,
        "SQL_DESC_LOCAL_TYPE_NAME" => SQL_DESC_LOCAL_TYPE_NAME,
        "SQL_DESC_ALLOC_TYPE" => SQL_DESC_ALLOC_TYPE,
        "SQL_DESC_ARRAY_SIZE" => SQL_DESC_ARRAY_SIZE,
        "SQL_DESC_ARRAY_STATUS_PTR" => SQL_DESC_ARRAY_STATUS_PTR,
        "SQL_DESC_BIND_OFFSET_PTR" => SQL_DESC_BIND_OFFSET_PTR,
        "SQL_DESC_BIND_TYPE" => SQL_DESC_BIND_TYPE,
        "SQL_DESC_ROWS_PROCESSED_PTR" => SQL_DESC_ROWS_PROCESSED_PTR,
        "SQL_DESC_DATETIME_INTERVAL_CODE" => SQL_DESC_DATETIME_INTERVAL_CODE,
        "SQL_DESC_DATA_PTR" => SQL_DESC_DATA_PTR,
        "SQL_DESC_INDICATOR_PTR" => SQL_DESC_INDICATOR_PTR,
        "SQL_DESC_OCTET_LENGTH_PTR" => SQL_DESC_OCTET_LENGTH_PTR,
        "SQL_DESC_PARAMETER_TYPE" => SQL_DESC_PARAMETER_TYPE,
        other => {
            let number = other
                .strip_prefix("FieldIdentifier(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("step '{}': unknown field identifier '{other}'", step.id))?;
            return number.parse::<SQLUSMALLINT>().map_err(|_| {
                format!(
                    "step '{}': field identifier '{other}' is outside SQLUSMALLINT",
                    step.id
                )
            });
        }
    };
    Ok(field)
}

/// Whether a `SQLDescribeCol` step passes a null `ColumnName` pointer. The
/// capture records `"null"` for a null pointer and `"buffer"` for a real one.
fn describe_col_null_name(step: &Step) -> Result<bool, String> {
    match step.args.get("columnName") {
        None | Some(serde_json::Value::Null) => Ok(false),
        Some(serde_json::Value::String(name)) if name == "null" => Ok(true),
        Some(serde_json::Value::String(name)) if name == "buffer" => Ok(false),
        Some(other) => Err(format!(
            "step '{}': unknown columnName kind {other:?}",
            step.id
        )),
    }
}

/// The captured symbol for an ODBC concise SQL type.
fn data_type_symbol(code: SQLSMALLINT) -> Result<&'static str, String> {
    match code {
        -10 => Ok("SQL_WLONGVARCHAR"),
        -9 => Ok("SQL_WVARCHAR"),
        -8 => Ok("SQL_WCHAR"),
        -7 => Ok("SQL_BIT"),
        -6 => Ok("SQL_TINYINT"),
        -5 => Ok("SQL_BIGINT"),
        -4 => Ok("SQL_BINARY"),
        -3 => Ok("SQL_VARBINARY"),
        -2 => Ok("SQL_LONGVARBINARY"),
        -1 => Ok("SQL_LONGVARCHAR"),
        1 => Ok("SQL_CHAR"),
        2 => Ok("SQL_NUMERIC"),
        3 => Ok("SQL_DECIMAL"),
        4 => Ok("SQL_INTEGER"),
        5 => Ok("SQL_SMALLINT"),
        6 => Ok("SQL_FLOAT"),
        7 => Ok("SQL_REAL"),
        8 => Ok("SQL_DOUBLE"),
        12 => Ok("SQL_VARCHAR"),
        91 => Ok("SQL_TYPE_DATE"),
        92 => Ok("SQL_TYPE_TIME"),
        93 => Ok("SQL_TYPE_TIMESTAMP"),
        other => Err(format!("unknown SQL data type code {other}")),
    }
}

/// Map a captured `SQLGetTypeInfo` data-type symbol onto its numeric value.
/// The capture records `SQL_TYPE(n)` for a value it has no symbol for.
fn data_type_code(name: &str) -> Result<SQLSMALLINT, String> {
    let code = match name {
        "SQL_ALL_TYPES" => 0,
        "SQL_CHAR" => 1,
        "SQL_NUMERIC" => 2,
        "SQL_DECIMAL" => 3,
        "SQL_INTEGER" => 4,
        "SQL_SMALLINT" => 5,
        "SQL_FLOAT" => 6,
        "SQL_REAL" => 7,
        "SQL_DOUBLE" => 8,
        "SQL_DATETIME" | "SQL_DATE" => 9,
        "SQL_TIME" => 10,
        "SQL_TIMESTAMP" => 11,
        "SQL_VARCHAR" => 12,
        "SQL_LONGVARCHAR" => -1,
        "SQL_BINARY" => -2,
        "SQL_VARBINARY" => -3,
        "SQL_LONGVARBINARY" => -4,
        "SQL_BIGINT" => -5,
        "SQL_TINYINT" => -6,
        "SQL_BIT" => -7,
        "SQL_WCHAR" => -8,
        "SQL_WVARCHAR" => -9,
        "SQL_WLONGVARCHAR" => -10,
        "SQL_GUID" => -11,
        "SQL_TYPE_DATE" => 91,
        "SQL_TYPE_TIME" => 92,
        "SQL_TYPE_TIMESTAMP" => 93,
        "SQL_INTERVAL_YEAR" => 101,
        "SQL_INTERVAL_MONTH" => 102,
        "SQL_INTERVAL_DAY" => 103,
        "SQL_INTERVAL_HOUR" => 104,
        "SQL_INTERVAL_MINUTE" => 105,
        "SQL_INTERVAL_SECOND" => 106,
        "SQL_INTERVAL_YEAR_TO_MONTH" => 107,
        "SQL_INTERVAL_DAY_TO_HOUR" => 108,
        "SQL_INTERVAL_DAY_TO_MINUTE" => 109,
        "SQL_INTERVAL_DAY_TO_SECOND" => 110,
        "SQL_INTERVAL_HOUR_TO_MINUTE" => 111,
        "SQL_INTERVAL_HOUR_TO_SECOND" => 112,
        "SQL_INTERVAL_MINUTE_TO_SECOND" => 113,
        "SQL_TYPE_UTCDATETIME" => 144,
        "SQL_TYPE_UTCTIME" => 145,
        other => {
            let number = other
                .strip_prefix("SQL_TYPE(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown SQL data type '{other}'"))?;
            return number
                .parse::<SQLSMALLINT>()
                .map_err(|_| format!("SQL data type '{other}' is outside SQLSMALLINT"));
        }
    };
    Ok(code)
}

fn arg_str<'a>(step: &'a Step, key: &str) -> Result<&'a str, String> {
    step.args
        .get(key)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("step '{}': missing string arg '{key}'", step.id))
}

/// Validate a recorded handle-name argument when the capture records one, so
/// a capture/runner divergence over which handle a step targets fails loudly.
fn expect_arg(step: &Step, key: &str, expected: &str) -> Result<(), String> {
    match step.args.get(key) {
        None | Some(serde_json::Value::Null) => Ok(()),
        Some(serde_json::Value::String(value)) if value == expected => Ok(()),
        Some(other) => Err(format!(
            "step '{}': arg '{key}' is {other:?}, expected '{expected}'",
            step.id
        )),
    }
}

/// The connect output buffer length, bounded: a mangled baseline must fail
/// with an error, not abort the harness on a huge allocation.
fn output_length(step: &Step) -> Result<usize, String> {
    const MAX_OUTPUT_LENGTH: i64 = 1024 * 1024;
    let length = arg_i64(step, "outputLength")?;
    if (1..=MAX_OUTPUT_LENGTH).contains(&length) {
        Ok(length as usize)
    } else {
        Err(format!(
            "step '{}': outputLength {length} is outside 1..={MAX_OUTPUT_LENGTH}",
            step.id
        ))
    }
}

/// The diagnostic record number, range-checked so a mangled baseline cannot
/// truncate silently.
fn record_number(step: &Step) -> Result<SQLSMALLINT, String> {
    let record = arg_i64(step, "record")?;
    if (0..=i16::MAX as i64).contains(&record) {
        Ok(record as SQLSMALLINT)
    } else {
        Err(format!(
            "step '{}': record {record} is out of range",
            step.id
        ))
    }
}

fn arg_i64(step: &Step, key: &str) -> Result<i64, String> {
    step.args
        .get(key)
        .and_then(serde_json::Value::as_i64)
        .ok_or_else(|| format!("step '{}': missing numeric arg '{key}'", step.id))
}

/// An unsigned numeric argument (for example `SQLBindParameter`'s `SQLULEN`
/// `ColumnSize`, whose range exceeds `i64`).
fn arg_u64(step: &Step, key: &str) -> Result<u64, String> {
    step.args
        .get(key)
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| format!("step '{}': missing unsigned numeric arg '{key}'", step.id))
}

/// The `SQLFreeStmt` option: a named capture symbol, or `option(<n>)` for an
/// option whose numeric value the capture records by value.
fn free_stmt_option(step: &Step) -> Result<SQLUSMALLINT, String> {
    let name = arg_str(step, "option")?;
    match name {
        "SQL_CLOSE" => Ok(SQL_CLOSE),
        "SQL_DROP" => Ok(SQL_DROP),
        "SQL_UNBIND" => Ok(SQL_UNBIND),
        "SQL_RESET_PARAMS" => Ok(SQL_RESET_PARAMS),
        other => {
            let number = other
                .strip_prefix("option(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("step '{}': unknown free-stmt option '{other}'", step.id))?;
            number.parse::<SQLUSMALLINT>().map_err(|_| {
                format!(
                    "step '{}': free-stmt option '{other}' is outside SQLUSMALLINT",
                    step.id
                )
            })
        }
    }
}

/// The captured SQL text buffer, or `None` for a null `StatementText` pointer.
fn statement_text(step: &Step) -> Result<Option<Vec<u8>>, String> {
    match step.args.get("sql") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(sql)) => {
            let mut bytes = sql.as_bytes().to_vec();
            bytes.push(0);
            Ok(Some(bytes))
        }
        Some(other) => Err(format!(
            "step '{}': unsupported sql argument {other:?}",
            step.id
        )),
    }
}

/// The `SQLPrepare`/`SQLExecDirect` text length: the recorded `textLength`, or
/// `SQL_NTS` when the capture used a NUL-terminated buffer.
fn statement_text_length(step: &Step) -> Result<SQLINTEGER, String> {
    match step.args.get("textLength") {
        None | Some(serde_json::Value::Null) => Ok(crate::SQL_NTS_LEN as SQLINTEGER),
        Some(value) => {
            let length = value
                .as_i64()
                .ok_or_else(|| format!("step '{}': textLength is not a number", step.id))?;
            SQLINTEGER::try_from(length).map_err(|_| {
                format!(
                    "step '{}': textLength {length} is outside the SQLINTEGER range",
                    step.id
                )
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::function_baselines::{baselines_path, load};

    fn document() -> BaselineDocument {
        load(&baselines_path()).expect("the checked-in function baselines load")
    }

    #[test]
    fn catalog_calls_are_known() {
        for scenario in &document().scenarios {
            for step in &scenario.steps {
                assert!(
                    KNOWN_CALLS.contains(&step.call.as_str()),
                    "{} / {}: unknown call '{}'",
                    scenario.name,
                    step.id,
                    step.call
                );
            }
        }
    }

    #[test]
    fn get_data_target_types_are_known() {
        for scenario in &document().scenarios {
            for step in &scenario.steps {
                if step.call != "SQLGetData" {
                    continue;
                }
                let target_type = step
                    .args
                    .get("targetType")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_else(|| {
                        panic!(
                            "{} / {}: SQLGetData has no targetType argument",
                            scenario.name, step.id
                        )
                    });
                if let Err(error) = target_type_code(target_type) {
                    panic!("{} / {}: {error}", scenario.name, step.id);
                }
            }
        }
    }

    #[test]
    fn pending_entries_name_real_flex_portable_scenarios() {
        let document = document();
        for (name, reason) in PENDING_REPLAY {
            let scenario = document
                .scenarios
                .iter()
                .find(|scenario| scenario.name == *name)
                .unwrap_or_else(|| panic!("PENDING_REPLAY entry '{name}' is not in the catalog"));
            assert!(
                replay_policy_allows(scenario),
                "PENDING_REPLAY entry '{name}' is not flex/portable"
            );
            assert!(
                !reason.is_empty(),
                "PENDING_REPLAY entry '{name}' has no reason"
            );
        }
    }

    #[test]
    fn every_flex_portable_scenario_is_replayed_or_pending() {
        for scenario in &document().scenarios {
            if !replay_policy_allows(scenario) {
                continue;
            }
            let status = classify_scenario(scenario)
                .unwrap_or_else(|error| panic!("scenario '{}': {error}", scenario.name));
            if let ReplayStatus::Pending(reason) = status {
                assert!(!reason.is_empty(), "scenario '{}'", scenario.name);
            }
        }
    }

    #[test]
    fn policy_excludes_dm_and_capture_only_scenarios() {
        let document = document();
        assert!(
            document
                .scenarios
                .iter()
                .any(|scenario| !replay_policy_allows(scenario))
        );
    }

    #[test]
    fn replayable_scenarios_are_the_expected_set() {
        let mut replayable: Vec<String> = document()
            .scenarios
            .iter()
            .filter(|scenario| replay_policy_allows(scenario))
            .filter(|scenario| classify_scenario(scenario) == Ok(ReplayStatus::Replayable))
            .map(|scenario| scenario.name.clone())
            .collect();
        replayable.sort();
        assert_eq!(
            replayable,
            [
                "alloc_desc_after_disconnect",
                "alloc_desc_on_allocated_connection",
                "alloc_desc_on_connected_connection",
                "alloc_stmt_after_disconnect",
                "alloc_stmt_on_allocated_connection",
                "bind_col_across_close_cursor",
                "bind_col_across_free_stmt_close",
                "bind_col_after_disconnect",
                "bind_col_before_exec_direct",
                "bind_col_before_prepare_execute",
                "bind_col_bit_target",
                "bind_col_char_target",
                "bind_col_char_to_numeric",
                "bind_col_char_to_temporal",
                "bind_col_char_truncation",
                "bind_col_decimal_to_char",
                "bind_col_default_target",
                "bind_col_deferred_c_types",
                "bind_col_double_target",
                "bind_col_integer_target",
                "bind_col_interval_targets",
                "bind_col_null_new_targets",
                "bind_col_null_value",
                "bind_col_null_value_no_indicator",
                "bind_col_numeric_target",
                "bind_col_rebind",
                "bind_col_timestamp_target",
                "bind_col_two_columns",
                "bind_col_unbind_free_stmt",
                "bind_col_unbind_null_target",
                "bind_col_wchar_target",
                "bind_parameter_column_size_ignored_for_integer",
                "bind_parameter_column_size_out_of_range_character",
                "bind_parameter_deferred_c_types",
                "bind_parameter_execute_character_integer",
                "bind_parameter_execute_character_varchar",
                "bind_parameter_execute_date_to_timestamp",
                "bind_parameter_execute_double",
                "bind_parameter_execute_double_to_decimal",
                "bind_parameter_execute_float",
                "bind_parameter_execute_input_output_value",
                "bind_parameter_execute_integer",
                "bind_parameter_execute_null",
                "bind_parameter_execute_output_value",
                "bind_parameter_execute_timestamp",
                "bind_parameter_input_character",
                "bind_parameter_input_integer",
                "bind_parameter_input_output_kind",
                "bind_parameter_negative_decimal_digits_ignored",
                "bind_parameter_negative_decimal_digits_numeric",
                "bind_parameter_null_indicator",
                "bind_parameter_null_value_data_at_exec",
                "bind_parameter_null_value_null_data",
                "bind_parameter_output_kind",
                "bind_parameter_parameter_number_grows_count",
                "bind_parameter_rebind_same_number",
                "bind_parameter_unknown_sql_type",
                "close_cursor_after_disconnect",
                "close_cursor_after_execute",
                "close_cursor_after_prepare",
                "close_cursor_then_execute",
                "close_cursor_then_fetch",
                "close_cursor_twice",
                "close_cursor_without_cursor",
                "col_attribute_after_close_cursor",
                "col_attribute_after_disconnect",
                "col_attribute_after_execute_close",
                "col_attribute_after_free_stmt_close",
                "col_attribute_after_non_query",
                "col_attribute_after_prepare",
                "col_attribute_before_execute",
                "col_attribute_character_integer",
                "col_attribute_column_out_of_range",
                "col_attribute_column_zero",
                "col_attribute_core_bit",
                "col_attribute_core_decimal",
                "col_attribute_core_double",
                "col_attribute_core_integer",
                "col_attribute_core_timestamp",
                "col_attribute_core_varchar",
                "col_attribute_core_wvarchar",
                "col_attribute_count_after_non_query",
                "col_attribute_count_ignores_column",
                "col_attribute_info_integer",
                "col_attribute_invalid_field",
                "col_attribute_name_truncated",
                "col_attribute_null_character_buffer",
                "col_attribute_nullable",
                "col_attribute_unnamed_expression",
                "concurrency_limit_close_cursor_releases",
                "concurrency_limit_free_stmt_close_releases",
                "concurrency_limit_second_statement_busy",
                "connect_reconnect",
                "connect_truncated_output",
                "copy_desc_apd_to_ipd_data_ptr_consistent",
                "copy_desc_ard_to_apd",
                "copy_desc_ard_to_apd_executes_parameter",
                "copy_desc_ard_to_explicit_descriptor",
                "copy_desc_explicit_to_explicit_round_trip",
                "copy_desc_ird_to_ipd_after_execute",
                "copy_desc_source_ipd_before_prepare",
                "copy_desc_source_ird_after_prepare",
                "copy_desc_source_ird_before_prepare",
                "copy_desc_target_ird",
                "describe_col_after_close_cursor",
                "describe_col_after_disconnect",
                "describe_col_after_execute_close",
                "describe_col_after_free_stmt_close",
                "describe_col_after_non_query",
                "describe_col_after_prepare",
                "describe_col_before_execute",
                "describe_col_bit",
                "describe_col_bookmark_zero",
                "describe_col_column_out_of_range",
                "describe_col_date",
                "describe_col_double",
                "describe_col_identity",
                "describe_col_name",
                "describe_col_name_truncated",
                "describe_col_null_name_buffer",
                "describe_col_nullable",
                "describe_col_size",
                "describe_col_time",
                "describe_col_timestamp",
                "describe_col_type",
                "diag_cursor_row_count_after_close",
                "diag_cursor_row_count_before_execute",
                "diag_cursor_row_count_forward_only",
                "diag_cursor_row_count_static_exec_direct",
                "diag_cursor_row_count_static_execute",
                "disconnect_when_closed",
                "disconnect_with_live_desc",
                "disconnect_with_live_statement",
                "double_execute_after_prepare",
                "driver_connect_registered_dsn_truncated_output",
                "exec_direct_after_prepare",
                "exec_direct_before_connect",
                "exec_direct_empty_string",
                "exec_direct_explicit_length",
                "exec_direct_unbound_parameter_marker",
                "exec_direct_valid_select",
                "execute_after_close_cursor",
                "execute_after_close_fetched",
                "execute_after_exec_direct",
                "execute_after_exec_direct_non_query",
                "execute_after_free_stmt_close",
                "execute_before_prepare",
                "execute_empty_string_prepared",
                "execute_non_query_twice",
                "extended_fetch_bookmark_invalid",
                "extended_fetch_mixing",
                "extended_fetch_next",
                "extended_fetch_orientation_errors",
                "extended_fetch_partial_rowset",
                "extended_fetch_row_warning_status_success",
                "extended_fetch_stmt_buffers_not_written",
                "fetch_after_execute_prepared",
                "fetch_before_exec_direct",
                "fetch_before_execute",
                "fetch_empty_result_set",
                "fetch_executed_no_result",
                "fetch_scroll_absolute_non_scrollable",
                "fetch_scroll_before_execute",
                "fetch_scroll_executed_no_result",
                "fetch_scroll_get_data_forward_only_rowset_two",
                "fetch_scroll_get_data_scrollable_rowset_two",
                "fetch_scroll_mix_fetch_and_scroll",
                "fetch_scroll_next_forward_only",
                "fetch_scroll_prior_forward_only",
                "fetch_scroll_row_array_partial",
                "fetch_scroll_row_bind_offset",
                "fetch_scroll_row_bind_type",
                "fetch_scroll_row_number",
                "fetch_scroll_static_absolute",
                "fetch_scroll_static_absolute_negative",
                "fetch_scroll_static_absolute_zero",
                "fetch_scroll_static_bookmark_null_ptr",
                "fetch_scroll_static_bookmark_off",
                "fetch_scroll_static_bookmark_offset",
                "fetch_scroll_static_bookmark_out_of_range",
                "fetch_scroll_static_bookmark_roundtrip",
                "fetch_scroll_static_bookmark_zero",
                "fetch_scroll_static_first",
                "fetch_scroll_static_last",
                "fetch_scroll_static_next",
                "fetch_scroll_static_prior",
                "fetch_scroll_static_prior_overlap",
                "fetch_scroll_static_relative",
                "fetch_scroll_static_relative_overlap",
                "fetch_scroll_static_resume",
                "fetch_scroll_static_unknown_orientation",
                "fetch_until_end",
                "free_dbc_with_live_desc",
                "free_dbc_with_live_stmt",
                "free_desc_dissociates_app_descriptors",
                "free_desc_handle",
                "free_env_with_live_dbc",
                "free_handle_stmt",
                "free_handle_stmt_with_open_cursor",
                "free_stmt_after_disconnect",
                "free_stmt_close_after_prepare",
                "free_stmt_close_then_fetch",
                "free_stmt_close_with_open_cursor",
                "free_stmt_close_without_cursor",
                "free_stmt_invalid_option",
                "free_stmt_reset_params",
                "free_stmt_unbind",
                "get_cursor_name_after_close_cursor",
                "get_cursor_name_after_disconnect",
                "get_cursor_name_after_execute",
                "get_cursor_name_after_fetch",
                "get_cursor_name_after_free_stmt_close",
                "get_cursor_name_after_rename",
                "get_cursor_name_after_set",
                "get_cursor_name_buffer_length_one",
                "get_cursor_name_default_after_execute",
                "get_cursor_name_default_allocated",
                "get_cursor_name_default_prepared",
                "get_cursor_name_exact_fit",
                "get_cursor_name_null_buffer",
                "get_cursor_name_prepared_after_set",
                "get_cursor_name_truncated",
                "get_cursor_name_w_after_close_cursor",
                "get_cursor_name_w_after_disconnect",
                "get_cursor_name_w_after_execute",
                "get_cursor_name_w_after_fetch",
                "get_cursor_name_w_after_free_stmt_close",
                "get_cursor_name_w_after_rename",
                "get_cursor_name_w_after_set",
                "get_cursor_name_w_buffer_length_one",
                "get_cursor_name_w_default_after_execute",
                "get_cursor_name_w_default_allocated",
                "get_cursor_name_w_default_prepared",
                "get_cursor_name_w_exact_fit",
                "get_cursor_name_w_non_ascii_round_trip",
                "get_cursor_name_w_non_ascii_truncated",
                "get_cursor_name_w_non_bmp_round_trip",
                "get_cursor_name_w_null_buffer",
                "get_cursor_name_w_prepared_after_set",
                "get_cursor_name_w_truncated",
                "get_cursor_name_w_truncated_surrogate_pair",
                "get_cursor_name_w_zero_buffer_length",
                "get_cursor_name_zero_buffer_length",
                "get_data_after_prepare",
                "get_data_before_fetch",
                "get_data_bit_targets",
                "get_data_bookmark_off",
                "get_data_bookmark_variable",
                "get_data_buffer_length_zero",
                "get_data_by_column",
                "get_data_char_to_numeric",
                "get_data_char_to_numeric_invalid",
                "get_data_char_to_temporal",
                "get_data_char_to_temporal_invalid",
                "get_data_date_targets",
                "get_data_decimal_targets",
                "get_data_default_targets",
                "get_data_double_targets",
                "get_data_executed_no_result",
                "get_data_integer_targets",
                "get_data_interval_invalid",
                "get_data_interval_overflow",
                "get_data_interval_targets",
                "get_data_invalid_column",
                "get_data_no_data_after_read",
                "get_data_null_indicator",
                "get_data_null_repeated",
                "get_data_null_targets",
                "get_data_null_value",
                "get_data_numeric_target",
                "get_data_read_state_fixed",
                "get_data_time_fraction_targets",
                "get_data_time_targets",
                "get_data_timestamp_targets",
                "get_data_truncation",
                "get_data_varchar_to_wchar",
                "get_data_wvarchar_wchar_truncation",
                "get_desc_field_alloc_type_explicit",
                "get_desc_field_alloc_type_implicit",
                "get_desc_field_apd_binding_after_bind_param",
                "get_desc_field_ard_binding_after_bind_col",
                "get_desc_field_ard_count_after_bind",
                "get_desc_field_bookmark_rec_number_ird",
                "get_desc_field_explicit_descriptor_empty",
                "get_desc_field_ipd_parameter_type_after_bind_param",
                "get_desc_field_ird_after_close_cursor",
                "get_desc_field_ird_after_prepare",
                "get_desc_field_ird_before_prepare",
                "get_desc_field_ird_metadata_after_execute",
                "get_desc_field_ird_names_after_execute",
                "get_desc_field_negative_buffer_length",
                "get_desc_field_negative_rec_number",
                "get_desc_field_unknown_field_identifier",
                "get_desc_field_w_ard_binding_after_bind_col",
                "get_desc_field_w_bookmark_rec_number_ird",
                "get_desc_field_w_character_null_value_ptr",
                "get_desc_field_w_character_truncation",
                "get_desc_field_w_ird_after_close_cursor",
                "get_desc_field_w_ird_before_prepare",
                "get_desc_field_w_ird_metadata_after_execute",
                "get_desc_field_w_ird_names_after_execute",
                "get_desc_field_w_negative_buffer_length",
                "get_desc_field_w_negative_rec_number",
                "get_desc_field_w_odd_buffer_length",
                "get_desc_field_w_truncation_across_surrogate",
                "get_desc_field_w_unknown_field_identifier",
                "get_desc_rec_apd_after_bind_param",
                "get_desc_rec_ard_after_bind_col",
                "get_desc_rec_bookmark_rec_number_ipd",
                "get_desc_rec_bookmark_rec_number_ird",
                "get_desc_rec_explicit_defaults",
                "get_desc_rec_explicit_round_trip",
                "get_desc_rec_name_truncation",
                "get_desc_rec_negative_rec_number",
                "get_desc_rec_null_name_returns_length",
                "get_desc_rec_null_output_pointers",
                "get_desc_rec_past_count",
                "get_desc_rec_undefined_application_fields",
                "get_desc_rec_w_apd_after_bind_param",
                "get_desc_rec_w_ard_after_bind_col",
                "get_desc_rec_w_bookmark_rec_number_ipd",
                "get_desc_rec_w_bookmark_rec_number_ird",
                "get_desc_rec_w_explicit_defaults",
                "get_desc_rec_w_explicit_round_trip",
                "get_desc_rec_w_ird_names_after_execute",
                "get_desc_rec_w_name_truncation",
                "get_desc_rec_w_negative_rec_number",
                "get_desc_rec_w_null_name_returns_length",
                "get_desc_rec_w_null_output_pointers",
                "get_desc_rec_w_odd_buffer_length",
                "get_desc_rec_w_past_count",
                "get_desc_rec_w_truncation_across_surrogate",
                "get_desc_rec_w_undefined_application_fields",
                "get_desc_rec_w_zero_buffer_length",
                "get_desc_rec_zero_buffer_length",
                "get_functions_all",
                "get_functions_odbc3_all",
                "get_functions_supported",
                "get_functions_unsupported",
                "get_info_active_statements",
                "get_info_bookmark_support",
                "get_info_buffer_length_zero",
                "get_info_catalog_location",
                "get_info_catalog_name",
                "get_info_catalog_name_separator",
                "get_info_catalog_term",
                "get_info_catalog_usage",
                "get_info_column_alias",
                "get_info_convert_bigint",
                "get_info_convert_binary",
                "get_info_convert_bit",
                "get_info_convert_char",
                "get_info_convert_date",
                "get_info_convert_decimal",
                "get_info_convert_double",
                "get_info_convert_float",
                "get_info_convert_functions",
                "get_info_convert_guid",
                "get_info_convert_integer",
                "get_info_convert_interval_day_time",
                "get_info_convert_interval_year_month",
                "get_info_convert_longvarbinary",
                "get_info_convert_longvarchar",
                "get_info_convert_numeric",
                "get_info_convert_real",
                "get_info_convert_smallint",
                "get_info_convert_time",
                "get_info_convert_timestamp",
                "get_info_convert_tinyint",
                "get_info_convert_varbinary",
                "get_info_convert_varchar",
                "get_info_convert_wchar",
                "get_info_convert_wlongvarchar",
                "get_info_convert_wvarchar",
                "get_info_cursor_attributes2_crc_bits",
                "get_info_cursor_attributes_forward_static",
                "get_info_cursor_attributes_keyset_dynamic",
                "get_info_cursor_behavior",
                "get_info_dbms_name",
                "get_info_dbms_ver",
                "get_info_default_async_mode",
                "get_info_default_max_driver_connections",
                "get_info_default_row_updates_yn",
                "get_info_default_search_pattern_escape",
                "get_info_default_string_functions",
                "get_info_driver_name",
                "get_info_driver_odbc_ver",
                "get_info_driver_specific_info_type",
                "get_info_driver_ver",
                "get_info_getdata_extensions",
                "get_info_group_by",
                "get_info_identifier_quote_char",
                "get_info_invalid_info_type",
                "get_info_max_catalog_name_len",
                "get_info_max_column_name_len",
                "get_info_max_columns_in_group_by",
                "get_info_max_columns_in_order_by",
                "get_info_max_columns_in_select",
                "get_info_max_concurrent_activities",
                "get_info_max_identifier_len",
                "get_info_max_schema_name_len",
                "get_info_max_table_name_len",
                "get_info_name_truncated",
                "get_info_null_info_value",
                "get_info_numeric_functions",
                "get_info_odbc_interface_conformance",
                "get_info_oj_capabilities",
                "get_info_order_by_columns_in_select",
                "get_info_schema_term",
                "get_info_schema_usage",
                "get_info_scroll_options_and_limits",
                "get_info_sql92_relational_join_operators",
                "get_info_sql92_value_expressions",
                "get_info_sql_conformance",
                "get_info_string_functions",
                "get_info_system_functions",
                "get_info_table_term",
                "get_info_timedate_add_intervals",
                "get_info_timedate_diff_intervals",
                "get_info_timedate_functions",
                "get_info_txn_capable",
                "get_stmt_attr_implicit_descriptor_handles",
                "get_type_info_after_disconnect",
                "get_type_info_after_prepare",
                "get_type_info_all_types",
                "get_type_info_bit",
                "get_type_info_decimal",
                "get_type_info_double",
                "get_type_info_integer",
                "get_type_info_invalid_type",
                "get_type_info_then_fetch",
                "get_type_info_then_metadata",
                "get_type_info_timestamp",
                "get_type_info_unknown_type",
                "get_type_info_varchar",
                "get_type_info_with_open_cursor",
                "get_type_info_wvarchar",
                "more_results_after_close_cursor_no_cursor",
                "more_results_close_cursor_discards_direct",
                "more_results_close_cursor_discards_prepared",
                "more_results_direct_discards_unfetched_set",
                "more_results_direct_row_count_only_intermediate",
                "more_results_direct_two_result_sets",
                "more_results_execute_open_cursor",
                "more_results_free_stmt_close_discards_direct",
                "more_results_free_stmt_close_discards_prepared",
                "more_results_idle_statement",
                "more_results_last_and_repeat_no_data",
                "more_results_prepared_discards_unfetched_set",
                "more_results_prepared_not_executed",
                "more_results_prepared_two_result_sets",
                "native_sql_after_disconnect",
                "native_sql_exact_fit",
                "native_sql_explicit_length_prefix",
                "native_sql_explicit_length_zero",
                "native_sql_negative_buffer_length_null_output",
                "native_sql_null_output",
                "native_sql_passthrough",
                "native_sql_truncated",
                "native_sql_unconnected_connection",
                "native_sql_w_after_disconnect",
                "native_sql_w_exact_fit",
                "native_sql_w_explicit_length_prefix",
                "native_sql_w_explicit_length_zero",
                "native_sql_w_explicit_text_length_units",
                "native_sql_w_negative_buffer_length_null_output",
                "native_sql_w_non_bmp_round_trip",
                "native_sql_w_null_output",
                "native_sql_w_passthrough",
                "native_sql_w_truncated",
                "native_sql_w_truncated_surrogate_pair",
                "native_sql_w_unconnected_connection",
                "native_sql_w_zero_buffer_length",
                "native_sql_zero_buffer_length",
                "num_result_cols_after_close_cursor",
                "num_result_cols_after_disconnect",
                "num_result_cols_after_execute",
                "num_result_cols_after_execute_close",
                "num_result_cols_after_failed_execute",
                "num_result_cols_after_free_stmt_close",
                "num_result_cols_after_non_query",
                "num_result_cols_after_prepare",
                "num_result_cols_after_prepare_non_query",
                "num_result_cols_before_execute",
                "num_result_cols_country_revenue",
                "param_data_length_known_multi_chunk",
                "param_data_prepared_path",
                "param_data_two_parameters_order",
                "param_data_unknown_length",
                "param_data_wrong_state",
                "param_data_zero_row_searched_dml",
                "prepare_after_close_cursor",
                "prepare_empty_string",
                "prepare_execute_valid_select",
                "prepare_explicit_length",
                "prepare_many_parameter_markers",
                "prepare_marker_in_block_comment",
                "prepare_marker_in_line_comment",
                "prepare_marker_in_quoted_identifiers",
                "prepare_marker_in_string_literal",
                "prepare_null_string",
                "prepare_on_disconnected_connection",
                "prepare_one_parameter_marker",
                "prepare_twice",
                "put_data_multiple_non_character",
                "put_data_negative_length",
                "put_data_null_value",
                "put_data_wrong_state",
                "row_count_after_close_cursor",
                "row_count_after_disconnect",
                "row_count_after_execute",
                "row_count_after_execute_empty_result",
                "row_count_after_execute_non_query",
                "row_count_after_execute_update",
                "row_count_after_failed_execute",
                "row_count_after_free_stmt_close",
                "row_count_after_prepare",
                "row_count_after_update",
                "row_count_after_zero_row_update",
                "row_count_before_execute",
                "row_count_empty_result_set",
                "row_count_for_select",
                "rows_size_alias",
                "set_concurrency_read_only",
                "set_cursor_attr_state_gates",
                "set_cursor_name_after_close_cursor",
                "set_cursor_name_after_free_stmt_close",
                "set_cursor_name_allocated_statement",
                "set_cursor_name_duplicate",
                "set_cursor_name_duplicate_case_variant",
                "set_cursor_name_explicit_length",
                "set_cursor_name_length_128",
                "set_cursor_name_length_129",
                "set_cursor_name_length_18",
                "set_cursor_name_length_19",
                "set_cursor_name_length_256",
                "set_cursor_name_length_32",
                "set_cursor_name_length_512",
                "set_cursor_name_length_64",
                "set_cursor_name_persists_after_close_cursor",
                "set_cursor_name_prepared_statement",
                "set_cursor_name_quoted_duplicate",
                "set_cursor_name_quoted_space",
                "set_cursor_name_quoted_vs_bare",
                "set_cursor_name_released_on_free_handle",
                "set_cursor_name_rename_same_statement",
                "set_cursor_name_sql_cur_prefix",
                "set_cursor_name_sqlcur_prefix",
                "set_cursor_name_w_allocated_statement",
                "set_cursor_name_w_duplicate",
                "set_cursor_name_w_duplicate_case_variant",
                "set_cursor_name_w_explicit_length",
                "set_cursor_name_w_length_128",
                "set_cursor_name_w_length_129",
                "set_cursor_name_w_length_18",
                "set_cursor_name_w_length_256",
                "set_cursor_name_w_non_ascii_length_128",
                "set_cursor_name_w_non_ascii_length_129",
                "set_cursor_name_w_non_bmp_duplicate",
                "set_cursor_name_w_non_bmp_length_128",
                "set_cursor_name_w_non_bmp_length_129",
                "set_cursor_name_w_prepared_statement",
                "set_cursor_name_w_sql_cur_prefix",
                "set_cursor_name_w_sqlcur_prefix",
                "set_cursor_scrollable_consistency",
                "set_cursor_sensitivity_insensitive",
                "set_cursor_type_invalid",
                "set_cursor_type_prepared",
                "set_cursor_type_static",
                "set_desc_field_apd_numeric_fields_round_trip",
                "set_desc_field_apd_octet_length_after_bind_param",
                "set_desc_field_application_descriptor_implementation_fields_rejected",
                "set_desc_field_ard_numeric_fields_round_trip",
                "set_desc_field_ard_pointers_after_bind_col",
                "set_desc_field_array_status_ptr_implicit",
                "set_desc_field_explicit_count_growth",
                "set_desc_field_explicit_header_round_trip",
                "set_desc_field_explicit_numeric_fields_round_trip",
                "set_desc_field_explicit_record_round_trip",
                "set_desc_field_header_ignores_rec_number",
                "set_desc_field_ipd_bookmark_rec_number",
                "set_desc_field_ipd_data_ptr_not_stored",
                "set_desc_field_ipd_numeric_fields_round_trip",
                "set_desc_field_ipd_unnamed_named_rejected",
                "set_desc_field_ird_data_ptr_no_check",
                "set_desc_field_ird_numeric_field_read_only",
                "set_desc_field_ird_read_only",
                "set_desc_field_negative_character_buffer_length",
                "set_desc_field_negative_rec_number",
                "set_desc_field_numeric_ignores_buffer_length",
                "set_desc_field_read_only_alloc_type",
                "set_desc_field_rows_processed_ptr_ipd",
                "set_desc_field_unknown_field_identifier",
                "set_desc_field_w_explicit_header_round_trip",
                "set_desc_field_w_explicit_record_round_trip",
                "set_desc_field_w_ird_read_only",
                "set_desc_field_w_negative_character_buffer_length",
                "set_desc_field_w_negative_rec_number",
                "set_desc_field_w_numeric_ignores_buffer_length",
                "set_desc_field_w_read_only_alloc_type",
                "set_desc_rec_ard_null_data_ptr_unbinds",
                "set_desc_rec_datetime_subtype_timestamp",
                "set_desc_rec_explicit_count_growth",
                "set_desc_rec_explicit_fixed_length_consistent",
                "set_desc_rec_explicit_numeric_precision_scale",
                "set_desc_rec_explicit_record_round_trip",
                "set_desc_rec_implicit_ard_round_trip",
                "set_desc_rec_interval_subtype",
                "set_desc_rec_ipd_bookmark_rec_number",
                "set_desc_rec_ird_handle",
                "set_desc_rec_negative_rec_number",
                "set_desc_rec_null_pointers",
                "set_env_attr_after_alloc_connect",
                "set_env_attr_invalid_value",
                "set_env_attr_valid_odbc3",
                "set_keyset_size_positive",
                "set_keyset_size_zero",
                "set_stmt_attr_app_desc_assignment_round_trip",
                "set_stmt_attr_app_desc_revert_to_implicit",
                "set_stmt_attr_app_descriptor_assignment",
                "set_stmt_attr_implicit_descriptors_read_only",
                "set_use_bookmarks_fixed",
                "set_use_bookmarks_invalid",
                "set_use_bookmarks_on",
                "set_use_bookmarks_prepared",
                "sql_column_privileges_after_disconnect",
                "sql_column_privileges_after_prepare",
                "sql_column_privileges_all",
                "sql_column_privileges_catalog",
                "sql_column_privileges_catalog_no_match",
                "sql_column_privileges_catalog_percent_literal",
                "sql_column_privileges_column",
                "sql_column_privileges_column_no_match",
                "sql_column_privileges_column_pattern_percent",
                "sql_column_privileges_column_pattern_underscore",
                "sql_column_privileges_combined",
                "sql_column_privileges_null_vs_empty",
                "sql_column_privileges_open_cursor",
                "sql_column_privileges_schema",
                "sql_column_privileges_schema_no_match",
                "sql_column_privileges_schema_percent_literal",
                "sql_column_privileges_table",
                "sql_column_privileges_table_name_null",
                "sql_column_privileges_table_no_match",
                "sql_column_privileges_table_percent_literal",
                "sql_column_privileges_then_fetch",
                "sql_column_privileges_then_metadata",
                "sql_columns_after_prepare",
                "sql_columns_all",
                "sql_columns_column",
                "sql_columns_column_wildcard",
                "sql_columns_no_match",
                "sql_columns_null_vs_empty",
                "sql_columns_open_cursor",
                "sql_columns_table",
                "sql_columns_table_wildcard",
                "sql_columns_then_fetch",
                "sql_columns_then_metadata",
                "sql_foreign_keys_after_prepare",
                "sql_foreign_keys_both_tables",
                "sql_foreign_keys_catalog",
                "sql_foreign_keys_catalog_no_match",
                "sql_foreign_keys_fk_table",
                "sql_foreign_keys_no_match",
                "sql_foreign_keys_open_cursor",
                "sql_foreign_keys_pk_table",
                "sql_foreign_keys_pk_table_wildcard",
                "sql_foreign_keys_schema",
                "sql_foreign_keys_schema_no_match",
                "sql_foreign_keys_then_fetch",
                "sql_foreign_keys_then_metadata",
                "sql_primary_keys_after_prepare",
                "sql_primary_keys_catalog",
                "sql_primary_keys_catalog_no_match",
                "sql_primary_keys_no_match",
                "sql_primary_keys_open_cursor",
                "sql_primary_keys_schema",
                "sql_primary_keys_schema_no_match",
                "sql_primary_keys_table",
                "sql_primary_keys_table_orders",
                "sql_primary_keys_table_wildcard",
                "sql_primary_keys_then_fetch",
                "sql_primary_keys_then_metadata",
                "sql_procedure_columns_after_disconnect",
                "sql_procedure_columns_after_prepare",
                "sql_procedure_columns_all",
                "sql_procedure_columns_catalog",
                "sql_procedure_columns_catalog_empty",
                "sql_procedure_columns_catalog_no_match",
                "sql_procedure_columns_catalog_percent_literal",
                "sql_procedure_columns_column",
                "sql_procedure_columns_column_no_match",
                "sql_procedure_columns_column_pattern_percent",
                "sql_procedure_columns_column_pattern_underscore",
                "sql_procedure_columns_null_vs_empty",
                "sql_procedure_columns_open_cursor",
                "sql_procedure_columns_proc",
                "sql_procedure_columns_proc_no_match",
                "sql_procedure_columns_proc_pattern_percent",
                "sql_procedure_columns_proc_pattern_underscore",
                "sql_procedure_columns_schema",
                "sql_procedure_columns_schema_no_match",
                "sql_procedure_columns_schema_pattern_percent",
                "sql_procedure_columns_then_fetch",
                "sql_procedure_columns_then_metadata",
                "sql_procedures_after_disconnect",
                "sql_procedures_after_prepare",
                "sql_procedures_all",
                "sql_procedures_catalog",
                "sql_procedures_catalog_no_match",
                "sql_procedures_catalog_percent_literal",
                "sql_procedures_null_vs_empty",
                "sql_procedures_open_cursor",
                "sql_procedures_proc",
                "sql_procedures_proc_no_match",
                "sql_procedures_proc_pattern_percent",
                "sql_procedures_proc_pattern_underscore",
                "sql_procedures_schema",
                "sql_procedures_schema_no_match",
                "sql_procedures_schema_pattern_percent",
                "sql_procedures_then_fetch",
                "sql_procedures_then_metadata",
                "sql_special_columns_after_disconnect",
                "sql_special_columns_after_prepare",
                "sql_special_columns_best_rowid_customers",
                "sql_special_columns_best_rowid_orders",
                "sql_special_columns_catalog",
                "sql_special_columns_catalog_no_match",
                "sql_special_columns_no_match",
                "sql_special_columns_null_vs_empty_names",
                "sql_special_columns_nullable",
                "sql_special_columns_open_cursor",
                "sql_special_columns_rowver",
                "sql_special_columns_schema",
                "sql_special_columns_schema_no_match",
                "sql_special_columns_scope_session",
                "sql_special_columns_scope_transaction",
                "sql_special_columns_table_percent_literal",
                "sql_special_columns_table_underscore_literal",
                "sql_special_columns_then_fetch",
                "sql_special_columns_then_metadata",
                "sql_statistics_after_disconnect",
                "sql_statistics_after_prepare",
                "sql_statistics_catalog",
                "sql_statistics_catalog_no_match",
                "sql_statistics_no_match",
                "sql_statistics_open_cursor",
                "sql_statistics_reserved_ensure",
                "sql_statistics_schema",
                "sql_statistics_schema_no_match",
                "sql_statistics_table",
                "sql_statistics_table_orders",
                "sql_statistics_table_percent_literal",
                "sql_statistics_table_underscore_literal",
                "sql_statistics_then_fetch",
                "sql_statistics_then_metadata",
                "sql_statistics_unique_only",
                "sql_table_privileges_after_disconnect",
                "sql_table_privileges_after_prepare",
                "sql_table_privileges_all",
                "sql_table_privileges_catalog",
                "sql_table_privileges_catalog_no_match",
                "sql_table_privileges_catalog_percent_literal",
                "sql_table_privileges_combined",
                "sql_table_privileges_null_vs_empty",
                "sql_table_privileges_open_cursor",
                "sql_table_privileges_schema",
                "sql_table_privileges_schema_no_match",
                "sql_table_privileges_schema_pattern_percent",
                "sql_table_privileges_table",
                "sql_table_privileges_table_no_match",
                "sql_table_privileges_table_pattern_percent",
                "sql_table_privileges_table_pattern_underscore",
                "sql_table_privileges_then_fetch",
                "sql_table_privileges_then_metadata",
                "sql_tables_after_prepare",
                "sql_tables_all",
                "sql_tables_all_catalogs",
                "sql_tables_empty_schema_empty_table",
                "sql_tables_empty_schema_null_table",
                "sql_tables_exact",
                "sql_tables_no_match",
                "sql_tables_null_vs_empty",
                "sql_tables_open_cursor",
                "sql_tables_schema_wildcard",
                "sql_tables_table_type",
                "sql_tables_then_fetch",
                "sql_tables_then_metadata",
                "sql_tables_wildcard",
                "sqlconnect_empty_dsn",
            ],
            "the replayable set changed; update this list deliberately and \
             move newly implemented scenarios out of PENDING_REPLAY"
        );
    }

    #[test]
    fn java_pending_entries_name_real_flex_portable_scenarios() {
        let document = document();
        for (name, reason) in JAVA_PENDING {
            let scenario = document
                .scenarios
                .iter()
                .find(|scenario| scenario.name == *name)
                .unwrap_or_else(|| panic!("JAVA_PENDING entry '{name}' is not in the catalog"));
            assert!(
                replay_policy_allows(scenario),
                "JAVA_PENDING entry '{name}' is not flex/portable"
            );
            assert!(
                !reason.is_empty(),
                "JAVA_PENDING entry '{name}' has no reason"
            );
        }
    }

    #[test]
    fn java_pending_entries_do_not_cover_replayable_scenarios() {
        let document = document();
        for (name, _) in JAVA_PENDING {
            let scenario = document
                .scenarios
                .iter()
                .find(|scenario| scenario.name == *name)
                .expect("JAVA_PENDING entry must name a catalog scenario");
            assert_ne!(
                classify_scenario(scenario),
                Ok(ReplayStatus::Replayable),
                "JAVA_PENDING entry '{name}' covers a replayable scenario; a Java \
                 deviation must be owner-approved, not a silent skip"
            );
        }
    }

    #[test]
    fn java_pending_is_empty() {
        assert!(
            JAVA_PENDING.is_empty(),
            "JAVA_PENDING starts empty; adding an entry is a deliberate owner-approved deviation (ADR 0015 §8)"
        );
    }

    #[test]
    fn replay_coverage_matches_the_pinned_replayable_set() {
        let document = document();
        let coverage = replay_coverage(&document);
        // `replayable_scenarios_are_the_expected_set` pins this same
        // classify-derived set to the checked-in literal list, so its length is
        // the pinned replayable count without restating a literal here.
        let replayable = document
            .scenarios
            .iter()
            .filter(|scenario| replay_policy_allows(scenario))
            .filter(|scenario| classify_scenario(scenario) == Ok(ReplayStatus::Replayable))
            .count();
        assert_eq!(
            coverage.replayable, replayable,
            "replay_coverage must count exactly the pinned replayable set"
        );
        let flex_portable = document
            .scenarios
            .iter()
            .filter(|scenario| replay_policy_allows(scenario))
            .count();
        assert_eq!(
            coverage.replayable + coverage.pending,
            flex_portable,
            "every flex/portable scenario must be replayable or pending"
        );
    }
}
