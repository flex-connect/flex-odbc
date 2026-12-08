namespace SqlServerBaseline;

internal enum Command
{
    Load,
    Queries,
    Functions,
    All,
}

internal sealed class Options
{
    public Command Command { get; private set; }
    public string ContainerName { get; private set; } = "sql_server_dev";
    public string Server { get; private set; } = "localhost,1433";
    public string Database { get; private set; } = "flex_odbc_test";
    public string? Driver { get; private set; }
    public string? DataDir { get; private set; }
    public string? Out { get; private set; }
    public string? QueriesOut { get; private set; }
    public bool StartContainer { get; private set; }
    public string Image { get; private set; } = "mcr.microsoft.com/mssql/server:2022-latest";
    public string? Scenario { get; private set; }
    public string? Case { get; private set; }
    public bool NoLoad { get; private set; }
    public List<string> IsolatedScenarios { get; } = new();
    public List<string> CapturedScenarios { get; } = new();
    public List<int> CapturedPhases { get; } = new();
    public bool Help { get; private set; }

    internal static Options Parse(string[] args)
    {
        Options options = new();
        if (args.Length == 0)
        {
            throw new ArgumentException("expected a command: load, queries, functions, or all");
        }
        if (args[0] is "-h" or "--help")
        {
            options.Help = true;
            return options;
        }

        options.Command = args[0] switch
        {
            "load" => Command.Load,
            "queries" => Command.Queries,
            "functions" => Command.Functions,
            "all" => Command.All,
            _ => throw new ArgumentException(
                $"unknown command '{args[0]}' (expected load, queries, functions, or all)"),
        };

        for (int index = 1; index < args.Length; index++)
        {
            string argument = args[index];
            switch (argument)
            {
                case "--container":
                    options.ContainerName = Next(args, ref index, argument);
                    break;
                case "--server":
                    options.Server = Next(args, ref index, argument);
                    break;
                case "--database":
                    options.Database = Next(args, ref index, argument);
                    break;
                case "--driver":
                    options.Driver = Next(args, ref index, argument);
                    break;
                case "--data-dir":
                    options.DataDir = Next(args, ref index, argument);
                    break;
                case "--out":
                    options.Out = Next(args, ref index, argument);
                    break;
                case "--queries-out":
                    options.QueriesOut = Next(args, ref index, argument);
                    break;
                case "--image":
                    options.Image = Next(args, ref index, argument);
                    break;
                case "--scenario":
                    options.Scenario = Next(args, ref index, argument);
                    break;
                case "--case":
                    options.Case = Next(args, ref index, argument);
                    break;
                case "--start-container":
                    options.StartContainer = true;
                    break;
                case "--no-load":
                    options.NoLoad = true;
                    break;
                case "--isolate":
                    options.IsolatedScenarios.Add(Next(args, ref index, argument));
                    break;
                case "--capture":
                    options.CapturedScenarios.Add(Next(args, ref index, argument));
                    break;
                case "--capture-phase":
                    options.CapturedPhases.Add(int.Parse(Next(args, ref index, argument)));
                    break;
                case "-h":
                case "--help":
                    options.Help = true;
                    break;
                default:
                    throw new ArgumentException($"unknown argument '{argument}'");
            }
        }
        return options;
    }

    internal static void PrintUsage()
    {
        Console.WriteLine(
            """
            Usage: SqlServerBaseline <command> [options]

            Commands:
              load       Create the database, recreate the fixture schema, load the CSVs.
              queries    Load, then rewrite expected/*.csv and query-baselines.json.
              functions  Load, then capture function-baselines.json.
              all        Load, then capture the query and function baselines.

            Options:
              --container <name>   Docker container (default sql_server_dev).
              --server <name>      SQL Server (default localhost,1433).
              --database <name>    Database (default flex_odbc_test).
              --driver <name>      ODBC driver (default: auto-detect 18, 17, legacy).
              --data-dir <path>    Fixture directory (default <repo>/test-data).
              --out <path>         Function baseline output (default <data-dir>/expected/function-baselines.json).
              --queries-out <path> Query baseline output (default <data-dir>/expected/query-baselines.json).
              --image <name>       SQL Server image for --start-container.
              --scenario <name>    Capture only this function scenario.
              --case <name>        Regenerate only this case (file stem); requires --queries-out
                                   and writes its CSV view beside that JSON.
              --start-container    Create or start the container if needed.
              --no-load            Skip the database load for queries/functions.
              --isolate <name>     Capture this function scenario in its own process.
                                   Repeatable. Needed only for a scenario that
                                   crashes the legacy driver in a long-lived
                                   process (copy_desc_stale_source,
                                   copy_desc_stale_target).
              --capture <name>     Capture only this scenario and merge it into the
                                   baseline at --out (default the checked-in
                                   path), keeping every other record. Repeatable.
              --capture-phase <n>  Like --capture, for every scenario in phase n.
                                   Repeatable.
              -h, --help           Show this help.

            The SA password is read from MSSQL_SA_PASSWORD, FLEX_ODBC_BASELINE_PASSWORD,
            or the container's environment; it is never accepted on the command line.
            """);
    }

    private static string Next(string[] args, ref int index, string name)
    {
        if (index + 1 >= args.Length)
        {
            throw new ArgumentException($"{name} needs a value");
        }
        index++;
        return args[index];
    }
}
