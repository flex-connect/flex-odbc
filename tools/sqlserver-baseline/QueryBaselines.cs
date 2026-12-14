using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.RegularExpressions;

namespace SqlServerBaseline;

/// <summary>
/// Captures the query cases through the ODBC API exactly as a host application
/// would: execute with SQLExecDirect (or SQLExecDirectW for a case authored with
/// <c># execAs: wchar</c>), describe every result column with SQLDescribeCol,
/// fetch, and read every cell with SQLGetData part reads (SQL_C_CHAR, or
/// SQL_C_WCHAR for a case authored with <c># readAs: wchar</c>).
/// A NULL cell is written as JSON null and rendered as a <c>NULL</c> token in
/// the CSV view. The expected text is the driver's own canonical conversion,
/// not a .NET client-side re-formatting, so bit values read <c>"0"</c>/<c>"1"</c>
/// and timestamps read <c>YYYY-MM-DD HH:MM:SS[.f...]</c>.
/// </summary>
internal static class QueryBaselines
{
    private const int CellBufferLength = 256;
    private const int ConnectionStringBufferLength = 1024;
    private const int NameBufferLength = 256;

    /// <summary>The query document's tool tag; it names the v2 typed shape.</summary>
    private const string QueryTool = "sqlserver-baseline/2";

    /// <summary>How the CSV view renders a NULL cell so it cannot read as text.</summary>
    private const string NullCellText = "NULL";

