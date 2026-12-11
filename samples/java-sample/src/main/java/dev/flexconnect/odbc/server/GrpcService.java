package dev.flexconnect.odbc.server;

import dev.flexconnect.odbc.proto.CancelResponse;
import dev.flexconnect.odbc.proto.Request;
import dev.flexconnect.odbc.proto.Response;
import dev.flexconnect.odbc.proto.SidecarGrpc;
import dev.flexconnect.odbc.server.GrpcServer.SessionRegistry;
import dev.flexconnect.odbc.server.GrpcSession.CallOutcome;
import dev.flexconnect.odbc.server.GrpcSession.CallRegistration;
import dev.flexconnect.odbc.server.GrpcSession.SessionSlot;
import dev.flexconnect.odbc.view.ResponseFactory;
import io.grpc.Context;
import io.grpc.Contexts;
import io.grpc.Metadata;
import io.grpc.ServerCall;
import io.grpc.ServerCallHandler;
import io.grpc.ServerInterceptor;
import io.grpc.Status;
import io.grpc.StatusRuntimeException;
import io.grpc.stub.StreamObserver;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionException;
import java.util.concurrent.ExecutorService;

/** The generated {@code Sidecar} implementation: auth, cancel, and dispatch. */
public final class GrpcService extends SidecarGrpc.SidecarImplBase {
    /** The session slot the interceptor attaches to the current call. */
    static final Context.Key<SessionSlot> SLOT =
        Context.key("flex-sidecar-session");

    private final ExecutorService handlerExecutor;

    public GrpcService(ExecutorService handlerExecutor) {
        this.handlerExecutor = handlerExecutor;
    }

    @Override
    public void call(Request request, StreamObserver<Response> responseObserver) {
        SessionSlot slot = SLOT.get();
        if (slot == null) {
            responseObserver.onError(closed());
            return;
        }
        try {
            Response response = dispatch(slot, request);
            responseObserver.onNext(response);
            responseObserver.onCompleted();
        } catch (StatusRuntimeException ex) {
            responseObserver.onError(ex);
        } catch (RuntimeException ex) {
            responseObserver.onError(
                Status.INTERNAL.withDescription("sidecar handler panicked").asRuntimeException());
        }
    }

    private Response dispatch(SessionSlot slot, Request request) {
        if (slot.isClosed()) {
            throw closed();
        }
        if (request.getBodyCase() == Request.BodyCase.CANCEL) {
            return cancel(slot, request);
        }

        long requestId = request.getRequestId();
        boolean isHello = request.getBodyCase() == Request.BodyCase.HELLO;
        ReplyShape shape = shape(request);

        CallRegistration call = slot.beginCall(requestId);
        if (call == null) {
            throw failedPrecondition("the request id is already in flight");
        }
        try (call) {
            slot.touch();
            CompletableFuture<Void> rpcCancelled = new CompletableFuture<>();
            Context context = Context.current();
            Context.CancellationListener listener = cancelled -> {
                if (cancelled.isCancelled()) {
                    rpcCancelled.complete(null);
                }
            };
            context.addListener(listener, Runnable::run);
            CompletableFuture<CallOutcome> handler =
                CompletableFuture.supplyAsync(() -> slot.runCall(request), handlerExecutor);
            try {
                CompletableFuture.anyOf(handler, call.cancelled(), rpcCancelled).join();
            } catch (CompletionException ex) {
                throw new StatusRuntimeException(
                    Status.INTERNAL.withDescription("sidecar handler panicked"));
            } finally {
                context.removeListener(listener);
            }
            slot.touch();

            if (call.cancelled().isDone()) {
                return cancelledResponse(requestId, shape);
            }
            if (!handler.isDone()) {
                throw new StatusRuntimeException(
                    Status.CANCELLED.withDescription("the call was cancelled"));
            }

            CallOutcome outcome = handler.join();
            switch (outcome.kind()) {
                case REPLY:
                    Response response = outcome.reply().response();
                    if (isHello && response.hasHello()) {
                        response = response.toBuilder()
                            .setHello(response.getHello().toBuilder()
                                .setSupportsCancel(true))
                            .build();
                    }
                    return response;
                case CLOSED:
                    throw closed();
                default:
                    throw new StatusRuntimeException(
                        Status.INTERNAL.withDescription("sidecar handler panicked"));
            }
        }
    }

