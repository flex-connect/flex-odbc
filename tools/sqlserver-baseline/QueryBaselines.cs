using System.Data.Odbc;
using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.RegularExpressions;

namespace SqlServerBaseline;

internal static class QueryBaselines
{
    private static readonly CultureInfo Invariant = CultureInfo.InvariantCulture;
    private static readonly Regex QueryPattern = new(@"^#\s*query:\s*(.+)$", RegexOptions.Compiled);
    private static readonly Regex NamePattern = new(@"^#\s*name:\s*(.+)$", RegexOptions.Compiled);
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

        using OdbcConnection connection = Sql.Open(connectionString);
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

        List<QueryCaseRecord> cases = new();
        foreach (string file in files)
        {
            string csvPath = csvDirectory is null
                ? file
                : Path.Combine(csvDirectory, Path.GetFileName(file));
            cases.Add(Update(connection, file, csvPath));
        }

        QueryBaselineDocument document = new()
        {
            CapturedWith = capturedWith,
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

    private static QueryCaseRecord Update(
        OdbcConnection connection,
        string path,
        string csvOutputPath)
    {
        string[] lines = File.ReadAllLines(path);

        // Leading '# name:' / '# query:' metadata lines are authoring input and
        // are preserved verbatim in the rewritten CSV.
        string? name = null;
        string? sql = null;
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
        }

        if (string.IsNullOrEmpty(sql))
        {
            throw new InvalidOperationException(
                $"{path}: leading metadata must include '# query: <sql>'.");
        }
        name = string.IsNullOrEmpty(name)
            ? Path.GetFileNameWithoutExtension(path)
            : name;

        using OdbcCommand command = connection.CreateCommand();
        command.CommandText = sql;
        using OdbcDataReader reader = command.ExecuteReader();

        List<string> header = Enumerable.Range(0, reader.FieldCount)
            .Select(reader.GetName)
            .ToList();
        foreach (string columnName in header)
        {
            Validate(path, "column name", columnName);
        }

        List<List<string>> rows = new();
        while (reader.Read())
        {
            List<string> cells = Enumerable.Range(0, reader.FieldCount)
                .Select(index => FormatCell(reader.GetValue(index), reader.GetFieldType(index)))
                .ToList();
            foreach (string cell in cells)
            {
                Validate(path, "cell", cell);
            }
            rows.Add(cells);
        }

        List<string> output = lines.Take(metadataCount).ToList();
        output.Add(string.Join(",", header));
        output.AddRange(rows.Select(cells => string.Join(",", cells)));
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
            Columns = header,
            Rows = rows,
        };
    }

    private static string FormatCell(object? value, Type type)
    {
        if (value is null or DBNull)
        {
            return string.Empty;
        }

        return type.FullName switch
        {
            "System.Boolean" => (bool)value ? "true" : "false",
            "System.DateTime" => ((DateTime)value).ToString("yyyy-MM-ddTHH:mm:ssZ", Invariant),
            "System.Decimal" => ((decimal)value).ToString("0.00", Invariant),
            "System.Double" => ((double)value).ToString("0.0############", Invariant),
            "System.Single" => ((float)value).ToString("0.0############", Invariant),
            _ => Convert.ToString(value, Invariant) ?? string.Empty,
        };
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
