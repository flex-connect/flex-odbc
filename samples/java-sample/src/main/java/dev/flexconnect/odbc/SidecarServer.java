package dev.flexconnect.odbc;

import com.google.protobuf.InvalidProtocolBufferException;
import dev.flexconnect.odbc.proto.HelloResponse;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.proto.Page;
import dev.flexconnect.odbc.proto.Request;
import dev.flexconnect.odbc.proto.Response;
import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/** Serves the versioned protocol over stdin/stdout. */
public final class SidecarServer {
    public static final int PROTOCOL_VERSION = 1;
    private static final int MAX_FRAME_BYTES = 64 * 1024 * 1024;

    private SidecarServer() {
    }

    /** A handled request: the response body and whether to stop serving. */
    public static final class Result {
        private final Response response;
        private final boolean close;

        Result(Response response, boolean close) {
            this.response = response;
            this.close = close;
        }

        public Response response() {
            return response;
        }

        public boolean close() {
            return close;
        }
    }

    static OperationResponse success(long connectionId) {
        return OperationResponse.newBuilder()
            .setSuccess(true)
            .setConnectionId(connectionId)
            .build();
    }

    static OperationResponse success(
        long connectionId, dev.flexconnect.odbc.proto.Result result, Page page) {
        return OperationResponse.newBuilder()
            .setSuccess(true)
            .setConnectionId(connectionId)
            .setResult(result)
            .setPage(page)
            .build();
    }

    static OperationResponse successWithPage(long connectionId, Page page) {
        return OperationResponse.newBuilder()
            .setSuccess(true)
            .setConnectionId(connectionId)
            .setPage(page)
            .build();
    }

    static OperationResponse failure(String sqlState, String message) {
        return OperationResponse.newBuilder()
            .setSuccess(false)
            .setSqlState(sqlState)
            .setErrorMessage(message)
            .build();
    }

    public static Result handle(Request request, SidecarBackend backend) {
        if (request.getProtocolVersion() != PROTOCOL_VERSION) {
            return new Result(
                operation(request.getRequestId(), failure("08001", "unsupported protocol version")),
                true);
        }

        Response.Builder response = Response.newBuilder()
            .setProtocolVersion(PROTOCOL_VERSION)
            .setRequestId(request.getRequestId());

        switch (request.getBodyCase()) {
            case HELLO:
                response.setHello(HelloResponse.newBuilder()
                    .setVersion(PROTOCOL_VERSION)
                    .setImplementation("java-sidecar")
                    .build());
                return new Result(response.build(), false);
            case ALLOC_ENV:
                response.setOperation(backend.allocEnv());
                return new Result(response.build(), false);
            case FREE_ENV:
                response.setOperation(backend.freeEnv());
                return new Result(response.build(), true);
            case SET_ENV_ATTR:
                response.setOperation(backend.setEnvAttr(
                    request.getSetEnvAttr().getAttribute(),
                    request.getSetEnvAttr().getValue()));
                return new Result(response.build(), false);
            case ALLOC_CONNECT:
                response.setOperation(backend.allocConnect());
                return new Result(response.build(), false);
            case CONNECT:
                response.setOperation(backend.connect(
                    request.getConnect().getConnectionId(),
                    request.getConnect().getConnectionString()));
                return new Result(response.build(), false);
            case DISCONNECT:
                response.setOperation(backend.disconnect(request.getDisconnect().getConnectionId()));
                return new Result(response.build(), false);
            case FREE_CONNECT:
                response.setOperation(backend.freeConnect(request.getFreeConnect().getConnectionId()));
                return new Result(response.build(), false);
            case FREE_STMT:
                response.setOperation(backend.freeStmt(
                    request.getFreeStmt().getConnectionId(),
                    request.getFreeStmt().getStatementId()));
                return new Result(response.build(), false);
            case EXEC_DIRECT:
                response.setOperation(backend.execDirect(
                    request.getExecDirect().getConnectionId(),
                    request.getExecDirect().getStatementId(),
                    request.getExecDirect().getQuery(),
                    request.getExecDirect().getMaxRows()));
                return new Result(response.build(), false);
            case FETCH:
                response.setOperation(backend.fetch(
                    request.getFetch().getConnectionId(),
                    request.getFetch().getStatementId(),
                    request.getFetch().getMaxRows()));
                return new Result(response.build(), false);
            case PREPARE:
            case EXECUTE:
                return new Result(
                    operation(request.getRequestId(), failure("HY010", "not implemented")),
                    false);
            case BODY_NOT_SET:
            default:
                return new Result(
                    operation(request.getRequestId(), failure("08001", "request had no body")),
                    true);
        }
    }

    public static void main(String[] args) throws IOException {
        SidecarBackend backend;
        try {
            backend = CsvBackend.loadFromEnvironment();
        } catch (RuntimeException ex) {
            System.err.println("Java sidecar: " + ex.getMessage());
            System.exit(1);
            return;
        }

        System.err.println("Java sidecar started. Waiting for commands...");

        InputStream input = new BufferedInputStream(System.in);
        OutputStream output = new BufferedOutputStream(System.out);

        while (true) {
            byte[] frame = readFrame(input);
            if (frame == null) {
                break;
            }

            Request request;
            try {
                request = Request.parseFrom(frame);
            } catch (InvalidProtocolBufferException ex) {
                System.err.println("Could not decode the request: " + ex.getMessage());
                break;
            }

            Result result = handle(request, backend);
            writeFrame(output, result.response());
            if (result.close()) {
                break;
            }
        }

        System.err.println("Java sidecar exiting.");
    }

    private static Response operation(long requestId, OperationResponse operation) {
        return Response.newBuilder()
            .setProtocolVersion(PROTOCOL_VERSION)
            .setRequestId(requestId)
            .setOperation(operation)
            .build();
    }

    private static byte[] readFrame(InputStream input) throws IOException {
        byte[] lengthBytes = new byte[4];
        if (!readExactly(input, lengthBytes)) {
            return null;
        }

        int length = (lengthBytes[0] & 0xFF)
            | ((lengthBytes[1] & 0xFF) << 8)
            | ((lengthBytes[2] & 0xFF) << 16)
            | ((lengthBytes[3] & 0xFF) << 24);
        if (length <= 0 || length > MAX_FRAME_BYTES) {
            System.err.println("Invalid frame length: " + length);
            return null;
        }

        byte[] payload = new byte[length];
        if (!readExactly(input, payload)) {
            return null;
        }
        return payload;
    }

    private static boolean readExactly(InputStream input, byte[] buffer) throws IOException {
        int offset = 0;
        while (offset < buffer.length) {
            int read = input.read(buffer, offset, buffer.length - offset);
            if (read < 0) {
                return false;
            }
            offset += read;
        }
        return true;
    }

    private static void writeFrame(OutputStream output, Response response) throws IOException {
        byte[] payload = response.toByteArray();
        int length = payload.length;
        byte[] prefix = new byte[] {
            (byte) length,
            (byte) (length >>> 8),
            (byte) (length >>> 16),
            (byte) (length >>> 24),
        };
        output.write(prefix);
        output.write(payload);
        output.flush();
    }
}
