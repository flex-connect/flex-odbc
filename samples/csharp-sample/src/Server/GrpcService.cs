using System;
using System.Threading;
using System.Threading.Tasks;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.View;
using Grpc.Core;

namespace FlexOdbc.Sidecar.CSharp.Server
{
    /// <summary>The generated <c>Sidecar</c> implementation: auth, cancel, dispatch.</summary>
    internal sealed class GrpcSidecarService : FlexConnect.Odbc.Proto.Sidecar.SidecarBase
    {
        private readonly SessionRegistry registry;
        private readonly AuthToken? token;

        public GrpcSidecarService(SessionRegistry registry, GrpcServerConfig config)
        {
            this.registry = registry;
            token = config.Token;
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

            ulong requestId = request.RequestId;
            bool isHello = request.BodyCase == Request.BodyOneofCase.Hello;
            ReplyShape shape = Shape(request);

            using CallRegistration call = slot.BeginCall(requestId)
                ?? throw new RpcException(new Status(
                    StatusCode.FailedPrecondition,
                    "the request id is already in flight"));
            slot.Touch();

            var rpcCancelled = new TaskCompletionSource<bool>(
                TaskCreationOptions.RunContinuationsAsynchronously);
            using CancellationTokenRegistration _ = rpcCancellation.Register(
                () => rpcCancelled.TrySetResult(true));

            Task<CallOutcome> handlerTask = Task.Run(() => slot.RunCall(request));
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
                _ => ReplyShape.Operation,
            };
        }

        private enum ReplyShape
        {
            Operation,
            GetInfo,
            DescribeParam,
        }
    }
}
