using System;
using System.Threading;
using System.Threading.Tasks;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.View;
using Grpc.Core;

namespace FlexOdbc.Sidecar.CSharp.Server;

/// <summary>The generated <c>Sidecar</c> implementation: auth, cancel, dispatch.</summary>
internal sealed class GrpcSidecarService : FlexConnect.Odbc.Proto.Sidecar.SidecarBase
{
    private readonly SessionRegistry registry;
    private readonly AuthToken? token;
    private readonly AuthMethod method;
    private readonly string principal;
    private readonly IAuthorizationPolicy? policy;

    private const string DeniedMessage =
        "Request denied by the server authorization policy";

    public GrpcSidecarService(SessionRegistry registry, GrpcServerConfig config)
    {
        this.registry = registry;
        token = config.Token;
        principal = config.Principal;
        policy = config.Policy;
        bool hasToken = config.Token is not null;
        bool hasClientCa = config.Tls.ClientCaPem is not null;
        method = hasToken && hasClientCa
            ? AuthMethod.BearerTokenAndMutualTls
            : hasToken
                ? AuthMethod.BearerToken
                : AuthMethod.MutualTls;
    }

    public override async Task<Response> Call(Request request, ServerCallContext context)
    {
        Authorize(context);
        SessionSlot? slot = registry.Get(context.GetHttpContext().Connection.Id);
        if (slot is null)
        {
            throw new RpcException(new Status(
                StatusCode.FailedPrecondition,
                "the sidecar session is closed"));
        }
        return await Dispatch(slot, request, context.CancellationToken)
            .ConfigureAwait(false);
    }

    private void Authorize(ServerCallContext context)
    {
        if (token is null)
        {
            return;
        }
        foreach (Metadata.Entry entry in context.RequestHeaders)
        {
            if (string.Equals(entry.Key, "authorization", StringComparison.Ordinal)
                && token.Authorizes(entry.Value))
            {
                return;
            }
        }
        throw new RpcException(new Status(
            StatusCode.Unauthenticated,
            "missing or invalid authorization token"));
    }

    private async Task<Response> Dispatch(
        SessionSlot slot,
        Request request,
        CancellationToken rpcCancellation)
    {
        if (slot.IsClosed)
        {
            throw Closed();
        }

        if (request.BodyCase == Request.BodyOneofCase.Cancel)
        {
            return Cancel(slot, request);
        }

        if (policy is not null && request.BodyCase == Request.BodyOneofCase.None)
        {
            throw new RpcException(new Status(
                StatusCode.InvalidArgument,
                "the request carries no operation"));
        }

        ulong requestId = request.RequestId;
        bool isHello = request.BodyCase == Request.BodyOneofCase.Hello;
        bool isData = request.BodyCase is not (
            Request.BodyOneofCase.Hello
            or Request.BodyOneofCase.FreeStmt
            or Request.BodyOneofCase.Disconnect
            or Request.BodyOneofCase.FreeConnect
            or Request.BodyOneofCase.FreeEnv);
        ReplyShape shape = Shape(request);

        string? operation = GovernedOperation(request);
        if (operation is not null && policy is not null)
        {
            RequestContext context = BuildContext(request, operation);
            Decision decision;
            try
            {
                decision = policy.Decide(context);
            }
            catch (Exception)
            {
                decision = Decision.Deny("policy panicked");
            }
            Console.Error.WriteLine(AuditFormatter.FormatAuditLine(decision, context));
            if (!decision.Allowed)
            {
                return DeniedResponse(requestId, shape);
            }
        }

        BeginCallResult begin = slot.BeginCall(requestId, isData);
        if (begin.Status == BeginCallStatus.DuplicateId)
        {
            throw new RpcException(new Status(
                StatusCode.FailedPrecondition,
                "the request id is already in flight"));
        }
        if (begin.Status == BeginCallStatus.Busy)
        {
            return ErrorResponse(
                requestId,
                shape,
                "HY010",
                "another data request is already in flight");
        }
        CallRegistration call = begin.Registration!;
        slot.Touch();

        var rpcCancelled = new TaskCompletionSource<bool>(
            TaskCreationOptions.RunContinuationsAsynchronously);
        using CancellationTokenRegistration _ = rpcCancellation.Register(
            () => rpcCancelled.TrySetResult(true));

        Task<CallOutcome> handlerTask;
        try
        {
            handlerTask = Task.Run(() =>
            {
                try
                {
                    return slot.RunCall(request, call.Token);
                }
                finally
                {
                    call.Release();
                }
            });
        }
        catch
        {
            call.Release();
            throw;
        }
        await Task.WhenAny(handlerTask, call.Cancelled, rpcCancelled.Task)
            .ConfigureAwait(false);
        slot.Touch();

        if (call.Cancelled.IsCompleted)
        {
            return CancelledResponse(requestId, shape);
        }
        if (!handlerTask.IsCompleted)
        {
            throw new RpcException(new Status(
                StatusCode.Cancelled,
                "the call was cancelled"));
        }

        CallOutcome outcome = await handlerTask.ConfigureAwait(false);
        switch (outcome.Kind)
        {
            case CallOutcomeKind.Reply:
                Response response = outcome.Reply!.Response;
                if (isHello && response.Hello is not null)
                {
                    response.Hello.SupportsCancel = true;
                }
                return response;
            case CallOutcomeKind.Closed:
                throw Closed();
            default:
                throw new RpcException(new Status(
                    StatusCode.Internal,
                    "sidecar handler panicked"));
        }
    }

