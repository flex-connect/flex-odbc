package dev.flexconnect.odbc.backend;

import dev.flexconnect.odbc.controller.SessionBackend;
import dev.flexconnect.odbc.model.ColumnFilters;
import dev.flexconnect.odbc.model.ColumnPrivilegeFilters;
import dev.flexconnect.odbc.model.ForeignKeyFilters;
import dev.flexconnect.odbc.model.PrimaryKeyFilters;
import dev.flexconnect.odbc.model.ProcedureColumnsFilters;
import dev.flexconnect.odbc.model.ProceduresFilters;
import dev.flexconnect.odbc.model.SpecialColumnFilters;
import dev.flexconnect.odbc.model.StatisticsFilters;
import dev.flexconnect.odbc.model.TableFilters;
import dev.flexconnect.odbc.model.TablePrivilegeFilters;
import dev.flexconnect.odbc.proto.AnonymousAuth;
import dev.flexconnect.odbc.proto.AuthMaterial;
import dev.flexconnect.odbc.proto.BasicAuth;
import dev.flexconnect.odbc.proto.Cell;
import dev.flexconnect.odbc.proto.GetInfoResponse;
import dev.flexconnect.odbc.proto.IntegratedAuth;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.proto.Parameter;
import dev.flexconnect.odbc.proto.Value;
import dev.flexconnect.odbc.support.TestData;
import java.util.ArrayList;
import java.util.List;
import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

/**
 * Wire parity for the H2 default flip (ADR 0015 section 2, ADR 0018 sections 1
 * and 7). {@link H2Backend} extends {@link CsvBackend}, so one constructed H2
 * backend serves the unchanged {@code SidecarBackend} surface the gRPC router
 * dispatches on. Every request sequence below runs through a fresh CSV backend
 * and a fresh H2 backend; the full protobuf replies must match except for the
 * one intentional sample-name difference.
 */
class WireBackendParityTest {
    private static final String CONNECTION_STRING = "DSN=mock";
    private static final int MAX_ROWS = 2;
    private static final long STATEMENT_ID = 1;
    private static final long UNPREPARED_STATEMENT_ID = 2;
    private static final int SQL_ATTR_NOSCAN = 2;
    private static final int SQL_ATTR_MAX_ROWS = 7;
    private static final int SQL_ATTR_ACCESS_MODE = 101;
    private static final int UNKNOWN_ATTRIBUTE = 9999;

    private static final TableFilters TABLES = TableFilters.NONE;
    private static final ColumnFilters CUSTOMERS_COLUMNS =
        new ColumnFilters(null, null, "customers", null);
    private static final PrimaryKeyFilters CUSTOMERS_PRIMARY_KEY =
        new PrimaryKeyFilters(null, null, "customers");
    private static final ForeignKeyFilters ORDERS_TO_CUSTOMERS =
        new ForeignKeyFilters(null, null, "customers", null, null, "orders");
    private static final StatisticsFilters CUSTOMERS_STATISTICS =
        new StatisticsFilters(null, null, "customers", 1, 0);
    private static final SpecialColumnFilters CUSTOMERS_SPECIAL_COLUMNS =
        new SpecialColumnFilters(null, null, "customers", 1, 0, 0);
    private static final ProceduresFilters PROCEDURES = ProceduresFilters.NONE;
    private static final ProcedureColumnsFilters PROCEDURE_COLUMNS =
        ProcedureColumnsFilters.NONE;
    private static final TablePrivilegeFilters TABLE_PRIVILEGES = TablePrivilegeFilters.NONE;
    private static final ColumnPrivilegeFilters CUSTOMERS_COLUMN_PRIVILEGES =
        new ColumnPrivilegeFilters(null, null, "customers", null);

