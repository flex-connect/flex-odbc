package dev.flexconnect.odbc.server;

import dev.flexconnect.odbc.backend.SidecarBackend;
import dev.flexconnect.odbc.controller.RequestRouter;
import dev.flexconnect.odbc.controller.RoutingResult;
import dev.flexconnect.odbc.model.CancelToken;
import dev.flexconnect.odbc.proto.AllocEnvRequest;
import dev.flexconnect.odbc.proto.CancelRequest;
import dev.flexconnect.odbc.proto.FreeEnvRequest;
import dev.flexconnect.odbc.proto.HelloRequest;
import dev.flexconnect.odbc.proto.Request;
import dev.flexconnect.odbc.proto.Response;
import dev.flexconnect.odbc.proto.SidecarGrpc;
import dev.flexconnect.odbc.server.GrpcConfig.AuthToken;
import dev.flexconnect.odbc.server.GrpcConfig.GrpcServerConfig;
import dev.flexconnect.odbc.server.GrpcConfig.TlsIdentity;
import dev.flexconnect.odbc.server.GrpcSession.SessionFactory;
import dev.flexconnect.odbc.server.GrpcSession.SessionHandler;
import dev.flexconnect.odbc.server.GrpcSession.SessionReply;
import dev.flexconnect.odbc.support.TestData;
import dev.flexconnect.odbc.view.ResponseFactory;
import io.grpc.ManagedChannel;
import io.grpc.Metadata;
import io.grpc.netty.shaded.io.grpc.netty.GrpcSslContexts;
import io.grpc.netty.shaded.io.grpc.netty.NettyChannelBuilder;
import io.grpc.netty.shaded.io.netty.handler.ssl.SslContext;
import io.grpc.netty.shaded.io.netty.handler.ssl.SslContextBuilder;
import io.grpc.netty.shaded.io.netty.handler.ssl.SslProvider;
import io.grpc.netty.shaded.io.netty.handler.ssl.util.SelfSignedCertificate;
import io.grpc.netty.shaded.io.netty.util.ReferenceCountUtil;
import io.grpc.stub.MetadataUtils;
import java.io.File;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.function.BooleanSupplier;

import static org.junit.jupiter.api.Assertions.assertTrue;

/** Shared TLS material, a controllable session, and a gRPC client. */
final class GrpcTestSupport {
    static final String TOKEN = "test-token";
    private static final Metadata.Key<String> AUTHORIZATION =
        Metadata.Key.of("authorization", Metadata.ASCII_STRING_MARSHALLER);

    private GrpcTestSupport() {
    }

    static GrpcServerConfig config(TestPki pki, String token) {
        return config(pki, token, null);
    }

    static GrpcServerConfig config(TestPki pki, String token, byte[] clientCaPem) {
        return config(pki, token, clientCaPem, 0L, null, "sidecar");
    }

    static GrpcServerConfig config(TestPki pki, String token, long idleTimeoutMs) {
        return config(pki, token, null, idleTimeoutMs, null, "sidecar");
    }

    static GrpcServerConfig config(
            TestPki pki,
            String token,
            byte[] clientCaPem,
            long idleTimeoutMs,
            AuthorizationPolicy policy,
            String principal) {
        return new GrpcServerConfig(
            new InetSocketAddress("127.0.0.1", 0),
            new TlsIdentity(pki.certPem, pki.keyPem, clientCaPem),
            token == null
                ? null
                : AuthToken.fromFirstLine(token.getBytes(StandardCharsets.UTF_8)),
            idleTimeoutMs,
            policy,
            principal);
    }

    static TestChannel channel(GrpcServer.BoundServer bound, TestPki pki)
            throws Exception {
        return channel(bound, pki, null);
    }

    static TestChannel channel(GrpcServer.BoundServer bound, TestPki pki,
            TestPki client) throws Exception {
        SslContextBuilder clientBuilder = SslContextBuilder.forClient();
        if (client != null) {
            clientBuilder.keyManager(client.certFile, client.keyFile);
        }
        SslContext ssl = GrpcSslContexts.configure(clientBuilder, SslProvider.JDK)
            .trustManager(pki.certFile)
            .build();
        ManagedChannel channel = NettyChannelBuilder
            .forAddress("127.0.0.1", bound.port())
            .sslContext(ssl)
            .overrideAuthority("localhost")
            .build();
        return new TestChannel(channel, ssl);
    }

    /** An h2c channel with no TLS context against the TLS listener. */
    static ManagedChannel plaintextChannel(GrpcServer.BoundServer bound) {
        return NettyChannelBuilder
            .forAddress("127.0.0.1", bound.port())
            .usePlaintext()
            .build();
    }

