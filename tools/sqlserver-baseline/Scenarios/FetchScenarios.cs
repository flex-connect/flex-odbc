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
    ];
}