    /** The normalized ANSI text both backends answer identically. */
    private static final List<String> PARITY_QUERIES = List.of(
        "select customer_id from customers order by customer_id",
        "select name from customers order by customer_id",
        "select customer_id, name from customers order by customer_id",
        "select customer_id from customers where customer_id <= 2 order by customer_id",
        "select customer_id, name from customers where customer_id <= 2 order by customer_id",
        "select order_id from orders where order_id <= 1003 order by order_id",
        "select order_id, customer_id, revenue from orders where order_id <= 1003"
            + " order by order_id",
        "select order_id, customer_id, revenue, order_ts, discount_rate, quantity, paid"
            + " from orders order by order_id",
        "select customer_id, name, country, created_at, credit_limit, active, rating"
            + " from customers order by customer_id",
        "select c.country, sum(o.revenue) as revenue from customers c join orders o"
            + " on c.customer_id = o.customer_id group by c.country order by c.country",
        "select cast(null as int) as nullable_value",
        "select cast(null as int) as nullable_value from customers order by customer_id",
        "select cast('1234.56' as varchar(20)) as num_text",
        "select cast('12x' as varchar(20)) as num_text",
        "select cast('2023-01-15' as varchar(20)) as date_text",
        "select cast('10:30:00' as varchar(20)) as time_text",
        "select cast('2023-01-15 10:30:00' as varchar(30)) as ts_text",
        "select cast('2023-13-45' as varchar(20)) as bad_text",
        "select 1 + 1");

    private static final String TWO_RESULT_BATCH =
        "select customer_id from customers order by customer_id;"
            + " select name from customers order by customer_id";

    private static final String ROW_COUNT_BATCH =
        "select customer_id from customers order by customer_id;"
            + " update customers set name = name where customer_id <= 2;"
            + " select name from customers order by customer_id";

    /**
     * The H2 backend as the wire surface. Until it extends {@link CsvBackend},
     * test compilation fails only on this conversion and on the selector in
     * {@code BackendSelectionTest}.
     */
    private static SessionBackend wire(H2Backend backend) {
        return backend;
    }

    @FunctionalInterface
    private interface Scenario {
        List<Object> run(SessionBackend backend);
    }

    private static void assertParity(Scenario scenario) {
        CsvBackend csv = CsvBackend.load(TestData.dataDir());
        H2Backend h2 = H2Backend.load(TestData.dataDir());
        SessionBackend h2Wire = wire(h2);
        try {
            assertEquals(scenario.run(csv), scenario.run(h2Wire));
        } finally {
            csv.freeEnv();
            h2Wire.freeEnv();
            h2.close();
        }
    }

    @Test
    void execDirectMatchesTheCsvWireAcrossAcceptedQueries() {
        assertParity(WireBackendParityTest::execDirectScenario);
    }

    @Test
    void catalogCallsMatchTheCsvWire() {
        assertParity(WireBackendParityTest::catalogScenario);
    }

    @Test
    void prepareExecuteAndDescribeParamMatchTheCsvWire() {
        assertParity(WireBackendParityTest::prepareExecuteScenario);
    }

    @Test
    void statementAndConnectionAttributesMatchTheCsvWire() {
        assertParity(WireBackendParityTest::attributeScenario);
    }

    @Test
    void moreResultsMatchesTheCsvWireForDirectAndPreparedBatches() {
        assertParity(WireBackendParityTest::moreResultsScenario);
    }

    @Test
    void staticCursorAndStartRowMatchTheCsvWire() {
        assertParity(WireBackendParityTest::staticCursorScenario);
    }

    @Test
    void searchedDmlAndNonQueryMatchTheCsvWire() {
        assertParity(WireBackendParityTest::dmlScenario);
    }

    @Test
    void connectAndAuthValidationMatchTheCsvWire() {
        assertParity(WireBackendParityTest::connectScenario);
    }

