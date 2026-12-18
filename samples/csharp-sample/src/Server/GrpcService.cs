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

        using CallRegistration call = slot.BeginCall(requestId)
            ?? throw new RpcException(new Status(
                StatusCode.FailedPrecondition,
                "the request id is already in flight"));
        slot.Touch();

        var rpcCancelled = new TaskCompletionSource<bool>(
            TaskCreationOptions.RunContinuationsAsynchronously);
        using CancellationTokenRegistration _ = rpcCancellation.Register(
            () => rpcCancelled.TrySetResult(true));

        Task<CallOutcome> handlerTask = Task.Run(() => slot.RunCall(request, call.Token));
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
        bool cancelled = slot.Cancel(target);
        var body = new CancelResponse
        {
            TargetRequestId = target,
            Accepted = true,
            Success = cancelled,
            SqlState = cancelled ? string.Empty : "HY008",
            ErrorMessage = cancelled
                ? string.Empty
                : "the operation completed before the cancel arrived",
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
        Response response;
        switch (shape)
        {
            case ReplyShape.GetInfo:
                response = ResponseFactory.GetInfo(
                    requestId,
                    ResponseFactory.InfoFailure(
                        "HY008",
                        "the operation was cancelled"));
                break;
            case ReplyShape.DescribeParam:
                response = ResponseFactory.DescribeParam(
                    requestId,
                    ResponseFactory.DescribeParamFailure(
                        "HY008",
                        "the operation was cancelled"));
                break;
            case ReplyShape.Attribute:
                response = ResponseFactory.Attribute(
                    requestId,
                    ResponseFactory.AttributeFailure(
                        "HY008",
                        "the operation was cancelled"));
                break;
            case ReplyShape.RefreshAuth:
                response = ResponseFactory.RefreshAuth(
                    requestId,
                    ResponseFactory.RefreshAuthFailure(
                        "HY008",
                        "the operation was cancelled"));
                break;
            case ReplyShape.Enumerate:
                response = ResponseFactory.Enumerate(
                    requestId,
                    ResponseFactory.EnumerateFailure(
                        "HY008",
                        "the operation was cancelled"));
                break;
            default:
                response = ResponseFactory.Operation(
                    requestId,
                    ResponseFactory.Failure(
                        "HY008",
                        "the operation was cancelled"));
                break;
        }
        return response;
    }

    private static Response DeniedResponse(ulong requestId, ReplyShape shape)
    {
        return shape switch
        {
            ReplyShape.GetInfo => ResponseFactory.GetInfo(
                requestId,
                ResponseFactory.InfoFailure("42000", DeniedMessage)),
            ReplyShape.DescribeParam => ResponseFactory.DescribeParam(
                requestId,
                ResponseFactory.DescribeParamFailure("42000", DeniedMessage)),
            ReplyShape.Attribute => ResponseFactory.Attribute(
                requestId,
                ResponseFactory.AttributeFailure("42000", DeniedMessage)),
            ReplyShape.RefreshAuth => ResponseFactory.RefreshAuth(
                requestId,
                ResponseFactory.RefreshAuthFailure("42000", DeniedMessage)),
            ReplyShape.Enumerate => ResponseFactory.Enumerate(
                requestId,
                ResponseFactory.EnumerateFailure("42000", DeniedMessage)),
            _ => ResponseFactory.Operation(
                requestId,
                ResponseFactory.Failure("42000", DeniedMessage)),
        };
    }

    /// <summary>The frozen entry name when the request is governed.</summary>
    private static string? GovernedOperation(Request request)
    {
        return request.BodyCase switch
        {
            Request.BodyOneofCase.Connect => "connect",
            Request.BodyOneofCase.Prepare => "prepare",
            Request.BodyOneofCase.Execute => "execute",
            Request.BodyOneofCase.ExecDirect => "exec_direct",
            Request.BodyOneofCase.Fetch => "fetch",
            Request.BodyOneofCase.GetInfo => "get_info",
            Request.BodyOneofCase.GetTables => "get_tables",
            Request.BodyOneofCase.GetColumns => "get_columns",
            Request.BodyOneofCase.GetPrimaryKeys => "get_primary_keys",
            Request.BodyOneofCase.GetForeignKeys => "get_foreign_keys",
            Request.BodyOneofCase.GetStatistics => "get_statistics",
            Request.BodyOneofCase.GetProcedures => "get_procedures",
            Request.BodyOneofCase.GetProcedureColumns => "get_procedure_columns",
            Request.BodyOneofCase.GetTablePrivileges => "get_table_privileges",
            Request.BodyOneofCase.GetColumnPrivileges => "get_column_privileges",
            Request.BodyOneofCase.GetSpecialColumns => "get_special_columns",
            Request.BodyOneofCase.DescribeParam => "describe_param",
            Request.BodyOneofCase.SetAttribute => "set_attribute",
            Request.BodyOneofCase.GetAttribute => "get_attribute",
            Request.BodyOneofCase.RefreshAuth => "refresh_auth",
            Request.BodyOneofCase.SetPos => "set_pos",
            Request.BodyOneofCase.MoreResults => "more_results",
            Request.BodyOneofCase.Enumerate => "enumerate",
            _ => null,
        };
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
            case Request.BodyOneofCase.GetInfo:
                connectionId = Id(request.GetInfo.ConnectionId);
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
        RefreshAuth,
        Enumerate,
    }
}
