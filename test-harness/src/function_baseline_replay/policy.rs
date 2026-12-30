use super::codes::bind_target_type_code;
use super::*;
/// Calls the runner can execute against today's `DriverApi` surface.
pub(super) const SUPPORTED_CALLS: &[&str] = &[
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
pub(super) const KNOWN_CALLS: &[&str] = &[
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
    // Browse connect is DM-reference-only for now (the one captured scenario
    // is flex/dm); known so the catalog stays valid, never replayed.
    "SQLBrowseConnect",
];

/// Every `SQLGetData` target type symbol the capture catalog may contain. A
/// flex/portable scenario using a target type outside this list is a catalog
/// or runner bug, not a pending conversion.
pub(super) const KNOWN_TARGET_TYPES: &[&str] = &[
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

/// The host outcome a pending scenario's first mismatched step is documented
/// to produce instead of the SQL Server capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpectedFailure {
    pub call: &'static str,
    pub return_code: i16,
    pub sql_state: Option<&'static str>,
}

/// One flex/portable scenario that cannot replay yet, with the reason the
/// coverage test reports and the documented failing step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingReplay {
    pub name: &'static str,
    pub reason: &'static str,
    /// The documented failing step. `None` when the reason names no verified
    /// failing step: the entry awaits replay data, or the replay's first
    /// failure contradicts the documented deviation and is reported to the
    /// architect instead of recorded as an expectation.
    pub expected: Option<ExpectedFailure>,
}

impl PendingReplay {
    pub const fn new(
        name: &'static str,
        reason: &'static str,
        call: &'static str,
        return_code: i16,
        sql_state: Option<&'static str>,
    ) -> Self {
        Self {
            name,
            reason,
            expected: Some(ExpectedFailure {
                call,
                return_code,
                sql_state,
            }),
        }
    }

    pub const fn without_verified_step(name: &'static str, reason: &'static str) -> Self {
        Self {
            name,
            reason,
            expected: None,
        }
    }
}

