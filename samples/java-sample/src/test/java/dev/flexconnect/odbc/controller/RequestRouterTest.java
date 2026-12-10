package dev.flexconnect.odbc.controller;

import dev.flexconnect.odbc.backend.CsvBackend;
import dev.flexconnect.odbc.proto.AllocEnvRequest;
import dev.flexconnect.odbc.proto.Cell;
import dev.flexconnect.odbc.proto.DescribeParamRequest;
import dev.flexconnect.odbc.proto.ExecDirectRequest;
import dev.flexconnect.odbc.proto.ExecuteRequest;
import dev.flexconnect.odbc.proto.FetchRequest;
import dev.flexconnect.odbc.proto.FreeEnvRequest;
import dev.flexconnect.odbc.proto.GetColumnsRequest;
import dev.flexconnect.odbc.proto.GetInfoRequest;
import dev.flexconnect.odbc.proto.GetTablesRequest;
import dev.flexconnect.odbc.proto.HelloRequest;
import dev.flexconnect.odbc.proto.OAuth2Auth;
import dev.flexconnect.odbc.proto.PrepareRequest;
import dev.flexconnect.odbc.proto.RefreshAuthRequest;
import dev.flexconnect.odbc.proto.Parameter;
import dev.flexconnect.odbc.proto.Request;
import dev.flexconnect.odbc.proto.Response;
import dev.flexconnect.odbc.proto.Value;
import dev.flexconnect.odbc.support.TestData;
import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

class RequestRouterTest {
    @Test
    void helloUsesProtocolVersionOne() {
        CsvBackend backend = TestData.backend();
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(5)
            .setHello(HelloRequest.getDefaultInstance())
            .build();

        RoutingResult result = RequestRouter.route(request, backend);

        assertFalse(result.close());
        assertEquals(Response.BodyCase.HELLO, result.response().getBodyCase());
        assertEquals(1, result.response().getHello().getVersion());
        assertEquals(5L, result.response().getRequestId());
        assertTrue(result.response().getHello().getSupportsAuthRefresh());
    }

    @Test
    void dispatchesRefreshAuthToItsOwnReplyBody() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(17)
            .setRefreshAuth(RefreshAuthRequest.newBuilder()
                .setConnectionId(connectionId)
                .setAuth(OAuth2Auth.newBuilder()
                    .setAccessToken("refreshed")
                    .setTokenType("Bearer")))
            .build();

        RoutingResult result = RequestRouter.route(request, backend);

