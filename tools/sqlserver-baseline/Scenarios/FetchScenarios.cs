namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // A well-formed select against an existing table that matches no rows, so
    // the result set is created but empty and the first fetch is past the end.
    private const string SelectNoCustomers =
        "select customer_id from customers where 1 = 0";

    internal static IReadOnlyList<ScenarioDefinition> Fetch { get; } =
    [
        new("fetch_until_end", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            for (int index = 1; index <= 20; index++)
            {
                short rc = context.Fetch(stmt, $"fetch_{index}");
                if (rc != Odbc.SQL_SUCCESS && rc != Odbc.SQL_SUCCESS_WITH_INFO)
                {
                    break;
                }
            }
        }),
        new("fetch_before_execute", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomerIds);
            context.Fetch(stmt);
        }),
        new("get_data_by_column", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return"]);
        }),
        new("get_data_truncation", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 3);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return"]);
        }),
        new("close_cursor_then_fetch", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.CloseCursor(stmt, ["return"]);
            context.Fetch(stmt);
        }),
        new("fetch_before_exec_direct", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Fetch(stmt);
        }),
        new("fetch_empty_result_set", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNoCustomers);
            context.Fetch(stmt);
        }),
        new("get_data_before_fetch", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64);
        }),
        new("get_data_null_value", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNullableValue);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("get_data_invalid_column", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetData(stmt, 0, Odbc.SQL_C_CHAR, 64);
            context.GetData(stmt, 2, Odbc.SQL_C_CHAR, 64);
        }),
        new("get_data_no_data_after_read", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64);
        }),
        new("get_data_buffer_length_zero", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 0);
        }),
        new("get_data_integer_targets", 2, "flex", "portable", context =>
        {
            // INTEGER -> the integer family, wide text, and a zero-length
            // character buffer. A complete SQLGetData consumes the column, so
            // each conversion closes the cursor and re-reads the first row.
            // The fixed targets author BufferLength 0 to prove the driver
            // ignores it; the last call pins the 22003 whole-part rule for
            // numeric-to-character conversion (contrast with
            // get_data_buffer_length_zero, a character source).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_SLONG, 0, ["return", "result"]);
            // SQLExecDirect with an open cursor is 24000; close it to read
            // the same first row again.
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_WCHAR, 64, ["return"]);
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 0, ["return", "sql_state"]);
        }),
        new("get_data_decimal_targets", 2, "flex", "portable", context =>
        {
            // DECIMAL(10,2) -> character, double, and signed 32-bit integer.
            // 5000.00 (the first credit_limit) is exact in every target.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCreditLimits);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, SelectCreditLimits);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_DOUBLE, 0, ["return", "result"]);
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, SelectCreditLimits);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_SLONG, 0, ["return", "result"]);
        }),
        new("get_data_double_targets", 2, "flex", "portable", context =>
        {
            // DOUBLE (SQL Server FLOAT) -> double, character, a one-byte
            // character buffer, and signed 32-bit integer. 4.5 (the first
            // rating) loses its fraction (01S07) as an integer and loses the
            // whole digit as a one-byte string (22003).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectRatings);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_DOUBLE, 0, ["return", "result"]);
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, SelectRatings);
            context.Fetch(stmt);
            // The SQL Server text format for approximate numerics is not the
            // shortest round-trip form (see docs/deferred.md); record it but
            // match only the return.
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return"]);
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, SelectRatings);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 1, ["return", "sql_state"]);
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, SelectRatings);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_SLONG, 0, ["return", "sql_state", "result"]);
        }),
        new("get_data_bit_targets", 2, "flex", "portable", context =>
        {
            // BIT -> SQL_C_BIT and character ("1" per the SQL-to-C Bit page).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectActive);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_BIT, 0, ["return", "result"]);
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, SelectActive);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 2, ["return", "result"]);
        }),
        new("get_data_varchar_to_wchar", 2, "flex", "portable", context =>
        {
            // VARCHAR(2) "US" -> wide character. The result is recorded but
            // only the return is matched: the WCHAR indicator's units are
            // driver-specific (docs/deferred.md).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCountry);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_WCHAR, 64, ["return"]);
        }),
        new("get_data_wvarchar_wchar_truncation", 2, "flex", "portable", context =>
        {
            // WVARCHAR(64) "Alice" -> wide character with a 4-byte buffer:
            // one SQLWCHAR plus the terminator, so 01004.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_WCHAR, 4, ["return", "sql_state"]);
        }),
        new("get_data_timestamp_targets", 2, "flex", "portable", context =>
        {
            // TIMESTAMP -> canonical ODBC character text, the timestamp and
            // date structs, and an undefined numeric conversion (07006). The
            // first created_at is 2023-01-15 10:30:00; the date conversion
            // truncates the nonzero time (01S07).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCreatedAt);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, SelectCreatedAt);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_TYPE_TIMESTAMP, 0, ["return", "result"]);
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, SelectCreatedAt);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_TYPE_DATE, 0, ["return", "sql_state", "result"]);
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, SelectCreatedAt);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_SLONG, 0, ["return", "sql_state"]);
        }),
        new("get_data_null_targets", 2, "flex", "portable", context =>
        {
            // NULL -> fixed integer and wide character targets both set the
            // SQL_NULL_DATA indicator.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNullableValue);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_SLONG, 0, ["return", "result"]);
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, SelectNullableValue);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_WCHAR, 64, ["return", "result"]);
        }),
        new("get_data_null_repeated", 2, "flex", "portable", context =>
        {
            // Read a NULL cell twice without repositioning. The reference says
            // the second call is SQL_NO_DATA once the column is consumed; the
            // capture records whichever the SQL Server driver does.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNullableValue);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_SLONG, 0, ["return", "result"]);
            context.GetData(stmt, 1, Odbc.SQL_C_SLONG, 0, ["return"]);
        }),
        new("get_data_null_indicator", 2, "flex", "portable", context =>
        {
            // A NULL data value with a null StrLen_or_IndPtr: the reference's
            // step 2 says SQL_ERROR/22002 (not a Driver-Manager SQLSTATE). The
            // valid character buffer proves only the indicator is missing.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNullableValue);
            context.Fetch(stmt);
            context.GetData(
                stmt,
                1,
                Odbc.SQL_C_CHAR,
                64,
                ["return", "sql_state"],
                nullIndicator: true);
        }),
        new("get_data_null_target", 2, "flex", "dm", context =>
        {
            // TargetValuePtr cannot be NULL. HY009 is a Driver-Manager
            // SQLSTATE, so the DM screens this call before the driver; it is
            // reference-only and never replayed. BufferLength 64.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNullableValue);
            context.Fetch(stmt);
            context.GetData(
                stmt,
                1,
                Odbc.SQL_C_CHAR,
                64,
                ["return", "sql_state"],
                nullTarget: true);
        }),
        new("get_data_null_target_zero_length", 2, "flex", "dm", context =>
        {
            // The reference's HY009 rule has no BufferLength exception:
            // BufferLength 0 is legal for a non-null target (HY090 covers only
            // negative lengths), but a null target is still HY009. The DM
            // screens it, so this is reference-only like get_data_null_target.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNullableValue);
            context.Fetch(stmt);
            context.GetData(
                stmt,
                1,
                Odbc.SQL_C_CHAR,
                0,
                ["return", "sql_state"],
                nullTarget: true);
        }),
        // Phase 9: scrollable cursors (ADR 0010). SQLFetchScroll and
        // SQLExtendedFetch are not exported yet, so these scenarios are
        // captured against SQL Server and replayed once the entrypoints land.
        // The static-cursor scenarios set SQL_ATTR_CURSOR_TYPE before execute;
        // SQL Server advertises a static server cursor, and the ADR's static
        // cursor is the only scrollable type flex supports.
        new("fetch_scroll_next_forward_only", 9, "flex", "portable", context =>
        {
            // A forward-only cursor accepts SQL_FETCH_NEXT, equivalent to
            // SQLFetch (reference "Positioning the Cursor"). The bound id pins
            // the first row (1).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
        }),
        new("fetch_scroll_prior_forward_only", 9, "flex", "portable", context =>
        {
            // Every non-NEXT orientation on a forward-only cursor is HY106.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(
                stmt,
                Odbc.SQL_FETCH_PRIOR,
                0,
                match: ["return", "sql_state"]);
        }),
        new("fetch_scroll_static_next", 9, "flex", "portable", context =>
        {
            // A static cursor scrolls; NEXT returns the first rowset. The bound
            // id pins the first row (1).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
        }),
        new("fetch_scroll_static_prior", 9, "flex", "portable", context =>
        {
            // After the first rowset, PRIOR moves before the start (NO_DATA).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_PRIOR, 0);
        }),
        new("fetch_scroll_static_absolute_zero", 9, "flex", "portable", context =>
        {
            // SQL_FETCH_ABSOLUTE 0 positions before the start: NO_DATA.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_ABSOLUTE, 0);
        }),
        new("fetch_scroll_static_absolute", 9, "flex", "portable", context =>
        {
            // ABSOLUTE 3 positions at row 3; ABSOLUTE past the last row is
            // after end (NO_DATA). The bound id pins row 3.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_ABSOLUTE, 3, match: ["return", "result"]);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_ABSOLUTE, 99);
        }),
        new("fetch_scroll_static_absolute_negative", 9, "flex", "portable", context =>
        {
            // ABSOLUTE -2 is the second row from the end: row 5 of six. The
            // bound id pins row 5.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_ABSOLUTE, -2, match: ["return", "result"]);
        }),
        new("fetch_scroll_static_relative", 9, "flex", "portable", context =>
        {
            // RELATIVE is from the current rowset start: NEXT (row 1),
            // RELATIVE 2 (row 3), RELATIVE -2 (row 1). The bound id pins each
            // row.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_RELATIVE, 2, match: ["return", "result"]);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_RELATIVE, -2, match: ["return", "result"]);
        }),
        new("fetch_scroll_static_relative_overlap", 9, "flex", "portable", context =>
        {
            // Rowset size 2, current start 2, RELATIVE -2 underflows the start
            // by the rowset size, so the rowset overlaps row 1: 01S06. The
            // bound ids pin rows 1-2.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_ARRAY_SIZE, 2);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_ABSOLUTE, 2);
            context.FetchScroll(
                stmt,
                Odbc.SQL_FETCH_RELATIVE,
                -2,
                match: ["return", "sql_state", "result"]);
        }),
        new("fetch_scroll_static_prior_overlap", 9, "flex", "portable", context =>
        {
            // Rowset size 2, current start 2: PRIOR overlaps the start and
            // returns row 1 with 01S06. The bound ids pin rows 1-2.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_ARRAY_SIZE, 2);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_ABSOLUTE, 2);
            context.FetchScroll(
                stmt,
                Odbc.SQL_FETCH_PRIOR,
                0,
                match: ["return", "sql_state", "result"]);
        }),
        new("fetch_scroll_static_first", 9, "flex", "portable", context =>
        {
            // FIRST always positions at row 1, whatever the current position.
            // The bound id pins row 4 then row 1.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_ABSOLUTE, 4, match: ["return", "result"]);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_FIRST, 0, match: ["return", "result"]);
        }),
        new("fetch_scroll_static_last", 9, "flex", "portable", context =>
        {
            // LAST returns the last complete rowset: rowset 2 of six rows
            // starts at row 5. The bound ids pin rows 5-6.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_ARRAY_SIZE, 2);
            context.SetStmtAttrRowStatusPtr(stmt);
            context.SetStmtAttrRowsFetchedPtr(stmt);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(
                stmt,
                Odbc.SQL_FETCH_LAST,
                0,
                match: ["return", "result"]);
        }),
        new("fetch_scroll_static_bookmark_off", 9, "flex", "portable", context =>
        {
            // SQL_FETCH_BOOKMARK with SQL_ATTR_USE_BOOKMARKS = SQL_UB_OFF is
            // HY106 even on a static cursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(
                stmt,
                Odbc.SQL_FETCH_BOOKMARK,
                0,
                match: ["return", "sql_state"]);
        }),
        new("fetch_scroll_static_resume", 9, "flex", "portable", context =>
        {
            // SQL_FETCH_RESUME is an ODBC 2.x orientation this driver does not
            // implement: HY106.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(
                stmt,
                Odbc.SQL_FETCH_RESUME,
                0,
                match: ["return", "sql_state"]);
        }),
        new("fetch_scroll_static_unknown_orientation", 9, "flex", "portable", context =>
        {
            // Any orientation outside the defined set is HY106.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, 99, 0, match: ["return", "sql_state"]);
        }),
        new("fetch_scroll_before_execute", 9, "flex", "portable", context =>
        {
            // No cursor: a statement that was never executed is HY010.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "sql_state"]);
        }),
        new("fetch_scroll_executed_no_result", 9, "flex", "portable", context =>
        {
            // An executed statement with no result set is 24000.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, "set nocount on");
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "sql_state"]);
        }),
        new("fetch_scroll_absolute_non_scrollable", 9, "flex", "portable", context =>
        {
            // A non-scrollable cursor rejects every non-NEXT orientation.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_CURSOR_SCROLLABLE,
                Odbc.SQL_NONSCROLLABLE);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(
                stmt,
                Odbc.SQL_FETCH_ABSOLUTE,
                1,
                match: ["return", "sql_state"]);
        }),
        new("fetch_scroll_mix_fetch_and_scroll", 9, "flex", "portable", context =>
        {
            // SQLFetch and SQLFetchScroll may be mixed on one cursor: SQLFetch
            // is SQL_FETCH_NEXT for a rowset of 1. The bound id pins rows 1, 2,
            // and 3.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt, match: ["return", "result"]);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("fetch_scroll_row_number", 9, "flex", "portable", context =>
        {
            // After a fetch, SQL_ATTR_ROW_NUMBER is the first row of the new
            // rowset: 1 for the first rowset, 3 after RELATIVE 2. The bound ids
            // pin rows 1-2 then 3-4.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_ARRAY_SIZE, 2);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_NUMBER);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_RELATIVE, 2, match: ["return", "result"]);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_NUMBER);
        }),
        new("fetch_scroll_get_data_forward_only_rowset_two", 9, "flex", "portable", context =>
        {
            // SQLGetData on a block rowset of a forward-only cursor is HY109
            // (SQL_GD_BLOCK is not advertised).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_ARRAY_SIZE, 2);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_SLONG, 0, ["return", "sql_state"]);
        }),
        new("fetch_scroll_get_data_scrollable_rowset_two", 9, "flex", "portable", context =>
        {
            // SQLGetData on a scrollable block rowset is HYC00 (SQL_GD_BLOCK
            // stays unadvertised).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_ARRAY_SIZE, 2);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0);
            context.GetData(stmt, 1, Odbc.SQL_C_SLONG, 0, ["return", "sql_state"]);
        }),
        new("fetch_scroll_row_array_partial", 9, "flex", "portable", context =>
        {
            // Six rows with a rowset size of four: the second fetch is a
            // partial rowset of two rows and two SQL_ROW_NOROW entries. The
            // bound ids pin rows 1-4 then 5-6.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_ARRAY_SIZE, 4);
            context.SetStmtAttrRowStatusPtr(stmt);
            context.SetStmtAttrRowsFetchedPtr(stmt);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
        }),
        new("fetch_scroll_rows_fetched_zero_no_data", 9, "flex", "portable", context =>
        {
            // Rowset 2 over six rows: three full rowsets, then NO_DATA with
            // zero rows fetched.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_ARRAY_SIZE, 2);
            context.SetStmtAttrRowsFetchedPtr(stmt);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
        }),
        new("fetch_scroll_row_bind_type", 9, "flex", "portable", context =>
        {
            // Column-wise is SQL_BIND_BY_COLUMN (0); a row-wise stride is a
            // positive structure length. Both round-trip.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_BIND_TYPE);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_BIND_TYPE, Odbc.SQL_BIND_BY_COLUMN);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_BIND_TYPE);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_BIND_TYPE, 64);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_BIND_TYPE);
        }),
        new("fetch_scroll_row_bind_offset", 9, "flex", "portable", context =>
        {
            // In row-wise mode a non-null bind offset is added to the bound
            // data pointer: the driver writes customer_id 1 at buffer + 4.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_BIND_TYPE, 32);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.SetStmtAttrBindOffsetPtr(stmt, 4);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
        }),
        new("set_cursor_type_static", 9, "flex", "portable", context =>
        {
            // A static cursor is the only scrollable type this driver supports.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE);
        }),
        new("set_cursor_type_keyset", 9, "flex", "portable", context =>
        {
            // Keyset-driven is not implemented; the driver substitutes static
            // with 01S02 when the sidecar supports it.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_CURSOR_TYPE,
                Odbc.SQL_CURSOR_KEYSET_DRIVEN,
                ["return", "sql_state"]);
        }),
        new("set_cursor_type_dynamic", 9, "flex", "portable", context =>
        {
            // Dynamic is not implemented; the driver substitutes static with
            // 01S02 when the sidecar supports it.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_CURSOR_TYPE,
                Odbc.SQL_CURSOR_DYNAMIC,
                ["return", "sql_state"]);
        }),
        new("set_cursor_type_invalid", 9, "flex", "portable", context =>
        {
            // A value outside the defined cursor types is HY024.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, 99, ["return", "sql_state"]);
        }),
        new("set_cursor_scrollable_consistency", 9, "flex", "portable", context =>
        {
            // SCROLLABLE implies a scrollable cursor type; NONSCROLLABLE
            // implies forward-only (reference "Cursor Characteristics and
            // Cursor Type"). Which scrollable type the driver picks is its own
            // choice, so only the read succeeds here; the value is in the spec.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_SCROLLABLE, Odbc.SQL_SCROLLABLE);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, ["return"]);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_SCROLLABLE, Odbc.SQL_NONSCROLLABLE);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, ["return"]);
        }),
        new("set_cursor_sensitivity_insensitive", 9, "flex", "portable", context =>
        {
            // INSENSITIVE implies the static type and read-only concurrency.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_CURSOR_SENSITIVITY,
                Odbc.SQL_SENSITIVITY_INSENSITIVE_VALUE);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_CONCURRENCY);
        }),
        new("set_cursor_sensitivity_sensitive", 9, "flex", "portable", context =>
        {
            // Sensitive cursors are not implemented: HYC00.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_CURSOR_SENSITIVITY,
                Odbc.SQL_SENSITIVITY_SENSITIVE_VALUE,
                ["return", "sql_state"]);
        }),
        new("set_concurrency_read_only", 9, "flex", "portable", context =>
        {
            // Read-only concurrency implies the insensitive (static) cursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CONCURRENCY, Odbc.SQL_CONCUR_READ_ONLY);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_SENSITIVITY);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_CONCURRENCY);
        }),
        new("set_concurrency_values", 9, "flex", "portable", context =>
        {
            // Updatable concurrency is substituted with read-only: 01S02.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_CONCURRENCY,
                Odbc.SQL_CONCUR_VALUES,
                ["return", "sql_state"]);
        }),
        new("set_concurrency_lock", 9, "flex", "portable", context =>
        {
            // Locking concurrency is substituted with read-only: 01S02.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_CONCURRENCY,
                Odbc.SQL_CONCUR_LOCK,
                ["return", "sql_state"]);
        }),
        new("set_keyset_size_positive", 9, "flex", "portable", context =>
        {
            // No keyset exists, so a positive size is substituted with 0 and
            // 01S02. The read-back pins the effective size (0).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_KEYSET_SIZE,
                5,
                ["return", "sql_state"]);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_KEYSET_SIZE);
        }),
        new("set_keyset_size_zero", 9, "flex", "portable", context =>
        {
            // Keyset size 0 is the only accepted value. The read-back pins it.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_KEYSET_SIZE, 0);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_KEYSET_SIZE);
        }),
        new("set_use_bookmarks_on", 9, "flex", "portable", context =>
        {
            // Decision 12: SQL_UB_VARIABLE (a defined on value) is accepted and
            // read back; the 8-byte variable bookmark.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_USE_BOOKMARKS,
                Odbc.SQL_UB_VARIABLE,
                ["return", "sql_state"]);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS);
        }),
        new("set_use_bookmarks_invalid", 9, "flex", "portable", context =>
        {
            // An undefined bookmark value is HY024.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_USE_BOOKMARKS,
                99,
                ["return", "sql_state"]);
        }),
        new("set_cursor_attr_state_gates", 9, "flex", "portable", context =>
        {
            // On an open cursor, cursor type, concurrency, and bookmarks are
            // 24000 (reference SQLSetStmtAttr diagnostics).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_CURSOR_TYPE,
                Odbc.SQL_CURSOR_STATIC,
                ["return", "sql_state"]);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_CONCURRENCY,
                Odbc.SQL_CONCUR_READ_ONLY,
                ["return", "sql_state"]);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_USE_BOOKMARKS,
                Odbc.SQL_UB_OFF,
                ["return", "sql_state"]);
        }),
        new("set_cursor_type_prepared", 9, "flex", "portable", context =>
        {
            // On a prepared statement, the cursor-shaping attributes are
            // HY011 (checked before the value).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomerIds);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_CURSOR_TYPE,
                Odbc.SQL_CURSOR_STATIC,
                ["return", "sql_state"]);
        }),
        new("get_cursor_attrs_defaults", 9, "flex", "portable", context =>
        {
            // The cursor and rowset attribute defaults: forward-only,
            // non-scrollable, unspecified sensitivity, read-only, rowset 1,
            // column-wise, unlimited rows, bookmarks off, keyset size 0.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_SCROLLABLE);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_SENSITIVITY);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_CONCURRENCY);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_ARRAY_SIZE);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_BIND_TYPE);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_MAX_ROWS);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_KEYSET_SIZE);
        }),
        new("rows_size_alias", 9, "flex", "portable", context =>
        {
            // SQL_ROWSET_SIZE and SQL_ATTR_ROW_ARRAY_SIZE address the same ARD
            // header (ADR 0010 decision 7). The read-back value is driver-
            // defined (SQLSRV32 keeps the two separate), so only the calls'
            // success is asserted; the alias values are in the spec.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ROWSET_SIZE, 2);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_ARRAY_SIZE, ["return"]);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_ARRAY_SIZE, 3);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ROWSET_SIZE, ["return"]);
        }),
        new("get_info_scroll_options_and_limits", 9, "flex", "portable", context =>
        {
            // SQL_SCROLL_OPTIONS, SQL_SCROLL_CONCURRENCY, SQL_FETCH_DIRECTION,
            // SQL_STATIC_SENSITIVITY, and SQL_ROW_UPDATES (ADR 0010 section 8).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_SCROLL_OPTIONS, sizeof(uint));
            context.GetInfo(dbc, Odbc.SQL_SCROLL_CONCURRENCY, sizeof(uint));
            context.GetInfo(dbc, Odbc.SQL_FETCH_DIRECTION, sizeof(uint));
            context.GetInfo(dbc, Odbc.SQL_STATIC_SENSITIVITY, sizeof(uint));
            context.GetInfo(dbc, Odbc.SQL_ROW_UPDATES, 256);
        }),
        new("get_info_cursor_attributes_forward_static", 9, "flex", "portable", context =>
        {
            // The forward-only and static cursor attribute bitmasks.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1, sizeof(uint));
            context.GetInfo(dbc, Odbc.SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2, sizeof(uint));
            context.GetInfo(dbc, Odbc.SQL_STATIC_CURSOR_ATTRIBUTES1, sizeof(uint));
            context.GetInfo(dbc, Odbc.SQL_STATIC_CURSOR_ATTRIBUTES2, sizeof(uint));
        }),
        new("get_info_cursor_attributes_keyset_dynamic", 9, "flex", "portable", context =>
        {
            // Unsupported cursor types report 0L, not HYC00 (reference's
            // inapplicable-information fallback).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_KEYSET_CURSOR_ATTRIBUTES1, sizeof(uint));
            context.GetInfo(dbc, Odbc.SQL_KEYSET_CURSOR_ATTRIBUTES2, sizeof(uint));
            context.GetInfo(dbc, Odbc.SQL_DYNAMIC_CURSOR_ATTRIBUTES1, sizeof(uint));
            context.GetInfo(dbc, Odbc.SQL_DYNAMIC_CURSOR_ATTRIBUTES2, sizeof(uint));
        }),
        new("get_info_cursor_behavior", 9, "flex", "portable", context =>
        {
            // Commit and rollback preserve cursors: SQL_CB_PRESERVE.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_CURSOR_COMMIT_BEHAVIOR, sizeof(ushort));
            context.GetInfo(dbc, Odbc.SQL_CURSOR_ROLLBACK_BEHAVIOR, sizeof(ushort));
        }),
        new("extended_fetch_next", 9, "flex", "portable", context =>
        {
            // SQLExtendedFetch reads the ODBC 2.x SQL_ROWSET_SIZE and writes
            // the call's own row count and status array.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ROWSET_SIZE, 2);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.ExtendedFetch(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
        }),
        new("extended_fetch_ard_array_size", 9, "flex", "portable", context =>
        {
            // The 3.x SQL_ATTR_ROW_ARRAY_SIZE also sizes the SQLExtendedFetch
            // rowset (same ARD header).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_ARRAY_SIZE, 2);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.ExtendedFetch(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
        }),
        new("extended_fetch_partial_rowset", 9, "flex", "portable", context =>
        {
            // Rowset 4 over six rows: the second call returns two rows and two
            // SQL_ROW_NOROW statuses.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ROWSET_SIZE, 4);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.ExtendedFetch(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
            context.ExtendedFetch(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
        }),
        new("extended_fetch_stmt_buffers_not_written", 9, "flex", "portable", context =>
        {
            // SQLExtendedFetch writes only its own RowCountPtr/RowStatusArray;
            // the statement's SQL_ATTR_ROWS_FETCHED_PTR and
            // SQL_ATTR_ROW_STATUS_PTR stay untouched (zeroed here).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ROWSET_SIZE, 2);
            context.SetStmtAttrRowsFetchedPtr(stmt);
            context.SetStmtAttrRowStatusPtr(stmt);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.ExtendedFetch(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
        }),
        new("extended_fetch_bind_offset_ignored", 9, "flex", "portable", context =>
        {
            // SQLExtendedFetch ignores SQL_ATTR_ROW_BIND_OFFSET_PTR even in
            // row-wise mode: with an offset of 4, customer_id 1 still lands at
            // the bound pointer, not at the pointer plus 4.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ROWSET_SIZE, 1);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_BIND_TYPE, 32);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 32);
            context.SetStmtAttrBindOffsetPtr(stmt, 4);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.ExtendedFetch(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
        }),
        new("extended_fetch_orientation_errors", 9, "flex", "portable", context =>
        {
            // BOOKMARK with bookmarks off, RESUME, and an undefined
            // orientation are all HY106 for SQLExtendedFetch.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.ExtendedFetch(
                stmt,
                Odbc.SQL_FETCH_BOOKMARK,
                0,
                match: ["return", "sql_state"]);
            context.ExtendedFetch(
                stmt,
                Odbc.SQL_FETCH_RESUME,
                0,
                match: ["return", "sql_state"]);
            context.ExtendedFetch(stmt, 99, 0, match: ["return", "sql_state"]);
        }),
        new("extended_fetch_row_warning_status_success", 9, "flex", "portable", context =>
        {
            // A per-row truncation warning sets the 2.x status to
            // SQL_ROW_SUCCESS (not SUCCESS_WITH_INFO); the first diagnostic
            // record for each row group is 01S01.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ROWSET_SIZE, 2);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 4);
            context.ExecDirect(stmt, SelectNames);
            context.ExtendedFetch(
                stmt,
                Odbc.SQL_FETCH_NEXT,
                0,
                recordBindings: false,
                match: ["return", "sql_state"]);
        }),
        new("extended_fetch_all_rows_error", 9, "flex", "portable", context =>
        {
            // A NULL fetched into a column with no indicator errors every row:
            // 2.x returns SQL_SUCCESS_WITH_INFO, not SQL_ERROR, with 01S01.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ROWSET_SIZE, 2);
            context.BindCol(
                stmt,
                1,
                Odbc.SQL_C_SLONG,
                0,
                nullIndicator: true);
            context.ExecDirect(stmt, SelectNullValues);
            context.ExtendedFetch(
                stmt,
                Odbc.SQL_FETCH_NEXT,
                0,
                recordBindings: false,
                match: ["return", "sql_state", "result"]);
        }),
        new("extended_fetch_mixing", 9, "flex", "portable", context =>
        {
            // SQLExtendedFetch cannot be mixed with SQLFetch/SQLFetchScroll;
            // the mismatch is HY010 until the cursor is closed.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.ExtendedFetch(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "sql_state"]);
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.ExtendedFetch(stmt, Odbc.SQL_FETCH_NEXT, 0);
            context.Fetch(stmt, "fetch_after_extended", ["return", "sql_state"]);
            context.CloseCursor(stmt);
        }),
        new("fetch_executed_no_result", 2, "flex", "portable", context =>
        {
            // An executed statement with no result set is 24000.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, "set nocount on");
            context.Fetch(stmt, match: ["return", "sql_state"]);
        }),
        new("get_data_executed_no_result", 2, "flex", "portable", context =>
        {
            // An executed statement with no result set is 24000.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, "set nocount on");
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "sql_state"]);
        }),
        // Phase 9: SQL_DIAG_CURSOR_ROW_COUNT and its SQLGetInfo availability
        // bits (ADR 0010 section 8). The field's contents are defined only
        // after SQLExecute/SQLExecDirect, so the static cursor reports the
        // exact snapshot count and the forward-only/before-execute/after-close
        // values are driver-defined and captured from SQLSRV32.
        new("diag_cursor_row_count_static_exec_direct", 9, "flex", "portable", context =>
        {
            // A static cursor over the six-row select reports its exact count.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.GetDiagCursorRowCount(Odbc.SQL_HANDLE_STMT, stmt);
        }),
        new("diag_cursor_row_count_static_execute", 9, "flex", "portable", context =>
        {
            // The prepared execute path reports the same static exact count.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.Prepare(stmt, SelectCustomerIds);
            context.Execute(stmt);
            context.GetDiagCursorRowCount(Odbc.SQL_HANDLE_STMT, stmt);
        }),
        new("diag_cursor_row_count_forward_only", 9, "flex", "portable", context =>
        {
            // A forward-only cursor advertises neither CRC bit; the field's
            // value after execute is driver-defined (captured).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.GetDiagCursorRowCount(Odbc.SQL_HANDLE_STMT, stmt);
        }),
        new("diag_cursor_row_count_before_execute", 9, "flex", "portable", context =>
        {
            // Before execute the reference leaves the field's contents
            // undefined; the captured value is driver-defined.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetDiagCursorRowCount(Odbc.SQL_HANDLE_STMT, stmt);
        }),
        new("diag_cursor_row_count_after_close", 9, "flex", "portable", context =>
        {
            // After SQLCloseCursor there is no open cursor; the captured value
            // is driver-defined.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.CloseCursor(stmt);
            context.GetDiagCursorRowCount(Odbc.SQL_HANDLE_STMT, stmt);
        }),
        new("get_info_cursor_attributes2_crc_bits", 9, "flex", "portable", context =>
        {
            // The CRC availability bits in the forward-only and static
            // attributes-2 masks (ADR 0010 section 8). SQLSRV32 sets
            // SQL_CA2_CRC_EXACT on its static cursor and neither bit on
            // forward-only; flex follows the ADR's capability-gated rule.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2, sizeof(uint));
            context.GetInfo(dbc, Odbc.SQL_STATIC_CURSOR_ATTRIBUTES2, sizeof(uint));
        }),
        // Remaining SQL-to-C targets (Phase 2). Each scenario pins one source
        // family against the C targets the reference defines. The new
        // conversions land in the same phase, so their scenarios are pending
        // until then; the spec's replay plan lists every outcome.
        new("get_data_default_targets", 2, "flex", "portable", context =>
        {
            // SQL_C_DEFAULT resolves to the source's default C type: INTEGER ->
            // SLONG, DECIMAL -> CHAR, FLOAT -> DOUBLE, BIT -> BIT, VARCHAR ->
            // CHAR, BINARY -> BINARY, TIMESTAMP -> TIMESTAMP. The result records
            // the resolved target's bytes and indicator.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_DEFAULT, 64, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectCreditLimits);
            context.GetData(stmt, 1, Odbc.SQL_C_DEFAULT, 64, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectRatings);
            context.GetData(stmt, 1, Odbc.SQL_C_DEFAULT, 64, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectActive);
            context.GetData(stmt, 1, Odbc.SQL_C_DEFAULT, 64, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectCountry);
            context.GetData(stmt, 1, Odbc.SQL_C_DEFAULT, 64, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectBinary);
            context.GetData(stmt, 1, Odbc.SQL_C_DEFAULT, 64, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectCreatedAt);
            context.GetData(stmt, 1, Odbc.SQL_C_DEFAULT, 64, ["return", "sql_state", "result"]);
        }),
        new("get_data_default_wvarchar_deviation", 2, "flex", "portable", context =>
        {
            // The reference's default C type for SQL_WVARCHAR is SQL_C_WCHAR;
            // SQLSRV32 returns SQL_C_CHAR (docs/deferred.md). The capture keeps
            // the driver's ANSI bytes, so the host expectation stays pending.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_DEFAULT, 64, ["return", "sql_state", "result"]);
        }),
        new("get_data_default_guid_deviation", 2, "flex", "portable", context =>
        {
            // The reference's default C type for SQL_GUID is SQL_C_GUID;
            // SQLSRV32 returns the 36-character text form (docs/deferred.md).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectGuid);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_DEFAULT, 64, ["return", "sql_state", "result"]);
        }),
        new("get_data_numeric_target", 2, "flex", "portable", context =>
        {
            // DECIMAL -> SQL_C_NUMERIC. The default scale is 0 (reference), so
            // 5000.00 is exact and 2500.50 truncates its fraction (01S07). The
            // precision byte is driver-defined and omitted from the result.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCreditLimits);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_NUMERIC, 0, ["return", "sql_state", "result"]);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_NUMERIC, 0, ["return", "sql_state", "result"]);
        }),
        new("get_data_binary_target", 2, "flex", "portable", context =>
        {
            // BINARY(3) -> SQL_C_BINARY: a full buffer returns all three bytes;
            // a two-byte buffer right-truncates with 01004 and reports the
            // three bytes available.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectBinary);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_BINARY, 8, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectBinary);
            context.GetData(stmt, 1, Odbc.SQL_C_BINARY, 2, ["return", "sql_state", "result"]);
        }),
        new("get_data_binary_to_character", 2, "flex", "portable", context =>
        {
            // BINARY -> ANSI and wide character: the binary bytes render as
            // uppercase hexadecimal text.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectBinary);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 16, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectBinary);
            context.GetData(stmt, 1, Odbc.SQL_C_WCHAR, 16, ["return", "sql_state", "result"]);
        }),
        new("get_data_guid_target", 2, "flex", "portable", context =>
        {
            // GUID -> SQL_C_GUID (16-byte SQLGUID), SQL_C_CHAR (the
            // 36-character text form), and SQL_C_BINARY (the 16 raw bytes).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectGuid);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_GUID, 0, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectGuid);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 40, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectGuid);
            context.GetData(stmt, 1, Odbc.SQL_C_BINARY, 16, ["return", "sql_state", "result"]);
        }),
        new("get_data_interval_targets", 2, "flex", "portable", context =>
        {
            // Every SQL_C_INTERVAL_* target from its matching ODBC interval
            // literal. Each writes a 28-byte SQL_INTERVAL_STRUCT with the
            // interval type, sign, and the parsed leading/trailing fields.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectIntervalAll);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_INTERVAL_YEAR, 0, ["return", "sql_state", "result"]);
            context.GetData(stmt, 2, Odbc.SQL_C_INTERVAL_MONTH, 0, ["return", "sql_state", "result"]);
            context.GetData(stmt, 3, Odbc.SQL_C_INTERVAL_DAY, 0, ["return", "sql_state", "result"]);
            context.GetData(stmt, 4, Odbc.SQL_C_INTERVAL_HOUR, 0, ["return", "sql_state", "result"]);
            context.GetData(stmt, 5, Odbc.SQL_C_INTERVAL_MINUTE, 0, ["return", "sql_state", "result"]);
            context.GetData(stmt, 6, Odbc.SQL_C_INTERVAL_SECOND, 0, ["return", "sql_state", "result"]);
            context.GetData(
                stmt,
                7,
                Odbc.SQL_C_INTERVAL_YEAR_TO_MONTH,
                0,
                ["return", "sql_state", "result"]);
            context.GetData(
                stmt,
                8,
                Odbc.SQL_C_INTERVAL_DAY_TO_HOUR,
                0,
                ["return", "sql_state", "result"]);
            context.GetData(
                stmt,
                9,
                Odbc.SQL_C_INTERVAL_DAY_TO_MINUTE,
                0,
                ["return", "sql_state", "result"]);
            context.GetData(
                stmt,
                10,
                Odbc.SQL_C_INTERVAL_DAY_TO_SECOND,
                0,
                ["return", "sql_state", "result"]);
            context.GetData(
                stmt,
                11,
                Odbc.SQL_C_INTERVAL_HOUR_TO_MINUTE,
                0,
                ["return", "sql_state", "result"]);
            context.GetData(
                stmt,
                12,
                Odbc.SQL_C_INTERVAL_HOUR_TO_SECOND,
                0,
                ["return", "sql_state", "result"]);
            context.GetData(
                stmt,
                13,
                Odbc.SQL_C_INTERVAL_MINUTE_TO_SECOND,
                0,
                ["return", "sql_state", "result"]);
        }),
        new("get_data_interval_overflow", 2, "flex", "portable", context =>
        {
            // A three-digit leading field does not fit the SQLGetData default
            // interval leading precision (2). The source is character text, so
            // the reference's 22018 clause applies (an invalid literal of the
            // bound C type); 22015 covers an exact-numeric or interval source.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectIntervalOverflow);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_INTERVAL_YEAR, 0, ["return", "sql_state"]);
        }),
        new("get_data_interval_invalid", 2, "flex", "portable", context =>
        {
            // Text that is not a valid interval literal for the C target: 22018.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectIntervalInvalid);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_INTERVAL_YEAR, 0, ["return", "sql_state"]);
        }),
        new("get_data_char_to_numeric", 2, "flex", "portable", context =>
        {
            // '1234.56' -> DOUBLE is exact; -> SLONG truncates the fraction
            // (01S07); -> STINYINT loses the whole part (22003).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNumericText);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_DOUBLE, 0, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectNumericText);
            context.GetData(stmt, 1, Odbc.SQL_C_SLONG, 0, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectNumericText);
            context.GetData(stmt, 1, Odbc.SQL_C_STINYINT, 0, ["return", "sql_state"]);
        }),
        new("get_data_char_to_numeric_invalid", 2, "flex", "portable", context =>
        {
            // '12x' is not a valid numeric literal: 22018.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectInvalidNumericText);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_SLONG, 0, ["return", "sql_state"]);
        }),
        new("get_data_char_to_temporal", 2, "flex", "portable", context =>
        {
            // Character date/time/timestamp text parses into the matching C
            // structure; a timestamp read as a date truncates the time (01S07).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDateText);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_TYPE_DATE, 0, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectTimeText);
            context.GetData(stmt, 1, Odbc.SQL_C_TYPE_TIME, 0, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectTimestampText);
            context.GetData(stmt, 1, Odbc.SQL_C_TYPE_TIMESTAMP, 0, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectTimestampText);
            context.GetData(stmt, 1, Odbc.SQL_C_TYPE_DATE, 0, ["return", "sql_state", "result"]);
        }),
        new("get_data_char_to_temporal_invalid", 2, "flex", "portable", context =>
        {
            // '2023-13-45' is not a valid timestamp: 22007.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectInvalidTemporalText);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_TYPE_TIMESTAMP, 0, ["return", "sql_state"]);
        }),
        new("get_data_null_new_targets", 2, "flex", "portable", context =>
        {
            // A NULL cell sets SQL_NULL_DATA for every new target before any
            // conversion, including the deferred targets.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNullableValue);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_BINARY, 8, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectNullableValue);
            context.GetData(stmt, 1, Odbc.SQL_C_NUMERIC, 0, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectNullableValue);
            context.GetData(stmt, 1, Odbc.SQL_C_GUID, 0, ["return", "sql_state", "result"]);
            Reposition(context, stmt, SelectNullableValue);
            context.GetData(stmt, 1, Odbc.SQL_C_INTERVAL_YEAR, 0, ["return", "sql_state", "result"]);
        }),
        new("get_data_read_state_fixed", 2, "flex", "portable", context =>
        {
            // A fixed target consumes the column: a second read with a
            // different fixed target is SQL_NO_DATA.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_SLONG, 0, ["return", "sql_state", "result"]);
            context.GetData(stmt, 1, Odbc.SQL_C_DOUBLE, 0, ["return", "sql_state"]);
        }),
        new("get_data_read_state_column_switch", 2, "flex", "portable", context =>
        {
            // Switching columns resets the read: after reading column 2, a new
            // read of column 1 starts from the beginning (reference Comments).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_SLONG, 0, ["return", "result"]);
            context.GetData(stmt, 2, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "sql_state", "result"]);
        }),
        new("get_data_read_state_character_targets", 2, "flex", "portable", context =>
        {
            // A character part read followed by a different character target:
            // SQLSRV32 continues the part ("ice"); the host restarts per
            // (column, target). Recorded as a capture deviation and pending
            // (docs/deferred.md).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 4, ["return", "sql_state", "result"]);
            context.GetData(stmt, 1, Odbc.SQL_C_WCHAR, 64, ["return", "sql_state", "result"]);
        }),
        new("get_data_unknown_target", 2, "flex", "dm", context =>
        {
            // 9999 is not a defined C type: the reference's HY003, marked DM.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetData(stmt, 1, 9999, 64, ["return", "sql_state"]);
        }),
        new("get_data_negative_buffer", 2, "flex", "dm", context =>
        {
            // A negative BufferLength is HY090, marked DM.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, -1, ["return", "sql_state"]);
        }),
        new("set_use_bookmarks_fixed", 9, "flex", "portable", context =>
        {
            // SQL_UB_FIXED (SQL_UB_ON) is the 4-byte bookmark. The read-back
            // pins the stored value.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_USE_BOOKMARKS,
                Odbc.SQL_UB_FIXED,
                ["return", "sql_state"]);
            context.GetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS);
        }),
        new("set_use_bookmarks_open_cursor", 9, "flex", "portable", context =>
        {
            // An open cursor is 24000 before the value check, so a defined on
            // value and an undefined one both fail the same way.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_USE_BOOKMARKS,
                Odbc.SQL_UB_VARIABLE,
                ["return", "sql_state"]);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_USE_BOOKMARKS,
                99,
                ["return", "sql_state"]);
        }),
        new("set_use_bookmarks_prepared", 9, "flex", "portable", context =>
        {
            // A prepared statement is HY011 for the bookmark attribute.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomerIds);
            context.SetStmtAttrValue(
                stmt,
                Odbc.SQL_ATTR_USE_BOOKMARKS,
                Odbc.SQL_UB_VARIABLE,
                ["return", "sql_state"]);
        }),
        new("bind_bookmark_off", 9, "flex", "portable", context =>
        {
            // Column 0 with bookmarks off is 07009.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 0, Odbc.SQL_C_BINARY, 8, match: ["return", "sql_state"]);
        }),
        new("bind_bookmark_variable_target_mismatch", 9, "flex", "portable", context =>
        {
            // A variable bookmark requires SQL_C_VARBOOKMARK (SQL_C_BINARY);
            // the fixed target is 07006.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS, Odbc.SQL_UB_VARIABLE);
            context.BindCol(stmt, 0, Odbc.SQL_C_ULONG, 4, match: ["return", "sql_state"]);
        }),
        new("bind_bookmark_fixed_target_mismatch", 9, "flex", "portable", context =>
        {
            // A fixed bookmark requires SQL_C_BOOKMARK (SQL_C_ULONG); the
            // variable target is 07006.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS, Odbc.SQL_UB_FIXED);
            context.BindCol(stmt, 0, Odbc.SQL_C_BINARY, 8, match: ["return", "sql_state"]);
        }),
        new("bind_bookmark_variable_short_length", 9, "flex", "portable", context =>
        {
            // SQLBindCol accepts a short buffer; SQLFetchScroll is HY090 when a
            // variable bookmark column is bound to a buffer shorter than the
            // bookmark's maximum length (reference SQLFetchScroll HY090).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS, Odbc.SQL_UB_VARIABLE);
            context.BindCol(stmt, 0, Odbc.SQL_C_BINARY, 7, match: ["return"]);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(
                stmt,
                Odbc.SQL_FETCH_NEXT,
                0,
                match: ["return", "sql_state"]);
        }),
        new("bind_bookmark_variable_forward_only", 9, "flex", "portable", context =>
        {
            // A forward-only cursor has no static snapshot: the bound bookmark
            // cell is SQL_NULL_DATA and no bookmark is available.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS, Odbc.SQL_UB_VARIABLE);
            context.BindCol(stmt, 0, Odbc.SQL_C_BINARY, 8);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("fetch_scroll_static_bookmark_roundtrip", 9, "flex", "portable", context =>
        {
            // Bind column 0, fetch the first row to obtain the driver's own
            // bookmark, then point SQL_ATTR_FETCH_BOOKMARK_PTR at that cell and
            // fetch by it. The bookmark bytes are driver-defined, so only the
            // bound indicator is matched; the row is proven by SQLGetData.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS, Odbc.SQL_UB_VARIABLE);
            context.SetStmtAttrRowsFetchedPtr(stmt);
            context.SetStmtAttrRowStatusPtr(stmt);
            context.BindCol(stmt, 0, Odbc.SQL_C_BINARY, 8);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
            context.SetStmtAttrFetchBookmarkPtrFromColumn(stmt, 0);
            context.FetchScroll(
                stmt,
                Odbc.SQL_FETCH_BOOKMARK,
                0,
                match: ["return", "sql_state", "result"],
                recordBindings: false);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 32, ["return", "result"]);
        }),
        new("fetch_scroll_static_bookmark_offset", 9, "flex", "portable", context =>
        {
            // The new rowset starts at the bookmark plus FetchOffset. Rowset 2:
            // bookmark row 1 plus offset 1 starts at row 2.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS, Odbc.SQL_UB_VARIABLE);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_ROW_ARRAY_SIZE, 2);
            context.BindCol(stmt, 0, Odbc.SQL_C_BINARY, 8);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(stmt, Odbc.SQL_FETCH_NEXT, 0, match: ["return", "result"]);
            context.SetStmtAttrFetchBookmarkPtrFromColumn(stmt, 0);
            context.FetchScroll(
                stmt,
                Odbc.SQL_FETCH_BOOKMARK,
                1,
                match: ["return", "sql_state"],
                recordBindings: false);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 32, ["return", "result"]);
        }),
        new("fetch_scroll_static_bookmark_null_ptr", 9, "flex", "portable", context =>
        {
            // A null SQL_ATTR_FETCH_BOOKMARK_PTR is HY111.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS, Odbc.SQL_UB_VARIABLE);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FetchScroll(
                stmt,
                Odbc.SQL_FETCH_BOOKMARK,
                0,
                match: ["return", "sql_state"]);
        }),
        new("fetch_scroll_static_bookmark_zero", 9, "flex", "portable", context =>
        {
            // Bookmark 0 is not a row: HY111.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS, Odbc.SQL_UB_VARIABLE);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.SetStmtAttrFetchBookmarkPtrValue(stmt, 0);
            context.FetchScroll(
                stmt,
                Odbc.SQL_FETCH_BOOKMARK,
                0,
                match: ["return", "sql_state"]);
        }),
        new("fetch_scroll_static_bookmark_out_of_range", 9, "flex", "portable", context =>
        {
            // A bookmark past the static snapshot is HY111.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS, Odbc.SQL_UB_VARIABLE);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.SetStmtAttrFetchBookmarkPtrValue(stmt, 99);
            context.FetchScroll(
                stmt,
                Odbc.SQL_FETCH_BOOKMARK,
                0,
                match: ["return", "sql_state"]);
        }),
        new("fetch_scroll_static_bookmark_forward_only", 9, "flex", "portable", context =>
        {
            // BOOKMARK on a forward-only cursor is HY106 even with bookmarks on.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS, Odbc.SQL_UB_VARIABLE);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.SetStmtAttrFetchBookmarkPtrValue(stmt, 1);
            context.FetchScroll(
                stmt,
                Odbc.SQL_FETCH_BOOKMARK,
                0,
                match: ["return", "sql_state"]);
        }),
        new("get_data_bookmark_variable", 9, "flex", "portable", context =>
        {
            // SQLGetData(0) with SQL_C_VARBOOKMARK (SQL_C_BINARY) reads the
            // positioned row's bookmark. The bytes are driver-defined, so only
            // the call outcome is asserted.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS, Odbc.SQL_UB_VARIABLE);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 0, Odbc.SQL_C_BINARY, 8, ["return", "sql_state"]);
        }),
        new("get_data_bookmark_wrong_target", 9, "flex", "portable", context =>
        {
            // A variable bookmark read as SQL_C_CHAR is HY003.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS, Odbc.SQL_UB_VARIABLE);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 0, Odbc.SQL_C_CHAR, 8, ["return", "sql_state"]);
        }),
        new("get_data_bookmark_off", 9, "flex", "portable", context =>
        {
            // SQLGetData(0) with bookmarks off is 07009.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetData(stmt, 0, Odbc.SQL_C_BINARY, 8, ["return", "sql_state"]);
        }),
        new("extended_fetch_bookmark_invalid", 9, "flex", "portable", context =>
        {
            // SQLExtendedFetch's fixed bookmark 0 is invalid: HY111. The 2.x
            // entrypoint takes the bookmark by value and does not read
            // SQL_ATTR_FETCH_BOOKMARK_PTR.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_CURSOR_TYPE, Odbc.SQL_CURSOR_STATIC);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ATTR_USE_BOOKMARKS, Odbc.SQL_UB_FIXED);
            context.SetStmtAttrValue(stmt, Odbc.SQL_ROWSET_SIZE, 1);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.ExtendedFetch(
                stmt,
                Odbc.SQL_FETCH_BOOKMARK,
                0,
                match: ["return", "sql_state"]);
        }),
        new("get_info_bookmark_support", 9, "flex", "portable", context =>
        {
            // The bookmark capability bits are reference-defined; SQL Server's
            // SQL_STATIC_CURSOR_ATTRIBUTES1 and SQL_BOOKMARK_PERSISTENCE values
            // are driver-specific, so only the calls' success is matched.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_STATIC_CURSOR_ATTRIBUTES1, sizeof(uint), match: ["return"]);
            context.GetInfo(dbc, Odbc.SQL_FETCH_DIRECTION, sizeof(uint), match: ["return"]);
            context.GetInfo(dbc, Odbc.SQL_BOOKMARK_PERSISTENCE, sizeof(uint), match: ["return"]);
        }),
        new("get_data_date_targets", 2, "flex", "portable", context =>
        {
            // DATE source -> the 6-byte date struct (no warning), the 16-byte
            // timestamp struct with zero time fields (no warning), the
            // canonical 10-character text, a too-short character buffer
            // (BufferLength < 11, 22003), and two cross-family targets
            // (07006). The ANSI CAST passes through the host normalizer
            // unchanged on the wire.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDateValue);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_TYPE_DATE, 0, ["return", "result"]);
            Reposition(context, stmt, SelectDateValue);
            context.GetData(stmt, 1, Odbc.SQL_C_TYPE_TIMESTAMP, 0, ["return", "result"]);
            Reposition(context, stmt, SelectDateValue);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
            Reposition(context, stmt, SelectDateValue);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 10, ["return", "sql_state"]);
            Reposition(context, stmt, SelectDateValue);
            context.GetData(stmt, 1, Odbc.SQL_C_TYPE_TIME, 0, ["return", "sql_state"]);
            Reposition(context, stmt, SelectDateValue);
            context.GetData(stmt, 1, Odbc.SQL_C_SLONG, 0, ["return", "sql_state"]);
        }),
        new("get_data_time_targets", 2, "flex", "portable", context =>
        {
            // TIME source -> the 6-byte time struct, the canonical
            // 8-character text, a too-short character buffer
            // (BufferLength < 9, 22003), and two cross-family targets
            // (07006). TIME -> SQL_C_TYPE_TIMESTAMP is host-local only: the
            // reference sets the date fields to the current date, so it cannot
            // be a deterministic capture (see the spec).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectTimeValue);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_TYPE_TIME, 0, ["return", "result"]);
            Reposition(context, stmt, SelectTimeValue);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
            Reposition(context, stmt, SelectTimeValue);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 8, ["return", "sql_state"]);
            Reposition(context, stmt, SelectTimeValue);
            context.GetData(stmt, 1, Odbc.SQL_C_TYPE_DATE, 0, ["return", "sql_state"]);
            Reposition(context, stmt, SelectTimeValue);
            context.GetData(stmt, 1, Odbc.SQL_C_SLONG, 0, ["return", "sql_state"]);
        }),
        new("get_data_time_fraction_targets", 2, "flex", "portable", context =>
        {
            // A TIME value with fractional seconds: the 6-byte time struct and
            // the character form. The capture pins SQL Server's fractional
            // rendering; the reference's Time page prose says hh:mm:ss but its
            // truncation boundary implies a longer character length, so a
            // fractional suffix is a documented deviation (see the spec).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectTimeFractionValue);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_TYPE_TIME, 0, ["return", "result"]);
            Reposition(context, stmt, SelectTimeFractionValue);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
    ];

    private static void Reposition(ScenarioContext context, IntPtr stmt, string sql)
    {
        context.CloseCursor(stmt);
        context.ExecDirect(stmt, sql);
        context.Fetch(stmt);
    }
}
