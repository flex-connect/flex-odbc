using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Backend;
using FlexOdbc.Sidecar.CSharp.Model;
using FlexOdbc.Sidecar.CSharp.View;

namespace FlexOdbc.Sidecar.CSharp.Controller;

/// <summary>Routes one request envelope to the backend.</summary>
internal static class RequestRouter
{
    /// <summary>
    /// Route one envelope, installing the call's cancellation check on the
    /// backend so a scanning operation can stop early.
    /// </summary>
    public static RoutingResult Route(
        Request request,
        ISidecarBackend backend,
        ICancelToken? cancel = null)
    {
        backend.SetCancel(cancel ?? NeverCancelToken.Instance);
        if (request.ProtocolVersion != ResponseFactory.ProtocolVersion)
        {
            return new RoutingResult(
                ResponseFactory.Operation(
                    request.RequestId,
                    ResponseFactory.Failure("08001", "unsupported protocol version")),
                Close: true);
        }

        switch (request.BodyCase)
        {
            case Request.BodyOneofCase.Hello:
                return new RoutingResult(
                    ResponseFactory.Hello(
                        request.RequestId,
                        "csharp-sidecar",
                        backend.SupportsStaticCursor,
                        backend.SupportsBookmarks,
                        backend.SupportsSetPos),
                    Close: false);
            case Request.BodyOneofCase.AllocEnv:
                return Operation(
                    request.RequestId,
                    EnvironmentHandler.AllocEnv(backend));
            case Request.BodyOneofCase.FreeEnv:
                return new RoutingResult(
                    ResponseFactory.Operation(
                        request.RequestId,
                        EnvironmentHandler.FreeEnv(backend)),
                    Close: true);
            case Request.BodyOneofCase.SetEnvAttr:
                return Operation(
                    request.RequestId,
                    EnvironmentHandler.SetEnvAttr(
                        backend,
                        request.SetEnvAttr.Attribute,
                        request.SetEnvAttr.Value));
            case Request.BodyOneofCase.AllocConnect:
                return Operation(
                    request.RequestId,
                    ConnectionHandler.AllocConnect(backend));
            case Request.BodyOneofCase.AuthConfig:
                return new RoutingResult(
                    ResponseFactory.AuthConfig(request.RequestId),
                    Close: false);
            case Request.BodyOneofCase.Connect:
                return Operation(
                    request.RequestId,
                    ConnectionHandler.Connect(
                        backend,
                        request.Connect.ConnectionId,
                        request.Connect.ConnectionString,
                        request.Connect.Auth));
            case Request.BodyOneofCase.Disconnect:
                return Operation(
                    request.RequestId,
                    ConnectionHandler.Disconnect(backend, request.Disconnect.ConnectionId));
            case Request.BodyOneofCase.FreeConnect:
                return Operation(
                    request.RequestId,
                    ConnectionHandler.FreeConnect(backend, request.FreeConnect.ConnectionId));
            // The starter advertises no browse capability and refuses an
            // unexpected browse request.
            case Request.BodyOneofCase.BrowseConnect:
                return new RoutingResult(
                    ResponseFactory.BrowseConnect(
                        request.RequestId,
                        ResponseFactory.BrowseConnectRefusal()),
                    Close: false);
            case Request.BodyOneofCase.RefreshAuth:
                return new RoutingResult(
                    ResponseFactory.RefreshAuth(
                        request.RequestId,
                        ConnectionHandler.RefreshAuth(
                            backend,
                            request.RefreshAuth.ConnectionId,
                            request.RefreshAuth.Auth)),
                    Close: false);
            case Request.BodyOneofCase.GetInfo:
                return new RoutingResult(
                    ResponseFactory.GetInfo(
                        request.RequestId,
                        ConnectionHandler.GetInfo(
                            backend,
                            request.GetInfo.ConnectionId,
                            request.GetInfo.InfoType)),
                    Close: false);
            // The CSV fixture has no databases or schemas, so this starter
            // advertises no enumeration and refuses an unexpected probe.
            case Request.BodyOneofCase.Enumerate:
                return Operation(
                    request.RequestId,
                    ResponseFactory.Failure("HYC00", "enumeration is not supported"));
            // Transaction forwarding is not implemented in this starter.
            case Request.BodyOneofCase.EndTran:
                return Operation(
                    request.RequestId,
                    ResponseFactory.Failure("HYC00", "transactions are not supported"));
            case Request.BodyOneofCase.GetTypeInfo:
                return Operation(
                    request.RequestId,
                    ResponseFactory.Failure(
                        "HYC00", "the sidecar does not support get_type_info"));
            case Request.BodyOneofCase.Bulk:
                return Operation(
                    request.RequestId,
                    ResponseFactory.Failure(
                        "HYC00", "the sidecar does not support bulk"));
            case Request.BodyOneofCase.GetTables:
                return Operation(
                    request.RequestId,
                    StatementHandler.GetTables(
                        backend,
                        request.GetTables.ConnectionId,
                        request.GetTables.StatementId,
                        request.GetTables.HasCatalog ? request.GetTables.Catalog : null,
                        request.GetTables.HasSchema ? request.GetTables.Schema : null,
                        request.GetTables.HasTable ? request.GetTables.Table : null,
                        request.GetTables.HasTableType ? request.GetTables.TableType : null,
                        request.GetTables.MaxRows));
            case Request.BodyOneofCase.GetColumns:
                return Operation(
                    request.RequestId,
                    StatementHandler.GetColumns(
                        backend,
                        request.GetColumns.ConnectionId,
                        request.GetColumns.StatementId,
                        request.GetColumns.HasCatalog ? request.GetColumns.Catalog : null,
                        request.GetColumns.HasSchema ? request.GetColumns.Schema : null,
                        request.GetColumns.HasTable ? request.GetColumns.Table : null,
                        request.GetColumns.HasColumn ? request.GetColumns.Column : null,
                        request.GetColumns.MaxRows));
            case Request.BodyOneofCase.GetPrimaryKeys:
                return Operation(
                    request.RequestId,
                    StatementHandler.GetPrimaryKeys(
                        backend,
                        request.GetPrimaryKeys.ConnectionId,
                        request.GetPrimaryKeys.StatementId,
                        request.GetPrimaryKeys.HasCatalog ? request.GetPrimaryKeys.Catalog : null,
                        request.GetPrimaryKeys.HasSchema ? request.GetPrimaryKeys.Schema : null,
                        request.GetPrimaryKeys.Table,
                        request.GetPrimaryKeys.MaxRows));
            case Request.BodyOneofCase.GetStatistics:
                return Operation(
                    request.RequestId,
                    StatementHandler.GetStatistics(
                        backend,
                        request.GetStatistics.ConnectionId,
                        request.GetStatistics.StatementId,
                        request.GetStatistics.HasCatalog ? request.GetStatistics.Catalog : null,
                        request.GetStatistics.HasSchema ? request.GetStatistics.Schema : null,
                        request.GetStatistics.Table,
                        (ushort)request.GetStatistics.Unique,
                        (ushort)request.GetStatistics.ReservedOption,
                        request.GetStatistics.MaxRows));
            case Request.BodyOneofCase.GetSpecialColumns:
                return Operation(
                    request.RequestId,
                    StatementHandler.GetSpecialColumns(
                        backend,
                        request.GetSpecialColumns.ConnectionId,
                        request.GetSpecialColumns.StatementId,
                        request.GetSpecialColumns.HasCatalog
                            ? request.GetSpecialColumns.Catalog
                            : null,
                        request.GetSpecialColumns.HasSchema
                            ? request.GetSpecialColumns.Schema
                            : null,
                        request.GetSpecialColumns.Table,
                        (ushort)request.GetSpecialColumns.IdentifierType,
                        (ushort)request.GetSpecialColumns.Scope,
                        (ushort)request.GetSpecialColumns.Nullable,
                        request.GetSpecialColumns.MaxRows));
            case Request.BodyOneofCase.GetProcedures:
                return Operation(
                    request.RequestId,
                    StatementHandler.GetProcedures(
                        backend,
                        request.GetProcedures.ConnectionId,
                        request.GetProcedures.StatementId,
                        request.GetProcedures.HasCatalog ? request.GetProcedures.Catalog : null,
                        request.GetProcedures.HasSchema ? request.GetProcedures.Schema : null,
                        request.GetProcedures.HasProc ? request.GetProcedures.Proc : null,
                        request.GetProcedures.MaxRows));
            case Request.BodyOneofCase.GetTablePrivileges:
                return Operation(
                    request.RequestId,
                    StatementHandler.GetTablePrivileges(
                        backend,
                        request.GetTablePrivileges.ConnectionId,
                        request.GetTablePrivileges.StatementId,
                        request.GetTablePrivileges.HasCatalog ? request.GetTablePrivileges.Catalog : null,
                        request.GetTablePrivileges.HasSchema ? request.GetTablePrivileges.Schema : null,
                        request.GetTablePrivileges.HasTable ? request.GetTablePrivileges.Table : null,
                        request.GetTablePrivileges.MaxRows));
            case Request.BodyOneofCase.GetColumnPrivileges:
                return Operation(
                    request.RequestId,
                    StatementHandler.GetColumnPrivileges(
                        backend,
                        request.GetColumnPrivileges.ConnectionId,
                        request.GetColumnPrivileges.StatementId,
                        request.GetColumnPrivileges.HasCatalog ? request.GetColumnPrivileges.Catalog : null,
                        request.GetColumnPrivileges.HasSchema ? request.GetColumnPrivileges.Schema : null,
                        request.GetColumnPrivileges.Table,
                        request.GetColumnPrivileges.HasColumn ? request.GetColumnPrivileges.Column : null,
                        request.GetColumnPrivileges.MaxRows));
            case Request.BodyOneofCase.GetProcedureColumns:
                return Operation(
                    request.RequestId,
                    StatementHandler.GetProcedureColumns(
                        backend,
                        request.GetProcedureColumns.ConnectionId,
                        request.GetProcedureColumns.StatementId,
                        request.GetProcedureColumns.HasCatalog ? request.GetProcedureColumns.Catalog : null,
                        request.GetProcedureColumns.HasSchema ? request.GetProcedureColumns.Schema : null,
                        request.GetProcedureColumns.HasProc ? request.GetProcedureColumns.Proc : null,
                        request.GetProcedureColumns.HasColumn ? request.GetProcedureColumns.Column : null,
                        request.GetProcedureColumns.MaxRows));
            case Request.BodyOneofCase.GetForeignKeys:
                return Operation(
                    request.RequestId,
                    StatementHandler.GetForeignKeys(
                        backend,
                        request.GetForeignKeys.ConnectionId,
                        request.GetForeignKeys.StatementId,
                        request.GetForeignKeys.HasPkCatalog ? request.GetForeignKeys.PkCatalog : null,
                        request.GetForeignKeys.HasPkSchema ? request.GetForeignKeys.PkSchema : null,
                        request.GetForeignKeys.HasPkTable ? request.GetForeignKeys.PkTable : null,
                        request.GetForeignKeys.HasFkCatalog ? request.GetForeignKeys.FkCatalog : null,
                        request.GetForeignKeys.HasFkSchema ? request.GetForeignKeys.FkSchema : null,
                        request.GetForeignKeys.HasFkTable ? request.GetForeignKeys.FkTable : null,
                        request.GetForeignKeys.MaxRows));
            case Request.BodyOneofCase.FreeStmt:
                return Operation(
                    request.RequestId,
                    StatementHandler.FreeStmt(
                        backend,
                        request.FreeStmt.ConnectionId,
                        request.FreeStmt.StatementId));
            case Request.BodyOneofCase.FreeCursor:
                return Operation(
                    request.RequestId,
                    StatementHandler.FreeCursor(
                        backend,
                        request.FreeCursor.ConnectionId,
                        request.FreeCursor.StatementId));
            case Request.BodyOneofCase.ExecDirect:
                return Operation(
                    request.RequestId,
                    StatementHandler.ExecDirect(
                        backend,
                        request.ExecDirect.ConnectionId,
                        request.ExecDirect.StatementId,
                        request.ExecDirect.Query,
                        request.ExecDirect.MaxRows,
                        request.ExecDirect.Parameters,
                        request.ExecDirect.StaticCursor,
                        request.ExecDirect.RowLimit,
                        request.ExecDirect.MaxBytes));
            case Request.BodyOneofCase.Fetch:
                return Operation(
                    request.RequestId,
                    StatementHandler.Fetch(
                        backend,
                        request.Fetch.ConnectionId,
                        request.Fetch.StatementId,
                        request.Fetch.MaxRows,
                        request.Fetch.StartRow,
                        request.Fetch.Bookmark,
                        request.Fetch.BookmarkOffset,
                        request.Fetch.MaxBytes));
            case Request.BodyOneofCase.SetPos:
                return Operation(
                    request.RequestId,
                    StatementHandler.SetPos(
                        backend,
                        request.SetPos.ConnectionId,
                        request.SetPos.StatementId,
                        request.SetPos));
            case Request.BodyOneofCase.MoreResults:
                return Operation(
                    request.RequestId,
                    StatementHandler.MoreResults(
                        backend,
                        request.MoreResults.ConnectionId,
                        request.MoreResults.StatementId,
                        request.MoreResults.MaxRows));
            case Request.BodyOneofCase.Prepare:
                return Operation(
                    request.RequestId,
                    StatementHandler.Prepare(
                        backend,
                        request.Prepare.ConnectionId,
                        request.Prepare.StatementId,
                        request.Prepare.Query));
            case Request.BodyOneofCase.Execute:
                return Operation(
                    request.RequestId,
                    StatementHandler.Execute(
                        backend,
                        request.Execute.ConnectionId,
                        request.Execute.StatementId,
                        request.Execute.MaxRows,
                        request.Execute.Parameters,
                        request.Execute.StaticCursor,
                        request.Execute.RowLimit));
            case Request.BodyOneofCase.DescribeParam:
                return new RoutingResult(
                    ResponseFactory.DescribeParam(
                        request.RequestId,
                        StatementHandler.DescribeParam(
                            backend,
                            request.DescribeParam.ConnectionId,
                            request.DescribeParam.StatementId,
                            request.DescribeParam.ParameterNumber)),
                    Close: false);
            case Request.BodyOneofCase.SetAttribute:
            {
                SetAttributeRequest set = request.SetAttribute;
                AttributeResponse reply;
                if (set.Scope == AttributeScope.Statement)
                {
                    reply = StatementHandler.SetAttribute(
                        backend,
                        set.ConnectionId,
                        set.StatementId,
                        set.Attribute,
                        set.ValueCase == SetAttributeRequest.ValueOneofCase.Integer
                            ? set.Integer
                            : null);
                }
                else if (set.Scope == AttributeScope.Connection)
                {
                    reply = ConnectionHandler.SetAttribute(
                        backend,
                        set.ConnectionId,
                        set.Attribute,
                        set.ValueCase == SetAttributeRequest.ValueOneofCase.Integer
                            ? set.Integer
                            : null,
                        set.ValueCase == SetAttributeRequest.ValueOneofCase.Text
                            ? set.Text
                            : null);
                }
                else
                {
                    reply = ResponseFactory.AttributeFailure(
                        "HY092",
                        "unsupported attribute scope");
                }
                return new RoutingResult(
                    ResponseFactory.Attribute(request.RequestId, reply),
                    Close: false);
            }
            case Request.BodyOneofCase.GetAttribute:
            {
                GetAttributeRequest get = request.GetAttribute;
                AttributeResponse reply;
                if (get.Scope == AttributeScope.Statement)
                {
                    reply = StatementHandler.GetAttribute(
                        backend,
                        get.ConnectionId,
                        get.StatementId,
                        get.Attribute);
                }
                else if (get.Scope == AttributeScope.Connection)
                {
                    reply = ConnectionHandler.GetAttribute(
                        backend,
                        get.ConnectionId,
                        get.Attribute);
                }
                else
                {
                    reply = ResponseFactory.AttributeFailure(
                        "HY092",
                        "unsupported attribute scope");
                }
                return new RoutingResult(
                    ResponseFactory.Attribute(request.RequestId, reply),
                    Close: false);
            }
            case Request.BodyOneofCase.Cancel:
                return new RoutingResult(
                    ResponseFactory.CancelRefusal(
                        request.RequestId,
                        request.Cancel.TargetRequestId),
                    Close: false);
            default:
                return new RoutingResult(
                    ResponseFactory.Operation(
                        request.RequestId,
                        ResponseFactory.Failure("08001", "request had no body")),
                    Close: true);
        }
    }

    private static RoutingResult Operation(ulong requestId, OperationResponse operation)
    {
        return new RoutingResult(
            ResponseFactory.Operation(requestId, operation),
            Close: false);
    }
}
