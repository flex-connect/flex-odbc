using System.Collections.Generic;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Model;

namespace FlexOdbc.Sidecar.CSharp.Backend;

/// <summary>The implementer surface for the versioned sidecar protocol.</summary>
public interface ISidecarBackend
{
    /// <summary>
    /// Install the cancellation check for the operation the router is about to
    /// dispatch. A backend that cannot interrupt keeps the default.
    /// </summary>
    void SetCancel(ICancelToken token)
    {
    }

    /// <summary>
    /// Whether this backend can retain a bounded static snapshot and answer
    /// position-addressed pages. Advertised on the hello reply.
    /// </summary>
    bool SupportsStaticCursor { get; }

    /// <summary>
    /// Whether this backend can serve bookmark-addressed fetches and report a
    /// row's 1-based snapshot bookmark. Advertised on the hello reply.
    /// </summary>
    bool SupportsBookmarks { get; }

    /// <summary>
    /// Whether this backend can position, refresh, update, or delete one row of
    /// a static snapshot. Advertised on the hello reply.
    /// </summary>
    bool SupportsSetPos { get; }

    /// <summary>
    /// Connections under this backend that are currently connected. The server
    /// treats a nonzero count as activity when deciding whether a channel is
    /// idle. The default reports none.
    /// </summary>
    int ConnectedCount => 0;

    OperationResponse AllocEnv();
    OperationResponse FreeEnv();
    OperationResponse SetEnvAttr(int attribute, long value);
    OperationResponse AllocConnect();
    OperationResponse Connect(
        ulong connectionId,
        string connectionString,
        AuthMaterial? auth = null);
    OperationResponse Disconnect(ulong connectionId);
    OperationResponse FreeConnect(ulong connectionId);
    RefreshAuthResponse RefreshAuth(ulong connectionId, OAuth2Auth? auth);
    OperationResponse FreeStmt(ulong connectionId, ulong statementId);
    /// <summary>
    /// Release the statement's cursor state (active-cursor slot, pending page,
    /// catalog cursor, and static snapshot) while keeping its prepared text,
    /// retained direct-execute text, and attributes. Idempotent.
    /// </summary>
    OperationResponse FreeCursor(ulong connectionId, ulong statementId);
    /// <summary>
    /// Store one forwarded statement attribute by its raw ODBC identifier and
    /// value; the backend owns the policy (ADR 0012 decision 3). A null
    /// <paramref name="integer"/> is a non-integer or missing value.
    /// </summary>
    AttributeResponse SetAttribute(
        ulong connectionId,
        ulong statementId,
        int attribute,
        ulong? integer);
    /// <summary>Read one forwarded statement attribute by its raw identifier.</summary>
    AttributeResponse GetAttribute(ulong connectionId, ulong statementId, int attribute);
    /// <summary>
    /// Store one forwarded connection attribute by its raw ODBC identifier and
    /// value; the backend owns the per-connection store and policy. Exactly one
    /// of <paramref name="integer"/> and <paramref name="text"/> is set; both
    /// null is the null ValuePtr.
    /// </summary>
    AttributeResponse SetConnectionAttribute(
        ulong connectionId,
        int attribute,
        ulong? integer,
        string? text);
    /// <summary>Read one forwarded connection attribute by its raw identifier.</summary>
    AttributeResponse GetConnectionAttribute(ulong connectionId, int attribute);
    OperationResponse Prepare(ulong connectionId, ulong statementId, string query);
    DescribeParamResponse DescribeParam(
        ulong connectionId,
        ulong statementId,
        uint parameterNumber);
    OperationResponse ExecDirect(
        ulong connectionId,
        ulong statementId,
        string query,
        uint maxRows,
        IReadOnlyList<Parameter>? parameters = null,
        bool staticCursor = false,
        ulong rowLimit = 0,
        uint maxBytes = 0);
    OperationResponse Execute(
        ulong connectionId,
        ulong statementId,
        uint maxRows,
        IReadOnlyList<Parameter>? parameters = null,
        bool staticCursor = false,
        ulong rowLimit = 0);
    OperationResponse Fetch(
        ulong connectionId,
        ulong statementId,
        uint maxRows,
        ulong startRow = 0,
        ulong bookmark = 0,
        long bookmarkOffset = 0,
        uint maxBytes = 0);
    /// <summary>
    /// Position, refresh, update, or delete one row of a static snapshot
    /// (ADR 0010 decision 13).
    /// </summary>
    OperationResponse SetPos(
        ulong connectionId,
        ulong statementId,
        SetPosRequest request);
    /// <summary>
    /// Advance to the next result set or row count of an executed batch,
    /// discarding the current one. A statement with no batch remaining answers
    /// <c>NO_DATA</c>.
    /// </summary>
    OperationResponse MoreResults(ulong connectionId, ulong statementId, uint maxRows);
    OperationResponse GetTables(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? table,
        string? tableType,
        uint maxRows);
    OperationResponse GetColumns(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? table,
        string? column,
        uint maxRows);
    OperationResponse GetPrimaryKeys(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        uint maxRows);
    OperationResponse GetStatistics(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        ushort unique,
        ushort reserved,
        uint maxRows);
    OperationResponse GetSpecialColumns(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        ushort identifierType,
        ushort scope,
        ushort nullable,
        uint maxRows);
    OperationResponse GetProcedures(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? proc,
        uint maxRows);
    OperationResponse GetProcedureColumns(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? proc,
        string? column,
        uint maxRows);
    OperationResponse GetTablePrivileges(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? table,
        uint maxRows);
    OperationResponse GetColumnPrivileges(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        string? column,
        uint maxRows);
    OperationResponse GetForeignKeys(
        ulong connectionId,
        ulong statementId,
        string? pkCatalog,
        string? pkSchema,
        string? pkTable,
        string? fkCatalog,
        string? fkSchema,
        string? fkTable,
        uint maxRows);
    GetInfoResponse GetInfo(ulong connectionId, uint infoType);
}
