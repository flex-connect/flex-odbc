using System;
using System.Collections.Generic;
using System.Data.Odbc;
using System.Linq;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Model;
using FlexOdbc.Sidecar.CSharp.View;

namespace FlexOdbc.Sidecar.CSharp.Backend;

/// <summary>Connects to the data source through System.Data.Odbc.</summary>
public sealed class OdbcBackend : ISidecarBackend, IDisposable
{
    // The ODBC backend cannot retain a bounded snapshot or answer
    // position-addressed pages, so it stays forward-only.
    public bool SupportsStaticCursor => false;

    // No retained snapshot means no bookmark to report.
    public bool SupportsBookmarks => false;

    // Positioned updates need a retained snapshot, which this backend does not
    // keep.
    public bool SupportsSetPos => false;

    private const int SqlAttrOdbcVersion = 200;

    private readonly Dictionary<ulong, IBackendConnection?> connections = new();
    private readonly Dictionary<(ulong Connection, ulong Statement), string> prepared = new();
    // One buffered forward cursor per executed statement. It retains the open
    // reader and at most one lookahead row until the reader is exhausted.
    private readonly Dictionary<(ulong Connection, ulong Statement), BufferedCursor> cursors = new();
    // The access token held per open connection after a refresh. The ODBC
    // backend holds it for later operations without applying it itself.
    private readonly Dictionary<ulong, HeldToken> tokens = new();
    private ulong nextConnectionId = 1;

    public OperationResponse AllocEnv()
    {
        return ResponseFactory.Success();
    }

    public OperationResponse SetPos(
        ulong connectionId,
        ulong statementId,
        SetPosRequest request)
    {
        return ResponseFactory.Failure("HYC00", "SQLSetPos is not supported");
    }

    public OperationResponse FreeEnv()
    {
        DropAllCursors();
        DisposeConnections();
        prepared.Clear();
        RefreshAuthRules.ClearAll(tokens);
        return ResponseFactory.Success();
    }

    public OperationResponse SetEnvAttr(int attribute, long value)
    {
        if (attribute != SqlAttrOdbcVersion)
        {
            return ResponseFactory.Failure("HY092", "unsupported environment attribute");
        }
        if (value != 2 && value != 3)
        {
            return ResponseFactory.Failure("HY024", "invalid SQL_ATTR_ODBC_VERSION value");
        }
        return ResponseFactory.Success();
    }

    public OperationResponse AllocConnect()
    {
        ulong connectionId = nextConnectionId++;
        connections[connectionId] = null;
        return ResponseFactory.Success(connectionId);
    }

    public OperationResponse Connect(
        ulong connectionId,
        string connectionString,
        AuthMaterial? auth = null)
    {
        if (!connections.ContainsKey(connectionId))
        {
            return ResponseFactory.Failure("HY000", "unknown connection id");
        }
        if (string.IsNullOrWhiteSpace(connectionString))
        {
            return ResponseFactory.Failure("08001", "the connection string is empty");
        }

        try
        {
            var connection = new OdbcConnection(connectionString);
            connection.Open();
            DropCursors(connectionId);
            connections[connectionId]?.Dispose();
            connections[connectionId] = new OdbcConnectionSource(connection);
            return ResponseFactory.Success(connectionId);
        }
        catch (OdbcException ex)
        {
            string sqlState = ex.Errors.Count > 0 ? ex.Errors[0].SQLState : "HY000";
            return ResponseFactory.Failure(sqlState, ex.Message);
        }
        catch (Exception ex)
        {
            return ResponseFactory.Failure("HY000", ex.Message);
        }
    }

    public OperationResponse Disconnect(ulong connectionId)
    {
        if (connections.TryGetValue(connectionId, out IBackendConnection? connection)
            && connection is not null)
        {
            DropCursors(connectionId);
            connection.Dispose();
            connections[connectionId] = null;
            DropPrepared(connectionId);
            DropToken(connectionId);
            return ResponseFactory.Success(connectionId);
        }
        return ResponseFactory.Failure("08003", "connection not open");
    }

    public OperationResponse FreeConnect(ulong connectionId)
    {
        DropCursors(connectionId);
        if (connections.Remove(connectionId, out IBackendConnection? connection))
        {
            connection?.Dispose();
        }
        DropPrepared(connectionId);
        DropToken(connectionId);
        return ResponseFactory.Success(connectionId);
    }