    @Test
    void getInfoMatchesExceptTheSampleName() {
        CsvBackend csv = CsvBackend.load(TestData.dataDir());
        H2Backend h2 = H2Backend.load(TestData.dataDir());
        SessionBackend h2Wire = wire(h2);
        try {
            Wire csvWire = new Wire(csv);
            Wire h2Connection = new Wire(h2Wire);
            try {
                GetInfoResponse csvName = csv.getInfo(csvWire.connectionId, 17);
                GetInfoResponse h2Name = h2Wire.getInfo(h2Connection.connectionId, 17);
                assertEquals(csvName.getSuccess(), h2Name.getSuccess());
                assertEquals(csvName.getSqlState(), h2Name.getSqlState());
                assertEquals("flex-odbc CSV sample", csvName.getText());
                assertEquals("flex-odbc H2 sample", h2Name.getText());

                GetInfoResponse csvVersion = csv.getInfo(csvWire.connectionId, 18);
                GetInfoResponse h2Version = h2Wire.getInfo(h2Connection.connectionId, 18);
                assertEquals(csvVersion, h2Version);
                assertEquals("0.1.0", h2Version.getText());

                GetInfoResponse csvUnsupported = csv.getInfo(csvWire.connectionId, 9999);
                GetInfoResponse h2Unsupported = h2Wire.getInfo(h2Connection.connectionId, 9999);
                assertEquals(csvUnsupported, h2Unsupported);
                assertEquals("HYC00", h2Unsupported.getSqlState());
            } finally {
                csvWire.close();
                h2Connection.close();
            }
        } finally {
            csv.freeEnv();
            h2Wire.freeEnv();
            h2.close();
        }
    }

    private static List<Object> execDirectScenario(SessionBackend backend) {
        List<Object> replies = new ArrayList<>();
        Wire wire = new Wire(backend);
        try {
            for (String sql : PARITY_QUERIES) {
                OperationResponse page = backend.execDirect(
                    wire.connectionId, STATEMENT_ID, sql, List.of(), MAX_ROWS, false, 0);
                replies.add(page);
                while (page.getSuccess() && page.getPage().getHasMore()) {
                    page = backend.fetch(
                        wire.connectionId, STATEMENT_ID, MAX_ROWS, 0, 0, 0);
                    replies.add(page);
                }
            }
            replies.add(backend.freeStmt(wire.connectionId, STATEMENT_ID));
        } finally {
            wire.close();
        }
        return replies;
    }

