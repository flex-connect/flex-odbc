using System.Collections.Generic;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Backend;

namespace FlexOdbc.Sidecar.CSharp.Controller;

/// <summary>Statement-level operations.</summary>
internal static class StatementHandler
{
    public static OperationResponse Prepare(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        string query)
    {
        return backend.Prepare(connectionId, statementId, query);
    }

    public static DescribeParamResponse DescribeParam(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        uint parameterNumber)
    {
        return backend.DescribeParam(connectionId, statementId, parameterNumber);
    }

    public static OperationResponse ExecDirect(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        string query,
        uint maxRows,
        IReadOnlyList<Parameter>? parameters = null,
        bool staticCursor = false,
        ulong rowLimit = 0,
        uint maxBytes = 0)
    {
        return backend.ExecDirect(
            connectionId,
            statementId,
            query,
            maxRows,
            parameters,
            staticCursor,
            rowLimit,
            maxBytes);
    }

    public static OperationResponse Execute(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        uint maxRows,
        IReadOnlyList<Parameter>? parameters = null,
        bool staticCursor = false,
        ulong rowLimit = 0)
    {
        return backend.Execute(
            connectionId,
            statementId,
            maxRows,
            parameters,
            staticCursor,
            rowLimit);
    }

    public static OperationResponse Fetch(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        uint maxRows,
        ulong startRow = 0,
        ulong bookmark = 0,
        long bookmarkOffset = 0,
        uint maxBytes = 0)
    {
        return backend.Fetch(
            connectionId,
            statementId,
            maxRows,
            startRow,
            bookmark,
            bookmarkOffset,
            maxBytes);
    }

    public static OperationResponse SetPos(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        SetPosRequest request)
    {
        return backend.SetPos(connectionId, statementId, request);
    }

    public static OperationResponse MoreResults(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        uint maxRows)
    {
        return backend.MoreResults(connectionId, statementId, maxRows);
    }

    public static OperationResponse GetTables(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? table,
        string? tableType,
        uint maxRows)
    {
        return backend.GetTables(
            connectionId,
            statementId,
            catalog,
            schema,
            table,
            tableType,
            maxRows);
    }

    public static OperationResponse GetColumns(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? table,
        string? column,
        uint maxRows)
    {
        return backend.GetColumns(
            connectionId,
            statementId,
            catalog,
            schema,
            table,
            column,
            maxRows);
    }

    public static OperationResponse GetPrimaryKeys(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        uint maxRows)
    {
        return backend.GetPrimaryKeys(
            connectionId,
            statementId,
            catalog,
            schema,
            table,
            maxRows);
    }

    public static OperationResponse GetStatistics(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        ushort unique,
        ushort reserved,
        uint maxRows)
    {
        return backend.GetStatistics(
            connectionId,
            statementId,
            catalog,
            schema,
            table,
            unique,
            reserved,
            maxRows);
    }

    public static OperationResponse GetSpecialColumns(
        ISidecarBackend backend,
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
        return backend.GetSpecialColumns(
            connectionId,
            statementId,
            catalog,
            schema,
            table,
            identifierType,
            scope,
            nullable,
            maxRows);
    }

    public static OperationResponse GetProcedures(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? proc,
        uint maxRows)
    {
        return backend.GetProcedures(
            connectionId,
            statementId,
            catalog,
            schema,
            proc,
            maxRows);
    }

    public static OperationResponse GetTablePrivileges(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? table,
        uint maxRows)
    {
        return backend.GetTablePrivileges(
            connectionId,
            statementId,
            catalog,
            schema,
            table,
            maxRows);
    }

    public static OperationResponse GetColumnPrivileges(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        string? column,
        uint maxRows)
    {
        return backend.GetColumnPrivileges(
            connectionId,
            statementId,
            catalog,
            schema,
            table,
            column,
            maxRows);
    }

    public static OperationResponse GetProcedureColumns(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? proc,
        string? column,
        uint maxRows)
    {
        return backend.GetProcedureColumns(
            connectionId,
            statementId,
            catalog,
            schema,
            proc,
            column,
            maxRows);
    }

    public static OperationResponse GetForeignKeys(
        ISidecarBackend backend,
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
        return backend.GetForeignKeys(
            connectionId,
            statementId,
            pkCatalog,
            pkSchema,
            pkTable,
            fkCatalog,
            fkSchema,
            fkTable,
            maxRows);
    }

    public static OperationResponse FreeStmt(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId)
    {
        return backend.FreeStmt(connectionId, statementId);
    }

    public static OperationResponse FreeCursor(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId)
    {
        return backend.FreeCursor(connectionId, statementId);
    }

    public static AttributeResponse SetAttribute(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        int attribute,
        ulong? integer)
    {
        return backend.SetAttribute(connectionId, statementId, attribute, integer);
    }

    public static AttributeResponse GetAttribute(
        ISidecarBackend backend,
        ulong connectionId,
        ulong statementId,
        int attribute)
    {
        return backend.GetAttribute(connectionId, statementId, attribute);
    }
}