    private static readonly Regex QueryPattern = new(@"^#\s*query:\s*(.+)$", RegexOptions.Compiled);
    private static readonly Regex NamePattern = new(@"^#\s*name:\s*(.+)$", RegexOptions.Compiled);
    private static readonly Regex ReadAsPattern = new(@"^#\s*readAs:\s*(.+)$", RegexOptions.Compiled);
    private static readonly Regex ExecAsPattern = new(@"^#\s*execAs:\s*(.+)$", RegexOptions.Compiled);
    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        WriteIndented = true,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
    };

    internal static void Run(
        string connectionString,
        string expectedDirectory,
        string? onlyCase,
        string? outputPath,
        CapturedWith capturedWith)
    {
        if (onlyCase is not null && outputPath is null)
        {
            throw new InvalidOperationException(
                "pass --queries-out when regenerating a single query case; "
                + "refusing to replace the checked-in baseline");
        }

        string defaultJsonPath = Path.GetFullPath(
            Path.Combine(expectedDirectory, "query-baselines.json"));
        string fullPath = Path.GetFullPath(outputPath ?? defaultJsonPath);
        if (onlyCase is not null
            && fullPath.Equals(defaultJsonPath, StringComparison.OrdinalIgnoreCase))
        {
            throw new InvalidOperationException(
                "pass a --queries-out path outside the checked-in expected directory "
                + "when regenerating a single case; refusing to replace the checked-in baseline");
        }
        // A single-case run writes its CSV view beside the scratch JSON, not
        // into the checked-in expected directory.
        string? csvDirectory = onlyCase is null ? null : Path.GetDirectoryName(fullPath);

        List<string> files = Directory.GetFiles(expectedDirectory, "*.csv")
            .OrderBy(path => path, StringComparer.Ordinal)
            .ToList();

        if (onlyCase is not null)
        {
            files = files
                .Where(path => Path.GetFileNameWithoutExtension(path)
                    .Equals(onlyCase, StringComparison.OrdinalIgnoreCase))
                .ToList();
            if (files.Count == 0)
            {
                throw new InvalidOperationException(
                    $"no expected CSV named '{onlyCase}' in {expectedDirectory}");
            }
        }

        IntPtr environment = IntPtr.Zero;
        IntPtr connection = IntPtr.Zero;
        try
        {
            environment = AllocHandle(Odbc.SQL_HANDLE_ENV, IntPtr.Zero, "SQLAllocHandle(ENV)");
            SetEnvAttr(environment);
            connection = AllocHandle(Odbc.SQL_HANDLE_DBC, environment, "SQLAllocHandle(DBC)");
            Connect(connection, connectionString);

            List<QueryCaseRecord> cases = new();
            foreach (string file in files)
            {
                string csvPath = csvDirectory is null
                    ? file
                    : Path.Combine(csvDirectory, Path.GetFileName(file));
                cases.Add(Update(connection, file, csvPath));
            }

            // Copy the shared capture metadata and retag this document: the
            // function baseline keeps sqlserver-baseline/1, the v2 query shape
            // is sqlserver-baseline/2.
            CapturedWith queryCapturedWith = new()
            {
                Tool = QueryTool,
                Driver = capturedWith.Driver,
                DriverVersion = capturedWith.DriverVersion,
                DbmsName = capturedWith.DbmsName,
                DbmsVersion = capturedWith.DbmsVersion,
                Server = capturedWith.Server,
                Database = capturedWith.Database,
                OdbcVersion = capturedWith.OdbcVersion,
            };
            QueryBaselineDocument document = new()
            {
                CapturedWith = queryCapturedWith,
                Cases = cases,
            };
            string json = JsonSerializer.Serialize(document, JsonOptions).Replace("\r\n", "\n");
            string? directory = Path.GetDirectoryName(fullPath);
            if (!string.IsNullOrEmpty(directory))
            {
                Directory.CreateDirectory(directory);
            }
            string temporary = fullPath + ".tmp";
            File.WriteAllText(temporary, json + "\n", new UTF8Encoding(false));
            File.Move(temporary, fullPath, overwrite: true);
            Console.WriteLine($"wrote {fullPath} ({cases.Count} cases)");
        }
        finally
        {
            if (connection != IntPtr.Zero)
            {
                Odbc.SQLDisconnect(connection);
                Odbc.SQLFreeHandle(Odbc.SQL_HANDLE_DBC, connection);
            }
            if (environment != IntPtr.Zero)
            {
                Odbc.SQLFreeHandle(Odbc.SQL_HANDLE_ENV, environment);
            }
        }
    }

    private static QueryCaseRecord Update(
        IntPtr connection,
        string path,
        string csvOutputPath)
    {
        string[] lines = File.ReadAllLines(path);

        // Leading '# name:' / '# query:' / '# readAs:' / '# execAs:'
        // metadata lines are authoring input and are preserved verbatim in the
        // rewritten CSV.
        string? name = null;
        string? sql = null;
        string? readAs = null;
        string? execAs = null;
        int metadataCount = 0;
        for (; metadataCount < lines.Length; metadataCount++)
        {
            string line = lines[metadataCount];
            if (!line.StartsWith('#'))
            {
                break;
            }
            Match nameMatch = NamePattern.Match(line);
            if (nameMatch.Success)
            {
                name = nameMatch.Groups[1].Value.Trim();
            }
            Match queryMatch = QueryPattern.Match(line);
            if (queryMatch.Success)
            {
                sql = queryMatch.Groups[1].Value.Trim();
            }
            Match readAsMatch = ReadAsPattern.Match(line);
            if (readAsMatch.Success)
            {
                readAs = readAsMatch.Groups[1].Value.Trim().ToLowerInvariant();
            }
            Match execAsMatch = ExecAsPattern.Match(line);
            if (execAsMatch.Success)
            {
                execAs = execAsMatch.Groups[1].Value.Trim().ToLowerInvariant();
            }
        }

        if (string.IsNullOrEmpty(sql))
        {
            throw new InvalidOperationException(
                $"{path}: leading metadata must include '# query: <sql>'.");
        }
        if (readAs is not null && readAs is not ("char" or "wchar"))
        {
            throw new InvalidOperationException(
                $"{path}: '# readAs:' must be 'char' or 'wchar', not '{readAs}'.");
        }
        if (execAs is not null && execAs is not ("char" or "wchar"))
        {
            throw new InvalidOperationException(
                $"{path}: '# execAs:' must be 'char' or 'wchar', not '{execAs}'.");
        }
        bool executeWide = execAs == "wchar";
        name = string.IsNullOrEmpty(name)
            ? Path.GetFileNameWithoutExtension(path)
            : name;

        IntPtr statement = IntPtr.Zero;
        try
        {
            statement = AllocHandle(
                Odbc.SQL_HANDLE_STMT,
                connection,
                "SQLAllocHandle(STMT)");
            ExecDirect(statement, sql, executeWide);

            short columnCount = NumResultCols(statement);
            List<QueryColumnRecord> columns = new(columnCount);
            for (int index = 0; index < columnCount; index++)
            {
                columns.Add(DescribeColumn(
                    statement,
                    checked((ushort)(index + 1)),
                    name,
                    checked((ushort)(index + 1))));
            }
            foreach (QueryColumnRecord column in columns)
            {
                Validate(path, "column name", column.Name);
            }

            List<List<string?>> rows = new();
            while (true)
            {
                short rc = Odbc.SQLFetch(statement);
                if (rc == Odbc.SQL_NO_DATA)
                {
                    break;
                }
                if (rc != Odbc.SQL_SUCCESS && rc != Odbc.SQL_SUCCESS_WITH_INFO)
                {
                    throw Failure("SQLFetch", rc, Odbc.SQL_HANDLE_STMT, statement);
                }

                List<string?> cells = new(columnCount);
                for (int index = 0; index < columnCount; index++)
                {
                    string? cell = GetDataText(
                        statement,
                        checked((ushort)(index + 1)),
                        name,
                        checked((ushort)(index + 1)),
                        readAs == "wchar");
                    if (cell is not null)
                    {
                        Validate(path, "cell", cell);
                    }
                    cells.Add(cell);
                }
                rows.Add(cells);
            }

            List<string> output = lines.Take(metadataCount).ToList();
            output.Add(string.Join(",", columns.Select(column => column.Name)));
            output.AddRange(rows.Select(
                cells => string.Join(",", cells.Select(cell => cell ?? NullCellText))));
            string? csvDirectory = Path.GetDirectoryName(Path.GetFullPath(csvOutputPath));
            if (!string.IsNullOrEmpty(csvDirectory))
            {
                Directory.CreateDirectory(csvDirectory);
            }
            string text = string.Join("\n", output) + "\n";
            File.WriteAllText(csvOutputPath, text, new UTF8Encoding(false));
            Console.WriteLine($"regenerated {Path.GetFileName(csvOutputPath)}");

            return new QueryCaseRecord
            {
                Name = name,
                Sql = sql,
                Ordered = true,
                ReadAs = readAs,
                ExecAs = execAs,
                Columns = columns,
                Rows = rows,
            };
        }
        finally
        {
            if (statement != IntPtr.Zero)
            {
                Odbc.SQLFreeHandle(Odbc.SQL_HANDLE_STMT, statement);
            }
        }
    }

    /// <summary>
    /// Read one cell as canonical text, repeating the call for each truncated
    /// part (`SQL_SUCCESS_WITH_INFO` / `01004`) and concatenating. A
    /// <paramref name="wide"/> read uses <c>SQL_C_WCHAR</c> and decodes each
    /// UTF-16LE part; otherwise it is the ANSI <c>SQL_C_CHAR</c> path. A NULL
    /// cell returns null.
    /// </summary>
    private static string? GetDataText(
        IntPtr statement,
        ushort column,
        string caseName,
        ushort columnNumber,
        bool wide)
    {
        short targetType = wide ? Odbc.SQL_C_WCHAR : Odbc.SQL_C_CHAR;
        IntPtr buffer = Marshal.AllocHGlobal(CellBufferLength);
        try
        {
            StringBuilder text = new();
            while (true)
            {
                short rc = Odbc.SQLGetData(
                    statement,
                    column,
                    targetType,
                    buffer,
                    CellBufferLength,
                    out nint indicator);
                if (rc == Odbc.SQL_SUCCESS || rc == Odbc.SQL_SUCCESS_WITH_INFO)
                {
                    if (indicator == Odbc.SQL_NULL_DATA)
                    {
                        return null;
                    }

                    byte[] bytes = new byte[CellBufferLength];
                    Marshal.Copy(buffer, bytes, 0, CellBufferLength);
                    text.Append(wide
                        ? DecodeWcharPart(bytes)
                        : AnsiCodePage.Decode(bytes, CellBufferLength));

                    if (rc == Odbc.SQL_SUCCESS)
                    {
                        return text.ToString();
                    }
                    string? sqlState = FirstSqlState(Odbc.SQL_HANDLE_STMT, statement);
                    if (sqlState == "01004")
                    {
                        continue;
                    }
                    // Any other informational warning is not a truncation;
                    // accept the part already read rather than loop forever.
                    return text.ToString();
                }

                if (rc == Odbc.SQL_NO_DATA)
                {
                    throw new InvalidOperationException(
                        $"case '{caseName}' column {columnNumber}: SQLGetData returned "
                        + "SQL_NO_DATA before the value was complete");
                }
                throw Failure("SQLGetData", rc, Odbc.SQL_HANDLE_STMT, statement);
            }
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    /// <summary>Decode one SQL_C_WCHAR part up to the first NUL code unit.</summary>
    private static string DecodeWcharPart(byte[] bytes)
    {
        int units = bytes.Length / 2;
        for (int index = 0; index < units; index++)
        {
            if (bytes[2 * index] == 0 && bytes[(2 * index) + 1] == 0)
            {
                units = index;
                break;
            }
        }
        return Encoding.Unicode.GetString(bytes, 0, units * 2);
    }

    private static QueryColumnRecord DescribeColumn(
        IntPtr statement,
        ushort column,
        string caseName,
        ushort columnNumber)
    {
        byte[] name = new byte[NameBufferLength];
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
        if (rc != Odbc.SQL_SUCCESS && rc != Odbc.SQL_SUCCESS_WITH_INFO)
        {
            throw Failure("SQLDescribeCol", rc, Odbc.SQL_HANDLE_STMT, statement);
        }
        if (nullable != Odbc.SQL_NO_NULLS && nullable != Odbc.SQL_NULLABLE)
        {
            throw new InvalidOperationException(
                $"case '{caseName}' column {columnNumber}: SQLDescribeCol reported nullable "
                + $"{nullable}; the v2 fixture can only express SQL_NO_NULLS or SQL_NULLABLE");
        }
        return new QueryColumnRecord
        {
            Name = AnsiCodePage.Decode(name, nameLength),
            TypeCode = dataType,
            ColumnSize = checked((ulong)columnSize),
            DecimalDigits = decimalDigits,
            Nullable = nullable == Odbc.SQL_NULLABLE,
        };
    }

    private static short NumResultCols(IntPtr statement)
    {
        short rc = Odbc.SQLNumResultCols(statement, out short columns);
        if (rc != Odbc.SQL_SUCCESS && rc != Odbc.SQL_SUCCESS_WITH_INFO)
        {
            throw Failure("SQLNumResultCols", rc, Odbc.SQL_HANDLE_STMT, statement);
        }
        if (columns <= 0)
        {
            throw new InvalidOperationException(
                $"SQLNumResultCols reported {columns} columns for a query case");
        }
        return columns;
    }

    /// <summary>
    /// Execute the case SQL. A wide case (<c># execAs: wchar</c>) sends the text
    /// as UTF-16LE so N-prefixed literals can carry characters the active code
    /// page cannot encode, mirroring the host's wide entrypoint; every other
    /// case uses the ANSI <c>SQLExecDirect</c>.
    /// </summary>
    private static void ExecDirect(IntPtr statement, string sql, bool wide)
    {
        short rc = wide
            ? Odbc.SQLExecDirectW(statement, Wide(sql), Odbc.SQL_NTS)
            : Odbc.SQLExecDirect(statement, AnsiCodePage.Encode(sql), Odbc.SQL_NTS);
        if (rc != Odbc.SQL_SUCCESS && rc != Odbc.SQL_SUCCESS_WITH_INFO)
        {
            throw Failure("SQLExecDirect", rc, Odbc.SQL_HANDLE_STMT, statement);
        }
    }

    /// <summary>UTF-16LE text including a NUL terminator.</summary>
    private static byte[] Wide(string value)
    {
        byte[] units = Encoding.Unicode.GetBytes(value);
        Array.Resize(ref units, units.Length + 2);
        return units;
    }

    private static IntPtr AllocHandle(short handleType, IntPtr input, string call)
    {
        IntPtr output = Marshal.AllocHGlobal(IntPtr.Size);
        try
        {
            short rc = Odbc.SQLAllocHandle(handleType, input, output);
            if (rc != Odbc.SQL_SUCCESS)
            {
                // Diagnostics live on the input parent; allocating the
                // environment has none.
                short diagType = input == IntPtr.Zero
                    ? (short)0
                    : handleType == Odbc.SQL_HANDLE_DBC
                        ? Odbc.SQL_HANDLE_ENV
                        : Odbc.SQL_HANDLE_DBC;
                throw Failure(call, rc, diagType, input);
            }
            return Marshal.ReadIntPtr(output);
        }
        finally
        {
            Marshal.FreeHGlobal(output);
        }
    }

    private static void SetEnvAttr(IntPtr environment)
    {
        short rc = Odbc.SQLSetEnvAttr(
            environment,
            Odbc.SQL_ATTR_ODBC_VERSION,
            new IntPtr(Odbc.SQL_OV_ODBC3),
            0);
        if (rc != Odbc.SQL_SUCCESS)
        {
            throw Failure("SQLSetEnvAttr", rc, Odbc.SQL_HANDLE_ENV, environment);
        }
    }

    private static void Connect(IntPtr connection, string connectionString)
    {
        byte[] input = AnsiCodePage.Encode(connectionString);
        IntPtr output = Marshal.AllocHGlobal(ConnectionStringBufferLength);
        try
        {
            short rc = Odbc.SQLDriverConnect(
                connection,
                IntPtr.Zero,
                input,
                Odbc.SQL_NTS,
                output,
                ConnectionStringBufferLength,
                out _,
                Odbc.SQL_DRIVER_NOPROMPT);
            if (rc != Odbc.SQL_SUCCESS && rc != Odbc.SQL_SUCCESS_WITH_INFO)
            {
                throw Failure("SQLDriverConnect", rc, Odbc.SQL_HANDLE_DBC, connection);
            }
        }
        finally
        {
            Marshal.FreeHGlobal(output);
        }
    }

    private static string? FirstSqlState(short handleType, IntPtr handle)
    {
        byte[] state = new byte[6];
        byte[] message = new byte[1024];
        short rc = Odbc.SQLGetDiagRec(
            handleType,
            handle,
            1,
            state,
            out _,
            message,
            (short)message.Length,
            out _);
        if (rc != Odbc.SQL_SUCCESS && rc != Odbc.SQL_SUCCESS_WITH_INFO)
        {
            return null;
        }
        return AnsiCodePage.Decode(state, 5);
    }

    private static InvalidOperationException Failure(
        string call,
        short returnCode,
        short handleType,
        IntPtr handle)
    {
        return new InvalidOperationException(
            $"{call} failed: SQLRETURN({returnCode}){DiagnosticDetail(handleType, handle)}");
    }

    private static string DiagnosticDetail(short handleType, IntPtr handle)
    {
        if (handle == IntPtr.Zero)
        {
            return string.Empty;
        }
        byte[] state = new byte[6];
        byte[] message = new byte[1024];
        short rc = Odbc.SQLGetDiagRec(
            handleType,
            handle,
            1,
            state,
            out _,
            message,
            (short)message.Length,
            out short textLength);
        if (rc != Odbc.SQL_SUCCESS && rc != Odbc.SQL_SUCCESS_WITH_INFO)
        {
            return string.Empty;
        }
        return $" SQLSTATE {AnsiCodePage.Decode(state, 5)}: "
            + AnsiCodePage.Decode(message, textLength);
    }

    private static void Validate(string path, string what, string value)
    {
        if (value.IndexOfAny([',', '"', '\r', '\n']) >= 0)
        {
            throw new InvalidOperationException(
                $"{Path.GetFileName(path)}: {what} '{value}' contains a comma, quote, or newline; "
                + "the fixture CSV format does not support quoting.");
        }
    }
}
