using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32;

namespace SqlServerBaseline;

/// <summary>
/// Runs a call sequence against one ODBC connection and records every
/// ODBC-visible response (return code, SQLSTATE, native error, message, and
/// diagnostic records) in catalog order.
/// </summary>
internal sealed class ScenarioContext
{
    private readonly string connectionString;
    private readonly List<StepRecord> steps = new();
    private readonly Dictionary<string, int> counters = new();
    private readonly List<(IntPtr Handle, string Name)> names = new();
    // Application buffers bound with SQLBindCol. They outlive the bind call
    // (the driver writes them during SQLFetch), so they are freed by Cleanup.
    private readonly Dictionary<ushort, ColumnBinding> bindings = new();
    // Input/output and output parameter buffers, keyed by parameter number. A
    // later SQLExecute reads them back so a write-back scenario records the
    // value the data source returned.
    private readonly Dictionary<ushort, (IntPtr Data, IntPtr Indicator, int Size)> parameterOutputs = new();
    // Rowset and scroll state per statement. The row status, rows-fetched, and
    // bind-offset pointers are driver inputs, so the scenario keeps the buffers
    // alive and reads them back after SQLFetchScroll/SQLExtendedFetch.
    private readonly Dictionary<IntPtr, ScrollState> scrollStates = new();
    private readonly List<IntPtr> allocations = new();
    // Additional statements on the same connection (for example a duplicate
    // cursor name on a second statement). They are not the primary tracked
    // slot, so Cleanup frees them.
    private readonly List<IntPtr> extraStatements = new();
    // Every live explicit descriptor. A scenario can hold more than one (a
    // SQLCopyDesc source and target), so Cleanup frees each instead of one
    // tracked slot.
    private readonly List<IntPtr> descriptors = new();
    private IntPtr env;
    private IntPtr dbc;
    private IntPtr stmt;
    private IntPtr desc;
    // Whether this scenario created the ODBC.INI key and its Data Sources
    // subkey, so its temporary user DSN can remove them again.
    private bool createdDsnIniKey;
    private bool createdDsnSourcesKey;

    internal ScenarioContext(string connectionString)
    {
        this.connectionString = connectionString;
    }

    internal IReadOnlyList<StepRecord> Steps => steps;

    internal IntPtr AllocEnv()
    {
        IntPtr handle = IntPtr.Zero;
        Run(
            "alloc_env",
            "SQLAllocHandle",
            Args(("handleType", "SQL_HANDLE_ENV")),
            "setup",
            ["return"],
            () =>
            {
                handle = AllocHandleOut(Odbc.SQL_HANDLE_ENV, IntPtr.Zero, out short code);
                return code;
            },
            Odbc.SQL_HANDLE_ENV,
            IntPtr.Zero);
        env = handle;
        Remember(handle, "env");
        return handle;
    }

    internal short SetEnvAttr(
        IntPtr environment,
        int attribute,
        long value,
        string role = "assert",
        string[]? match = null)
    {
        return Run(
            "set_env_attr",
            "SQLSetEnvAttr",
            Args(("attribute", attribute), ("value", value)),
            role,
            match ?? ["return"],
            () => Odbc.SQLSetEnvAttr(environment, attribute, new IntPtr(value), 0),
            Odbc.SQL_HANDLE_ENV,
            environment);
    }

    internal IntPtr AllocDbc(IntPtr environment, string role = "setup")
    {
        IntPtr handle = IntPtr.Zero;
        Run(
            "alloc_dbc",
            "SQLAllocHandle",
            Args(("handleType", "SQL_HANDLE_DBC"), ("input", "env")),
            role,
            ["return"],
            () =>
            {
                handle = AllocHandleOut(Odbc.SQL_HANDLE_DBC, environment, out short code);
                return code;
            },
            Odbc.SQL_HANDLE_ENV,
            environment);
        dbc = handle;
        Remember(handle, "dbc");
        return handle;
    }

    internal IntPtr AllocStmt(IntPtr connection, string role = "setup", string[]? match = null)
    {
        IntPtr handle = IntPtr.Zero;
        Run(
            "alloc_stmt",
            "SQLAllocHandle",
            Args(("handleType", "SQL_HANDLE_STMT"), ("input", "dbc")),
            role,
            match ?? ["return"],
            () =>
            {
                handle = AllocHandleOut(Odbc.SQL_HANDLE_STMT, connection, out short code);
                return code;
            },
            Odbc.SQL_HANDLE_DBC,
            connection);
        stmt = handle;
        Remember(handle, "stmt");
        return handle;
    }

    internal short AllocStmtNullOutput(IntPtr connection)
    {
        return Run(
            "alloc_stmt_null_output",
            "SQLAllocHandle",
            Args(("handleType", "SQL_HANDLE_STMT"), ("input", "dbc"), ("output", "null")),
            "assert",
            ["return", "sql_state"],
            () => Odbc.SQLAllocHandle(Odbc.SQL_HANDLE_STMT, connection, IntPtr.Zero),
            Odbc.SQL_HANDLE_DBC,
            connection);
    }

    /// <summary>
    /// Allocate an additional statement on the same connection for scenarios
    /// that need two live statements (for example a duplicate cursor name).
    /// The handle is remembered under <paramref name="name"/> and freed by
    /// Cleanup unless the scenario frees it first.
    /// </summary>
    internal IntPtr AllocExtraStmt(IntPtr connection, string name = "stmt2")
    {
        IntPtr handle = IntPtr.Zero;
        Run(
            "alloc_stmt",
            "SQLAllocHandle",
            Args(("handleType", "SQL_HANDLE_STMT"), ("input", "dbc")),
            "setup",
            ["return"],
            () =>
            {
                handle = AllocHandleOut(Odbc.SQL_HANDLE_STMT, connection, out short code);
                return code;
            },
            Odbc.SQL_HANDLE_DBC,
            connection);
        Remember(handle, name);
        extraStatements.Add(handle);
        return handle;
    }

    /// <summary>
    /// Allocate an explicit descriptor from a connection. The descriptor is
    /// connection-scoped, so diagnostics live on the input handle; the invalid
    /// parent scenarios pass a non-connection input and name its type.
    /// </summary>
    internal IntPtr AllocDesc(
        IntPtr connection,
        string role = "setup",
        string[]? match = null,
        short parentHandleType = Odbc.SQL_HANDLE_DBC,
        string parentName = "dbc",
        string name = "desc")
    {
        IntPtr handle = IntPtr.Zero;
        short rc = Run(
            "alloc_desc",
            "SQLAllocHandle",
            Args(("handleType", "SQL_HANDLE_DESC"), ("input", parentName)),
            role,
            match ?? ["return"],
            () =>
            {
                handle = AllocHandleOut(Odbc.SQL_HANDLE_DESC, connection, out short code);
                return code;
            },
            parentHandleType,
            connection);
        if (Succeeded(rc))
        {
            desc = handle;
            Remember(handle, name);
            descriptors.Add(handle);
        }
        return handle;
    }

    internal short AllocDescNullOutput(IntPtr connection)
    {
        return Run(
            "alloc_desc_null_output",
            "SQLAllocHandle",
            Args(("handleType", "SQL_HANDLE_DESC"), ("input", "dbc"), ("output", "null")),
            "assert",
            ["return", "sql_state"],
            () => Odbc.SQLAllocHandle(Odbc.SQL_HANDLE_DESC, connection, IntPtr.Zero),
            Odbc.SQL_HANDLE_DBC,
            connection);
    }

    /// <summary>
    /// Call SQLDriverConnect. <paramref name="driverCompletion"/> is one of the
    /// four Windows SDK values, or any other value to capture the DM's HY110;
    /// <paramref name="windowHandle"/> is the parent HWND (normally null).
    /// The completion mode and a non-null window are recorded in the step args
    /// only when they differ from the historical NOPROMPT/null defaults, so the
    /// existing captures are unchanged.
    /// </summary>
    internal short Connect(
        IntPtr connection,
        string? text = null,
        short outputLength = 1024,
        string role = "setup",
        string[]? match = null,
        DiagnosticSelection diagnosticSelection = DiagnosticSelection.First,
        ushort driverCompletion = Odbc.SQL_DRIVER_NOPROMPT,
        IntPtr windowHandle = default)
    {
        byte[] input = Ansi(text ?? connectionString);
        IntPtr output = Marshal.AllocHGlobal(outputLength);
        Dictionary<string, object?> args = Args(
            ("kind", "driver_connect"),
            ("dbc", "dbc"),
            ("input", text is null ? "default" : text.Length == 0 ? "empty" : "given"),
            ("outputLength", (int)outputLength));
        if (driverCompletion != Odbc.SQL_DRIVER_NOPROMPT)
        {
            args["driverCompletion"] = DriverCompletionName(driverCompletion);
        }
        if (windowHandle != IntPtr.Zero)
        {
            args["windowHandle"] = "given";
        }
        try
        {
            return Run(
                "connect",
                "SQLDriverConnect",
                args,
                role,
                match ?? ["return"],
                () => Odbc.SQLDriverConnect(
                    connection,
                    windowHandle,
                    input,
                    Odbc.SQL_NTS,
                    output,
                    outputLength,
                    out _,
                    driverCompletion),
                Odbc.SQL_HANDLE_DBC,
                connection,
                customize: null,
                diagnosticSelection: diagnosticSelection);
        }
        finally
        {
            Marshal.FreeHGlobal(output);
        }
    }

    internal short ConnectEmpty(IntPtr connection)
    {
        return Connect(connection, "", 1024, "assert", ["return", "sql_state"]);
    }

    /// <summary>
    /// Call SQLBrowseConnect. The browse request string is never recorded in
    /// the step args (credentials may ride in it); only its kind and length
    /// class are recorded, matching <see cref="Connect"/>.
    /// </summary>
    internal short BrowseConnect(
        IntPtr connection,
        string? text = null,
        short outputLength = 1024,
        string role = "setup",
        string[]? match = null,
        DiagnosticSelection diagnosticSelection = DiagnosticSelection.First)
    {
        byte[] input = Ansi(text ?? connectionString);
        IntPtr output = Marshal.AllocHGlobal(outputLength);
        Dictionary<string, object?> args = Args(
            ("kind", "browse_connect"),
            ("dbc", "dbc"),
            ("input", text is null ? "default" : text.Length == 0 ? "empty" : "given"),
            ("outputLength", (int)outputLength));
        try
        {
            return Run(
                "browse_connect",
                "SQLBrowseConnect",
                args,
                role,
                match ?? ["return"],
                () => Odbc.SQLBrowseConnect(
                    connection,
                    input,
                    Odbc.SQL_NTS,
                    output,
                    outputLength,
                    out _),
                Odbc.SQL_HANDLE_DBC,
                connection,
                customize: null,
                diagnosticSelection: diagnosticSelection);
        }
        finally
        {
            Marshal.FreeHGlobal(output);
        }
    }

    internal short ConnectTruncated(IntPtr connection)
    {
        return Connect(
            connection,
            null,
            8,
            "assert",
            ["return", "sql_state"],
            DiagnosticSelection.Last);
    }

    /// <summary>
    /// Create a temporary user DSN from the default connection string so the
    /// Driver Manager can resolve <c>DSN=</c>. Uid and Pwd stay out of the
    /// registry and are supplied on the connection string; the scenario
    /// removes the DSN in a finally block. Values are never recorded.
    /// </summary>
    internal void InstallUserDsn(
        string name,
        IReadOnlyDictionary<string, string>? overrides = null)
    {
        const string iniPath = @"SOFTWARE\ODBC\ODBC.INI";
        Dictionary<string, string> values = ParseConnectionString(connectionString);
        using RegistryKey currentUser =
            RegistryKey.OpenBaseKey(RegistryHive.CurrentUser, RegistryView.Registry64);
        using (RegistryKey? existing = currentUser.OpenSubKey(iniPath))
        {
            createdDsnIniKey = existing is null;
            using RegistryKey? sources = existing?.OpenSubKey(DATA_SOURCES);
            createdDsnSourcesKey = sources is null;
        }
        using (RegistryKey ini = currentUser.CreateSubKey(iniPath))
        {
            using (RegistryKey sources = ini.CreateSubKey(DATA_SOURCES))
            {
                sources.SetValue(name, values["Driver"]);
            }
            using RegistryKey section = ini.CreateSubKey(name);
            foreach ((string key, string value) in values)
            {
                if (IsSecretKey(key))
                {
                    continue;
                }
                section.SetValue(key, value);
            }
            section.SetValue("Driver", values["Driver"]);
            if (overrides is not null)
            {
                foreach ((string key, string value) in overrides)
                {
                    section.SetValue(key, value);
                }
            }
        }
    }

    /// <summary>Delete a DSN created by <see cref="InstallUserDsn"/>.</summary>
    internal void RemoveUserDsn(string name)
    {
        const string iniPath = @"SOFTWARE\ODBC\ODBC.INI";
        using RegistryKey currentUser =
            RegistryKey.OpenBaseKey(RegistryHive.CurrentUser, RegistryView.Registry64);
        using (RegistryKey? ini = currentUser.OpenSubKey(iniPath, writable: true))
        {
            if (ini is null)
            {
                return;
            }
            ini.DeleteSubKeyTree(name, throwOnMissingSubKey: false);
            bool sourcesEmpty = false;
            using (RegistryKey? sources = ini.OpenSubKey(DATA_SOURCES, writable: true))
            {
                sources?.DeleteValue(name, throwOnMissingValue: false);
                sourcesEmpty = sources is not null
                    && sources.ValueCount == 0
                    && sources.SubKeyCount == 0;
            }
            if (createdDsnSourcesKey && sourcesEmpty)
            {
                ini.DeleteSubKeyTree(DATA_SOURCES, throwOnMissingSubKey: false);
            }
        }
        using (RegistryKey? ini = currentUser.OpenSubKey(iniPath, writable: true))
        {
            if (createdDsnIniKey
                && ini is not null
                && ini.ValueCount == 0
                && ini.SubKeyCount == 0)
            {
                ini.Dispose();
                currentUser.DeleteSubKeyTree(iniPath, throwOnMissingSubKey: false);
            }
        }
    }

    /// <summary>
    /// A connection string naming the temporary DSN. Credentials come from the
    /// default string; <paramref name="withServer"/> also restates Server and
    /// Database so an explicit value can override the DSN entry.
    /// </summary>
    internal string DsnConnectString(string name, bool withServer = false)
    {
        Dictionary<string, string> values = ParseConnectionString(connectionString);
        StringBuilder builder = new();
        builder.Append("DSN=").Append(name).Append(';');
        if (withServer)
        {
            builder.Append("Server=").Append(values["Server"]).Append(';');
            if (values.TryGetValue("Database", out string? database))
            {
                builder.Append("Database=").Append(database).Append(';');
            }
            if (values.TryGetValue("TrustServerCertificate", out string? trust))
            {
                builder.Append("TrustServerCertificate=").Append(trust).Append(';');
            }
        }
        if (values.TryGetValue("Uid", out string? user))
        {
            builder.Append("Uid=").Append(user).Append(';');
        }
        if (values.TryGetValue("Pwd", out string? password))
        {
            builder.Append("Pwd=").Append(Braced(password)).Append(';');
        }
        return builder.ToString();
    }

    /// <summary>
    /// The configured connection string reduced to its DRIVER keyword, so the
    /// driver receives a valid request with no data source, server, or
    /// credentials. A NOPROMPT call with it captures the installed driver's
    /// "not enough information, dialog prohibited" response without a dialog.
    /// </summary>
    internal string DriverOnlyConnectString()
    {
        Dictionary<string, string> values = ParseConnectionString(connectionString);
        return "Driver=" + Braced(values["Driver"]) + ";";
    }

    internal short SqlConnect(IntPtr connection, string server)
    {
        return SqlConnect(connection, server, withCredentials: false);
    }

    internal short SqlConnect(IntPtr connection, string server, bool withCredentials)
    {
        byte[] serverName = Ansi(server);
        byte[]? user = withCredentials ? Ansi(ConnectionValue("Uid")) : null;
        byte[]? auth = withCredentials ? Ansi(ConnectionValue("Pwd")) : null;
        return Run(
            "sql_connect",
            "SQLConnect",
            Args(
                ("handle", "dbc"),
                ("dsn", server.Length == 0 ? "empty" : "provided")),
            "assert",
            ["return", "sql_state"],
            () => Odbc.SQLConnect(
                connection,
                serverName,
                Odbc.SQL_NTS,
                user!,
                user is null ? (short)0 : Odbc.SQL_NTS,
                auth!,
                auth is null ? (short)0 : Odbc.SQL_NTS),
            Odbc.SQL_HANDLE_DBC,
            connection);
    }

    internal short Disconnect(
        IntPtr connection,
        string role = "assert",
        string[]? match = null)
    {
        short rc = Run(
            "disconnect",
            "SQLDisconnect",
            Args(("handle", "dbc")),
            role,
            match ?? ["return", "sql_state"],
            () => Odbc.SQLDisconnect(connection),
            Odbc.SQL_HANDLE_DBC,
            connection);
        if (Succeeded(rc))
        {
            // SQLDisconnect drops the connection's descriptors. Forget the
            // tracked handles so Cleanup does not free a handle the Driver
            // Manager already freed; using it afterwards is undefined behavior
            // and can access-violate.
            desc = IntPtr.Zero;
            descriptors.Clear();
        }
        return rc;
    }

