package dev.flexconnect.odbc.server;

import dev.flexconnect.odbc.model.CancelToken;
import dev.flexconnect.odbc.proto.AllocConnectRequest;
import dev.flexconnect.odbc.proto.ConnectRequest;
import dev.flexconnect.odbc.proto.ExecDirectRequest;
import dev.flexconnect.odbc.proto.GetInfoRequest;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.proto.Request;
import dev.flexconnect.odbc.proto.Response;
import dev.flexconnect.odbc.server.GrpcSession.SessionFactory;
import dev.flexconnect.odbc.server.GrpcSession.SessionHandler;
import dev.flexconnect.odbc.support.TestData;
import java.nio.file.Path;
import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

/**
 * Backend selection (ADR 0015 section 2, ADR 0018 section 7). H2 is the only
 * production backend: {@code FLEX_ODBC_SAMPLE_BACKEND} is unset, blank, or
 * {@code h2} for the shipped H2 default. Every other value, including
 * {@code csv}, is a usage error and exit 2. The data-injected selector overload
 * lets the mapping and the created session be asserted without the environment
 * variable.
 */
class BackendSelectionTest {
    private static final Path DATA_DIR = TestData.dataDir();
    private static final String CONNECTION_STRING = "DSN=mock";

    @Test
    void unsetBlankAndH2SelectTheH2Factory() {
        for (String value : new String[] {null, "", "   ", "h2", "H2", " h2 "}) {
            assertEquals(
                "flex-odbc H2 sample",
                dbmsName(GrpcOptions.sessionFactory(value, DATA_DIR)),
                "backend value " + value);
        }
    }

    /** The {@code csv} spelling is an unknown value. */
    @Test
    void csvIsAUsageError() {
        for (String value : new String[] {"csv", "CSV", " Csv "}) {
            GrpcOptions.GrpcUsageException error = assertThrows(
                GrpcOptions.GrpcUsageException.class,
                () -> GrpcOptions.sessionFactory(value, DATA_DIR),
                "backend value " + value);
            assertTrue(error.getMessage().contains(value), error.getMessage());
            assertThrows(
                GrpcOptions.GrpcUsageException.class,
                () -> GrpcOptions.sessionFactory(value),
                "backend value " + value);
        }
    }

    @Test
    void anyOtherValueIsAUsageError() {
        GrpcOptions.GrpcUsageException error = assertThrows(
            GrpcOptions.GrpcUsageException.class,
            () -> GrpcOptions.sessionFactory("bogus", DATA_DIR));
        assertTrue(error.getMessage().contains("bogus"), error.getMessage());

        assertThrows(
            GrpcOptions.GrpcUsageException.class,
            () -> GrpcOptions.sessionFactory("bogus"));
    }

    @Test
    void theEnvironmentSelectorMapsWithoutReadingData() {
        assertNotNull(GrpcOptions.sessionFactory(null));
        assertNotNull(GrpcOptions.sessionFactory(""));
        assertNotNull(GrpcOptions.sessionFactory("h2"));
        assertThrows(
            GrpcOptions.GrpcUsageException.class,
            () -> GrpcOptions.sessionFactory("bogus"));
    }

    @Test
    void h2FactoryCreatesASessionOverH2Data() {
        SessionHandler session = GrpcOptions.sessionFactory("h2", DATA_DIR).create();
        try {
            long connectionId = call(session, allocConnect(1))
                .getOperation().getConnectionId();
            assertTrue(call(session, connect(2, connectionId)).getOperation().getSuccess());

            Response info = call(session, getInfo(3, connectionId, 17));
            assertTrue(info.getGetInfo().getSuccess());
            assertEquals("flex-odbc H2 sample", info.getGetInfo().getText());

            OperationResponse query = call(session, execDirect(
                4, connectionId, "select customer_id from customers order by customer_id"))
                .getOperation();
            assertTrue(query.getSuccess(), query.getErrorMessage());
            assertEquals(2, query.getPage().getRowsCount());
            assertTrue(query.getPage().getHasMore());
        } finally {
            session.close();
        }
    }

    /** Route one get_info call and return the sample's DBMS name. */
    private static String dbmsName(SessionFactory factory) {
        SessionHandler session = factory.create();
        try {
            long connectionId = call(session, allocConnect(1))
                .getOperation().getConnectionId();
            assertTrue(call(session, connect(2, connectionId)).getOperation().getSuccess());
            Response info = call(session, getInfo(3, connectionId, 17));
            assertTrue(info.getGetInfo().getSuccess());
            return info.getGetInfo().getText();
        } finally {
            session.close();
        }
    }

    private static Response call(SessionHandler session, Request request) {
        return session.call(request, CancelToken.never()).response();
    }

    private static Request allocConnect(long requestId) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setAllocConnect(AllocConnectRequest.getDefaultInstance())
            .build();
    }

    private static Request connect(long requestId, long connectionId) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setConnect(ConnectRequest.newBuilder()
                .setConnectionId(connectionId)
                .setConnectionString(CONNECTION_STRING))
            .build();
    }

    private static Request getInfo(long requestId, long connectionId, int infoType) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setGetInfo(GetInfoRequest.newBuilder()
                .setConnectionId(connectionId)
                .setInfoType(infoType))
            .build();
    }

    private static Request execDirect(long requestId, long connectionId, String query) {
        return Request.newBuilder()
            .setProtocolVersion(1)
            .setRequestId(requestId)
            .setExecDirect(ExecDirectRequest.newBuilder()
                .setConnectionId(connectionId)
                .setStatementId(1)
                .setQuery(query)
                .setMaxRows(2))
            .build();
    }
}
