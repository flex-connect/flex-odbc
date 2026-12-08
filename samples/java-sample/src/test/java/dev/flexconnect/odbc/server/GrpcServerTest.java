package dev.flexconnect.odbc.server;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import dev.flexconnect.odbc.proto.Response;
import dev.flexconnect.odbc.proto.SidecarGrpc;
import dev.flexconnect.odbc.server.GrpcConfig.AuthToken;
import dev.flexconnect.odbc.server.GrpcConfig.GrpcConfigException;
import dev.flexconnect.odbc.server.GrpcConfig.GrpcServerConfig;
import dev.flexconnect.odbc.server.GrpcConfig.TlsIdentity;
import dev.flexconnect.odbc.server.GrpcOptions.GrpcUsageException;
import io.grpc.Status;
import io.grpc.StatusRuntimeException;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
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
    void grpcFlagsRequireTlsAndCredential() {
        assertTrue(GrpcOptions.isGrpcRequested(new String[] {"--grpc"}));
        assertTrue(GrpcOptions.isGrpcRequested(
            new String[] {"--odbc", "--grpc"}));
        assertFalse(GrpcOptions.isGrpcRequested(new String[] {"--odbc"}));
        assertThrows(GrpcUsageException.class,
            () -> GrpcOptions.parse(new String[] {"--grpc"}));
        assertThrows(GrpcUsageException.class,
            () -> GrpcOptions.parse(new String[] {
                "--grpc", "--tls-cert", "cert.pem", "--tls-key", "key.pem",
            }));
        assertThrows(GrpcUsageException.class,
            () -> GrpcOptions.parse(new String[] {
                "--grpc", "--tls-cert", "cert.pem", "--tls-key", "key.pem",
                "--unknown", "value",
            }));
        assertThrows(GrpcUsageException.class,
            () -> GrpcOptions.parse(new String[] {"--grpc", "--tls-cert"}));
        assertThrows(GrpcUsageException.class,
            () -> GrpcOptions.parse(new String[] {"--odbc", "--grpc"}));

        GrpcOptions.Options parsed = GrpcOptions.parse(new String[] {
            "--grpc",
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
            "--grpc", "--tls-cert", "cert.pem", "--tls-key", "key.pem",
            "--token-file", "token",
        });
        assertEquals(8443, defaults.bind().getPort());
        assertEquals(300_000L, defaults.idleTimeoutMs());
    }
}
