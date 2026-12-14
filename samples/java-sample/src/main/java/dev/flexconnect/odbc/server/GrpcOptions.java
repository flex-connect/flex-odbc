package dev.flexconnect.odbc.server;

import dev.flexconnect.odbc.backend.CsvBackend;
import dev.flexconnect.odbc.backend.H2Backend;
import dev.flexconnect.odbc.controller.RequestRouter;
import dev.flexconnect.odbc.controller.RoutingResult;
import dev.flexconnect.odbc.controller.SessionBackend;
import dev.flexconnect.odbc.model.CancelToken;
import dev.flexconnect.odbc.proto.Request;
import dev.flexconnect.odbc.server.GrpcConfig.AuthToken;
import dev.flexconnect.odbc.server.GrpcConfig.GrpcConfigException;
import dev.flexconnect.odbc.server.GrpcConfig.GrpcServerConfig;
import dev.flexconnect.odbc.server.GrpcConfig.TlsIdentity;
import dev.flexconnect.odbc.server.GrpcSession.SessionFactory;
import dev.flexconnect.odbc.server.GrpcSession.SessionHandler;
import dev.flexconnect.odbc.server.GrpcSession.SessionReply;
import java.io.IOException;
import java.net.InetSocketAddress;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Locale;

/** The parsed command line and the sample server glue. */
public final class GrpcOptions {
    private static final String DEFAULT_BIND = "127.0.0.1:8443";

    private static final String USAGE =
        "usage: java-sidecar --tls-cert <PEM> --tls-key <PEM>\n"
        + "           [--bind <ADDR>] [--client-ca <PEM>] [--token-file <PATH>]\n"
        + "           [--idle-timeout-ms <N>] [--principal <NAME>]";

    private GrpcOptions() {
    }

    /** The parsed server flags. Paths are not read here. */
    public record Options(
        InetSocketAddress bind,
        Path tlsCert,
        Path tlsKey,
        Path clientCa,
        Path tokenFile,
        long idleTimeoutMs,
        String principal) {
    }

    /** Parse the flags. Throws {@link GrpcUsageException} on a usage error. */
    public static Options parse(String[] args) {
        InetSocketAddress bind = null;
        Path tlsCert = null;
        Path tlsKey = null;
        Path clientCa = null;
        Path tokenFile = null;
        long idleTimeoutMs = GrpcConfig.DEFAULT_IDLE_TIMEOUT_MS;
        String principal = "sidecar";

        int index = 0;
        while (index < args.length) {
            String flag = args[index];
            if (index + 1 >= args.length) {
                throw new GrpcUsageException(flag + " requires a value");
            }
            String value = args[index + 1];
            switch (flag) {
                case "--tls-cert":
                    tlsCert = Path.of(value);
                    break;
                case "--tls-key":
                    tlsKey = Path.of(value);
                    break;
                case "--client-ca":
                    clientCa = Path.of(value);
                    break;
                case "--token-file":
                    tokenFile = Path.of(value);
                    break;
                case "--bind":
                    bind = parseBind(value);
                    break;
                case "--idle-timeout-ms":
                    try {
                        idleTimeoutMs = Long.parseLong(value);
                    } catch (NumberFormatException ex) {
                        throw new GrpcUsageException(
                            "invalid --idle-timeout-ms value: " + value);
                    }
                    if (idleTimeoutMs < 0) {
                        throw new GrpcUsageException(
                            "invalid --idle-timeout-ms value: " + value);
                    }
                    break;
                case "--principal":
                    principal = value;
                    break;
                default:
                    throw new GrpcUsageException("unknown flag: " + flag);
            }
            index += 2;
        }

        if (tlsCert == null) {
            throw new GrpcUsageException("--tls-cert is required");
        }
        if (tlsKey == null) {
            throw new GrpcUsageException("--tls-key is required");
        }
        if (clientCa == null && tokenFile == null) {
            throw new GrpcUsageException(
                "at least one of --client-ca or --token-file is required");
        }

        return new Options(
            bind == null ? parseBind(DEFAULT_BIND) : bind,
            tlsCert,
            tlsKey,
            clientCa,
            tokenFile,
            idleTimeoutMs,
            principal);
    }