    private static Response Cancel(SessionSlot slot, Request request)
    {
        ulong target = request.Cancel.TargetRequestId;
        _ = slot.Cancel(target);
        var body = new CancelResponse
        {
            TargetRequestId = target,
            Accepted = true,
            Success = true,
            SqlState = string.Empty,
            ErrorMessage = string.Empty,
        };
        return new Response
        {
            ProtocolVersion = ResponseFactory.ProtocolVersion,
            RequestId = request.RequestId,
            Cancel = body,
        };
    }

    private static Response CancelledResponse(ulong requestId, ReplyShape shape)
    {
        return ErrorResponse(
            requestId,
            shape,
            "HY008",
            "the operation was cancelled");
    }

    private static Response DeniedResponse(ulong requestId, ReplyShape shape)
    {
        return ErrorResponse(requestId, shape, "42000", DeniedMessage);
    }

    private static Response ErrorResponse(
        ulong requestId,
        ReplyShape shape,
        string sqlState,
        string message)
    {
        return shape switch
        {
            ReplyShape.GetInfo => ResponseFactory.GetInfo(
                requestId,
                ResponseFactory.InfoFailure(sqlState, message)),
            ReplyShape.DescribeParam => ResponseFactory.DescribeParam(
                requestId,
                ResponseFactory.DescribeParamFailure(sqlState, message)),
            ReplyShape.Attribute => ResponseFactory.Attribute(
                requestId,
                ResponseFactory.AttributeFailure(sqlState, message)),
            ReplyShape.AuthConfig => new Response
            {
                ProtocolVersion = ResponseFactory.ProtocolVersion,
                RequestId = requestId,
                AuthConfig = new AuthConfigResponse
                {
                    Success = false,
                    SqlState = sqlState,
                    ErrorMessage = message,
                },
            },
            ReplyShape.BrowseConnect => ResponseFactory.BrowseConnect(
                requestId,
                new BrowseConnectResponse
                {
                    Success = false,
                    SqlState = sqlState,
                    ErrorMessage = message,
                    Complete = false,
                }),
            ReplyShape.RefreshAuth => ResponseFactory.RefreshAuth(
                requestId,
                ResponseFactory.RefreshAuthFailure(sqlState, message)),
            ReplyShape.Enumerate => ResponseFactory.Enumerate(
                requestId,
                ResponseFactory.EnumerateFailure(sqlState, message)),
            _ => ResponseFactory.Operation(
                requestId,
                ResponseFactory.Failure(sqlState, message)),
        };
    }

