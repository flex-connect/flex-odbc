package dev.flexconnect.odbc.server;

import dev.flexconnect.odbc.server.GrpcConfig.GrpcServerConfig;
import dev.flexconnect.odbc.server.GrpcSession.SessionFactory;
import dev.flexconnect.odbc.server.GrpcSession.SessionHandler;
import dev.flexconnect.odbc.server.GrpcSession.SessionSlot;
import io.grpc.Attributes;
import io.grpc.Server;
import io.grpc.ServerInterceptors;
import io.grpc.ServerTransportFilter;
import io.grpc.netty.shaded.io.grpc.netty.NettyServerBuilder;
import io.grpc.netty.shaded.io.netty.handler.ssl.SslContext;
import io.grpc.netty.shaded.io.netty.util.ReferenceCountUtil;
import java.io.IOException;
import java.net.InetSocketAddress;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;

/** The TLS listener, per-channel session, and shutdown. */
public final class GrpcServer {
    /** The transport attribute naming a connection's session. */
    static final Attributes.Key<String> SESSION_ID =
        Attributes.Key.create("flex-sidecar-session-id");

    private GrpcServer() {
    }

    /** The live session for each accepted channel, keyed by a per-channel id. */
    static final class SessionRegistry {
        private final ConcurrentHashMap<String, SessionSlot> sessions =
            new ConcurrentHashMap<>();

        int count() {
            return sessions.size();
        }

        void put(String id, SessionSlot slot) {
            sessions.put(id, slot);
        }

        SessionSlot remove(String id) {
            return sessions.remove(id);
        }

        SessionSlot get(String id) {
            return sessions.get(id);
        }
    }

    /** A validated configuration bound to a live TLS listener. */
    public static final class BoundServer implements AutoCloseable {
        private final Server server;
        private final SessionRegistry registry;
        private final ExecutorService handlerExecutor;
        private final SslContext sslContext;
        private final GrpcServerConfig config;

        private BoundServer(
                Server server,
                SessionRegistry registry,
                ExecutorService handlerExecutor,
                SslContext sslContext,
                GrpcServerConfig config) {
            this.server = server;
            this.registry = registry;
            this.handlerExecutor = handlerExecutor;
            this.sslContext = sslContext;
            this.config = config;
        }

        /** The bound address, including an ephemeral port. */
        public String localAddress() {
            String host = config.bind().getHostString();
            String printable = host.contains(":") ? "[" + host + "]" : host;
            return printable + ":" + server.getPort();
        }

        /** The bound port, including an ephemeral port. */
        public int port() {
            return server.getPort();
        }

        /** Accepted channels that are still open. */
        public int liveConnections() {
            return registry.count();
        }

        /** Wait until shutdown, then close every live session. */
        public void serve() throws InterruptedException {
            server.awaitTermination();
        }

        /** Stop the listener and wait for every live session to close. */
        public void stop() {
            server.shutdown();
            try {
                if (!server.awaitTermination(5, TimeUnit.SECONDS)) {
                    server.shutdownNow();
                    server.awaitTermination(1, TimeUnit.SECONDS);
                }
            } catch (InterruptedException ex) {
                server.shutdownNow();
                Thread.currentThread().interrupt();
            }
            handlerExecutor.shutdownNow();
            ReferenceCountUtil.release(sslContext);
            if (config.token() != null) {
                config.token().clear();
            }
            config.tls().clear();
        }

        @Override
        public void close() {
            stop();
        }
    }

    /**
     * Validate before binding, start the TLS listener, and expose the bound
     * address and live-connection count.
     */
    public static BoundServer bind(GrpcServerConfig config, SessionFactory factory) {
        config.validate();
        SslContext sslContext = config.buildSslContext();
        SessionRegistry registry = new SessionRegistry();
        ExecutorService handlerExecutor = Executors.newCachedThreadPool(task -> {
            Thread thread = new Thread(task, "flex-grpc-handler");
            thread.setDaemon(true);
            return thread;
        });
        try {
            GrpcService service = new GrpcService(
                handlerExecutor,
                config.policy(),
                config.principal(),
                authMethod(config));
            NettyServerBuilder builder = NettyServerBuilder
                .forAddress(config.bind())
                .sslContext(sslContext)
                .maxInboundMessageSize(GrpcConfig.MAX_MESSAGE_SIZE)
                .addService(ServerInterceptors.intercept(
                    service,
                    new GrpcService.SidecarInterceptor(config.token(), registry)))
                .addTransportFilter(new SessionTransportFilter(registry, factory));
            if (config.idleTimeoutMs() > 0) {
                builder.maxConnectionIdle(config.idleTimeoutMs(), TimeUnit.MILLISECONDS);
            }
            Server server = builder.build().start();
            return new BoundServer(server, registry, handlerExecutor, sslContext, config);
        } catch (IOException ex) {
            handlerExecutor.shutdownNow();
            ReferenceCountUtil.release(sslContext);
            throw new GrpcConfig.GrpcConfigException(
                "could not bind " + config.bind() + ": " + ex.getMessage());
        }
    }

    /** Derive the listener's authentication method from its credentials. */
    private static AuthMethod authMethod(GrpcServerConfig config) {
        boolean hasToken = config.token() != null;
        boolean hasClientCa = config.tls().clientCaPem() != null;
        if (hasToken && hasClientCa) {
            return AuthMethod.BEARER_TOKEN_AND_MUTUAL_TLS;
        }
        return hasToken ? AuthMethod.BEARER_TOKEN : AuthMethod.MUTUAL_TLS;
    }

    /** Creates one session per accepted channel and cleans it up on close. */
    private static final class SessionTransportFilter extends ServerTransportFilter {
        private final SessionRegistry registry;
        private final SessionFactory factory;

        private SessionTransportFilter(SessionRegistry registry, SessionFactory factory) {
            this.registry = registry;
            this.factory = factory;
        }

        @Override
        public Attributes transportReady(Attributes transportAttrs) {
            SessionHandler handler;
            try {
                handler = factory.create();
            } catch (RuntimeException ex) {
                System.err.println(
                    "java-sidecar: session creation failed: " + ex.getMessage());
                throw ex;
            }
            String id = UUID.randomUUID().toString();
            registry.put(id, new SessionSlot(handler));
            return transportAttrs.toBuilder().set(SESSION_ID, id).build();
        }

        @Override
        public void transportTerminated(Attributes transportAttrs) {
            if (transportAttrs == null) {
                return;
            }
            String id = transportAttrs.get(SESSION_ID);
            if (id == null) {
                return;
            }
            SessionSlot slot = registry.remove(id);
            if (slot != null) {
                slot.closeOnce();
            }
        }
    }
}
