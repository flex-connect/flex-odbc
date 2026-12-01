using System.Data.Odbc;
using System.Globalization;
using System.Text;
using System.Text.RegularExpressions;

namespace SqlServerBaseline;

internal static class QueryBaselines
{
    private static readonly CultureInfo Invariant = CultureInfo.InvariantCulture;
    private static readonly Regex QueryPattern = new(@"^# query:\s*(.+)$", RegexOptions.Compiled);

    internal static void Run(string connectionString, string expectedDirectory, string? onlyCase)
    {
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

        foreach (string file in files)
        {
            Update(connection, file);
        }
    }

    private static void Update(OdbcConnection connection, string path)
    {
        string[] lines = File.ReadAllLines(path);
        Match match = QueryPattern.Match(lines.Length > 0 ? lines[0] : string.Empty);
        if (!match.Success)
        {
            throw new InvalidOperationException(
                $"{path}: first line must be '# query: <sql>'.");
        }

        using OdbcCommand command = connection.CreateCommand();
        command.CommandText = match.Groups[1].Value;
        using OdbcDataReader reader = command.ExecuteReader();

        List<string> output = [lines[0]];
        string[] header = Enumerable.Range(0, reader.FieldCount)
            .Select(reader.GetName)
            .ToArray();
        foreach (string name in header)
        {
            Validate(path, "column name", name);
        }
        output.Add(string.Join(",", header));

        while (reader.Read())
        {
            string[] cells = Enumerable.Range(0, reader.FieldCount)
                .Select(index => FormatCell(reader.GetValue(index), reader.GetFieldType(index)))
                .ToArray();
            foreach (string cell in cells)
            {
                Validate(path, "cell", cell);
            }
            output.Add(string.Join(",", cells));
        }

        string text = string.Join("\n", output) + "\n";
        File.WriteAllText(path, text, new UTF8Encoding(false));
        Console.WriteLine($"regenerated {Path.GetFileName(path)}");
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
