using System.Data.Odbc;
using FlexOdbc.Sidecar.CSharp.Model;

namespace FlexOdbc.Sidecar.CSharp.Backend;

/// <summary>The System.Data.Odbc connection behind a backend connection.</summary>
internal sealed class OdbcConnectionSource : IBackendConnection
{
    private readonly OdbcConnection connection;

    public OdbcConnectionSource(OdbcConnection connection)
    {
        this.connection = connection;
    }

    public string ServerVersion => connection.ServerVersion;

    public IRowReader Execute(string query)
    {
        OdbcCommand command = connection.CreateCommand();
        try
        {
            command.CommandText = query;
            OdbcDataReader reader = command.ExecuteReader();
            return new OdbcRowReader(command, reader);
        }
        catch
        {
            command.Dispose();
            throw;
        }
    }

    public void Dispose() => connection.Dispose();
}
