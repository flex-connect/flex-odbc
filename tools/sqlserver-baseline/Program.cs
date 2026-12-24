using System.Diagnostics;
using System.Reflection;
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
        if (options.CapturedScenarios.Count > 0 || options.CapturedPhases.Count > 0)
        {
            CaptureAndMerge(options, dataDir, connectionString, capturedWith);
            return;
        }

        if (options.Scenario is not null && options.Out is null)
        {
            throw new InvalidOperationException(
                "pass --out when capturing a single scenario; refusing to replace the checked-in baseline");
        }

        List<ScenarioRecord> scenarios;
        if (options.Scenario is null && options.IsolatedScenarios.Count > 0)
        {
            HashSet<string> isolated = new(options.IsolatedScenarios, StringComparer.Ordinal);
            foreach (string name in isolated)
            {
                if (!Catalog.All.Any(scenario => scenario.Name == name))
                {
                    throw new InvalidOperationException($"no scenario named '{name}'");
                }
            }

            Dictionary<string, ScenarioRecord> captured = new(StringComparer.Ordinal);
            foreach (ScenarioDefinition scenario in Catalog.All)
            {
                if (isolated.Contains(scenario.Name))
                {
                    Console.Error.WriteLine($"capturing {scenario.Name} (isolated)");
                    Console.Error.Flush();
                    captured[scenario.Name] = CaptureIsolated(options, scenario.Name);
                }
                else
                {
                    Console.Error.WriteLine($"capturing {scenario.Name}");
                    Console.Error.Flush();
                    captured[scenario.Name] = scenario.Capture(connectionString);
                }
            }
            scenarios = Catalog.All.Select(scenario => captured[scenario.Name]).ToList();
        }
        else
        {
            scenarios = Catalog.All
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
        }

        BaselineDocument document = new()
        {
            CapturedWith = capturedWith,
            Scenarios = scenarios,
        };
        string outPath = options.Out ?? Path.Combine(dataDir, "expected", "function-baselines.json");
        string fullPath = Path.GetFullPath(outPath);
        WriteBaseline(fullPath, document);
        Console.WriteLine($"wrote {fullPath} ({scenarios.Count} scenarios)");
    }

    // Capture a subset (by name or phase) and merge it into an existing baseline.
    // Every other record is re-serialized from the file just read, in Catalog.All
    // order, so an untouched record keeps its exact content. This exists because
    // a pre-existing scenario can block on the shared server; the full run then
    // cannot finish, but the new records are still capturable.
    private static void CaptureAndMerge(
        Options options,
        string dataDir,
        string connectionString,
        CapturedWith capturedWith)
    {
        if (options.Scenario is not null || options.IsolatedScenarios.Count > 0)
        {
            throw new InvalidOperationException(
                "--capture/--capture-phase cannot be combined with --scenario/--isolate");
        }

        string outPath = options.Out ?? Path.Combine(dataDir, "expected", "function-baselines.json");
        string fullPath = Path.GetFullPath(outPath);
        if (!File.Exists(fullPath))
        {
            throw new InvalidOperationException(
                $"baseline '{fullPath}' does not exist; a merge needs the checked-in records");
        }

        BaselineDocument existing = JsonSerializer.Deserialize<BaselineDocument>(
            File.ReadAllText(fullPath),
            JsonOptions)
            ?? throw new InvalidOperationException($"baseline '{fullPath}' did not parse");
        Dictionary<string, ScenarioRecord> existingByName = existing.Scenarios
            .ToDictionary(record => record.Name, StringComparer.Ordinal);

        HashSet<string> requestedNames = new(options.CapturedScenarios, StringComparer.Ordinal);
        HashSet<int> requestedPhases = new(options.CapturedPhases);
        foreach (string name in requestedNames)
        {
            if (!Catalog.All.Any(scenario => scenario.Name == name))
            {
                throw new InvalidOperationException($"no scenario named '{name}'");
            }
        }
        foreach (int phase in requestedPhases)
        {
            if (!Catalog.All.Any(scenario => scenario.Phase == phase))
            {
                throw new InvalidOperationException($"no scenario in phase {phase}");
            }
        }
        foreach (ScenarioRecord record in existing.Scenarios)
        {
            if (!Catalog.All.Any(scenario => scenario.Name == record.Name))
            {
                throw new InvalidOperationException(
                    $"baseline record '{record.Name}' is not in the catalog; refusing to drop it");
            }
        }

        Dictionary<string, ScenarioRecord> captured = new(StringComparer.Ordinal);
        foreach (ScenarioDefinition scenario in Catalog.All)
        {
            if (!requestedNames.Contains(scenario.Name)
                && !requestedPhases.Contains(scenario.Phase))
            {
                continue;
            }
            Console.Error.WriteLine($"capturing {scenario.Name}");
            Console.Error.Flush();
            captured[scenario.Name] = scenario.Capture(connectionString);
        }

        List<ScenarioRecord> merged = new(Catalog.All.Count);
        foreach (ScenarioDefinition scenario in Catalog.All)
        {
            if (captured.TryGetValue(scenario.Name, out ScenarioRecord? record))
            {
                merged.Add(record);
            }
            else if (existingByName.TryGetValue(scenario.Name, out ScenarioRecord? old))
            {
                merged.Add(old);
            }
            else
            {
                throw new InvalidOperationException(
                    $"baseline has no record for '{scenario.Name}'; a merge only replaces "
                    + "existing records and inserts the selected new ones");
            }
        }

        BaselineDocument document = new()
        {
            SchemaVersion = existing.SchemaVersion,
            CapturedWith = capturedWith,
            Scenarios = merged,
        };
        WriteBaseline(fullPath, document);
        Console.WriteLine(
            $"merged {captured.Count} captured scenarios into {fullPath} ({merged.Count} scenarios)");
    }

    private static void WriteBaseline(string fullPath, BaselineDocument document)
    {
        string json = JsonSerializer.Serialize(document, JsonOptions).Replace("\r\n", "\n");
        string? directory = Path.GetDirectoryName(fullPath);
        if (!string.IsNullOrEmpty(directory))
        {
            Directory.CreateDirectory(directory);
        }
        string temporary = fullPath + ".tmp";
        File.WriteAllText(temporary, json + "\n", new UTF8Encoding(false));
        File.Move(temporary, fullPath, overwrite: true);
    }

    // A scenario that frees an object and then keeps using its handle can crash
    // the legacy driver once the process has allocated and freed many other
    // handles. It captures normally in a fresh process, so run just that
    // scenario through a child invocation and merge its record back in order.
    private static ScenarioRecord CaptureIsolated(Options options, string name)
    {
        string directory = Path.Combine(
            Path.GetTempPath(),
            "sqlserver-baseline-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(directory);
        string output = Path.Combine(directory, name + ".json");
        try
        {
            ProcessStartInfo start = new()
            {
                UseShellExecute = false,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
            };
            string host = Environment.ProcessPath
                ?? throw new InvalidOperationException("cannot locate the running executable");
            start.FileName = host;
            string entry = Assembly.GetEntryAssembly()?.Location ?? "";
            if (!string.Equals(
                Path.GetFileNameWithoutExtension(host),
                Path.GetFileNameWithoutExtension(entry),
                StringComparison.OrdinalIgnoreCase))
            {
                start.ArgumentList.Add(entry);
            }
            start.ArgumentList.Add("functions");
            start.ArgumentList.Add("--no-load");
            start.ArgumentList.Add("--scenario");
            start.ArgumentList.Add(name);
            start.ArgumentList.Add("--out");
            start.ArgumentList.Add(output);
            start.ArgumentList.Add("--container");
            start.ArgumentList.Add(options.ContainerName);
            start.ArgumentList.Add("--server");
            start.ArgumentList.Add(options.Server);
            start.ArgumentList.Add("--database");
            start.ArgumentList.Add(options.Database);
            if (options.Driver is not null)
            {
                start.ArgumentList.Add("--driver");
                start.ArgumentList.Add(options.Driver);
            }
            if (options.DataDir is not null)
            {
                start.ArgumentList.Add("--data-dir");
                start.ArgumentList.Add(options.DataDir);
            }

            using Process process = Process.Start(start)
                ?? throw new InvalidOperationException($"could not start '{host}'");
            Task<string> stdout = process.StandardOutput.ReadToEndAsync();
            Task<string> stderr = process.StandardError.ReadToEndAsync();
            process.WaitForExit();
            if (process.ExitCode != 0)
            {
                throw new InvalidOperationException(
                    $"isolated capture of '{name}' failed with exit {process.ExitCode}: "
                    + stderr.GetAwaiter().GetResult().Trim());
            }
            _ = stdout.GetAwaiter().GetResult();
            BaselineDocument document = JsonSerializer.Deserialize<BaselineDocument>(
                File.ReadAllText(output),
                JsonOptions)
                ?? throw new InvalidOperationException($"isolated capture of '{name}' wrote no baseline");
            if (document.Scenarios.Count != 1)
            {
                throw new InvalidOperationException(
                    $"isolated capture of '{name}' wrote {document.Scenarios.Count} scenarios");
            }
            return document.Scenarios[0];
        }
        finally
        {
            Directory.Delete(directory, recursive: true);
        }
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
            ActiveCodePage = AnsiCodePage.CodePage,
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
