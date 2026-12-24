using System.Data.Odbc;
using System.Globalization;

namespace SqlServerBaseline;

internal static class DataLoader
{
    private static readonly CultureInfo Invariant = CultureInfo.InvariantCulture;

    internal static void Load(string connectionString, string dataDir)
    {
        using OdbcConnection connection = Sql.Open(connectionString);
        RecreateSchema(connection);
        CreateProcedures(connection);
        int customers = LoadCustomers(connection, Path.Combine(dataDir, "customers.csv"));
        int orders = LoadOrders(connection, Path.Combine(dataDir, "orders.csv"));
        Console.WriteLine($"loaded {customers} customers and {orders} orders");
    }

    private static void RecreateSchema(OdbcConnection connection)
    {
        using OdbcCommand command = connection.CreateCommand();
        command.CommandText =
            """
            IF OBJECT_ID(N'dbo.usp_customers', N'P') IS NOT NULL DROP PROCEDURE dbo.usp_customers;
            IF OBJECT_ID(N'dbo.usp_orders', N'P') IS NOT NULL DROP PROCEDURE dbo.usp_orders;
            -- The input/output parameter scenarios create this procedure only
            -- for their own sequence and drop it again, so it never appears in
            -- the catalog captures. The drop here clears a leftover from a
            -- scenario that failed before its cleanup.
            IF OBJECT_ID(N'dbo.usp_parameter_echo', N'P') IS NOT NULL DROP PROCEDURE dbo.usp_parameter_echo;
            -- The query capture creates this table only for its own sequence
            -- and drops it again, so it never appears in the catalog captures.
            -- The drop here clears a leftover from a capture that failed before
            -- its cleanup.
            IF OBJECT_ID(N'dbo.longvarchar_fixture', N'U') IS NOT NULL DROP TABLE dbo.longvarchar_fixture;
            IF OBJECT_ID(N'dbo.orders', N'U') IS NOT NULL DROP TABLE dbo.orders;
            IF OBJECT_ID(N'dbo.customers', N'U') IS NOT NULL DROP TABLE dbo.customers;
            CREATE TABLE dbo.customers (
                customer_id INT NOT NULL CONSTRAINT PK_customers PRIMARY KEY,
                name NVARCHAR(64) NOT NULL,
                country VARCHAR(2) NOT NULL,
                created_at DATETIME NOT NULL,
                credit_limit DECIMAL(10,2) NOT NULL,
                active BIT NOT NULL,
                rating FLOAT NOT NULL
            );
            CREATE TABLE dbo.orders (
                order_id INT NOT NULL CONSTRAINT PK_orders PRIMARY KEY,
                customer_id INT NOT NULL,
                revenue DECIMAL(10,2) NOT NULL,
                order_ts DATETIME NOT NULL,
                discount_rate FLOAT NOT NULL,
                quantity INT NOT NULL,
                paid BIT NOT NULL,
                CONSTRAINT FK_orders_customers FOREIGN KEY (customer_id)
                    REFERENCES dbo.customers (customer_id)
            );
            """;
        command.ExecuteNonQuery();
    }

    // Two stored procedures give SQLProcedures a real catalog to filter: an
    // exact name, a "%" prefix pattern that matches both, and an "_" pattern
    // that matches only usp_customers. CREATE PROCEDURE must be the only
    // statement in its batch, so each one runs separately.
    private static void CreateProcedures(OdbcConnection connection)
    {
        string[] procedures =
        [
            """
            CREATE PROCEDURE dbo.usp_customers
            AS
            BEGIN
                SET NOCOUNT ON;
                SELECT customer_id, name FROM dbo.customers ORDER BY customer_id;
            END
            """,
            """
            CREATE PROCEDURE dbo.usp_orders
            AS
            BEGIN
                SET NOCOUNT ON;
                SELECT order_id, customer_id FROM dbo.orders ORDER BY order_id;
            END
            """,
        ];
        foreach (string procedure in procedures)
        {
            using OdbcCommand command = connection.CreateCommand();
            command.CommandText = procedure;
            command.ExecuteNonQuery();
        }
    }