    private static Response cancel(SessionSlot slot, Request request) {
        long target = request.getCancel().getTargetRequestId();
        boolean cancelled = slot.cancel(target);
        CancelResponse body = CancelResponse.newBuilder()
            .setTargetRequestId(target)
            .setAccepted(true)
            .setSuccess(cancelled)
            .setSqlState(cancelled ? "" : "HY008")
            .setErrorMessage(cancelled
                ? ""
                : "the operation completed before the cancel arrived")
            .build();
        return Response.newBuilder()
            .setProtocolVersion(ResponseFactory.PROTOCOL_VERSION)
            .setRequestId(request.getRequestId())
            .setCancel(body)
            .build();
    }

    private static Response cancelledResponse(long requestId, ReplyShape shape) {
        switch (shape) {
            case GET_INFO:
                return ResponseFactory.getInfo(
                    requestId,
                    ResponseFactory.infoFailure("HY008", "the operation was cancelled"));
            case DESCRIBE_PARAM:
                return ResponseFactory.describeParam(
                    requestId,
                    ResponseFactory.describeParamFailure(
                        "HY008", "the operation was cancelled"));
            case ATTRIBUTE:
                return ResponseFactory.attribute(
                    requestId,
                    ResponseFactory.attributeFailure(
                        "HY008", "the operation was cancelled"));
            default:
                return ResponseFactory.response(
                    requestId,
                    ResponseFactory.failure("HY008", "the operation was cancelled"));
        }
    }

    private static ReplyShape shape(Request request) {
        switch (request.getBodyCase()) {
            case GET_INFO:
                return ReplyShape.GET_INFO;
            case DESCRIBE_PARAM:
                return ReplyShape.DESCRIBE_PARAM;
            case SET_ATTRIBUTE:
            case GET_ATTRIBUTE:
                return ReplyShape.ATTRIBUTE;
            default:
                return ReplyShape.OPERATION;
        }
    }

    private static StatusRuntimeException closed() {
        return failedPrecondition("the sidecar session is closed");
    }

    private static StatusRuntimeException failedPrecondition(String message) {
        return Status.FAILED_PRECONDITION.withDescription(message).asRuntimeException();
    }

    private enum ReplyShape {
        OPERATION,
        GET_INFO,
        DESCRIBE_PARAM,
        ATTRIBUTE,
    }

    /** Authenticates and attaches the channel's session before dispatch. */
    public static final class SidecarInterceptor implements ServerInterceptor {
        private static final Metadata.Key<String> AUTHORIZATION =
            Metadata.Key.of("authorization", Metadata.ASCII_STRING_MARSHALLER);

        private final GrpcConfig.AuthToken token;
        private final SessionRegistry registry;

        public SidecarInterceptor(GrpcConfig.AuthToken token, SessionRegistry registry) {
            this.token = token;
            this.registry = registry;
        }

        @Override
        public <ReqT, RespT> ServerCall.Listener<ReqT> interceptCall(
                ServerCall<ReqT, RespT> call,
                Metadata headers,
                ServerCallHandler<ReqT, RespT> next) {
            if (token != null && !authorized(headers)) {
                call.close(Status.UNAUTHENTICATED.withDescription(
                    "missing or invalid authorization token"), new Metadata());
                return new ServerCall.Listener<ReqT>() {
                };
            }
            String id = call.getAttributes().get(GrpcServer.SESSION_ID);
            SessionSlot slot = id == null ? null : registry.get(id);
            if (slot == null) {
                call.close(Status.FAILED_PRECONDITION.withDescription(
                    "the sidecar session is closed"), new Metadata());
                return new ServerCall.Listener<ReqT>() {
                };
            }
            Context context = Context.current().withValue(SLOT, slot);
            return Contexts.interceptCall(context, call, headers, next);
        }

        private boolean authorized(Metadata headers) {
            Iterable<String> values = headers.getAll(AUTHORIZATION);
            if (values == null) {
                return false;
            }
            for (String value : values) {
                if (token.authorizes(value)) {
                    return true;
                }
            }
            return false;
        }
    }
}
