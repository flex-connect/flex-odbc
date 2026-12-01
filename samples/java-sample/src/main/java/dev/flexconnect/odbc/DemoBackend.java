package dev.flexconnect.odbc;

import dev.flexconnect.odbc.proto.ColumnDesc;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.proto.Row;
import dev.flexconnect.odbc.proto.RowSet;
import java.util.HashMap;
import java.util.Map;

/** A placeholder backend with an in-memory connection table. */
public final class DemoBackend implements SidecarBackend {
    private static final int SQL_ATTR_ODBC_VERSION = 200;
    private static final int DEMO_ROW_COUNT = 6;

    private final Map<Long, Boolean> connections = new HashMap<>();
    private long nextConnectionId = 1;

    @Override
    public OperationResponse allocEnv() {
        return SidecarServer.success(0);
    }

    @Override
    public OperationResponse freeEnv() {
        connections.clear();
        return SidecarServer.success(0);
    }

    @Override
    public OperationResponse setEnvAttr(int attribute, long value) {
        if (attribute != SQL_ATTR_ODBC_VERSION) {
            return SidecarServer.failure("HY092", "unsupported environment attribute");
        }
        if (value != 2 && value != 3) {
            return SidecarServer.failure("HY024", "invalid SQL_ATTR_ODBC_VERSION value");
        }
        return SidecarServer.success(0);
    }

    @Override
    public OperationResponse allocConnect() {
        long connectionId = nextConnectionId;
        nextConnectionId++;
        connections.put(connectionId, Boolean.FALSE);
        return SidecarServer.success(connectionId);
    }

    @Override
    public OperationResponse connect(long connectionId, String connectionString) {
        if (!connections.containsKey(connectionId)) {
            return SidecarServer.failure("HY000", "unknown connection id");
        }
        if (connectionString == null || connectionString.isBlank()) {
            return SidecarServer.failure("08001", "the connection string is empty");
        }
        if (connectionString.contains("FAIL")) {
            return SidecarServer.failure(
                "28000",
                "the demo backend rejects connection strings containing FAIL");
        }
        connections.put(connectionId, Boolean.TRUE);
        return SidecarServer.success(connectionId);
    }

    @Override
    public OperationResponse disconnect(long connectionId) {
        if (Boolean.TRUE.equals(connections.get(connectionId))) {
            connections.put(connectionId, Boolean.FALSE);
            return SidecarServer.success(connectionId);
        }
        return SidecarServer.failure("08003", "connection not open");
    }

    @Override
    public OperationResponse freeConnect(long connectionId) {
        connections.remove(connectionId);
        return SidecarServer.success(connectionId);
    }

    @Override
    public OperationResponse freeStmt(long connectionId, long statementId) {
        return SidecarServer.success(connectionId);
    }

    @Override
    public OperationResponse execDirect(
        long connectionId, long statementId, String query, int maxRows) {
        if (Boolean.TRUE.equals(connections.get(connectionId))) {
            return SidecarServer.success(connectionId, demoRowSet(query));
        }
        return SidecarServer.failure("08003", "connection not open");
    }

    @Override
    public OperationResponse fetch(long connectionId, long statementId, int maxRows) {
        if (Boolean.TRUE.equals(connections.get(connectionId))) {
            return SidecarServer.success(connectionId, RowSet.getDefaultInstance());
        }
        return SidecarServer.failure("08003", "connection not open");
    }

    /** One column and six rows, or none for an empty query or the empty-result marker. */
    private static RowSet demoRowSet(String query) {
        RowSet.Builder rowSet = RowSet.newBuilder().addColumns(ColumnDesc.newBuilder()
            .setName("customer_id")
            .setTypeCode(4)
            .setColumnSize(10)
            .setNullable(false));
        if (query == null || query.isEmpty() || query.contains("where 1 = 0")) {
            return rowSet.build();
        }
        for (int i = 0; i < DEMO_ROW_COUNT; i++) {
            rowSet.addRows(Row.getDefaultInstance());
        }
        return rowSet.build();
    }
}
