package dev.flexconnect.odbc.server;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import dev.flexconnect.odbc.proto.AllocConnectRequest;
import dev.flexconnect.odbc.proto.AttributeResponse;
import dev.flexconnect.odbc.proto.AuthConfigRequest;
import dev.flexconnect.odbc.proto.AuthConfigResponse;
import dev.flexconnect.odbc.proto.AuthMaterial;
import dev.flexconnect.odbc.proto.BasicAuth;
import dev.flexconnect.odbc.proto.BrowseConnectRequest;
import dev.flexconnect.odbc.proto.BrowseConnectResponse;
import dev.flexconnect.odbc.proto.ConnectRequest;
import dev.flexconnect.odbc.proto.DescribeParamRequest;
import dev.flexconnect.odbc.proto.DescribeParamResponse;
import dev.flexconnect.odbc.proto.DisconnectRequest;
import dev.flexconnect.odbc.proto.EnumerateRequest;
import dev.flexconnect.odbc.proto.EnumerateResponse;
import dev.flexconnect.odbc.proto.EnumerateScope;
import dev.flexconnect.odbc.proto.FreeConnectRequest;
import dev.flexconnect.odbc.proto.FreeCursorRequest;
import dev.flexconnect.odbc.proto.FreeStmtRequest;
import dev.flexconnect.odbc.proto.GetInfoRequest;
import dev.flexconnect.odbc.proto.GetInfoResponse;
import dev.flexconnect.odbc.proto.MoreResultsRequest;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.proto.OperationStatus;
import dev.flexconnect.odbc.proto.PrepareRequest;
import dev.flexconnect.odbc.proto.RefreshAuthRequest;
import dev.flexconnect.odbc.proto.RefreshAuthResponse;
import dev.flexconnect.odbc.proto.Request;
import dev.flexconnect.odbc.proto.Response;
import dev.flexconnect.odbc.proto.SetAttributeRequest;
import dev.flexconnect.odbc.proto.SetEnvAttrRequest;
import dev.flexconnect.odbc.proto.SetPosOperation;
import dev.flexconnect.odbc.proto.SetPosRequest;
import dev.flexconnect.odbc.proto.SidecarGrpc;
import dev.flexconnect.odbc.model.CancelToken;
import dev.flexconnect.odbc.server.GrpcConfig.AuthToken;
import dev.flexconnect.odbc.server.GrpcConfig.GrpcConfigException;
import dev.flexconnect.odbc.server.GrpcConfig.GrpcServerConfig;
import dev.flexconnect.odbc.server.GrpcConfig.TlsIdentity;
import dev.flexconnect.odbc.server.GrpcOptions.GrpcUsageException;
import dev.flexconnect.odbc.server.GrpcSession.SessionHandler;
import dev.flexconnect.odbc.server.GrpcSession.SessionReply;
import dev.flexconnect.odbc.server.GrpcSession.SessionSlot;
import com.google.common.util.concurrent.ListenableFuture;
import io.grpc.ManagedChannel;
import io.grpc.Status;
import io.grpc.StatusRuntimeException;
import java.io.ByteArrayOutputStream;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.CancellationException;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.concurrent.atomic.AtomicInteger;
import org.junit.jupiter.api.Test;

/** The six server contracts: TLS, sessions, auth, config, cancel, and flags. */
final class GrpcServerTest {
    private static final String TOKEN = GrpcTestSupport.TOKEN;