    private static int LoadCustomers(OdbcConnection connection, string path)
    {
        List<string[]> rows = ReadCsv(
            path,
            ["customer_id", "name", "country", "created_at", "credit_limit", "active", "rating"]);

        using OdbcCommand command = connection.CreateCommand();
        command.CommandText =
            """
            INSERT INTO dbo.customers
                (customer_id, name, country, created_at, credit_limit, active, rating)
            VALUES (?, ?, ?, ?, ?, ?, ?)
            """;
        command.Parameters.Add("@customer_id", OdbcType.Int);
        command.Parameters.Add("@name", OdbcType.NVarChar, 64);
        command.Parameters.Add("@country", OdbcType.VarChar, 2);
        command.Parameters.Add("@created_at", OdbcType.DateTime);
        command.Parameters.Add("@credit_limit", OdbcType.Decimal);
        command.Parameters.Add("@active", OdbcType.Bit);
        command.Parameters.Add("@rating", OdbcType.Double);

        foreach (string[] row in rows)
        {
            command.Parameters[0].Value = int.Parse(row[0], Invariant);
            command.Parameters[1].Value = row[1];
            command.Parameters[2].Value = row[2];
            command.Parameters[3].Value = ParseTimestamp(row[3]);
            command.Parameters[4].Value = decimal.Parse(row[4], Invariant);
            command.Parameters[5].Value = ParseBoolean(row[5]);
            command.Parameters[6].Value = double.Parse(row[6], Invariant);
            command.ExecuteNonQuery();
        }
        return rows.Count;
    }

    private static int LoadOrders(OdbcConnection connection, string path)
    {
        List<string[]> rows = ReadCsv(
            path,
            ["order_id", "customer_id", "revenue", "order_ts", "discount_rate", "quantity", "paid"]);

        using OdbcCommand command = connection.CreateCommand();
        command.CommandText =
            """
            INSERT INTO dbo.orders
                (order_id, customer_id, revenue, order_ts, discount_rate, quantity, paid)
            VALUES (?, ?, ?, ?, ?, ?, ?)
            """;
        command.Parameters.Add("@order_id", OdbcType.Int);
        command.Parameters.Add("@customer_id", OdbcType.Int);
        command.Parameters.Add("@revenue", OdbcType.Decimal);
        command.Parameters.Add("@order_ts", OdbcType.DateTime);
        command.Parameters.Add("@discount_rate", OdbcType.Double);
        command.Parameters.Add("@quantity", OdbcType.Int);
        command.Parameters.Add("@paid", OdbcType.Bit);

        foreach (string[] row in rows)
        {
            command.Parameters[0].Value = int.Parse(row[0], Invariant);
            command.Parameters[1].Value = int.Parse(row[1], Invariant);
            command.Parameters[2].Value = decimal.Parse(row[2], Invariant);
            command.Parameters[3].Value = ParseTimestamp(row[3]);
            command.Parameters[4].Value = double.Parse(row[4], Invariant);
            command.Parameters[5].Value = int.Parse(row[5], Invariant);
            command.Parameters[6].Value = ParseBoolean(row[6]);
            command.ExecuteNonQuery();
        }
        return rows.Count;
    }

    private static List<string[]> ReadCsv(string path, string[] expectedHeader)
    {
        string[] lines = File.ReadAllLines(path);
        if (lines.Length == 0)
        {
            throw new InvalidOperationException($"{path}: file is empty");
        }

        string[] header = Split(lines[0]);
        if (!header.SequenceEqual(expectedHeader, StringComparer.Ordinal))
        {
            throw new InvalidOperationException(
                $"{path}: expected header '{string.Join(",", expectedHeader)}', got '{lines[0]}'");
        }

        List<string[]> rows = new();
        for (int index = 1; index < lines.Length; index++)
        {
            if (string.IsNullOrWhiteSpace(lines[index]) || lines[index].StartsWith('#'))
            {
                continue;
            }
            string[] fields = Split(lines[index]);
            if (fields.Length != expectedHeader.Length)
            {
                throw new InvalidOperationException(
                    $"{path}:{index + 1}: expected {expectedHeader.Length} fields, got {fields.Length}");
            }
            rows.Add(fields);
        }
        return rows;
    }

    private static string[] Split(string line)
    {
        return line.Split(',').Select(field => field.Trim()).ToArray();
    }

    private static DateTime ParseTimestamp(string value)
    {
        // The CSV values are UTC wall-clock text; drop the Z and parse the
        // literal value so binding does no local-time conversion.
        string text = value.EndsWith('Z') ? value[..^1] : value;
        return DateTime.ParseExact(text, "yyyy-MM-ddTHH:mm:ss", Invariant, DateTimeStyles.None);
    }

    private static bool ParseBoolean(string value)
    {
        return value.ToLowerInvariant() switch
        {
            "true" or "1" => true,
            "false" or "0" => false,
            _ => throw new FormatException($"invalid boolean '{value}'"),
        };
    }
}