    private static List<Object> catalogScenario(SessionBackend backend) {
        List<Object> replies = new ArrayList<>();
        Wire wire = new Wire(backend);
        long connectionId = wire.connectionId;
        try {
            replies.addAll(drain(backend, connectionId, backend.getTables(
                connectionId, STATEMENT_ID,
                TABLES.catalog(), TABLES.schema(), TABLES.table(), TABLES.tableType(),
                MAX_ROWS)));
            replies.addAll(drain(backend, connectionId, backend.getColumns(
                connectionId, STATEMENT_ID,
                CUSTOMERS_COLUMNS.catalog(), CUSTOMERS_COLUMNS.schema(),
                CUSTOMERS_COLUMNS.table(), CUSTOMERS_COLUMNS.column(), MAX_ROWS)));
            replies.addAll(drain(backend, connectionId, backend.getPrimaryKeys(
                connectionId, STATEMENT_ID,
                CUSTOMERS_PRIMARY_KEY.catalog(), CUSTOMERS_PRIMARY_KEY.schema(),
                CUSTOMERS_PRIMARY_KEY.table(), MAX_ROWS)));
            replies.addAll(drain(backend, connectionId, backend.getForeignKeys(
                connectionId, STATEMENT_ID,
                ORDERS_TO_CUSTOMERS.pkCatalog(), ORDERS_TO_CUSTOMERS.pkSchema(),
                ORDERS_TO_CUSTOMERS.pkTable(), ORDERS_TO_CUSTOMERS.fkCatalog(),
                ORDERS_TO_CUSTOMERS.fkSchema(), ORDERS_TO_CUSTOMERS.fkTable(), MAX_ROWS)));
            replies.addAll(drain(backend, connectionId, backend.getStatistics(
                connectionId, STATEMENT_ID,
                CUSTOMERS_STATISTICS.catalog(), CUSTOMERS_STATISTICS.schema(),
                CUSTOMERS_STATISTICS.table(), CUSTOMERS_STATISTICS.unique(),
                CUSTOMERS_STATISTICS.reserved(), MAX_ROWS)));
            replies.addAll(drain(backend, connectionId, backend.getSpecialColumns(
                connectionId, STATEMENT_ID,
                CUSTOMERS_SPECIAL_COLUMNS.catalog(), CUSTOMERS_SPECIAL_COLUMNS.schema(),
                CUSTOMERS_SPECIAL_COLUMNS.table(), CUSTOMERS_SPECIAL_COLUMNS.identifierType(),
                CUSTOMERS_SPECIAL_COLUMNS.scope(), CUSTOMERS_SPECIAL_COLUMNS.nullable(),
                MAX_ROWS)));
            replies.addAll(drain(backend, connectionId, backend.getProcedures(
                connectionId, STATEMENT_ID,
                PROCEDURES.catalog(), PROCEDURES.schema(), PROCEDURES.proc(), MAX_ROWS)));
            replies.addAll(drain(backend, connectionId, backend.getProcedureColumns(
                connectionId, STATEMENT_ID,
                PROCEDURE_COLUMNS.catalog(), PROCEDURE_COLUMNS.schema(),
                PROCEDURE_COLUMNS.proc(), PROCEDURE_COLUMNS.column(), MAX_ROWS)));
            replies.addAll(drain(backend, connectionId, backend.getTablePrivileges(
                connectionId, STATEMENT_ID,
                TABLE_PRIVILEGES.catalog(), TABLE_PRIVILEGES.schema(),
                TABLE_PRIVILEGES.table(), MAX_ROWS)));
            replies.addAll(drain(backend, connectionId, backend.getColumnPrivileges(
                connectionId, STATEMENT_ID,
                CUSTOMERS_COLUMN_PRIVILEGES.catalog(), CUSTOMERS_COLUMN_PRIVILEGES.schema(),
                CUSTOMERS_COLUMN_PRIVILEGES.table(), CUSTOMERS_COLUMN_PRIVILEGES.column(),
                MAX_ROWS)));
        } finally {
            wire.close();
        }
        return replies;
    }

    private static List<Object> prepareExecuteScenario(SessionBackend backend) {
        List<Object> replies = new ArrayList<>();
        Wire wire = new Wire(backend);
        long connectionId = wire.connectionId;
        try {
            replies.add(backend.prepare(
                connectionId, STATEMENT_ID,
                "select customer_id, name from customers order by customer_id"));
            replies.addAll(drain(backend, connectionId, backend.execute(
                connectionId, STATEMENT_ID, List.of(), MAX_ROWS)));

            replies.add(backend.prepare(
                connectionId, STATEMENT_ID,
                "select name from customers where customer_id = ?"));
            replies.add(backend.describeParam(connectionId, STATEMENT_ID, 1));
            replies.add(backend.describeParam(connectionId, STATEMENT_ID, 2));
            replies.add(backend.describeParam(connectionId, UNPREPARED_STATEMENT_ID, 1));
            replies.addAll(drain(backend, connectionId, backend.execute(
                connectionId, STATEMENT_ID, List.of(integerParameter(2)), MAX_ROWS)));
        } finally {
            wire.close();
        }
        return replies;
    }

