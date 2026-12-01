using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace SqlServerBaseline;

internal static class Program
{
    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        WriteIndented = true,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
    };

    private static int Main(string[] args)
    {
        try
        {
            Options options = Options.Parse(args);
            if (options.Help)
            {
                Options.PrintUsage();
                return 0;
            }
            Run(options);
            return 0;
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"sqlserver-baseline: {ex.Message}");
            return 1;
        }
    }

    private static void Run(Options options)
    {
        if (!System.Text.RegularExpressions.Regex.IsMatch(options.Database, "^[A-Za-z0-9_]+$"))
        {
            throw new InvalidOperationException(
                $"database '{options.Database}' must contain only letters, digits, and underscores");
        }

        string dataDir = Paths.DataDir(options);
        string driver = Drivers.Detect(options.Driver);
        Console.WriteLine($"using ODBC driver: {driver}");

        string? password = Environment.GetEnvironmentVariable("MSSQL_SA_PASSWORD")
            ?? Environment.GetEnvironmentVariable("FLEX_ODBC_BASELINE_PASSWORD");
        if (options.StartContainer)
        {
            Docker.EnsureRunning(options.ContainerName, options.Image, password);
        }
        password ??= Docker.ContainerPassword(options.ContainerName);
        if (string.IsNullOrEmpty(password))
        {
            throw new InvalidOperationException(
                "Set MSSQL_SA_PASSWORD (and ensure the container exists), or pass --start-container.");
        }

        Sql.WaitReady(driver, options.Server, password);
        string databaseConnection = Sql.ConnectionString(
            driver,
            options.Server,
            options.Database,
            password);

        if (!options.NoLoad)
        {
            string masterConnection = Sql.ConnectionString(
                driver,
                options.Server,
                "master",
                password);
            Sql.EnsureDatabase(masterConnection, options.Database);
            DataLoader.Load(databaseConnection, dataDir);
        }

        switch (options.Command)
        {
            case Command.Load:
                return;
            case Command.Queries:
                QueryBaselines.Run(
                    databaseConnection,
                    Path.Combine(dataDir, "expected"),
                    options.Case,
                    options.QueriesOut,
                    ReadMetadata(options.Server, options.Database, driver, databaseConnection));
                return;
            case Command.Functions:
                Capture(
                    options,
                    dataDir,
                    databaseConnection,
                    ReadMetadata(options.Server, options.Database, driver, databaseConnection));
                return;
            case Command.All:
                CapturedWith capturedWith = ReadMetadata(
                    options.Server,
                    options.Database,
                    driver,
                    databaseConnection);
                QueryBaselines.Run(
                    databaseConnection,
                    Path.Combine(dataDir, "expected"),
                    options.Case,
                    options.QueriesOut,
                    capturedWith);
                Capture(options, dataDir, databaseConnection, capturedWith);
                return;
        }
    }

    private static void Capture(
        Options options,
        string dataDir,
        string connectionString,
        CapturedWith capturedWith)
    {
        if (options.Scenario is not null && options.Out is null)
        {
            throw new InvalidOperationException(
                "pass --out when capturing a single scenario; refusing to replace the checked-in baseline");
        }

        List<ScenarioRecord> scenarios = Catalog.All
            .Where(scenario => options.Scenario is null
                || string.Equals(scenario.Name, options.Scenario, StringComparison.Ordinal))
            .Select(scenario =>
            {
                Console.Error.WriteLine($"capturing {scenario.Name}");
                Console.Error.Flush();
                return scenario.Capture(connectionString);
            })
            .ToList();
        if (scenarios.Count == 0)
        {
            throw new InvalidOperationException($"no scenario named '{options.Scenario}'");
        }

        BaselineDocument document = new()
        {
            CapturedWith = capturedWith,
            Scenarios = scenarios,
        };
        string json = JsonSerializer.Serialize(document, JsonOptions).Replace("\r\n", "\n");
        string outPath = options.Out ?? Path.Combine(dataDir, "expected", "function-baselines.json");
        string fullPath = Path.GetFullPath(outPath);
        string? directory = Path.GetDirectoryName(fullPath);
        if (!string.IsNullOrEmpty(directory))
        {
            Directory.CreateDirectory(directory);
        }
        string temporary = fullPath + ".tmp";
        File.WriteAllText(temporary, json + "\n", new UTF8Encoding(false));
        File.Move(temporary, fullPath, overwrite: true);
        Console.WriteLine($"wrote {fullPath} ({scenarios.Count} scenarios)");
    }

    private static CapturedWith ReadMetadata(
        string server,
        string database,
        string driver,
        string connectionString)
    {
        CapturedWith result = new()
        {
            Server = server,
            Database = database,
            Driver = driver,
        };

        IntPtr environment = IntPtr.Zero;
        IntPtr connection = IntPtr.Zero;
        IntPtr output = Marshal.AllocHGlobal(IntPtr.Size);
        try
        {
            short rc = Odbc.SQLAllocHandle(Odbc.SQL_HANDLE_ENV, IntPtr.Zero, output);
            environment = Marshal.ReadIntPtr(output);
            if (rc != Odbc.SQL_SUCCESS)
            {
                throw Failure("SQLAllocHandle(ENV)", rc);
            }
            rc = Odbc.SQLSetEnvAttr(
                environment,
                Odbc.SQL_ATTR_ODBC_VERSION,
                new IntPtr(Odbc.SQL_OV_ODBC3),
                0);
            if (rc != Odbc.SQL_SUCCESS)
            {
                throw Failure("SQLSetEnvAttr", rc);
            }
            rc = Odbc.SQLAllocHandle(Odbc.SQL_HANDLE_DBC, environment, output);
            connection = Marshal.ReadIntPtr(output);
            if (rc != Odbc.SQL_SUCCESS)
            {
                throw Failure("SQLAllocHandle(DBC)", rc);
            }
            rc = RawConnect(connection, connectionString);
            if (rc != Odbc.SQL_SUCCESS && rc != Odbc.SQL_SUCCESS_WITH_INFO)
            {
                throw Failure("SQLDriverConnect", rc);
            }

            result.Driver = GetInfo(connection, Odbc.SQL_DRIVER_NAME, result.Driver);
            result.DriverVersion = GetInfo(connection, Odbc.SQL_DRIVER_VER, "");
            result.DbmsName = GetInfo(connection, Odbc.SQL_DBMS_NAME, "");
            result.DbmsVersion = GetInfo(connection, Odbc.SQL_DBMS_VER, "");
            return result;
        }
        finally
        {
            if (connection != IntPtr.Zero)
            {
                Odbc.SQLFreeHandle(Odbc.SQL_HANDLE_DBC, connection);
            }
            if (environment != IntPtr.Zero)
            {
                Odbc.SQLFreeHandle(Odbc.SQL_HANDLE_ENV, environment);
            }
            Marshal.FreeHGlobal(output);
        }
    }

    private static short RawConnect(IntPtr connection, string connectionString)
    {
        byte[] input = AnsiCodePage.Encode(connectionString);
        IntPtr output = Marshal.AllocHGlobal(1024);
        try
        {
            return Odbc.SQLDriverConnect(
                connection,
                IntPtr.Zero,
                input,
                Odbc.SQL_NTS,
                output,
                1024,
                out _,
                Odbc.SQL_DRIVER_NOPROMPT);
        }
        finally
        {
            Marshal.FreeHGlobal(output);
        }
    }

    private static string GetInfo(IntPtr connection, ushort infoType, string fallback)
    {
        IntPtr buffer = Marshal.AllocHGlobal(1024);
        try
        {
            short rc = Odbc.SQLGetInfo(connection, infoType, buffer, 1024, out short length);
            if (rc != Odbc.SQL_SUCCESS && rc != Odbc.SQL_SUCCESS_WITH_INFO)
            {
                return fallback;
            }
            int count = Math.Clamp((int)length, 0, 1024);
            byte[] bytes = new byte[count];
            Marshal.Copy(buffer, bytes, 0, count);
            return AnsiCodePage.Decode(bytes, count);
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    private static InvalidOperationException Failure(string call, short rc)
    {
        return new InvalidOperationException($"setup failed at {call}: SQLRETURN({rc})");
    }
}