        assertFalse(result.close());
        assertEquals(Response.BodyCase.REFRESH_AUTH, result.response().getBodyCase());
        assertTrue(result.response().getRefreshAuth().getSuccess());
    }

    @Test
    void refreshAuthReplyCarriesTheRejectionState() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(18)
            .setRefreshAuth(RefreshAuthRequest.newBuilder()
                .setConnectionId(connectionId)
                .setAuth(OAuth2Auth.newBuilder()
                    .setAccessToken("")
                    .setTokenType("Bearer")))
            .build();

        RoutingResult result = RequestRouter.route(request, backend);

        assertFalse(result.close());
        assertEquals(Response.BodyCase.REFRESH_AUTH, result.response().getBodyCase());
        assertFalse(result.response().getRefreshAuth().getSuccess());
        assertEquals("HY000", result.response().getRefreshAuth().getSqlState());
    }

    @Test
    void rejectsWrongProtocolVersionAndCloses() {
        CsvBackend backend = TestData.backend();
        Request request = Request.newBuilder()
            .setProtocolVersion(2)
            .setRequestId(6)
            .setHello(HelloRequest.getDefaultInstance())
            .build();

        RoutingResult result = RequestRouter.route(request, backend);

        assertTrue(result.close());
        assertEquals(Response.BodyCase.OPERATION, result.response().getBodyCase());
        assertFalse(result.response().getOperation().getSuccess());
        assertEquals("08001", result.response().getOperation().getSqlState());
    }

    @Test
    void freeEnvClosesTheSidecar() {
        CsvBackend backend = TestData.backend();
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(7)
            .setFreeEnv(FreeEnvRequest.getDefaultInstance())
            .build();

        RoutingResult result = RequestRouter.route(request, backend);

        assertTrue(result.close());
        assertTrue(result.response().getOperation().getSuccess());
    }

    @Test
    void dispatchesAllocEnv() {
        CsvBackend backend = TestData.backend();
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(8)
            .setAllocEnv(AllocEnvRequest.getDefaultInstance())
            .build();

        RoutingResult result = RequestRouter.route(request, backend);

        assertFalse(result.close());
        assertTrue(result.response().getOperation().getSuccess());
    }

    @Test
    void dispatchesExecDirect() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(9)
            .setExecDirect(ExecDirectRequest.newBuilder()
                .setConnectionId(connectionId)
                .setStatementId(1)
                .setQuery("select customer_id from customers order by customer_id")
                .setMaxRows(0))
            .build();

        RoutingResult result = RequestRouter.route(request, backend);

        assertFalse(result.close());
        assertTrue(result.response().getOperation().getSuccess());
        assertEquals(1, result.response().getOperation().getResult().getColumnsCount());
        assertEquals(2, result.response().getOperation().getPage().getRowsCount());
        assertTrue(result.response().getOperation().getPage().getHasMore());
    }

    @Test
    void dispatchesExecDirectParameters() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(10)
            .setExecDirect(ExecDirectRequest.newBuilder()
                .setConnectionId(connectionId)
                .setStatementId(1)
                .setQuery("select name from customers where customer_id = ?")
                .addParameters(Parameter.newBuilder()
                    .setNumber(1)
                    .setSqlType(4)
                    .setValue(Cell.newBuilder()
                        .setNull(false)
                        .setValue(Value.newBuilder().setInteger(2))))
                .setMaxRows(0))
            .build();

        RoutingResult result = RequestRouter.route(request, backend);

        assertFalse(result.close());
        assertTrue(result.response().getOperation().getSuccess());
        assertEquals(
            "Bob",
            result.response().getOperation().getPage()
                .getRows(0).getCells(0).getValue().getText());
    }

    @Test
    void dispatchesFetch() {
        CsvBackend backend = TestData.backend();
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

        RoutingResult result = RequestRouter.route(request, backend);

        assertFalse(result.close());
        assertTrue(result.response().getOperation().getSuccess());
        assertTrue(result.response().getOperation().getPage().getRowsList().isEmpty());
    }

    @Test
    void dispatchesGetTables() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(14)
            .setGetTables(GetTablesRequest.newBuilder()
                .setConnectionId(connectionId)
                .setStatementId(1)
                .setTable("c%")
                .setMaxRows(0))
            .build();

        RoutingResult result = RequestRouter.route(request, backend);

        assertFalse(result.close());
        assertTrue(result.response().getOperation().getSuccess());
        assertEquals(5, result.response().getOperation().getResult().getColumnsCount());
        assertEquals(1, result.response().getOperation().getPage().getRowsCount());
        assertEquals("customers",
            result.response().getOperation().getPage().getRows(0)
                .getCells(2).getValue().getText());
    }

    @Test
    void dispatchesGetColumns() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(15)
            .setGetColumns(GetColumnsRequest.newBuilder()
                .setConnectionId(connectionId)
                .setStatementId(1)
                .setTable("customers")
                .setColumn("%e%")
                .setMaxRows(0))
            .build();

        RoutingResult result = RequestRouter.route(request, backend);

        assertFalse(result.close());
        assertTrue(result.response().getOperation().getSuccess());
        assertEquals(18, result.response().getOperation().getResult().getColumnsCount());
        assertEquals(2, result.response().getOperation().getPage().getRowsCount());
        assertTrue(result.response().getOperation().getPage().getHasMore());
        assertEquals("customer_id",
            result.response().getOperation().getPage().getRows(0)
                .getCells(3).getValue().getText());
    }

    @Test
    void dispatchesGetInfo() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(12)
            .setGetInfo(GetInfoRequest.newBuilder()
                .setConnectionId(connectionId)
                .setInfoType(17))
            .build();

        RoutingResult result = RequestRouter.route(request, backend);

        assertFalse(result.close());
        assertEquals(Response.BodyCase.GET_INFO, result.response().getBodyCase());
        assertTrue(result.response().getGetInfo().getSuccess());
        assertFalse(result.response().getGetInfo().getText().isEmpty());
    }

    @Test
    void dispatchesExecute() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        assertTrue(backend.prepare(
            connectionId,
            1,
            "select customer_id from customers order by customer_id").getSuccess());
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(13)
            .setExecute(ExecuteRequest.newBuilder()
                .setConnectionId(connectionId)
                .setStatementId(1)
                .setMaxRows(0))
            .build();

        RoutingResult result = RequestRouter.route(request, backend);

        assertFalse(result.close());
        assertTrue(result.response().getOperation().getSuccess());
        assertEquals(1, result.response().getOperation().getResult().getColumnsCount());
        assertEquals(2, result.response().getOperation().getPage().getRowsCount());
    }

    @Test
    void dispatchesExecuteParameters() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        assertTrue(backend.prepare(
            connectionId,
            1,
            "select name from customers where customer_id = ?").getSuccess());
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(15)
            .setExecute(ExecuteRequest.newBuilder()
                .setConnectionId(connectionId)
                .setStatementId(1)
                .addParameters(Parameter.newBuilder()
                    .setNumber(1)
                    .setSqlType(4)
                    .setValue(Cell.newBuilder()
                        .setNull(false)
                        .setValue(Value.newBuilder().setInteger(4))))
                .setMaxRows(0))
            .build();

        RoutingResult result = RequestRouter.route(request, backend);

        assertFalse(result.close());
        assertTrue(result.response().getOperation().getSuccess());
        assertEquals(
            "Dan",
            result.response().getOperation().getPage()
                .getRows(0).getCells(0).getValue().getText());
    }

    @Test
    void dispatchesPrepare() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(10)
            .setPrepare(PrepareRequest.newBuilder()
                .setConnectionId(connectionId)
                .setStatementId(1)
                .setQuery("select customer_id, name from customers order by customer_id"))
            .build();

        RoutingResult result = RequestRouter.route(request, backend);

        assertFalse(result.close());
        assertTrue(result.response().getOperation().getSuccess());
        assertEquals(2, result.response().getOperation().getResult().getColumnsCount());
        assertFalse(result.response().getOperation().hasPage());
    }

    @Test
    void dispatchesDescribeParam() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        assertTrue(backend.prepare(
            connectionId,
            1,
            "select customer_id from customers where customer_id = ?").getSuccess());
        Request request = Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(14)
            .setDescribeParam(DescribeParamRequest.newBuilder()
                .setConnectionId(connectionId)
                .setStatementId(1)
                .setParameterNumber(1))
            .build();

        RoutingResult result = RequestRouter.route(request, backend);

        assertFalse(result.close());
        assertEquals(Response.BodyCase.DESCRIBE_PARAM, result.response().getBodyCase());
        assertTrue(result.response().getDescribeParam().getSuccess());
        assertEquals(12, result.response().getDescribeParam().getParameter().getDataType());
        assertEquals(10L, result.response().getDescribeParam().getParameter().getColumnSize());
        assertEquals(1, result.response().getDescribeParam().getParameter().getNullable());
    }
}
