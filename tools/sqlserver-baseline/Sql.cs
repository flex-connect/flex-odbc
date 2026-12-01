using System.Data.Odbc;
using System.Text;

namespace SqlServerBaseline;

internal static class Sql
{
    internal static string ConnectionString(
        string driver,
        string server,
        string database,
        string password)
    {
        StringBuilder builder = new();
        builder.Append("Driver={").Append(driver).Append("};");
        builder.Append("Server=").Append(server).Append(';');
        builder.Append("Database=").Append(database).Append(';');
        builder.Append("Uid=sa;Pwd=").Append(Braced(password)).Append(';');
        if (driver.Contains("ODBC Driver 1", StringComparison.OrdinalIgnoreCase))
        {
            builder.Append("TrustServerCertificate=yes;");
        }
        return builder.ToString();
    }

    internal static OdbcConnection Open(string connectionString)
    {
        OdbcConnection connection = new(connectionString);
        connection.Open();
        return connection;
    }

    internal static void EnsureDatabase(string masterConnectionString, string database)
    {
        using OdbcConnection connection = Open(masterConnectionString);
        using OdbcCommand command = connection.CreateCommand();
        command.CommandText = $"IF DB_ID(N'{database}') IS NULL CREATE DATABASE [{database}]";
        command.ExecuteNonQuery();
    }

    internal static void WaitReady(string driver, string server, string password)
    {
        string master = ConnectionString(driver, server, "master", password);
        DateTime deadline = DateTime.UtcNow.AddSeconds(90);
        DateTime? loginFailureSince = null;
        string? lastError = null;
        while (DateTime.UtcNow < deadline)
        {
            try
            {
                using OdbcConnection probe = Open(master);
                return;
            }
            catch (OdbcException ex)
            {
                lastError = ex.Message;
                bool loginFailure = false;
                foreach (OdbcError error in ex.Errors)
                {
                    if (error.SQLState == "28000" || error.NativeError == 18456)
                    {
                        loginFailure = true;
                    }
                }
                if (loginFailure)
                {
                    loginFailureSince ??= DateTime.UtcNow;
                    if ((DateTime.UtcNow - loginFailureSince.Value).TotalSeconds >= 45)
                    {
                        throw new InvalidOperationException(
                            $"SQL Server rejected the login. {lastError}");
                    }
                }
                else
                {
                    loginFailureSince = null;
                }
            }
            Thread.Sleep(TimeSpan.FromSeconds(2));
        }
        throw new InvalidOperationException(
            $"SQL Server at {server} did not accept connections within 90 seconds. Last error: {lastError}");
    }

    private static string Braced(string value)
    {
        return "{" + value.Replace("}", "}}") + "}";
    }
}
