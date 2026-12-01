package dev.flexconnect.odbc;

import dev.flexconnect.odbc.proto.AllocEnvRequest;
import dev.flexconnect.odbc.proto.ExecDirectRequest;
import dev.flexconnect.odbc.proto.FetchRequest;
import dev.flexconnect.odbc.proto.FreeEnvRequest;
import dev.flexconnect.odbc.proto.HelloRequest;
import dev.flexconnect.odbc.proto.PrepareRequest;
import dev.flexconnect.odbc.proto.Request;
import dev.flexconnect.odbc.proto.Response;
import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

class SidecarServerTest {
    @Test
    void helloUsesProtocolVersionOne() {
        DemoBackend backend = new DemoBackend();
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(5)
            .setHello(HelloRequest.getDefaultInstance())
            .build();

        SidecarServer.Result result = SidecarServer.handle(request, backend);

        assertFalse(result.close());
        assertEquals(Response.BodyCase.HELLO, result.response().getBodyCase());
        assertEquals(1, result.response().getHello().getVersion());
        assertEquals(5L, result.response().getRequestId());
    }

    @Test
    void rejectsWrongProtocolVersionAndCloses() {
        DemoBackend backend = new DemoBackend();
        Request request = Request.newBuilder()
            .setProtocolVersion(2)
            .setRequestId(6)
            .setHello(HelloRequest.getDefaultInstance())
            .build();

        SidecarServer.Result result = SidecarServer.handle(request, backend);

        assertTrue(result.close());
        assertEquals(Response.BodyCase.OPERATION, result.response().getBodyCase());
        assertFalse(result.response().getOperation().getSuccess());
        assertEquals("08001", result.response().getOperation().getSqlState());
    }

    @Test
    void freeEnvClosesTheSidecar() {
        DemoBackend backend = new DemoBackend();
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(7)
            .setFreeEnv(FreeEnvRequest.getDefaultInstance())
            .build();

        SidecarServer.Result result = SidecarServer.handle(request, backend);

        assertTrue(result.close());
        assertTrue(result.response().getOperation().getSuccess());
    }

    @Test
    void dispatchesAllocEnv() {
        DemoBackend backend = new DemoBackend();
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(8)
            .setAllocEnv(AllocEnvRequest.getDefaultInstance())
            .build();

        SidecarServer.Result result = SidecarServer.handle(request, backend);

        assertFalse(result.close());
        assertTrue(result.response().getOperation().getSuccess());
    }

    @Test
    void dispatchesExecDirect() {
        DemoBackend backend = new DemoBackend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(9)
            .setExecDirect(ExecDirectRequest.newBuilder()
                .setConnectionId(connectionId)
                .setStatementId(1)
                .setQuery("select 1")
                .setMaxRows(0))
            .build();

        SidecarServer.Result result = SidecarServer.handle(request, backend);

        assertFalse(result.close());
        assertTrue(result.response().getOperation().getSuccess());
        assertEquals(1, result.response().getOperation().getResult().getColumnsCount());
        assertEquals(6, result.response().getOperation().getPage().getRowsCount());
    }

    @Test
    void dispatchesFetch() {
        DemoBackend backend = new DemoBackend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(11)
            .setFetch(FetchRequest.newBuilder()
                .setConnectionId(connectionId)
                .setStatementId(1)
                .setMaxRows(0))
            .build();

        SidecarServer.Result result = SidecarServer.handle(request, backend);

        assertFalse(result.close());
        assertTrue(result.response().getOperation().getSuccess());
        assertTrue(result.response().getOperation().getPage().getRowsList().isEmpty());
    }

    @Test
    void rejectsPrepareAsNotImplemented() {
        DemoBackend backend = new DemoBackend();
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(10)
            .setPrepare(PrepareRequest.newBuilder()
                .setConnectionId(1)
                .setStatementId(1)
                .setQuery("select 1"))
            .build();

        SidecarServer.Result result = SidecarServer.handle(request, backend);

        assertFalse(result.close());
        assertFalse(result.response().getOperation().getSuccess());
        assertEquals("HY010", result.response().getOperation().getSqlState());
    }
}