    public RefreshAuthResponse RefreshAuth(ulong connectionId, OAuth2Auth? auth)
    {
        bool connected = connections.TryGetValue(connectionId, out IBackendConnection? connection)
            && connection is not null;
        return RefreshAuthRules.Apply(connected, connectionId, auth, tokens);
    }

    /// <summary>Drop and zeroize a connection's held token.</summary>
    private void DropToken(ulong connectionId)
    {
        if (tokens.Remove(connectionId, out HeldToken? token))
        {
            token.Clear();
        }
    }

    /// <summary>The held token for a connection; used by tests.</summary>
    internal HeldToken? HeldTokenForTest(ulong connectionId)
    {
        return tokens.TryGetValue(connectionId, out HeldToken? token) ? token : null;
    }

    /// <summary>Attach an open connection without a data source; used by tests.</summary>
    internal void AttachConnectionForTest(ulong connectionId, IBackendConnection connection)
    {
        connections[connectionId]?.Dispose();
        connections[connectionId] = connection;
    }

    public OperationResponse FreeCursor(ulong connectionId, ulong statementId)
    {
        // A cursor close releases the statement's buffered reader and any
        // retained row while keeping the connection and prepared text.
        DropCursor((connectionId, statementId));
        return ResponseFactory.Success(connectionId);
    }

    public OperationResponse FreeStmt(ulong connectionId, ulong statementId)
    {
        DropCursor((connectionId, statementId));
        prepared.Remove((connectionId, statementId));
        return ResponseFactory.Success(connectionId);
    }

    /// <summary>
    /// The ODBC backend does not model statement attributes; the forwarded set
    /// is optional feature not implemented.
    /// </summary>
    public AttributeResponse SetAttribute(
        ulong connectionId,
        ulong statementId,
        int attribute,
        ulong? integer)
    {
        return ResponseFactory.AttributeFailure(
            "HYC00",
            "statement attributes are not implemented by the ODBC backend");
    }

    public AttributeResponse GetAttribute(
        ulong connectionId,
        ulong statementId,
        int attribute)
    {
        return ResponseFactory.AttributeFailure(
            "HYC00",
            "statement attributes are not implemented by the ODBC backend");
    }

    /// <summary>
    /// The ODBC backend does not model connection attributes; the forwarded set
    /// is optional feature not implemented.
    /// </summary>
    public AttributeResponse SetConnectionAttribute(
        ulong connectionId,
        int attribute,
        ulong? integer,
        string? text)
    {
        return ResponseFactory.AttributeFailure(
            "HYC00",
            "connection attributes are not implemented by the ODBC backend");
    }

    public AttributeResponse GetConnectionAttribute(ulong connectionId, int attribute)
    {
        return ResponseFactory.AttributeFailure(
            "HYC00",
            "connection attributes are not implemented by the ODBC backend");
    }

