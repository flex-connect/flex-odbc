namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLGetInfo returns driver and data-source metadata. The captured values
    // are driver/back-end specific (the SQL Server driver's file name, version,
    // DBMS name, and version), so the scenarios assert only the return code --
    // and the SQLSTATE where the reference defines an error. The values are
    // recorded for reference only. The catalog appends this domain last so the
    // checked-in order stays insertion-only.
    internal static IReadOnlyList<ScenarioDefinition> Info { get; } =
    [
        new("get_info_driver_name", 4, "flex", "portable", context =>
        {
            // Character string: the driver file name (SQL_DRIVER_NAME).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_DRIVER_NAME, 256);
        }),
        new("get_info_driver_ver", 4, "flex", "portable", context =>
        {
            // Character string: the driver version, form ##.##.####.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_DRIVER_VER, 256);
        }),
        new("get_info_driver_odbc_ver", 4, "flex", "portable", context =>
        {
            // Character string: the ODBC version the driver supports. The
            // driver controls this value; the DM does not rewrite it.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_DRIVER_ODBC_VER, 256);
        }),
        new("get_info_dbms_name", 4, "flex", "portable", context =>
        {
            // Character string answered by the data source (sidecar).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_DBMS_NAME, 256);
        }),
        new("get_info_dbms_ver", 4, "flex", "portable", context =>
        {
            // Character string answered by the data source (sidecar).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_DBMS_VER, 256);
        }),
        new("get_info_getdata_extensions", 4, "flex", "portable", context =>
        {
            // SQLUINTEGER bitmask; BufferLength is ignored for numeric output.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_GETDATA_EXTENSIONS, sizeof(uint));
        }),
        new("get_info_max_concurrent_activities", 4, "flex", "portable", context =>
        {
            // SQLUSMALLINT per the reference. The host reports 1 (ADR 0045 D17);
            // the captured value is recorded but not asserted.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(
                dbc,
                Odbc.SQL_MAX_CONCURRENT_ACTIVITIES,
                sizeof(ushort),
                infoTypeName: "SQL_MAX_CONCURRENT_ACTIVITIES");
        }),
        new("get_info_active_statements", 4, "flex", "portable", context =>
        {
            // The ODBC 2.0 alias for SQL_MAX_CONCURRENT_ACTIVITIES. The rename
            // kept the value (both are InfoType 1), so this is the same driver
            // call; the scenario records the alias name it intends.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(
                dbc,
                Odbc.SQL_ACTIVE_STATEMENTS,
                sizeof(ushort),
                infoTypeName: "SQL_ACTIVE_STATEMENTS");
        }),
        new("get_info_name_truncated", 4, "flex", "portable", context =>
        {
            // A four-byte character buffer keeps three bytes plus the
            // terminator and returns SQL_SUCCESS_WITH_INFO/01004 with the
            // untruncated length. Match the SQLSTATE as well as the return.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(
                dbc,
                Odbc.SQL_DRIVER_NAME,
                4,
                match: ["return", "sql_state"]);
        }),
        new("get_info_buffer_length_zero", 4, "flex", "portable", context =>
        {
            // BufferLength 0 for a character InfoType: the capture shows
            // SQL_SUCCESS with no text and the available length. There is no
            // SQLSTATE, so only the return is asserted.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_DRIVER_NAME, 0);
        }),
        new("get_info_null_info_value", 4, "flex", "portable", context =>
        {
            // A null InfoValuePtr is reference-defined: no value is written,
            // but StringLengthPtr still receives the available length. The
            // result records only the length.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_DRIVER_NAME, 256, nullInfoValue: true);
        }),
        new("get_info_invalid_info_type", 4, "flex", "portable", context =>
        {
            // 9999 is in the driver-specific low range 1000-9999 and is not an
            // ODBC-defined InfoType, so the reference's HYC00 applies. The
            // capture confirms SQL_ERROR/HYC00, which matches the host rule.
            // The boundary comes from um/sql.h; the reference states the
            // ranges exist but gives no numeric values.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, 9999, 256, match: ["return", "sql_state"]);
        }),
        new("get_info_before_connect", 4, "flex", "dm", context =>
        {
            // Every SQLGetInfo call except SQL_ODBC_VER requires an open
            // connection (reference 08003). The capture shows the Driver
            // Manager screens it ("[Microsoft][ODBC Driver Manager] Connection
            // not open"), so this is reference-only; direct-FFI callers still
            // get the host's 08003.
            (_, IntPtr dbc) = Setup(context, connect: false);
            context.GetInfo(
                dbc,
                Odbc.SQL_DRIVER_NAME,
                256,
                match: ["return", "sql_state"]);
        }),
        new("get_info_after_disconnect", 4, "flex", "dm", context =>
        {
            // SQLDisconnect returns the connection to the allocated state, so
            // the same open-connection rule applies to a later call; the Driver
            // Manager screens it with 08003.
            (_, IntPtr dbc) = Setup(context);
            context.Disconnect(dbc);
            context.GetInfo(
                dbc,
                Odbc.SQL_DRIVER_NAME,
                256,
                match: ["return", "sql_state"]);
        }),
        new("get_info_negative_buffer_length", 4, "flex", "dm", context =>
        {
            // The reference marks the negative-BufferLength HY090 (DM); the
            // capture confirms the Driver Manager returns it. Reference-only;
            // direct-FFI callers still get the host's HY090.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(
                dbc,
                Odbc.SQL_DRIVER_NAME,
                -1,
                match: ["return", "sql_state"]);
        }),
        new("get_info_invalid_handle", 4, "flex", "dm", context =>
        {
            // The Driver Manager screens a null connection handle.
            context.GetInfo(IntPtr.Zero, Odbc.SQL_DRIVER_NAME, 256, match: ["return"]);
        }),
        new("get_info_default_row_updates_yn", 4, "flex", "portable", context =>
        {
            // Y/N character category: SQL_ROW_UPDATES is a defined ODBC 1.0
            // information type, so a driver that does not apply it returns the
            // reference default "N". The capture is SQL Server's own answer;
            // only the return is asserted.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_ROW_UPDATES, 256);
        }),
        new("get_info_default_search_pattern_escape", 4, "flex", "portable", context =>
        {
            // Other character-string category: SQL_SEARCH_PATTERN_ESCAPE is a
            // defined ODBC 1.0 information type whose inapplicable default is
            // the empty string. The capture is SQL Server's own answer; only
            // the return is asserted.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_SEARCH_PATTERN_ESCAPE, 256);
        }),
        new("get_info_default_max_driver_connections", 4, "flex", "portable", context =>
        {
            // SQLUSMALLINT category: SQL_MAX_DRIVER_CONNECTIONS is a defined
            // ODBC 1.0 information type whose inapplicable default is 0 at the
            // 2-byte C width. BufferLength is recorded but ignored.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_MAX_DRIVER_CONNECTIONS, sizeof(ushort));
        }),
        new("get_info_default_string_functions", 4, "flex", "portable", context =>
        {
            // SQLUINTEGER bitmask category: SQL_STRING_FUNCTIONS is a defined
            // ODBC 1.0 information type. It is now a capability InfoType (see
            // get_info_string_functions, the same InfoType 50); this record is
            // kept as the default-category capture. Only the return is
            // asserted.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_STRING_FUNCTIONS, sizeof(uint));
        }),
        new("get_info_default_async_mode", 4, "flex", "portable", context =>
        {
            // Plain SQLUINTEGER category: SQL_ASYNC_MODE is a defined ODBC 3.0
            // information type. Phase 5 implements statement-level async, so
            // the host-local value is SQL_AM_STATEMENT (2) at the 4-byte C
            // width (the captured SQLSRV32 value is also 2). No recapture is
            // needed; only the return is asserted.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_ASYNC_MODE, sizeof(uint));
        }),
        new("get_info_default_driver_hdbc", 4, "flex", "dm", context =>
        {
            // SQLULEN category: SQL_DRIVER_HDBC is a defined ODBC 1.0
            // information type. The reference says the Driver Manager
            // implements it alone, so the driver never sees the call; the
            // capture proves only the DM path and never replays. The host's
            // direct-FFI SQLULEN default (0 at 8 bytes) is pinned by the
            // host-only conformance test.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_DRIVER_HDBC, sizeof(ulong));
        }),
        new("get_info_reserved_undefined_info_type", 4, "flex", "portable", context =>
        {
            // 999 is in the ODBC-reserved low range 0-999 (SQL_INFO_LAST is
            // 114, the last ODBC 2.x value, and SQL_INFO_DRIVER_START is 1000)
            // and is not defined by ODBC 3.5, so the reference requires
            // SQL_ERROR/HY096. SQL Server's own answer is captured; if it
            // differs, the host follows the reference and the scenario is an
            // explicit PENDING_REPLAY entry.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(
                dbc,
                999,
                256,
                match: ["return", "sql_state"]);
        }),
        new("get_info_driver_specific_info_type", 4, "flex", "portable", context =>
        {
            // SQL_INFO_DRIVER_START (1000) begins the driver-specific low range
            // and is not supported by the driver, so the reference requires
            // SQL_ERROR/HYC00. The capture and the host agree.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(
                dbc,
                Odbc.SQL_INFO_DRIVER_START,
                256,
                match: ["return", "sql_state"]);
        }),
        // Capability information types. The host reports an ANSI-sidecar
        // capability default for each; the SQL Server capture is a checklist
        // and only the return code is asserted (see the capability table in
        // docs/test-specs/phase-4/sql-get-info.md).
        new("get_info_group_by", 4, "flex", "portable", context =>
        {
            // SQLUSMALLINT. Host reports 3 (SQL_GB_NO_RELATION).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_GROUP_BY, sizeof(ushort));
        }),
        new("get_info_max_columns_in_group_by", 4, "flex", "portable", context =>
        {
            // SQLUSMALLINT. Host reports 64 (non-zero so a folding client can
            // push GROUP BY down).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_MAX_COLUMNS_IN_GROUP_BY, sizeof(ushort));
        }),
        new("get_info_max_columns_in_order_by", 4, "flex", "portable", context =>
        {
            // SQLUSMALLINT. Host reports 64.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_MAX_COLUMNS_IN_ORDER_BY, sizeof(ushort));
        }),
        new("get_info_max_columns_in_select", 4, "flex", "portable", context =>
        {
            // SQLUSMALLINT. Host reports 255.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_MAX_COLUMNS_IN_SELECT, sizeof(ushort));
        }),
        new("get_info_oj_capabilities", 4, "flex", "portable", context =>
        {
            // SQLUINTEGER bitmask. Host reports LEFT|RIGHT|FULL|NESTED|
            // NOT_ORDERED|INNER (63); ALL_COMPARISON_OPS is unproven.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_OJ_CAPABILITIES, sizeof(uint));
        }),
        new("get_info_column_alias", 4, "flex", "portable", context =>
        {
            // Y/N character. Host reports "Y" (SQL-92 Entry requires it).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_COLUMN_ALIAS, 256);
        }),
        new("get_info_max_identifier_len", 4, "flex", "portable", context =>
        {
            // SQLUSMALLINT. Host reports 128.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_MAX_IDENTIFIER_LEN, sizeof(ushort));
        }),
        new("get_info_identifier_quote_char", 4, "flex", "portable", context =>
        {
            // Other character. Host reports the SQL-92 double quote.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_IDENTIFIER_QUOTE_CHAR, 256);
        }),
        new("get_info_sql92_relational_join_operators", 4, "flex", "portable", context =>
        {
            // SQLUINTEGER bitmask. Host reports CROSS|FULL_OUTER|INNER|
            // LEFT_OUTER|RIGHT_OUTER (346).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_SQL92_RELATIONAL_JOIN_OPERATORS, sizeof(uint));
        }),
        new("get_info_sql92_value_expressions", 4, "flex", "portable", context =>
        {
            // SQLUINTEGER bitmask. Host reports CASE|CAST|COALESCE|NULLIF (15).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_SQL92_VALUE_EXPRESSIONS, sizeof(uint));
        }),
        new("get_info_convert_functions", 4, "flex", "portable", context =>
        {
            // SQLUINTEGER bitmask. Host reports SQL_FN_CVT_CAST (2).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_FUNCTIONS, sizeof(uint));
        }),
        new("get_info_convert_bigint", 4, "flex", "portable", context =>
        {
            // Per-target SQL_CONVERT_* bitmask. Host reports the exact-numeric
            // family mask 0xE073FF (14709759).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_BIGINT, sizeof(uint));
        }),
        new("get_info_convert_binary", 4, "flex", "portable", context =>
        {
            // Binary source: the binary targets only, 0x40C00 (265216).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_BINARY, sizeof(uint));
        }),
        new("get_info_convert_bit", 4, "flex", "portable", context =>
        {
            // Bit source: the numeric family mask 0xE073FF.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_BIT, sizeof(uint));
        }),
        new("get_info_convert_char", 4, "flex", "portable", context =>
        {
            // Character source: character, numeric, and temporal targets,
            // 0xE3F3FF (14939135).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_CHAR, sizeof(uint));
        }),
        new("get_info_convert_date", 4, "flex", "portable", context =>
        {
            // Date source: character, DATE, and TIMESTAMP targets,
            // 0xE28301 (14844673).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_DATE, sizeof(uint));
        }),
        new("get_info_convert_decimal", 4, "flex", "portable", context =>
        {
            // Exact-numeric family mask 0xE073FF.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_DECIMAL, sizeof(uint));
        }),
        new("get_info_convert_double", 4, "flex", "portable", context =>
        {
            // Approximate-numeric family mask 0xE073FF.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_DOUBLE, sizeof(uint));
        }),
        new("get_info_convert_float", 4, "flex", "portable", context =>
        {
            // Approximate-numeric family mask 0xE073FF.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_FLOAT, sizeof(uint));
        }),
        new("get_info_convert_integer", 4, "flex", "portable", context =>
        {
            // Exact-numeric family mask 0xE073FF.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_INTEGER, sizeof(uint));
        }),
        new("get_info_convert_longvarchar", 4, "flex", "portable", context =>
        {
            // Character source mask 0xE3F3FF.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_LONGVARCHAR, sizeof(uint));
        }),
        new("get_info_convert_numeric", 4, "flex", "portable", context =>
        {
            // Exact-numeric family mask 0xE073FF.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_NUMERIC, sizeof(uint));
        }),
        new("get_info_convert_real", 4, "flex", "portable", context =>
        {
            // Approximate-numeric family mask 0xE073FF.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_REAL, sizeof(uint));
        }),
        new("get_info_convert_smallint", 4, "flex", "portable", context =>
        {
            // Exact-numeric family mask 0xE073FF.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_SMALLINT, sizeof(uint));
        }),
        new("get_info_convert_time", 4, "flex", "portable", context =>
        {
            // Time source: character, TIME, and TIMESTAMP targets,
            // 0xE30301 (14877441).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_TIME, sizeof(uint));
        }),
        new("get_info_convert_timestamp", 4, "flex", "portable", context =>
        {
            // Timestamp source: character, DATE, TIME, and TIMESTAMP targets,
            // 0xE38301 (14912001).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_TIMESTAMP, sizeof(uint));
        }),
        new("get_info_convert_tinyint", 4, "flex", "portable", context =>
        {
            // Exact-numeric family mask 0xE073FF.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_TINYINT, sizeof(uint));
        }),
        new("get_info_convert_varbinary", 4, "flex", "portable", context =>
        {
            // Binary source mask 0x40C00.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_VARBINARY, sizeof(uint));
        }),
        new("get_info_convert_varchar", 4, "flex", "portable", context =>
        {
            // Character source mask 0xE3F3FF.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_VARCHAR, sizeof(uint));
        }),
        new("get_info_convert_longvarbinary", 4, "flex", "portable", context =>
        {
            // Binary source mask 0x40C00.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_LONGVARBINARY, sizeof(uint));
        }),
        new("get_info_convert_wchar", 4, "flex", "portable", context =>
        {
            // Character source mask 0xE3F3FF (the ODBC 3.0 header InfoType).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_WCHAR, sizeof(uint));
        }),
        new("get_info_convert_interval_day_time", 4, "flex", "portable", context =>
        {
            // Interval source: its own interval target only, 0x100000.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_INTERVAL_DAY_TIME, sizeof(uint));
        }),
        new("get_info_convert_interval_year_month", 4, "flex", "portable", context =>
        {
            // Interval source: its own interval target only, 0x80000.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_INTERVAL_YEAR_MONTH, sizeof(uint));
        }),
        new("get_info_convert_wlongvarchar", 4, "flex", "portable", context =>
        {
            // Character source mask 0xE3F3FF (the ODBC 3.0 header InfoType).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_WLONGVARCHAR, sizeof(uint));
        }),
        new("get_info_convert_wvarchar", 4, "flex", "portable", context =>
        {
            // Character source mask 0xE3F3FF (the ODBC 3.0 header InfoType).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_WVARCHAR, sizeof(uint));
        }),
        new("get_info_convert_guid", 4, "flex", "portable", context =>
        {
            // GUID source: character targets and SQL_CVT_GUID,
            // 0x1E00301 (31457793).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CONVERT_GUID, sizeof(uint));
        }),
        new("get_info_string_functions", 4, "flex", "portable", context =>
        {
            // SQLUINTEGER bitmask. Host reports the ANSI-sidecar subset
            // SQL_FN_STR_CONCAT | LENGTH | LCASE | SUBSTRING | UCASE (6225).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_STRING_FUNCTIONS, sizeof(uint));
        }),
        new("get_info_numeric_functions", 4, "flex", "portable", context =>
        {
            // SQLUINTEGER bitmask. Host reports ABS|CEILING|FLOOR|MOD|SIGN|
            // ROUND (4200993).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_NUMERIC_FUNCTIONS, sizeof(uint));
        }),
        new("get_info_timedate_functions", 4, "flex", "portable", context =>
        {
            // SQLUINTEGER bitmask. Host reports the CURRENT_* functions,
            // EXTRACT, the field functions, and TIMESTAMPADD/DIFF (1998116).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_TIMEDATE_FUNCTIONS, sizeof(uint));
        }),
        new("get_info_system_functions", 4, "flex", "portable", context =>
        {
            // SQLUINTEGER bitmask. Host reports SQL_FN_SYS_IFNULL (4) only.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_SYSTEM_FUNCTIONS, sizeof(uint));
        }),
        new("get_info_timedate_add_intervals", 4, "flex", "portable", context =>
        {
            // SQLUINTEGER bitmask. Host reports the six SQL-92 fields
            // YEAR|MONTH|DAY|HOUR|MINUTE|SECOND (350).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_TIMEDATE_ADD_INTERVALS, sizeof(uint));
        }),
        new("get_info_timedate_diff_intervals", 4, "flex", "portable", context =>
        {
            // SQLUINTEGER bitmask. Host reports 350 (the same six fields).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_TIMEDATE_DIFF_INTERVALS, sizeof(uint));
        }),
        new("get_info_order_by_columns_in_select", 4, "flex", "portable", context =>
        {
            // Y/N character. Host reports "N" (a standard engine need not
            // restrict ORDER BY to the select list).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_ORDER_BY_COLUMNS_IN_SELECT, 256);
        }),
        new("get_info_sql_conformance", 4, "flex", "portable", context =>
        {
            // Plain SQLUINTEGER. Host reports SQL_SC_SQL92_ENTRY (1).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_SQL_CONFORMANCE, sizeof(uint));
        }),
        new("get_info_odbc_interface_conformance", 4, "flex", "portable", context =>
        {
            // Plain SQLUINTEGER. Host reports SQL_OIC_CORE (1).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_ODBC_INTERFACE_CONFORMANCE, sizeof(uint));
        }),
        new("get_info_catalog_name", 4, "flex", "portable", context =>
        {
            // Y/N character. Host reports "Y".
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CATALOG_NAME, 256);
        }),
        new("get_info_catalog_name_separator", 4, "flex", "portable", context =>
        {
            // Other character. Host reports ".".
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CATALOG_NAME_SEPARATOR, 256);
        }),
        new("get_info_catalog_location", 4, "flex", "portable", context =>
        {
            // SQLUSMALLINT. SQL_CL_START is a value of SQL_CATALOG_LOCATION,
            // not an InfoType; the host reports SQL_CL_START (1).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CATALOG_LOCATION, sizeof(ushort));
        }),
        new("get_info_catalog_usage", 4, "flex", "portable", context =>
        {
            // SQLUINTEGER bitmask. Host reports DML and TABLE_DEFINITION
            // usage (5); procedure, index, and privilege usage are unproven.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CATALOG_USAGE, sizeof(uint));
        }),
        new("get_info_schema_usage", 4, "flex", "portable", context =>
        {
            // SQLUINTEGER bitmask. Host reports DML and TABLE_DEFINITION
            // usage (5); procedure, index, and privilege usage are unproven.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_SCHEMA_USAGE, sizeof(uint));
        }),
        new("get_info_max_catalog_name_len", 4, "flex", "portable", context =>
        {
            // SQLUSMALLINT. Host reports 128.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_MAX_CATALOG_NAME_LEN, sizeof(ushort));
        }),
        new("get_info_max_schema_name_len", 4, "flex", "portable", context =>
        {
            // SQLUSMALLINT. Host reports 128.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_MAX_SCHEMA_NAME_LEN, sizeof(ushort));
        }),
        new("get_info_max_table_name_len", 4, "flex", "portable", context =>
        {
            // SQLUSMALLINT. Host reports 128.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_MAX_TABLE_NAME_LEN, sizeof(ushort));
        }),
        new("get_info_max_column_name_len", 4, "flex", "portable", context =>
        {
            // SQLUSMALLINT. Host reports 128.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_MAX_COLUMN_NAME_LEN, sizeof(ushort));
        }),
        new("get_info_catalog_term", 4, "flex", "portable", context =>
        {
            // Other character. Host reports "catalog".
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CATALOG_TERM, 256);
        }),
        new("get_info_schema_term", 4, "flex", "portable", context =>
        {
            // Other character. Host reports "schema".
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_SCHEMA_TERM, 256);
        }),
        new("get_info_table_term", 4, "flex", "portable", context =>
        {
            // Other character. Host reports "table".
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_TABLE_TERM, 256);
        }),
        new("get_info_txn_capable", 4, "flex", "portable", context =>
        {
            // SQLUSMALLINT per the reference (InfoType 46). The host reports
            // SQL_TC_NONE (0) today and forwards the sidecar value after ADR
            // 0027 Slice 1; the captured value is recorded but not asserted.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(
                dbc,
                Odbc.SQL_TXN_CAPABLE,
                sizeof(ushort),
                infoTypeName: "SQL_TXN_CAPABLE");
        }),
    ];
}