    /// <summary>
    /// Call SQLNativeSql (ANSI). <paramref name="text"/> is encoded in the
    /// active code page and NUL-terminated; <paramref name="textLength"/>
    /// defaults to <c>SQL_NTS</c>, and an explicit value (including a negative
    /// one) is passed through unchanged. <paramref name="nullInput"/> passes a
    /// null <c>InStatementText</c> and <paramref name="nullOutput"/> a null
    /// <c>OutStatementText</c> (the reference's length-only call). The output
    /// buffer is <paramref name="bufferLength"/> bytes (at least one, so a
    /// negative BufferLength still has a non-null pointer; a null output wins).
    /// A successful call records the text that fits (up to the NUL terminator)
    /// plus the untruncated <c>TextLength2Ptr</c>.
    /// </summary>
    internal short NativeSql(
        IntPtr connection,
        string? text,
        bool nullInput = false,
        int? textLength = null,
        int bufferLength = 256,
        bool nullOutput = false,
        string? handleName = null,
        string role = "assert",
        string[]? match = null)
    {
        byte[]? input = nullInput ? null : Ansi(text ?? string.Empty);
        int length = textLength ?? Odbc.SQL_NTS;
        int allocation = Math.Max(bufferLength, 1);
        IntPtr output = nullOutput ? IntPtr.Zero : AllocateZeroed(allocation);
        int outputLength = 0;
        bool succeeded = false;
        Dictionary<string, object?> args = Args(
            ("handle", handleName ?? NameOf(connection)),
            ("input", nullInput ? null : text),
            ("bufferLength", bufferLength),
            ("outStatementText", nullOutput ? "null" : "buffer"));
        if (textLength is not null)
        {
            args["textLength"] = textLength.Value;
            args["appliedText"] = nullInput || text is null
                ? null
                : text[..Math.Clamp(textLength.Value, 0, text.Length)];
        }
        try
        {
            return Run(
                "native_sql",
                "SQLNativeSql",
                args,
                role,
                match ?? ["return"],
                () =>
                {
                    short code = nullInput
                        ? Odbc.SQLNativeSqlNullInput(
                            connection,
                            IntPtr.Zero,
                            length,
                            output,
                            bufferLength,
                            out outputLength)
                        : Odbc.SQLNativeSql(
                            connection,
                            input!,
                            length,
                            output,
                            bufferLength,
                            out outputLength);
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_DBC,
                connection,
                step =>
                {
                    // Outputs are undefined when the call fails; a truncating
                    // call keeps BufferLength - 1 bytes plus a terminator and
                    // still reports the untruncated length. A null output
                    // writes no text.
                    if (!succeeded)
                    {
                        return;
                    }
                    step.Result = new Dictionary<string, object?>
                    {
                        ["text"] = nullOutput
                            ? null
                            : ReadNullTerminatedAnsi(output, allocation),
                        ["textLength"] = outputLength,
                    };
                });
        }
        finally
        {
            if (output != IntPtr.Zero)
            {
                Marshal.FreeHGlobal(output);
            }
        }
    }

    /// <summary>
    /// Call SQLNativeSqlW. <paramref name="text"/> is encoded as UTF-16LE and
    /// NUL-terminated; <c>TextLength1</c>, <c>BufferLength</c>, and the
    /// recorded <c>TextLength2Ptr</c> count SQLWCHAR (16-bit) units, so a
    /// non-BMP character is two units. <paramref name="textLength"/> defaults
    /// to <c>SQL_NTS</c>, and an explicit value (including a negative one) is
    /// passed through unchanged. <paramref name="nullInput"/> passes a null
    /// <c>InStatementText</c> and <paramref name="nullOutput"/> a null
    /// <c>OutStatementText</c> (the reference's length-only call). The output
    /// buffer is <paramref name="bufferLength"/> units (at least one, so a
    /// negative BufferLength still has a non-null pointer; a null output wins).
    /// A successful call records the text that fits (up to the NUL unit) plus
    /// the untruncated <c>TextLength2Ptr</c>. A split surrogate pair decodes
    /// lossily to U+FFFD, mirroring <see cref="GetCursorNameW"/>.
    /// </summary>
    internal short NativeSqlW(
        IntPtr connection,
        string? text,
        bool nullInput = false,
        int? textLength = null,
        int bufferLength = 256,
        bool nullOutput = false,
        string? handleName = null,
        string role = "assert",
        string[]? match = null)
    {
        byte[]? input = nullInput ? null : Wide(text ?? string.Empty);
        int length = textLength ?? Odbc.SQL_NTS;
        int allocation = Math.Max(bufferLength, 1) * 2;
        IntPtr output = nullOutput ? IntPtr.Zero : AllocateZeroed(allocation);
        int outputLength = 0;
        bool succeeded = false;
        Dictionary<string, object?> args = Args(
            ("handle", handleName ?? NameOf(connection)),
            ("input", nullInput ? null : text),
            ("bufferLength", bufferLength),
            ("outStatementText", nullOutput ? "null" : "buffer"));
        if (textLength is not null)
        {
            // A C# string's Length is already the SQLWCHAR unit count.
            args["textLength"] = textLength.Value;
            args["appliedText"] = nullInput || text is null
                ? null
                : text[..Math.Clamp(textLength.Value, 0, text.Length)];
        }
        try
        {
            return Run(
                "native_sql_w",
                "SQLNativeSqlW",
                args,
                role,
                match ?? ["return"],
                () =>
                {
                    short code = Odbc.SQLNativeSqlW(
                        connection,
                        input,
                        length,
                        output,
                        bufferLength,
                        out outputLength);
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_DBC,
                connection,
                step =>
                {
                    // Outputs are undefined when the call fails; a truncating
                    // call keeps BufferLength - 1 units plus a terminator and
                    // still reports the untruncated unit length. A null output
                    // writes no text.
                    if (!succeeded)
                    {
                        return;
                    }
                    step.Result = new Dictionary<string, object?>
                    {
                        ["text"] = nullOutput
                            ? null
                            : WideText(output, allocation),
                        ["textLength"] = outputLength,
                    };
                });
        }
        finally
        {
            if (output != IntPtr.Zero)
            {
                Marshal.FreeHGlobal(output);
            }
        }
    }

    /// <summary>
    /// Prepare a statement. A <paramref name="nullPointer"/> call passes a null
    /// <c>StatementText</c>; an explicit <paramref name="textLength"/> is passed
    /// through unchanged (including a negative value) and records the prefix the
    /// length covers. <paramref name="handleName"/> lets a null-handle scenario
    /// record the handle it actually passed; existing scenarios keep the
    /// historical "stmt" label.
    /// </summary>
    internal short Prepare(
        IntPtr statement,
        string? sql,
        bool nullPointer = false,
        int? textLength = null,
        string? handleName = null,
        string role = "assert",
        string[]? match = null)
    {
        byte[]? text = nullPointer ? null : Ansi(sql ?? string.Empty);
        int length = textLength ?? Odbc.SQL_NTS;
        Dictionary<string, object?> args = textLength is null
            ? Args(("handle", handleName ?? "stmt"), ("sql", nullPointer ? null : sql))
            : Args(
                ("handle", handleName ?? "stmt"),
                ("sql", sql),
                ("textLength", textLength.Value),
                ("preparedText", sql is null
                    ? null
                    : sql[..Math.Clamp(textLength.Value, 0, sql.Length)]));
        return Run(
            "prepare",
            "SQLPrepare",
            args,
            role,
            match ?? ["return"],
            () => Odbc.SQLPrepare(statement, text!, length),
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    /// <summary>
    /// Associate a cursor name with a statement. A <paramref name="nullPointer"/>
    /// call passes a null <c>CursorName</c>; an explicit
    /// <paramref name="nameLength"/> is passed through unchanged (including a
    /// negative value) and records the prefix the length covers.
    /// <paramref name="handleName"/> lets a null or stale handle scenario record
    /// the handle it actually passed.
    /// </summary>
    internal short SetCursorName(
        IntPtr statement,
        string? name,
        bool nullPointer = false,
        short? nameLength = null,
        string? handleName = null,
        string role = "assert",
        string[]? match = null)
    {
        byte[]? text = nullPointer ? null : Ansi(name ?? string.Empty);
        short length = nameLength ?? Odbc.SQL_NTS;
        Dictionary<string, object?> args = nameLength is null
            ? Args(
                ("handle", handleName ?? NameOf(statement)),
                ("cursorName", nullPointer ? null : name))
            : Args(
                ("handle", handleName ?? NameOf(statement)),
                ("cursorName", nullPointer ? null : name),
                ("nameLength", (int)nameLength.Value),
                ("appliedName", nullPointer || name is null
                    ? null
                    : name[..Math.Clamp(nameLength.Value, 0, name.Length)]));
        return Run(
            "set_cursor_name",
            "SQLSetCursorName",
            args,
            role,
            match ?? ["return"],
            () => Odbc.SQLSetCursorName(statement, text!, length),
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    /// <summary>
    /// Wide form of <see cref="SetCursorName"/>: <paramref name="name"/> is
    /// encoded as UTF-16LE and <paramref name="nameLength"/> counts SQLWCHAR
    /// (16-bit) units. A <paramref name="nullPointer"/> call passes a null
    /// <c>CursorName</c>; an explicit <paramref name="nameLength"/> is passed
    /// through unchanged and <c>appliedName</c> records the prefix it covers in
    /// SQLWCHAR units.
    /// </summary>
    internal short SetCursorNameW(
        IntPtr statement,
        string? name,
        bool nullPointer = false,
        short? nameLength = null,
        string? handleName = null,
        string role = "assert",
        string[]? match = null)
    {
        byte[]? text = nullPointer ? null : Wide(name ?? string.Empty);
        short length = nameLength ?? Odbc.SQL_NTS;
        Dictionary<string, object?> args = nameLength is null
            ? Args(
                ("handle", handleName ?? NameOf(statement)),
                ("cursorName", nullPointer ? null : name))
            : Args(
                ("handle", handleName ?? NameOf(statement)),
                ("cursorName", nullPointer ? null : name),
                ("nameLength", (int)nameLength.Value),
                ("appliedName", nullPointer || name is null
                    ? null
                    : name[..Math.Clamp(nameLength.Value, 0, name.Length)]));
        return Run(
            "set_cursor_name_w",
            "SQLSetCursorNameW",
            args,
            role,
            match ?? ["return"],
            () => Odbc.SQLSetCursorNameW(statement, text, length),
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    /// <summary>
    /// Read back the cursor name on a statement. A <paramref name="nullCursorName"/>
    /// call passes a null <c>CursorName</c>, which the reference defines as
    /// returning the length but no text. A successful call records the text
    /// that fits (<c>BufferLength - 1</c> characters plus a terminator) and the
    /// untruncated <c>nameLength</c>, so a truncation asserts both. Outputs are
    /// recorded only for a successful call; <paramref name="recordResult"/> is
    /// false for a driver-generated default name, whose text is not stable
    /// across captures.
    /// </summary>
    internal short GetCursorName(
        IntPtr statement,
        short bufferLength = 256,
        bool nullCursorName = false,
        bool recordResult = true,
        string? handleName = null,
        string[]? match = null,
        string role = "assert")
    {
        int allocation = nullCursorName ? 0 : Math.Max((int)bufferLength, 1);
        byte[]? name = nullCursorName ? null : new byte[allocation];
        short nameLength = 0;
        bool succeeded = false;
        Dictionary<string, object?> args = Args(
            ("handle", handleName ?? NameOf(statement)),
            ("bufferLength", (int)bufferLength));
        if (nullCursorName)
        {
            args["cursorName"] = "null";
        }
        return Run(
            "get_cursor_name",
            "SQLGetCursorName",
            args,
            role,
            match ?? ["return", "result"],
            () =>
            {
                short code = nullCursorName
                    ? Odbc.SQLGetCursorNameNullBuffer(
                        statement,
                        IntPtr.Zero,
                        bufferLength,
                        out nameLength)
                    : Odbc.SQLGetCursorName(
                        statement,
                        name!,
                        bufferLength,
                        out nameLength);
                succeeded = Succeeded(code);
                return code;
            },
            Odbc.SQL_HANDLE_STMT,
            statement,
            step =>
            {
                if (!succeeded || !recordResult)
                {
                    return;
                }
                int stored = name is null
                    ? 0
                    : Math.Min(Math.Max((int)nameLength, 0), name.Length - 1);
                step.Result = new Dictionary<string, object?>
                {
                    ["name"] = name is null ? null : AnsiString(name, stored),
                    ["nameLength"] = (int)nameLength,
                };
            });
    }

    /// <summary>
    /// Wide form of <see cref="GetCursorName"/>: <c>BufferLength</c> and the
    /// recorded untruncated <c>NameLengthPtr</c> count SQLWCHAR (16-bit) units,
    /// and the text is decoded from UTF-16LE. A <paramref name="nullCursorName"/>
    /// call passes a null <c>CursorName</c>, which the reference defines as
    /// returning the length but no text. Outputs are recorded only for a
    /// successful call; <paramref name="recordResult"/> is false for a
    /// driver-generated default name, whose text is not stable across captures.
    /// </summary>
    internal short GetCursorNameW(
        IntPtr statement,
        short bufferLength = 256,
        bool nullCursorName = false,
        bool recordResult = true,
        string? handleName = null,
        string[]? match = null,
        string role = "assert")
    {
        int units = nullCursorName ? 0 : Math.Max((int)bufferLength, 1);
        byte[]? name = nullCursorName ? null : new byte[units * 2];
        short nameLength = 0;
        bool succeeded = false;
        Dictionary<string, object?> args = Args(
            ("handle", handleName ?? NameOf(statement)),
            ("bufferLength", (int)bufferLength));
        if (nullCursorName)
        {
            args["cursorName"] = "null";
        }
        return Run(
            "get_cursor_name_w",
            "SQLGetCursorNameW",
            args,
            role,
            match ?? ["return", "result"],
            () =>
            {
                short code = nullCursorName
                    ? Odbc.SQLGetCursorNameWNullBuffer(
                        statement,
                        IntPtr.Zero,
                        bufferLength,
                        out nameLength)
                    : Odbc.SQLGetCursorNameW(
                        statement,
                        name!,
                        bufferLength,
                        out nameLength);
                succeeded = Succeeded(code);
                return code;
            },
            Odbc.SQL_HANDLE_STMT,
            statement,
            step =>
            {
                if (!succeeded || !recordResult)
                {
                    return;
                }
                step.Result = new Dictionary<string, object?>
                {
                    ["name"] = name is null ? null : WideString(name),
                    ["nameLength"] = (int)nameLength,
                };
            });
    }

    internal short ExecDirect(
        IntPtr statement,
        string? sql,
        bool nullPointer = false,
        int? textLength = null,
        string role = "assert",
        string[]? match = null,
        string handle = "stmt")
    {
        byte[]? text = nullPointer ? null : Ansi(sql ?? string.Empty);
        int length = textLength ?? Odbc.SQL_NTS;
        // Record the distinguishing inputs so the replay runner can reproduce
        // the call: the full text, the explicit TextLength, and the prefix the
        // length covers. Existing NTS calls keep the two-key args shape. The
        // handle name defaults to "stmt" so callers that pass a second
        // statement can record "stmt2" for the replay runner to resolve.
        Dictionary<string, object?> args = textLength is null
            ? Args(("handle", handle), ("sql", nullPointer ? null : sql))
            : Args(
                ("handle", handle),
                ("sql", sql),
                ("textLength", textLength.Value),
                ("executedText", sql is null
                    ? null
                    : sql[..Math.Clamp(textLength.Value, 0, sql.Length)]));
        return Run(
            "exec_direct",
            "SQLExecDirect",
            args,
            role,
            match ?? ["return"],
            () => Odbc.SQLExecDirect(statement, text!, length),
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    /// <summary>
    /// Wide form of <see cref="ExecDirect"/>: <paramref name="sql"/> is encoded
    /// as UTF-16LE including the NUL terminator and <c>TextLength</c> is
    /// SQL_NTS. The full text is recorded so the replay can rebuild the exact
    /// query; this is the only path that can carry a non-BMP column alias,
    /// which the ANSI code page cannot encode.
    /// </summary>
    internal short ExecDirectW(
        IntPtr statement,
        string sql,
        string role = "setup",
        string[]? match = null)
    {
        byte[] text = Wide(sql);
        return Run(
            "exec_direct_w",
            "SQLExecDirectW",
            Args(("handle", "stmt"), ("sql", sql)),
            role,
            match ?? ["return"],
            () => Odbc.SQLExecDirectW(statement, text, Odbc.SQL_NTS),
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    /// <summary>
    /// Execute a prepared statement. <paramref name="handleName"/> is the
    /// handle label recorded for the call; it defaults to "stmt" and a
    /// null-handle scenario records "null".
    /// </summary>
    internal short Execute(
        IntPtr statement,
        string role = "assert",
        string[]? match = null,
        string handleName = "stmt",
        IReadOnlyList<ushort>? readOutputs = null)
    {
        return Run(
            "execute",
            "SQLExecute",
            Args(("handle", handleName)),
            role,
            match ?? ["return", "sql_state"],
            () => Odbc.SQLExecute(statement),
            Odbc.SQL_HANDLE_STMT,
            statement,
            step =>
            {
                // An input/output or output binding is written back into the
                // application's buffer during SQLExecute. Record what the
                // data source returned for each requested parameter so the
                // write-back is asserted, not just the return code.
                if (readOutputs is { Count: > 0 })
                {
                    List<Dictionary<string, object?>> outputs = new();
                    foreach (ushort parameter in readOutputs)
                    {
                        if (!parameterOutputs.TryGetValue(parameter, out var buffer))
                        {
                            continue;
                        }
                        byte[] bytes = new byte[buffer.Size];
                        Marshal.Copy(buffer.Data, bytes, 0, buffer.Size);
                        long indicator = buffer.Indicator == IntPtr.Zero
                            ? Odbc.SQL_NULL_DATA
                            : Marshal.ReadIntPtr(buffer.Indicator).ToInt64();
                        outputs.Add(new Dictionary<string, object?>
                        {
                            ["parameter"] = (int)parameter,
                            ["indicator"] = indicator,
                            ["value"] = Convert.ToHexString(bytes).ToLowerInvariant(),
                        });
                    }
                    step.Result = new Dictionary<string, object?> { ["outputs"] = outputs };
                }
            });
    }

    internal short FreeStmt(IntPtr statement, ushort option, string[]? match = null)
    {
        short rc = Run(
            $"free_stmt_{OptionName(option)}",
            "SQLFreeStmt",
            Args(("handle", NameOf(statement)), ("option", OptionName(option))),
            "assert",
            match ?? ["return"],
            () => Odbc.SQLFreeStmt(statement, option),
            Odbc.SQL_HANDLE_STMT,
            statement);
        if (Succeeded(rc) && option is Odbc.SQL_UNBIND or Odbc.SQL_DROP)
        {
            // SQL_UNBIND drops every ARD binding and SQL_DROP frees the
            // statement; neither leaves a buffer the driver will write again.
            bindings.Clear();
        }
        if (option == Odbc.SQL_DROP && Succeeded(rc) && statement == stmt)
        {
            stmt = IntPtr.Zero;
        }
        return rc;
    }

    internal short FreeHandle(short handleType, IntPtr handle, string[]? match = null)
    {
        short rc = Run(
            $"free_{HandleTypeSuffix(handleType)}_{NameOf(handle)}",
            "SQLFreeHandle",
            Args(("handleType", HandleTypeName(handleType)), ("handle", NameOf(handle))),
            "assert",
            match ?? ["return"],
            () => Odbc.SQLFreeHandle(handleType, handle),
            handleType,
            handle);
        if (Succeeded(rc))
        {
            extraStatements.Remove(handle);
            if (handle == stmt)
            {
                stmt = IntPtr.Zero;
            }
            if (handle == desc)
            {
                desc = IntPtr.Zero;
            }
            descriptors.Remove(handle);
            if (handle == dbc)
            {
                dbc = IntPtr.Zero;
            }
            if (handle == env)
            {
                env = IntPtr.Zero;
            }
        }
        return rc;
    }

    internal short NumResultCols(
        IntPtr statement,
        out short columns,
        string[]? match = null)
    {
        short value = 0;
        bool succeeded = false;
        short rc = Run(
            "num_result_cols",
            "SQLNumResultCols",
            Args(("handle", NameOf(statement))),
            "assert",
            match ?? ["return"],
            () =>
            {
                short code = Odbc.SQLNumResultCols(statement, out short count);
                value = count;
                succeeded = Succeeded(code);
                return code;
            },
            Odbc.SQL_HANDLE_STMT,
            statement,
            // ColumnCountPtr is an output; it is undefined when the call
            // fails, so record the count only for a successful call.
            step =>
            {
                if (succeeded)
                {
                    step.Result = new Dictionary<string, object?>
                    {
                        ["columnCount"] = (int)value,
                    };
                }
            });
        columns = value;
        return rc;
    }

    internal short NumResultColsNullOutput(IntPtr statement)
    {
        return Run(
            "num_result_cols_null_output",
            "SQLNumResultCols",
            Args(("handle", NameOf(statement)), ("output", "null")),
            "assert",
            ["return"],
            () => Odbc.SQLNumResultCols(statement, IntPtr.Zero),
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    /// <summary>
    /// Record an expected host policy for an application-error path that no
    /// ODBC capture can produce (here: the Windows Driver Manager and both SQL
    /// Server drivers return SQL_SUCCESS for a null ColumnCountPtr instead of
    /// the host's HY009). No ODBC call is made; the step is a host-policy
    /// expectation, marked <c>origin: "host"</c>.
    /// </summary>
    internal short RecordHostPolicy(
        string id,
        string call,
        Dictionary<string, object?> args,
        string returnSymbol,
        short returnCode,
        string sqlState,
        string[] match)
    {
        steps.Add(new StepRecord
        {
            Id = NextId(id),
            Call = call,
            Role = "assert",
            Args = args,
            Return = returnSymbol,
            ReturnCode = returnCode,
            SqlState = sqlState,
            Origin = "host",
            Match = [.. match],
        });
        return returnCode;
    }

    /// <summary>
    /// The host's direct-FFI policy for a null ColumnCountPtr: SQL_ERROR/HY009.
    /// The reference is silent and the DM/SQL Server capture is SQL_SUCCESS, so
    /// no ODBC call can pin this; record the host-policy expectation instead.
    /// </summary>
    internal short NumResultColsNullOutputHostPolicy(IntPtr statement)
    {
        return RecordHostPolicy(
            "num_result_cols_null_output",
            "SQLNumResultCols",
            Args(("handle", NameOf(statement)), ("output", "null")),
            "SQL_ERROR",
            Odbc.SQL_ERROR,
            "HY009",
            ["return", "sql_state"]);
    }

    /// <summary>
    /// Return the prepared statement's parameter-marker count. The reference
    /// defines the count as the IPD <c>SQL_DESC_COUNT</c> (the number of
    /// parameter markers in the statement), so the count is asserted when the
    /// call succeeds. The output is undefined on failure, so it is recorded only
    /// for a successful call.
    /// </summary>
    internal short NumParams(
        IntPtr statement,
        out short parameters,
        string[]? match = null)
    {
        short value = 0;
        bool succeeded = false;
        short rc = Run(
            "num_params",
            "SQLNumParams",
            Args(("handle", NameOf(statement))),
            "assert",
            match ?? ["return", "result"],
            () =>
            {
                short code = Odbc.SQLNumParams(statement, out short count);
                value = count;
                succeeded = Succeeded(code);
                return code;
            },
            Odbc.SQL_HANDLE_STMT,
            statement,
            step =>
            {
                if (succeeded)
                {
                    step.Result = new Dictionary<string, object?>
                    {
                        ["parameterCount"] = (int)value,
                    };
                }
            });
        parameters = value;
        return rc;
    }

    /// <summary>
    /// Describe one parameter marker of the prepared statement. The reference
    /// reads the type, size, decimal digits, and nullability from the IPD, whose
    /// values the data source defines, so the record is captured but matched
    /// only by return code by default. <c>ParameterNumber</c> is 1-based.
    /// </summary>
    internal short DescribeParam(
        IntPtr statement,
        ushort parameter,
        out ParameterDescription description,
        string[]? match = null)
    {
        short dataType = 0;
        nuint parameterSize = 0;
        short decimalDigits = 0;
        short nullable = 0;
        bool succeeded = false;
        short rc = Run(
            "describe_param",
            "SQLDescribeParam",
            Args(("handle", NameOf(statement)), ("parameter", (int)parameter)),
            "assert",
            match ?? ["return"],
            () =>
            {
                short code = Odbc.SQLDescribeParam(
                    statement,
                    parameter,
                    out dataType,
                    out parameterSize,
                    out decimalDigits,
                    out nullable);
                succeeded = Succeeded(code);
                return code;
            },
            Odbc.SQL_HANDLE_STMT,
            statement,
            step =>
            {
                // The outputs are undefined when the call fails; they are
                // data-source-defined when it succeeds, so the record is
                // captured for the spec and left out of the matched fields.
                if (!succeeded)
                {
                    return;
                }
                step.Result = new Dictionary<string, object?>
                {
                    ["dataType"] = DataTypeName(dataType),
                    ["dataTypeCode"] = (int)dataType,
                    ["parameterSize"] = (ulong)parameterSize,
                    ["decimalDigits"] = (int)decimalDigits,
                    ["nullable"] = (int)nullable,
                };
            });
        description = new ParameterDescription(
            dataType,
            DataTypeName(dataType),
            (ulong)parameterSize,
            decimalDigits,
            nullable);
        return rc;
    }

    /// <summary>
    /// Describe one result column. The default 256-character name buffer keeps
    /// the original capture shape; an explicit <paramref name="nameBufferLength"/>
    /// records the buffer length and the returned <c>nameLength</c> so a
    /// truncation can assert both. <paramref name="nullNameBuffer"/> passes a
    /// null ColumnName, which the reference defines as "return the length but
    /// not the name".
    /// </summary>
    internal short DescribeCol(
        IntPtr statement,
        ushort column,
        out DescribeColumn description,
        short? nameBufferLength = null,
        bool nullNameBuffer = false,
        string[]? match = null)
    {
        short bufferLength = nameBufferLength ?? 256;
        byte[]? name = nullNameBuffer ? null : new byte[Math.Max((int)bufferLength, 1)];
        short nameLength = 0;
        short dataType = 0;
        short decimalDigits = 0;
        short nullable = 0;
        nuint columnSize = 0;
        bool succeeded = false;
        Dictionary<string, object?> args = nameBufferLength is null && !nullNameBuffer
            ? Args(("handle", NameOf(statement)), ("column", (int)column))
            : Args(
                ("handle", NameOf(statement)),
                ("column", (int)column),
                ("bufferLength", (int)bufferLength),
                ("columnName", nullNameBuffer ? "null" : "buffer"));
        short rc = Run(
            "describe_col",
            "SQLDescribeCol",
            args,
            "assert",
            match ?? ["return", "result"],
            () =>
            {
                short code = nullNameBuffer
                    ? Odbc.SQLDescribeColNullName(
                        statement,
                        column,
                        IntPtr.Zero,
                        bufferLength,
                        out nameLength,
                        out dataType,
                        out columnSize,
                        out decimalDigits,
                        out nullable)
                    : Odbc.SQLDescribeCol(
                        statement,
                        column,
                        name!,
                        bufferLength,
                        out nameLength,
                        out dataType,
                        out columnSize,
                        out decimalDigits,
                        out nullable);
                succeeded = Succeeded(code);
                return code;
            },
            Odbc.SQL_HANDLE_STMT,
            statement,
            step =>
            {
                // The outputs are undefined when the call fails; record them
                // only for a successful describe. A name buffer that is too
                // small holds BufferLength - 1 characters plus a terminator
                // while NameLengthPtr reports the untruncated length, so read
                // at most what fits.
                if (!succeeded)
                {
                    return;
                }
                int stored = name is null
                    ? 0
                    : Math.Min(Math.Max((int)nameLength, 0), name.Length - 1);
                // SQL Server reports its T-SQL TIME as the driver-specific
                // SQL_SS_TIME2 (-154); the ODBC-conformant type is
                // SQL_TYPE_TIME (92). Record the standard code so the fixture
                // matches the reference; every other output stays as captured.
                short describedType = ConformantDataType(dataType);
                Dictionary<string, object?> result = new()
                {
                    ["name"] = name is null ? null : AnsiString(name, stored),
                    ["dataType"] = DataTypeName(describedType),
                    ["dataTypeCode"] = (int)describedType,
                    ["columnSize"] = (ulong)columnSize,
                    ["decimalDigits"] = (int)decimalDigits,
                    ["nullable"] = (int)nullable,
                };
                if (nameBufferLength is not null || nullNameBuffer)
                {
                    result["nameLength"] = (int)nameLength;
                }
                step.Result = result;
            });
        int described = name is null
            ? 0
            : Math.Min(Math.Max((int)nameLength, 0), name.Length - 1);
        description = new DescribeColumn(
            name is null ? string.Empty : AnsiString(name, described),
            ConformantDataType(dataType),
            DataTypeName(ConformantDataType(dataType)),
            (ulong)columnSize,
            decimalDigits,
            nullable);
        return rc;
    }

    /// <summary>
    /// Describe one result column with exactly one null output pointer. The
    /// reference defines no behavior for a null <c>NameLengthPtr</c>,
    /// <c>DataTypePtr</c>, <c>ColumnSizePtr</c>, <c>DecimalDigitsPtr</c>, or
    /// <c>NullablePtr</c>, so the call is passed through to capture the Driver
    /// Manager's screen. The other output pointers are real buffers; the step
    /// records which pointer was null as <c>nullOutput</c>.
    /// </summary>
    internal short DescribeColNullOutput(
        IntPtr statement,
        ushort column,
        DescribeColOutput nullOutput)
    {
        const short bufferLength = 256;
        byte[] name = new byte[bufferLength];
        IntPtr nameLength = Marshal.AllocHGlobal(sizeof(short));
        IntPtr dataType = Marshal.AllocHGlobal(sizeof(short));
        IntPtr columnSize = Marshal.AllocHGlobal(IntPtr.Size);
        IntPtr decimalDigits = Marshal.AllocHGlobal(sizeof(short));
        IntPtr nullable = Marshal.AllocHGlobal(sizeof(short));
        try
        {
            Marshal.WriteInt16(nameLength, 0);
            Marshal.WriteInt16(dataType, 0);
            Marshal.WriteIntPtr(columnSize, IntPtr.Zero);
            Marshal.WriteInt16(decimalDigits, 0);
            Marshal.WriteInt16(nullable, 0);
            return Run(
                "describe_col",
                "SQLDescribeCol",
                Args(
                    ("handle", NameOf(statement)),
                    ("column", (int)column),
                    ("bufferLength", (int)bufferLength),
                    ("nullOutput", nullOutput.ToString())),
                "assert",
                ["return"],
                () => Odbc.SQLDescribeColNullOutput(
                    statement,
                    column,
                    name,
                    bufferLength,
                    nullOutput == DescribeColOutput.NameLength ? IntPtr.Zero : nameLength,
                    nullOutput == DescribeColOutput.DataType ? IntPtr.Zero : dataType,
                    nullOutput == DescribeColOutput.ColumnSize ? IntPtr.Zero : columnSize,
                    nullOutput == DescribeColOutput.DecimalDigits ? IntPtr.Zero : decimalDigits,
                    nullOutput == DescribeColOutput.Nullable ? IntPtr.Zero : nullable),
                Odbc.SQL_HANDLE_STMT,
                statement);
        }
        finally
        {
            Marshal.FreeHGlobal(nameLength);
            Marshal.FreeHGlobal(dataType);
            Marshal.FreeHGlobal(columnSize);
            Marshal.FreeHGlobal(decimalDigits);
            Marshal.FreeHGlobal(nullable);
        }
    }

    /// <summary>
    /// Read a numeric IRD field with SQLColAttribute. The reference says the
    /// character arguments are ignored for a numeric field, so the step records
    /// only the field-identifier symbol and the value. The buffer is zeroed
    /// first because a driver may write fewer than the full SQLLEN bits. A null
    /// <c>NumericAttributePtr</c> is reference-undefined, so
    /// <paramref name="nullNumericBuffer"/> passes it through to capture the
    /// Driver Manager's behavior.
    /// </summary>
    internal short ColAttributeNumeric(
        IntPtr statement,
        ushort column,
        ushort field,
        string[]? match = null,
        bool nullNumericBuffer = false)
    {
        IntPtr numeric = nullNumericBuffer ? IntPtr.Zero : Marshal.AllocHGlobal(IntPtr.Size);
        try
        {
            if (numeric != IntPtr.Zero)
            {
                Marshal.WriteIntPtr(numeric, IntPtr.Zero);
            }
            long value = 0;
            bool succeeded = false;
            Dictionary<string, object?> args = nullNumericBuffer
                ? Args(
                    ("handle", NameOf(statement)),
                    ("column", (int)column),
                    ("field", FieldIdentifierName(field)),
                    ("numericAttribute", "null"))
                : Args(
                    ("handle", NameOf(statement)),
                    ("column", (int)column),
                    ("field", FieldIdentifierName(field)));
            short rc = Run(
                "col_attribute",
                "SQLColAttribute",
                args,
                "assert",
                match ?? ["return", "result"],
                () =>
                {
                    short code = Odbc.SQLColAttribute(
                        statement,
                        column,
                        field,
                        IntPtr.Zero,
                        0,
                        out _,
                        numeric);
                    if (numeric != IntPtr.Zero)
                    {
                        value = Marshal.ReadIntPtr(numeric).ToInt64();
                    }
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_STMT,
                statement,
                step =>
                {
                    if (succeeded && numeric != IntPtr.Zero)
                    {
                        step.Result = new Dictionary<string, object?>
                        {
                            ["value"] = value,
                        };
                    }
                });
            return rc;
        }
        finally
        {
            if (numeric != IntPtr.Zero)
            {
                Marshal.FreeHGlobal(numeric);
            }
        }
    }

    /// <summary>
    /// Read a character IRD field with SQLColAttribute. The step records the
    /// buffer length, whether a real buffer or a null CharacterAttributePtr was
    /// passed, the (possibly truncated) text, and the untruncated
    /// StringLengthPtr byte count. A null buffer is reference-defined: the
    /// length is still returned and no text is written.
    /// </summary>
    internal short ColAttributeCharacter(
        IntPtr statement,
        ushort column,
        ushort field,
        short bufferLength = 256,
        bool nullBuffer = false,
        string[]? match = null)
    {
        int allocation = Math.Max((int)bufferLength, 1);
        IntPtr buffer = nullBuffer ? IntPtr.Zero : Marshal.AllocHGlobal(allocation);
        short stringLength = 0;
        bool succeeded = false;
        Dictionary<string, object?> args = Args(
            ("handle", NameOf(statement)),
            ("column", (int)column),
            ("field", FieldIdentifierName(field)),
            ("bufferLength", (int)bufferLength),
            ("characterAttribute", nullBuffer ? "null" : "buffer"));
        try
        {
            short rc = Run(
                "col_attribute",
                "SQLColAttribute",
                args,
                "assert",
                match ?? ["return", "result"],
                () =>
                {
                    short code = Odbc.SQLColAttribute(
                        statement,
                        column,
                        field,
                        buffer,
                        bufferLength,
                        out stringLength,
                        IntPtr.Zero);
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_STMT,
                statement,
                step =>
                {
                    // Outputs are undefined when the call fails; a truncated
                    // buffer holds BufferLength - 1 bytes plus a terminator
                    // while StringLengthPtr reports the untruncated length.
                    if (!succeeded)
                    {
                        return;
                    }
                    int stored = nullBuffer
                        ? 0
                        : Math.Min(
                            Math.Max((int)stringLength, 0),
                            Math.Max(allocation - 1, 0));
                    byte[] text = new byte[stored];
                    if (stored > 0)
                    {
                        Marshal.Copy(buffer, text, 0, stored);
                    }
                    step.Result = new Dictionary<string, object?>
                    {
                        ["text"] = nullBuffer ? null : AnsiString(text, stored),
                        ["stringLength"] = (int)stringLength,
                    };
                });
            return rc;
        }
        finally
        {
            if (buffer != IntPtr.Zero)
            {
                Marshal.FreeHGlobal(buffer);
            }
        }
    }

    internal short RowCount(IntPtr statement, out long rows, string[]? match = null)
    {
        long value = 0;
        bool succeeded = false;
        short rc = Run(
            "row_count",
            "SQLRowCount",
            Args(("handle", NameOf(statement))),
            "assert",
            match ?? ["return"],
            () =>
            {
                short code = Odbc.SQLRowCount(statement, out nint count);
                value = (long)count;
                succeeded = Succeeded(code);
                return code;
            },
            Odbc.SQL_HANDLE_STMT,
            statement,
            // RowCountPtr is an output; it is undefined when the call fails,
            // so record the count only for a successful call.
            step =>
            {
                if (succeeded)
                {
                    step.Result = new Dictionary<string, object?>
                    {
                        ["rowCount"] = value,
                    };
                }
            });
        rows = value;
        return rc;
    }

    /// <summary>
    /// Read one SQLGetInfo information type. The buffer is interpreted as the
    /// C width the InfoType defines: a character string, an SQLUSMALLINT, an
    /// SQLUINTEGER, or an SQLULEN. <c>BufferLength</c> is recorded but only a
    /// character output uses it; the reference ignores it for the numeric
    /// widths. A <paramref name="nullInfoValue"/> call passes a null
    /// <c>InfoValuePtr</c>, which the reference defines as returning the length
    /// but no value. Outputs are recorded only for a successful call.
    /// </summary>
    internal short GetInfo(
        IntPtr connection,
        ushort infoType,
        short bufferLength,
        bool nullInfoValue = false,
        string[]? match = null,
        string? infoTypeName = null)
    {
        InfoShape shape = infoType switch
        {
            Odbc.SQL_GETDATA_EXTENSIONS
                or Odbc.SQL_SCROLL_OPTIONS
                or Odbc.SQL_SCROLL_CONCURRENCY
                or Odbc.SQL_FETCH_DIRECTION
                or Odbc.SQL_STATIC_SENSITIVITY
                or Odbc.SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1
                or Odbc.SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2
                or Odbc.SQL_STATIC_CURSOR_ATTRIBUTES1
                or Odbc.SQL_STATIC_CURSOR_ATTRIBUTES2
                or Odbc.SQL_KEYSET_CURSOR_ATTRIBUTES1
                or Odbc.SQL_KEYSET_CURSOR_ATTRIBUTES2
                or Odbc.SQL_DYNAMIC_CURSOR_ATTRIBUTES1
                or Odbc.SQL_DYNAMIC_CURSOR_ATTRIBUTES2
                or Odbc.SQL_STRING_FUNCTIONS
                or Odbc.SQL_ASYNC_MODE
                or Odbc.SQL_BOOKMARK_PERSISTENCE
                // Capability bitmasks and plain SQLUINTEGER values.
                or Odbc.SQL_CONVERT_FUNCTIONS
                or Odbc.SQL_NUMERIC_FUNCTIONS
                or Odbc.SQL_SYSTEM_FUNCTIONS
                or Odbc.SQL_TIMEDATE_FUNCTIONS
                or Odbc.SQL_TIMEDATE_ADD_INTERVALS
                or Odbc.SQL_TIMEDATE_DIFF_INTERVALS
                or Odbc.SQL_OJ_CAPABILITIES
                or Odbc.SQL_SQL92_RELATIONAL_JOIN_OPERATORS
                or Odbc.SQL_SQL92_VALUE_EXPRESSIONS
                or Odbc.SQL_SQL_CONFORMANCE
                or Odbc.SQL_ODBC_INTERFACE_CONFORMANCE
                or Odbc.SQL_CATALOG_USAGE
                or Odbc.SQL_SCHEMA_USAGE
                or Odbc.SQL_CONVERT_BIGINT
                or Odbc.SQL_CONVERT_BINARY
                or Odbc.SQL_CONVERT_BIT
                or Odbc.SQL_CONVERT_CHAR
                or Odbc.SQL_CONVERT_DATE
                or Odbc.SQL_CONVERT_DECIMAL
                or Odbc.SQL_CONVERT_DOUBLE
                or Odbc.SQL_CONVERT_FLOAT
                or Odbc.SQL_CONVERT_INTEGER
                or Odbc.SQL_CONVERT_LONGVARCHAR
                or Odbc.SQL_CONVERT_NUMERIC
                or Odbc.SQL_CONVERT_REAL
                or Odbc.SQL_CONVERT_SMALLINT
                or Odbc.SQL_CONVERT_TIME
                or Odbc.SQL_CONVERT_TIMESTAMP
                or Odbc.SQL_CONVERT_TINYINT
                or Odbc.SQL_CONVERT_VARBINARY
                or Odbc.SQL_CONVERT_VARCHAR
                or Odbc.SQL_CONVERT_LONGVARBINARY
                or Odbc.SQL_CONVERT_WCHAR
                or Odbc.SQL_CONVERT_INTERVAL_DAY_TIME
                or Odbc.SQL_CONVERT_INTERVAL_YEAR_MONTH
                or Odbc.SQL_CONVERT_WLONGVARCHAR
                or Odbc.SQL_CONVERT_WVARCHAR
                or Odbc.SQL_CONVERT_GUID => InfoShape.UInteger,
            // SQL_ACTIVE_STATEMENTS and SQL_MAX_CONCURRENT_ACTIVITIES are the
            // same ODBC value (1), so one arm covers both.
            Odbc.SQL_MAX_CONCURRENT_ACTIVITIES
                or Odbc.SQL_TXN_CAPABLE
                or Odbc.SQL_MAX_DRIVER_CONNECTIONS
                or Odbc.SQL_CURSOR_COMMIT_BEHAVIOR
                or Odbc.SQL_CURSOR_ROLLBACK_BEHAVIOR
                // Capability SQLUSMALLINT values.
                or Odbc.SQL_GROUP_BY
                or Odbc.SQL_MAX_COLUMNS_IN_GROUP_BY
                or Odbc.SQL_MAX_COLUMNS_IN_ORDER_BY
                or Odbc.SQL_MAX_COLUMNS_IN_SELECT
                or Odbc.SQL_MAX_IDENTIFIER_LEN
                or Odbc.SQL_CATALOG_LOCATION
                or Odbc.SQL_MAX_CATALOG_NAME_LEN
                or Odbc.SQL_MAX_SCHEMA_NAME_LEN
                or Odbc.SQL_MAX_TABLE_NAME_LEN
                or Odbc.SQL_MAX_COLUMN_NAME_LEN => InfoShape.UShort,
            // SQL_DRIVER_HDBC is the only SQLULEN information type a scenario
            // can ask for; the Driver Manager implements it alone.
            Odbc.SQL_DRIVER_HDBC => InfoShape.Size,
            _ => InfoShape.Character,
        };
        int allocation = nullInfoValue
            ? 0
            : shape switch
            {
                InfoShape.Character => Math.Max((int)bufferLength, 1),
                InfoShape.UShort => sizeof(ushort),
                InfoShape.Size => sizeof(ulong),
                _ => sizeof(uint),
            };
        IntPtr buffer = nullInfoValue ? IntPtr.Zero : AllocateZeroed(allocation);
        short stringLength = 0;
        bool succeeded = false;
        try
        {
            Dictionary<string, object?> args = Args(
                ("handle", NameOf(connection)),
                ("infoType", (int)infoType),
                // The two activity-limit names share one numeric value, so the
                // caller may record which alias it intended for the replay
                // decoder; otherwise the canonical name is recorded.
                ("infoTypeName", infoTypeName ?? InfoTypeName(infoType)),
                ("bufferLength", (int)bufferLength));
            if (nullInfoValue)
            {
                args["infoValue"] = "null";
            }
            return Run(
                "get_info",
                "SQLGetInfo",
                args,
                "assert",
                match ?? ["return"],
                () =>
                {
                    short code = Odbc.SQLGetInfo(
                        connection,
                        infoType,
                        buffer,
                        bufferLength,
                        out stringLength);
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_DBC,
                // A null handle is screened by the Driver Manager and has no
                // driver diagnostic; Run records the return only.
                connection,
                step =>
                {
                    if (!succeeded)
                    {
                        return;
                    }
                    Dictionary<string, object?> result = new();
                    if (!nullInfoValue)
                    {
                        if (shape == InfoShape.Character)
                        {
                            result["text"] = ReadNullTerminatedAnsi(buffer, allocation);
                        }
                        else if (shape == InfoShape.UShort)
                        {
                            result["value"] = (int)(ushort)Marshal.ReadInt16(buffer);
                        }
                        else if (shape == InfoShape.Size)
                        {
                            result["value"] = Marshal.ReadInt64(buffer);
                        }
                        else
                        {
                            result["value"] = (long)(uint)Marshal.ReadInt32(buffer);
                        }
                    }
                    result["stringLength"] = (int)stringLength;
                    step.Result = result;
                });
        }
        finally
        {
            if (buffer != IntPtr.Zero)
            {
                Marshal.FreeHGlobal(buffer);
            }
        }
    }

    /// <summary>
    /// Report whether the driver supports one ODBC function. An individual
    /// <paramref name="functionId"/> reads one SQLUSMALLINT and records
    /// <c>supported</c> (0/1) plus its symbolic name;
    /// <c>SQL_API_ODBC3_ALL_FUNCTIONS</c> reads the
    /// <c>SQL_API_ODBC3_ALL_FUNCTIONS_SIZE</c>-word bitmap and
    /// <c>SQL_API_ALL_FUNCTIONS</c> the 100-element ODBC 2.x array, recording
    /// the supported symbols in ascending FunctionId order (never the raw
    /// array). The values are driver-specific and are captured for reference
    /// only. Outputs are recorded only for a successful call.
    /// </summary>
    internal short GetFunctions(
        IntPtr connection,
        ushort functionId,
        string[]? match = null)
    {
        bool odbc3All = functionId == Odbc.SQL_API_ODBC3_ALL_FUNCTIONS;
        bool allFunctions = functionId == Odbc.SQL_API_ALL_FUNCTIONS;
        bool arrayCall = odbc3All || allFunctions;
        int elements = odbc3All
            ? Odbc.SQL_API_ODBC3_ALL_FUNCTIONS_SIZE
            : allFunctions ? 100 : 1;
        IntPtr supported = AllocateZeroed(elements * sizeof(ushort));
        bool succeeded = false;
        try
        {
            Dictionary<string, object?> args = Args(
                ("handle", NameOf(connection)),
                ("functionId", (int)functionId),
                ("functionName", FunctionIdName(functionId)));
            if (arrayCall)
            {
                args["array"] = odbc3All
                    ? "SQL_API_ODBC3_ALL_FUNCTIONS"
                    : "SQL_API_ALL_FUNCTIONS";
            }
            return Run(
                "get_functions",
                "SQLGetFunctions",
                args,
                "assert",
                match ?? ["return"],
                () =>
                {
                    short code = Odbc.SQLGetFunctions(connection, functionId, supported);
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_DBC,
                // A null handle is screened by the Driver Manager and has no
                // driver diagnostic; Run records the return only.
                connection,
                step =>
                {
                    if (!succeeded)
                    {
                        return;
                    }
                    step.Result = arrayCall
                        ? FunctionArrayResult(supported, odbc3All)
                        : IndividualFunctionResult(supported);
                });
        }
        finally
        {
            Marshal.FreeHGlobal(supported);
        }
    }

    /// <summary>One SQLUSMALLINT: SQL_TRUE/SQL_FALSE and its symbol.</summary>
    private static Dictionary<string, object?> IndividualFunctionResult(IntPtr supported)
    {
        ushort value = (ushort)Marshal.ReadInt16(supported);
        return new Dictionary<string, object?>
        {
            ["supported"] = (int)value,
            ["supportedName"] = value == Odbc.SQL_TRUE ? "SQL_TRUE" : "SQL_FALSE",
        };
    }

    /// <summary>
    /// The compact, deterministic summary of an all-functions output: the
    /// supported function symbols in ascending FunctionId order. The ODBC3
    /// form is a 4,000-bit bitmap indexed by FunctionId (word = id &gt;&gt; 4,
    /// bit = id &amp; 0xF); the ODBC 2.x form is a 100-element array indexed
    /// directly by FunctionId.
    /// </summary>
    private static Dictionary<string, object?> FunctionArrayResult(
        IntPtr supported,
        bool odbc3All)
    {
        List<string> functions = new();
        if (odbc3All)
        {
            int bits = Odbc.SQL_API_ODBC3_ALL_FUNCTIONS_SIZE * 16;
            for (int function = 0; function < bits; function++)
            {
                ushort word = (ushort)Marshal.ReadInt16(supported, (function >> 4) * 2);
                if ((word & (1 << (function & 0x000F))) != 0)
                {
                    functions.Add(FunctionIdName((ushort)function));
                }
            }
        }
        else
        {
            for (int function = 0; function < 100; function++)
            {
                ushort value = (ushort)Marshal.ReadInt16(supported, function * 2);
                if (value == Odbc.SQL_TRUE)
                {
                    functions.Add(FunctionIdName((ushort)function));
                }
            }
        }
        return new Dictionary<string, object?>
        {
            ["supportedFunctions"] = functions,
            ["supportedCount"] = functions.Count,
        };
    }

    // The seven ODBC SQL types this driver slice reports from SQLGetTypeInfo.
    // The helper records only these rows (plus the total row count and the
    // distinct DATA_TYPE values) so the capture stays compact and the
    // server-specific rows of the other types are not carried into the
    // fixture.
    private static readonly int[] BasicTypeCodes =
    [
        Odbc.SQL_DECIMAL,
        Odbc.SQL_INTEGER,
        Odbc.SQL_DOUBLE,
        Odbc.SQL_VARCHAR,
        Odbc.SQL_TYPE_TIMESTAMP,
        Odbc.SQL_BIT,
        Odbc.SQL_WVARCHAR,
    ];

    /// <summary>
    /// Call SQLGetTypeInfo. The step records the handle, the numeric
    /// <c>DataType</c>, its symbol, and (for <c>SQL_ALL_TYPES</c>) that flag.
    /// On success the helper reads the returned catalog result set with
    /// SQLNumResultCols/SQLDescribeCol/SQLFetch/SQLGetData -- the same way the
    /// query tier reads a result -- and records the column definitions (the
    /// reference's 19 plus any driver-defined extras) and the basic-type rows
    /// for reference. Those reads are not steps and
    /// are not asserted; a scenario that wants to exercise the cursor itself
    /// passes <paramref name="readResult"/> false so the helper leaves the
    /// cursor untouched. A null-handle scenario names the handle it passed.
    /// </summary>
    internal short GetTypeInfo(
        IntPtr statement,
        short dataType,
        string[]? match = null,
        bool readResult = true,
        string? handleName = null)
    {
        bool succeeded = false;
        Dictionary<string, object?> args = Args(
            ("handle", handleName ?? NameOf(statement)),
            ("dataType", (int)dataType),
            ("dataTypeName", DataTypeName(dataType)));
        if (dataType == Odbc.SQL_ALL_TYPES)
        {
            args["sqlAllTypes"] = true;
        }
        return Run(
            "get_type_info",
            "SQLGetTypeInfo",
            args,
            "assert",
            match ?? ["return"],
            () =>
            {
                short code = Odbc.SQLGetTypeInfo(statement, dataType);
                succeeded = Succeeded(code);
                return code;
            },
            Odbc.SQL_HANDLE_STMT,
            statement,
            step =>
            {
                if (readResult && succeeded)
                {
                    step.Result = TypeInfoResult(statement);
                }
            });
    }

    /// <summary>
    /// Call SQLTables with the four filters. Each filter is a null pointer
    /// (no constraint), a NUL-terminated buffer with <c>SQL_NTS</c>, or an
    /// explicit character length; the step args record the kind and text so a
    /// replay can rebuild the exact call. On success the helper reads the
    /// returned catalog result set with
    /// SQLNumResultCols/SQLDescribeCol/SQLFetch/SQLGetData -- outside the
    /// recorded steps -- and stores a compact, deterministic summary. Those
    /// values are backend-specific and reference-only; no scenario matches
    /// <c>result</c>. A scenario that wants to exercise the cursor itself
    /// passes <paramref name="readResult"/> false so the helper leaves it
    /// untouched.
    /// </summary>
    internal short GetTables(
        IntPtr statement,
        TableFilter catalog,
        TableFilter schema,
        TableFilter table,
        TableFilter tableType,
        string[]? match = null,
        bool readResult = true,
        string? handleName = null)
    {
        IntPtr catalogBuffer = IntPtr.Zero;
        IntPtr schemaBuffer = IntPtr.Zero;
        IntPtr tableBuffer = IntPtr.Zero;
        IntPtr typeBuffer = IntPtr.Zero;
        bool succeeded = false;
        try
        {
            catalogBuffer = MarshalFilter(catalog);
            schemaBuffer = MarshalFilter(schema);
            tableBuffer = MarshalFilter(table);
            typeBuffer = MarshalFilter(tableType);
            Dictionary<string, object?> args = Args(
                ("handle", handleName ?? NameOf(statement)));
            AddFilter(args, "catalog", catalog);
            AddFilter(args, "schema", schema);
            AddFilter(args, "table", table);
            AddFilter(args, "tableType", tableType);
            return Run(
                "sql_tables",
                "SQLTables",
                args,
                "assert",
                match ?? ["return"],
                () =>
                {
                    short code = Odbc.SQLTables(
                        statement,
                        catalogBuffer,
                        catalog.Length,
                        schemaBuffer,
                        schema.Length,
                        tableBuffer,
                        table.Length,
                        typeBuffer,
                        tableType.Length);
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_STMT,
                statement,
                step =>
                {
                    if (readResult && succeeded)
                    {
                        step.Result = TablesResult(statement);
                    }
                });
        }
        finally
        {
            FreeFilter(catalogBuffer);
            FreeFilter(schemaBuffer);
            FreeFilter(tableBuffer);
            FreeFilter(typeBuffer);
        }
    }

    /// <summary>
    /// Call SQLColumns with the four filters. Each filter is a null pointer
    /// (no constraint), a NUL-terminated buffer with <c>SQL_NTS</c>, or an
    /// explicit character length; the step args record the kind and text so a
    /// replay can rebuild the exact call. On success the helper reads the
    /// returned catalog result set with
    /// SQLNumResultCols/SQLDescribeCol/SQLFetch/SQLGetData -- outside the
    /// recorded steps -- and stores a compact, deterministic summary. Those
    /// values are backend-specific and reference-only; no scenario matches
    /// <c>result</c>. A scenario that wants to exercise the cursor itself
    /// passes <paramref name="readResult"/> false so the helper leaves it
    /// untouched.
    /// </summary>
    internal short GetColumns(
        IntPtr statement,
        TableFilter catalog,
        TableFilter schema,
        TableFilter table,
        TableFilter column,
        string[]? match = null,
        bool readResult = true,
        string? handleName = null)
    {
        IntPtr catalogBuffer = IntPtr.Zero;
        IntPtr schemaBuffer = IntPtr.Zero;
        IntPtr tableBuffer = IntPtr.Zero;
        IntPtr columnBuffer = IntPtr.Zero;
        bool succeeded = false;
        try
        {
            catalogBuffer = MarshalFilter(catalog);
            schemaBuffer = MarshalFilter(schema);
            tableBuffer = MarshalFilter(table);
            columnBuffer = MarshalFilter(column);
            Dictionary<string, object?> args = Args(
                ("handle", handleName ?? NameOf(statement)));
            AddFilter(args, "catalog", catalog);
            AddFilter(args, "schema", schema);
            AddFilter(args, "table", table);
            AddFilter(args, "column", column);
            return Run(
                "sql_columns",
                "SQLColumns",
                args,
                "assert",
                match ?? ["return"],
                () =>
                {
                    short code = Odbc.SQLColumns(
                        statement,
                        catalogBuffer,
                        catalog.Length,
                        schemaBuffer,
                        schema.Length,
                        tableBuffer,
                        table.Length,
                        columnBuffer,
                        column.Length);
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_STMT,
                statement,
                step =>
                {
                    if (readResult && succeeded)
                    {
                        step.Result = ColumnsResult(statement);
                    }
                });
        }
        finally
        {
            FreeFilter(catalogBuffer);
            FreeFilter(schemaBuffer);
            FreeFilter(tableBuffer);
            FreeFilter(columnBuffer);
        }
    }

    /// <summary>
    /// Call SQLPrimaryKeys with the three filters. Each filter is a null
    /// pointer, a NUL-terminated buffer with <c>SQL_NTS</c>, or an explicit
    /// character length; the step args record the kind and text so a replay can
    /// rebuild the exact call. Unlike SQLTables/SQLColumns, TableName is
    /// required by the reference and is a literal value, not a search pattern.
    /// On success the helper reads the returned primary-key result set with
    /// SQLNumResultCols/SQLDescribeCol/SQLFetch/SQLGetData -- outside the
    /// recorded steps -- and stores a compact, deterministic summary. Those
    /// values are backend-specific and reference-only; no scenario matches
    /// <c>result</c>. A scenario that wants to exercise the cursor itself
    /// passes <paramref name="readResult"/> false so the helper leaves it
    /// untouched.
    /// </summary>
    internal short GetPrimaryKeys(
        IntPtr statement,
        TableFilter catalog,
        TableFilter schema,
        TableFilter table,
        string[]? match = null,
        bool readResult = true,
        string? handleName = null)
    {
        IntPtr catalogBuffer = IntPtr.Zero;
        IntPtr schemaBuffer = IntPtr.Zero;
        IntPtr tableBuffer = IntPtr.Zero;
        bool succeeded = false;
        try
        {
            catalogBuffer = MarshalFilter(catalog);
            schemaBuffer = MarshalFilter(schema);
            tableBuffer = MarshalFilter(table);
            Dictionary<string, object?> args = Args(
                ("handle", handleName ?? NameOf(statement)));
            AddFilter(args, "catalog", catalog);
            AddFilter(args, "schema", schema);
            AddFilter(args, "table", table);
            return Run(
                "sql_primary_keys",
                "SQLPrimaryKeys",
                args,
                "assert",
                match ?? ["return"],
                () =>
                {
                    short code = Odbc.SQLPrimaryKeys(
                        statement,
                        catalogBuffer,
                        catalog.Length,
                        schemaBuffer,
                        schema.Length,
                        tableBuffer,
                        table.Length);
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_STMT,
                statement,
                step =>
                {
                    if (readResult && succeeded)
                    {
                        step.Result = PrimaryKeysResult(statement);
                    }
                });
        }
        finally
        {
            FreeFilter(catalogBuffer);
            FreeFilter(schemaBuffer);
            FreeFilter(tableBuffer);
        }
    }

    /// <summary>
    /// Call SQLForeignKeys with the six filters. Each filter is a null pointer,
    /// a NUL-terminated buffer with <c>SQL_NTS</c>, or an explicit character
    /// length; the step args record the kind and text so a replay can rebuild
    /// the exact call. PKTableName and FKTableName are literal values, not
    /// search patterns, and may be null only together (the reference's HY009).
    /// On success the helper reads the returned foreign-key result set with
    /// SQLNumResultCols/SQLDescribeCol/SQLFetch/SQLGetData -- outside the
    /// recorded steps -- and stores a compact, deterministic summary. Those
    /// values are backend-specific and reference-only; no scenario matches
    /// <c>result</c>. A scenario that wants to exercise the cursor itself
    /// passes <paramref name="readResult"/> false so the helper leaves it
    /// untouched.
    /// </summary>
    internal short GetForeignKeys(
        IntPtr statement,
        TableFilter pkCatalog,
        TableFilter pkSchema,
        TableFilter pkTable,
        TableFilter fkCatalog,
        TableFilter fkSchema,
        TableFilter fkTable,
        string[]? match = null,
        bool readResult = true,
        string? handleName = null)
    {
        IntPtr pkCatalogBuffer = IntPtr.Zero;
        IntPtr pkSchemaBuffer = IntPtr.Zero;
        IntPtr pkTableBuffer = IntPtr.Zero;
        IntPtr fkCatalogBuffer = IntPtr.Zero;
        IntPtr fkSchemaBuffer = IntPtr.Zero;
        IntPtr fkTableBuffer = IntPtr.Zero;
        bool succeeded = false;
        try
        {
            pkCatalogBuffer = MarshalFilter(pkCatalog);
            pkSchemaBuffer = MarshalFilter(pkSchema);
            pkTableBuffer = MarshalFilter(pkTable);
            fkCatalogBuffer = MarshalFilter(fkCatalog);
            fkSchemaBuffer = MarshalFilter(fkSchema);
            fkTableBuffer = MarshalFilter(fkTable);
            Dictionary<string, object?> args = Args(
                ("handle", handleName ?? NameOf(statement)));
            AddFilter(args, "pkCatalog", pkCatalog);
            AddFilter(args, "pkSchema", pkSchema);
            AddFilter(args, "pkTable", pkTable);
            AddFilter(args, "fkCatalog", fkCatalog);
            AddFilter(args, "fkSchema", fkSchema);
            AddFilter(args, "fkTable", fkTable);
            return Run(
                "sql_foreign_keys",
                "SQLForeignKeys",
                args,
                "assert",
                match ?? ["return"],
                () =>
                {
                    short code = Odbc.SQLForeignKeys(
                        statement,
                        pkCatalogBuffer,
                        pkCatalog.Length,
                        pkSchemaBuffer,
                        pkSchema.Length,
                        pkTableBuffer,
                        pkTable.Length,
                        fkCatalogBuffer,
                        fkCatalog.Length,
                        fkSchemaBuffer,
                        fkSchema.Length,
                        fkTableBuffer,
                        fkTable.Length);
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_STMT,
                statement,
                step =>
                {
                    if (readResult && succeeded)
                    {
                        step.Result = ForeignKeysResult(statement);
                    }
                });
        }
        finally
        {
            FreeFilter(pkCatalogBuffer);
            FreeFilter(pkSchemaBuffer);
            FreeFilter(pkTableBuffer);
            FreeFilter(fkCatalogBuffer);
            FreeFilter(fkSchemaBuffer);
            FreeFilter(fkTableBuffer);
        }
    }

    /// <summary>
    /// Call SQLStatistics with the three name filters, the index type
    /// (<paramref name="unique"/>), and the accuracy option
    /// (<paramref name="reserved"/>). Each name is a null pointer, a
    /// NUL-terminated buffer with <c>SQL_NTS</c>, or an explicit character
    /// length; the step args record the kind and text so a replay can rebuild
    /// the exact call. TableName is required, and all three names are literal
    /// values, not search patterns. On success the helper reads the returned
    /// statistics result set with SQLNumResultCols/SQLDescribeCol/SQLFetch/
    /// SQLGetData -- outside the recorded steps -- and stores a compact,
    /// deterministic summary. Those values are backend-specific and
    /// reference-only; no scenario matches <c>result</c>. A scenario that wants
    /// to exercise the cursor itself passes <paramref name="readResult"/> false
    /// so the helper leaves it untouched.
    /// </summary>
    internal short GetStatistics(
        IntPtr statement,
        TableFilter catalog,
        TableFilter schema,
        TableFilter table,
        ushort unique,
        ushort reserved,
        string[]? match = null,
        bool readResult = true,
        string? handleName = null)
    {
        IntPtr catalogBuffer = IntPtr.Zero;
        IntPtr schemaBuffer = IntPtr.Zero;
        IntPtr tableBuffer = IntPtr.Zero;
        bool succeeded = false;
        try
        {
            catalogBuffer = MarshalFilter(catalog);
            schemaBuffer = MarshalFilter(schema);
            tableBuffer = MarshalFilter(table);
            Dictionary<string, object?> args = Args(
                ("handle", handleName ?? NameOf(statement)));
            AddFilter(args, "catalog", catalog);
            AddFilter(args, "schema", schema);
            AddFilter(args, "table", table);
            args["unique"] = StatisticsUniqueName(unique);
            args["reserved"] = StatisticsReservedName(reserved);
            return Run(
                "sql_statistics",
                "SQLStatistics",
                args,
                "assert",
                match ?? ["return"],
                () =>
                {
                    short code = Odbc.SQLStatistics(
                        statement,
                        catalogBuffer,
                        catalog.Length,
                        schemaBuffer,
                        schema.Length,
                        tableBuffer,
                        table.Length,
                        unique,
                        reserved);
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_STMT,
                statement,
                step =>
                {
                    if (readResult && succeeded)
                    {
                        step.Result = StatisticsResult(statement);
                    }
                });
        }
        finally
        {
            FreeFilter(catalogBuffer);
            FreeFilter(schemaBuffer);
            FreeFilter(tableBuffer);
        }
    }

    /// <summary>
    /// Call SQLSpecialColumns with the three name filters, the identifier type,
    /// and the scope/nullability requests. Each name is a null pointer, a
    /// NUL-terminated buffer with <c>SQL_NTS</c>, or an explicit character
    /// length; the step args record the kind and text so a replay can rebuild
    /// the exact call. TableName is required, and all three names are literal
    /// values, not search patterns. On success the helper reads the returned
    /// eight-column result set with SQLNumResultCols/SQLDescribeCol/SQLFetch/
    /// SQLGetData -- outside the recorded steps -- and stores a compact,
    /// deterministic summary. Those values are backend-specific and
    /// reference-only; no scenario matches <c>result</c>. A scenario that wants
    /// to exercise the cursor itself passes <paramref name="readResult"/> false
    /// so the helper leaves it untouched.
    /// </summary>
    internal short GetSpecialColumns(
        IntPtr statement,
        short identifierType,
        TableFilter catalog,
        TableFilter schema,
        TableFilter table,
        short scope,
        short nullable,
        string[]? match = null,
        bool readResult = true,
        string? handleName = null)
    {
        IntPtr catalogBuffer = IntPtr.Zero;
        IntPtr schemaBuffer = IntPtr.Zero;
        IntPtr tableBuffer = IntPtr.Zero;
        bool succeeded = false;
        try
        {
            catalogBuffer = MarshalFilter(catalog);
            schemaBuffer = MarshalFilter(schema);
            tableBuffer = MarshalFilter(table);
            Dictionary<string, object?> args = Args(
                ("handle", handleName ?? NameOf(statement)));
            args["identifierType"] = IdentifierTypeName(identifierType);
            AddFilter(args, "catalog", catalog);
            AddFilter(args, "schema", schema);
            AddFilter(args, "table", table);
            args["scope"] = ScopeName(scope);
            args["nullable"] = NullableName(nullable);
            return Run(
                "sql_special_columns",
                "SQLSpecialColumns",
                args,
                "assert",
                match ?? ["return"],
                () =>
                {
                    short code = Odbc.SQLSpecialColumns(
                        statement,
                        identifierType,
                        catalogBuffer,
                        catalog.Length,
                        schemaBuffer,
                        schema.Length,
                        tableBuffer,
                        table.Length,
                        scope,
                        nullable);
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_STMT,
                statement,
                step =>
                {
                    if (readResult && succeeded)
                    {
                        step.Result = SpecialColumnsResult(statement);
                    }
                });
        }
        finally
        {
            FreeFilter(catalogBuffer);
            FreeFilter(schemaBuffer);
            FreeFilter(tableBuffer);
        }
    }

    /// <summary>
    /// Call SQLProcedures with the three filters. Each filter is a null
    /// pointer, a NUL-terminated buffer with <c>SQL_NTS</c>, or an explicit
    /// character length; the step args record the kind and text so a replay can
    /// rebuild the exact call. CatalogName is a literal value; SchemaName and
    /// ProcName are string search patterns. On success the helper reads the
    /// returned procedure result set with SQLNumResultCols/SQLDescribeCol/
    /// SQLFetch/SQLGetData -- outside the recorded steps -- and stores a
    /// compact, deterministic summary. Those values are backend-specific and
    /// reference-only; no scenario matches <c>result</c>. A scenario that wants
    /// to exercise the cursor itself passes <paramref name="readResult"/> false
    /// so the helper leaves it untouched.
    /// </summary>
    internal short GetProcedures(
        IntPtr statement,
        TableFilter catalog,
        TableFilter schema,
        TableFilter proc,
        string[]? match = null,
        bool readResult = true,
        string? handleName = null)
    {
        IntPtr catalogBuffer = IntPtr.Zero;
        IntPtr schemaBuffer = IntPtr.Zero;
        IntPtr procBuffer = IntPtr.Zero;
        bool succeeded = false;
        try
        {
            catalogBuffer = MarshalFilter(catalog);
            schemaBuffer = MarshalFilter(schema);
            procBuffer = MarshalFilter(proc);
            Dictionary<string, object?> args = Args(
                ("handle", handleName ?? NameOf(statement)));
            AddFilter(args, "catalog", catalog);
            AddFilter(args, "schema", schema);
            AddFilter(args, "proc", proc);
            return Run(
                "sql_procedures",
                "SQLProcedures",
                args,
                "assert",
                match ?? ["return"],
                () =>
                {
                    short code = Odbc.SQLProcedures(
                        statement,
                        catalogBuffer,
                        catalog.Length,
                        schemaBuffer,
                        schema.Length,
                        procBuffer,
                        proc.Length);
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_STMT,
                statement,
                step =>
                {
                    if (readResult && succeeded)
                    {
                        step.Result = ProceduresResult(statement);
                    }
                });
        }
        finally
        {
            FreeFilter(catalogBuffer);
            FreeFilter(schemaBuffer);
            FreeFilter(procBuffer);
        }
    }

    /// <summary>
    /// Call SQLProcedureColumns with the four filters. Each filter is a null
    /// pointer, a NUL-terminated buffer with <c>SQL_NTS</c>, or an explicit
    /// character length; the step args record the kind and text so a replay can
    /// rebuild the exact call. CatalogName is a literal value; SchemaName,
    /// ProcName, and ColumnName are string search patterns, and all four names
    /// may be null. On success the helper reads the returned procedure-column
    /// result set with SQLNumResultCols/SQLDescribeCol/SQLFetch/SQLGetData --
    /// outside the recorded steps -- and stores a compact, deterministic
    /// summary. Those values are backend-specific and reference-only; no
    /// scenario matches <c>result</c>. A scenario that wants to exercise the
    /// cursor itself passes <paramref name="readResult"/> false so the helper
    /// leaves it untouched.
    /// </summary>
    internal short GetProcedureColumns(
        IntPtr statement,
        TableFilter catalog,
        TableFilter schema,
        TableFilter proc,
        TableFilter column,
        string[]? match = null,
        bool readResult = true,
        string? handleName = null)
    {
        IntPtr catalogBuffer = IntPtr.Zero;
        IntPtr schemaBuffer = IntPtr.Zero;
        IntPtr procBuffer = IntPtr.Zero;
        IntPtr columnBuffer = IntPtr.Zero;
        bool succeeded = false;
        try
        {
            catalogBuffer = MarshalFilter(catalog);
            schemaBuffer = MarshalFilter(schema);
            procBuffer = MarshalFilter(proc);
            columnBuffer = MarshalFilter(column);
            Dictionary<string, object?> args = Args(
                ("handle", handleName ?? NameOf(statement)));
            AddFilter(args, "catalog", catalog);
            AddFilter(args, "schema", schema);
            AddFilter(args, "proc", proc);
            AddFilter(args, "column", column);
            return Run(
                "sql_procedure_columns",
                "SQLProcedureColumns",
                args,
                "assert",
                match ?? ["return"],
                () =>
                {
                    short code = Odbc.SQLProcedureColumns(
                        statement,
                        catalogBuffer,
                        catalog.Length,
                        schemaBuffer,
                        schema.Length,
                        procBuffer,
                        proc.Length,
                        columnBuffer,
                        column.Length);
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_STMT,
                statement,
                step =>
                {
                    if (readResult && succeeded)
                    {
                        step.Result = ProcedureColumnsResult(statement);
                    }
                });
        }
        finally
        {
            FreeFilter(catalogBuffer);
            FreeFilter(schemaBuffer);
            FreeFilter(procBuffer);
            FreeFilter(columnBuffer);
        }
    }

    /// <summary>
    /// Call SQLTablePrivileges with the three filters. Each filter is a null
    /// pointer, a NUL-terminated buffer with <c>SQL_NTS</c>, or an explicit
    /// character length; the step args record the kind and text so a replay can
    /// rebuild the exact call. CatalogName is a literal value; SchemaName and
    /// TableName are string search patterns, and all three names may be null.
    /// SQL_ATTR_METADATA_ID is SQL_FALSE by default (and the baseline never
    /// sets it), so every name is an ordinary argument and a null pointer is
    /// unconstrained. On success the helper reads the returned table-privilege
    /// result set with SQLNumResultCols/SQLDescribeCol/SQLFetch/SQLGetData --
    /// outside the recorded steps -- and stores a compact, deterministic
    /// summary. Those values are backend-specific and reference-only; no
    /// scenario matches <c>result</c>. A scenario that wants to exercise the
    /// cursor itself passes <paramref name="readResult"/> false so the helper
    /// leaves it untouched.
    /// </summary>
    internal short GetTablePrivileges(
        IntPtr statement,
        TableFilter catalog,
        TableFilter schema,
        TableFilter table,
        string[]? match = null,
        bool readResult = true,
        string? handleName = null)
    {
        IntPtr catalogBuffer = IntPtr.Zero;
        IntPtr schemaBuffer = IntPtr.Zero;
        IntPtr tableBuffer = IntPtr.Zero;
        bool succeeded = false;
        try
        {
            catalogBuffer = MarshalFilter(catalog);
            schemaBuffer = MarshalFilter(schema);
            tableBuffer = MarshalFilter(table);
            Dictionary<string, object?> args = Args(
                ("handle", handleName ?? NameOf(statement)));
            AddFilter(args, "catalog", catalog);
            AddFilter(args, "schema", schema);
            AddFilter(args, "table", table);
            return Run(
                "sql_table_privileges",
                "SQLTablePrivileges",
                args,
                "assert",
                match ?? ["return"],
                () =>
                {
                    short code = Odbc.SQLTablePrivileges(
                        statement,
                        catalogBuffer,
                        catalog.Length,
                        schemaBuffer,
                        schema.Length,
                        tableBuffer,
                        table.Length);
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_STMT,
                statement,
                step =>
                {
                    if (readResult && succeeded)
                    {
                        step.Result = TablePrivilegesResult(statement);
                    }
                });
        }
        finally
        {
            FreeFilter(catalogBuffer);
            FreeFilter(schemaBuffer);
            FreeFilter(tableBuffer);
        }
    }

    /// <summary>
    /// Call SQLColumnPrivileges with the four filters. Each filter is a null
    /// pointer, a NUL-terminated buffer with <c>SQL_NTS</c>, or an explicit
    /// character length; the step args record the kind and text so a replay can
    /// rebuild the exact call. CatalogName, SchemaName, and TableName are
    /// literal values; ColumnName is a string search pattern. SQL_ATTR_METADATA_ID
    /// is SQL_FALSE by default (and the baseline never sets it), so every name is
    /// an ordinary argument. On success the helper reads the returned
    /// column-privilege result set with
    /// SQLNumResultCols/SQLDescribeCol/SQLFetch/SQLGetData -- outside the
    /// recorded steps -- and stores a compact, deterministic summary. Those
    /// values are backend-specific and reference-only; no scenario matches
    /// <c>result</c>. A scenario that wants to exercise the cursor itself passes
    /// <paramref name="readResult"/> false so the helper leaves it untouched.
    /// </summary>
    internal short GetColumnPrivileges(
        IntPtr statement,
        TableFilter catalog,
        TableFilter schema,
        TableFilter table,
        TableFilter column,
        string[]? match = null,
        bool readResult = true,
        string? handleName = null)
    {
        IntPtr catalogBuffer = IntPtr.Zero;
        IntPtr schemaBuffer = IntPtr.Zero;
        IntPtr tableBuffer = IntPtr.Zero;
        IntPtr columnBuffer = IntPtr.Zero;
        bool succeeded = false;
        try
        {
            catalogBuffer = MarshalFilter(catalog);
            schemaBuffer = MarshalFilter(schema);
            tableBuffer = MarshalFilter(table);
            columnBuffer = MarshalFilter(column);
            Dictionary<string, object?> args = Args(
                ("handle", handleName ?? NameOf(statement)));
            AddFilter(args, "catalog", catalog);
            AddFilter(args, "schema", schema);
            AddFilter(args, "table", table);
            AddFilter(args, "column", column);
            return Run(
                "sql_column_privileges",
                "SQLColumnPrivileges",
                args,
                "assert",
                match ?? ["return"],
                () =>
                {
                    short code = Odbc.SQLColumnPrivileges(
                        statement,
                        catalogBuffer,
                        catalog.Length,
                        schemaBuffer,
                        schema.Length,
                        tableBuffer,
                        table.Length,
                        columnBuffer,
                        column.Length);
                    succeeded = Succeeded(code);
                    return code;
                },
                Odbc.SQL_HANDLE_STMT,
                statement,
                step =>
                {
                    if (readResult && succeeded)
                    {
                        step.Result = ColumnPrivilegesResult(statement);
                    }
                });
        }
        finally
        {
            FreeFilter(catalogBuffer);
            FreeFilter(schemaBuffer);
            FreeFilter(tableBuffer);
            FreeFilter(columnBuffer);
        }
    }

    private static IntPtr MarshalFilter(TableFilter filter)
    {
        if (filter.Text is null)
        {
            return IntPtr.Zero;
        }
        byte[] bytes = Ansi(filter.Text);
        IntPtr buffer = Marshal.AllocHGlobal(bytes.Length);
        Marshal.Copy(bytes, 0, buffer, bytes.Length);
        return buffer;
    }

    private static void FreeFilter(IntPtr buffer)
    {
        if (buffer != IntPtr.Zero)
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    /// <summary>
    /// Record one filter: <c>null</c> for a null pointer, <c>nts</c> for a
    /// NUL-terminated buffer, or <c>explicit</c> with its character count.
    /// The text is recorded for the non-null kinds; an empty string is a valid
    /// zero-length pattern, distinct from a null pointer.
    /// </summary>
    private static void AddFilter(
        Dictionary<string, object?> args,
        string key,
        TableFilter filter)
    {
        if (filter.Text is null)
        {
            args[key] = "null";
            return;
        }
        args[key] = filter.Length == Odbc.SQL_NTS ? "nts" : "explicit";
        args[key + "Text"] = filter.Text;
        if (filter.Length != Odbc.SQL_NTS)
        {
            args[key + "Length"] = (int)filter.Length;
        }
    }

    // The two tables the CSV samples expose. The SQLTables capture keeps only
    // these rows, so the fixture stays compact and deterministic; the total
    // row count is still recorded and every value is reference-only.
    private static readonly string[] FixtureTables = ["customers", "orders"];

    // The two procedures the baseline loader creates. SQL Server returns
    // PROCEDURE_NAME as the driver's "name;group" identifier, so the summary
    // names include the ";1" group suffix. The SQLProcedures capture keeps only
    // these rows, so the fixture stays compact and deterministic; the total row
    // count is still recorded and every value is reference-only.
    private static readonly string[] FixtureProcedures = ["usp_customers;1", "usp_orders;1"];

    /// <summary>
    /// Read the SQLTables result set. The five reference columns are recorded
    /// in full (name, concise type, size, decimal digits, nullability) so a
    /// driver that adds or reorders columns is visible. Every row is counted;
    /// only rows for the sample catalog's tables are kept, with the reference
    /// columns TABLE_CAT, TABLE_SCHEM, TABLE_NAME, TABLE_TYPE, and REMARKS. A
    /// failing read records the return symbol instead.
    /// </summary>
    private static Dictionary<string, object?> TablesResult(IntPtr statement)
    {
        short countRc = Odbc.SQLNumResultCols(statement, out short columnCount);
        if (!Succeeded(countRc))
        {
            return new Dictionary<string, object?>
            {
                ["columnCountReturn"] = ReturnSymbol(countRc),
            };
        }

        List<Dictionary<string, object?>> columns = new();
        for (ushort column = 1; column <= (ushort)columnCount; column++)
        {
            columns.Add(CatalogColumn(statement, column));
        }

        int rowCount = 0;
        List<Dictionary<string, object?>> rows = new();
        while (true)
        {
            short fetchRc = Odbc.SQLFetch(statement);
            if (fetchRc == Odbc.SQL_NO_DATA)
            {
                break;
            }
            if (!Succeeded(fetchRc))
            {
                break;
            }
            rowCount++;
            string?[] cells = new string?[columnCount];
            for (ushort column = 1; column <= (ushort)columnCount; column++)
            {
                cells[column - 1] = ReadCatalogCell(statement, column);
            }
            // TABLE_NAME is column 3. Rows for other tables (system catalog
            // views and so on) contribute to rowCount only.
            if (columnCount >= 5
                && cells[2] is string tableName
                && FixtureTables.Contains(tableName))
            {
                rows.Add(new Dictionary<string, object?>
                {
                    ["tableCat"] = cells[0],
                    ["tableSchem"] = cells[1],
                    ["tableName"] = cells[2],
                    ["tableType"] = cells[3],
                    ["remarks"] = cells[4],
                });
            }
        }

        return new Dictionary<string, object?>
        {
            ["columnCount"] = (int)columnCount,
            ["columns"] = columns,
            ["rowCount"] = rowCount,
            ["rows"] = rows,
        };
    }

    /// <summary>
    /// Read the SQLGetTypeInfo result set. The column definitions are recorded
    /// in full (name, concise type, size, decimal digits, nullability); rows
    /// are read as ANSI text, and only rows whose DATA_TYPE is one of the seven
    /// basic types are kept. <c>rowCount</c> and <c>dataTypes</c> describe the
    /// whole result so an empty or server-specific result set is still
    /// visible. A failing read records the return symbol instead.
    /// </summary>
    private static Dictionary<string, object?> TypeInfoResult(IntPtr statement)
    {
        short countRc = Odbc.SQLNumResultCols(statement, out short columnCount);
        if (!Succeeded(countRc))
        {
            return new Dictionary<string, object?>
            {
                ["columnCountReturn"] = ReturnSymbol(countRc),
            };
        }

        List<Dictionary<string, object?>> columns = new();
        for (ushort column = 1; column <= (ushort)columnCount; column++)
        {
            columns.Add(CatalogColumn(statement, column));
        }

        int rowCount = 0;
        SortedSet<int> dataTypes = new();
        List<object?[]> rows = new();
        while (true)
        {
            short fetchRc = Odbc.SQLFetch(statement);
            if (fetchRc == Odbc.SQL_NO_DATA)
            {
                break;
            }
            if (!Succeeded(fetchRc))
            {
                break;
            }
            rowCount++;
            object?[] cells = new object?[columnCount];
            for (ushort column = 1; column <= (ushort)columnCount; column++)
            {
                cells[column - 1] = ReadCatalogCell(statement, column);
            }
            // Column 2 is DATA_TYPE. A malformed or NULL cell (which the
            // reference forbids) simply does not contribute a data type.
            if (columnCount >= 2
                && cells[1] is string dataTypeText
                && int.TryParse(
                    dataTypeText,
                    NumberStyles.Integer,
                    CultureInfo.InvariantCulture,
                    out int dataType))
            {
                dataTypes.Add(dataType);
                if (BasicTypeCodes.Contains(dataType))
                {
                    rows.Add(cells);
                }
            }
        }

        return new Dictionary<string, object?>
        {
            ["columnCount"] = (int)columnCount,
            ["columns"] = columns,
            ["rowCount"] = rowCount,
            ["dataTypes"] = dataTypes.ToList(),
            ["rows"] = rows,
        };
    }

    /// <summary>
    /// Read the SQLColumns result set. The eighteen reference columns are
    /// recorded in full (name, concise type, size, decimal digits,
    /// nullability) so a driver that reorders or drops a column is visible.
    /// Every row is counted; only rows for the sample catalog's tables are
    /// kept, as the eighteen reference fields as ANSI text. A failing read
    /// records the return symbol instead.
    /// </summary>
    private static Dictionary<string, object?> ColumnsResult(IntPtr statement)
    {
        short countRc = Odbc.SQLNumResultCols(statement, out short columnCount);
        if (!Succeeded(countRc))
        {
            return new Dictionary<string, object?>
            {
                ["columnCountReturn"] = ReturnSymbol(countRc),
            };
        }

        List<Dictionary<string, object?>> columns = new();
        for (ushort column = 1; column <= (ushort)columnCount; column++)
        {
            columns.Add(CatalogColumn(statement, column));
        }

        int rowCount = 0;
        List<Dictionary<string, object?>> rows = new();
        while (true)
        {
            short fetchRc = Odbc.SQLFetch(statement);
            if (fetchRc == Odbc.SQL_NO_DATA)
            {
                break;
            }
            if (!Succeeded(fetchRc))
            {
                break;
            }
            rowCount++;
            string?[] cells = new string?[columnCount];
            for (ushort column = 1; column <= (ushort)columnCount; column++)
            {
                cells[column - 1] = ReadCatalogCell(statement, column);
            }
            // TABLE_NAME is column 3. Rows for other tables (system catalog
            // views and so on) contribute to rowCount only.
            if (columnCount >= 4
                && cells[2] is string tableName
                && FixtureTables.Contains(tableName))
            {
                rows.Add(ColumnsRow(cells));
            }
        }

        return new Dictionary<string, object?>
        {
            ["columnCount"] = (int)columnCount,
            ["columns"] = columns,
            ["rowCount"] = rowCount,
            ["rows"] = rows,
        };
    }

    /// <summary>
    /// Project one SQLColumns row onto its eighteen reference fields. Values are
    /// read as ANSI text and are reference-only; the fixture never matches them.
    /// </summary>
    private static Dictionary<string, object?> ColumnsRow(string?[] cells)
    {
        string? Cell(int index) => index < cells.Length ? cells[index] : null;
        return new Dictionary<string, object?>
        {
            ["tableCat"] = Cell(0),
            ["tableSchem"] = Cell(1),
            ["tableName"] = Cell(2),
            ["columnName"] = Cell(3),
            ["dataType"] = Cell(4),
            ["typeName"] = Cell(5),
            ["columnSize"] = Cell(6),
            ["bufferLength"] = Cell(7),
            ["decimalDigits"] = Cell(8),
            ["numPrecRadix"] = Cell(9),
            ["nullable"] = Cell(10),
            ["remarks"] = Cell(11),
            ["columnDef"] = Cell(12),
            ["sqlDataType"] = Cell(13),
            ["sqlDatetimeSub"] = Cell(14),
            ["charOctetLength"] = Cell(15),
            ["ordinalPosition"] = Cell(16),
            ["isNullable"] = Cell(17),
        };
    }

    /// <summary>
    /// Read the SQLPrimaryKeys result set. The six reference columns are
    /// recorded in full (name, concise type, size, decimal digits,
    /// nullability) so a driver that reorders or drops a column is visible.
    /// Every row is counted; only rows for the sample catalog's tables are
    /// kept, as the six reference fields as ANSI text. A failing read records
    /// the return symbol instead.
    /// </summary>
    private static Dictionary<string, object?> PrimaryKeysResult(IntPtr statement)
    {
        short countRc = Odbc.SQLNumResultCols(statement, out short columnCount);
        if (!Succeeded(countRc))
        {
            return new Dictionary<string, object?>
            {
                ["columnCountReturn"] = ReturnSymbol(countRc),
            };
        }

        List<Dictionary<string, object?>> columns = new();
        for (ushort column = 1; column <= (ushort)columnCount; column++)
        {
            columns.Add(CatalogColumn(statement, column));
        }

        int rowCount = 0;
        List<Dictionary<string, object?>> rows = new();
        while (true)
        {
            short fetchRc = Odbc.SQLFetch(statement);
            if (fetchRc == Odbc.SQL_NO_DATA)
            {
                break;
            }
            if (!Succeeded(fetchRc))
            {
                break;
            }
            rowCount++;
            string?[] cells = new string?[columnCount];
            for (ushort column = 1; column <= (ushort)columnCount; column++)
            {
                cells[column - 1] = ReadCatalogCell(statement, column);
            }
            // TABLE_NAME is column 3. Rows for other tables (system catalog
            // views and so on) contribute to rowCount only.
            if (columnCount >= 6
                && cells[2] is string tableName
                && FixtureTables.Contains(tableName))
            {
                rows.Add(PrimaryKeysRow(cells));
            }
        }

        return new Dictionary<string, object?>
        {
            ["columnCount"] = (int)columnCount,
            ["columns"] = columns,
            ["rowCount"] = rowCount,
            ["rows"] = rows,
        };
    }

    /// <summary>
    /// Project one SQLPrimaryKeys row onto its six reference fields. Values are
    /// read as ANSI text and are reference-only; the fixture never matches them.
    /// </summary>
    private static Dictionary<string, object?> PrimaryKeysRow(string?[] cells)
    {
        string? Cell(int index) => index < cells.Length ? cells[index] : null;
        return new Dictionary<string, object?>
        {
            ["tableCat"] = Cell(0),
            ["tableSchem"] = Cell(1),
            ["tableName"] = Cell(2),
            ["columnName"] = Cell(3),
            ["keySeq"] = Cell(4),
            ["pkName"] = Cell(5),
        };
    }

    /// <summary>
    /// Read the SQLSpecialColumns result set. The eight reference columns are
    /// recorded in full (name, concise type, size, decimal digits,
    /// nullability) so a driver that reorders or drops a column is visible.
    /// Every row is kept and projected onto SCOPE, COLUMN_NAME, DATA_TYPE,
    /// TYPE_NAME, COLUMN_SIZE, BUFFER_LENGTH, DECIMAL_DIGITS, and
    /// PSEUDO_COLUMN as ANSI text; the values are reference-only and no
    /// scenario matches them. A failing read records the return symbol instead.
    /// </summary>
    private static Dictionary<string, object?> SpecialColumnsResult(IntPtr statement)
    {
        short countRc = Odbc.SQLNumResultCols(statement, out short columnCount);
        if (!Succeeded(countRc))
        {
            return new Dictionary<string, object?>
            {
                ["columnCountReturn"] = ReturnSymbol(countRc),
            };
        }

        List<Dictionary<string, object?>> columns = new();
        for (ushort column = 1; column <= (ushort)columnCount; column++)
        {
            columns.Add(CatalogColumn(statement, column));
        }

        int rowCount = 0;
        List<Dictionary<string, object?>> rows = new();
        while (true)
        {
            short fetchRc = Odbc.SQLFetch(statement);
            if (fetchRc == Odbc.SQL_NO_DATA)
            {
                break;
            }
            if (!Succeeded(fetchRc))
            {
                break;
            }
            rowCount++;
            string?[] cells = new string?[columnCount];
            for (ushort column = 1; column <= (ushort)columnCount; column++)
            {
                cells[column - 1] = ReadCatalogCell(statement, column);
            }
            rows.Add(new Dictionary<string, object?>
            {
                ["scope"] = cells.Length > 0 ? cells[0] : null,
                ["columnName"] = cells.Length > 1 ? cells[1] : null,
                ["dataType"] = cells.Length > 2 ? cells[2] : null,
                ["typeName"] = cells.Length > 3 ? cells[3] : null,
                ["columnSize"] = cells.Length > 4 ? cells[4] : null,
                ["bufferLength"] = cells.Length > 5 ? cells[5] : null,
                ["decimalDigits"] = cells.Length > 6 ? cells[6] : null,
                ["pseudoColumn"] = cells.Length > 7 ? cells[7] : null,
            });
        }

        return new Dictionary<string, object?>
        {
            ["columnCount"] = (int)columnCount,
            ["columns"] = columns,
            ["rowCount"] = rowCount,
            ["rows"] = rows,
        };
    }

    /// <summary>
    /// Read the SQLForeignKeys result set. The fourteen reference columns are
    /// recorded in full (name, concise type, size, decimal digits,
    /// nullability) so a driver that reorders or drops a column is visible.
    /// Every row is counted; only rows whose primary-key or foreign-key table is
    /// one of the sample catalog's tables are kept, as the fourteen reference
    /// fields as ANSI text. A failing read records the return symbol instead.
    /// </summary>
    private static Dictionary<string, object?> ForeignKeysResult(IntPtr statement)
    {
        short countRc = Odbc.SQLNumResultCols(statement, out short columnCount);
        if (!Succeeded(countRc))
        {
            return new Dictionary<string, object?>
            {
                ["columnCountReturn"] = ReturnSymbol(countRc),
            };
        }

        List<Dictionary<string, object?>> columns = new();
        for (ushort column = 1; column <= (ushort)columnCount; column++)
        {
            columns.Add(CatalogColumn(statement, column));
        }

        int rowCount = 0;
        List<Dictionary<string, object?>> rows = new();
        while (true)
        {
            short fetchRc = Odbc.SQLFetch(statement);
            if (fetchRc == Odbc.SQL_NO_DATA)
            {
                break;
            }
            if (!Succeeded(fetchRc))
            {
                break;
            }
            rowCount++;
            string?[] cells = new string?[columnCount];
            for (ushort column = 1; column <= (ushort)columnCount; column++)
            {
                cells[column - 1] = ReadCatalogCell(statement, column);
            }
            // PKTABLE_NAME is column 3, FKTABLE_NAME is column 7. Rows for
            // other tables (system catalog views and so on) contribute to
            // rowCount only.
            if (columnCount >= 14
                && ((cells[2] is string pkTableName && FixtureTables.Contains(pkTableName))
                    || (cells[6] is string fkTableName && FixtureTables.Contains(fkTableName))))
            {
                rows.Add(ForeignKeysRow(cells));
            }
        }

        return new Dictionary<string, object?>
        {
            ["columnCount"] = (int)columnCount,
            ["columns"] = columns,
            ["rowCount"] = rowCount,
            ["rows"] = rows,
        };
    }

    /// <summary>
    /// Project one SQLForeignKeys row onto its fourteen reference fields. Values
    /// are read as ANSI text and are reference-only; the fixture never matches
    /// them.
    /// </summary>
    private static Dictionary<string, object?> ForeignKeysRow(string?[] cells)
    {
        string? Cell(int index) => index < cells.Length ? cells[index] : null;
        return new Dictionary<string, object?>
        {
            ["pkTableCat"] = Cell(0),
            ["pkTableSchem"] = Cell(1),
            ["pkTableName"] = Cell(2),
            ["pkColumnName"] = Cell(3),
            ["fkTableCat"] = Cell(4),
            ["fkTableSchem"] = Cell(5),
            ["fkTableName"] = Cell(6),
            ["fkColumnName"] = Cell(7),
            ["keySeq"] = Cell(8),
            ["updateRule"] = Cell(9),
            ["deleteRule"] = Cell(10),
            ["fkName"] = Cell(11),
            ["pkName"] = Cell(12),
            ["deferrability"] = Cell(13),
        };
    }

    /// <summary>
    /// Read the SQLStatistics result set. The thirteen reference columns are
    /// recorded in full (name, concise type, size, decimal digits,
    /// nullability) so a driver that reorders or drops a column is visible.
    /// Every row is counted; only rows for the sample catalog's tables are
    /// kept, as the thirteen reference fields as ANSI text. A failing read
    /// records the return symbol instead.
    /// </summary>
    private static Dictionary<string, object?> StatisticsResult(IntPtr statement)
    {
        short countRc = Odbc.SQLNumResultCols(statement, out short columnCount);
        if (!Succeeded(countRc))
        {
            return new Dictionary<string, object?>
            {
                ["columnCountReturn"] = ReturnSymbol(countRc),
            };
        }

        List<Dictionary<string, object?>> columns = new();
        for (ushort column = 1; column <= (ushort)columnCount; column++)
        {
            columns.Add(CatalogColumn(statement, column));
        }

        int rowCount = 0;
        List<Dictionary<string, object?>> rows = new();
        while (true)
        {
            short fetchRc = Odbc.SQLFetch(statement);
            if (fetchRc == Odbc.SQL_NO_DATA)
            {
                break;
            }
            if (!Succeeded(fetchRc))
            {
                break;
            }
            rowCount++;
            string?[] cells = new string?[columnCount];
            for (ushort column = 1; column <= (ushort)columnCount; column++)
            {
                cells[column - 1] = ReadCatalogCell(statement, column);
            }
            // TABLE_NAME is column 3. Rows for other tables (system catalog
            // views and so on) contribute to rowCount only.
            if (columnCount >= 13
                && cells[2] is string tableName
                && FixtureTables.Contains(tableName))
            {
                rows.Add(StatisticsRow(cells));
            }
        }

        return new Dictionary<string, object?>
        {
            ["columnCount"] = (int)columnCount,
            ["columns"] = columns,
            ["rowCount"] = rowCount,
            ["rows"] = rows,
        };
    }

    /// <summary>
    /// Project one SQLStatistics row onto its thirteen reference fields. Values
    /// are read as ANSI text and are reference-only; the fixture never matches
    /// them.
    /// </summary>
    private static Dictionary<string, object?> StatisticsRow(string?[] cells)
    {
        string? Cell(int index) => index < cells.Length ? cells[index] : null;
        return new Dictionary<string, object?>
        {
            ["tableCat"] = Cell(0),
            ["tableSchem"] = Cell(1),
            ["tableName"] = Cell(2),
            ["nonUnique"] = Cell(3),
            ["indexQualifier"] = Cell(4),
            ["indexName"] = Cell(5),
            ["type"] = Cell(6),
            ["ordinalPosition"] = Cell(7),
            ["columnName"] = Cell(8),
            ["ascOrDesc"] = Cell(9),
            ["cardinality"] = Cell(10),
            ["pages"] = Cell(11),
            ["filterCondition"] = Cell(12),
        };
    }

    /// <summary>
    /// Read the SQLProcedures result set. The eight reference columns are
    /// recorded in full (name, concise type, size, decimal digits,
    /// nullability) so a driver that reorders or drops a column is visible.
    /// Every row is counted; only rows for the sample catalog's procedures are
    /// kept, as the eight reference fields as ANSI text. A failing read records
    /// the return symbol instead.
    /// </summary>
    private static Dictionary<string, object?> ProceduresResult(IntPtr statement)
    {
        short countRc = Odbc.SQLNumResultCols(statement, out short columnCount);
        if (!Succeeded(countRc))
        {
            return new Dictionary<string, object?>
            {
                ["columnCountReturn"] = ReturnSymbol(countRc),
            };
        }

        List<Dictionary<string, object?>> columns = new();
        for (ushort column = 1; column <= (ushort)columnCount; column++)
        {
            columns.Add(CatalogColumn(statement, column));
        }

        int rowCount = 0;
        List<Dictionary<string, object?>> rows = new();
        while (true)
        {
            short fetchRc = Odbc.SQLFetch(statement);
            if (fetchRc == Odbc.SQL_NO_DATA)
            {
                break;
            }
            if (!Succeeded(fetchRc))
            {
                break;
            }
            rowCount++;
            string?[] cells = new string?[columnCount];
            for (ushort column = 1; column <= (ushort)columnCount; column++)
            {
                cells[column - 1] = ReadCatalogCell(statement, column);
            }
            // PROCEDURE_NAME is column 3. Rows for other procedures (system
            // procedures and so on) contribute to rowCount only.
            if (columnCount >= 8
                && cells[2] is string procedureName
                && FixtureProcedures.Contains(procedureName))
            {
                rows.Add(ProceduresRow(cells));
            }
        }

        return new Dictionary<string, object?>
        {
            ["columnCount"] = (int)columnCount,
            ["columns"] = columns,
            ["rowCount"] = rowCount,
            ["rows"] = rows,
        };
    }

    /// <summary>
    /// Project one SQLProcedures row onto its eight reference fields. Values
    /// are read as ANSI text and are reference-only; the fixture never matches
    /// them.
    /// </summary>
    private static Dictionary<string, object?> ProceduresRow(string?[] cells)
    {
        string? Cell(int index) => index < cells.Length ? cells[index] : null;
        return new Dictionary<string, object?>
        {
            ["procedureCat"] = Cell(0),
            ["procedureSchem"] = Cell(1),
            ["procedureName"] = Cell(2),
            ["numInputParams"] = Cell(3),
            ["numOutputParams"] = Cell(4),
            ["numResultSets"] = Cell(5),
            ["remarks"] = Cell(6),
            ["procedureType"] = Cell(7),
        };
    }

    /// <summary>
    /// Read the SQLTablePrivileges result set. The seven reference columns are
    /// recorded in full (name, concise type, size, decimal digits,
    /// nullability) so a driver that reorders or drops a column is visible.
    /// Every row is counted; only rows for the sample catalog's tables are
    /// kept, as the seven reference fields as ANSI text. Those values are
    /// backend-specific and reference-only; the fixture never matches them. A
    /// failing read records the return symbol instead.
    /// </summary>
    private static Dictionary<string, object?> TablePrivilegesResult(IntPtr statement)
    {
        short countRc = Odbc.SQLNumResultCols(statement, out short columnCount);
        if (!Succeeded(countRc))
        {
            return new Dictionary<string, object?>
            {
                ["columnCountReturn"] = ReturnSymbol(countRc),
            };
        }

        List<Dictionary<string, object?>> columns = new();
        for (ushort column = 1; column <= (ushort)columnCount; column++)
        {
            columns.Add(CatalogColumn(statement, column));
        }

        int rowCount = 0;
        List<Dictionary<string, object?>> rows = new();
        while (true)
        {
            short fetchRc = Odbc.SQLFetch(statement);
            if (fetchRc == Odbc.SQL_NO_DATA)
            {
                break;
            }
            if (!Succeeded(fetchRc))
            {
                break;
            }
            rowCount++;
            string?[] cells = new string?[columnCount];
            for (ushort column = 1; column <= (ushort)columnCount; column++)
            {
                cells[column - 1] = ReadCatalogCell(statement, column);
            }
            // TABLE_NAME is column 3. Rows for other tables (system catalog
            // views and so on) contribute to rowCount only.
            if (columnCount >= 7
                && cells[2] is string tableName
                && FixtureTables.Contains(tableName))
            {
                rows.Add(TablePrivilegesRow(cells));
            }
        }

        return new Dictionary<string, object?>
        {
            ["columnCount"] = (int)columnCount,
            ["columns"] = columns,
            ["rowCount"] = rowCount,
            ["rows"] = rows,
        };
    }

    /// <summary>
    /// Project one SQLTablePrivileges row onto its seven reference fields.
    /// Values are read as ANSI text and are reference-only; the fixture never
    /// matches them.
    /// </summary>
    private static Dictionary<string, object?> TablePrivilegesRow(string?[] cells)
    {
        string? Cell(int index) => index < cells.Length ? cells[index] : null;
        return new Dictionary<string, object?>
        {
            ["tableCat"] = Cell(0),
            ["tableSchem"] = Cell(1),
            ["tableName"] = Cell(2),
            ["grantor"] = Cell(3),
            ["grantee"] = Cell(4),
            ["privilege"] = Cell(5),
            ["isGrantable"] = Cell(6),
        };
    }

    /// <summary>
    /// Read the SQLColumnPrivileges result set. The eight reference columns are
    /// recorded in full (name, concise type, size, decimal digits,
    /// nullability) so a driver that reorders or drops a column is visible.
    /// Every row is counted; only rows for the sample catalog's tables are
    /// kept, as the eight reference fields as ANSI text. Those values are
    /// backend-specific and reference-only; the fixture never matches them. A
    /// failing read records the return symbol instead.
    /// </summary>
    private static Dictionary<string, object?> ColumnPrivilegesResult(IntPtr statement)
    {
        short countRc = Odbc.SQLNumResultCols(statement, out short columnCount);
        if (!Succeeded(countRc))
        {
            return new Dictionary<string, object?>
            {
                ["columnCountReturn"] = ReturnSymbol(countRc),
            };
        }

        List<Dictionary<string, object?>> columns = new();
        for (ushort column = 1; column <= (ushort)columnCount; column++)
        {
            columns.Add(CatalogColumn(statement, column));
        }

        int rowCount = 0;
        List<Dictionary<string, object?>> rows = new();
        while (true)
        {
            short fetchRc = Odbc.SQLFetch(statement);
            if (fetchRc == Odbc.SQL_NO_DATA)
            {
                break;
            }
            if (!Succeeded(fetchRc))
            {
                break;
            }
            rowCount++;
            string?[] cells = new string?[columnCount];
            for (ushort column = 1; column <= (ushort)columnCount; column++)
            {
                cells[column - 1] = ReadCatalogCell(statement, column);
            }
            // TABLE_NAME is column 3. Rows for other tables (system catalog
            // views and so on) contribute to rowCount only.
            if (columnCount >= 8
                && cells[2] is string tableName
                && FixtureTables.Contains(tableName))
            {
                rows.Add(ColumnPrivilegesRow(cells));
            }
        }

        return new Dictionary<string, object?>
        {
            ["columnCount"] = (int)columnCount,
            ["columns"] = columns,
            ["rowCount"] = rowCount,
            ["rows"] = rows,
        };
    }

    /// <summary>
    /// Project one SQLColumnPrivileges row onto its eight reference fields.
    /// Values are read as ANSI text and are reference-only; the fixture never
    /// matches them.
    /// </summary>
    private static Dictionary<string, object?> ColumnPrivilegesRow(string?[] cells)
    {
        string? Cell(int index) => index < cells.Length ? cells[index] : null;
        return new Dictionary<string, object?>
        {
            ["tableCat"] = Cell(0),
            ["tableSchem"] = Cell(1),
            ["tableName"] = Cell(2),
            ["columnName"] = Cell(3),
            ["grantor"] = Cell(4),
            ["grantee"] = Cell(5),
            ["privilege"] = Cell(6),
            ["isGrantable"] = Cell(7),
        };
    }

    /// <summary>
    /// Read the SQLProcedureColumns result set. The reference's 19 columns are
    /// recorded in full (name, concise type, size, decimal digits,
    /// nullability) so a driver that reorders or drops a column is visible.
    /// Every row is counted; only rows for the sample catalog's procedures are
    /// kept, as the 19 reference fields as ANSI text. A failing read records
    /// the return symbol instead.
    /// </summary>
    private static Dictionary<string, object?> ProcedureColumnsResult(IntPtr statement)
    {
        short countRc = Odbc.SQLNumResultCols(statement, out short columnCount);
        if (!Succeeded(countRc))
        {
            return new Dictionary<string, object?>
            {
                ["columnCountReturn"] = ReturnSymbol(countRc),
            };
        }

        List<Dictionary<string, object?>> columns = new();
        for (ushort column = 1; column <= (ushort)columnCount; column++)
        {
            columns.Add(CatalogColumn(statement, column));
        }

        int rowCount = 0;
        List<Dictionary<string, object?>> rows = new();
        while (true)
        {
            short fetchRc = Odbc.SQLFetch(statement);
            if (fetchRc == Odbc.SQL_NO_DATA)
            {
                break;
            }
            if (!Succeeded(fetchRc))
            {
                break;
            }
            rowCount++;
            string?[] cells = new string?[columnCount];
            for (ushort column = 1; column <= (ushort)columnCount; column++)
            {
                cells[column - 1] = ReadCatalogCell(statement, column);
            }
            // PROCEDURE_NAME is column 3. Rows for other procedures (system
            // procedures and so on) contribute to rowCount only.
            if (columnCount >= 19
                && cells[2] is string procedureName
                && FixtureProcedures.Contains(procedureName))
            {
                rows.Add(ProcedureColumnsRow(cells));
            }
        }

        return new Dictionary<string, object?>
        {
            ["columnCount"] = (int)columnCount,
            ["columns"] = columns,
            ["rowCount"] = rowCount,
            ["rows"] = rows,
        };
    }

    /// <summary>
    /// Project one SQLProcedureColumns row onto its 19 reference fields. Values
    /// are read as ANSI text and are reference-only; the fixture never matches
    /// them.
    /// </summary>
    private static Dictionary<string, object?> ProcedureColumnsRow(string?[] cells)
    {
        string? Cell(int index) => index < cells.Length ? cells[index] : null;
        return new Dictionary<string, object?>
        {
            ["procedureCat"] = Cell(0),
            ["procedureSchem"] = Cell(1),
            ["procedureName"] = Cell(2),
            ["columnName"] = Cell(3),
            ["columnType"] = Cell(4),
            ["dataType"] = Cell(5),
            ["typeName"] = Cell(6),
            ["columnSize"] = Cell(7),
            ["bufferLength"] = Cell(8),
            ["decimalDigits"] = Cell(9),
            ["numPrecRadix"] = Cell(10),
            ["nullable"] = Cell(11),
            ["remarks"] = Cell(12),
            ["columnDef"] = Cell(13),
            ["sqlDataType"] = Cell(14),
            ["sqlDatetimeSub"] = Cell(15),
            ["charOctetLength"] = Cell(16),
            ["ordinalPosition"] = Cell(17),
            ["isNullable"] = Cell(18),
        };
    }

    private static Dictionary<string, object?> CatalogColumn(IntPtr statement, ushort column)
    {
        byte[] name = new byte[256];
        short rc = Odbc.SQLDescribeCol(
            statement,
            column,
            name,
            (short)name.Length,
            out short nameLength,
            out short dataType,
            out nuint columnSize,
            out short decimalDigits,
            out short nullable);
        if (!Succeeded(rc))
        {
            return new Dictionary<string, object?>
            {
                ["column"] = (int)column,
                ["return"] = ReturnSymbol(rc),
            };
        }
        int stored = Math.Clamp((int)nameLength, 0, name.Length - 1);
        return new Dictionary<string, object?>
        {
            ["column"] = (int)column,
            ["name"] = AnsiString(name, stored),
            ["dataType"] = DataTypeName(dataType),
            ["dataTypeCode"] = (int)dataType,
            ["columnSize"] = (ulong)columnSize,
            ["decimalDigits"] = (int)decimalDigits,
            ["nullable"] = (int)nullable,
        };
    }

    /// <summary>
    /// Read one catalog cell as ANSI text. NULL data is recorded as null; a
    /// failed read is also recorded as null (the catalog columns are
    /// reference-defined, so a failure is not expected and would show up in
    /// the step's own diagnostics).
    /// </summary>
    private static string? ReadCatalogCell(IntPtr statement, ushort column)
    {
        const int BufferLength = 512;
        IntPtr buffer = Marshal.AllocHGlobal(BufferLength);
        try
        {
            short rc = Odbc.SQLGetData(
                statement,
                column,
                Odbc.SQL_C_CHAR,
                buffer,
                BufferLength,
                out nint indicator);
            long length = (long)indicator;
            if (!Succeeded(rc) || length == Odbc.SQL_NULL_DATA)
            {
                return null;
            }
            int available = length < 0
                ? BufferLength
                : (int)Math.Min(length, BufferLength);
            if (available <= 0)
            {
                return string.Empty;
            }
            byte[] bytes = new byte[available];
            Marshal.Copy(buffer, bytes, 0, available);
            return AnsiString(bytes, available);
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    /// <summary>
    /// Bind a column with SQLBindCol. A <paramref name="nullTarget"/> call
    /// passes a null <c>TargetValuePtr</c> (the reference's unbind) and keeps
    /// the length/indicator buffer; a <paramref name="nullIndicator"/> call
    /// passes a null <c>StrLen_or_IndPtr</c>, which makes a later fetch of a
    /// NULL value an error. The data buffer is sized for the C target: the
    /// authored byte length for character targets, the C type size for
    /// fixed-length targets.
    /// </summary>
    internal short BindCol(
        IntPtr statement,
        ushort column,
        short targetType,
        int bufferLength,
        bool nullTarget = false,
        bool nullIndicator = false,
        string[]? match = null)
    {
        int allocation = BindingAllocation(targetType, bufferLength);
        IntPtr data = IntPtr.Zero;
        if (!nullTarget)
        {
            // A bind offset can move the driver's write into the buffer, and
            // SQLSRV32 also applies it to the indicator pointer. Pad both
            // allocations so the capture never writes past the heap block.
            data = AllocateZeroed(allocation + BindingGuardBytes);
            allocations.Add(data);
        }
        IntPtr indicator = IntPtr.Zero;
        if (!nullIndicator)
        {
            indicator = AllocateZeroed(IntPtr.Size + BindingGuardBytes);
            allocations.Add(indicator);
        }
        short rc = Run(
            "bind_col",
            "SQLBindCol",
            Args(
                ("handle", NameOf(statement)),
                ("column", (int)column),
                ("targetType", TargetTypeName(targetType)),
                ("bufferLength", bufferLength),
                ("target", nullTarget ? "null" : "buffer"),
                ("indicator", nullIndicator ? "null" : "buffer")),
            "assert",
            match ?? ["return"],
            () => Odbc.SQLBindCol(statement, column, targetType, data, bufferLength, indicator),
            Odbc.SQL_HANDLE_STMT,
            statement);
        if (Succeeded(rc))
        {
            // A null target unbinds the column (the reference says it stays
            // SQL_SUCCESS even for an already-unbound column). A failed bind
            // leaves the descriptor undefined, so the tracked state is kept.
            if (nullTarget)
            {
                bindings.Remove(column);
            }
            else
            {
                bindings[column] = new ColumnBinding(
                    column,
                    targetType,
                    allocation,
                    data,
                    indicator,
                    !nullIndicator);
            }
        }
        return rc;
    }

    /// <summary>
    /// Read a statement attribute that returns a descriptor handle. The output
    /// handle is recorded by <paramref name="name"/> in the step args so the
    /// replay runner can remember it and address later SQLGetDescField steps by
    /// the same name; the handle value itself is opaque and only its presence
    /// is recorded.
    /// </summary>
    internal IntPtr GetStmtAttrDescriptor(
        IntPtr statement,
        int attribute,
        string name,
        string role = "assert",
        string[]? match = null)
    {
        IntPtr value = IntPtr.Zero;
        bool succeeded = false;
        Run(
            "get_stmt_attr",
            "SQLGetStmtAttr",
            Args(
                ("handle", NameOf(statement)),
                ("attribute", StmtAttrName(attribute)),
                ("output", name)),
            role,
            match ?? ["return"],
            () =>
            {
                IntPtr buffer = Marshal.AllocHGlobal(IntPtr.Size);
                try
                {
                    Marshal.WriteIntPtr(buffer, IntPtr.Zero);
                    short code = Odbc.SQLGetStmtAttr(statement, attribute, buffer, 0, out _);
                    value = Marshal.ReadIntPtr(buffer);
                    succeeded = Succeeded(code);
                    return code;
                }
                finally
                {
                    Marshal.FreeHGlobal(buffer);
                }
            },
            Odbc.SQL_HANDLE_STMT,
            statement,
            step =>
            {
                if (succeeded)
                {
                    step.Result = new Dictionary<string, object?>
                    {
                        ["handle"] = value == IntPtr.Zero ? "null" : "non-null",
                    };
                }
            });
        if (succeeded && value != IntPtr.Zero)
        {
            Remember(value, name);
        }
        return value;
    }

    /// <summary>
    /// Read an integer descriptor field with SQLGetDescField. Integer fields
    /// ignore BufferLength; the buffer is pointer-sized and zeroed first because
    /// a driver may write fewer than SQLLEN bits. Diagnostics are captured
    /// through SQL_HANDLE_DESC on the descriptor handle; pass
    /// <paramref name="diagType"/> and <paramref name="diagHandle"/> to read
    /// them from another handle.
    /// </summary>
    internal short GetDescFieldNumeric(
        IntPtr descriptor,
        short recNumber,
        ushort field,
        string[]? match = null,
        string? handleName = null,
        short diagType = Odbc.SQL_HANDLE_DESC,
        IntPtr? diagHandle = null)
    {
        IntPtr buffer = Marshal.AllocHGlobal(IntPtr.Size);
        try
        {
            Marshal.WriteIntPtr(buffer, IntPtr.Zero);
            long value = 0;
            bool succeeded = false;
            short rc = Run(
                "get_desc_field",
                "SQLGetDescField",
                Args(
                    ("handle", handleName ?? NameOf(descriptor)),
                    ("recNumber", (int)recNumber),
                    ("field", FieldIdentifierName(field))),
                "assert",
                match ?? ["return", "result"],
                () =>
                {
                    short code = Odbc.SQLGetDescField(
                        descriptor,
                        recNumber,
                        (short)field,
                        buffer,
                        0,
                        out _);
                    value = DescFieldValueWidth(field) switch
                    {
                        DescFieldWidth.Small => Marshal.ReadInt16(buffer),
                        DescFieldWidth.Integer => Marshal.ReadInt32(buffer),
                        _ => Marshal.ReadIntPtr(buffer).ToInt64(),
                    };
                    succeeded = Succeeded(code);
                    return code;
                },
                diagType,
                diagHandle ?? descriptor,
                step =>
                {
                    if (succeeded)
                    {
                        step.Result = new Dictionary<string, object?>
                        {
                            ["value"] = value,
                        };
                    }
                });
            return rc;
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    /// <summary>
    /// Read a pointer-valued descriptor field (SQL_DESC_DATA_PTR,
    /// SQL_DESC_INDICATOR_PTR, SQL_DESC_OCTET_LENGTH_PTR, and the header pointer
    /// fields). The address is process-specific, so the step records only
    /// whether the pointer is null or set; that is what a replay can assert.
    /// </summary>
    internal short GetDescFieldPointer(
        IntPtr descriptor,
        short recNumber,
        ushort field,
        string[]? match = null,
        string? handleName = null,
        short diagType = Odbc.SQL_HANDLE_DESC,
        IntPtr? diagHandle = null)
    {
        IntPtr buffer = Marshal.AllocHGlobal(IntPtr.Size);
        try
        {
            Marshal.WriteIntPtr(buffer, IntPtr.Zero);
            bool isSet = false;
            bool succeeded = false;
            short rc = Run(
                "get_desc_field",
                "SQLGetDescField",
                Args(
                    ("handle", handleName ?? NameOf(descriptor)),
                    ("recNumber", (int)recNumber),
                    ("field", FieldIdentifierName(field))),
                "assert",
                match ?? ["return", "result"],
                () =>
                {
                    short code = Odbc.SQLGetDescField(
                        descriptor,
                        recNumber,
                        (short)field,
                        buffer,
                        0,
                        out _);
                    isSet = Marshal.ReadIntPtr(buffer) != IntPtr.Zero;
                    succeeded = Succeeded(code);
                    return code;
                },
                diagType,
                diagHandle ?? descriptor,
                step =>
                {
                    if (succeeded)
                    {
                        step.Result = new Dictionary<string, object?>
                        {
                            ["set"] = isSet,
                        };
                    }
                });
            return rc;
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    /// <summary>
    /// Read a character descriptor field with SQLGetDescField. The step records
    /// the (possibly truncated) text and the untruncated StringLengthPtr byte
    /// count. A null ValuePtr is reference-defined: the length is still
    /// returned and no text is written.
    /// </summary>
    internal short GetDescFieldCharacter(
        IntPtr descriptor,
        short recNumber,
        ushort field,
        short bufferLength = 256,
        bool nullBuffer = false,
        string[]? match = null,
        string? handleName = null,
        short diagType = Odbc.SQL_HANDLE_DESC,
        IntPtr? diagHandle = null)
    {
        int allocation = Math.Max((int)bufferLength, 1);
        IntPtr buffer = nullBuffer ? IntPtr.Zero : Marshal.AllocHGlobal(allocation);
        int stringLength = 0;
        bool succeeded = false;
        Dictionary<string, object?> args = Args(
            ("handle", handleName ?? NameOf(descriptor)),
            ("recNumber", (int)recNumber),
            ("field", FieldIdentifierName(field)),
            ("bufferLength", (int)bufferLength),
            ("valuePtr", nullBuffer ? "null" : "buffer"));
        try
        {
            short rc = Run(
                "get_desc_field",
                "SQLGetDescField",
                args,
                "assert",
                match ?? ["return", "result"],
                () =>
                {
                    short code = Odbc.SQLGetDescField(
                        descriptor,
                        recNumber,
                        (short)field,
                        buffer,
                        bufferLength,
                        out stringLength);
                    succeeded = Succeeded(code);
                    return code;
                },
                diagType,
                diagHandle ?? descriptor,
                step =>
                {
                    if (!succeeded)
                    {
                        return;
                    }
                    int stored = nullBuffer
                        ? 0
                        : Math.Min(
                            Math.Max(stringLength, 0),
                            Math.Max(allocation - 1, 0));
                    byte[] text = new byte[stored];
                    if (stored > 0 && buffer != IntPtr.Zero)
                    {
                        Marshal.Copy(buffer, text, 0, stored);
                    }
                    step.Result = new Dictionary<string, object?>
                    {
                        ["text"] = nullBuffer ? null : AnsiString(text, stored),
                        ["stringLength"] = stringLength,
                    };
                });
            return rc;
        }
        finally
        {
            if (buffer != IntPtr.Zero)
            {
                Marshal.FreeHGlobal(buffer);
            }
        }
    }

    /// <summary>
    /// Wide form of <see cref="GetDescFieldCharacter"/>: the output buffer is
    /// UTF-16LE and the recorded text is decoded from it. The reference counts
    /// <c>BufferLength</c> and <c>StringLengthPtr</c> in bytes for a Unicode
    /// value and requires an even <c>BufferLength</c>; the caller's value is
    /// passed through unchanged so odd and negative lengths are captured as the
    /// Driver Manager and driver answer them. A null <c>ValuePtr</c> still
    /// reports the untruncated byte count. A truncation that splits a surrogate
    /// pair decodes with U+FFFD, exposing an unsafe write.
    /// </summary>
    internal short GetDescFieldCharacterW(
        IntPtr descriptor,
        short recNumber,
        ushort field,
        int bufferLength = 256,
        bool nullBuffer = false,
        string[]? match = null,
        string? handleName = null,
        short diagType = Odbc.SQL_HANDLE_DESC,
        IntPtr? diagHandle = null)
    {
        int allocation = nullBuffer ? 0 : Math.Max(bufferLength, 2);
        if ((allocation & 1) != 0)
        {
            allocation++;
        }
        IntPtr buffer = nullBuffer ? IntPtr.Zero : AllocateZeroed(allocation);
        int stringLength = 0;
        bool succeeded = false;
        Dictionary<string, object?> args = Args(
            ("handle", handleName ?? NameOf(descriptor)),
            ("recNumber", (int)recNumber),
            ("field", FieldIdentifierName(field)),
            ("bufferLength", bufferLength),
            ("valuePtr", nullBuffer ? "null" : "buffer"));
        try
        {
            short rc = Run(
                "get_desc_field_w",
                "SQLGetDescFieldW",
                args,
                "assert",
                match ?? ["return", "result"],
                () =>
                {
                    short code = Odbc.SQLGetDescFieldW(
                        descriptor,
                        recNumber,
                        (short)field,
                        buffer,
                        bufferLength,
                        out stringLength);
                    succeeded = Succeeded(code);
                    return code;
                },
                diagType,
                diagHandle ?? descriptor,
                step =>
                {
                    if (!succeeded)
                    {
                        return;
                    }
                    byte[] text = new byte[allocation];
                    if (allocation > 0 && buffer != IntPtr.Zero)
                    {
                        Marshal.Copy(buffer, text, 0, allocation);
                    }
                    step.Result = new Dictionary<string, object?>
                    {
                        ["text"] = nullBuffer ? null : WideString(text),
                        ["stringLength"] = stringLength,
                    };
                });
            return rc;
        }
        finally
        {
            if (buffer != IntPtr.Zero)
            {
                Marshal.FreeHGlobal(buffer);
            }
        }
    }

    /// <summary>
    /// Wide form of <see cref="GetDescFieldNumeric"/>: reads an integer field
    /// through SQLGetDescFieldW. Integer fields ignore BufferLength; the buffer
    /// is pointer-sized and zeroed first. Diagnostics are captured through
    /// SQL_HANDLE_DESC on the descriptor handle.
    /// </summary>
    internal short GetDescFieldNumericW(
        IntPtr descriptor,
        short recNumber,
        ushort field,
        string[]? match = null,
        string? handleName = null,
        short diagType = Odbc.SQL_HANDLE_DESC,
        IntPtr? diagHandle = null)
    {
        IntPtr buffer = Marshal.AllocHGlobal(IntPtr.Size);
        try
        {
            Marshal.WriteIntPtr(buffer, IntPtr.Zero);
            long value = 0;
            bool succeeded = false;
            short rc = Run(
                "get_desc_field_w",
                "SQLGetDescFieldW",
                Args(
                    ("handle", handleName ?? NameOf(descriptor)),
                    ("recNumber", (int)recNumber),
                    ("field", FieldIdentifierName(field))),
                "assert",
                match ?? ["return", "result"],
                () =>
                {
                    short code = Odbc.SQLGetDescFieldW(
                        descriptor,
                        recNumber,
                        (short)field,
                        buffer,
                        0,
                        out _);
                    value = DescFieldValueWidth(field) switch
                    {
                        DescFieldWidth.Small => Marshal.ReadInt16(buffer),
                        DescFieldWidth.Integer => Marshal.ReadInt32(buffer),
                        _ => Marshal.ReadIntPtr(buffer).ToInt64(),
                    };
                    succeeded = Succeeded(code);
                    return code;
                },
                diagType,
                diagHandle ?? descriptor,
                step =>
                {
                    if (succeeded)
                    {
                        step.Result = new Dictionary<string, object?>
                        {
                            ["value"] = value,
                        };
                    }
                });
            return rc;
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    /// <summary>
    /// Wide form of <see cref="GetDescFieldPointer"/>: reads a pointer-valued
    /// field through SQLGetDescFieldW and records only whether it is null or
    /// set (the address is process-specific).
    /// </summary>
    internal short GetDescFieldPointerW(
        IntPtr descriptor,
        short recNumber,
        ushort field,
        string[]? match = null,
        string? handleName = null,
        short diagType = Odbc.SQL_HANDLE_DESC,
        IntPtr? diagHandle = null)
    {
        IntPtr buffer = Marshal.AllocHGlobal(IntPtr.Size);
        try
        {
            Marshal.WriteIntPtr(buffer, IntPtr.Zero);
            bool isSet = false;
            bool succeeded = false;
            short rc = Run(
                "get_desc_field_w",
                "SQLGetDescFieldW",
                Args(
                    ("handle", handleName ?? NameOf(descriptor)),
                    ("recNumber", (int)recNumber),
                    ("field", FieldIdentifierName(field))),
                "assert",
                match ?? ["return", "result"],
                () =>
                {
                    short code = Odbc.SQLGetDescFieldW(
                        descriptor,
                        recNumber,
                        (short)field,
                        buffer,
                        0,
                        out _);
                    isSet = Marshal.ReadIntPtr(buffer) != IntPtr.Zero;
                    succeeded = Succeeded(code);
                    return code;
                },
                diagType,
                diagHandle ?? descriptor,
                step =>
                {
                    if (succeeded)
                    {
                        step.Result = new Dictionary<string, object?>
                        {
                            ["set"] = isSet,
                        };
                    }
                });
            return rc;
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    /// <summary>
    /// Read the seven record fields SQLGetDescRec returns in one call. Each
    /// output pointer can be suppressed to exercise the reference's
    /// null-output rule; the step records only the fields that were actually
    /// read. <c>Name</c>/<c>BufferLength</c>/<c>StringLengthPtr</c> count ANSI
    /// characters; <c>LengthPtr</c> is the SQLLEN value the entrypoint returns,
    /// which the reference maps to SQL_DESC_OCTET_LENGTH and SQLSRV32 fills
    /// from SQL_DESC_LENGTH on an IRD. Diagnostics are captured through
    /// SQL_HANDLE_DESC on the descriptor.
    /// </summary>
    internal short GetDescRec(
        IntPtr descriptor,
        short recNumber,
        short bufferLength = 256,
        bool nullName = false,
        bool nullStringLength = false,
        bool nullType = false,
        bool nullSubType = false,
        bool nullLength = false,
        bool nullPrecision = false,
        bool nullScale = false,
        bool nullNullable = false,
        string[]? match = null,
        string? handleName = null,
        short diagType = Odbc.SQL_HANDLE_DESC,
        IntPtr? diagHandle = null)
    {
        int allocation = Math.Max((int)bufferLength, 1);
        IntPtr name = nullName ? IntPtr.Zero : Marshal.AllocHGlobal(allocation);
        IntPtr stringLength = AllocateDescOutput(nullStringLength);
        IntPtr type = AllocateDescOutput(nullType);
        IntPtr subType = AllocateDescOutput(nullSubType);
        IntPtr length = nullLength ? IntPtr.Zero : AllocateZeroed(IntPtr.Size);
        IntPtr precision = AllocateDescOutput(nullPrecision);
        IntPtr scale = AllocateDescOutput(nullScale);
        IntPtr nullable = AllocateDescOutput(nullNullable);
        short stringLengthValue = 0;
        short typeValue = 0;
        short subTypeValue = 0;
        long lengthValue = 0;
        short precisionValue = 0;
        short scaleValue = 0;
        short nullableValue = 0;
        bool succeeded = false;
        try
        {
            short rc = Run(
                "get_desc_rec",
                "SQLGetDescRec",
                Args(
                    ("handle", handleName ?? NameOf(descriptor)),
                    ("recNumber", (int)recNumber),
                    ("bufferLength", (int)bufferLength),
                    ("name", nullName ? "null" : "buffer"),
                    ("stringLength", nullStringLength ? "null" : "buffer"),
                    ("type", nullType ? "null" : "buffer"),
                    ("subType", nullSubType ? "null" : "buffer"),
                    ("length", nullLength ? "null" : "buffer"),
                    ("precision", nullPrecision ? "null" : "buffer"),
                    ("scale", nullScale ? "null" : "buffer"),
                    ("nullable", nullNullable ? "null" : "buffer")),
                "assert",
                match ?? ["return", "result"],
                () =>
                {
                    short code = Odbc.SQLGetDescRec(
                        descriptor,
                        recNumber,
                        name,
                        bufferLength,
                        stringLength,
                        type,
                        subType,
                        length,
                        precision,
                        scale,
                        nullable);
                    stringLengthValue = ReadDescOutput(stringLength);
                    typeValue = ReadDescOutput(type);
                    subTypeValue = ReadDescOutput(subType);
                    lengthValue = length == IntPtr.Zero ? 0 : Marshal.ReadIntPtr(length).ToInt64();
                    precisionValue = ReadDescOutput(precision);
                    scaleValue = ReadDescOutput(scale);
                    nullableValue = ReadDescOutput(nullable);
                    succeeded = Succeeded(code);
                    return code;
                },
                diagType,
                diagHandle ?? descriptor,
                step =>
                {
                    if (!succeeded)
                    {
                        return;
                    }
                    Dictionary<string, object?> result = new();
                    if (name != IntPtr.Zero)
                    {
                        int stored = Math.Min(
                            Math.Max((int)stringLengthValue, 0),
                            Math.Max(allocation - 1, 0));
                        byte[] text = new byte[stored];
                        if (stored > 0)
                        {
                            Marshal.Copy(name, text, 0, stored);
                        }
                        result["text"] = AnsiString(text, stored);
                    }
                    if (stringLength != IntPtr.Zero)
                    {
                        result["stringLength"] = stringLengthValue;
                    }
                    if (type != IntPtr.Zero)
                    {
                        result["type"] = typeValue;
                    }
                    if (subType != IntPtr.Zero)
                    {
                        result["subType"] = subTypeValue;
                    }
                    if (length != IntPtr.Zero)
                    {
                        result["length"] = lengthValue;
                    }
                    if (precision != IntPtr.Zero)
                    {
                        result["precision"] = precisionValue;
                    }
                    if (scale != IntPtr.Zero)
                    {
                        result["scale"] = scaleValue;
                    }
                    if (nullable != IntPtr.Zero)
                    {
                        result["nullable"] = nullableValue;
                    }
                    step.Result = result;
                });
            return rc;
        }
        finally
        {
            foreach (IntPtr buffer in new[]
            {
                name, stringLength, type, subType, length,
                precision, scale, nullable,
            })
            {
                if (buffer != IntPtr.Zero)
                {
                    Marshal.FreeHGlobal(buffer);
                }
            }
        }
    }

    /// <summary>
    /// Wide form of <see cref="GetDescRec"/>: <c>Name</c> is decoded as
    /// UTF-16LE and <c>BufferLength</c> is passed through unchanged, so the
    /// capture measures whether SQLSRV32/odbc32 count it in bytes or SQLWCHAR
    /// units. The buffer is allocated large enough for either reading, and the
    /// step records the decoded text plus the raw <c>StringLengthPtr</c> value
    /// so the unit rule is observable. Diagnostics are captured through
    /// SQL_HANDLE_DESC on the descriptor.
    /// </summary>
    internal short GetDescRecW(
        IntPtr descriptor,
        short recNumber,
        short bufferLength = 256,
        bool nullName = false,
        bool nullStringLength = false,
        bool nullType = false,
        bool nullSubType = false,
        bool nullLength = false,
        bool nullPrecision = false,
        bool nullScale = false,
        bool nullNullable = false,
        string[]? match = null,
        string? handleName = null,
        short diagType = Odbc.SQL_HANDLE_DESC,
        IntPtr? diagHandle = null)
    {
        int allocation = Math.Max((int)bufferLength, 0) * 2 + 2;
        IntPtr name = nullName ? IntPtr.Zero : AllocateZeroed(allocation);
        IntPtr stringLength = AllocateDescOutput(nullStringLength);
        IntPtr type = AllocateDescOutput(nullType);
        IntPtr subType = AllocateDescOutput(nullSubType);
        IntPtr length = nullLength ? IntPtr.Zero : AllocateZeroed(IntPtr.Size);
        IntPtr precision = AllocateDescOutput(nullPrecision);
        IntPtr scale = AllocateDescOutput(nullScale);
        IntPtr nullable = AllocateDescOutput(nullNullable);
        short stringLengthValue = 0;
        short typeValue = 0;
        short subTypeValue = 0;
        long lengthValue = 0;
        short precisionValue = 0;
        short scaleValue = 0;
        short nullableValue = 0;
        bool succeeded = false;
        try
        {
            short rc = Run(
                "get_desc_rec_w",
                "SQLGetDescRecW",
                Args(
                    ("handle", handleName ?? NameOf(descriptor)),
                    ("recNumber", (int)recNumber),
                    ("bufferLength", (int)bufferLength),
                    ("name", nullName ? "null" : "buffer"),
                    ("stringLength", nullStringLength ? "null" : "buffer"),
                    ("type", nullType ? "null" : "buffer"),
                    ("subType", nullSubType ? "null" : "buffer"),
                    ("length", nullLength ? "null" : "buffer"),
                    ("precision", nullPrecision ? "null" : "buffer"),
                    ("scale", nullScale ? "null" : "buffer"),
                    ("nullable", nullNullable ? "null" : "buffer")),
                "assert",
                match ?? ["return", "result"],
                () =>
                {
                    short code = Odbc.SQLGetDescRecW(
                        descriptor,
                        recNumber,
                        name,
                        bufferLength,
                        stringLength,
                        type,
                        subType,
                        length,
                        precision,
                        scale,
                        nullable);
                    stringLengthValue = ReadDescOutput(stringLength);
                    typeValue = ReadDescOutput(type);
                    subTypeValue = ReadDescOutput(subType);
                    lengthValue = length == IntPtr.Zero ? 0 : Marshal.ReadIntPtr(length).ToInt64();
                    precisionValue = ReadDescOutput(precision);
                    scaleValue = ReadDescOutput(scale);
                    nullableValue = ReadDescOutput(nullable);
                    succeeded = Succeeded(code);
                    return code;
                },
                diagType,
                diagHandle ?? descriptor,
                step =>
                {
                    if (!succeeded)
                    {
                        return;
                    }
                    Dictionary<string, object?> result = new();
                    if (name != IntPtr.Zero)
                    {
                        byte[] text = new byte[allocation];
                        Marshal.Copy(name, text, 0, allocation);
                        result["text"] = WideString(text);
                    }
                    if (stringLength != IntPtr.Zero)
                    {
                        result["stringLength"] = stringLengthValue;
                    }
                    if (type != IntPtr.Zero)
                    {
                        result["type"] = typeValue;
                    }
                    if (subType != IntPtr.Zero)
                    {
                        result["subType"] = subTypeValue;
                    }
                    if (length != IntPtr.Zero)
                    {
                        result["length"] = lengthValue;
                    }
                    if (precision != IntPtr.Zero)
                    {
                        result["precision"] = precisionValue;
                    }
                    if (scale != IntPtr.Zero)
                    {
                        result["scale"] = scaleValue;
                    }
                    if (nullable != IntPtr.Zero)
                    {
                        result["nullable"] = nullableValue;
                    }
                    step.Result = result;
                });
            return rc;
        }
        finally
        {
            foreach (IntPtr buffer in new[]
            {
                name, stringLength, type, subType, length,
                precision, scale, nullable,
            })
            {
                if (buffer != IntPtr.Zero)
                {
                    Marshal.FreeHGlobal(buffer);
                }
            }
        }
    }

    private static IntPtr AllocateDescOutput(bool nullPointer)
    {
        return nullPointer ? IntPtr.Zero : AllocateZeroed(sizeof(short));
    }

    private static short ReadDescOutput(IntPtr buffer)
    {
        return buffer == IntPtr.Zero ? (short)0 : Marshal.ReadInt16(buffer);
    }

    /// <summary>
    /// Set an integer-valued descriptor field with SQLSetDescField. For an
    /// integer field the value is passed in ValuePtr itself (cast to
    /// SQLPOINTER), not through a pointer to it, and BufferLength is ignored;
    /// <paramref name="bufferLength"/> is recorded so a negative value can
    /// prove the rule. Diagnostics are captured through SQL_HANDLE_DESC on the
    /// descriptor handle.
    /// </summary>
    internal short SetDescFieldNumeric(
        IntPtr descriptor,
        short recNumber,
        ushort field,
        long value,
        int bufferLength = 0,
        string[]? match = null,
        string? handleName = null,
        short diagType = Odbc.SQL_HANDLE_DESC,
        IntPtr? diagHandle = null)
    {
        return Run(
            "set_desc_field",
            "SQLSetDescField",
            Args(
                ("handle", handleName ?? NameOf(descriptor)),
                ("recNumber", (int)recNumber),
                ("field", FieldIdentifierName(field)),
                ("value", value),
                ("bufferLength", bufferLength)),
            "assert",
            match ?? ["return"],
            () => Odbc.SQLSetDescField(
                descriptor, recNumber, (short)field, new IntPtr(value), bufferLength),
            diagType,
            diagHandle ?? descriptor);
    }

    /// <summary>
    /// Set a pointer-valued descriptor field with SQLSetDescField. A non-null
    /// value points at a zeroed pointer-sized buffer kept alive for the
    /// scenario; the address is process-specific, so the step records only
    /// whether a pointer was passed.
    /// </summary>
    internal short SetDescFieldPointer(
        IntPtr descriptor,
        short recNumber,
        ushort field,
        bool nullPointer = false,
        string[]? match = null,
        string? handleName = null,
        short diagType = Odbc.SQL_HANDLE_DESC,
        IntPtr? diagHandle = null)
    {
        IntPtr buffer = IntPtr.Zero;
        if (!nullPointer)
        {
            buffer = AllocateZeroed(IntPtr.Size);
            allocations.Add(buffer);
        }
        return Run(
            "set_desc_field",
            "SQLSetDescField",
            Args(
                ("handle", handleName ?? NameOf(descriptor)),
                ("recNumber", (int)recNumber),
                ("field", FieldIdentifierName(field)),
                ("value", nullPointer ? "null" : "buffer")),
            "assert",
            match ?? ["return"],
            () => Odbc.SQLSetDescField(descriptor, recNumber, (short)field, buffer, 0),
            diagType,
            diagHandle ?? descriptor);
    }

    /// <summary>
    /// Set a character-valued descriptor field with SQLSetDescField. The text
    /// is encoded in the active ANSI code page including its NUL terminator,
    /// and BufferLength is the byte length passed to the driver (default: the
    /// encoded buffer length). A negative <paramref name="bufferLength"/>
    /// exercises the reference's HY090 rule.
    /// </summary>
    internal short SetDescFieldCharacter(
        IntPtr descriptor,
        short recNumber,
        ushort field,
        string value,
        int? bufferLength = null,
        string[]? match = null,
        string? handleName = null,
        short diagType = Odbc.SQL_HANDLE_DESC,
        IntPtr? diagHandle = null)
    {
        byte[] text = Ansi(value);
        int length = bufferLength ?? text.Length;
        IntPtr buffer = Marshal.AllocHGlobal(text.Length);
        try
        {
            Marshal.Copy(text, 0, buffer, text.Length);
            return Run(
                "set_desc_field",
                "SQLSetDescField",
                Args(
                    ("handle", handleName ?? NameOf(descriptor)),
                    ("recNumber", (int)recNumber),
                    ("field", FieldIdentifierName(field)),
                    ("text", value),
                    ("bufferLength", length)),
                "assert",
                match ?? ["return"],
                () => Odbc.SQLSetDescField(
                    descriptor, recNumber, (short)field, buffer, length),
                diagType,
                diagHandle ?? descriptor);
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    /// <summary>
    /// Wide form of <see cref="SetDescFieldNumeric"/>: an integer field's value
    /// is still passed in ValuePtr itself and BufferLength is ignored, but the
    /// call goes through SQLSetDescFieldW so the wide entrypoint's argument
    /// handling is captured.
    /// </summary>
    internal short SetDescFieldNumericW(
        IntPtr descriptor,
        short recNumber,
        ushort field,
        long value,
        int bufferLength = 0,
        string[]? match = null,
        string? handleName = null,
        short diagType = Odbc.SQL_HANDLE_DESC,
        IntPtr? diagHandle = null)
    {
        return Run(
            "set_desc_field_w",
            "SQLSetDescFieldW",
            Args(
                ("handle", handleName ?? NameOf(descriptor)),
                ("recNumber", (int)recNumber),
                ("field", FieldIdentifierName(field)),
                ("value", value),
                ("bufferLength", bufferLength)),
            "assert",
            match ?? ["return"],
            () => Odbc.SQLSetDescFieldW(
                descriptor, recNumber, (short)field, new IntPtr(value), bufferLength),
            diagType,
            diagHandle ?? descriptor);
    }

    /// <summary>
    /// Wide form of <see cref="SetDescFieldPointer"/>: a pointer-valued field
    /// still takes an address in ValuePtr, but the call goes through
    /// SQLSetDescFieldW so the wide entrypoint's argument handling is captured.
    /// </summary>
    internal short SetDescFieldPointerW(
        IntPtr descriptor,
        short recNumber,
        ushort field,
        bool nullPointer = false,
        string[]? match = null,
        string? handleName = null,
        short diagType = Odbc.SQL_HANDLE_DESC,
        IntPtr? diagHandle = null)
    {
        IntPtr buffer = IntPtr.Zero;
        if (!nullPointer)
        {
            buffer = AllocateZeroed(IntPtr.Size);
            allocations.Add(buffer);
        }
        return Run(
            "set_desc_field_w",
            "SQLSetDescFieldW",
            Args(
                ("handle", handleName ?? NameOf(descriptor)),
                ("recNumber", (int)recNumber),
                ("field", FieldIdentifierName(field)),
                ("value", nullPointer ? "null" : "buffer")),
            "assert",
            match ?? ["return"],
            () => Odbc.SQLSetDescFieldW(descriptor, recNumber, (short)field, buffer, 0),
            diagType,
            diagHandle ?? descriptor);
    }

    /// <summary>
    /// Wide form of <see cref="SetDescFieldCharacter"/>: the text is encoded as
    /// UTF-16LE including its two-byte NUL terminator and BufferLength is the
    /// byte length passed to the driver (default: the encoded buffer length,
    /// terminator included). A negative value other than SQL_NTS exercises the
    /// reference's HY090 rule; an explicit value exercises byte-count and
    /// terminator handling.
    /// </summary>
    internal short SetDescFieldCharacterW(
        IntPtr descriptor,
        short recNumber,
        ushort field,
        string value,
        int? bufferLength = null,
        string[]? match = null,
        string? handleName = null,
        short diagType = Odbc.SQL_HANDLE_DESC,
        IntPtr? diagHandle = null)
    {
        byte[] text = Wide(value);
        int length = bufferLength ?? text.Length;
        IntPtr buffer = Marshal.AllocHGlobal(text.Length);
        try
        {
            Marshal.Copy(text, 0, buffer, text.Length);
            return Run(
                "set_desc_field_w",
                "SQLSetDescFieldW",
                Args(
                    ("handle", handleName ?? NameOf(descriptor)),
                    ("recNumber", (int)recNumber),
                    ("field", FieldIdentifierName(field)),
                    ("text", value),
                    ("bufferLength", length)),
                "assert",
                match ?? ["return"],
                () => Odbc.SQLSetDescFieldW(
                    descriptor, recNumber, (short)field, buffer, length),
                diagType,
                diagHandle ?? descriptor);
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    /// <summary>
    /// Set a descriptor record's type, length, precision, scale, and the three
    /// deferred pointers with SQLSetDescRec. Each non-null pointer is a zeroed
    /// pointer-sized buffer kept alive for the scenario; the addresses are
    /// process-specific, so the step records only whether each was null.
    /// </summary>
    internal short SetDescRec(
        IntPtr descriptor,
        short recNumber,
        short type,
        short subType,
        long length,
        short precision,
        short scale,
        bool nullDataPtr = false,
        bool nullStringLengthPtr = false,
        bool nullIndicatorPtr = false,
        string[]? match = null,
        string? handleName = null,
        short diagType = Odbc.SQL_HANDLE_DESC,
        IntPtr? diagHandle = null)
    {
        IntPtr dataPtr = IntPtr.Zero;
        if (!nullDataPtr)
        {
            dataPtr = AllocateZeroed(IntPtr.Size);
            allocations.Add(dataPtr);
        }
        IntPtr stringLengthPtr = IntPtr.Zero;
        if (!nullStringLengthPtr)
        {
            stringLengthPtr = AllocateZeroed(IntPtr.Size);
            allocations.Add(stringLengthPtr);
        }
        IntPtr indicatorPtr = IntPtr.Zero;
        if (!nullIndicatorPtr)
        {
            indicatorPtr = AllocateZeroed(IntPtr.Size);
            allocations.Add(indicatorPtr);
        }
        return Run(
            "set_desc_rec",
            "SQLSetDescRec",
            Args(
                ("handle", handleName ?? NameOf(descriptor)),
                ("recNumber", (int)recNumber),
                ("type", TargetTypeName(type)),
                ("subType", (int)subType),
                ("length", length),
                ("precision", (int)precision),
                ("scale", (int)scale),
                ("dataPtr", nullDataPtr ? "null" : "buffer"),
                ("stringLengthPtr", nullStringLengthPtr ? "null" : "buffer"),
                ("indicatorPtr", nullIndicatorPtr ? "null" : "buffer")),
            "assert",
            match ?? ["return"],
            () => Odbc.SQLSetDescRec(
                descriptor,
                recNumber,
                type,
                subType,
                (nint)length,
                precision,
                scale,
                dataPtr,
                stringLengthPtr,
                indicatorPtr),
            diagType,
            diagHandle ?? descriptor);
    }

    /// <summary>
    /// Copy every descriptor field except SQL_DESC_ALLOC_TYPE from the source
    /// handle to the target handle with SQLCopyDesc. The call has no value
    /// arguments, so the step records the two handle names. Diagnostics are
    /// captured through SQL_HANDLE_DESC on the target descriptor; an invalid
    /// source handle returns SQL_INVALID_HANDLE and posts no SQLSTATE.
    /// </summary>
    internal short CopyDesc(
        IntPtr source,
        IntPtr target,
        string[]? match = null,
        string? sourceName = null,
        string? targetName = null)
    {
        return Run(
            "copy_desc",
            "SQLCopyDesc",
            Args(
                ("source", sourceName ?? NameOf(source)),
                ("target", targetName ?? NameOf(target))),
            "assert",
            match ?? ["return", "sql_state"],
            () => Odbc.SQLCopyDesc(source, target),
            Odbc.SQL_HANDLE_DESC,
            target);
    }

    /// <summary>
    /// Set a statement attribute. Descriptor attributes take a handle or a null
    /// value, so <paramref name="valueKind"/> records which was passed.
    /// </summary>
    internal short SetStmtAttr(
        IntPtr statement,
        int attribute,
        IntPtr value,
        string valueKind,
        string[]? match = null)
    {
        return Run(
            "set_stmt_attr",
            "SQLSetStmtAttr",
            Args(
                ("handle", NameOf(statement)),
                ("attribute", StmtAttrName(attribute)),
                ("value", valueKind)),
            "assert",
            match ?? ["return", "sql_state"],
            () => Odbc.SQLSetStmtAttr(statement, attribute, value, 0),
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    private ScrollState ScrollStateFor(IntPtr statement)
    {
        if (!scrollStates.TryGetValue(statement, out ScrollState? state))
        {
            state = new ScrollState();
            scrollStates[statement] = state;
        }
        return state;
    }

    /// <summary>
    /// Set an integer statement attribute. SQLSetStmtAttr passes an integer
    /// attribute by value: <c>ValuePtr</c> is the value itself cast to a
    /// pointer, not a pointer to a buffer. The rowset size is tracked so a
    /// later fetch can size the row status array.
    /// </summary>
    internal short SetStmtAttrValue(
        IntPtr statement,
        int attribute,
        long value,
        string[]? match = null)
    {
        short rc = Run(
            "set_stmt_attr",
            "SQLSetStmtAttr",
            Args(
                ("handle", NameOf(statement)),
                ("attribute", StmtAttrName(attribute)),
                ("value", value)),
            "assert",
            match ?? ["return", "sql_state"],
            () => Odbc.SQLSetStmtAttr(statement, attribute, (IntPtr)value, 0),
            Odbc.SQL_HANDLE_STMT,
            statement);
        if (Succeeded(rc))
        {
            ScrollState state = ScrollStateFor(statement);
            if (attribute is Odbc.SQL_ATTR_ROW_ARRAY_SIZE or Odbc.SQL_ROWSET_SIZE)
            {
                state.RowArraySize = (int)Math.Clamp(value, 0, ScrollState.StatusCapacity);
            }
        }
        return rc;
    }

    /// <summary>
    /// Set the row status pointer. The array has room for
    /// <see cref="ScrollState.StatusCapacity"/> SQLUSMALLINT entries and is
    /// zeroed before the call.
    /// </summary>
    internal short SetStmtAttrRowStatusPtr(IntPtr statement, string[]? match = null)
    {
        IntPtr buffer = AllocateZeroed(ScrollState.StatusCapacity * sizeof(ushort));
        allocations.Add(buffer);
        short rc = Run(
            "set_stmt_attr",
            "SQLSetStmtAttr",
            Args(
                ("handle", NameOf(statement)),
                ("attribute", StmtAttrName(Odbc.SQL_ATTR_ROW_STATUS_PTR)),
                ("value", "rowStatus")),
            "assert",
            match ?? ["return", "sql_state"],
            () => Odbc.SQLSetStmtAttr(statement, Odbc.SQL_ATTR_ROW_STATUS_PTR, buffer, 0),
            Odbc.SQL_HANDLE_STMT,
            statement);
        if (Succeeded(rc))
        {
            ScrollStateFor(statement).RowStatusPtr = buffer;
        }
        return rc;
    }

    /// <summary>Set the rows-fetched pointer to a zeroed SQLULEN buffer.</summary>
    internal short SetStmtAttrRowsFetchedPtr(IntPtr statement, string[]? match = null)
    {
        IntPtr buffer = AllocateZeroed(IntPtr.Size);
        allocations.Add(buffer);
        short rc = Run(
            "set_stmt_attr",
            "SQLSetStmtAttr",
            Args(
                ("handle", NameOf(statement)),
                ("attribute", StmtAttrName(Odbc.SQL_ATTR_ROWS_FETCHED_PTR)),
                ("value", "rowsFetched")),
            "assert",
            match ?? ["return", "sql_state"],
            () => Odbc.SQLSetStmtAttr(statement, Odbc.SQL_ATTR_ROWS_FETCHED_PTR, buffer, 0),
            Odbc.SQL_HANDLE_STMT,
            statement);
        if (Succeeded(rc))
        {
            ScrollStateFor(statement).RowsFetchedPtr = buffer;
        }
        return rc;
    }

    /// <summary>
    /// Set the row bind-offset pointer to a SQLULEN holding
    /// <paramref name="offset"/>. SQLFetch and SQLFetchScroll add it to every
    /// bound data pointer; SQLExtendedFetch ignores it.
    /// </summary>
    internal short SetStmtAttrBindOffsetPtr(
        IntPtr statement,
        long offset,
        string[]? match = null)
    {
        IntPtr buffer = AllocateZeroed(IntPtr.Size);
        allocations.Add(buffer);
        Marshal.WriteIntPtr(buffer, (IntPtr)offset);
        short rc = Run(
            "set_stmt_attr",
            "SQLSetStmtAttr",
            Args(
                ("handle", NameOf(statement)),
                ("attribute", StmtAttrName(Odbc.SQL_ATTR_ROW_BIND_OFFSET_PTR)),
                ("value", "bindOffset"),
                ("offset", offset)),
            "assert",
            match ?? ["return", "sql_state"],
            () => Odbc.SQLSetStmtAttr(statement, Odbc.SQL_ATTR_ROW_BIND_OFFSET_PTR, buffer, 0),
            Odbc.SQL_HANDLE_STMT,
            statement);
        if (Succeeded(rc))
        {
            ScrollState state = ScrollStateFor(statement);
            state.BindOffsetPtr = buffer;
            state.BindOffset = (int)offset;
        }
        return rc;
    }

    /// <summary>
    /// Point SQL_ATTR_FETCH_BOOKMARK_PTR at the retained data buffer bound to
    /// <paramref name="column"/>. The application retrieves a bookmark with a
    /// bound column 0 and then feeds the same cell back to
    /// SQLFetchScroll(SQL_FETCH_BOOKMARK); the value is driver-defined, so this
    /// round trip is what makes the scenario portable.
    /// </summary>
    internal short SetStmtAttrFetchBookmarkPtrFromColumn(
        IntPtr statement,
        ushort column,
        string[]? match = null)
    {
        if (!bindings.TryGetValue(column, out ColumnBinding? binding) || binding is null)
        {
            throw new InvalidOperationException(
                $"column {column} is not bound; cannot set the fetch bookmark pointer");
        }
        return Run(
            "set_stmt_attr",
            "SQLSetStmtAttr",
            Args(
                ("handle", NameOf(statement)),
                ("attribute", StmtAttrName(Odbc.SQL_ATTR_FETCH_BOOKMARK_PTR)),
                ("value", "fetchBookmark"),
                ("column", (int)column)),
            "assert",
            match ?? ["return", "sql_state"],
            () => Odbc.SQLSetStmtAttr(
                statement,
                Odbc.SQL_ATTR_FETCH_BOOKMARK_PTR,
                binding.Data,
                0),
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    /// <summary>
    /// Point SQL_ATTR_FETCH_BOOKMARK_PTR at a retained 8-byte cell holding
    /// <paramref name="bookmark"/> in little-endian order. The host's variable
    /// bookmark is 8 bytes and its fixed bookmark is the low 4 bytes; the one
    /// cell serves both modes.
    /// </summary>
    internal short SetStmtAttrFetchBookmarkPtrValue(
        IntPtr statement,
        long bookmark,
        string[]? match = null)
    {
        IntPtr buffer = AllocateZeroed(sizeof(long));
        allocations.Add(buffer);
        Marshal.WriteInt64(buffer, bookmark);
        return Run(
            "set_stmt_attr",
            "SQLSetStmtAttr",
            Args(
                ("handle", NameOf(statement)),
                ("attribute", StmtAttrName(Odbc.SQL_ATTR_FETCH_BOOKMARK_PTR)),
                ("value", "fetchBookmarkValue"),
                ("bookmark", bookmark)),
            "assert",
            match ?? ["return", "sql_state"],
            () => Odbc.SQLSetStmtAttr(
                statement,
                Odbc.SQL_ATTR_FETCH_BOOKMARK_PTR,
                buffer,
                0),
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    /// <summary>
    /// Read an integer statement attribute into a zeroed SQLULEN buffer and
    /// record the value. BufferLength and StringLengthPtr are ignored for an
    /// integer attribute.
    /// </summary>
    internal short GetStmtAttrValue(
        IntPtr statement,
        int attribute,
        string[]? match = null)
    {
        long value = 0;
        bool succeeded = false;
        short rc = Run(
            "get_stmt_attr",
            "SQLGetStmtAttr",
            Args(
                ("handle", NameOf(statement)),
                ("attribute", StmtAttrName(attribute))),
            "assert",
            match ?? ["return", "result"],
            () =>
            {
                IntPtr buffer = AllocateZeroed(IntPtr.Size);
                try
                {
                    short code = Odbc.SQLGetStmtAttr(statement, attribute, buffer, 0, out _);
                    value = Marshal.ReadIntPtr(buffer).ToInt64();
                    succeeded = Succeeded(code);
                    return code;
                }
                finally
                {
                    Marshal.FreeHGlobal(buffer);
                }
            },
            Odbc.SQL_HANDLE_STMT,
            statement,
            step =>
            {
                if (succeeded)
                {
                    step.Result = new Dictionary<string, object?>
                    {
                        ["value"] = value,
                    };
                }
            });
        return rc;
    }

    /// <summary>
    /// Fetch a rowset with SQLFetchScroll. The step records the rows-fetched
    /// value and the row status array when the scenario set those attributes,
    /// plus the bound column data with the bind offset applied.
    /// </summary>
    internal short FetchScroll(
        IntPtr statement,
        short orientation,
        nint offset,
        string? id = null,
        string[]? match = null,
        bool recordBindings = true)
    {
        ScrollState state = ScrollStateFor(statement);
        short returnCode = Odbc.SQL_SUCCESS;
        return Run(
            id ?? "fetch_scroll",
            "SQLFetchScroll",
            Args(
                ("handle", NameOf(statement)),
                ("orientation", FetchOrientationName(orientation)),
                ("offset", (long)offset)),
            "assert",
            match ?? ["return"],
            () => returnCode = Odbc.SQLFetchScroll(statement, orientation, offset),
            Odbc.SQL_HANDLE_STMT,
            statement,
            step => RecordFetchOutputs(
                step,
                state,
                returnCode,
                applyBindOffset: true,
                recordBindings: recordBindings));
    }

    /// <summary>
    /// Fetch a rowset with the ODBC 2.x SQLExtendedFetch. The row count and
    /// row statuses come from the call's own output buffers; the statement
    /// attributes SQL_ATTR_ROWS_FETCHED_PTR and SQL_ATTR_ROW_STATUS_PTR are
    /// recorded only to prove this entrypoint does not write them. The bind
    /// offset is ignored, so bound data is read at the binding pointer.
    /// </summary>
    internal short ExtendedFetch(
        IntPtr statement,
        short orientation,
        nint offset,
        bool recordBindings = true,
        string? id = null,
        string[]? match = null)
    {
        ScrollState state = ScrollStateFor(statement);
        IntPtr rowCount = AllocateZeroed(IntPtr.Size);
        IntPtr rowStatus = AllocateZeroed(ScrollState.StatusCapacity * sizeof(ushort));
        allocations.Add(rowCount);
        allocations.Add(rowStatus);
        nuint count = 0;
        short returnCode = Odbc.SQL_SUCCESS;
        Dictionary<string, object?> args = Args(
            ("handle", NameOf(statement)),
            ("orientation", FetchOrientationName(orientation)),
            ("offset", (long)offset),
            ("rowCount", "buffer"),
            ("rowStatusArray", "buffer"));
        return Run(
            id ?? "extended_fetch",
            "SQLExtendedFetch",
            args,
            "assert",
            match ?? ["return"],
            () => returnCode = Odbc.SQLExtendedFetch(
                statement,
                (ushort)orientation,
                offset,
                out count,
                rowStatus),
            Odbc.SQL_HANDLE_STMT,
            statement,
            step =>
            {
                bool wroteOutputs = Succeeded(returnCode) || returnCode == Odbc.SQL_NO_DATA;
                Dictionary<string, object?> result = new();
                if (wroteOutputs)
                {
                    result["rowCount"] = (long)count;
                }
                if (Succeeded(returnCode))
                {
                    result["rowStatus"] = ReadRowStatus(rowStatus, state.RowArraySize);
                }
                // The 3.x attributes are not written by SQLExtendedFetch.
                if (state.RowsFetchedPtr != IntPtr.Zero)
                {
                    result["stmtRowsFetched"] =
                        Marshal.ReadIntPtr(state.RowsFetchedPtr).ToInt64();
                }
                if (state.RowStatusPtr != IntPtr.Zero)
                {
                    result["stmtRowStatus"] =
                        ReadRowStatus(state.RowStatusPtr, state.RowArraySize);
                }
                if (recordBindings && bindings.Count > 0 && Succeeded(returnCode))
                {
                    result["bindings"] = BindingResult(0);
                }
                if (result.Count > 0)
                {
                    step.Result = result;
                }
            });
    }

    private void RecordFetchOutputs(
        StepRecord step,
        ScrollState state,
        short returnCode,
        bool applyBindOffset,
        bool recordBindings)
    {
        bool wroteOutputs = Succeeded(returnCode) || returnCode == Odbc.SQL_NO_DATA;
        if (!wroteOutputs)
        {
            return;
        }
        Dictionary<string, object?> result = new();
        if (state.RowsFetchedPtr != IntPtr.Zero)
        {
            result["rowsFetched"] = Marshal.ReadIntPtr(state.RowsFetchedPtr).ToInt64();
        }
        if (Succeeded(returnCode) && state.RowStatusPtr != IntPtr.Zero)
        {
            result["rowStatus"] = ReadRowStatus(state.RowStatusPtr, state.RowArraySize);
        }
        if (recordBindings && Succeeded(returnCode) && bindings.Count > 0)
        {
            result["bindings"] = BindingResult(applyBindOffset ? state.BindOffset : 0);
        }
        if (result.Count > 0)
        {
            step.Result = result;
        }
    }

    private static List<string> ReadRowStatus(IntPtr buffer, int count)
    {
        List<string> statuses = new();
        for (int index = 0; index < count; index++)
        {
            ushort status = (ushort)Marshal.ReadInt16(buffer, index * sizeof(ushort));
            statuses.Add(RowStatusName(status));
        }
        return statuses;
    }

    private static string RowStatusName(ushort status)
    {
        return status switch
        {
            Odbc.SQL_ROW_SUCCESS => "SQL_ROW_SUCCESS",
            Odbc.SQL_ROW_DELETED => "SQL_ROW_DELETED",
            Odbc.SQL_ROW_UPDATED => "SQL_ROW_UPDATED",
            Odbc.SQL_ROW_NOROW => "SQL_ROW_NOROW",
            Odbc.SQL_ROW_ADDED => "SQL_ROW_ADDED",
            Odbc.SQL_ROW_ERROR => "SQL_ROW_ERROR",
            Odbc.SQL_ROW_SUCCESS_WITH_INFO => "SQL_ROW_SUCCESS_WITH_INFO",
            _ => $"SQL_ROW({status})",
        };
    }

    private static string FetchOrientationName(int orientation)
    {
        return orientation switch
        {
            Odbc.SQL_FETCH_NEXT => "SQL_FETCH_NEXT",
            Odbc.SQL_FETCH_FIRST => "SQL_FETCH_FIRST",
            Odbc.SQL_FETCH_LAST => "SQL_FETCH_LAST",
            Odbc.SQL_FETCH_PRIOR => "SQL_FETCH_PRIOR",
            Odbc.SQL_FETCH_ABSOLUTE => "SQL_FETCH_ABSOLUTE",
            Odbc.SQL_FETCH_RELATIVE => "SQL_FETCH_RELATIVE",
            Odbc.SQL_FETCH_RESUME => "SQL_FETCH_RESUME",
            Odbc.SQL_FETCH_BOOKMARK => "SQL_FETCH_BOOKMARK",
            _ => $"FetchOrientation({orientation})",
        };
    }

    /// <summary>
    /// Bind one parameter. The value and indicator buffers are zeroed and kept
    /// alive for the scenario so a later SQLGetDescField can read the APD
    /// binding pointers. The value buffer is sized for the C target; a
    /// variable-length, deferred, or unknown C target gets a representative
    /// buffer. <paramref name="nullValue"/>/<paramref name="nullIndicator"/>
    /// pass the reference's null pointers, and <paramref name="indicatorValue"/>
    /// seeds the indicator cell (for example SQL_NULL_DATA or a data-at-
    /// execution indicator). <paramref name="valueToken"/> binds a data-at-
    /// execution parameter: its value pointer is the application token that
    /// SQLParamData returns, so no value buffer is allocated.
    /// </summary>
    internal short BindParameter(
        IntPtr statement,
        ushort parameterNumber,
        short valueType,
        short parameterType,
        nuint columnSize,
        short decimalDigits,
        string[]? match = null,
        string role = "assert",
        int? initialValue = null,
        short inputOutputType = Odbc.SQL_PARAM_INPUT,
        bool nullValue = false,
        bool nullIndicator = false,
        long? indicatorValue = null,
        nint? bufferLength = null,
        long? valueToken = null,
        string? textValue = null,
        int? typedIntegerValue = null,
        double? doubleValue = null,
        float? floatValue = null,
        (short Year, short Month, short Day)? dateValue = null,
        (short Hour, short Minute, short Second)? timeValue = null,
        (short Year, short Month, short Day, short Hour, short Minute, short Second, uint Fraction)?
            timestampValue = null)
    {
        int valueSize = ParameterProbeSize(valueType);
        IntPtr data = IntPtr.Zero;
        string valueKind;
        if (valueToken is long token)
        {
            // Data-at-execution: ParameterValuePtr is an application-defined
            // token returned through SQLParamData, never dereferenced.
            data = new IntPtr(token);
            valueKind = "token";
        }
        else if (!nullValue)
        {
            data = AllocateZeroed(valueSize);
            allocations.Add(data);
            valueKind = "buffer";
        }
        else
        {
            valueKind = "null";
        }
        IntPtr indicator = IntPtr.Zero;
        if (!nullIndicator)
        {
            indicator = AllocateZeroed(IntPtr.Size);
            allocations.Add(indicator);
            Marshal.WriteIntPtr(indicator, (IntPtr)(indicatorValue ?? 0));
        }
        if (initialValue is int initial && !nullValue && valueToken is null)
        {
            // Seed a SQL_C_SLONG parameter buffer and report its length, so a
            // later copy from another descriptor's binding is distinguishable
            // from the value bound here.
            Marshal.WriteInt32(data, initial);
            if (!nullIndicator)
            {
                Marshal.WriteIntPtr(indicator, (IntPtr)valueSize);
            }
        }
        // A typed value seeds the C buffer with a real bound value so an
        // executed parameter exercises the C-to-SQL conversion. Only one
        // variant is authored per call; the indicator is the value's length.
        Dictionary<string, object?>? typedValue = null;
        int outputReadSize = valueSize;
        if (!nullValue && valueToken is null)
        {
            long typedIndicator = 0;
            byte[]? bytes = null;
            Dictionary<string, object?>? recorded = null;
            if (textValue is string text)
            {
                bytes = valueType == Odbc.SQL_C_WCHAR ? Wide(text) : Ansi(text);
                typedIndicator = bytes.Length - (valueType == Odbc.SQL_C_WCHAR ? 2 : 1);
                outputReadSize = bytes.Length;
                recorded = new Dictionary<string, object?> { ["text"] = text };
            }
            else if (typedIntegerValue is int integer)
            {
                bytes = BitConverter.GetBytes(integer);
                typedIndicator = bytes.Length;
                recorded = new Dictionary<string, object?> { ["integer"] = integer };
            }
            else if (doubleValue is double approximate)
            {
                bytes = BitConverter.GetBytes(approximate);
                typedIndicator = bytes.Length;
                recorded = new Dictionary<string, object?> { ["double"] = approximate };
            }
            else if (floatValue is float single)
            {
                bytes = BitConverter.GetBytes(single);
                typedIndicator = bytes.Length;
                recorded = new Dictionary<string, object?> { ["float"] = single };
            }
            else if (dateValue is { } date)
            {
                bytes = DateBytes(date.Year, date.Month, date.Day);
                typedIndicator = bytes.Length;
                recorded = new Dictionary<string, object?>
                {
                    ["date"] = $"{date.Year:D4}-{date.Month:D2}-{date.Day:D2}",
                };
            }
            else if (timeValue is { } time)
            {
                bytes = TimeBytes(time.Hour, time.Minute, time.Second);
                typedIndicator = bytes.Length;
                recorded = new Dictionary<string, object?>
                {
                    ["time"] = $"{time.Hour:D2}:{time.Minute:D2}:{time.Second:D2}",
                };
            }
            else if (timestampValue is { } timestamp)
            {
                bytes = TimestampBytes(
                    timestamp.Year,
                    timestamp.Month,
                    timestamp.Day,
                    timestamp.Hour,
                    timestamp.Minute,
                    timestamp.Second,
                    timestamp.Fraction);
                typedIndicator = bytes.Length;
                recorded = new Dictionary<string, object?>
                {
                    ["timestamp"] =
                        $"{timestamp.Year:D4}-{timestamp.Month:D2}-{timestamp.Day:D2}T"
                        + $"{timestamp.Hour:D2}:{timestamp.Minute:D2}:{timestamp.Second:D2}"
                        + (timestamp.Fraction == 0
                            ? string.Empty
                            : $".{timestamp.Fraction:D9}".TrimEnd('0')),
                };
            }
            if (bytes is not null)
            {
                if (bytes.Length > valueSize)
                {
                    throw new InvalidOperationException(
                        $"typed parameter value is {bytes.Length} bytes, but the "
                        + $"{TargetTypeName(valueType)} buffer is {valueSize}");
                }
                // SQL_C_DEFAULT and SQL_C_BINARY are probe-sized (256 bytes);
                // read back only the typed value's image. Fixed C targets keep
                // their C type size (for example 16 for SQL_C_GUID and 19 for
                // SQL_C_NUMERIC, which a 4-byte integer seed does not fill).
                if (valueType == Odbc.SQL_C_DEFAULT || valueType == Odbc.SQL_C_BINARY)
                {
                    outputReadSize = bytes.Length;
                }
                Marshal.Copy(bytes, 0, data, bytes.Length);
                if (!nullIndicator && indicatorValue is null)
                {
                    Marshal.WriteIntPtr(indicator, (IntPtr)typedIndicator);
                }
                typedValue = recorded;
            }
        }
        if (inputOutputType is Odbc.SQL_PARAM_INPUT_OUTPUT or Odbc.SQL_PARAM_OUTPUT
            && !nullValue && valueToken is null)
        {
            // A later SQLExecute writes the returned value into this buffer.
            parameterOutputs[parameterNumber] = (data, indicator, outputReadSize);
        }
        nint length = bufferLength
            ?? (nint)(nullValue || valueToken is not null ? 0 : valueSize);
        List<(string Key, object? Value)> args =
        [
            ("handle", NameOf(statement)),
            ("parameter", (int)parameterNumber),
            ("inputOutputType", ParameterKindName(inputOutputType)),
            ("valueType", TargetTypeName(valueType)),
            ("parameterType", DataTypeName(parameterType)),
            ("columnSize", (ulong)columnSize),
            ("decimalDigits", (int)decimalDigits),
            ("value", valueKind),
            ("indicator", nullIndicator ? "null" : "buffer"),
        ];
        if (valueToken is long applicationToken)
        {
            args.Add(("token", applicationToken));
        }
        if (!nullIndicator && indicatorValue is long seeded)
        {
            args.Add(("indicatorValue", seeded));
        }
        if (bufferLength is nint authored)
        {
            args.Add(("bufferLength", (long)authored));
        }
        if (typedValue is not null)
        {
            args.Add(("typedValue", typedValue));
        }
        return Run(
            "bind_parameter",
            "SQLBindParameter",
            Args([.. args]),
            role,
            match ?? ["return"],
            () => Odbc.SQLBindParameter(
                statement,
                parameterNumber,
                inputOutputType,
                valueType,
                parameterType,
                columnSize,
                decimalDigits,
                data,
                length,
                indicator),
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    /// <summary>
    /// Ask SQLParamData which data-at-execution parameter to supply next. The
    /// output cell is kept alive for the scenario. On SQL_NEED_DATA the step
    /// records the returned application token in <c>result.valuePtr</c>, so a
    /// two-parameter scenario asserts the ascending return order; on the final
    /// call the token is undefined and is not recorded.
    /// </summary>
    internal short ParamData(
        IntPtr statement,
        string role = "assert",
        string[]? match = null,
        string handleName = "stmt")
    {
        IntPtr valuePtr = AllocateZeroed(IntPtr.Size);
        allocations.Add(valuePtr);
        long token = 0;
        short code = 0;
        return Run(
            "param_data",
            "SQLParamData",
            Args(("handle", handleName)),
            role,
            match ?? ["return", "sql_state"],
            () =>
            {
                code = Odbc.SQLParamData(statement, valuePtr);
                token = Marshal.ReadIntPtr(valuePtr).ToInt64();
                return code;
            },
            Odbc.SQL_HANDLE_STMT,
            statement,
            step =>
            {
                if (code == Odbc.SQL_NEED_DATA)
                {
                    step.Result = new Dictionary<string, object?>
                    {
                        ["valuePtr"] = token,
                    };
                }
            });
    }

    /// <summary>
    /// Call SQLParamData with a null <c>ValuePtrPtr</c>. The reference page's
    /// SQLSTATE table omits it, but the general argument rule makes a required
    /// output pointer null an error (the Driver Manager screens it as HY009).
    /// </summary>
    internal short ParamDataNullOutput(
        IntPtr statement,
        string[]? match = null)
    {
        return Run(
            "param_data_null_output",
            "SQLParamData",
            Args(("handle", NameOf(statement)), ("valuePtrPtr", "null")),
            "assert",
            match ?? ["return", "sql_state"],
            () => Odbc.SQLParamData(statement, IntPtr.Zero),
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    /// <summary>
    /// Send one chunk of a character data-at-execution value. <c>data</c> is
    /// recorded as text; <paramref name="strLenOrInd"/> is passed unchanged
    /// (default: the text's byte count), so SQL_NTS can be authored, and
    /// <paramref name="nullData"/> passes a null DataPtr with SQL_NULL_DATA.
    /// The buffer always carries a trailing NUL, as SQL_NTS requires.
    /// </summary>
    internal short PutData(
        IntPtr statement,
        string text,
        long? strLenOrInd = null,
        bool nullData = false,
        string role = "assert",
        string[]? match = null)
    {
        // Ansi() appends the SQL_NTS terminator; the data length excludes it.
        byte[]? bytes = nullData ? null : Ansi(text);
        long dataLength = bytes is null ? 0 : bytes.Length - 1;
        long length = nullData
            ? Odbc.SQL_NULL_DATA
            : strLenOrInd ?? dataLength;
        return Run(
            "put_data",
            "SQLPutData",
            Args(
                ("handle", NameOf(statement)),
                ("data", nullData ? null : text),
                ("length", length)),
            role,
            match ?? ["return", "sql_state"],
            () =>
            {
                if (bytes is null)
                {
                    return Odbc.SQLPutData(statement, IntPtr.Zero, (nint)length);
                }
                IntPtr buffer = AllocateZeroed(bytes.Length);
                try
                {
                    Marshal.Copy(bytes, 0, buffer, bytes.Length);
                    return Odbc.SQLPutData(statement, buffer, (nint)length);
                }
                finally
                {
                    Marshal.FreeHGlobal(buffer);
                }
            },
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    /// <summary>
    /// Send one fixed-width C value through SQLPutData. For a non-character C
    /// type the driver ignores <c>StrLen_or_Ind</c> and sends the whole C
    /// value, so a second call for the same parameter is HY019.
    /// </summary>
    internal short PutDataInteger(
        IntPtr statement,
        int value,
        string role = "assert",
        string[]? match = null)
    {
        return Run(
            "put_data",
            "SQLPutData",
            Args(
                ("handle", NameOf(statement)),
                ("data", "integer"),
                ("value", value),
                ("length", (long)sizeof(int))),
            role,
            match ?? ["return", "sql_state"],
            () =>
            {
                IntPtr buffer = AllocateZeroed(sizeof(int));
                try
                {
                    Marshal.WriteInt32(buffer, value);
                    return Odbc.SQLPutData(statement, buffer, sizeof(int));
                }
                finally
                {
                    Marshal.FreeHGlobal(buffer);
                }
            },
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    /// <summary>
    /// Call SQLPutData with a null DataPtr and an explicit non-null length.
    /// The reference marks HY009 (DM) unless the length is 0, SQL_DEFAULT_PARAM,
    /// or SQL_NULL_DATA.
    /// </summary>
    internal short PutDataNullPointer(
        IntPtr statement,
        long length,
        string[]? match = null)
    {
        return Run(
            "put_data_null_pointer",
            "SQLPutData",
            Args(
                ("handle", NameOf(statement)),
                ("data", "null"),
                ("length", length)),
            "assert",
            match ?? ["return", "sql_state"],
            () => Odbc.SQLPutData(statement, IntPtr.Zero, (nint)length),
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    /// <summary>
    /// A representative value-buffer size for a C target. Fixed-length targets
    /// use their C size; variable-length and deferred targets get a buffer
    /// large enough for the bind-time record, and an unknown target (the HY003
    /// probe) also gets a representative buffer because its size is undefined.
    /// </summary>
    private static int ParameterProbeSize(short valueType)
    {
        if (valueType is Odbc.SQL_C_CHAR or Odbc.SQL_C_WCHAR or Odbc.SQL_C_BINARY
            or Odbc.SQL_C_DEFAULT)
        {
            return 256;
        }
        try
        {
            return Odbc.CTypeSize(valueType);
        }
        catch (ArgumentOutOfRangeException)
        {
            return 256;
        }
    }

    private static byte[] DateBytes(short year, short month, short day)
    {
        byte[] bytes = new byte[6];
        BitConverter.TryWriteBytes(bytes.AsSpan(0, 2), year);
        BitConverter.TryWriteBytes(bytes.AsSpan(2, 2), (ushort)month);
        BitConverter.TryWriteBytes(bytes.AsSpan(4, 2), (ushort)day);
        return bytes;
    }

    private static byte[] TimeBytes(short hour, short minute, short second)
    {
        byte[] bytes = new byte[6];
        BitConverter.TryWriteBytes(bytes.AsSpan(0, 2), (ushort)hour);
        BitConverter.TryWriteBytes(bytes.AsSpan(2, 2), (ushort)minute);
        BitConverter.TryWriteBytes(bytes.AsSpan(4, 2), (ushort)second);
        return bytes;
    }

    private static byte[] TimestampBytes(
        short year,
        short month,
        short day,
        short hour,
        short minute,
        short second,
        uint fraction)
    {
        byte[] bytes = new byte[16];
        BitConverter.TryWriteBytes(bytes.AsSpan(0, 2), year);
        BitConverter.TryWriteBytes(bytes.AsSpan(2, 2), (ushort)month);
        BitConverter.TryWriteBytes(bytes.AsSpan(4, 2), (ushort)day);
        BitConverter.TryWriteBytes(bytes.AsSpan(6, 2), (ushort)hour);
        BitConverter.TryWriteBytes(bytes.AsSpan(8, 2), (ushort)minute);
        BitConverter.TryWriteBytes(bytes.AsSpan(10, 2), (ushort)second);
        BitConverter.TryWriteBytes(bytes.AsSpan(12, 4), fraction);
        return bytes;
    }

    /// <summary>
    /// Fetch the next row. When columns are bound, the step records what the
    /// driver wrote into each bound buffer and its length/indicator value, in
    /// column order. The buffers are undefined on a failed fetch, so the
    /// result is recorded only for SQL_SUCCESS / SQL_SUCCESS_WITH_INFO.
    /// </summary>
    internal short Fetch(
        IntPtr statement,
        string? id = null,
        string[]? match = null,
        string role = "assert",
        string handle = "stmt")
    {
        short returnCode = Odbc.SQL_SUCCESS;
        return Run(
            id ?? "fetch",
            "SQLFetch",
            Args(("handle", handle)),
            role,
            match ?? ["return"],
            () => returnCode = Odbc.SQLFetch(statement),
            Odbc.SQL_HANDLE_STMT,
            statement,
            step =>
            {
                if (bindings.Count > 0 && Succeeded(returnCode))
                {
                    step.Result = BindingResult(0);
                }
            });
    }

    internal short CloseCursor(
        IntPtr statement,
        string[]? match = null,
        string role = "assert")
    {
        return Run(
            "close_cursor",
            "SQLCloseCursor",
            Args(("handle", NameOf(statement))),
            role,
            match ?? ["return", "sql_state"],
            () => Odbc.SQLCloseCursor(statement),
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    /// <summary>
    /// Advance to the next result set or row count of the executed batch.
    /// SQL_SUCCESS positions on the next result, SQL_NO_DATA means every
    /// result has been processed, and a state error (for example an idle
    /// statement, or no open cursor) is captured by the returned SQLSTATE.
    /// </summary>
    internal short MoreResults(
        IntPtr statement,
        string? id = null,
        string[]? match = null,
        string role = "assert")
    {
        return Run(
            id ?? "more_results",
            "SQLMoreResults",
            Args(("handle", NameOf(statement))),
            role,
            match ?? ["return", "sql_state"],
            () => Odbc.SQLMoreResults(statement),
            Odbc.SQL_HANDLE_STMT,
            statement);
    }

    internal short GetData(
        IntPtr statement,
        ushort column,
        short targetType,
        int bufferLength,
        string[]? match = null,
        bool nullIndicator = false,
        bool nullTarget = false)
    {
        // The driver ignores BufferLength for fixed-length C targets and
        // assumes the buffer is large enough for the C type, so allocate at
        // least the type size. Character and binary targets use the authored
        // byte length. SQL_C_DEFAULT's target is driver-chosen, so probe with
        // a generous fixed buffer.
        int allocation = targetType == Odbc.SQL_C_DEFAULT
            ? Math.Max(bufferLength, DefaultTargetProbeBytes)
            : IsVariableLengthTarget(targetType)
                ? Math.Max(bufferLength, 1)
                : Math.Max(bufferLength, Math.Max(CTypeSizeOrZero(targetType), 1));
        IntPtr buffer = Marshal.AllocHGlobal(allocation);
        try
        {
            nint indicator = 0;
            IntPtr target = nullTarget ? IntPtr.Zero : buffer;
            short returnCode = Odbc.SQL_SUCCESS;
            List<(string Key, object? Value)> args =
            [
                ("handle", "stmt"),
                ("column", (int)column),
                ("targetType", TargetTypeName(targetType)),
                ("bufferLength", bufferLength),
            ];
            // Only the argument-validation scenarios carry these; adding them
            // unconditionally would rewrite every existing SQLGetData step.
            if (nullIndicator)
            {
                args.Add(("nullIndicator", true));
            }
            if (nullTarget)
            {
                args.Add(("nullTarget", true));
            }
            return Run(
                "get_data",
                "SQLGetData",
                Args(args.ToArray()),
                "assert",
                match ?? ["return", "sql_state"],
                () => returnCode = nullIndicator
                    ? Odbc.SQLGetDataPointer(
                        statement,
                        column,
                        targetType,
                        target,
                        bufferLength,
                        IntPtr.Zero)
                    : Odbc.SQLGetData(
                        statement,
                        column,
                        targetType,
                        target,
                        bufferLength,
                        out indicator),
                Odbc.SQL_HANDLE_STMT,
                statement,
                // With no indicator or no target there is no observable write,
                // and the reference leaves the buffers undefined on an error.
                step => step.Result = nullIndicator || nullTarget
                    ? null
                    : GetDataResult(
                        buffer,
                        allocation,
                        bufferLength,
                        targetType,
                        (long)indicator,
                        returnCode));
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    /// <summary>
    /// Record every bound column's fetched value. The indicator is the
    /// captured length/indicator value (null when no indicator buffer was
    /// bound); character targets record text, fixed-length targets record the
    /// raw C bytes in lowercase hex. A NULL cell records only the indicator
    /// (and <c>text: null</c> for character targets).
    /// </summary>
    private Dictionary<string, object?> BindingResult(int bindOffset)
    {
        List<Dictionary<string, object?>> values = new();
        foreach (ColumnBinding binding in bindings.Values.OrderBy(binding => binding.Column))
        {
            Dictionary<string, object?> entry = new()
            {
                ["column"] = (int)binding.Column,
            };
            IntPtr data = binding.Data + bindOffset;
            int allocation = Math.Max(binding.Allocation - bindOffset, 0);
            long? indicator = binding.HasIndicator
                ? Marshal.ReadIntPtr(binding.Indicator + bindOffset).ToInt64()
                : null;
            entry["indicator"] = indicator;
            if (binding.Column == 0)
            {
                // A bookmark is driver-defined opaque bytes (and its length is
                // driver-defined too), so only the indicator is portable. The
                // replay asserts the same indicator without comparing the
                // bytes, which differ between SQL Server and flex-odbc.
                values.Add(entry);
                continue;
            }
            if (indicator == Odbc.SQL_NULL_DATA)
            {
                if (IsCharacterTarget(binding.TargetType))
                {
                    entry["text"] = null;
                }
            }
            else if (binding.TargetType == Odbc.SQL_C_CHAR)
            {
                entry["text"] = ReadNullTerminatedAnsi(data, allocation);
            }
            else if (binding.TargetType == Odbc.SQL_C_WCHAR)
            {
                entry["text"] = ReadWideText(data, allocation);
            }
            else if (binding.TargetType is Odbc.SQL_C_BINARY or Odbc.SQL_C_DEFAULT)
            {
                int available = AvailableBytes(allocation, indicator ?? 0);
                entry["hex"] = Convert.ToHexString(ReadBytes(data, available))
                    .ToLowerInvariant();
            }
            else if (binding.TargetType == Odbc.SQL_C_NUMERIC)
            {
                AddNumericFields(entry, data);
            }
            else
            {
                int size = CTypeSizeOrZero(binding.TargetType);
                if (size > 0)
                {
                    byte[] bytes = new byte[size];
                    Marshal.Copy(data, bytes, 0, size);
                    entry["hex"] = Convert.ToHexString(bytes).ToLowerInvariant();
                }
            }
            values.Add(entry);
        }
        return new Dictionary<string, object?>
        {
            ["bindings"] = values,
        };
    }

    /// <summary>
    /// The allocation for a bound data buffer. Character targets use the
    /// authored byte length (at least one byte so the pointer is valid);
    /// fixed-length targets ignore BufferLength and need the C type's size.
    /// Types the conversion layer defers get a small placeholder buffer: the
    /// capture never reads it because those binds are not followed by a fetch.
    /// </summary>
    // Slack behind a binding allocation. A driver that applies a non-null bind
    // offset in a mode where the reference says it should not (SQLSRV32 on
    // SQLExtendedFetch) can still write inside the block instead of past it.
    private const int BindingGuardBytes = 16;

    // SQL_C_DEFAULT has no C type of its own: the driver picks one from the
    // source SQL type. A 256-byte probe holds every fixed default (the largest
    // is the 16-byte timestamp) and a short character default.
    private const int DefaultTargetProbeBytes = 256;

    private static int BindingAllocation(short targetType, int bufferLength)
    {
        if (targetType == Odbc.SQL_C_DEFAULT)
        {
            return Math.Max(bufferLength, DefaultTargetProbeBytes);
        }
        if (IsVariableLengthTarget(targetType))
        {
            return Math.Max(bufferLength, 1);
        }
        return Math.Max(bufferLength, Math.Max(CTypeSizeOrZero(targetType), 64));
    }

    private static int CTypeSizeOrZero(short targetType)
    {
        try
        {
            return Odbc.CTypeSize(targetType);
        }
        catch (ArgumentOutOfRangeException)
        {
            return 0;
        }
    }

    private static IntPtr AllocateZeroed(int size)
    {
        IntPtr buffer = Marshal.AllocHGlobal(size);
        Marshal.Copy(new byte[size], 0, buffer, size);
        return buffer;
    }

    /// <summary>
    /// Read an ANSI character buffer up to its NUL terminator. Bound
    /// character buffers are always NUL-terminated by the driver (truncating
    /// when the data does not fit), so the scan is bounded by the allocation.
    /// </summary>
    private static string ReadNullTerminatedAnsi(IntPtr buffer, int allocation)
    {
        int length = 0;
        while (length < allocation && Marshal.ReadByte(buffer, length) != 0)
        {
            length++;
        }
        byte[] bytes = new byte[length];
        if (length > 0)
        {
            Marshal.Copy(buffer, bytes, 0, length);
        }
        return AnsiString(bytes, length);
    }

    /// <summary>
    /// Record what SQLGetData wrote. Character targets keep the ANSI text
    /// capture; wide targets decode UTF-16LE; fixed-length targets record the
    /// raw C value as lowercase hex because the C bytes are the conversion's
    /// observable result. A NULL cell records only the indicator (the buffer
    /// contents are undefined).
    /// </summary>
    private static Dictionary<string, object?> GetDataResult(
        IntPtr buffer,
        int allocation,
        int bufferLength,
        short targetType,
        long indicator,
        short returnCode)
    {
        Dictionary<string, object?> result = new()
        {
            ["indicator"] = indicator,
        };
        if (indicator == Odbc.SQL_NULL_DATA)
        {
            if (IsCharacterTarget(targetType))
            {
                result["text"] = null;
            }
            return result;
        }
        switch (targetType)
        {
            case Odbc.SQL_C_CHAR:
                // Preserve the original ANSI capture, including its empty text
                // on calls that returned no data.
                result["text"] = ReadText(buffer, bufferLength, indicator);
                return result;
            case Odbc.SQL_C_WCHAR:
                if (!Succeeded(returnCode))
                {
                    return result;
                }
                result["text"] = ReadWideText(buffer, allocation);
                return result;
            case Odbc.SQL_C_BINARY:
            case Odbc.SQL_C_DEFAULT:
                // Binary and driver-chosen default targets have no fixed C
                // type in the record. The indicator is the byte count the
                // driver wrote or made available, so record exactly that many
                // leading bytes.
                if (!Succeeded(returnCode))
                {
                    return result;
                }
                result["hex"] = Convert.ToHexString(
                    ReadBytes(buffer, AvailableBytes(allocation, indicator)))
                    .ToLowerInvariant();
                return result;
            case Odbc.SQL_C_NUMERIC:
                // SQL_NUMERIC_STRUCT: precision (1), scale (1), sign (1), and
                // a 16-byte little-endian scaled integer. Precision is
                // driver-defined, so it is recorded in the spec but not in the
                // matched result.
                if (!Succeeded(returnCode))
                {
                    return result;
                }
                AddNumericFields(result, buffer);
                return result;
            default:
                // Fixed-length buffer contents are undefined unless the
                // conversion succeeded; recording them would make the capture
                // non-deterministic.
                if (!Succeeded(returnCode))
                {
                    return result;
                }
                int size = CTypeSizeOrZero(targetType);
                result["hex"] = Convert.ToHexString(ReadBytes(buffer, size))
                    .ToLowerInvariant();
                return result;
        }
    }

    /// <summary>
    /// How many leading bytes of a binary or default target the driver made
    /// available this call: the indicator, bounded by the allocation.
    /// </summary>
    private static int AvailableBytes(int allocation, long indicator)
    {
        if (indicator <= 0)
        {
            return 0;
        }
        return (int)Math.Min(indicator, allocation);
    }

    /// <summary>
    /// Record the reference-defined fields of SQL_NUMERIC_STRUCT: the signed
    /// scale, the sign (1 positive, 0 negative), and the 16-byte little-endian
    /// scaled integer. The precision byte is driver-defined and omitted.
    /// </summary>
    private static void AddNumericFields(Dictionary<string, object?> entry, IntPtr buffer)
    {
        sbyte scale = unchecked((sbyte)Marshal.ReadByte(buffer, 1));
        byte sign = Marshal.ReadByte(buffer, 2);
        byte[] value = ReadBytes(IntPtr.Add(buffer, 3), 16);
        entry["scale"] = (int)scale;
        entry["sign"] = (int)sign;
        entry["val"] = Convert.ToHexString(value).ToLowerInvariant();
    }

    private static byte[] ReadBytes(IntPtr buffer, int length)
    {
        byte[] bytes = new byte[Math.Max(length, 0)];
        if (bytes.Length > 0)
        {
            Marshal.Copy(buffer, bytes, 0, bytes.Length);
        }
        return bytes;
    }

    private static bool IsVariableLengthTarget(short targetType)
    {
        return targetType is Odbc.SQL_C_CHAR or Odbc.SQL_C_WCHAR or Odbc.SQL_C_BINARY;
    }

    /// <summary>
    /// Whether a target carries text, so a NULL cell records `text: null` and
    /// a success records decoded text instead of raw bytes.
    /// </summary>
    private static bool IsCharacterTarget(short targetType)
    {
        return targetType is Odbc.SQL_C_CHAR or Odbc.SQL_C_WCHAR;
    }

    /// <summary>
    /// Decode a UTF-16LE output buffer up to the first NUL unit. Invalid UTF-16
    /// (a truncation that split a surrogate pair) decodes with U+FFFD, which is
    /// serializable and matches <see cref="WideString"/>'s behavior.
    /// </summary>
    private static string WideText(IntPtr buffer, int allocation)
    {
        byte[] bytes = new byte[Math.Max(allocation, 0)];
        Marshal.Copy(buffer, bytes, 0, bytes.Length);
        return WideString(bytes);
    }

    /// <summary>
    /// Decode UTF-16LE SQLWCHAR units up to the driver's NUL terminator. The
    /// indicator's units for wide buffers are driver-specific (the SQL Server
    /// driver reports byte counts), so the terminator scan is unit-agnostic.
    /// </summary>
    private static string ReadWideText(IntPtr buffer, int allocation)
    {
        int units = Math.Max(allocation, 0) / 2;
        char[] characters = new char[units];
        int count = 0;
        for (; count < units; count++)
        {
            short unit = Marshal.ReadInt16(buffer, count * 2);
            if (unit == 0)
            {
                break;
            }
            characters[count] = (char)unit;
        }
        return new string(characters, 0, count);
    }

    internal short GetDiagRecord(short handleType, IntPtr handle, short record)
    {
        byte[] state = new byte[6];
        byte[] message = new byte[1024];
        short textLength = 0;
        int nativeError = 0;
        return Run(
            $"diag_rec_{record}",
            "SQLGetDiagRec",
            Args(("handleType", HandleTypeName(handleType)), ("record", (int)record)),
            "assert",
            ["return"],
            () => Odbc.SQLGetDiagRec(
                handleType,
                handle,
                record,
                state,
                out nativeError,
                message,
                (short)message.Length,
                out textLength),
            handleType,
            IntPtr.Zero,
            step => step.Result = new Dictionary<string, object?>
            {
                ["sqlState"] = AnsiString(state, 5),
                ["nativeError"] = nativeError,
                ["message"] = AnsiString(message, textLength),
            });
    }

    internal short GetDiagNumber(short handleType, IntPtr handle, out int number)
    {
        IntPtr buffer = Marshal.AllocHGlobal(sizeof(int));
        try
        {
            short stringLength = 0;
            short rc = Run(
                "diag_number",
                "SQLGetDiagField",
                Args(("handleType", HandleTypeName(handleType)), ("identifier", "SQL_DIAG_NUMBER")),
                "assert",
                ["return"],
                () => Odbc.SQLGetDiagField(
                    handleType,
                    handle,
                    0,
                    Odbc.SQL_DIAG_NUMBER,
                    buffer,
                    sizeof(int),
                    out stringLength),
                handleType,
                IntPtr.Zero,
                step => step.Result = new Dictionary<string, object?>
                {
                    ["count"] = Marshal.ReadInt32(buffer),
                });
            number = Marshal.ReadInt32(buffer);
            return rc;
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    /// <summary>
    /// Read <c>SQL_DIAG_CURSOR_ROW_COUNT</c>, an SQLLEN header field. The
    /// reference ignores <c>RecNumber</c> and <c>BufferLength</c> for a header
    /// field; the call records the requested <paramref name="recNumber"/> so
    /// the replay can reproduce it, and the value only when the call succeeds.
    /// </summary>
    internal short GetDiagCursorRowCount(
        short handleType,
        IntPtr handle,
        short recNumber = 0,
        string[]? match = null)
    {
        IntPtr buffer = Marshal.AllocHGlobal(sizeof(long));
        try
        {
            Marshal.WriteInt64(buffer, 0);
            short stringLength = 0;
            bool succeeded = false;
            short rc = Run(
                "diag_cursor_row_count",
                "SQLGetDiagField",
                Args(
                    ("handleType", HandleTypeName(handleType)),
                    ("identifier", "SQL_DIAG_CURSOR_ROW_COUNT"),
                    ("recNumber", (int)recNumber),
                    ("bufferLength", sizeof(long))),
                "assert",
                match ?? ["return", "result"],
                () =>
                {
                    short code = Odbc.SQLGetDiagField(
                        handleType,
                        handle,
                        recNumber,
                        Odbc.SQL_DIAG_CURSOR_ROW_COUNT,
                        buffer,
                        sizeof(long),
                        out stringLength);
                    succeeded = Succeeded(code);
                    return code;
                },
                handleType,
                handle,
                step =>
                {
                    if (!succeeded)
                    {
                        return;
                    }
                    step.Result = new Dictionary<string, object?>
                    {
                        ["value"] = Marshal.ReadInt64(buffer),
                    };
                });
            return rc;
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    /// <summary>Release anything the scenario did not free, without recording steps.</summary>
    internal void Cleanup()
    {
        foreach (IntPtr allocation in allocations)
        {
            Marshal.FreeHGlobal(allocation);
        }
        allocations.Clear();
        bindings.Clear();
        foreach (IntPtr extra in extraStatements)
        {
            if (extra != IntPtr.Zero)
            {
                Odbc.SQLFreeHandle(Odbc.SQL_HANDLE_STMT, extra);
            }
        }
        extraStatements.Clear();
        foreach (IntPtr descriptor in descriptors)
        {
            Odbc.SQLFreeHandle(Odbc.SQL_HANDLE_DESC, descriptor);
        }
        descriptors.Clear();
        desc = IntPtr.Zero;
        if (stmt != IntPtr.Zero)
        {
            Odbc.SQLFreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            stmt = IntPtr.Zero;
        }
        if (dbc != IntPtr.Zero)
        {
            Odbc.SQLFreeHandle(Odbc.SQL_HANDLE_DBC, dbc);
            dbc = IntPtr.Zero;
        }
        if (env != IntPtr.Zero)
        {
            Odbc.SQLFreeHandle(Odbc.SQL_HANDLE_ENV, env);
            env = IntPtr.Zero;
        }
    }

    private short Run(
        string id,
        string call,
        Dictionary<string, object?> args,
        string role,
        string[] match,
        Func<short> action,
        short diagType,
        IntPtr diagHandle,
        Action<StepRecord>? customize = null,
        DiagnosticSelection diagnosticSelection = DiagnosticSelection.First)
    {
        string uniqueId = NextId(id);
        short rc = action();
        List<DiagRecord>? diagnostics = null;
        if (diagHandle != IntPtr.Zero && rc != Odbc.SQL_SUCCESS)
        {
            diagnostics = CaptureDiagnostics(diagType, diagHandle);
        }

        StepRecord step = new()
        {
            Id = uniqueId,
            Call = call,
            Role = role,
            Args = args,
            Return = ReturnSymbol(rc),
            ReturnCode = rc,
            Origin = Origin(rc, diagHandle, diagnostics),
            Match = [.. match],
        };
        if (diagnostics is { Count: > 0 })
        {
            step.Diagnostics = diagnostics;
            DiagRecord selected = diagnosticSelection == DiagnosticSelection.Last
                ? diagnostics[^1]
                : diagnostics[0];
            step.SqlState = selected.SqlState;
            step.NativeError = selected.NativeError;
            step.Message = selected.Message;
            // Tell the replay runner which record the asserted state came
            // from: multi-record captures (connect emits informational
            // records before the truncation state) select the last one.
            step.Args["diagnostic"] = diagnosticSelection == DiagnosticSelection.Last
                ? "last"
                : "first";
        }
        customize?.Invoke(step);
        steps.Add(step);
        return rc;
    }

    private string NextId(string baseName)
    {
        counters.TryGetValue(baseName, out int count);
        counters[baseName] = count + 1;
        return count == 0 ? baseName : $"{baseName}_{count + 1}";
    }

    private void Remember(IntPtr handle, string name)
    {
        if (handle != IntPtr.Zero)
        {
            names.Add((handle, name));
        }
    }

    private string NameOf(IntPtr handle)
    {
        if (handle == IntPtr.Zero)
        {
            return "null";
        }
        foreach ((IntPtr known, string name) in names)
        {
            if (known == handle)
            {
                return name;
            }
        }
        return "bogus";
    }

    private static IntPtr AllocHandleOut(short handleType, IntPtr input, out short rc)
    {
        IntPtr output = Marshal.AllocHGlobal(IntPtr.Size);
        try
        {
            rc = Odbc.SQLAllocHandle(handleType, input, output);
            return Marshal.ReadIntPtr(output);
        }
        finally
        {
            Marshal.FreeHGlobal(output);
        }
    }

    private static List<DiagRecord> CaptureDiagnostics(short handleType, IntPtr handle)
    {
        List<DiagRecord> records = new();
        for (short record = 1; record <= 10; record++)
        {
            byte[] state = new byte[6];
            byte[] message = new byte[1024];
            short textLength = 0;
            int nativeError = 0;
            short rc = Odbc.SQLGetDiagRec(
                handleType,
                handle,
                record,
                state,
                out nativeError,
                message,
                (short)message.Length,
                out textLength);
            if (rc == Odbc.SQL_NO_DATA)
            {
                break;
            }
            if (rc != Odbc.SQL_SUCCESS && rc != Odbc.SQL_SUCCESS_WITH_INFO)
            {
                break;
            }
            records.Add(new DiagRecord
            {
                SqlState = AnsiString(state, 5),
                NativeError = nativeError,
                Message = AnsiString(message, textLength),
            });
        }
        return records;
    }

    private static string Origin(short rc, IntPtr diagHandle, List<DiagRecord>? diagnostics)
    {
        if (rc == Odbc.SQL_INVALID_HANDLE)
        {
            return "dm";
        }
        if (diagHandle == IntPtr.Zero && !Succeeded(rc) && rc != Odbc.SQL_NO_DATA)
        {
            return "dm";
        }
        if (diagnostics is not null && diagnostics.Exists(IsServerState))
        {
            return "server";
        }
        return "driver";
    }

    private static bool IsServerState(DiagRecord record)
    {
        return record.SqlState.Length >= 2
            && (record.SqlState.StartsWith("42", StringComparison.Ordinal)
                || record.SqlState.StartsWith("S0", StringComparison.Ordinal));
    }

    private static bool Succeeded(short rc)
    {
        return rc == Odbc.SQL_SUCCESS || rc == Odbc.SQL_SUCCESS_WITH_INFO;
    }

    private static string ReturnSymbol(short rc)
    {
        return rc switch
        {
            Odbc.SQL_SUCCESS => "SQL_SUCCESS",
            Odbc.SQL_SUCCESS_WITH_INFO => "SQL_SUCCESS_WITH_INFO",
            Odbc.SQL_NEED_DATA => "SQL_NEED_DATA",
            Odbc.SQL_NO_DATA => "SQL_NO_DATA",
            Odbc.SQL_ERROR => "SQL_ERROR",
            Odbc.SQL_INVALID_HANDLE => "SQL_INVALID_HANDLE",
            _ => $"SQLRETURN({rc})",
        };
    }

    private static Dictionary<string, object?> Args(params (string Key, object? Value)[] pairs)
    {
        Dictionary<string, object?> args = new();
        foreach ((string key, object? value) in pairs)
        {
            args[key] = value;
        }
        return args;
    }

    /// <summary>
    /// Split an ODBC connection string into its keyword values: keys end at
    /// <c>=</c>, values end at an unbraced <c>;</c>, and braces escape
    /// <c>}}</c> per the reference grammar. Keys are case-insensitive.
    /// </summary>
    private static Dictionary<string, string> ParseConnectionString(string text)
    {
        Dictionary<string, string> values = new(StringComparer.OrdinalIgnoreCase);
        int index = 0;
        while (index < text.Length)
        {
            int equals = text.IndexOf('=', index);
            if (equals < 0)
            {
                break;
            }
            string key = text[index..equals].Trim();
            index = equals + 1;
            StringBuilder value = new();
            if (index < text.Length && text[index] == '{')
            {
                index++;
                while (index < text.Length)
                {
                    if (text[index] == '}')
                    {
                        if (index + 1 < text.Length && text[index + 1] == '}')
                        {
                            value.Append('}');
                            index += 2;
                            continue;
                        }
                        index++;
                        break;
                    }
                    value.Append(text[index]);
                    index++;
                }
            }
            else
            {
                int semicolon = text.IndexOf(';', index);
                if (semicolon < 0)
                {
                    semicolon = text.Length;
                }
                value.Append(text[index..semicolon]);
                index = semicolon;
            }
            if (key.Length > 0)
            {
                values[key] = value.ToString().TrimEnd();
            }
            if (index < text.Length && text[index] == ';')
            {
                index++;
            }
        }
        return values;
    }

    private static bool IsSecretKey(string key)
    {
        return key.Equals("Uid", StringComparison.OrdinalIgnoreCase)
            || key.Equals("Pwd", StringComparison.OrdinalIgnoreCase);
    }

    private static string Braced(string value)
    {
        return "{" + value.Replace("}", "}}") + "}";
    }

    private string ConnectionValue(string key)
    {
        return ParseConnectionString(connectionString)[key];
    }

    private const string DATA_SOURCES = "ODBC Data Sources";

    private static byte[] Ansi(string value)
    {
        return AnsiCodePage.Encode(value);
    }

    /// <summary>
    /// UTF-16LE code units for a wide entrypoint, including the two-byte NUL
    /// terminator (the capture tool passes <c>SQL_NTS</c> by default). A C#
    /// string's <c>Length</c> is already the SQLWCHAR unit count.
    /// </summary>
    private static byte[] Wide(string value)
    {
        byte[] units = Encoding.Unicode.GetBytes(value);
        Array.Resize(ref units, units.Length + 2);
        return units;
    }

    /// <summary>
    /// Decode UTF-16LE text a wide entrypoint wrote, stopping at the first NUL
    /// SQLWCHAR unit. The terminator is two bytes and there is no code-page
    /// conversion, unlike <see cref="AnsiString"/>.
    /// </summary>
    private static string WideString(byte[] buffer)
    {
        int units = 0;
        while ((units + 1) * 2 <= buffer.Length
            && (buffer[units * 2] != 0 || buffer[units * 2 + 1] != 0))
        {
            units++;
        }
        return Encoding.Unicode.GetString(buffer, 0, units * 2);
    }

    private static string AnsiString(byte[] buffer, int length)
    {
        return AnsiCodePage.Decode(buffer, length);
    }

    private static string? ReadText(IntPtr buffer, int bufferLength, long indicator)
    {
        if (indicator == Odbc.SQL_NULL_DATA)
        {
            return null;
        }
        int available = indicator < 0
            ? bufferLength
            : (int)Math.Min(indicator, bufferLength);
        if (available <= 0)
        {
            return string.Empty;
        }
        byte[] bytes = new byte[available];
        Marshal.Copy(buffer, bytes, 0, available);
        return AnsiString(bytes, available);
    }

    private static object DriverCompletionName(ushort driverCompletion)
    {
        return driverCompletion switch
        {
            Odbc.SQL_DRIVER_NOPROMPT => "SQL_DRIVER_NOPROMPT",
            Odbc.SQL_DRIVER_COMPLETE => "SQL_DRIVER_COMPLETE",
            Odbc.SQL_DRIVER_PROMPT => "SQL_DRIVER_PROMPT",
            Odbc.SQL_DRIVER_COMPLETE_REQUIRED => "SQL_DRIVER_COMPLETE_REQUIRED",
            // An undefined value is the HY110 probe; keep the raw number.
            _ => (int)driverCompletion,
        };
    }

    private static string HandleTypeName(short handleType)
    {
        return handleType switch
        {
            Odbc.SQL_HANDLE_ENV => "SQL_HANDLE_ENV",
            Odbc.SQL_HANDLE_DBC => "SQL_HANDLE_DBC",
            Odbc.SQL_HANDLE_STMT => "SQL_HANDLE_STMT",
            Odbc.SQL_HANDLE_DESC => "SQL_HANDLE_DESC",
            _ => $"SQL_HANDLE({handleType})",
        };
    }

    private static string HandleTypeSuffix(short handleType)
    {
        return handleType switch
        {
            Odbc.SQL_HANDLE_ENV => "env",
            Odbc.SQL_HANDLE_DBC => "dbc",
            Odbc.SQL_HANDLE_STMT => "stmt",
            Odbc.SQL_HANDLE_DESC => "desc",
            _ => "handle",
        };
    }

    private static string OptionName(ushort option)
    {
        return option switch
        {
            Odbc.SQL_CLOSE => "SQL_CLOSE",
            Odbc.SQL_DROP => "SQL_DROP",
            Odbc.SQL_UNBIND => "SQL_UNBIND",
            Odbc.SQL_RESET_PARAMS => "SQL_RESET_PARAMS",
            _ => $"option({option})",
        };
    }

    private static string ParameterKindName(short kind)
    {
        return kind switch
        {
            Odbc.SQL_PARAM_INPUT => "SQL_PARAM_INPUT",
            Odbc.SQL_PARAM_INPUT_OUTPUT => "SQL_PARAM_INPUT_OUTPUT",
            Odbc.SQL_PARAM_OUTPUT => "SQL_PARAM_OUTPUT",
            Odbc.SQL_PARAM_INPUT_OUTPUT_STREAM => "SQL_PARAM_INPUT_OUTPUT_STREAM",
            Odbc.SQL_PARAM_OUTPUT_STREAM => "SQL_PARAM_OUTPUT_STREAM",
            _ => $"ParameterKind({kind})",
        };
    }

    private static string TargetTypeName(short targetType)
    {
        return targetType switch
        {
            Odbc.SQL_C_CHAR => "SQL_C_CHAR",
            Odbc.SQL_C_WCHAR => "SQL_C_WCHAR",
            Odbc.SQL_C_BIT => "SQL_C_BIT",
            Odbc.SQL_C_STINYINT => "SQL_C_STINYINT",
            Odbc.SQL_C_UTINYINT => "SQL_C_UTINYINT",
            Odbc.SQL_C_SSHORT => "SQL_C_SSHORT",
            Odbc.SQL_C_USHORT => "SQL_C_USHORT",
            Odbc.SQL_C_SLONG => "SQL_C_SLONG",
            Odbc.SQL_C_ULONG => "SQL_C_ULONG",
            Odbc.SQL_C_SBIGINT => "SQL_C_SBIGINT",
            Odbc.SQL_C_UBIGINT => "SQL_C_UBIGINT",
            Odbc.SQL_C_FLOAT => "SQL_C_FLOAT",
            Odbc.SQL_C_DOUBLE => "SQL_C_DOUBLE",
            Odbc.SQL_C_TYPE_DATE => "SQL_C_TYPE_DATE",
            Odbc.SQL_C_TYPE_TIME => "SQL_C_TYPE_TIME",
            Odbc.SQL_C_TYPE_TIMESTAMP => "SQL_C_TYPE_TIMESTAMP",
            Odbc.SQL_C_DEFAULT => "SQL_C_DEFAULT",
            Odbc.SQL_C_BINARY => "SQL_C_BINARY",
            Odbc.SQL_C_NUMERIC => "SQL_C_NUMERIC",
            Odbc.SQL_C_GUID => "SQL_C_GUID",
            Odbc.SQL_C_INTERVAL_YEAR => "SQL_C_INTERVAL_YEAR",
            Odbc.SQL_C_INTERVAL_MONTH => "SQL_C_INTERVAL_MONTH",
            Odbc.SQL_C_INTERVAL_DAY => "SQL_C_INTERVAL_DAY",
            Odbc.SQL_C_INTERVAL_HOUR => "SQL_C_INTERVAL_HOUR",
            Odbc.SQL_C_INTERVAL_MINUTE => "SQL_C_INTERVAL_MINUTE",
            Odbc.SQL_C_INTERVAL_SECOND => "SQL_C_INTERVAL_SECOND",
            Odbc.SQL_C_INTERVAL_YEAR_TO_MONTH => "SQL_C_INTERVAL_YEAR_TO_MONTH",
            Odbc.SQL_C_INTERVAL_DAY_TO_HOUR => "SQL_C_INTERVAL_DAY_TO_HOUR",
            Odbc.SQL_C_INTERVAL_DAY_TO_MINUTE => "SQL_C_INTERVAL_DAY_TO_MINUTE",
            Odbc.SQL_C_INTERVAL_DAY_TO_SECOND => "SQL_C_INTERVAL_DAY_TO_SECOND",
            Odbc.SQL_C_INTERVAL_HOUR_TO_MINUTE => "SQL_C_INTERVAL_HOUR_TO_MINUTE",
            Odbc.SQL_C_INTERVAL_HOUR_TO_SECOND => "SQL_C_INTERVAL_HOUR_TO_SECOND",
            Odbc.SQL_C_INTERVAL_MINUTE_TO_SECOND => "SQL_C_INTERVAL_MINUTE_TO_SECOND",
            _ => $"SQL_C({targetType})",
        };
    }

    /// <summary>
    /// The captured symbol for a SQLColAttribute FieldIdentifier. An undefined
    /// identifier (the HY091 scenario) records its numeric value so a future
    /// replay mapping can pass the same number through.
    /// </summary>
    private static string FieldIdentifierName(ushort field)
    {
        return field switch
        {
            Odbc.SQL_DESC_COUNT => "SQL_DESC_COUNT",
            Odbc.SQL_DESC_TYPE => "SQL_DESC_TYPE",
            Odbc.SQL_DESC_LENGTH => "SQL_DESC_LENGTH",
            Odbc.SQL_COLUMN_LENGTH => "SQL_COLUMN_LENGTH",
            Odbc.SQL_COLUMN_PRECISION => "SQL_COLUMN_PRECISION",
            Odbc.SQL_COLUMN_SCALE => "SQL_COLUMN_SCALE",
            Odbc.SQL_DESC_PRECISION => "SQL_DESC_PRECISION",
            Odbc.SQL_DESC_SCALE => "SQL_DESC_SCALE",
            Odbc.SQL_DESC_NULLABLE => "SQL_DESC_NULLABLE",
            Odbc.SQL_DESC_NAME => "SQL_DESC_NAME",
            Odbc.SQL_DESC_UNNAMED => "SQL_DESC_UNNAMED",
            Odbc.SQL_DESC_OCTET_LENGTH => "SQL_DESC_OCTET_LENGTH",
            Odbc.SQL_DESC_DATETIME_INTERVAL_CODE => "SQL_DESC_DATETIME_INTERVAL_CODE",
            Odbc.SQL_DESC_CONCISE_TYPE => "SQL_DESC_CONCISE_TYPE",
            Odbc.SQL_DESC_DISPLAY_SIZE => "SQL_DESC_DISPLAY_SIZE",
            Odbc.SQL_DESC_UNSIGNED => "SQL_DESC_UNSIGNED",
            Odbc.SQL_DESC_FIXED_PREC_SCALE => "SQL_DESC_FIXED_PREC_SCALE",
            Odbc.SQL_DESC_UPDATABLE => "SQL_DESC_UPDATABLE",
            Odbc.SQL_DESC_AUTO_UNIQUE_VALUE => "SQL_DESC_AUTO_UNIQUE_VALUE",
            Odbc.SQL_DESC_CASE_SENSITIVE => "SQL_DESC_CASE_SENSITIVE",
            Odbc.SQL_DESC_SEARCHABLE => "SQL_DESC_SEARCHABLE",
            Odbc.SQL_DESC_TYPE_NAME => "SQL_DESC_TYPE_NAME",
            Odbc.SQL_DESC_TABLE_NAME => "SQL_DESC_TABLE_NAME",
            Odbc.SQL_DESC_SCHEMA_NAME => "SQL_DESC_SCHEMA_NAME",
            Odbc.SQL_DESC_CATALOG_NAME => "SQL_DESC_CATALOG_NAME",
            Odbc.SQL_DESC_LABEL => "SQL_DESC_LABEL",
            Odbc.SQL_DESC_BASE_COLUMN_NAME => "SQL_DESC_BASE_COLUMN_NAME",
            Odbc.SQL_DESC_BASE_TABLE_NAME => "SQL_DESC_BASE_TABLE_NAME",
            Odbc.SQL_DESC_LITERAL_PREFIX => "SQL_DESC_LITERAL_PREFIX",
            Odbc.SQL_DESC_LITERAL_SUFFIX => "SQL_DESC_LITERAL_SUFFIX",
            Odbc.SQL_DESC_LOCAL_TYPE_NAME => "SQL_DESC_LOCAL_TYPE_NAME",
            Odbc.SQL_DESC_NUM_PREC_RADIX => "SQL_DESC_NUM_PREC_RADIX",
            Odbc.SQL_DESC_ALLOC_TYPE => "SQL_DESC_ALLOC_TYPE",
            Odbc.SQL_DESC_ARRAY_SIZE => "SQL_DESC_ARRAY_SIZE",
            Odbc.SQL_DESC_ARRAY_STATUS_PTR => "SQL_DESC_ARRAY_STATUS_PTR",
            Odbc.SQL_DESC_BIND_OFFSET_PTR => "SQL_DESC_BIND_OFFSET_PTR",
            Odbc.SQL_DESC_BIND_TYPE => "SQL_DESC_BIND_TYPE",
            Odbc.SQL_DESC_ROWS_PROCESSED_PTR => "SQL_DESC_ROWS_PROCESSED_PTR",
            Odbc.SQL_DESC_OCTET_LENGTH_PTR => "SQL_DESC_OCTET_LENGTH_PTR",
            Odbc.SQL_DESC_INDICATOR_PTR => "SQL_DESC_INDICATOR_PTR",
            Odbc.SQL_DESC_DATA_PTR => "SQL_DESC_DATA_PTR",
            Odbc.SQL_DESC_PARAMETER_TYPE => "SQL_DESC_PARAMETER_TYPE",
            _ => $"FieldIdentifier({field})",
        };
    }

    /// <summary>
    /// The captured symbol for a statement attribute, so the four descriptor
    /// attributes are unambiguous in the step args.
    /// </summary>
    private static string StmtAttrName(int attribute)
    {
        return attribute switch
        {
            Odbc.SQL_ATTR_APP_ROW_DESC => "SQL_ATTR_APP_ROW_DESC",
            Odbc.SQL_ATTR_APP_PARAM_DESC => "SQL_ATTR_APP_PARAM_DESC",
            Odbc.SQL_ATTR_IMP_ROW_DESC => "SQL_ATTR_IMP_ROW_DESC",
            Odbc.SQL_ATTR_IMP_PARAM_DESC => "SQL_ATTR_IMP_PARAM_DESC",
            Odbc.SQL_ATTR_MAX_ROWS => "SQL_ATTR_MAX_ROWS",
            Odbc.SQL_ATTR_ROW_BIND_TYPE => "SQL_ATTR_ROW_BIND_TYPE",
            Odbc.SQL_ATTR_CURSOR_TYPE => "SQL_ATTR_CURSOR_TYPE",
            Odbc.SQL_ATTR_CONCURRENCY => "SQL_ATTR_CONCURRENCY",
            Odbc.SQL_ATTR_KEYSET_SIZE => "SQL_ATTR_KEYSET_SIZE",
            Odbc.SQL_ROWSET_SIZE => "SQL_ROWSET_SIZE",
            Odbc.SQL_ATTR_USE_BOOKMARKS => "SQL_ATTR_USE_BOOKMARKS",
            Odbc.SQL_ATTR_ROW_NUMBER => "SQL_ATTR_ROW_NUMBER",
            Odbc.SQL_ATTR_FETCH_BOOKMARK_PTR => "SQL_ATTR_FETCH_BOOKMARK_PTR",
            Odbc.SQL_ATTR_ROW_BIND_OFFSET_PTR => "SQL_ATTR_ROW_BIND_OFFSET_PTR",
            Odbc.SQL_ATTR_ROW_STATUS_PTR => "SQL_ATTR_ROW_STATUS_PTR",
            Odbc.SQL_ATTR_ROWS_FETCHED_PTR => "SQL_ATTR_ROWS_FETCHED_PTR",
            Odbc.SQL_ATTR_ROW_ARRAY_SIZE => "SQL_ATTR_ROW_ARRAY_SIZE",
            Odbc.SQL_ATTR_CURSOR_SCROLLABLE => "SQL_ATTR_CURSOR_SCROLLABLE",
            Odbc.SQL_ATTR_CURSOR_SENSITIVITY => "SQL_ATTR_CURSOR_SENSITIVITY",
            _ => $"Attribute({attribute})",
        };
    }

    private enum DescFieldWidth
    {
        Small,
        Integer,
        Size,
    }

    /// <summary>
    /// The C width a descriptor field's documented type names. SQLGetDescField
    /// may write only the low 16 or 32 bits of a SQLULEN buffer, so the value is
    /// read back at the field's own width and sign-extended.
    /// </summary>
    private static DescFieldWidth DescFieldValueWidth(ushort field)
    {
        return field switch
        {
            Odbc.SQL_DESC_ARRAY_SIZE
                or Odbc.SQL_DESC_LENGTH
                or Odbc.SQL_DESC_OCTET_LENGTH
                or Odbc.SQL_DESC_DISPLAY_SIZE => DescFieldWidth.Size,
            Odbc.SQL_DESC_BIND_TYPE
                or Odbc.SQL_DESC_AUTO_UNIQUE_VALUE
                or Odbc.SQL_DESC_NUM_PREC_RADIX => DescFieldWidth.Integer,
            _ => DescFieldWidth.Small,
        };
    }

    /// <summary>
    /// The captured symbol for a SQLGetInfo InfoType. An undefined or
    /// implementation-specific value records its numeric form so a future
    /// replay mapping can pass the same number through.
    /// </summary>
    private static string InfoTypeName(ushort infoType)
    {
        return infoType switch
        {
            // SQL_ACTIVE_STATEMENTS and SQL_MAX_CONCURRENT_ACTIVITIES have the
            // same value; the canonical ODBC 3.x name is reported here.
            Odbc.SQL_MAX_CONCURRENT_ACTIVITIES => "SQL_MAX_CONCURRENT_ACTIVITIES",
            Odbc.SQL_TXN_CAPABLE => "SQL_TXN_CAPABLE",
            Odbc.SQL_DRIVER_NAME => "SQL_DRIVER_NAME",
            Odbc.SQL_DRIVER_VER => "SQL_DRIVER_VER",
            Odbc.SQL_DBMS_NAME => "SQL_DBMS_NAME",
            Odbc.SQL_DBMS_VER => "SQL_DBMS_VER",
            Odbc.SQL_DRIVER_ODBC_VER => "SQL_DRIVER_ODBC_VER",
            Odbc.SQL_GETDATA_EXTENSIONS => "SQL_GETDATA_EXTENSIONS",
            Odbc.SQL_MAX_DRIVER_CONNECTIONS => "SQL_MAX_DRIVER_CONNECTIONS",
            Odbc.SQL_DRIVER_HDBC => "SQL_DRIVER_HDBC",
            Odbc.SQL_SEARCH_PATTERN_ESCAPE => "SQL_SEARCH_PATTERN_ESCAPE",
            Odbc.SQL_STRING_FUNCTIONS => "SQL_STRING_FUNCTIONS",
            Odbc.SQL_COLUMN_ALIAS => "SQL_COLUMN_ALIAS",
            Odbc.SQL_GROUP_BY => "SQL_GROUP_BY",
            Odbc.SQL_IDENTIFIER_QUOTE_CHAR => "SQL_IDENTIFIER_QUOTE_CHAR",
            Odbc.SQL_MAX_IDENTIFIER_LEN => "SQL_MAX_IDENTIFIER_LEN",
            Odbc.SQL_MAX_COLUMNS_IN_GROUP_BY => "SQL_MAX_COLUMNS_IN_GROUP_BY",
            Odbc.SQL_MAX_COLUMNS_IN_ORDER_BY => "SQL_MAX_COLUMNS_IN_ORDER_BY",
            Odbc.SQL_MAX_COLUMNS_IN_SELECT => "SQL_MAX_COLUMNS_IN_SELECT",
            Odbc.SQL_MAX_CATALOG_NAME_LEN => "SQL_MAX_CATALOG_NAME_LEN",
            Odbc.SQL_MAX_SCHEMA_NAME_LEN => "SQL_MAX_SCHEMA_NAME_LEN",
            Odbc.SQL_MAX_TABLE_NAME_LEN => "SQL_MAX_TABLE_NAME_LEN",
            Odbc.SQL_MAX_COLUMN_NAME_LEN => "SQL_MAX_COLUMN_NAME_LEN",
            Odbc.SQL_OJ_CAPABILITIES => "SQL_OJ_CAPABILITIES",
            Odbc.SQL_SQL92_RELATIONAL_JOIN_OPERATORS => "SQL_SQL92_RELATIONAL_JOIN_OPERATORS",
            Odbc.SQL_SQL92_VALUE_EXPRESSIONS => "SQL_SQL92_VALUE_EXPRESSIONS",
            Odbc.SQL_CONVERT_FUNCTIONS => "SQL_CONVERT_FUNCTIONS",
            Odbc.SQL_NUMERIC_FUNCTIONS => "SQL_NUMERIC_FUNCTIONS",
            Odbc.SQL_SYSTEM_FUNCTIONS => "SQL_SYSTEM_FUNCTIONS",
            Odbc.SQL_TIMEDATE_FUNCTIONS => "SQL_TIMEDATE_FUNCTIONS",
            Odbc.SQL_TIMEDATE_ADD_INTERVALS => "SQL_TIMEDATE_ADD_INTERVALS",
            Odbc.SQL_TIMEDATE_DIFF_INTERVALS => "SQL_TIMEDATE_DIFF_INTERVALS",
            Odbc.SQL_ORDER_BY_COLUMNS_IN_SELECT => "SQL_ORDER_BY_COLUMNS_IN_SELECT",
            Odbc.SQL_SQL_CONFORMANCE => "SQL_SQL_CONFORMANCE",
            Odbc.SQL_ODBC_INTERFACE_CONFORMANCE => "SQL_ODBC_INTERFACE_CONFORMANCE",
            Odbc.SQL_CATALOG_NAME => "SQL_CATALOG_NAME",
            Odbc.SQL_CATALOG_NAME_SEPARATOR => "SQL_CATALOG_NAME_SEPARATOR",
            Odbc.SQL_CATALOG_LOCATION => "SQL_CATALOG_LOCATION",
            Odbc.SQL_CATALOG_USAGE => "SQL_CATALOG_USAGE",
            Odbc.SQL_SCHEMA_USAGE => "SQL_SCHEMA_USAGE",
            Odbc.SQL_CATALOG_TERM => "SQL_CATALOG_TERM",
            Odbc.SQL_SCHEMA_TERM => "SQL_SCHEMA_TERM",
            Odbc.SQL_TABLE_TERM => "SQL_TABLE_TERM",
            Odbc.SQL_CONVERT_BIGINT => "SQL_CONVERT_BIGINT",
            Odbc.SQL_CONVERT_BINARY => "SQL_CONVERT_BINARY",
            Odbc.SQL_CONVERT_BIT => "SQL_CONVERT_BIT",
            Odbc.SQL_CONVERT_CHAR => "SQL_CONVERT_CHAR",
            Odbc.SQL_CONVERT_DATE => "SQL_CONVERT_DATE",
            Odbc.SQL_CONVERT_DECIMAL => "SQL_CONVERT_DECIMAL",
            Odbc.SQL_CONVERT_DOUBLE => "SQL_CONVERT_DOUBLE",
            Odbc.SQL_CONVERT_FLOAT => "SQL_CONVERT_FLOAT",
            Odbc.SQL_CONVERT_INTEGER => "SQL_CONVERT_INTEGER",
            Odbc.SQL_CONVERT_LONGVARCHAR => "SQL_CONVERT_LONGVARCHAR",
            Odbc.SQL_CONVERT_NUMERIC => "SQL_CONVERT_NUMERIC",
            Odbc.SQL_CONVERT_REAL => "SQL_CONVERT_REAL",
            Odbc.SQL_CONVERT_SMALLINT => "SQL_CONVERT_SMALLINT",
            Odbc.SQL_CONVERT_TIME => "SQL_CONVERT_TIME",
            Odbc.SQL_CONVERT_TIMESTAMP => "SQL_CONVERT_TIMESTAMP",
            Odbc.SQL_CONVERT_TINYINT => "SQL_CONVERT_TINYINT",
            Odbc.SQL_CONVERT_VARBINARY => "SQL_CONVERT_VARBINARY",
            Odbc.SQL_CONVERT_VARCHAR => "SQL_CONVERT_VARCHAR",
            Odbc.SQL_CONVERT_LONGVARBINARY => "SQL_CONVERT_LONGVARBINARY",
            Odbc.SQL_CONVERT_WCHAR => "SQL_CONVERT_WCHAR",
            Odbc.SQL_CONVERT_INTERVAL_DAY_TIME => "SQL_CONVERT_INTERVAL_DAY_TIME",
            Odbc.SQL_CONVERT_INTERVAL_YEAR_MONTH => "SQL_CONVERT_INTERVAL_YEAR_MONTH",
            Odbc.SQL_CONVERT_WLONGVARCHAR => "SQL_CONVERT_WLONGVARCHAR",
            Odbc.SQL_CONVERT_WVARCHAR => "SQL_CONVERT_WVARCHAR",
            Odbc.SQL_CONVERT_GUID => "SQL_CONVERT_GUID",
            Odbc.SQL_ASYNC_MODE => "SQL_ASYNC_MODE",
            Odbc.SQL_FETCH_DIRECTION => "SQL_FETCH_DIRECTION",
            Odbc.SQL_CURSOR_COMMIT_BEHAVIOR => "SQL_CURSOR_COMMIT_BEHAVIOR",
            Odbc.SQL_CURSOR_ROLLBACK_BEHAVIOR => "SQL_CURSOR_ROLLBACK_BEHAVIOR",
            Odbc.SQL_SCROLL_CONCURRENCY => "SQL_SCROLL_CONCURRENCY",
            Odbc.SQL_SCROLL_OPTIONS => "SQL_SCROLL_OPTIONS",
            Odbc.SQL_ROW_UPDATES => "SQL_ROW_UPDATES",
            Odbc.SQL_BOOKMARK_PERSISTENCE => "SQL_BOOKMARK_PERSISTENCE",
            Odbc.SQL_STATIC_SENSITIVITY => "SQL_STATIC_SENSITIVITY",
            Odbc.SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1 => "SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1",
            Odbc.SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2 => "SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2",
            Odbc.SQL_STATIC_CURSOR_ATTRIBUTES1 => "SQL_STATIC_CURSOR_ATTRIBUTES1",
            Odbc.SQL_STATIC_CURSOR_ATTRIBUTES2 => "SQL_STATIC_CURSOR_ATTRIBUTES2",
            Odbc.SQL_KEYSET_CURSOR_ATTRIBUTES1 => "SQL_KEYSET_CURSOR_ATTRIBUTES1",
            Odbc.SQL_KEYSET_CURSOR_ATTRIBUTES2 => "SQL_KEYSET_CURSOR_ATTRIBUTES2",
            Odbc.SQL_DYNAMIC_CURSOR_ATTRIBUTES1 => "SQL_DYNAMIC_CURSOR_ATTRIBUTES1",
            Odbc.SQL_DYNAMIC_CURSOR_ATTRIBUTES2 => "SQL_DYNAMIC_CURSOR_ATTRIBUTES2",
            _ => $"InfoType({infoType})",
        };
    }

    /// <summary>
    /// The captured symbol for a SQLGetFunctions FunctionId, from the
    /// SQL_API_* defines in um/sql.h and um/sqlext.h. The two array selectors
    /// have their own symbols; an undefined value records its numeric form so
    /// the invalid-id scenario is unambiguous. SQL_API_SQLCOLATTRIBUTE and
    /// SQL_API_SQLCOLATTRIBUTES share 6; the canonical ODBC 3.x name is
    /// reported.
    /// </summary>
    private static string FunctionIdName(ushort id)
    {
        return id switch
        {
            Odbc.SQL_API_ALL_FUNCTIONS => "SQL_API_ALL_FUNCTIONS",
            1 => "SQL_API_SQLALLOCCONNECT",
            2 => "SQL_API_SQLALLOCENV",
            3 => "SQL_API_SQLALLOCSTMT",
            4 => "SQL_API_SQLBINDCOL",
            5 => "SQL_API_SQLCANCEL",
            6 => "SQL_API_SQLCOLATTRIBUTE",
            7 => "SQL_API_SQLCONNECT",
            8 => "SQL_API_SQLDESCRIBECOL",
            9 => "SQL_API_SQLDISCONNECT",
            10 => "SQL_API_SQLERROR",
            11 => "SQL_API_SQLEXECDIRECT",
            12 => "SQL_API_SQLEXECUTE",
            13 => "SQL_API_SQLFETCH",
            14 => "SQL_API_SQLFREECONNECT",
            15 => "SQL_API_SQLFREEENV",
            16 => "SQL_API_SQLFREESTMT",
            17 => "SQL_API_SQLGETCURSORNAME",
            18 => "SQL_API_SQLNUMRESULTCOLS",
            19 => "SQL_API_SQLPREPARE",
            20 => "SQL_API_SQLROWCOUNT",
            21 => "SQL_API_SQLSETCURSORNAME",
            22 => "SQL_API_SQLSETPARAM",
            23 => "SQL_API_SQLTRANSACT",
            24 => "SQL_API_SQLBULKOPERATIONS",
            40 => "SQL_API_SQLCOLUMNS",
            41 => "SQL_API_SQLDRIVERCONNECT",
            42 => "SQL_API_SQLGETCONNECTOPTION",
            43 => "SQL_API_SQLGETDATA",
            44 => "SQL_API_SQLGETFUNCTIONS",
            45 => "SQL_API_SQLGETINFO",
            46 => "SQL_API_SQLGETSTMTOPTION",
            47 => "SQL_API_SQLGETTYPEINFO",
            48 => "SQL_API_SQLPARAMDATA",
            49 => "SQL_API_SQLPUTDATA",
            50 => "SQL_API_SQLSETCONNECTOPTION",
            51 => "SQL_API_SQLSETSTMTOPTION",
            52 => "SQL_API_SQLSPECIALCOLUMNS",
            53 => "SQL_API_SQLSTATISTICS",
            54 => "SQL_API_SQLTABLES",
            55 => "SQL_API_SQLBROWSECONNECT",
            56 => "SQL_API_SQLCOLUMNPRIVILEGES",
            57 => "SQL_API_SQLDATASOURCES",
            58 => "SQL_API_SQLDESCRIBEPARAM",
            59 => "SQL_API_SQLEXTENDEDFETCH",
            60 => "SQL_API_SQLFOREIGNKEYS",
            61 => "SQL_API_SQLMORERESULTS",
            62 => "SQL_API_SQLNATIVESQL",
            63 => "SQL_API_SQLNUMPARAMS",
            64 => "SQL_API_SQLPARAMOPTIONS",
            65 => "SQL_API_SQLPRIMARYKEYS",
            66 => "SQL_API_SQLPROCEDURECOLUMNS",
            67 => "SQL_API_SQLPROCEDURES",
            68 => "SQL_API_SQLSETPOS",
            69 => "SQL_API_SQLSETSCROLLOPTIONS",
            70 => "SQL_API_SQLTABLEPRIVILEGES",
            71 => "SQL_API_SQLDRIVERS",
            72 => "SQL_API_SQLBINDPARAMETER",
            73 => "SQL_API_SQLALLOCHANDLESTD",
            79 => "SQL_API_SQLPRIVATEDRIVERS",
            Odbc.SQL_API_ODBC3_ALL_FUNCTIONS => "SQL_API_ODBC3_ALL_FUNCTIONS",
            1001 => "SQL_API_SQLALLOCHANDLE",
            1002 => "SQL_API_SQLBINDPARAM",
            1003 => "SQL_API_SQLCLOSECURSOR",
            1004 => "SQL_API_SQLCOPYDESC",
            1005 => "SQL_API_SQLENDTRAN",
            1006 => "SQL_API_SQLFREEHANDLE",
            1007 => "SQL_API_SQLGETCONNECTATTR",
            1008 => "SQL_API_SQLGETDESCFIELD",
            1009 => "SQL_API_SQLGETDESCREC",
            1010 => "SQL_API_SQLGETDIAGFIELD",
            1011 => "SQL_API_SQLGETDIAGREC",
            1012 => "SQL_API_SQLGETENVATTR",
            1014 => "SQL_API_SQLGETSTMTATTR",
            1016 => "SQL_API_SQLSETCONNECTATTR",
            1017 => "SQL_API_SQLSETDESCFIELD",
            1018 => "SQL_API_SQLSETDESCREC",
            1019 => "SQL_API_SQLSETENVATTR",
            1020 => "SQL_API_SQLSETSTMTATTR",
            1021 => "SQL_API_SQLFETCHSCROLL",
            1550 => "SQL_API_SQLCANCELHANDLE",
            1551 => "SQL_API_SQLCOMPLETEASYNC",
            _ => $"FunctionId({id})",
        };
    }

    private static string StatisticsUniqueName(ushort unique)
    {
        return unique switch
        {
            Odbc.SQL_INDEX_UNIQUE => "SQL_INDEX_UNIQUE",
            Odbc.SQL_INDEX_ALL => "SQL_INDEX_ALL",
            _ => $"Unique({unique})",
        };
    }

    private static string StatisticsReservedName(ushort reserved)
    {
        return reserved switch
        {
            Odbc.SQL_QUICK => "SQL_QUICK",
            Odbc.SQL_ENSURE => "SQL_ENSURE",
            _ => $"Reserved({reserved})",
        };
    }

    private static string IdentifierTypeName(short identifierType)
    {
        return identifierType switch
        {
            Odbc.SQL_BEST_ROWID => "SQL_BEST_ROWID",
            Odbc.SQL_ROWVER => "SQL_ROWVER",
            _ => $"IdentifierType({identifierType})",
        };
    }

    private static string ScopeName(short scope)
    {
        return scope switch
        {
            Odbc.SQL_SCOPE_CURROW => "SQL_SCOPE_CURROW",
            Odbc.SQL_SCOPE_TRANSACTION => "SQL_SCOPE_TRANSACTION",
            Odbc.SQL_SCOPE_SESSION => "SQL_SCOPE_SESSION",
            _ => $"Scope({scope})",
        };
    }

    private static string NullableName(short nullable)
    {
        return nullable switch
        {
            Odbc.SQL_NO_NULLS => "SQL_NO_NULLS",
            Odbc.SQL_NULLABLE => "SQL_NULLABLE",
            _ => $"Nullable({nullable})",
        };
    }

    /// <summary>
    /// SQL Server's T-SQL <c>time</c> is described as the driver-specific
    /// SQL_SS_TIME2 (-154); the ODBC-conformant type is SQL_TYPE_TIME (92). The
    /// captured describe records the standard code, mirroring the ANSI/ODBC SQL
    /// spelling conversion. No other type code is altered.
    /// </summary>
    private const short SqlServerTimeType = -154;

    private static short ConformantDataType(short dataType)
    {
        return dataType == SqlServerTimeType ? Odbc.SQL_TYPE_TIME : dataType;
    }

    private static string DataTypeName(short dataType)
    {
        return dataType switch
        {
            0 => "SQL_ALL_TYPES",
            1 => "SQL_CHAR",
            2 => "SQL_NUMERIC",
            3 => "SQL_DECIMAL",
            4 => "SQL_INTEGER",
            5 => "SQL_SMALLINT",
            6 => "SQL_FLOAT",
            7 => "SQL_REAL",
            8 => "SQL_DOUBLE",
            12 => "SQL_VARCHAR",
            91 => "SQL_TYPE_DATE",
            92 => "SQL_TYPE_TIME",
            93 => "SQL_TYPE_TIMESTAMP",
            101 => "SQL_INTERVAL_YEAR",
            -1 => "SQL_LONGVARCHAR",
            -2 => "SQL_BINARY",
            -3 => "SQL_VARBINARY",
            -4 => "SQL_LONGVARBINARY",
            -5 => "SQL_BIGINT",
            -6 => "SQL_TINYINT",
            -7 => "SQL_BIT",
            -8 => "SQL_WCHAR",
            -9 => "SQL_WVARCHAR",
            -10 => "SQL_WLONGVARCHAR",
            -11 => "SQL_GUID",
            _ => $"SQL_TYPE({dataType})",
        };
    }
}

internal sealed record DescribeColumn(
    string Name,
    short DataType,
    string DataTypeName,
    ulong ColumnSize,
    short DecimalDigits,
    short Nullable);

/// <summary>
/// One <c>SQLDescribeParam</c> record: the SQL type, the data source's
/// parameter size in characters, the decimal digits, and the IPD nullability
/// (<c>SQL_NO_NULLS</c>, <c>SQL_NULLABLE</c>, or <c>SQL_NULLABLE_UNKNOWN</c>).
/// </summary>
internal sealed record ParameterDescription(
    short DataType,
    string DataTypeName,
    ulong ParameterSize,
    short DecimalDigits,
    short Nullable);

/// <summary>
/// One catalog-function filter argument (SQLTables and SQLColumns). A null
/// <see cref="Text"/> is a null pointer (no constraint); otherwise the buffer
/// carries the ANSI text and <see cref="Length"/> is <c>SQL_NTS</c> or an
/// explicit character count. An empty string is a valid zero-length pattern
/// and is distinct from a null pointer.
/// </summary>
internal readonly record struct TableFilter(string? Text, short Length)
{
    internal static TableFilter Null => new(null, 0);
    internal static TableFilter Nts(string text) => new(text, Odbc.SQL_NTS);
    internal static TableFilter Explicit(string text, short length) => new(text, length);
}

/// <summary>
/// One SQLBindCol binding: the C target, the allocated data buffer, and the
/// length/indicator buffer (absent when the application passed a null
/// indicator pointer).
/// </summary>
internal sealed record ColumnBinding(
    ushort Column,
    short TargetType,
    int Allocation,
    IntPtr Data,
    IntPtr Indicator,
    bool HasIndicator);

/// <summary>
/// Per-statement rowset state the capture has to keep: the application's row
/// status, rows-fetched, and bind-offset buffers, plus the effective rowset
/// size and bind offset read back after a fetch. The buffers are allocated for
/// the life of the scenario because the driver dereferences them on every
/// fetch.
/// </summary>
internal sealed class ScrollState
{
    internal const int StatusCapacity = 64;

    internal IntPtr RowStatusPtr { get; set; }
    internal IntPtr RowsFetchedPtr { get; set; }
    internal IntPtr BindOffsetPtr { get; set; }
    internal int RowArraySize { get; set; } = 1;
    internal int BindOffset { get; set; }
}

/// <summary>Which diagnostic record carries the state a step asserts.</summary>
internal enum DiagnosticSelection
{
    First,
    Last,
}

/// <summary>Which SQLDescribeCol output pointer is passed as null.</summary>
internal enum DescribeColOutput
{
    NameLength,
    DataType,
    ColumnSize,
    DecimalDigits,
    Nullable,
}

/// <summary>The C width SQLGetInfo uses for one InfoType's output.</summary>
internal enum InfoShape
{
    Character,
    UShort,
    UInteger,
    Size,
}