    public OperationResponse Prepare(ulong connectionId, ulong statementId, string query)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // System.Data.Odbc has no prepare-only schema probe, so statement
        // metadata is deferred to execute.
        prepared[(connectionId, statementId)] = query;
        return ResponseFactory.Success(connectionId);
    }

    public DescribeParamResponse DescribeParam(
        ulong connectionId,
        ulong statementId,
        uint parameterNumber)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.DescribeParamFailure("08003", "connection not open");
        }
        // System.Data.Odbc exposes no parameter metadata before execution.
        return ResponseFactory.DescribeParamFailure(
            "HYC00",
            "parameter metadata is not available from the ODBC backend");
    }

    public OperationResponse ExecDirect(
        ulong connectionId,
        ulong statementId,
        string query,
        uint maxRows,
        IReadOnlyList<Parameter>? parameters = null,
        bool staticCursor = false,
        ulong rowLimit = 0)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }

        string substituted;
        try
        {
            substituted = ParameterSubstitution.Substitute(query, parameters);
        }
        catch (ParameterSubstitutionException error)
        {
            return ResponseFactory.Failure(error.SqlState, error.Message);
        }
        // A new execution replaces any cursor the statement still holds.
        DropCursor((connectionId, statementId));
        if (string.IsNullOrEmpty(substituted))
        {
            return ResponseFactory.Success(
                connectionId,
                ResultProjection.ToResult(ResultSchema.Empty),
                ResultProjection.ToPage(DataPage.Empty));
        }

        try
        {
            IRowReader reader = connection.Execute(substituted);
            BufferedCursor? cursor = null;
            try
            {
                ResultSchema schema = ReadSchema(reader);
                cursor = new BufferedCursor(reader);
                DataPage page = cursor.TakePage(maxRows);
                if (page.HasMore)
                {
                    cursors[(connectionId, statementId)] = cursor;
                }
                return ResponseFactory.Success(
                    connectionId,
                    ResultProjection.ToResult(schema),
                    ResultProjection.ToPage(page));
            }
            catch
            {
                if (cursor is not null)
                {
                    cursor.Dispose();
                }
                else
                {
                    reader.Dispose();
                }
                throw;
            }
        }
        catch (OdbcException ex)
        {
            string sqlState = ex.Errors.Count > 0 ? ex.Errors[0].SQLState : "HY000";
            return ResponseFactory.Failure(sqlState, ex.Message);
        }
        catch (Exception ex)
        {
            return ResponseFactory.Failure("HY000", ex.Message);
        }
    }

    public OperationResponse Execute(
        ulong connectionId,
        ulong statementId,
        uint maxRows,
        IReadOnlyList<Parameter>? parameters = null,
        bool staticCursor = false,
        ulong rowLimit = 0)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        if (!prepared.TryGetValue((connectionId, statementId), out string? query))
        {
            return ResponseFactory.Failure("HY010", "statement is not prepared");
        }
        // The ODBC backend re-runs the stored SQL through the same path as
        // a direct execution; substitution happens once inside ExecDirect.
        return ExecDirect(
            connectionId,
            statementId,
            query,
            maxRows,
            parameters,
            staticCursor,
            rowLimit);
    }

    public OperationResponse Fetch(
        ulong connectionId,
        ulong statementId,
        uint maxRows,
        ulong startRow = 0,
        ulong bookmark = 0,
        long bookmarkOffset = 0)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        var key = (connectionId, statementId);
        if (!cursors.TryGetValue(key, out BufferedCursor? cursor))
        {
            return ResponseFactory.SuccessWithPage(
                connectionId,
                ResultProjection.ToPage(DataPage.Empty));
        }
        try
        {
            DataPage page = cursor.TakePage(maxRows);
            if (!page.HasMore)
            {
                cursors.Remove(key);
            }
            return ResponseFactory.SuccessWithPage(
                connectionId,
                ResultProjection.ToPage(page));
        }
        catch (OdbcException ex)
        {
            DropCursor(key);
            string sqlState = ex.Errors.Count > 0 ? ex.Errors[0].SQLState : "HY000";
            return ResponseFactory.Failure(sqlState, ex.Message);
        }
        catch (Exception ex)
        {
            DropCursor(key);
            return ResponseFactory.Failure("HY000", ex.Message);
        }
    }

    public OperationResponse MoreResults(
        ulong connectionId,
        ulong statementId,
        uint maxRows)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // The ODBC backend does not materialize batches yet.
        return ResponseFactory.NoData(connectionId);
    }

    public OperationResponse GetTables(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? table,
        string? tableType,
        uint maxRows)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // The live ODBC catalog is not mapped yet; report the reference's
        // five columns with no rows rather than claim the sample catalog.
        prepared.Remove((connectionId, statementId));
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(TableCatalog.Schema()),
            ResultProjection.ToPage(DataPage.Empty));
    }

    public OperationResponse GetColumns(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? table,
        string? column,
        uint maxRows)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // The live ODBC catalog is not mapped yet; report the reference's
        // eighteen columns with no rows rather than claim the sample catalog.
        prepared.Remove((connectionId, statementId));
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(ColumnCatalog.Schema()),
            ResultProjection.ToPage(DataPage.Empty));
    }

    public OperationResponse GetPrimaryKeys(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        uint maxRows)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // The live ODBC catalog is not mapped yet; report the reference's
        // six columns with no rows rather than claim the sample catalog.
        prepared.Remove((connectionId, statementId));
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(PrimaryKeyCatalog.Schema()),
            ResultProjection.ToPage(DataPage.Empty));
    }

    public OperationResponse GetStatistics(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        ushort unique,
        ushort reserved,
        uint maxRows)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // The live ODBC catalog is not mapped yet; report the reference's
        // thirteen columns with no rows rather than claim the sample catalog.
        prepared.Remove((connectionId, statementId));
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(StatisticsCatalog.Schema()),
            ResultProjection.ToPage(DataPage.Empty));
    }

    public OperationResponse GetSpecialColumns(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        ushort identifierType,
        ushort scope,
        ushort nullable,
        uint maxRows)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // The live ODBC catalog is not mapped yet; report the reference's
        // eight columns with no rows rather than claim the sample catalog.
        prepared.Remove((connectionId, statementId));
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(SpecialColumnsCatalog.Schema()),
            ResultProjection.ToPage(DataPage.Empty));
    }

    public OperationResponse GetProcedures(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? proc,
        uint maxRows)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // The live ODBC catalog is not mapped yet; report the reference's
        // eight columns with no rows rather than claim the sample catalog.
        prepared.Remove((connectionId, statementId));
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(ProceduresCatalog.Schema()),
            ResultProjection.ToPage(DataPage.Empty));
    }

    public OperationResponse GetProcedureColumns(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? proc,
        string? column,
        uint maxRows)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // The live ODBC catalog is not mapped yet; report the reference's
        // nineteen columns with no rows rather than claim the sample catalog.
        prepared.Remove((connectionId, statementId));
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(ProcedureColumnsCatalog.Schema()),
            ResultProjection.ToPage(DataPage.Empty));
    }

    public OperationResponse GetTablePrivileges(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? table,
        uint maxRows)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // The live ODBC catalog is not mapped yet; report the reference's
        // seven columns with no rows rather than claim the sample catalog.
        prepared.Remove((connectionId, statementId));
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(TablePrivilegesCatalog.Schema()),
            ResultProjection.ToPage(DataPage.Empty));
    }

    public OperationResponse GetColumnPrivileges(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        string? column,
        uint maxRows)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // The live ODBC catalog is not mapped yet; report the reference's
        // eight columns with no rows rather than claim the sample catalog.
        prepared.Remove((connectionId, statementId));
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(ColumnPrivilegesCatalog.Schema()),
            ResultProjection.ToPage(DataPage.Empty));
    }

    public OperationResponse GetForeignKeys(
        ulong connectionId,
        ulong statementId,
        string? pkCatalog,
        string? pkSchema,
        string? pkTable,
        string? fkCatalog,
        string? fkSchema,
        string? fkTable,
        uint maxRows)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // The live ODBC catalog is not mapped yet; report the reference's
        // fourteen columns with no rows rather than claim the sample catalog.
        prepared.Remove((connectionId, statementId));
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(ForeignKeyCatalog.Schema()),
            ResultProjection.ToPage(DataPage.Empty));
    }

    public GetInfoResponse GetInfo(ulong connectionId, uint infoType)
    {
        if (!connections.TryGetValue(connectionId, out IBackendConnection? connection)
            || connection is null)
        {
            return ResponseFactory.InfoFailure("08003", "connection not open");
        }
        return infoType switch
        {
            // System.Data.Odbc exposes the driver name, not the DBMS product
            // name, so the sample reports the generic ODBC data source.
            17 => ResponseFactory.InfoText("ODBC"),
            18 => ResponseFactory.InfoText(connection.ServerVersion),
            _ => ResponseFactory.InfoFailure("HYC00", "unsupported information type"),
        };
    }

    private static ResultSchema ReadSchema(IRowReader reader)
    {
        var columns = new List<ColumnSpec>(reader.FieldCount);
        for (int i = 0; i < reader.FieldCount; i++)
        {
            columns.Add(reader.GetColumn(i));
        }
        return new ResultSchema(columns);
    }

    public void Dispose()
    {
        DropAllCursors();
        DisposeConnections();
        RefreshAuthRules.ClearAll(tokens);
    }

    private void DisposeConnections()
    {
        foreach (IBackendConnection? connection in connections.Values)
        {
            connection?.Dispose();
        }
        connections.Clear();
    }

    private void DropPrepared(ulong connectionId)
    {
        foreach (var key in prepared.Keys.Where(key => key.Connection == connectionId).ToList())
        {
            prepared.Remove(key);
        }
    }

    private void DropCursor((ulong Connection, ulong Statement) key)
    {
        if (cursors.Remove(key, out BufferedCursor? cursor))
        {
            cursor.Dispose();
        }
    }

    private void DropCursors(ulong connectionId)
    {
        foreach (var key in cursors.Keys.Where(key => key.Connection == connectionId).ToList())
        {
            DropCursor(key);
        }
    }

    private void DropAllCursors()
    {
        foreach (BufferedCursor cursor in cursors.Values)
        {
            cursor.Dispose();
        }
        cursors.Clear();
    }
}