    /// <summary>The frozen entry name when the request is governed.</summary>
    private static string? GovernedOperation(Request request)
    {
        switch (request.BodyCase)
        {
            case Request.BodyOneofCase.Connect:
                return "connect";
            case Request.BodyOneofCase.Prepare:
                return "prepare";
            case Request.BodyOneofCase.Execute:
                return "execute";
            case Request.BodyOneofCase.ExecDirect:
                return "exec_direct";
            case Request.BodyOneofCase.Fetch:
                return "fetch";
            case Request.BodyOneofCase.GetInfo:
                return "get_info";
            case Request.BodyOneofCase.GetTypeInfo:
                return "get_type_info";
            case Request.BodyOneofCase.GetTables:
                return "get_tables";
            case Request.BodyOneofCase.GetColumns:
                return "get_columns";
            case Request.BodyOneofCase.GetPrimaryKeys:
                return "get_primary_keys";
            case Request.BodyOneofCase.GetForeignKeys:
                return "get_foreign_keys";
            case Request.BodyOneofCase.GetStatistics:
                return "get_statistics";
            case Request.BodyOneofCase.GetProcedures:
                return "get_procedures";
            case Request.BodyOneofCase.GetProcedureColumns:
                return "get_procedure_columns";
            case Request.BodyOneofCase.GetTablePrivileges:
                return "get_table_privileges";
            case Request.BodyOneofCase.GetColumnPrivileges:
                return "get_column_privileges";
            case Request.BodyOneofCase.GetSpecialColumns:
                return "get_special_columns";
            case Request.BodyOneofCase.DescribeParam:
                return "describe_param";
            case Request.BodyOneofCase.SetAttribute:
                return "set_attribute";
            case Request.BodyOneofCase.GetAttribute:
                return "get_attribute";
            case Request.BodyOneofCase.RefreshAuth:
                return "refresh_auth";
            case Request.BodyOneofCase.SetPos:
                return "set_pos";
            case Request.BodyOneofCase.Bulk:
                return "bulk";
            case Request.BodyOneofCase.MoreResults:
                return "more_results";
            case Request.BodyOneofCase.Enumerate:
                return "enumerate";
            case Request.BodyOneofCase.EndTran:
                return "end_tran";
            case Request.BodyOneofCase.BrowseConnect:
                return "browse_connect";
            case Request.BodyOneofCase.Hello:
                return null;
            case Request.BodyOneofCase.AllocEnv:
                return null;
            case Request.BodyOneofCase.FreeEnv:
                return null;
            case Request.BodyOneofCase.SetEnvAttr:
                return null;
            case Request.BodyOneofCase.AllocConnect:
                return null;
            case Request.BodyOneofCase.Disconnect:
                return null;
            case Request.BodyOneofCase.FreeConnect:
                return null;
            case Request.BodyOneofCase.FreeStmt:
                return null;
            case Request.BodyOneofCase.FreeCursor:
                return null;
            case Request.BodyOneofCase.AuthConfig:
                return null;
            case Request.BodyOneofCase.Cancel:
                return null;
            case Request.BodyOneofCase.None:
                return null;
        }
        return null;
    }