    @Test
    void handshakeAllocEnvAndFreeEnvOverTls() throws Exception {
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.RouterSessionFactory factory =
                new GrpcTestSupport.RouterSessionFactory();
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory);
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki)) {
                SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);

                Response hello = client.call(GrpcTestSupport.hello(1));
                assertEquals("java-sidecar",
                    hello.getHello().getImplementation());
                assertTrue(hello.getHello().getSupportsCancel());

                assertTrue(client.call(GrpcTestSupport.allocEnv(2))
                    .getOperation().getSuccess());
                assertTrue(client.call(GrpcTestSupport.freeEnv(3))
                    .getOperation().getSuccess());
                assertEquals(1, factory.metrics.closes.get());

                StatusRuntimeException error = assertThrows(
                    StatusRuntimeException.class,
                    () -> client.call(GrpcTestSupport.allocEnv(4)));
                assertEquals(Status.Code.FAILED_PRECONDITION,
                    error.getStatus().getCode());
                assertEquals(1, factory.metrics.closes.get());
            }
        }
    }

    @Test
    void serverPresentsIntermediateFromChainPem() throws Exception {
        try (GrpcTestSupport.ChainPki pki = new GrpcTestSupport.ChainPki()) {
            GrpcTestSupport.RouterSessionFactory factory =
                new GrpcTestSupport.RouterSessionFactory();
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory);
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channelTrustingOnlyRoot(bound, pki)) {
                SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);

                Response hello = client.call(GrpcTestSupport.hello(1));
                assertEquals("java-sidecar",
                    hello.getHello().getImplementation());
                assertTrue(hello.getHello().getSupportsCancel());

                assertTrue(client.call(GrpcTestSupport.allocEnv(2))
                    .getOperation().getSuccess());
            }
        }
    }

    @Test
    void leafOnlyServerFailsForRootOnlyClient() throws Exception {
        try (GrpcTestSupport.ChainPki pki = new GrpcTestSupport.ChainPki();
                GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN, pki.leafOnlyPem),
                    new GrpcTestSupport.TestSessionFactory())) {
            try (GrpcTestSupport.TestChannel channel =
                    GrpcTestSupport.channelTrustingOnlyRoot(bound, pki)) {
                assertThrows(StatusRuntimeException.class,
                    () -> channel.stub(TOKEN)
                        .call(GrpcTestSupport.hello(1)));
            }
        }
    }

    @Test
    void mutualTlsRequiresATrustedClientCertificate() throws Exception {
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki();
                GrpcTestSupport.TestPki trusted = new GrpcTestSupport.TestPki();
                GrpcTestSupport.TestPki untrusted = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.RouterSessionFactory factory =
                new GrpcTestSupport.RouterSessionFactory();
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, null, trusted.certPem), factory)) {
                try (GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki)) {
                    assertThrows(StatusRuntimeException.class,
                        () -> channel.stub(null)
                            .call(GrpcTestSupport.hello(1)));
                }
                assertEquals(0, factory.metrics.creates.get());
                assertEquals(0, factory.metrics.closes.get());

                try (GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki, trusted)) {
                    SidecarGrpc.SidecarBlockingStub client = channel.stub(null);
                    Response hello = client.call(GrpcTestSupport.hello(2));
                    assertTrue(hello.getHello().getSupportsCancel());
                    assertTrue(client.call(GrpcTestSupport.allocEnv(3))
                        .getOperation().getSuccess());
                    assertTrue(client.call(GrpcTestSupport.freeEnv(4))
                        .getOperation().getSuccess());
                    assertEquals(1, factory.metrics.creates.get());
                    GrpcTestSupport.waitFor(
                        () -> factory.metrics.closes.get() == 1,
                        "the trusted session closes");
                }

                try (GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki, untrusted)) {
                    assertThrows(StatusRuntimeException.class,
                        () -> channel.stub(null)
                            .call(GrpcTestSupport.hello(5)));
                }
                assertEquals(1, factory.metrics.creates.get());
                GrpcTestSupport.waitFor(
                    () -> factory.metrics.closes.get() == 1,
                    "the rejected sessions do not change the close count");
            }
        }
    }

    @Test
    void sessionIsCreatedPerChannel() throws Exception {
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.TestSessionFactory factory =
                new GrpcTestSupport.TestSessionFactory();
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory)) {
                GrpcTestSupport.TestChannel first =
                    GrpcTestSupport.channel(bound, pki);
                GrpcTestSupport.TestChannel second =
                    GrpcTestSupport.channel(bound, pki);
                try {
                    Response firstHello = first.stub(TOKEN)
                        .call(GrpcTestSupport.hello(1));
                    Response secondHello = second.stub(TOKEN)
                        .call(GrpcTestSupport.hello(2));
                    assertNotEquals(
                        firstHello.getHello().getImplementation(),
                        secondHello.getHello().getImplementation());
                    assertTrue(firstHello.getHello().getSupportsCancel());
                    assertTrue(secondHello.getHello().getSupportsCancel());
                    GrpcTestSupport.waitFor(
                        () -> bound.liveConnections() == 2,
                        "both channels are live");
                    assertEquals(2, factory.metrics.creates.get());
                } finally {
                    first.close();
                    second.close();
                }
                GrpcTestSupport.waitFor(
                    () -> bound.liveConnections() == 0,
                    "closing both channels returns the count to zero");
                assertEquals(2, factory.metrics.closes.get());
            }
        }
    }

    @Test
    void missingOrWrongTokenIsUnauthenticated() throws Exception {
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.TestSessionFactory factory =
                new GrpcTestSupport.TestSessionFactory();
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory);
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki)) {
                StatusRuntimeException missing = assertThrows(
                    StatusRuntimeException.class,
                    () -> channel.stub(null)
                        .call(GrpcTestSupport.hello(1)));
                assertEquals(Status.Code.UNAUTHENTICATED,
                    missing.getStatus().getCode());

                StatusRuntimeException wrong = assertThrows(
                    StatusRuntimeException.class,
                    () -> channel.stub("wrong-token")
                        .call(GrpcTestSupport.hello(2)));
                assertEquals(Status.Code.UNAUTHENTICATED,
                    wrong.getStatus().getCode());
                assertEquals(0, factory.metrics.calls.get());

                channel.stub(TOKEN).call(GrpcTestSupport.hello(3));
                assertEquals(1, factory.metrics.calls.get());
            }
        }
    }

    @Test
    void noCredentialOrBadPemIsRejectedAndTokenIsRedacted() throws Exception {
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcServerConfig anonymous = GrpcTestSupport.config(pki, null);
            assertThrows(GrpcConfigException.class, anonymous::validate);

            GrpcServerConfig bad = new GrpcServerConfig(
                new java.net.InetSocketAddress("127.0.0.1", 0),
                new TlsIdentity(
                    "not a certificate".getBytes(StandardCharsets.UTF_8),
                    pki.keyPem,
                    null),
                AuthToken.fromFirstLine(
                    "super-secret-token".getBytes(StandardCharsets.UTF_8)),
                0L);
            GrpcConfigException error = assertThrows(
                GrpcConfigException.class, bad::validate);
            assertFalse(error.getMessage().contains("super-secret-token"));
            assertFalse(bad.toString().contains("super-secret-token"));

            assertThrows(GrpcConfigException.class,
                () -> AuthToken.fromFirstLine(new byte[0]));
            assertThrows(GrpcConfigException.class,
                () -> AuthToken.fromFirstLine(
                    "   \r\n".getBytes(StandardCharsets.UTF_8)));

            AuthToken token = AuthToken.fromFirstLine(
                "  a-token \r\nsecond line".getBytes(StandardCharsets.UTF_8));
            assertTrue(token.authorizes("Bearer a-token"));
            assertEquals("AuthToken(***)", token.toString());
        }
    }

    @Test
    void cancelWinsAndReportsHy008() throws Exception {
        GrpcTestSupport.TestGate gate = new GrpcTestSupport.TestGate();
        ExecutorService workers = Executors.newSingleThreadExecutor();
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.TestSessionFactory factory =
                new GrpcTestSupport.TestSessionFactory(
                    GrpcTestSupport.TestMode.BLOCK_OPERATIONS, gate);
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory);
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki)) {
                SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);
                Response hello = client.call(GrpcTestSupport.hello(1));
                assertTrue(hello.getHello().getSupportsCancel());

                Future<Response> original = workers.submit(
                    () -> client.call(GrpcTestSupport.allocEnv(2)));
                gate.awaitStarted(2, TimeUnit.SECONDS);

                Response cancelled = client.call(
                    GrpcTestSupport.cancel(3, 2));
                assertTrue(cancelled.getCancel().getAccepted());
                assertTrue(cancelled.getCancel().getSuccess());

                Response originalResponse = original.get(2, TimeUnit.SECONDS);
                assertFalse(originalResponse.getOperation().getSuccess());
                assertEquals("HY008",
                    originalResponse.getOperation().getSqlState());

                gate.release();
                assertTrue(client.call(GrpcTestSupport.allocEnv(4))
                    .getOperation().getSuccess());
            }
        } finally {
            workers.shutdownNow();
        }
    }

    @Test
    void cancelForTargetNotInFlightReportsAcceptedSuccess() throws Exception {
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.TestSessionFactory factory =
                new GrpcTestSupport.TestSessionFactory();
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory);
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki)) {
                SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);
                Response hello = client.call(GrpcTestSupport.hello(1));
                assertTrue(hello.getHello().getSupportsCancel());

                Response neverSeen = client.call(
                    GrpcTestSupport.cancel(2, 99));
                assertTrue(neverSeen.getCancel().getAccepted());
                assertTrue(neverSeen.getCancel().getSuccess());
                assertTrue(neverSeen.getCancel().getSqlState().isEmpty());
                assertTrue(neverSeen.getCancel().getErrorMessage().isEmpty());

                Response finished = client.call(GrpcTestSupport.cancel(3, 1));
                assertTrue(finished.getCancel().getAccepted());
                assertTrue(finished.getCancel().getSuccess());
                assertTrue(finished.getCancel().getSqlState().isEmpty());
                assertTrue(finished.getCancel().getErrorMessage().isEmpty());

                assertTrue(client.call(GrpcTestSupport.allocEnv(4))
                    .getOperation().getSuccess());
            }
        }
    }

    @Test
    void secondDataRequestWhileOneIsInFlightIsHy010() throws Exception {
        GrpcTestSupport.TestGate gate = new GrpcTestSupport.TestGate();
        ExecutorService workers = Executors.newCachedThreadPool();
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.TestSessionFactory factory =
                new GrpcTestSupport.TestSessionFactory(
                    GrpcTestSupport.TestMode.BLOCK_OPERATIONS, gate);
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory);
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki)) {
                SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);
                Response hello = client.call(GrpcTestSupport.hello(1));
                assertTrue(hello.getHello().getSupportsCancel());

                Future<Response> first = workers.submit(
                    () -> client.call(GrpcTestSupport.allocEnv(2)));
                gate.awaitStarted(2, TimeUnit.SECONDS);
                try {
                    Future<Response> second = workers.submit(
                        () -> client.call(GrpcTestSupport.allocEnv(3)));
                    boolean answeredPromptly = false;
                    Response secondResponse = null;
                    try {
                        secondResponse = second.get(2, TimeUnit.SECONDS);
                        answeredPromptly = true;
                    } catch (TimeoutException timeout) {
                        // Pre-fix the second request queues on the handler mutex.
                    }
                    int callsWhileGated = factory.metrics.calls.get();

                    gate.release();
                    Response firstResponse = first.get(5, TimeUnit.SECONDS);
                    if (secondResponse == null) {
                        secondResponse = second.get(5, TimeUnit.SECONDS);
                    }
                    assertTrue(firstResponse.getOperation().getSuccess(),
                        "the first call completes normally after the gate releases");
                    assertTrue(answeredPromptly,
                        "the second data request must answer promptly instead of queueing");
                    assertFalse(secondResponse.getOperation().getSuccess(),
                        "a second in-flight data request is rejected");
                    assertEquals("HY010",
                        secondResponse.getOperation().getSqlState());
                    assertEquals(2, callsWhileGated);
                    assertEquals(2, factory.metrics.calls.get());

                    Response third = awaitDataSlot(client, 4);
                    assertTrue(third.getOperation().getSuccess());
                    assertEquals(3, factory.metrics.calls.get());
                } finally {
                    gate.release();
                }
            }
        } finally {
            workers.shutdownNow();
        }
    }

    @Test
    void cancelKeepsTheDataSlotBusyUntilTheHandlerReturns() throws Exception {
        GrpcTestSupport.TestGate gate = new GrpcTestSupport.TestGate();
        ExecutorService workers = Executors.newCachedThreadPool();
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.TestSessionFactory factory =
                new GrpcTestSupport.TestSessionFactory(
                    GrpcTestSupport.TestMode.BLOCK_OPERATIONS, gate);
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory);
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki)) {
                SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);
                Response hello = client.call(GrpcTestSupport.hello(1));
                assertTrue(hello.getHello().getSupportsCancel());

                Future<Response> original = workers.submit(
                    () -> client.call(GrpcTestSupport.allocEnv(2)));
                gate.awaitStarted(2, TimeUnit.SECONDS);
                try {
                    Response cancelled = client.call(
                        GrpcTestSupport.cancel(3, 2));
                    assertTrue(cancelled.getCancel().getAccepted());
                    assertTrue(cancelled.getCancel().getSuccess());
                    Response originalResponse = original.get(2, TimeUnit.SECONDS);
                    assertFalse(originalResponse.getOperation().getSuccess());
                    assertEquals("HY008",
                        originalResponse.getOperation().getSqlState());

                    Future<Response> second = workers.submit(
                        () -> client.call(GrpcTestSupport.allocEnv(4)));
                    boolean answeredPromptly = false;
                    Response secondResponse = null;
                    try {
                        secondResponse = second.get(2, TimeUnit.SECONDS);
                        answeredPromptly = true;
                    } catch (TimeoutException timeout) {
                        // Pre-fix the second request queues on the handler mutex.
                    }
                    int callsWhileGated = factory.metrics.calls.get();

                    Response secondCancel = client.call(
                        GrpcTestSupport.cancel(5, 2));
                    assertTrue(secondCancel.getCancel().getAccepted());
                    assertTrue(secondCancel.getCancel().getSuccess());

                    gate.release();
                    if (secondResponse == null) {
                        secondResponse = second.get(5, TimeUnit.SECONDS);
                    }
                    assertTrue(answeredPromptly,
                        "a second data request must answer HY010 while the cancelled handler runs");
                    assertFalse(secondResponse.getOperation().getSuccess());
                    assertEquals("HY010",
                        secondResponse.getOperation().getSqlState());
                    assertEquals(2, callsWhileGated);
                    assertEquals(2, factory.metrics.calls.get());

                    Response later = awaitDataSlot(client, 6);
                    assertTrue(later.getOperation().getSuccess());
                    assertEquals(3, factory.metrics.calls.get());
                } finally {
                    gate.release();
                }
            }
        } finally {
            workers.shutdownNow();
        }
    }

    @Test
    void cancelOfInFlightBrowseConnectReportsHy008BrowseConnectReply()
            throws Exception {
        GrpcTestSupport.TestGate gate = new GrpcTestSupport.TestGate();
        ExecutorService workers = Executors.newSingleThreadExecutor();
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.TestSessionFactory factory =
                new GrpcTestSupport.TestSessionFactory(
                    GrpcTestSupport.TestMode.BLOCK_OPERATIONS, gate);
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory);
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki)) {
                SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);
                Response hello = client.call(GrpcTestSupport.hello(1));
                assertTrue(hello.getHello().getSupportsCancel());

                Future<Response> original = workers.submit(
                    () -> client.call(browseConnectRequest(2, 5)));
                gate.awaitStarted(2, TimeUnit.SECONDS);
                try {
                    Response cancelled = client.call(
                        GrpcTestSupport.cancel(3, 2));
                    assertTrue(cancelled.getCancel().getAccepted());
                    assertTrue(cancelled.getCancel().getSuccess());
                    Response originalResponse = original.get(2, TimeUnit.SECONDS);
                    gate.release();
                    assertEquals(
                        Response.BodyCase.BROWSE_CONNECT,
                        originalResponse.getBodyCase());
                    BrowseConnectResponse browse =
                        originalResponse.getBrowseConnect();
                    assertFalse(browse.getSuccess());
                    assertEquals("HY008", browse.getSqlState());
                    assertFalse(browse.getComplete());
                    assertTrue(browse.getOutConnectionString().isEmpty());
                    assertTrue(browse.getDiagnosticsList().isEmpty());
                } finally {
                    gate.release();
                }
            }
        } finally {
            workers.shutdownNow();
        }
    }

    @Test
    void secondDataRequestWhileBrowseConnectIsInFlightIsHy010BrowseConnectReply()
            throws Exception {
        GrpcTestSupport.TestGate gate = new GrpcTestSupport.TestGate();
        ExecutorService workers = Executors.newCachedThreadPool();
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.TestSessionFactory factory =
                new GrpcTestSupport.TestSessionFactory(
                    GrpcTestSupport.TestMode.BLOCK_OPERATIONS, gate);
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory);
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki)) {
                SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);
                Response hello = client.call(GrpcTestSupport.hello(1));
                assertTrue(hello.getHello().getSupportsCancel());

                Future<Response> first = workers.submit(
                    () -> client.call(GrpcTestSupport.allocEnv(2)));
                gate.awaitStarted(2, TimeUnit.SECONDS);
                try {
                    Future<Response> second = workers.submit(
                        () -> client.call(browseConnectRequest(3, 5)));
                    boolean answeredPromptly = false;
                    Response secondResponse = null;
                    try {
                        secondResponse = second.get(2, TimeUnit.SECONDS);
                        answeredPromptly = true;
                    } catch (TimeoutException timeout) {
                        // Pre-fix the second request queues on the handler mutex.
                    }
                    int callsWhileGated = factory.metrics.calls.get();

                    gate.release();
                    Response firstResponse = first.get(5, TimeUnit.SECONDS);
                    if (secondResponse == null) {
                        secondResponse = second.get(5, TimeUnit.SECONDS);
                    }
                    assertTrue(firstResponse.getOperation().getSuccess(),
                        "the first call completes normally after the gate releases");
                    assertTrue(answeredPromptly,
                        "the second data request must answer promptly instead of queueing");
                    assertEquals(
                        Response.BodyCase.BROWSE_CONNECT,
                        secondResponse.getBodyCase());
                    BrowseConnectResponse browse =
                        secondResponse.getBrowseConnect();
                    assertFalse(browse.getSuccess(),
                        "a second in-flight data request is rejected");
                    assertEquals("HY010", browse.getSqlState());
                    assertFalse(browse.getComplete());
                    assertTrue(browse.getOutConnectionString().isEmpty());
                    assertTrue(browse.getDiagnosticsList().isEmpty());
                    assertEquals(2, callsWhileGated);
                    assertEquals(2, factory.metrics.calls.get());
                } finally {
                    gate.release();
                }
            }
        } finally {
            workers.shutdownNow();
        }
    }

    @Test
    void cancelOfInFlightAuthConfigReportsHy008AuthConfigReply()
            throws Exception {
        GrpcTestSupport.TestGate gate = new GrpcTestSupport.TestGate();
        ExecutorService workers = Executors.newSingleThreadExecutor();
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.TestSessionFactory factory =
                new GrpcTestSupport.TestSessionFactory(
                    GrpcTestSupport.TestMode.BLOCK_OPERATIONS, gate);
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory);
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki)) {
                SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);
                Response hello = client.call(GrpcTestSupport.hello(1));
                assertTrue(hello.getHello().getSupportsCancel());

                Future<Response> original = workers.submit(
                    () -> client.call(authConfigRequest(2, 5)));
                gate.awaitStarted(2, TimeUnit.SECONDS);
                try {
                    Response cancelled = client.call(
                        GrpcTestSupport.cancel(3, 2));
                    assertTrue(cancelled.getCancel().getAccepted());
                    assertTrue(cancelled.getCancel().getSuccess());
                    Response originalResponse = original.get(2, TimeUnit.SECONDS);
                    gate.release();
                    assertEquals(
                        Response.BodyCase.AUTH_CONFIG,
                        originalResponse.getBodyCase());
                    AuthConfigResponse auth = originalResponse.getAuthConfig();
                    assertFalse(auth.getSuccess());
                    assertEquals("HY008", auth.getSqlState());
                    assertTrue(auth.getMethodsList().isEmpty());
                    assertTrue(auth.getDiagnosticsList().isEmpty());
                } finally {
                    gate.release();
                }
            }
        } finally {
            workers.shutdownNow();
        }
    }

    @Test
    void secondDataRequestWhileAuthConfigIsInFlightIsHy010AuthConfigReply()
            throws Exception {
        GrpcTestSupport.TestGate gate = new GrpcTestSupport.TestGate();
        ExecutorService workers = Executors.newCachedThreadPool();
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.TestSessionFactory factory =
                new GrpcTestSupport.TestSessionFactory(
                    GrpcTestSupport.TestMode.BLOCK_OPERATIONS, gate);
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory);
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki)) {
                SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);
                Response hello = client.call(GrpcTestSupport.hello(1));
                assertTrue(hello.getHello().getSupportsCancel());

                Future<Response> first = workers.submit(
                    () -> client.call(GrpcTestSupport.allocEnv(2)));
                gate.awaitStarted(2, TimeUnit.SECONDS);
                try {
                    Future<Response> second = workers.submit(
                        () -> client.call(authConfigRequest(3, 5)));
                    boolean answeredPromptly = false;
                    Response secondResponse = null;
                    try {
                        secondResponse = second.get(2, TimeUnit.SECONDS);
                        answeredPromptly = true;
                    } catch (TimeoutException timeout) {
                        // Pre-fix the second request queues on the handler mutex.
                    }
                    int callsWhileGated = factory.metrics.calls.get();

                    gate.release();
                    Response firstResponse = first.get(5, TimeUnit.SECONDS);
                    if (secondResponse == null) {
                        secondResponse = second.get(5, TimeUnit.SECONDS);
                    }
                    assertTrue(firstResponse.getOperation().getSuccess(),
                        "the first call completes normally after the gate releases");
                    assertTrue(answeredPromptly,
                        "the second data request must answer promptly instead of queueing");
                    assertEquals(
                        Response.BodyCase.AUTH_CONFIG,
                        secondResponse.getBodyCase());
                    AuthConfigResponse auth = secondResponse.getAuthConfig();
                    assertFalse(auth.getSuccess(),
                        "a second in-flight data request is rejected");
                    assertEquals("HY010", auth.getSqlState());
                    assertTrue(auth.getMethodsList().isEmpty());
                    assertTrue(auth.getDiagnosticsList().isEmpty());
                    assertEquals(2, callsWhileGated);
                    assertEquals(2, factory.metrics.calls.get());
                } finally {
                    gate.release();
                }
            }
        } finally {
            workers.shutdownNow();
        }
    }

    @Test
    void clientRpcCancellationKeepsTheDataSlotBusyUntilTheHandlerReturns()
            throws Exception {
        GrpcTestSupport.TestGate gate = new GrpcTestSupport.TestGate();
        ExecutorService workers = Executors.newCachedThreadPool();
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.TestSessionFactory factory =
                new GrpcTestSupport.TestSessionFactory(
                    GrpcTestSupport.TestMode.BLOCK_OPERATIONS, gate);
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory);
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki)) {
                SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);
                Response hello = client.call(GrpcTestSupport.hello(1));
                assertTrue(hello.getHello().getSupportsCancel());

                ListenableFuture<Response> pending = channel
                    .futureStub(TOKEN)
                    .call(GrpcTestSupport.allocEnv(2));
                gate.awaitStarted(2, TimeUnit.SECONDS);
                try {
                    pending.cancel(true);
                    assertTrue(pending.isCancelled());
                    assertThrows(CancellationException.class,
                        () -> pending.get(2, TimeUnit.SECONDS));

                    Future<Response> second = workers.submit(
                        () -> client.call(GrpcTestSupport.allocEnv(3)));
                    boolean answeredPromptly = false;
                    Response secondResponse = null;
                    try {
                        secondResponse = second.get(2, TimeUnit.SECONDS);
                        answeredPromptly = true;
                    } catch (TimeoutException timeout) {
                        // Pre-fix the second request queues on the handler mutex.
                    }
                    int callsWhileGated = factory.metrics.calls.get();

                    gate.release();
                    if (secondResponse == null) {
                        secondResponse = second.get(5, TimeUnit.SECONDS);
                    }
                    assertTrue(answeredPromptly,
                        "a second data request must answer HY010 while the dropped handler runs");
                    assertFalse(secondResponse.getOperation().getSuccess());
                    assertEquals("HY010",
                        secondResponse.getOperation().getSqlState());
                    assertEquals(2, callsWhileGated);
                    assertEquals(2, factory.metrics.calls.get());

                    Response later = awaitDataSlot(client, 4);
                    assertTrue(later.getOperation().getSuccess());
                    assertEquals(3, factory.metrics.calls.get());
                } finally {
                    gate.release();
                }
            }
        } finally {
            workers.shutdownNow();
        }
    }

    @Test
    void exemptEntriesAreAdmittedWhileADataCallIsInFlight() throws Exception {
        GrpcTestSupport.TestGate gate = new GrpcTestSupport.TestGate();
        ExecutorService workers = Executors.newCachedThreadPool();
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.TestSessionFactory factory =
                new GrpcTestSupport.TestSessionFactory(
                    GrpcTestSupport.TestMode.BLOCK_OPERATIONS, gate);
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory);
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki)) {
                SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);
                Response hello = client.call(GrpcTestSupport.hello(1));
                assertTrue(hello.getHello().getSupportsCancel());

                Future<Response> first = workers.submit(
                    () -> client.call(GrpcTestSupport.allocEnv(2)));
                gate.awaitStarted(2, TimeUnit.SECONDS);
                try {
                    Future<Response> second = workers.submit(
                        () -> client.call(GrpcTestSupport.allocEnv(3)));
                    boolean secondAnsweredPromptly = false;
                    Response secondResponse = null;
                    try {
                        secondResponse = second.get(2, TimeUnit.SECONDS);
                        secondAnsweredPromptly = true;
                    } catch (TimeoutException timeout) {
                        // Pre-fix the second request queues on the handler mutex.
                    }

                    Request[] exemptRequests = {
                        GrpcTestSupport.hello(4),
                        GrpcTestSupport.freeStmt(5),
                        GrpcTestSupport.disconnect(6, 1),
                        GrpcTestSupport.freeConnect(7, 1),
                        GrpcTestSupport.freeEnv(8),
                    };
                    List<Future<Response>> exempt = new ArrayList<>();
                    for (Request request : exemptRequests) {
                        exempt.add(workers.submit(
                            () -> client.call(request)));
                    }
                    boolean anyCompleted = false;
                    long deadline = System.nanoTime()
                        + TimeUnit.MILLISECONDS.toNanos(500);
                    while (System.nanoTime() < deadline && !anyCompleted) {
                        for (Future<Response> future : exempt) {
                            if (future.isDone()) {
                                anyCompleted = true;
                                break;
                            }
                        }
                        if (!anyCompleted) {
                            Thread.sleep(10);
                        }
                    }
                    int callsWhileGated = factory.metrics.calls.get();

                    gate.release();
                    Response firstResponse = first.get(5, TimeUnit.SECONDS);
                    if (secondResponse == null) {
                        secondResponse = second.get(5, TimeUnit.SECONDS);
                    }
                    assertTrue(firstResponse.getOperation().getSuccess());
                    assertTrue(secondAnsweredPromptly,
                        "alloc_env is a data request and must be rejected promptly");
                    assertFalse(secondResponse.getOperation().getSuccess());
                    assertEquals("HY010",
                        secondResponse.getOperation().getSqlState());
                    assertFalse(anyCompleted,
                        "exempt entries must not be rejected with HY010 while a data call runs");
                    assertEquals(2, callsWhileGated);
                    for (int index = 0; index < exempt.size(); index++) {
                        Response response = exempt.get(index)
                            .get(5, TimeUnit.SECONDS);
                        if (index == 0) {
                            assertTrue(response.hasHello());
                        } else {
                            assertTrue(response.getOperation().getSuccess());
                        }
                    }
                    assertEquals(7, factory.metrics.calls.get());
                } finally {
                    gate.release();
                }
            }
        } finally {
            workers.shutdownNow();
        }
    }

    @Test
    void duplicateInFlightRequestIdIsStillFailedPrecondition() throws Exception {
        GrpcTestSupport.TestGate gate = new GrpcTestSupport.TestGate();
        ExecutorService workers = Executors.newCachedThreadPool();
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.TestSessionFactory factory =
                new GrpcTestSupport.TestSessionFactory(
                    GrpcTestSupport.TestMode.BLOCK_OPERATIONS, gate);
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory);
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki)) {
                SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);
                client.call(GrpcTestSupport.hello(1));

                Future<Response> first = workers.submit(
                    () -> client.call(GrpcTestSupport.allocEnv(2)));
                gate.awaitStarted(2, TimeUnit.SECONDS);
                try {
                    SidecarGrpc.SidecarBlockingStub bounded = channel
                        .stub(TOKEN)
                        .withDeadlineAfter(2, TimeUnit.SECONDS);
                    StatusRuntimeException error = assertThrows(
                        StatusRuntimeException.class,
                        () -> bounded.call(GrpcTestSupport.allocEnv(2)));
                    assertEquals(Status.Code.FAILED_PRECONDITION,
                        error.getStatus().getCode());
                    assertEquals(2, factory.metrics.calls.get());
                } finally {
                    gate.release();
                }
                assertTrue(first.get(5, TimeUnit.SECONDS)
                    .getOperation().getSuccess());
            }
        } finally {
            workers.shutdownNow();
        }
    }

    private static Response awaitDataSlot(
            SidecarGrpc.SidecarBlockingStub client, long firstRequestId)
            throws Exception {
        long deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(2);
        long requestId = firstRequestId;
        while (true) {
            Response response = client.call(GrpcTestSupport.allocEnv(requestId++));
            if (response.getOperation().getSuccess()) {
                return response;
            }
            assertEquals("HY010", response.getOperation().getSqlState());
            assertTrue(System.nanoTime() < deadline,
                "the data slot was not released after the handler returned");
            Thread.sleep(10);
        }
    }

    @Test
    void grpcFlagsRequireTlsAndCredential() {
        assertThrows(GrpcUsageException.class,
            () -> GrpcOptions.parse(new String[] {}));
        assertThrows(GrpcUsageException.class,
            () -> GrpcOptions.parse(new String[] {
                "--tls-cert", "cert.pem", "--tls-key", "key.pem",
            }));
        assertThrows(GrpcUsageException.class,
            () -> GrpcOptions.parse(new String[] {
                "--tls-cert", "cert.pem", "--tls-key", "key.pem",
                "--unknown", "value",
            }));
        assertThrows(GrpcUsageException.class,
            () -> GrpcOptions.parse(new String[] {"--tls-cert"}));
        assertThrows(GrpcUsageException.class,
            () -> GrpcOptions.parse(new String[] {
                "--grpc", "--tls-cert", "cert.pem", "--tls-key", "key.pem",
                "--token-file", "token",
            }));

        GrpcOptions.Options parsed = GrpcOptions.parse(new String[] {
            "--tls-cert", "cert.pem",
            "--tls-key", "key.pem",
            "--bind", "127.0.0.1:0",
            "--client-ca", "ca.pem",
            "--token-file", "token",
            "--idle-timeout-ms", "1234",
        });
        assertEquals(0, parsed.bind().getPort());
        assertEquals("127.0.0.1", parsed.bind().getHostString());
        assertEquals("cert.pem", parsed.tlsCert().toString());
        assertEquals("key.pem", parsed.tlsKey().toString());
        assertEquals("ca.pem", parsed.clientCa().toString());
        assertEquals("token", parsed.tokenFile().toString());
        assertEquals(1234L, parsed.idleTimeoutMs());

        GrpcOptions.Options defaults = GrpcOptions.parse(new String[] {
            "--tls-cert", "cert.pem", "--tls-key", "key.pem",
            "--token-file", "token",
        });
        assertEquals(8443, defaults.bind().getPort());
        assertEquals(300_000L, defaults.idleTimeoutMs());
    }

    @Test
    void oversizeRequestIsRejectedBeforeDispatch() throws Exception {
        // Pin the literal so lowering the constant cannot make this pass.
        assertEquals(64 * 1024 * 1024, GrpcConfig.MAX_MESSAGE_SIZE);
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.TestSessionFactory factory =
                new GrpcTestSupport.TestSessionFactory();
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory);
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki)) {
                Request oversize = Request.newBuilder()
                    .setProtocolVersion(1)
                    .setRequestId(1)
                    .setConnect(ConnectRequest.newBuilder()
                        .setConnectionId(0)
                        .setConnectionString(
                            "x".repeat(GrpcConfig.MAX_MESSAGE_SIZE + 1)))
                    .build();

                // grpc-java imposes no outbound message-size cap on a client,
                // so the request reaches the server's 64 MiB inbound bound.
                SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN)
                    .withDeadlineAfter(10, TimeUnit.SECONDS);
                StatusRuntimeException error = assertThrows(
                    StatusRuntimeException.class,
                    () -> client.call(oversize));
                assertTrue(
                    error.getStatus().getCode() == Status.Code.RESOURCE_EXHAUSTED
                        || error.getStatus().getCode() == Status.Code.OUT_OF_RANGE,
                    "unexpected status: " + error.getStatus());
                assertEquals(0, factory.metrics.calls.get());
            }
        }
    }

    @Test
    void plaintextClientCannotReachTheListener() throws Exception {
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            GrpcTestSupport.TestSessionFactory factory =
                new GrpcTestSupport.TestSessionFactory();
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN), factory)) {
                ManagedChannel plaintext = GrpcTestSupport.plaintextChannel(bound);
                try {
                    SidecarGrpc.SidecarBlockingStub client = SidecarGrpc
                        .newBlockingStub(plaintext)
                        .withDeadlineAfter(2, TimeUnit.SECONDS);
                    assertThrows(StatusRuntimeException.class,
                        () -> client.call(GrpcTestSupport.hello(1)));
                    assertEquals(0, factory.metrics.calls.get());
                } finally {
                    plaintext.shutdownNow();
                    plaintext.awaitTermination(2, TimeUnit.SECONDS);
                }

                // Positive control: the same bound serves TLS, so the failure
                // above is the plaintext channel, not a broken address.
                try (GrpcTestSupport.TestChannel tls =
                        GrpcTestSupport.channel(bound, pki)) {
                    tls.stub(TOKEN).call(GrpcTestSupport.hello(2));
                    assertEquals(1, factory.metrics.calls.get());
                }
            }
        }
    }

    @Test
    void idleChannelIsClosedAndCleanedUpOnce() throws Exception {
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            for (int attempt = 1; ; attempt++) {
                GrpcTestSupport.TestSessionFactory factory =
                    new GrpcTestSupport.TestSessionFactory();
                try (GrpcServer.BoundServer bound = GrpcServer.bind(
                        GrpcTestSupport.config(pki, TOKEN, 200L), factory);
                        GrpcTestSupport.TestChannel channel =
                            GrpcTestSupport.channel(bound, pki)) {
                    SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);
                    if (!firstCallSucceeded(
                            client, attempt, GrpcTestSupport.hello(1))) {
                        continue;
                    }
                    GrpcTestSupport.waitFor(
                        () -> bound.liveConnections() == 1,
                        "the channel is live");
                    GrpcTestSupport.waitFor(
                        () -> bound.liveConnections() == 0,
                        "the idle channel is closed");
                    assertEquals(1, factory.metrics.creates.get());
                    assertEquals(1, factory.metrics.closes.get());

                    StatusRuntimeException error = assertThrows(
                        StatusRuntimeException.class,
                        () -> client.call(GrpcTestSupport.hello(2)));
                    assertEquals(Status.Code.UNAVAILABLE,
                        error.getStatus().getCode());
                    assertEquals(1, factory.metrics.closes.get());
                    return;
                }
            }
        }
    }

    @Test
    void connectedChannelIsNotIdleClosed() throws Exception {
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki()) {
            for (int attempt = 1; ; attempt++) {
                GrpcTestSupport.RouterSessionFactory factory =
                    new GrpcTestSupport.RouterSessionFactory();
                try (GrpcServer.BoundServer bound = GrpcServer.bind(
                        GrpcTestSupport.config(pki, TOKEN, 200L), factory);
                        GrpcTestSupport.TestChannel channel =
                            GrpcTestSupport.channel(bound, pki)) {
                    SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);
                    if (!firstCallSucceeded(
                            client, attempt, GrpcTestSupport.hello(1))) {
                        continue;
                    }
                    client.call(GrpcTestSupport.allocConnect(2));
                    client.call(GrpcTestSupport.connect(3, 1, "csv"));
                    GrpcTestSupport.waitFor(
                        () -> bound.liveConnections() == 1,
                        "the channel is live");

                    Thread.sleep(800);
                    assertEquals(1, bound.liveConnections());
                    assertEquals(0, factory.metrics.closes.get());

                    client.call(GrpcTestSupport.disconnect(4, 1));
                    GrpcTestSupport.waitFor(
                        () -> bound.liveConnections() == 0,
                        "the disconnected channel is closed");
                    assertEquals(1, factory.metrics.closes.get());
                    return;
                }
            }
        }
    }

    /**
     * Run the scenario's first call, returning false when it lost the idle
     * race on a loaded runner and another attempt remains.
     */
    private static boolean firstCallSucceeded(
            SidecarGrpc.SidecarBlockingStub client,
            int attempt,
            Request request) {
        try {
            client.call(request);
            return true;
        } catch (StatusRuntimeException error) {
            if (attempt < GrpcTestSupport.FIRST_CALL_ATTEMPTS
                    && GrpcTestSupport.isFirstCallIdleRace(error)) {
                return false;
            }
            throw error;
        }
    }

    @Test
    void idleTaskCancelsItselfWhenItRunsBeforeTheFutureIsPublished()
            throws Exception {
        ScheduledExecutorService watcher =
            Executors.newSingleThreadScheduledExecutor(task -> {
                Thread thread = new Thread(task, "t7-idle-watcher");
                thread.setDaemon(true);
                return thread;
            });
        try {
            long periodMs = 10L;
            for (int i = 0; i < 32; i++) {
                GrpcServer.SessionRegistry registry = new GrpcServer.SessionRegistry();
                ConcurrentHashMap<String, ScheduledFuture<?>> idleTasks =
                    new ConcurrentHashMap<>();
                AtomicInteger closes = new AtomicInteger();
                SessionSlot slot = new SessionSlot(new SessionHandler() {
                    @Override
                    public SessionReply call(Request request, CancelToken cancel) {
                        return new SessionReply(
                            Response.getDefaultInstance(), false);
                    }

                    @Override
                    public void close() {
                        closes.incrementAndGet();
                    }
                });
                String id = "idle-race-" + i;
                registry.put(id, slot);
                ScheduledFuture<?> task = GrpcServer.IdleCloser.schedule(
                    watcher,
                    idleTasks,
                    registry,
                    id,
                    slot,
                    0L,
                    0L,
                    periodMs);
                GrpcTestSupport.waitFor(
                    slot::isClosed,
                    "the idle task closes the slot");
                long deadline = System.nanoTime()
                    + TimeUnit.MILLISECONDS.toNanos(periodMs);
                while (!task.isCancelled() && System.nanoTime() < deadline) {
                    Thread.sleep(1);
                }
                assertTrue(
                    task.isCancelled(),
                    "the idle task cancels itself within one period after close");
                assertNull(registry.get(id));
                assertNull(idleTasks.get(id));
                assertEquals(1, closes.get());
                Thread.sleep(periodMs);
                assertTrue(task.isCancelled());
                assertNull(idleTasks.get(id));
                assertEquals(1, closes.get());
            }
        } finally {
            watcher.shutdownNow();
        }
    }

    // --- server-side authorization policy ---------------------------------

    private static final String DENIED =
        "Request denied by the server authorization policy";

    @Test
    void policyAllowObservesIdentityAndContext() throws Exception {
        RecordingPolicy tokenPolicy = RecordingPolicy.allowAll();
        List<Response> responses = runWithPolicy(
            TOKEN,
            tokenPolicy,
            false,
            "service-a",
            connectRequest(1, 5, "DSN=sentinel;UID=u;PWD=secret"),
            prepareRequest(2, 5, 9),
            getInfoRequest(3, 5));
        for (Response response : responses) {
            assertTrue(response.getOperation().getSuccess());
        }
        List<RequestContext> contexts = tokenPolicy.contexts();
        assertEquals(3, contexts.size());
        assertEquals(AuthMethod.BEARER_TOKEN, contexts.get(0).method());
        assertEquals("service-a", contexts.get(0).principal());
        assertEquals("connect", contexts.get(0).operation());
        assertEquals(5L, contexts.get(0).connectionId());
        assertNull(contexts.get(0).statementId());
        assertEquals(
            "DSN=sentinel;UID=u;PWD=secret",
            contexts.get(0).connectionString());
        assertEquals("prepare", contexts.get(1).operation());
        assertEquals(5L, contexts.get(1).connectionId());
        assertEquals(9L, contexts.get(1).statementId());
        assertNull(contexts.get(1).connectionString());
        assertEquals("get_info", contexts.get(2).operation());

        RecordingPolicy caPolicy = RecordingPolicy.allowAll();
        responses = runWithPolicy(
            null,
            caPolicy,
            true,
            "sidecar",
            connectRequest(1, 6, "DSN=ca"),
            getInfoRequest(2, 6));
        for (Response response : responses) {
            assertTrue(response.getOperation().getSuccess());
        }
        assertEquals(AuthMethod.MUTUAL_TLS, caPolicy.contexts().get(0).method());
        assertEquals("sidecar", caPolicy.contexts().get(0).principal());
        assertEquals(6L, caPolicy.contexts().get(0).connectionId());

        RecordingPolicy bothPolicy = RecordingPolicy.allowAll();
        runWithPolicy(
            TOKEN,
            bothPolicy,
            true,
            "both",
            prepareRequest(1, 7, 8));
        RequestContext context = bothPolicy.contexts().get(0);
        assertEquals(AuthMethod.BEARER_TOKEN_AND_MUTUAL_TLS, context.method());
        assertEquals("both", context.principal());
        assertEquals("prepare", context.operation());
        assertEquals(7L, context.connectionId());
        assertEquals(8L, context.statementId());
        assertNull(context.connectionString());
    }

    @Test
    void policyDenyConnectReturns42000OperationReply() throws Exception {
        Response response = runDenied(connectRequest(7, 5, "DSN=x"));
        assertEquals(7L, response.getRequestId());
        assertEquals(1, response.getProtocolVersion());
        OperationResponse operation = response.getOperation();
        assertFalse(operation.getSuccess());
        assertEquals(OperationStatus.OPERATION_STATUS_ERROR, operation.getStatus());
        assertEquals("42000", operation.getSqlState());
        assertEquals(DENIED, operation.getErrorMessage());
        assertEquals(0L, operation.getConnectionId());
        assertFalse(operation.hasResult());
        assertFalse(operation.hasPage());
    }

    @Test
    void policyDenyGetInfoReturns42000GetInfoReply() throws Exception {
        Response response = runDenied(getInfoRequest(8, 5));
        GetInfoResponse info = response.getGetInfo();
        assertFalse(info.getSuccess());
        assertEquals("42000", info.getSqlState());
        assertEquals(DENIED, info.getErrorMessage());
        assertEquals(GetInfoResponse.ValueCase.VALUE_NOT_SET, info.getValueCase());
    }

    @Test
    void policyDenyDescribeParamReturns42000DescribeParamReply() throws Exception {
        Response response = runDenied(describeParamRequest(9, 5, 6));
        DescribeParamResponse describe = response.getDescribeParam();
        assertFalse(describe.getSuccess());
        assertEquals("42000", describe.getSqlState());
        assertEquals(DENIED, describe.getErrorMessage());
        assertFalse(describe.hasParameter());
    }

    @Test
    void policyDenySetAttributeReturns42000AttributeReply() throws Exception {
        Response response = runDenied(setAttributeRequest(10, 5));
        AttributeResponse attribute = response.getAttribute();
        assertFalse(attribute.getSuccess());
        assertEquals(OperationStatus.OPERATION_STATUS_ERROR, attribute.getStatus());
        assertEquals("42000", attribute.getSqlState());
        assertEquals(DENIED, attribute.getErrorMessage());
        assertEquals(AttributeResponse.ValueCase.VALUE_NOT_SET, attribute.getValueCase());
    }

    @Test
    void policyDenyRefreshAuthReturns42000RefreshAuthReply() throws Exception {
        Response response = runDenied(refreshAuthRequest(11, 5));
        RefreshAuthResponse refresh = response.getRefreshAuth();
        assertFalse(refresh.getSuccess());
        assertEquals("42000", refresh.getSqlState());
        assertEquals(DENIED, refresh.getErrorMessage());
    }

    @Test
    void policyDenyBrowseConnectReturns42000BrowseConnectReply() throws Exception {
        Response response = runDenied(browseConnectRequest(12, 5));
        assertEquals(12L, response.getRequestId());
        assertEquals(Response.BodyCase.BROWSE_CONNECT, response.getBodyCase());
        BrowseConnectResponse browse = response.getBrowseConnect();
        assertFalse(browse.getSuccess());
        assertEquals("42000", browse.getSqlState());
        assertEquals(DENIED, browse.getErrorMessage());
        assertFalse(browse.getComplete());
        assertTrue(browse.getOutConnectionString().isEmpty());
        assertTrue(browse.getDiagnosticsList().isEmpty());
    }

    @Test
    void policyDenyBrowseConnectNeverExposesBasicMaterial() throws Exception {
        String sentinel = "browse-material-sentinel";
        RecordingPolicy policy = RecordingPolicy.denyAll();
        Request request = browseConnectRequest(
            15, 5,
            AuthMaterial.newBuilder()
                .setBasic(BasicAuth.newBuilder()
                    .setUser("alice")
                    .setPassword(sentinel))
                .build());
        PrintStream original = System.err;
        ByteArrayOutputStream captured = new ByteArrayOutputStream();
        System.setErr(new PrintStream(captured, true, StandardCharsets.UTF_8));
        Response response;
        try {
            response = runWithPolicy(
                TOKEN, policy, false, "sidecar", request).get(0);
        } finally {
            System.setErr(original);
        }
        BrowseConnectResponse browse = response.getBrowseConnect();
        assertFalse(browse.getSuccess());
        assertEquals("42000", browse.getSqlState());
        assertEquals(DENIED, browse.getErrorMessage());
        assertFalse(browse.getComplete());
        assertTrue(browse.getOutConnectionString().isEmpty());
        assertTrue(browse.getDiagnosticsList().isEmpty());
        RequestContext context = policy.contexts().get(0);
        assertEquals("browse_connect", context.operation());
        assertEquals("DSN=x", context.connectionString());
        assertFalse(context.toString().contains(sentinel));
        String audit = captured.toString(StandardCharsets.UTF_8);
        assertTrue(audit.contains("operation=browse_connect"));
        assertFalse(audit.contains(sentinel));
    }

    @Test
    void policyDeniesSetPosWith42000() throws Exception {
        RecordingPolicy policy = RecordingPolicy.denyAll();
        PrintStream original = System.err;
        ByteArrayOutputStream captured = new ByteArrayOutputStream();
        System.setErr(new PrintStream(captured, true, StandardCharsets.UTF_8));
        Response response;
        try {
            response = runWithPolicy(
                TOKEN, policy, false, "sidecar",
                setPosRequest(12, 5, 6)).get(0);
        } finally {
            System.setErr(original);
        }
        OperationResponse operation = response.getOperation();
        assertFalse(operation.getSuccess());
        assertEquals(OperationStatus.OPERATION_STATUS_ERROR, operation.getStatus());
        assertEquals("42000", operation.getSqlState());
        assertEquals(DENIED, operation.getErrorMessage());
        RequestContext context = policy.contexts().get(0);
        assertEquals("set_pos", context.operation());
        assertEquals(5L, context.connectionId());
        assertEquals(6L, context.statementId());
        String audit = captured.toString(StandardCharsets.UTF_8);
        assertTrue(audit.contains("operation=set_pos"));
        assertTrue(audit.contains("connection_id=5"));
        assertTrue(audit.contains("statement_id=6"));
    }

    @Test
    void policyDeniesMoreResultsWith42000() throws Exception {
        RecordingPolicy policy = RecordingPolicy.denyAll();
        PrintStream original = System.err;
        ByteArrayOutputStream captured = new ByteArrayOutputStream();
        System.setErr(new PrintStream(captured, true, StandardCharsets.UTF_8));
        Response response;
        try {
            response = runWithPolicy(
                TOKEN, policy, false, "sidecar",
                moreResultsRequest(13, 5, 6)).get(0);
        } finally {
            System.setErr(original);
        }
        OperationResponse operation = response.getOperation();
        assertFalse(operation.getSuccess());
        assertEquals(OperationStatus.OPERATION_STATUS_ERROR, operation.getStatus());
        assertEquals("42000", operation.getSqlState());
        assertEquals(DENIED, operation.getErrorMessage());
        RequestContext context = policy.contexts().get(0);
        assertEquals("more_results", context.operation());
        assertEquals(5L, context.connectionId());
        assertEquals(6L, context.statementId());
        String audit = captured.toString(StandardCharsets.UTF_8);
        assertTrue(audit.contains("operation=more_results"));
        assertTrue(audit.contains("connection_id=5"));
        assertTrue(audit.contains("statement_id=6"));
    }

    @Test
    void policyDeniesEnumerateWith42000() throws Exception {
        RecordingPolicy policy = RecordingPolicy.denyAll();
        PrintStream original = System.err;
        ByteArrayOutputStream captured = new ByteArrayOutputStream();
        System.setErr(new PrintStream(captured, true, StandardCharsets.UTF_8));
        Response response;
        try {
            response = runWithPolicy(
                TOKEN, policy, false, "sidecar",
                enumerateRequest(14, 5)).get(0);
        } finally {
            System.setErr(original);
        }
        EnumerateResponse enumerate = response.getEnumerate();
        assertTrue(enumerate.getSupported());
        assertFalse(enumerate.getSuccess());
        assertEquals("42000", enumerate.getSqlState());
        assertEquals(DENIED, enumerate.getErrorMessage());
        assertTrue(enumerate.getNamesList().isEmpty());
        assertFalse(enumerate.getTruncated());
        RequestContext context = policy.contexts().get(0);
        assertEquals("enumerate", context.operation());
        assertEquals(5L, context.connectionId());
        assertNull(context.statementId());
        String audit = captured.toString(StandardCharsets.UTF_8);
        assertTrue(audit.contains("operation=enumerate"));
        assertTrue(audit.contains("connection_id=5"));
        assertTrue(audit.contains("statement_id=-"));
    }

    @Test
    void policyRejectsABodyNotSetWithInvalidArgument() throws Exception {
        RecordingPolicy policy = RecordingPolicy.allowAll();
        GrpcTestSupport.TestSessionFactory factory =
            new GrpcTestSupport.TestSessionFactory();
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki();
                GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN, null, 0L, policy, "sidecar"),
                    factory);
                GrpcTestSupport.TestChannel channel =
                    GrpcTestSupport.channel(bound, pki)) {
            SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);
            Request empty = Request.newBuilder()
                .setProtocolVersion(1)
                .setRequestId(15)
                .build();
            PrintStream original = System.err;
            ByteArrayOutputStream captured = new ByteArrayOutputStream();
            System.setErr(new PrintStream(captured, true, StandardCharsets.UTF_8));
            StatusRuntimeException error;
            try {
                error = assertThrows(
                    StatusRuntimeException.class, () -> client.call(empty));
            } finally {
                System.setErr(original);
            }
            assertEquals(
                Status.Code.INVALID_ARGUMENT, error.getStatus().getCode());
            assertEquals(0, factory.metrics.calls.get());
            assertEquals(0, policy.consultations());
            assertFalse(captured.toString(StandardCharsets.UTF_8)
                .contains("authorization decision"));
        }
    }

    @Test
    void policyDenyLeavesTheSessionUsable() throws Exception {
        RecordingPolicy policy = RecordingPolicy.denying("connect");
        List<Response> responses = runWithPolicy(
            TOKEN,
            policy,
            false,
            "sidecar",
            connectRequest(5, 5, "DSN=x"),
            prepareRequest(5, 5, 9));
        assertFalse(responses.get(0).getOperation().getSuccess());
        assertEquals("42000", responses.get(0).getOperation().getSqlState());
        assertTrue(
            responses.get(1).getOperation().getSuccess(),
            "the next allowed governed call reuses the denied request id");
        assertEquals(2, policy.consultations());
    }

    @Test
    void exemptEntriesDispatchWithoutPolicy() throws Exception {
        RecordingPolicy policy = RecordingPolicy.allowAll();
        Request[] requests = {
            GrpcTestSupport.hello(1),
            GrpcTestSupport.allocEnv(2),
            GrpcTestSupport.freeEnv(3),
            Request.newBuilder()
                .setProtocolVersion(1)
                .setRequestId(4)
                .setSetEnvAttr(SetEnvAttrRequest.newBuilder())
                .build(),
            Request.newBuilder()
                .setProtocolVersion(1)
                .setRequestId(5)
                .setAllocConnect(AllocConnectRequest.newBuilder())
                .build(),
            Request.newBuilder()
                .setProtocolVersion(1)
                .setRequestId(6)
                .setDisconnect(DisconnectRequest.newBuilder())
                .build(),
            Request.newBuilder()
                .setProtocolVersion(1)
                .setRequestId(7)
                .setFreeConnect(FreeConnectRequest.newBuilder())
                .build(),
            Request.newBuilder()
                .setProtocolVersion(1)
                .setRequestId(8)
                .setFreeStmt(FreeStmtRequest.newBuilder())
                .build(),
            Request.newBuilder()
                .setProtocolVersion(1)
                .setRequestId(9)
                .setFreeCursor(FreeCursorRequest.newBuilder())
                .build(),
            Request.newBuilder()
                .setProtocolVersion(1)
                .setRequestId(10)
                .setAuthConfig(AuthConfigRequest.newBuilder())
                .build(),
            GrpcTestSupport.cancel(11, 99),
        };
        List<Response> responses = runWithPolicy(
            TOKEN, policy, false, "sidecar", requests);
        assertEquals(0, policy.consultations());
        assertTrue(policy.contexts().isEmpty());
        for (int index = 0; index < responses.size(); index++) {
            assertEquals(index + 1L, responses.get(index).getRequestId());
        }
    }

    @Test
    void withoutPolicyGovernedRequestsAreAllowed() throws Exception {
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki();
                GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN),
                    new GrpcTestSupport.TestSessionFactory());
                GrpcTestSupport.TestChannel channel =
                    GrpcTestSupport.channel(bound, pki)) {
            SidecarGrpc.SidecarBlockingStub client = channel.stub(TOKEN);
            // Warm the channel on an exempt entry before capturing stderr.
            client.call(GrpcTestSupport.hello(1));

            PrintStream original = System.err;
            ByteArrayOutputStream captured = new ByteArrayOutputStream();
            System.setErr(new PrintStream(captured, true, StandardCharsets.UTF_8));
            try {
                assertTrue(client.call(connectRequest(2, 5, "DSN=x"))
                    .getOperation().getSuccess());
                assertTrue(client.call(prepareRequest(3, 5, 9))
                    .getOperation().getSuccess());
                assertTrue(client.call(getInfoRequest(4, 5))
                    .getOperation().getSuccess());
            } finally {
                System.setErr(original);
            }
            assertEquals("", captured.toString(StandardCharsets.UTF_8));
        }
    }

    @Test
    void unauthenticatedCallNeverReachesThePolicy() throws Exception {
        RecordingPolicy policy = RecordingPolicy.allowAll();
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki();
                GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(pki, TOKEN, null, 0L, policy, "sidecar"),
                    new GrpcTestSupport.TestSessionFactory());
                GrpcTestSupport.TestChannel channel =
                    GrpcTestSupport.channel(bound, pki)) {
            StatusRuntimeException missing = assertThrows(
                StatusRuntimeException.class,
                () -> channel.stub(null)
                    .call(connectRequest(1, 5, "DSN=x")));
            assertEquals(
                Status.Code.UNAUTHENTICATED, missing.getStatus().getCode());
            StatusRuntimeException wrong = assertThrows(
                StatusRuntimeException.class,
                () -> channel.stub("wrong-token")
                    .call(connectRequest(2, 5, "DSN=x")));
            assertEquals(
                Status.Code.UNAUTHENTICATED, wrong.getStatus().getCode());
            assertEquals(0, policy.consultations());

            assertTrue(channel.stub(TOKEN)
                .call(connectRequest(3, 5, "DSN=x"))
                .getOperation().getSuccess());
            assertEquals(1, policy.consultations());
        }
    }

    @Test
    void policyPanicFailsClosed() throws Exception {
        RecordingPolicy policy = RecordingPolicy.panicking("connect");
        PrintStream original = System.err;
        ByteArrayOutputStream captured = new ByteArrayOutputStream();
        System.setErr(new PrintStream(captured, true, StandardCharsets.UTF_8));
        Response response;
        try {
            response = runWithPolicy(
                TOKEN, policy, false, "sidecar",
                connectRequest(7, 5, "DSN=x")).get(0);
        } finally {
            System.setErr(original);
        }
        OperationResponse operation = response.getOperation();
        assertFalse(operation.getSuccess());
        assertEquals(OperationStatus.OPERATION_STATUS_ERROR, operation.getStatus());
        assertEquals("42000", operation.getSqlState());
        assertEquals(DENIED, operation.getErrorMessage());
        String audit = captured.toString(StandardCharsets.UTF_8);
        assertTrue(audit.contains("decision=deny"));
        assertTrue(audit.contains("reason=policy panicked"));
        assertEquals(1, policy.consultations());
    }

    @Test
    void policyAuditLineIsFixedAndRedactsSecrets() {
        RequestContext context = new RequestContext(
            AuthMethod.BEARER_TOKEN_AND_MUTUAL_TLS,
            "cli ent\nname",
            "connect",
            7L,
            null,
            "DSN=sentinel;PWD=pem-key-bytes");
        String allow = AuditFormatter.formatAuditLine(Decision.allow(), context);
        assertEquals(
            "java-sidecar authorization decision=allow principal=cli?ent?name method=bearer_token+mutual_tls operation=connect connection_id=7 statement_id=- reason=-",
            allow);
        String deny = AuditFormatter.formatAuditLine(
            Decision.deny("denied\tfor\rreason"), context);
        assertEquals(
            "java-sidecar authorization decision=deny principal=cli?ent?name method=bearer_token+mutual_tls operation=connect connection_id=7 statement_id=- reason=denied?for?reason",
            deny);
        for (String secret : new String[] {
            "test-token", "DSN=sentinel", "pem-key-bytes", "BEGIN PRIVATE KEY",
        }) {
            assertFalse(allow.contains(secret));
            assertFalse(deny.contains(secret));
        }

        RequestContext empty = new RequestContext(
            AuthMethod.BEARER_TOKEN, "", "get_info", null, null, null);
        assertEquals(
            "java-sidecar authorization decision=allow principal=- method=bearer_token operation=get_info connection_id=- statement_id=- reason=-",
            AuditFormatter.formatAuditLine(Decision.allow(), empty));

        RequestContext longContext = new RequestContext(
            AuthMethod.MUTUAL_TLS,
            "p".repeat(200),
            "get_info",
            null,
            null,
            null);
        assertEquals(
            "java-sidecar authorization decision=deny principal="
                + "p".repeat(128)
                + " method=mutual_tls operation=get_info connection_id=- statement_id=- reason="
                + "r".repeat(128),
            AuditFormatter.formatAuditLine(
                Decision.deny("r".repeat(200)), longContext));
    }

    private static List<Response> runWithPolicy(
            String token,
            RecordingPolicy policy,
            boolean mutualTls,
            String principal,
            Request... requests) throws Exception {
        try (GrpcTestSupport.TestPki pki = new GrpcTestSupport.TestPki();
                GrpcTestSupport.TestPki client =
                    mutualTls ? new GrpcTestSupport.TestPki() : null) {
            try (GrpcServer.BoundServer bound = GrpcServer.bind(
                    GrpcTestSupport.config(
                        pki,
                        token,
                        mutualTls ? client.certPem : null,
                        0L,
                        policy,
                        principal),
                    new GrpcTestSupport.TestSessionFactory());
                    GrpcTestSupport.TestChannel channel =
                        GrpcTestSupport.channel(bound, pki, client)) {
                SidecarGrpc.SidecarBlockingStub stub = channel.stub(token);
                List<Response> responses = new ArrayList<>();
                for (Request request : requests) {
                    responses.add(stub.call(request));
                }
                return responses;
            }
        }
    }

    private static Response runDenied(Request request) throws Exception {
        return runWithPolicy(
            TOKEN, RecordingPolicy.denyAll(), false, "sidecar", request).get(0);
    }

    private static Request connectRequest(
            long requestId, long connectionId, String connectionString) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setConnect(ConnectRequest.newBuilder()
                .setConnectionId(connectionId)
                .setConnectionString(connectionString))
            .build();
    }

    private static Request prepareRequest(
            long requestId, long connectionId, long statementId) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setPrepare(PrepareRequest.newBuilder()
                .setConnectionId(connectionId)
                .setStatementId(statementId)
                .setQuery("SELECT 1"))
            .build();
    }

    private static Request getInfoRequest(long requestId, long connectionId) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setGetInfo(GetInfoRequest.newBuilder()
                .setConnectionId(connectionId)
                .setInfoType(6))
            .build();
    }

    private static Request describeParamRequest(
            long requestId, long connectionId, long statementId) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setDescribeParam(DescribeParamRequest.newBuilder()
                .setConnectionId(connectionId)
                .setStatementId(statementId)
                .setParameterNumber(1))
            .build();
    }

    private static Request setAttributeRequest(
            long requestId, long connectionId) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setSetAttribute(SetAttributeRequest.newBuilder()
                .setConnectionId(connectionId))
            .build();
    }

    private static Request refreshAuthRequest(
            long requestId, long connectionId) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setRefreshAuth(RefreshAuthRequest.newBuilder()
                .setConnectionId(connectionId))
            .build();
    }

    private static Request browseConnectRequest(
            long requestId, long connectionId) {
        return browseConnectRequest(requestId, connectionId, null);
    }

    private static Request browseConnectRequest(
            long requestId, long connectionId, AuthMaterial auth) {
        BrowseConnectRequest.Builder browse = BrowseConnectRequest.newBuilder()
            .setConnectionId(connectionId)
            .setInConnectionString("DSN=x");
        if (auth != null) {
            browse.setAuth(auth);
        }
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setBrowseConnect(browse)
            .build();
    }

    private static Request authConfigRequest(
            long requestId, long connectionId) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setAuthConfig(AuthConfigRequest.newBuilder()
                .setConnectionId(connectionId)
                .setConnectionString("DSN=x"))
            .build();
    }

    private static Request setPosRequest(
            long requestId, long connectionId, long statementId) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setSetPos(SetPosRequest.newBuilder()
                .setConnectionId(connectionId)
                .setStatementId(statementId)
                .setRowNumber(1)
                .setOperation(SetPosOperation.SET_POS_OPERATION_REFRESH))
            .build();
    }

    private static Request moreResultsRequest(
            long requestId, long connectionId, long statementId) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setMoreResults(MoreResultsRequest.newBuilder()
                .setConnectionId(connectionId)
                .setStatementId(statementId))
            .build();
    }

    private static Request enumerateRequest(long requestId, long connectionId) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setEnumerate(EnumerateRequest.newBuilder()
                .setConnectionId(connectionId)
                .setScope(EnumerateScope.ENUMERATE_SCOPE_DATABASES))
            .build();
    }

    private static final class RecordingPolicy implements AuthorizationPolicy {
        private final List<RequestContext> contexts =
            Collections.synchronizedList(new ArrayList<>());
        private final Set<String> deny;
        private final Set<String> panicOn;
        private final boolean denyAll;
        private final AtomicInteger consulted = new AtomicInteger();

        private RecordingPolicy(boolean denyAll, String[] deny, String[] panicOn) {
            this.denyAll = denyAll;
            this.deny = new HashSet<>(List.of(deny));
            this.panicOn = new HashSet<>(List.of(panicOn));
        }

        static RecordingPolicy allowAll() {
            return new RecordingPolicy(false, new String[0], new String[0]);
        }

        static RecordingPolicy denyAll() {
            return new RecordingPolicy(true, new String[0], new String[0]);
        }

        static RecordingPolicy denying(String... operations) {
            return new RecordingPolicy(false, operations, new String[0]);
        }

        static RecordingPolicy panicking(String... operations) {
            return new RecordingPolicy(
                false,
                new String[0],
                operations.length == 0
                    ? new String[] {"connect"}
                    : operations);
        }

        int consultations() {
            return consulted.get();
        }

        List<RequestContext> contexts() {
            synchronized (contexts) {
                return new ArrayList<>(contexts);
            }
        }

        @Override
        public Decision decide(RequestContext context) {
            consulted.incrementAndGet();
            contexts.add(context);
            if (panicOn.contains(context.operation())) {
                throw new IllegalStateException("test policy panic");
            }
            return denyAll || deny.contains(context.operation())
                ? Decision.deny("policy denial")
                : Decision.allow();
        }
    }
}
