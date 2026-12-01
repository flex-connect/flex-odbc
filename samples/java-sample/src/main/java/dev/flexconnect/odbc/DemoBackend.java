package dev.flexconnect.odbc;

import com.google.protobuf.ByteString;
import dev.flexconnect.odbc.proto.Cell;
import dev.flexconnect.odbc.proto.Column;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.proto.Page;
import dev.flexconnect.odbc.proto.Result;
import dev.flexconnect.odbc.proto.Row;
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
            return SidecarServer.success(connectionId, demoResult(query), demoPage(query));
        }
        return SidecarServer.failure("08003", "connection not open");
    }

    @Override
    public OperationResponse fetch(long connectionId, long statementId, int maxRows) {
        if (Boolean.TRUE.equals(connections.get(connectionId))) {
            return SidecarServer.successWithPage(connectionId, Page.getDefaultInstance());
        }
        return SidecarServer.failure("08003", "connection not open");
    }

    /** The demo result metadata for a query. */
    private static Result demoResult(String query) {
        String name = "customer_id";
        int typeCode = 4;
        long columnSize = 10;
        boolean nullable = false;
        if (query.contains("select cast(null as int) as nullable_value")) {
            name = "nullable_value";
            nullable = true;
        } else if (query.contains("select name from customers order by customer_id")) {
            name = "name";
            typeCode = -9;
            columnSize = 64;
        }
        return Result.newBuilder()
            .addColumns(Column.newBuilder()
                .setName(name)
                .setTypeCode(typeCode)
                .setColumnSize(columnSize)
                .setNullable(nullable))
            .build();
    }

    /** The demo page for a query. */
    private static Page demoPage(String query) {
        Page.Builder page = Page.newBuilder();
        if (query == null || query.isEmpty() || query.contains("where 1 = 0")) {
            return page.build();
        }
        if (query.contains("select cast(null as int) as nullable_value")) {
            return page.addRows(Row.newBuilder()
                .addCells(Cell.newBuilder().setNull(true)))
                .build();
        }
        if (query.contains("select name from customers order by customer_id")) {
            addTextRows(page, new String[] {"Alice", "Bob", "Carol", "Dan", "Eve", "Frank"});
            return page.build();
        }
        if (query.contains("select customer_id from customers order by customer_id")) {
            addTextRows(page, new String[] {"1", "2", "3", "4", "5", "6"});
            return page.build();
        }
        for (int i = 0; i < DEMO_ROW_COUNT; i++) {
            page.addRows(Row.getDefaultInstance());
        }
        return page.build();
    }

    private static void addTextRows(Page.Builder page, String[] values) {
        for (String value : values) {
            page.addRows(Row.newBuilder()
                .addCells(Cell.newBuilder()
                    .setNull(false)
                    .setIndicator(value.length())
                    .setValue(ByteString.copyFromUtf8(value))));
        }
    }
}