    private RequestContext BuildContext(Request request, string operation)
    {
        ulong? connectionId = null;
        ulong? statementId = null;
        string? connectionString = null;
        switch (request.BodyCase)
        {
            case Request.BodyOneofCase.Connect:
                connectionId = Id(request.Connect.ConnectionId);
                connectionString = request.Connect.ConnectionString;
                break;
            case Request.BodyOneofCase.Prepare:
                connectionId = Id(request.Prepare.ConnectionId);
                statementId = Id(request.Prepare.StatementId);
                break;
            case Request.BodyOneofCase.Execute:
                connectionId = Id(request.Execute.ConnectionId);
                statementId = Id(request.Execute.StatementId);
                break;
            case Request.BodyOneofCase.ExecDirect:
                connectionId = Id(request.ExecDirect.ConnectionId);
                statementId = Id(request.ExecDirect.StatementId);
                break;
            case Request.BodyOneofCase.Fetch:
                connectionId = Id(request.Fetch.ConnectionId);
                statementId = Id(request.Fetch.StatementId);
                break;
            case Request.BodyOneofCase.SetPos:
                connectionId = Id(request.SetPos.ConnectionId);
                statementId = Id(request.SetPos.StatementId);
                break;
            case Request.BodyOneofCase.Bulk:
                connectionId = Id(request.Bulk.ConnectionId);
                statementId = Id(request.Bulk.StatementId);
                break;
            case Request.BodyOneofCase.GetInfo:
                connectionId = Id(request.GetInfo.ConnectionId);
                break;
            case Request.BodyOneofCase.GetTypeInfo:
                connectionId = Id(request.GetTypeInfo.ConnectionId);
                statementId = Id(request.GetTypeInfo.StatementId);
                break;
            case Request.BodyOneofCase.GetTables:
                connectionId = Id(request.GetTables.ConnectionId);
                statementId = Id(request.GetTables.StatementId);
                break;
            case Request.BodyOneofCase.GetColumns:
                connectionId = Id(request.GetColumns.ConnectionId);
                statementId = Id(request.GetColumns.StatementId);
                break;
            case Request.BodyOneofCase.GetPrimaryKeys:
                connectionId = Id(request.GetPrimaryKeys.ConnectionId);
                statementId = Id(request.GetPrimaryKeys.StatementId);
                break;
            case Request.BodyOneofCase.GetForeignKeys:
                connectionId = Id(request.GetForeignKeys.ConnectionId);
                statementId = Id(request.GetForeignKeys.StatementId);
                break;
            case Request.BodyOneofCase.GetStatistics:
                connectionId = Id(request.GetStatistics.ConnectionId);
                statementId = Id(request.GetStatistics.StatementId);
                break;
            case Request.BodyOneofCase.GetProcedures:
                connectionId = Id(request.GetProcedures.ConnectionId);
                statementId = Id(request.GetProcedures.StatementId);
                break;
            case Request.BodyOneofCase.GetProcedureColumns:
                connectionId = Id(request.GetProcedureColumns.ConnectionId);
                statementId = Id(request.GetProcedureColumns.StatementId);
                break;
            case Request.BodyOneofCase.GetTablePrivileges:
                connectionId = Id(request.GetTablePrivileges.ConnectionId);
                statementId = Id(request.GetTablePrivileges.StatementId);
                break;
            case Request.BodyOneofCase.GetColumnPrivileges:
                connectionId = Id(request.GetColumnPrivileges.ConnectionId);
                statementId = Id(request.GetColumnPrivileges.StatementId);
                break;
            case Request.BodyOneofCase.GetSpecialColumns:
                connectionId = Id(request.GetSpecialColumns.ConnectionId);
                statementId = Id(request.GetSpecialColumns.StatementId);
                break;
            case Request.BodyOneofCase.DescribeParam:
                connectionId = Id(request.DescribeParam.ConnectionId);
                statementId = Id(request.DescribeParam.StatementId);
                break;
            case Request.BodyOneofCase.SetAttribute:
                connectionId = Id(request.SetAttribute.ConnectionId);
                statementId = Id(request.SetAttribute.StatementId);
                break;
            case Request.BodyOneofCase.GetAttribute:
                connectionId = Id(request.GetAttribute.ConnectionId);
                statementId = Id(request.GetAttribute.StatementId);
                break;
            case Request.BodyOneofCase.RefreshAuth:
                connectionId = Id(request.RefreshAuth.ConnectionId);
                break;
            case Request.BodyOneofCase.MoreResults:
                connectionId = Id(request.MoreResults.ConnectionId);
                statementId = Id(request.MoreResults.StatementId);
                break;
            case Request.BodyOneofCase.Enumerate:
                connectionId = Id(request.Enumerate.ConnectionId);
                break;
            case Request.BodyOneofCase.EndTran:
                connectionId = Id(request.EndTran.ConnectionId);
                break;
            case Request.BodyOneofCase.BrowseConnect:
                connectionId = Id(request.BrowseConnect.ConnectionId);
                connectionString = request.BrowseConnect.InConnectionString;
                break;
        }
        return new RequestContext(
            method,
            principal,
            operation,
            connectionId,
            statementId,
            connectionString);
    }

    private static ulong? Id(ulong value)
    {
        return value == 0 ? null : value;
    }

    private static RpcException Closed()
    {
        return new RpcException(new Status(
            StatusCode.FailedPrecondition,
            "the sidecar session is closed"));
    }

    private static ReplyShape Shape(Request request)
    {
        return request.BodyCase switch
        {
            Request.BodyOneofCase.GetInfo => ReplyShape.GetInfo,
            Request.BodyOneofCase.DescribeParam => ReplyShape.DescribeParam,
            Request.BodyOneofCase.SetAttribute => ReplyShape.Attribute,
            Request.BodyOneofCase.GetAttribute => ReplyShape.Attribute,
            Request.BodyOneofCase.AuthConfig => ReplyShape.AuthConfig,
            Request.BodyOneofCase.BrowseConnect => ReplyShape.BrowseConnect,
            Request.BodyOneofCase.RefreshAuth => ReplyShape.RefreshAuth,
            Request.BodyOneofCase.Enumerate => ReplyShape.Enumerate,
            _ => ReplyShape.Operation,
        };
    }

    private enum ReplyShape
    {
        Operation,
        GetInfo,
        DescribeParam,
        Attribute,
        AuthConfig,
        BrowseConnect,
        RefreshAuth,
        Enumerate,
    }
}