    static Request hello(long requestId) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setHello(HelloRequest.newBuilder()
                .setMinVersion(1)
                .setMaxVersion(1)
                .setSupportsCancel(true))
            .build();
    }

    static Request allocEnv(long requestId) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setAllocEnv(AllocEnvRequest.newBuilder())
            .build();
    }

    static Request freeEnv(long requestId) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setFreeEnv(FreeEnvRequest.newBuilder())
            .build();
    }

    static Request cancel(long requestId, long target) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setCancel(CancelRequest.newBuilder().setTargetRequestId(target))
            .build();
    }

    static void waitFor(BooleanSupplier condition, String message)
            throws InterruptedException {
        waitFor(condition, message, 2);
    }

    static void waitFor(BooleanSupplier condition, String message, long seconds)
            throws InterruptedException {
        long deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(seconds);
        while (!condition.getAsBoolean() && System.nanoTime() < deadline) {
            Thread.sleep(10);
        }
        assertTrue(condition.getAsBoolean(), message);
    }

    /** A channel and its TLS context, disposed together. */
    static final class TestChannel implements AutoCloseable {
        private final ManagedChannel channel;
        private final SslContext ssl;

        TestChannel(ManagedChannel channel, SslContext ssl) {
            this.channel = channel;
            this.ssl = ssl;
        }

        SidecarGrpc.SidecarBlockingStub stub(String token) {
            SidecarGrpc.SidecarBlockingStub stub =
                SidecarGrpc.newBlockingStub(channel)
                    .withDeadlineAfter(2, TimeUnit.SECONDS);
            if (token == null) {
                return stub;
            }
            Metadata headers = new Metadata();
            headers.put(AUTHORIZATION, "Bearer " + token);
            return stub.withInterceptors(
                MetadataUtils.newAttachHeadersInterceptor(headers));
        }

        @Override
        public void close() {
            channel.shutdownNow();
            try {
                channel.awaitTermination(2, TimeUnit.SECONDS);
            } catch (InterruptedException ex) {
                Thread.currentThread().interrupt();
            }
            ReferenceCountUtil.release(ssl);
        }
    }

    /** Minted TLS material for the loopback listener and client. */
    static final class TestPki implements AutoCloseable {
        private final SelfSignedCertificate certificate;
        final File certFile;
        final File keyFile;
        final byte[] certPem;
        final byte[] keyPem;

        TestPki() throws Exception {
            certificate = new SelfSignedCertificate("localhost");
            certFile = certificate.certificate();
            keyFile = certificate.privateKey();
            certPem = Files.readAllBytes(certFile.toPath());
            keyPem = Files.readAllBytes(keyFile.toPath());
        }

        @Override
        public void close() {
            certificate.delete();
        }
    }

    enum TestMode {
        ECHO,
        BLOCK_OPERATIONS,
        CLOSE_ON_FREE_ENV,
    }

    static final class TestMetrics {
        final AtomicInteger creates = new AtomicInteger();
        final AtomicInteger calls = new AtomicInteger();
        final AtomicInteger closes = new AtomicInteger();
    }

    static final class TestGate {
        private final CountDownLatch started = new CountDownLatch(1);
        private final CountDownLatch open = new CountDownLatch(1);

        void awaitStarted(long timeout, TimeUnit unit) throws InterruptedException {
            assertTrue(started.await(timeout, unit), "the handler did not start");
        }

        void block() {
            started.countDown();
            try {
                open.await();
            } catch (InterruptedException ex) {
                Thread.currentThread().interrupt();
            }
        }

        void release() {
            open.countDown();
        }
    }

    static final class TestSessionFactory implements SessionFactory {
        final TestMetrics metrics = new TestMetrics();
        private final TestMode mode;
        private final TestGate gate;

        TestSessionFactory() {
            this(TestMode.ECHO, null);
        }

        TestSessionFactory(TestMode mode, TestGate gate) {
            this.mode = mode;
            this.gate = gate;
        }

        @Override
        public SessionHandler create() {
            int id = metrics.creates.incrementAndGet();
            return new TestSession(id, metrics, mode, gate);
        }
    }

    /** The sample router over fixture data, counting session cleanup. */
    static final class RouterSessionFactory implements SessionFactory {
        final TestMetrics metrics = new TestMetrics();

        @Override
        public SessionHandler create() {
            metrics.creates.incrementAndGet();
            SidecarBackend backend = TestData.backend();
            return new SessionHandler() {
                @Override
                public SessionReply call(Request request, CancelToken cancel) {
                    RoutingResult result = RequestRouter.route(request, backend, cancel);
                    return new SessionReply(result.response(), result.close());
                }

                @Override
                public void close() {
                    metrics.closes.incrementAndGet();
                    backend.freeEnv();
                }
            };
        }
    }

    private static final class TestSession implements SessionHandler {
        private final int id;
        private final TestMetrics metrics;
        private final TestMode mode;
        private final TestGate gate;

        TestSession(int id, TestMetrics metrics, TestMode mode, TestGate gate) {
            this.id = id;
            this.metrics = metrics;
            this.mode = mode;
            this.gate = gate;
        }

        @Override
        public SessionReply call(Request request, CancelToken cancel) {
            metrics.calls.incrementAndGet();
            if (request.getBodyCase() == Request.BodyCase.HELLO) {
                return new SessionReply(
                    ResponseFactory.hello(
                        request.getRequestId(), "test-session-" + id),
                    false);
            }
            if (request.getBodyCase() == Request.BodyCase.FREE_ENV
                    && mode == TestMode.CLOSE_ON_FREE_ENV) {
                return new SessionReply(
                    ResponseFactory.response(
                        request.getRequestId(), ResponseFactory.success(0)),
                    true);
            }
            if (mode == TestMode.BLOCK_OPERATIONS) {
                gate.block();
            }
            return new SessionReply(
                ResponseFactory.response(
                    request.getRequestId(), ResponseFactory.success(0)),
                false);
        }

        @Override
        public void close() {
            metrics.closes.incrementAndGet();
        }
    }
}