    private static List<Object> attributeScenario(SessionBackend backend) {
        List<Object> replies = new ArrayList<>();
        Wire wire = new Wire(backend);
        long connectionId = wire.connectionId;
        try {
            replies.add(backend.setAttribute(
                connectionId, STATEMENT_ID, SQL_ATTR_NOSCAN, 1L));
            replies.add(backend.getAttribute(
                connectionId, STATEMENT_ID, SQL_ATTR_NOSCAN));
            replies.add(backend.setAttribute(
                connectionId, STATEMENT_ID, SQL_ATTR_MAX_ROWS, 100L));
            replies.add(backend.setAttribute(
                connectionId, STATEMENT_ID, SQL_ATTR_NOSCAN, 7L));
            replies.add(backend.getAttribute(
                connectionId, STATEMENT_ID, SQL_ATTR_NOSCAN));
            replies.add(backend.setAttribute(
                connectionId, STATEMENT_ID, UNKNOWN_ATTRIBUTE, 0L));
            replies.add(backend.getAttribute(
                connectionId, STATEMENT_ID, UNKNOWN_ATTRIBUTE));
            replies.add(backend.setAttribute(
                connectionId, STATEMENT_ID, SQL_ATTR_NOSCAN, null));
            replies.add(backend.setConnectionAttribute(
                connectionId, SQL_ATTR_ACCESS_MODE, 1L, null));
            replies.add(backend.getConnectionAttribute(
                connectionId, SQL_ATTR_ACCESS_MODE));
            replies.add(backend.setConnectionAttribute(
                connectionId, SQL_ATTR_ACCESS_MODE, 2L, null));
            replies.add(backend.setConnectionAttribute(
                connectionId, SQL_ATTR_ACCESS_MODE, null, null));
            replies.add(backend.getConnectionAttribute(
                connectionId, UNKNOWN_ATTRIBUTE));
        } finally {
            wire.close();
        }
        return replies;
    }

    private static List<Object> moreResultsScenario(SessionBackend backend) {
        List<Object> replies = new ArrayList<>();
        Wire wire = new Wire(backend);
        long connectionId = wire.connectionId;
        try {
            replies.add(backend.execDirect(
                connectionId, STATEMENT_ID, TWO_RESULT_BATCH,
                List.of(), MAX_ROWS, false, 0));
            OperationResponse second = backend.moreResults(
                connectionId, STATEMENT_ID, MAX_ROWS);
            replies.add(second);
            while (second.getSuccess() && second.getPage().getHasMore()) {
                second = backend.fetch(
                    connectionId, STATEMENT_ID, MAX_ROWS, 0, 0, 0);
                replies.add(second);
            }
            replies.add(backend.moreResults(connectionId, STATEMENT_ID, MAX_ROWS));
            replies.add(backend.moreResults(connectionId, STATEMENT_ID, MAX_ROWS));

            replies.add(backend.execDirect(
                connectionId, STATEMENT_ID, ROW_COUNT_BATCH,
                List.of(), MAX_ROWS, false, 0));
            replies.add(backend.moreResults(connectionId, STATEMENT_ID, MAX_ROWS));
            OperationResponse third = backend.moreResults(
                connectionId, STATEMENT_ID, MAX_ROWS);
            replies.add(third);
            while (third.getSuccess() && third.getPage().getHasMore()) {
                third = backend.fetch(
                    connectionId, STATEMENT_ID, MAX_ROWS, 0, 0, 0);
                replies.add(third);
            }
            replies.add(backend.moreResults(connectionId, STATEMENT_ID, MAX_ROWS));

            replies.add(backend.prepare(connectionId, STATEMENT_ID, TWO_RESULT_BATCH));
            replies.add(backend.execute(
                connectionId, STATEMENT_ID, List.of(), MAX_ROWS));
            OperationResponse preparedSecond = backend.moreResults(
                connectionId, STATEMENT_ID, MAX_ROWS);
            replies.add(preparedSecond);
            while (preparedSecond.getSuccess() && preparedSecond.getPage().getHasMore()) {
                preparedSecond = backend.fetch(
                    connectionId, STATEMENT_ID, MAX_ROWS, 0, 0, 0);
                replies.add(preparedSecond);
            }
            replies.add(backend.moreResults(connectionId, STATEMENT_ID, MAX_ROWS));
        } finally {
            wire.close();
        }
        return replies;
    }