/// Flex/portable scenarios that cannot replay yet, with the reason the
/// coverage test reports and the documented failing step. Every entry must
/// name a real catalog scenario.
pub const PENDING_REPLAY: &[PendingReplay] = &[
    PendingReplay::new(
        "set_env_attr_invalid_attribute",
        "known capture/host deviation: HY011 vs HY092 (docs/deferred.md)",
        "SQLSetEnvAttr",
        SQL_ERROR,
        Some("HY092"),
    ),
    PendingReplay::new(
        "connect_empty_connection_string",
        "known capture/host deviation: IM002 vs 08001 (docs/deferred.md)",
        "SQLDriverConnect",
        SQL_ERROR,
        Some("08001"),
    ),
    PendingReplay::new(
        "diag_rec_iteration",
        "known capture/host deviation: HY011 vs HY092 on the invalid attribute step (docs/deferred.md)",
        "SQLSetEnvAttr",
        SQL_ERROR,
        Some("HY092"),
    ),
    PendingReplay::new(
        "get_desc_field_character_truncation",
        "SQLSRV32 reports the UTF-16 byte count (16) for a truncated ANSI SQL_DESC_TYPE_NAME; the host follows the reference and SQLColAttribute (8 ANSI bytes) (docs/deferred.md)",
        "SQLGetDescField",
        SQL_SUCCESS_WITH_INFO,
        Some("01004"),
    ),
    PendingReplay::new(
        "get_desc_field_header_defaults",
        "known capture/host deviation: SQL_DESC_ROWS_PROCESSED_PTR is IRD/IPD R/W with a null default in the reference; SQLSRV32 returns HY091 on the IPD and the host follows the reference (docs/deferred.md)",
        "SQLGetDescField",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "get_desc_field_header_with_rec_number",
        "known capture/host deviation: the reference says RecNumber is ignored for header fields; SQLSRV32 returns SQL_NO_DATA for ARD RecNumber 7 / SQL_DESC_COUNT and the host follows the reference and returns the header value (docs/deferred.md)",
        "SQLGetDescField",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "get_desc_field_w_header_defaults",
        "known capture/host deviation: SQL_DESC_ROWS_PROCESSED_PTR is IRD/IPD R/W with a null default in the reference; SQLSRV32 returns HY091 on the IPD and the host follows the reference (docs/deferred.md)",
        "SQLGetDescFieldW",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "get_desc_field_w_header_with_rec_number",
        "known capture/host deviation: the reference says RecNumber is ignored for header fields; SQLSRV32 returns SQL_NO_DATA for ARD RecNumber 7 / SQL_DESC_COUNT and the host follows the reference and returns the header value (docs/deferred.md)",
        "SQLGetDescFieldW",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "set_desc_field_ipd_name_character",
        "known capture/host deviation: SQLSRV32 rejects IPD SQL_DESC_NAME with HY092; the host follows the ODBC 3.5 reference and accepts the R/W field (docs/deferred.md)",
        "SQLSetDescField",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "set_desc_field_rows_processed_ptr_ird",
        "known capture/host deviation: SQLSRV32 rejects IRD SQL_DESC_ROWS_PROCESSED_PTR with HY016; the host follows the ODBC 3.5 reference and accepts the R/W field (docs/deferred.md)",
        "SQLSetDescField",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "set_desc_field_data_ptr_inconsistent_length",
        "known capture/host deviation: SQLSRV32 accepts an explicit application record's inconsistent SQL_DESC_DATA_PTR with SQL_SUCCESS; the host follows the ODBC 3.5 reference and returns HY021 (docs/deferred.md)",
        "SQLSetDescField",
        SQL_ERROR,
        Some("HY021"),
    ),
    PendingReplay::new(
        "set_desc_field_ipd_data_ptr_inconsistent",
        "known capture/host deviation: SQLSRV32 accepts an inconsistent IPD record's SQL_DESC_DATA_PTR with SQL_SUCCESS; the host follows the ODBC 3.5 reference and returns HY021 (docs/deferred.md)",
        "SQLSetDescField",
        SQL_ERROR,
        Some("HY021"),
    ),
    PendingReplay::new(
        "copy_desc_apd_to_ipd_data_ptr_inconsistent",
        "known capture/host deviation: SQLSRV32 accepts an APD SQL_C_SLONG (-16) record copied into an IPD with SQL_SUCCESS; the host follows the ODBC 3.5 reference's target SQL_DESC_DATA_PTR consistency check and returns HY021 (docs/deferred.md)",
        "SQLCopyDesc",
        SQL_ERROR,
        Some("HY021"),
    ),
    PendingReplay::new(
        "set_desc_field_w_ipd_name_bmp_accent",
        "known capture/host deviation: SQLSRV32 rejects wide IPD SQL_DESC_NAME with HY092; the host follows the ODBC 3.5 reference and stores the UTF-16LE BMP text (docs/deferred.md)",
        "SQLSetDescFieldW",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "set_desc_field_w_ipd_name_surrogate_pair",
        "known capture/host deviation: SQLSRV32 rejects wide IPD SQL_DESC_NAME with HY092; the host follows the ODBC 3.5 reference and stores the UTF-16LE surrogate pair (docs/deferred.md)",
        "SQLSetDescFieldW",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "set_desc_field_w_ipd_name_nts",
        "known capture/host deviation: SQLSRV32 rejects wide IPD SQL_DESC_NAME with HY092; the host follows the ODBC 3.5 reference and accepts SQL_NTS (docs/deferred.md)",
        "SQLSetDescFieldW",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "set_desc_field_w_odd_character_buffer_length",
        "known capture/host deviation: SQLSRV32 rejects wide IPD SQL_DESC_NAME with HY092; the host follows the SQLGetDescFieldW byte-count precedent and accepts an odd byte BufferLength (docs/deferred.md)",
        "SQLSetDescFieldW",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "set_desc_field_w_character_buffer_length_includes_terminator",
        "known capture/host deviation: SQLSRV32 rejects wide IPD SQL_DESC_NAME with HY092; the host follows the ODBC 3.5 reference and counts BufferLength in UTF-16LE bytes including the terminator (docs/deferred.md)",
        "SQLSetDescFieldW",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "set_desc_field_num_prec_radix_application_descriptors",
        "known capture/host deviation: the reference marks SQL_DESC_NUM_PREC_RADIX R/W on the ARD/APD; SQLSRV32 returns HY091 and the host follows the reference and accepts the field (docs/deferred.md)",
        "SQLSetDescField",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "set_desc_field_num_prec_radix_ipd",
        "known capture/host deviation: the reference marks SQL_DESC_NUM_PREC_RADIX R/W on the IPD; SQLSRV32 returns HY091 and the host follows the reference and accepts the field (docs/deferred.md)",
        "SQLSetDescField",
        SQL_SUCCESS,
        None,
    ),
    // Documented host deviation is SQL_SUCCESS with SQL_DESC_OCTET_LENGTH 4,
    // but the replay fails earlier at SQL_NO_DATA because the mock sidecar
    // does not model this seven-column prepare/execute query's metadata
    // (only the one-column IRD probe). The contradiction is reported to the
    // architect rather than recording the undocumented outcome.
    PendingReplay::without_verified_step(
        "get_desc_rec_ird_after_prepare",
        "known capture/host deviation: SQLSRV32 returns SQL_DESC_LENGTH (10) for LengthPtr on the IRD; the host returns SQL_DESC_OCTET_LENGTH (4) per the reference, matching SQLGetDescField (docs/deferred.md)",
    ),
    PendingReplay::new(
        "get_desc_rec_ird_after_execute",
        "known capture/host deviation: SQLSRV32 returns SQL_DESC_LENGTH (10) for LengthPtr on the IRD; the host returns SQL_DESC_OCTET_LENGTH (4) per the reference, matching SQLGetDescField (docs/deferred.md)",
        "SQLGetDescRec",
        SQL_SUCCESS,
        None,
    ),
    // Documented host deviation is SQL_SUCCESS with SQL_DESC_OCTET_LENGTH 16,
    // but the replay fails earlier at SQL_NO_DATA because the mock sidecar
    // does not model this seven-column query's metadata (only the one-column
    // IRD probe). Reported to the architect rather than recorded.
    PendingReplay::without_verified_step(
        "get_desc_rec_ird_datetime_subtype",
        "known capture/host deviation: SQLSRV32 returns SQL_DESC_LENGTH (23) for LengthPtr on the IRD; the host returns SQL_DESC_OCTET_LENGTH (16) per the reference, matching SQLGetDescField (docs/deferred.md)",
    ),
    // Documented host deviation is SQL_SUCCESS with SQL_DESC_OCTET_LENGTH 4,
    // but the replay fails earlier at SQL_NO_DATA because the mock sidecar
    // does not model this seven-column prepare/execute query's metadata (only
    // the one-column IRD probe). Reported to the architect rather than
    // recorded.
    PendingReplay::without_verified_step(
        "get_desc_rec_ird_after_prepared_close_cursor",
        "known capture/host deviation: SQLSRV32 returns SQL_DESC_LENGTH (10) for LengthPtr on the IRD; the host returns SQL_DESC_OCTET_LENGTH (4) per the reference, matching SQLGetDescField (docs/deferred.md)",
    ),
    PendingReplay::new(
        "get_desc_rec_ird_before_prepare",
        "known capture/host deviation: SQLSRV32 returns SQL_NO_DATA with no SQLSTATE for an unpopulated IRD; the host follows the reference and SQLGetDescField and returns HY007 (docs/deferred.md)",
        "SQLGetDescRec",
        SQL_NO_DATA,
        Some("HY007"),
    ),
    PendingReplay::new(
        "get_desc_rec_ird_after_close_cursor",
        "known capture/host deviation: SQLSRV32 returns SQL_NO_DATA with no SQLSTATE for an unpopulated IRD; the host follows the reference and SQLGetDescField and returns HY007 (docs/deferred.md)",
        "SQLGetDescRec",
        SQL_NO_DATA,
        Some("HY007"),
    ),
    PendingReplay::new(
        "get_desc_rec_negative_buffer_length",
        "known capture/host deviation: SQLSRV32/the Driver Manager returns HY009 for a negative BufferLength; the host follows the SQLGetDescField parity rule and returns HY090 (docs/deferred.md)",
        "SQLGetDescRec",
        SQL_ERROR,
        Some("HY090"),
    ),
    PendingReplay::new(
        "get_desc_rec_w_ird_metadata_after_execute",
        "known capture/host deviation: SQLSRV32 returns SQL_DESC_LENGTH (10) for LengthPtr on the IRD; the host returns SQL_DESC_OCTET_LENGTH (4) per the reference, matching SQLGetDescField (docs/deferred.md)",
        "SQLGetDescRecW",
        SQL_SUCCESS,
        None,
    ),
    // Documented host deviation is SQL_SUCCESS with SQL_DESC_OCTET_LENGTH 16,
    // but the replay fails earlier at SQL_NO_DATA because the mock sidecar
    // does not model this seven-column query's metadata (only the one-column
    // IRD probe). Reported to the architect rather than recorded.
    PendingReplay::without_verified_step(
        "get_desc_rec_w_ird_datetime_subtype",
        "known capture/host deviation: SQLSRV32 returns SQL_DESC_LENGTH (23) for LengthPtr on the IRD; the host returns SQL_DESC_OCTET_LENGTH (16) per the reference, matching SQLGetDescField (docs/deferred.md)",
    ),
    // Documented host deviation is SQL_SUCCESS with SQL_DESC_OCTET_LENGTH 4,
    // but the replay fails earlier at SQL_NO_DATA because the mock sidecar
    // does not model this seven-column prepare/execute query's metadata (only
    // the one-column IRD probe). Reported to the architect rather than
    // recorded.
    PendingReplay::without_verified_step(
        "get_desc_rec_w_ird_after_prepared_close_cursor",
        "known capture/host deviation: SQLSRV32 returns SQL_DESC_LENGTH (10) for LengthPtr on the IRD; the host returns SQL_DESC_OCTET_LENGTH (4) per the reference, matching SQLGetDescField (docs/deferred.md)",
    ),
    PendingReplay::new(
        "get_desc_rec_w_ird_before_prepare",
        "known capture/host deviation: SQLSRV32 returns SQL_NO_DATA with no SQLSTATE for an unpopulated IRD; the host follows the reference and SQLGetDescField and returns HY007 (docs/deferred.md)",
        "SQLGetDescRecW",
        SQL_NO_DATA,
        Some("HY007"),
    ),
    PendingReplay::new(
        "get_desc_rec_w_ird_after_close_cursor",
        "known capture/host deviation: SQLSRV32 returns SQL_NO_DATA with no SQLSTATE for an unpopulated IRD; the host follows the reference and SQLGetDescField and returns HY007 (docs/deferred.md)",
        "SQLGetDescRecW",
        SQL_NO_DATA,
        Some("HY007"),
    ),
    PendingReplay::new(
        "get_desc_rec_w_negative_buffer_length",
        "known capture/host deviation: SQLSRV32/the Driver Manager returns HY009 for a negative BufferLength; the host follows the SQLGetDescField parity rule and returns HY090 (docs/deferred.md)",
        "SQLGetDescRecW",
        SQL_ERROR,
        Some("HY090"),
    ),
    PendingReplay::new(
        "get_desc_rec_bookmark_rec_number_application",
        "known capture/host deviation: SQLSRV32 returns 07009 for record 0 on the populated implicit ARD with bookmarks off; the host follows the ODBC 3.5 reference and ADR 0010 decision 14 and accepts the bookmark record (SQL_SUCCESS), while the APD record-0 07009 and explicit-descriptor SQL_SUCCESS legs still match (docs/deferred.md)",
        "SQLGetDescRec",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "get_desc_rec_w_bookmark_rec_number_application",
        "known capture/host deviation: SQLSRV32 returns 07009 for record 0 on the populated implicit ARD with bookmarks off; the host follows the ODBC 3.5 reference and ADR 0010 decision 14 and accepts the bookmark record (SQL_SUCCESS), while the APD record-0 07009 and explicit-descriptor SQL_SUCCESS legs still match (docs/deferred.md)",
        "SQLGetDescRecW",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "set_desc_rec_implicit_apd_rec_zero",
        "known capture/host deviation: SQLSRV32 returns 07006 for record 0 on an implicitly allocated APD; the host follows the ODBC 3.5 reference and returns 07009 (docs/deferred.md)",
        "SQLSetDescRec",
        SQL_ERROR,
        Some("07009"),
    ),
    PendingReplay::new(
        "set_desc_rec_implicit_ard_bookmark_rec_number",
        "known capture/host deviation: SQLSRV32 returns 07006 for record 0 on an implicitly allocated ARD with bookmarks off; the host accepts the bookmark record and returns SQL_SUCCESS (docs/deferred.md)",
        "SQLSetDescRec",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "set_desc_rec_explicit_bookmark_rec_number",
        "known capture/host deviation: SQLSRV32 returns 07006 for record 0 on an explicitly allocated application descriptor; the host accepts the bookmark record and returns SQL_SUCCESS (docs/deferred.md)",
        "SQLSetDescRec",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "set_desc_rec_inconsistent_length",
        "known capture/host deviation: SQLSRV32 accepts SQL_C_SLONG with octet length 2; the host follows the reference's SQL_DESC_DATA_PTR consistency check and returns HY021 (docs/deferred.md)",
        "SQLSetDescRec",
        SQL_ERROR,
        Some("HY021"),
    ),
    PendingReplay::new(
        "set_desc_rec_negative_length",
        "known capture/host deviation: SQLSRV32 accepts a negative octet length; the host follows the reference's SQL_DESC_DATA_PTR consistency check and returns HY021 (docs/deferred.md)",
        "SQLSetDescRec",
        SQL_ERROR,
        Some("HY021"),
    ),
    PendingReplay::new(
        "set_desc_rec_ipd_inconsistent_length",
        "known capture/host deviation: SQLSRV32 accepts an IPD SQL_INTEGER record with octet length 2; the host follows the reference's SQL_DESC_DATA_PTR consistency check and returns HY021 (docs/deferred.md)",
        "SQLSetDescRec",
        SQL_ERROR,
        Some("HY021"),
    ),
    PendingReplay::new(
        "set_cursor_type_keyset",
        "permanent capture deviation: SQLSRV32 supports keyset-driven cursors natively; flex per ADR 0010 substitutes the requested keyset-driven type with static when the sidecar supports it and returns 01S02 (docs/deferred.md)",
        "SQLSetStmtAttr",
        SQL_SUCCESS_WITH_INFO,
        Some("01S02"),
    ),
    PendingReplay::new(
        "set_cursor_type_dynamic",
        "permanent capture deviation: SQLSRV32 supports dynamic cursors natively; flex per ADR 0010 substitutes the requested dynamic type with static when the sidecar supports it and returns 01S02 (docs/deferred.md)",
        "SQLSetStmtAttr",
        SQL_SUCCESS_WITH_INFO,
        Some("01S02"),
    ),
    PendingReplay::new(
        "set_cursor_sensitivity_sensitive",
        "permanent capture deviation: SQLSRV32 accepts SQL_SENSITIVITY_SENSITIVE; flex per ADR 0010 returns HYC00 (docs/deferred.md)",
        "SQLSetStmtAttr",
        SQL_ERROR,
        Some("HYC00"),
    ),
    PendingReplay::new(
        "set_concurrency_values",
        "permanent capture deviation: SQLSRV32 supports SQL_CONCUR_VALUES natively; flex per ADR 0010 substitutes read-only with 01S02 (docs/deferred.md)",
        "SQLSetStmtAttr",
        SQL_SUCCESS_WITH_INFO,
        Some("01S02"),
    ),
    PendingReplay::new(
        "set_concurrency_lock",
        "permanent capture deviation: SQLSRV32 supports SQL_CONCUR_LOCK natively; flex per ADR 0010 substitutes read-only with 01S02 (docs/deferred.md)",
        "SQLSetStmtAttr",
        SQL_SUCCESS_WITH_INFO,
        Some("01S02"),
    ),
    PendingReplay::new(
        "get_cursor_attrs_defaults",
        "known capture/host deviation: the default SQL_ATTR_CURSOR_SENSITIVITY is 1 in SQLSRV32 and 0 (SQL_UNSPECIFIED) in the reference; the host follows the reference (docs/deferred.md)",
        "SQLGetStmtAttr",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "fetch_scroll_rows_fetched_zero_no_data",
        "permanent capture deviation: SQLSRV32 leaves SQL_ATTR_ROWS_FETCHED_PTR at 2 on SQL_NO_DATA; flex per the reference sets it to 0 (docs/deferred.md)",
        "SQLFetchScroll",
        SQL_NO_DATA,
        None,
    ),
    PendingReplay::new(
        "extended_fetch_ard_array_size",
        "permanent capture deviation: SQLSRV32 keeps SQL_ROWSET_SIZE separate from SQL_ATTR_ROW_ARRAY_SIZE and fetches one row; flex per ADR 0010 decision 7 aliases them and fetches two (docs/deferred.md)",
        "SQLExtendedFetch",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "extended_fetch_bind_offset_ignored",
        "permanent capture deviation: SQLSRV32 applies SQL_ATTR_ROW_BIND_OFFSET_PTR on SQLExtendedFetch; flex per the reference ignores it and writes customer_id 1 at the binding pointer (docs/deferred.md)",
        "SQLExtendedFetch",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "extended_fetch_all_rows_error",
        "capture deviation: SQLSRV32 reports 01S01 first for each failed row; flex per D4 ranks the row error (22002) before 01S01 (docs/deferred.md)",
        "SQLExtendedFetch",
        SQL_SUCCESS_WITH_INFO,
        Some("22002"),
    ),
    PendingReplay::new(
        "get_info_reserved_undefined_info_type",
        "known capture/host deviation: SQLSRV32 returns HYC00 for InfoType 999; the reference requires HY096 because 999 is in the ODBC-reserved low block 0-999 and ODBC 3.5 defines no InfoType 999 (docs/deferred.md)",
        "SQLGetInfo",
        SQL_ERROR,
        Some("HY096"),
    ),
    PendingReplay::new(
        "set_cursor_name_quoted_case_variant",
        "known capture/host deviation: SQLSRV32 compares quoted cursor names case-insensitively (3C000); the host follows the reference's case-sensitive quoted-identifier rule (docs/deferred.md)",
        "SQLSetCursorName",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "set_cursor_name_w_quoted_case_variant",
        "known capture/host deviation: SQLSRV32 compares quoted cursor names case-insensitively (3C000); the host follows the reference's case-sensitive quoted-identifier rule (docs/deferred.md)",
        "SQLSetCursorNameW",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "get_data_default_wvarchar_deviation",
        "known capture deviation: SQLSRV32 resolves SQL_WVARCHAR's default C type to SQL_C_CHAR (ANSI 'Alice'); the reference default is SQL_C_WCHAR, which the host follows (docs/deferred.md)",
        "SQLGetData",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "get_data_null_new_targets",
        "known capture deviation: SQLSRV32 returns 07006 for SQL_C_GUID on a NULL INTEGER column; the reference handles NULL data before any conversion, so the host sets SQL_NULL_DATA and returns SQL_SUCCESS for every target (docs/deferred.md)",
        "SQLGetData",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "get_data_read_state_column_switch",
        "known capture deviation: SQLSRV32 returns 07009 when returning to an earlier column (it does not advertise SQL_GD_ANY_ORDER); the host advertises SQL_GD_ANY_ORDER and follows the reference's column-switch reset (docs/deferred.md)",
        "SQLGetData",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "get_data_read_state_character_targets",
        "known capture deviation: SQLSRV32 continues a character part read across SQL_C_CHAR -> SQL_C_WCHAR ('ice'); the host restarts per (column, target) as the reference's part-read state requires (docs/deferred.md)",
        "SQLGetData",
        SQL_SUCCESS_WITH_INFO,
        Some("01004"),
    ),
    PendingReplay::new(
        "bind_col_default_wvarchar_deviation",
        "known capture deviation: SQLSRV32 resolves SQL_WVARCHAR's default C type to SQL_C_CHAR (ANSI text); the reference default is SQL_C_WCHAR, which the host follows (docs/deferred.md)",
        "SQLFetch",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "more_results_zero_row_searched_dml",
        "known capture deviation: after SQLMoreResults positions on a zero-row intermediate searched DML, SQLSRV32 reports SQLRowCount SQL_SUCCESS/0; the reference says SQL_NO_DATA, which the host follows (docs/deferred.md)",
        "SQLRowCount",
        SQL_NO_DATA,
        None,
    ),
    PendingReplay::new(
        "bind_parameter_streamed_output_kinds",
        "capture deviation: SQLSRV32's Driver Manager rejects the ODBC 3.8 streamed kinds with HY105 even though the reference defines them; the host accepts the bind (SQL_SUCCESS) and implements the full streaming slice (SQL_PARAM_DATA_AVAILABLE, SQLParamData, SQLGetData on parameters, SQLMoreResults, deferred bound write-back), but the DM capture remains invalid (docs/deferred.md)",
        "SQLBindParameter",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "bind_parameter_null_value_ordinary_indicator",
        "capture/host deviation: SQLSRV32 binds a null ParameterValuePtr with an ordinary length indicator; the host reports HY009 (docs/deferred.md)",
        "SQLBindParameter",
        SQL_ERROR,
        Some("HY009"),
    ),
    PendingReplay::new(
        "put_data_null_then_data",
        "capture deviation: the second SQLPutData after a SQL_NULL_DATA chunk returns SQL_NEED_DATA on SQLSRV32; the reference defines HY020, which the host follows (docs/deferred.md)",
        "SQLPutData",
        SQL_ERROR,
        Some("HY020"),
    ),
    PendingReplay::new(
        "set_use_bookmarks_open_cursor",
        "capture deviation: SQLSRV32 returns HY024 for an invalid value on an open cursor; the host follows ADR 0010 decision 12 and returns 24000 before the value check (docs/deferred.md)",
        "SQLSetStmtAttr",
        SQL_ERROR,
        Some("24000"),
    ),
    PendingReplay::new(
        "bind_bookmark_off",
        "capture deviation: SQLSRV32 accepts SQLBindCol(0) with bookmarks off; the host returns 07009 for column 0 per the plan (docs/deferred.md)",
        "SQLBindCol",
        SQL_ERROR,
        Some("07009"),
    ),
    PendingReplay::new(
        "bind_bookmark_variable_target_mismatch",
        "capture deviation: SQLSRV32 returns HY003 where the reference and decision 12 require 07006 for a wrong column-0 C target (docs/deferred.md)",
        "SQLBindCol",
        SQL_ERROR,
        Some("07006"),
    ),
    PendingReplay::new(
        "bind_bookmark_fixed_target_mismatch",
        "capture deviation: SQLSRV32 returns HY003 where the reference and decision 12 require 07006 for a wrong column-0 C target (docs/deferred.md)",
        "SQLBindCol",
        SQL_ERROR,
        Some("07006"),
    ),
    PendingReplay::new(
        "bind_bookmark_variable_short_length",
        "capture deviation: SQLSRV32 returns 22001 when the bound variable-bookmark buffer is shorter than the bookmark maximum, the reference requires HY090 (docs/deferred.md)",
        "SQLBindCol",
        SQL_ERROR,
        Some("HY090"),
    ),
    PendingReplay::new(
        "bind_bookmark_variable_forward_only",
        "capture deviation: SQLSRV32 returns 07009 at fetch on a forward-only cursor, decision 12 writes SQL_NULL_DATA (docs/deferred.md)",
        "SQLFetch",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "fetch_scroll_static_bookmark_forward_only",
        "capture deviation: SQLSRV32 validates the literal bookmark and returns HY111 before the forward-only gate, the host returns HY106 per ADR 0010 decision 12 (docs/deferred.md)",
        "SQLFetchScroll",
        SQL_ERROR,
        Some("HY106"),
    ),
    PendingReplay::new(
        "get_data_bookmark_wrong_target",
        "capture deviation: SQLSRV32 returns 07006 where the reference's SQLGetData HY003 applies to a non-bookmark C target on column 0 (docs/deferred.md)",
        "SQLGetData",
        SQL_ERROR,
        Some("HY003"),
    ),
    PendingReplay::new(
        "bind_parameter_execute_date",
        "capture deviation: SQLSRV32 rejects the SQL_TYPE_DATE parameter target with HYC00; the reference and the host implement the pair (docs/deferred.md)",
        "SQLBindParameter",
        SQL_SUCCESS,
        None,
    ),
    PendingReplay::new(
        "bind_parameter_execute_time",
        "capture deviation: SQLSRV32 rejects the SQL_TYPE_TIME parameter target with HYC00; the reference and the host implement the pair (docs/deferred.md)",
        "SQLBindParameter",
        SQL_SUCCESS,
        None,
    ),
    // The reason documents awaited replay data, not a failing step; the
    // replay's first mismatch is the unmodeled create-procedure setup leaving
    // a cursor open before SQLPrepare. Reported rather than recorded.
    PendingReplay::without_verified_step(
        "bind_parameter_execute_output_guid",
        "awaited replay data: the mock and Java sample need the usp_parameter_guid_echo procedure and a SQL_GUID output record before this can replay green",
    ),
    PendingReplay::new(
        "prepare_marker_in_quoted_identifiers",
        "capture deviation: SQLSRV32 treats the `?` inside a bracketed identifier as identifier text and counts 0 markers; per ADR 0043 decision 3 `[` is ordinary text for every profile, so the host counts 1 (docs/deferred.md)",
        "SQLNumParams",
        SQL_SUCCESS,
        None,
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
    if let Some(entry) = PENDING_REPLAY
        .iter()
        .find(|entry| entry.name == scenario.name)
    {
        return Ok(ReplayStatus::Pending(entry.reason.to_owned()));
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