    /** Serve the sample over gRPC until the process ends. */
    public static int run(String[] args, SessionFactory factory) {
        try {
            Options options = parse(args);
            byte[] certPem = readFile(options.tlsCert());
            byte[] keyPem = readFile(options.tlsKey());
            byte[] clientCaPem = options.clientCa() == null
                ? null
                : readFile(options.clientCa());
            AuthToken token = options.tokenFile() == null
                ? null
                : AuthToken.fromFirstLine(readFile(options.tokenFile()));

            GrpcServerConfig config = new GrpcServerConfig(
                options.bind(),
                new TlsIdentity(certPem, keyPem, clientCaPem),
                token,
                options.idleTimeoutMs(),
                null,
                options.principal());
            try (GrpcServer.BoundServer bound =
                    GrpcServer.bind(config, factory)) {
                System.err.println(
                    "java-sidecar: grpc listening on " + bound.localAddress());
                bound.serve();
            }
            return 0;
        } catch (GrpcUsageException ex) {
            System.err.println(ex.getMessage());
            System.err.println(USAGE);
            return 2;
        } catch (GrpcConfigException ex) {
            System.err.println(ex.getMessage());
            return 2;
        } catch (InterruptedException ex) {
            Thread.currentThread().interrupt();
            return 1;
        } catch (RuntimeException ex) {
            System.err.println("java-sidecar: " + ex.getMessage());
            return 1;
        }
    }

    private static byte[] readFile(Path path) {
        try {
            return Files.readAllBytes(path);
        } catch (IOException ex) {
            throw new GrpcUsageException(
                "could not read " + path + ": " + ex.getMessage());
        }
    }

    private static InetSocketAddress parseBind(String value) {
        int colon = value.lastIndexOf(':');
        if (colon <= 0 || colon == value.length() - 1) {
            throw new GrpcUsageException("invalid --bind address: " + value);
        }
        String host = value.substring(0, colon);
        if (host.startsWith("[") && host.endsWith("]")) {
            host = host.substring(1, host.length() - 1);
        }
        int port;
        try {
            port = Integer.parseInt(value.substring(colon + 1));
        } catch (NumberFormatException ex) {
            throw new GrpcUsageException("invalid --bind address: " + value);
        }
        if (port < 0 || port > 65535) {
            throw new GrpcUsageException("invalid --bind address: " + value);
        }
        return new InetSocketAddress(host, port);
    }

    /**
     * Select the backend factory from {@code FLEX_ODBC_SAMPLE_BACKEND}: unset,
     * blank, or {@code h2} is H2 (the shipped default); {@code csv} is CSV;
     * anything else is a usage error. The fixture is read lazily in
     * {@code create()}, never here.
     */
    public static SessionFactory sessionFactory(String backend) {
        return sessionFactory(backend, null);
    }

    /**
     * The data-injected selector used by the tests. A null {@code dataDir}
     * reads the environment inside {@code create()}.
     */
    static SessionFactory sessionFactory(String backend, Path dataDir) {
        String selected = backend == null ? "" : backend.trim().toLowerCase(Locale.ROOT);
        if (selected.isEmpty() || selected.equals("h2")) {
            return () -> new RouterSession(dataDir == null
                ? H2Backend.loadFromEnvironment()
                : H2Backend.load(dataDir));
        }
        if (selected.equals("csv")) {
            return () -> new RouterSession(dataDir == null
                ? CsvBackend.loadFromEnvironment()
                : CsvBackend.load(dataDir));
        }
        throw new GrpcUsageException(
            "unknown FLEX_ODBC_SAMPLE_BACKEND value: " + backend);
    }

    /** A command-line usage error: a stderr message and a non-zero exit. */
    public static final class GrpcUsageException extends RuntimeException {
        public GrpcUsageException(String message) {
            super(message);
        }
    }

    /** One channel's application session over the unchanged router. */
    private static final class RouterSession implements SessionHandler {
        private final SessionBackend backend;

        private RouterSession(SessionBackend backend) {
            this.backend = backend;
        }

        @Override
        public SessionReply call(Request request, CancelToken cancel) {
            RoutingResult result = RequestRouter.route(request, backend, cancel);
            return new SessionReply(result.response(), result.close());
        }

        @Override
        public void close() {
            backend.freeEnv();
        }
    }
}