    private static List<Object> staticCursorScenario(SessionBackend backend) {
        List<Object> replies = new ArrayList<>();
        Wire wire = new Wire(backend);
        long connectionId = wire.connectionId;
        try {
            replies.add(backend.execDirect(
                connectionId, STATEMENT_ID,
                "select customer_id from customers order by customer_id",
                List.of(), MAX_ROWS, true, 4));
            replies.add(backend.fetch(connectionId, STATEMENT_ID, MAX_ROWS, 2, 0, 0));
            replies.add(backend.fetch(connectionId, STATEMENT_ID, MAX_ROWS, 4, 0, 0));
        } finally {
            wire.close();
        }
        return replies;
    }

    private static List<Object> dmlScenario(SessionBackend backend) {
        List<Object> replies = new ArrayList<>();
        Wire wire = new Wire(backend);
        long connectionId = wire.connectionId;
        try {
            OperationResponse update = backend.execDirect(
                connectionId, STATEMENT_ID,
                "update customers set name = name where customer_id <= 2",
                List.of(), MAX_ROWS, false, 0);
            replies.add(update);
            assertTrue(update.getSuccess());
            assertEquals(2L, update.getAffectedRows());
            replies.add(backend.execDirect(
                connectionId, STATEMENT_ID, "set nocount on",
                List.of(), MAX_ROWS, false, 0));
        } finally {
            wire.close();
        }
        return replies;
    }

    private static List<Object> connectScenario(SessionBackend backend) {
        List<Object> replies = new ArrayList<>();
        OperationResponse alloc = backend.allocConnect();
        replies.add(alloc);
        long connectionId = alloc.getConnectionId();
        try {
            replies.add(backend.connect(connectionId, ""));
            replies.add(backend.connect(connectionId, "DSN=mock;FAIL"));
            replies.add(backend.connect(connectionId, "DSN=mock",
                AuthMaterial.newBuilder()
                    .setAnonymous(AnonymousAuth.getDefaultInstance())
                    .build()));
            replies.add(backend.disconnect(connectionId));
            replies.add(backend.connect(connectionId, "DSN=mock",
                AuthMaterial.newBuilder()
                    .setBasic(BasicAuth.newBuilder().setUser("user"))
                    .build()));
            replies.add(backend.disconnect(connectionId));
            replies.add(backend.connect(connectionId, "DSN=mock",
                AuthMaterial.newBuilder()
                    .setIntegrated(IntegratedAuth.newBuilder().setAllowUi(false))
                    .build()));
            replies.add(backend.disconnect(connectionId));
            replies.add(backend.connect(connectionId, "DSN=mock",
                AuthMaterial.newBuilder()
                    .setBasic(BasicAuth.newBuilder().setUser(""))
                    .build()));
            replies.add(backend.connect(
                connectionId, "DSN=mock", AuthMaterial.getDefaultInstance()));
        } finally {
            backend.freeConnect(connectionId);
        }
        return replies;
    }

    private static List<Object> drain(
            SessionBackend backend, long connectionId, OperationResponse first) {
        List<Object> replies = new ArrayList<>();
        replies.add(first);
        OperationResponse page = first;
        while (page.getSuccess() && page.getPage().getHasMore()) {
            page = backend.fetch(connectionId, STATEMENT_ID, MAX_ROWS, 0, 0, 0);
            replies.add(page);
        }
        return replies;
    }

    private static Parameter integerParameter(long value) {
        return Parameter.newBuilder()
            .setNumber(1)
            .setSqlType(4)
            .setValue(Cell.newBuilder()
                .setNull(false)
                .setValue(Value.newBuilder().setInteger(value)))
            .build();
    }

    /** One allocated and connected wire session over a backend. */
    private static final class Wire {
        private final SessionBackend backend;
        private final long connectionId;

        Wire(SessionBackend backend) {
            this.backend = backend;
            OperationResponse alloc = backend.allocConnect();
            this.connectionId = alloc.getConnectionId();
            OperationResponse connect = backend.connect(connectionId, CONNECTION_STRING);
            if (!connect.getSuccess()) {
                throw new IllegalStateException(connect.getErrorMessage());
            }
        }

        void close() {
            backend.disconnect(connectionId);
            backend.freeConnect(connectionId);
        }
    }
}
