package dev.flexconnect.odbc;

import dev.flexconnect.odbc.proto.OperationResponse;
import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

class DemoBackendTest {
    @Test
    void allocatesConnectsAndDisconnects() {
        DemoBackend backend = new DemoBackend();
        OperationResponse allocated = backend.allocConnect();
        long connectionId = allocated.getConnectionId();

        assertTrue(allocated.getSuccess());
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        assertTrue(backend.disconnect(connectionId).getSuccess());
        assertTrue(backend.freeConnect(connectionId).getSuccess());
    }

    @Test
    void allocConnectReturnsUniqueIds() {
        DemoBackend backend = new DemoBackend();

        OperationResponse first = backend.allocConnect();
        OperationResponse second = backend.allocConnect();

        assertTrue(first.getSuccess() && second.getSuccess());
        assertNotEquals(first.getConnectionId(), second.getConnectionId());
    }

    @Test
    void rejectsEmptyAndFailingConnectionStrings() {
        DemoBackend backend = new DemoBackend();
        long connectionId = backend.allocConnect().getConnectionId();

        assertEquals("08001", backend.connect(connectionId, "  ").getSqlState());
        assertEquals("28000", backend.connect(connectionId, "DSN=FAIL").getSqlState());
    }

    @Test
    void rejectsUnknownConnections() {
        DemoBackend backend = new DemoBackend();

        assertEquals("HY000", backend.connect(99, "DSN=mock").getSqlState());
        assertEquals("08003", backend.disconnect(99).getSqlState());
    }

    @Test
    void freesAStatement() {
        DemoBackend backend = new DemoBackend();
        long connectionId = backend.allocConnect().getConnectionId();

        OperationResponse response = backend.freeStmt(connectionId, 7);

        assertTrue(response.getSuccess());
        assertEquals(connectionId, response.getConnectionId());
    }

    @Test
    void validatesEnvironmentAttributes() {
        DemoBackend backend = new DemoBackend();

        assertTrue(backend.setEnvAttr(200, 3).getSuccess());
        assertEquals("HY024", backend.setEnvAttr(200, 99).getSqlState());
        assertEquals("HY092", backend.setEnvAttr(1234, 3).getSqlState());
    }

    @Test
    void execDirectReturnsSixRows() {
        DemoBackend backend = new DemoBackend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());

        OperationResponse response = backend.execDirect(
            connectionId,
            1,
            "select customer_id from customers order by customer_id",
            0);

        assertTrue(response.getSuccess());
        assertEquals(1, response.getResult().getColumnsCount());
        assertEquals(6, response.getPage().getRowsCount());
        assertFalse(response.getPage().getHasMore());
        assertFalse(response.getPage().getRows(0).getCells(0).getNull());
        assertEquals("1", response.getPage().getRows(0).getCells(0).getValue().toStringUtf8());
        assertEquals(1, response.getPage().getRows(0).getCells(0).getIndicator());
    }

    @Test
    void execDirectReturnsNoRowsForAnEmptyResultSet() {
        DemoBackend backend = new DemoBackend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());

        OperationResponse response = backend.execDirect(
            connectionId,
            1,
            "select customer_id from customers where 1 = 0",
            0);

        assertTrue(response.getSuccess());
        assertEquals(1, response.getResult().getColumnsCount());
        assertTrue(response.getPage().getRowsList().isEmpty());
    }

    @Test
    void fetchReturnsAnEmptyPage() {
        DemoBackend backend = new DemoBackend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());

        OperationResponse response = backend.fetch(connectionId, 1, 0);

        assertTrue(response.getSuccess());
        assertTrue(response.getPage().getRowsList().isEmpty());
    }

    @Test
    void fetchRequiresConnectedConnection() {
        DemoBackend backend = new DemoBackend();
        long connectionId = backend.allocConnect().getConnectionId();

        assertEquals("08003", backend.fetch(connectionId, 1, 0).getSqlState());
        assertEquals("08003", backend.fetch(99, 1, 0).getSqlState());
    }

    @Test
    void execDirectRequiresConnectedConnection() {
        DemoBackend backend = new DemoBackend();
        long connectionId = backend.allocConnect().getConnectionId();

        assertEquals("08003", backend.execDirect(connectionId, 1, "select 1", 0).getSqlState());
        assertEquals("08003", backend.execDirect(99, 1, "select 1", 0).getSqlState());
    }
}
