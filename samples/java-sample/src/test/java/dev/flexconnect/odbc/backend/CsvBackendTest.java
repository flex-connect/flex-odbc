package dev.flexconnect.odbc.backend;

import dev.flexconnect.odbc.model.CancelToken;
import dev.flexconnect.odbc.model.Customer;
import dev.flexconnect.odbc.model.DecimalValue;
import dev.flexconnect.odbc.model.SampleData;
import dev.flexconnect.odbc.model.TimestampValue;
import dev.flexconnect.odbc.proto.AuthMaterial;
import dev.flexconnect.odbc.proto.Cell;
import dev.flexconnect.odbc.proto.DescribeParamResponse;
import dev.flexconnect.odbc.proto.IntegratedAuth;
import dev.flexconnect.odbc.proto.GetInfoResponse;
import dev.flexconnect.odbc.proto.OAuth2Auth;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.proto.OperationStatus;
import dev.flexconnect.odbc.proto.Page;
import dev.flexconnect.odbc.proto.Parameter;
import dev.flexconnect.odbc.proto.RefreshAuthResponse;
import dev.flexconnect.odbc.proto.Row;
import dev.flexconnect.odbc.proto.SetPosOperation;
import dev.flexconnect.odbc.proto.SetPosRequest;
import dev.flexconnect.odbc.proto.SetPosValue;
import dev.flexconnect.odbc.proto.Value;
import dev.flexconnect.odbc.support.TestData;
import org.junit.jupiter.api.Test;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

class CsvBackendTest {
    private record Connected(CsvBackend backend, long connectionId) {}

    private static final String CUSTOMER_IDS =
        "select customer_id from customers order by customer_id";
    private static final String CUSTOMER_NAMES =
        "select name from customers order by customer_id";
    private static final int LARGE_ROWS = 200;

    private static Connected connected() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        return new Connected(backend, connectionId);
    }

    private static Connected connectedLarge() {
        List<Customer> customers = new ArrayList<>();
        for (long id = 1; id <= LARGE_ROWS; id++) {
            customers.add(new Customer(
                id,
                "name-" + id,
                "US",
                new TimestampValue(2024, 1, 1, 0, 0, 0, 0),
                new DecimalValue(100_000L, 2),
                true,
                4.5));
        }
        CsvBackend backend = CsvBackend.fromData(new SampleData(customers, List.of()));
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        return new Connected(backend, connectionId);
    }

    @Test
    void acceptsTheIntegratedMarker() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();

        for (boolean allowUi : new boolean[] {false, true}) {
            OperationResponse reply = backend.connect(
                connectionId,
                "DSN=mock;Trusted_Connection=yes",
                AuthMaterial.newBuilder()
                    .setIntegrated(IntegratedAuth.newBuilder().setAllowUi(allowUi))
                    .build());

            assertTrue(reply.getSuccess(), reply.getErrorMessage());
            assertEquals(allowUi, backend.integratedAllowUi(connectionId));
        }
    }

    /** A token that counts observations and trips at {@code tripAt}. */
    private static final class CountingCancel implements CancelToken {
        private final AtomicInteger observations = new AtomicInteger();
        private final int tripAt;

        CountingCancel(int tripAt) {
            this.tripAt = tripAt;
        }

        @Override
        public boolean isCancelled() {
            return observations.incrementAndGet() >= tripAt;
        }

        int observations() {
            return observations.get();
        }
    }

    private static void assertCancelled(OperationResponse reply) {
        assertFalse(reply.getSuccess());
        assertEquals("HY008", reply.getSqlState());
        assertEquals("the operation was cancelled", reply.getErrorMessage());
        assertEquals(OperationStatus.OPERATION_STATUS_ERROR, reply.getStatus());
        assertFalse(reply.hasResult(), "a cancelled call returns no result");
        assertFalse(reply.hasPage(), "a cancelled call returns no page");
    }

    private static List<Row> collectColumns(
            CsvBackend backend,
            long connectionId,
            long statementId,
            OperationResponse first) {
        List<Row> rows = new ArrayList<>(first.getPage().getRowsList());
        boolean hasMore = first.getPage().getHasMore();
        while (hasMore) {
            OperationResponse next = backend.fetch(connectionId, statementId, 0);
            rows.addAll(next.getPage().getRowsList());
            hasMore = next.getPage().getHasMore();
        }
        return rows;
    }

    @Test
    void allocatesConnectsAndDisconnects() {
        Connected fixture = connected();

        assertTrue(fixture.backend().disconnect(fixture.connectionId()).getSuccess());
        assertTrue(fixture.backend().freeConnect(fixture.connectionId()).getSuccess());
    }

    @Test
    void rejectsFailingConnectionString() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();

        assertEquals("08001", backend.connect(connectionId, "  ").getSqlState());
        assertEquals("28000", backend.connect(connectionId, "DSN=FAIL").getSqlState());
    }

    @Test
    void rejectsUnknownConnections() {
        CsvBackend backend = TestData.backend();

        assertEquals("HY000", backend.connect(99, "DSN=mock").getSqlState());
        assertEquals("08003", backend.disconnect(99).getSqlState());
    }

    @Test
    void validatesEnvironmentAttributes() {
        CsvBackend backend = TestData.backend();

        assertTrue(backend.setEnvAttr(200, 3).getSuccess());
        assertEquals("HY024", backend.setEnvAttr(200, 99).getSqlState());
        assertEquals("HY092", backend.setEnvAttr(1234, 3).getSqlState());
    }

    @Test
    void execDirectReturnsTheFirstPage() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select customer_id from customers order by customer_id",
            0);

        assertTrue(response.getSuccess());
        assertEquals("customer_id", response.getResult().getColumns(0).getName());
        assertEquals(2, response.getPage().getRowsCount());
        assertTrue(response.getPage().getHasMore());
        assertEquals(1L, response.getPage().getRows(0).getCells(0).getValue().getInteger());
        assertEquals(2L, response.getPage().getRows(1).getCells(0).getValue().getInteger());
    }

    @Test
    void staticExecuteRetainsABoundedSnapshotAndPagesByStartRow() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select customer_id from customers order by customer_id",
            List.of(),
            0,
            true,
            3);

        assertTrue(response.getSuccess());
        assertEquals(2, response.getPage().getRowsCount());
        assertEquals(1L, response.getPage().getFirstRow());
        assertEquals(3L, response.getPage().getRowCount());
        assertTrue(response.getPage().getHasMore());

        OperationResponse second = fixture.backend().fetch(fixture.connectionId(), 1, 0, 3);
        assertEquals(1, second.getPage().getRowsCount());
        assertEquals(3L, second.getPage().getFirstRow());
        assertEquals(3L, second.getPage().getRowCount());
        assertFalse(second.getPage().getHasMore());

        // A request past the end echoes the requested start.
        OperationResponse past = fixture.backend().fetch(fixture.connectionId(), 1, 0, 4);
        assertEquals(0, past.getPage().getRowsCount());
        assertEquals(4L, past.getPage().getFirstRow());
        assertEquals(3L, past.getPage().getRowCount());
    }

    @Test
    void setPosUpdatesAndRefreshesTheStaticSnapshot() {
        Connected fixture = connected();
        assertTrue(fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select customer_id from customers order by customer_id",
            List.of(),
            0,
            true,
            0).getSuccess());

        SetPosRequest update = SetPosRequest.newBuilder()
            .setConnectionId(fixture.connectionId())
            .setStatementId(1)
            .setRowNumber(1)
            .setOperation(SetPosOperation.SET_POS_OPERATION_UPDATE)
            .addValues(SetPosValue.newBuilder()
                .setColumn(1)
                .setValue(Cell.newBuilder()
                    .setNull(false)
                    .setValue(Value.newBuilder().setInteger(42))))
            .build();
        assertTrue(fixture.backend().setPos(fixture.connectionId(), 1, update).getSuccess());

        SetPosRequest refresh = SetPosRequest.newBuilder()
            .setConnectionId(fixture.connectionId())
            .setStatementId(1)
            .setRowNumber(1)
            .setOperation(SetPosOperation.SET_POS_OPERATION_REFRESH)
            .build();
        OperationResponse refreshed = fixture.backend().setPos(fixture.connectionId(), 1, refresh);
        assertTrue(refreshed.getSuccess());
        assertEquals(
            42L, refreshed.getPage().getRows(0).getCells(0).getValue().getInteger());
    }

    @Test
    void catalogPagesReportTheSnapshotAndSliceByStartRow() {
        Connected fixture = connected();

        OperationResponse first = fixture.backend().getTables(
            fixture.connectionId(), 1, null, null, null, null, 1);
        assertEquals(1, first.getPage().getRowsCount());
        assertEquals(1L, first.getPage().getFirstRow());
        assertEquals(2L, first.getPage().getRowCount());
        assertTrue(first.getPage().getHasMore());

        OperationResponse second = fixture.backend().fetch(fixture.connectionId(), 1, 1, 2);
        assertEquals(1, second.getPage().getRowsCount());
        assertEquals(2L, second.getPage().getFirstRow());
        assertEquals(2L, second.getPage().getRowCount());
        assertFalse(second.getPage().getHasMore());
    }

    @Test
    void staticPagesCarryBookmarksAndFetchByBookmark() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select customer_id from customers order by customer_id",
            List.of(),
            2,
            true,
            0);
        assertTrue(response.getSuccess());
        assertEquals(1L, response.getPage().getFirstRow());
        assertEquals(1L, response.getPage().getRows(0).getBookmark());
        assertEquals(2L, response.getPage().getRows(1).getBookmark());

        // A bookmark fetch resolves the named row plus its offset.
        OperationResponse byBookmark =
            fixture.backend().fetch(fixture.connectionId(), 1, 2, 0, 2, 0);
        assertTrue(byBookmark.getSuccess());
        assertEquals(2L, byBookmark.getPage().getFirstRow());
        assertEquals(2L, byBookmark.getPage().getRows(0).getBookmark());

        OperationResponse offset =
            fixture.backend().fetch(fixture.connectionId(), 1, 2, 0, 1, 1);
        assertTrue(offset.getSuccess());
        assertEquals(2L, offset.getPage().getFirstRow());
        assertEquals(2L, offset.getPage().getRows(0).getBookmark());

        // A bookmark past the snapshot is the reference's invalid bookmark.
        OperationResponse past =
            fixture.backend().fetch(fixture.connectionId(), 1, 2, 0, 99, 0);
        assertFalse(past.getSuccess());
        assertEquals("HY111", past.getSqlState());
    }

    private static Parameter integerParameter(long integer) {
        return Parameter.newBuilder()
            .setNumber(1)
            .setSqlType(4)
            .setValue(Cell.newBuilder()
                .setNull(false)
                .setValue(Value.newBuilder().setInteger(integer)))
            .build();
    }

    @Test
    void execDirectSubstitutesBoundParameters() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select name from customers where customer_id = ?",
            List.of(integerParameter(2)),
            0);

        assertTrue(response.getSuccess());
        assertEquals(1, response.getResult().getColumnsCount());
        assertEquals(1, response.getPage().getRowsCount());
        assertEquals("Bob", response.getPage().getRows(0).getCells(0).getValue().getText());
    }

    @Test
    void executeSubstitutesTheCurrentParameterValues() {
        Connected fixture = connected();
        assertTrue(fixture.backend().prepare(
            fixture.connectionId(),
            1,
            "select name from customers where customer_id = ?").getSuccess());

        OperationResponse first = fixture.backend().execute(
            fixture.connectionId(), 1, List.of(integerParameter(1)), 0);
        assertEquals("Alice", first.getPage().getRows(0).getCells(0).getValue().getText());

        OperationResponse second = fixture.backend().execute(
            fixture.connectionId(), 1, List.of(integerParameter(2)), 0);
        assertEquals("Bob", second.getPage().getRows(0).getCells(0).getValue().getText());
    }

    private static Parameter outputParameter(int number, int sqlType) {
        return Parameter.newBuilder()
            .setNumber(number)
            .setSqlType(sqlType)
            .setInputOutputType(4)
            .build();
    }

    @Test
    void execDirectAttachesDeterministicOutputParameters() {
        Connected fixture = connected();

        Parameter inputOutput = Parameter.newBuilder()
            .setNumber(1)
            .setSqlType(4)
            .setValue(Cell.newBuilder()
                .setNull(false)
                .setValue(Value.newBuilder().setInteger(1)))
            .setInputOutputType(2)
            .build();
        OperationResponse response = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select name from customers where customer_id = ?",
            List.of(inputOutput),
            0);

        assertTrue(response.getSuccess());
        assertEquals(
            "Alice", response.getPage().getRows(0).getCells(0).getValue().getText());
        assertEquals(1, response.getOutputParametersCount());
        assertEquals(1, response.getOutputParameters(0).getNumber());
        assertEquals(
            41L, response.getOutputParameters(0).getValue().getValue().getInteger());

        OperationResponse inputOnly = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select name from customers where customer_id = ?",
            List.of(integerParameter(2)),
            0);
        assertEquals(0, inputOnly.getOutputParametersCount());
    }

    @Test
    void outputOnlyBindingsAreNotSubstitutedAndOutputNullIsANullCell() {
        Connected fixture = connected();
        assertTrue(fixture.backend().prepare(
            fixture.connectionId(),
            1,
            "select name from customers where customer_id = 1").getSuccess());

        OperationResponse response = fixture.backend().execute(
            fixture.connectionId(), 1, List.of(outputParameter(1, 12)), 0);
        assertTrue(response.getSuccess());
        assertEquals(1, response.getOutputParametersCount());
        assertEquals(
            "output-1", response.getOutputParameters(0).getValue().getValue().getText());

        assertTrue(fixture.backend().prepare(
            fixture.connectionId(),
            1,
            "select name from customers where customer_id = 1 -- OUTPUT_NULL").getSuccess());
        OperationResponse nulls = fixture.backend().execute(
            fixture.connectionId(), 1, List.of(outputParameter(1, 12)), 0);
        assertTrue(nulls.getSuccess());
        assertEquals(1, nulls.getOutputParametersCount());
        assertTrue(nulls.getOutputParameters(0).getValue().getNull());

        OperationResponse failed = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "not modeled",
            List.of(outputParameter(1, 12)),
            0);
        assertFalse(failed.getSuccess());
        assertEquals(0, failed.getOutputParametersCount());
    }

    @Test
    void markerCountMismatchIs07002() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select name from customers where customer_id = ?",
            0);

        assertFalse(response.getSuccess());
        assertEquals("07002", response.getSqlState());
    }

    @Test
    void pagesContinueUntilNoRowsRemain() {
        Connected fixture = connected();
        fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select customer_id from customers order by customer_id",
            0);

        assertEquals(2, fixture.backend().fetch(fixture.connectionId(), 1, 0)
            .getPage().getRowsCount());
        OperationResponse last = fixture.backend().fetch(fixture.connectionId(), 1, 0);
        assertEquals(2, last.getPage().getRowsCount());
        assertFalse(last.getPage().getHasMore());
        assertTrue(fixture.backend().fetch(fixture.connectionId(), 1, 0)
            .getPage().getRowsList().isEmpty());
    }

    @Test
    void execDirectReturnsNoRowsForAnEmptyResultSet() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select customer_id from customers where 1 = 0",
            0);

        assertTrue(response.getSuccess());
        assertEquals(1, response.getResult().getColumnsCount());
        assertTrue(response.getPage().getRowsList().isEmpty());
    }

    @Test
    void fetchReturnsAnEmptyPage() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().fetch(fixture.connectionId(), 1, 0);

        assertTrue(response.getSuccess());
        assertTrue(response.getPage().getRowsList().isEmpty());
    }

    @Test
    void fetchRequiresConnectedConnection() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();

        assertEquals("08003", backend.fetch(connectionId, 1, 0).getSqlState());
        assertEquals("08003", backend.fetch(99, 1, 0).getSqlState());
    }

    @Test
    void execDirectRequiresConnectedConnection() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();

        assertEquals("08003", backend.execDirect(connectionId, 1, "select 1", 0).getSqlState());
        assertEquals("08003", backend.execDirect(99, 1, "select 1", 0).getSqlState());
    }

    /** A statement outside the one catalog is an execute-path miss (ADR 0017). */
    private static void assertCatalogMiss(OperationResponse reply) {
        assertFalse(reply.getSuccess());
        assertEquals("HYC00", reply.getSqlState(), reply.getErrorMessage());
        assertFalse(reply.getErrorMessage().isEmpty(), "a catalog miss carries a diagnostic");
        assertNotEquals("IM001", reply.getSqlState());
        assertNotEquals("HY000", reply.getSqlState());
        assertFalse(reply.hasResult(), "a catalog miss returns no result");
    }

    @Test
    void execDirectMatchesOnlyTheNormalizedCatalog() {
        Connected fixture = connected();
        // The host normalizer rewrites a bracketed identifier to a double-quoted
        // one; the catalog stores only that ANSI output (ADR 0017 §3). Built from
        // char constants so the source stays ASCII: `café😀` and `😀ab`.
        String cafeEmoji = "caf" + (char) 0x00E9 + (char) 0xD83D + (char) 0xDE00;
        String emojiAb = "" + (char) 0xD83D + (char) 0xDE00 + "ab";

        for (String alias : new String[] {cafeEmoji, emojiAb}) {
            OperationResponse normalized = fixture.backend().execDirect(
                fixture.connectionId(),
                1,
                "select name as \"" + alias + "\" from customers where 1 = 0",
                0);

            assertTrue(normalized.getSuccess(), normalized.getErrorMessage());
            assertEquals(1, normalized.getResult().getColumnsCount());
            assertEquals(alias, normalized.getResult().getColumns(0).getName());
            assertEquals(-9, normalized.getResult().getColumns(0).getTypeCode());
            assertEquals(64L, normalized.getResult().getColumns(0).getColumnSize());
            assertTrue(normalized.getPage().getRowsList().isEmpty());

            // The raw bracketed spelling reaching the backend unnormalized is a
            // miss, never a raw fallback.
            assertCatalogMiss(fixture.backend().execDirect(
                fixture.connectionId(),
                1,
                "select name as [" + alias + "] from customers where 1 = 0",
                0));
        }

        // A plain `TOP` and a `{ fn convert(...) }` escape are host-normalizer
        // rewrites; if one reaches the backend unnormalized it is a miss.
        assertCatalogMiss(fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select top 1 name from customers order by customer_id",
            0));
        assertCatalogMiss(fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select { fn convert(customer_id, SQL_INTEGER) } from customers",
            0));
    }

    @Test
    void rejectsUnknownQueries() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select * from nowhere",
            0);

        assertCatalogMiss(response);
    }

    @Test
    void nonQuerySucceedsWithoutAResultOrPage() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "set nocount on",
            0);

        assertTrue(response.getSuccess());
        assertFalse(response.hasResult());
        assertFalse(response.hasPage());

        // A DDL non-query's count does not apply, so it carries no
        // unavailable-count flag.
        OperationResponse ddl = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "create table #row_count_temp (id int not null, name varchar(20) null)",
            0);
        assertTrue(ddl.getSuccess());
        assertFalse(ddl.hasAffectedRows());
        assertFalse(ddl.hasAffectedRowsUnavailable());
    }

    @Test
    void searchedDmlReportsItsAffectedRowCount() {
        Connected fixture = connected();

        OperationResponse update = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "update customers set name = name where customer_id <= 2",
            0);
        assertTrue(update.getSuccess());
        assertTrue(update.hasAffectedRows());
        assertEquals(2L, update.getAffectedRows());
        assertFalse(update.hasResult());
        assertFalse(update.hasPage());

        OperationResponse insert = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "insert into #row_count_temp (id, name) values (1, 'a')",
            0);
        assertTrue(insert.getSuccess());
        assertEquals(1L, insert.getAffectedRows());

        OperationResponse delete = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "delete from #row_count_temp where id <= 2",
            0);
        assertTrue(delete.getSuccess());
        assertEquals(2L, delete.getAffectedRows());

        // SET NOCOUNT ON suppresses the count for this connection only.
        assertTrue(fixture.backend().execDirect(
            fixture.connectionId(), 1, "set nocount on", 0).getSuccess());
        OperationResponse suppressed = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "update customers set name = name where customer_id <= 2",
            0);
        assertTrue(suppressed.getSuccess());
        assertFalse(suppressed.hasAffectedRows());
        assertTrue(suppressed.hasAffectedRowsUnavailable());
    }

    @Test
    void zeroRowSearchedDmlIsNoData() {
        Connected fixture = connected();

        OperationResponse update = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "update #row_count_temp set name = name where id = 99",
            0);
        assertFalse(update.getSuccess());
        assertEquals(OperationStatus.OPERATION_STATUS_NO_DATA, update.getStatus());
        assertFalse(update.hasResult());
        assertFalse(update.hasPage());

        OperationResponse delete = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "delete from #row_count_temp where id = 99",
            0);
        assertFalse(delete.getSuccess());
        assertEquals(OperationStatus.OPERATION_STATUS_NO_DATA, delete.getStatus());
    }

    @Test
    void preparedSearchedDmlReportsItsAffectedRowCount() {
        Connected fixture = connected();
        assertTrue(fixture.backend().prepare(
            fixture.connectionId(),
            1,
            "update customers set name = name where customer_id <= 2").getSuccess());

        OperationResponse executed = fixture.backend().execute(fixture.connectionId(), 1, 0);

        assertTrue(executed.getSuccess());
        assertTrue(executed.hasAffectedRows());
        assertEquals(2L, executed.getAffectedRows());
        assertFalse(executed.hasResult());
        assertFalse(executed.hasPage());
    }

    @Test
    void preparedSearchedDmlUnderNocountReportsAnUnavailableCount() {
        Connected fixture = connected();
        assertTrue(fixture.backend().prepare(
            fixture.connectionId(),
            1,
            "update customers set name = name where customer_id <= 2").getSuccess());
        assertTrue(fixture.backend().execDirect(
            fixture.connectionId(), 2, "set nocount on", 0).getSuccess());

        OperationResponse executed = fixture.backend().execute(fixture.connectionId(), 1, 0);

        assertTrue(executed.getSuccess());
        assertFalse(executed.hasAffectedRows());
        assertTrue(executed.hasAffectedRowsUnavailable());
        assertFalse(executed.hasResult());
        assertFalse(executed.hasPage());

        // A prepared DDL non-query does not set the flag.
        assertTrue(fixture.backend().prepare(
            fixture.connectionId(),
            1,
            "create table #row_count_temp (id int not null, name varchar(20) null)").getSuccess());
        OperationResponse ddl = fixture.backend().execute(fixture.connectionId(), 1, 0);
        assertTrue(ddl.getSuccess());
        assertFalse(ddl.hasAffectedRows());
        assertFalse(ddl.hasAffectedRowsUnavailable());
    }

    @Test
    void queryCasesReturnTheExpectedShapes() {
        Connected fixture = connected();

        OperationResponse customers = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id",
            0);
        assertEquals(7, customers.getResult().getColumnsCount());
        assertEquals("name", customers.getResult().getColumns(1).getName());
        assertEquals(2, customers.getPage().getRowsCount());
        assertEquals("Alice", customers.getPage().getRows(0)
            .getCells(1).getValue().getText());
        assertEquals(500_000L, customers.getPage().getRows(0)
            .getCells(4).getValue().getDecimalValue().getUnscaled());
        assertEquals(2, customers.getPage().getRows(0)
            .getCells(4).getValue().getDecimalValue().getScale());
        assertTrue(customers.getPage().getRows(0).getCells(5).getValue().getBit());

        // The connection allows one active statement at a time.
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 1).getSuccess());
        OperationResponse revenue = fixture.backend().execDirect(
            fixture.connectionId(),
            2,
            "select c.country, sum(o.revenue) as revenue from customers c join orders o on c.customer_id = o.customer_id group by c.country order by c.country",
            0);
        assertEquals("CA", revenue.getPage().getRows(0).getCells(0).getValue().getText());
        assertEquals(5_025L, revenue.getPage().getRows(0)
            .getCells(1).getValue().getDecimalValue().getUnscaled());
    }

    @Test
    void prepareReturnsTheCatalogMetadataForAKnownSelect() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().prepare(
            fixture.connectionId(),
            1,
            "select customer_id, name from customers order by customer_id");

        assertTrue(response.getSuccess());
        assertEquals(2, response.getResult().getColumnsCount());
        assertEquals("customer_id", response.getResult().getColumns(0).getName());
        assertEquals("name", response.getResult().getColumns(1).getName());
        assertFalse(response.hasPage());
    }

    @Test
    void prepareSucceedsWithoutMetadataForNonQueryOrUnknownSql() {
        Connected fixture = connected();

        OperationResponse nonQuery = fixture.backend().prepare(
            fixture.connectionId(), 1, "set nocount on");
        assertTrue(nonQuery.getSuccess());
        assertFalse(nonQuery.hasResult());
        assertFalse(nonQuery.hasPage());

        OperationResponse unknown = fixture.backend().prepare(
            fixture.connectionId(), 2, "select * from missing_table");
        assertTrue(unknown.getSuccess());
        assertFalse(unknown.hasResult());
    }

    @Test
    void prepareClearsTheCatalogCursor() {
        Connected fixture = connected();
        assertTrue(fixture.backend().getTables(
            fixture.connectionId(), 1, null, null, null, null, 1).getSuccess());
        assertFalse(fixture.backend().fetch(
            fixture.connectionId(), 1, 0).getPage().getRowsList().isEmpty());

        assertTrue(fixture.backend().prepare(
            fixture.connectionId(),
            1,
            "select customer_id from customers order by customer_id").getSuccess());

        assertTrue(fixture.backend().fetch(
            fixture.connectionId(), 1, 0).getPage().getRowsList().isEmpty());
    }

    @Test
    void prepareRequiresConnectedConnection() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();

        assertEquals("08003", backend.prepare(connectionId, 1, "select 1").getSqlState());
        assertEquals("08003", backend.prepare(99, 1, "select 1").getSqlState());
    }

    @Test
    void describeParamReportsEachMarker() {
        Connected fixture = connected();
        assertTrue(fixture.backend().prepare(
            fixture.connectionId(),
            1,
            "select customer_id from customers where customer_id = ? and name = ?").getSuccess());

        DescribeParamResponse first =
            fixture.backend().describeParam(fixture.connectionId(), 1, 1);
        assertTrue(first.getSuccess());
        assertEquals(12, first.getParameter().getDataType());
        assertEquals(10L, first.getParameter().getColumnSize());
        assertEquals(0, first.getParameter().getDecimalDigits());
        assertEquals(1, first.getParameter().getNullable());

        DescribeParamResponse second =
            fixture.backend().describeParam(fixture.connectionId(), 1, 2);
        assertTrue(second.getSuccess());
        assertEquals(20L, second.getParameter().getColumnSize());
    }

    @Test
    void describeParamRejectsAMissingStatementOrParameter() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();
        assertEquals("08003", backend.describeParam(connectionId, 1, 1).getSqlState());
        assertEquals("08003", backend.describeParam(99, 1, 1).getSqlState());

        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        assertEquals("HY010", backend.describeParam(connectionId, 1, 1).getSqlState());

        assertTrue(backend.prepare(
            connectionId,
            1,
            "select customer_id from customers where customer_id = ?").getSuccess());
        assertEquals("07009", backend.describeParam(connectionId, 1, 0).getSqlState());
        assertEquals("07009", backend.describeParam(connectionId, 1, 2).getSqlState());
    }

    @Test
    void describeParamIgnoresAMarkerInsideAStringLiteral() {
        Connected fixture = connected();
        assertTrue(fixture.backend().prepare(
            fixture.connectionId(),
            1,
            "select '?' from customers where customer_id = ?").getSuccess());

        assertTrue(fixture.backend().describeParam(fixture.connectionId(), 1, 1).getSuccess());
        assertEquals(
            "07009", fixture.backend().describeParam(fixture.connectionId(), 1, 2).getSqlState());
    }

    @Test
    void describeParamAnswersAfterASuccessfulDirectExecute() {
        Connected fixture = connected();
        // A prior prepare on the same statement must not answer the describe:
        // its two markers would otherwise make parameter 2 valid.
        assertTrue(fixture.backend().prepare(
            fixture.connectionId(),
            1,
            "select customer_id from customers where customer_id = ? and name = ?").getSuccess());
        OperationResponse executed = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select name from customers where customer_id = ?",
            List.of(integerParameter(2)),
            0);
        assertTrue(executed.getSuccess(), executed.getSqlState());

        DescribeParamResponse first =
            fixture.backend().describeParam(fixture.connectionId(), 1, 1);
        assertTrue(first.getSuccess());
        assertEquals(10L, first.getParameter().getColumnSize());
        // The retained text is the original query, so its single marker
        // answers parameter 1 and a number past it is 07009.
        assertEquals(
            "07009", fixture.backend().describeParam(fixture.connectionId(), 1, 2).getSqlState());

        // Freeing the statement drops the retained direct-execute text.
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 1).getSuccess());
        assertEquals(
            "HY010", fixture.backend().describeParam(fixture.connectionId(), 1, 1).getSqlState());
    }

    @Test
    void executeRunsThePreparedQuery() {
        Connected fixture = connected();
        assertTrue(fixture.backend().prepare(
            fixture.connectionId(),
            1,
            "select customer_id, name from customers order by customer_id").getSuccess());

        OperationResponse response = fixture.backend().execute(fixture.connectionId(), 1, 0);

        assertTrue(response.getSuccess());
        assertEquals(2, response.getResult().getColumnsCount());
        assertEquals("customer_id", response.getResult().getColumns(0).getName());
        assertEquals(2, response.getPage().getRowsCount());
        assertTrue(response.getPage().getHasMore());
        assertEquals(1L, response.getPage().getRows(0).getCells(0).getValue().getInteger());
    }

    @Test
    void executeCanRunThePreparedQueryAgain() {
        Connected fixture = connected();
        assertTrue(fixture.backend().prepare(
            fixture.connectionId(),
            1,
            "select customer_id from customers order by customer_id").getSuccess());

        assertTrue(fixture.backend().execute(fixture.connectionId(), 1, 0).getSuccess());
        OperationResponse second = fixture.backend().execute(fixture.connectionId(), 1, 0);

        assertTrue(second.getSuccess());
        assertEquals(2, second.getPage().getRowsCount());
        assertEquals(1L, second.getPage().getRows(0).getCells(0).getValue().getInteger());
    }

    @Test
    void executeSucceedsWithoutAResultForNonQueryOrEmptyStatement() {
        Connected fixture = connected();

        assertTrue(fixture.backend().prepare(
            fixture.connectionId(), 1, "set nocount on").getSuccess());
        OperationResponse nonQuery = fixture.backend().execute(fixture.connectionId(), 1, 0);
        assertTrue(nonQuery.getSuccess());
        assertFalse(nonQuery.hasResult());
        assertFalse(nonQuery.hasPage());
        // A non-query has no cursor, so it executes again.
        assertTrue(fixture.backend().execute(fixture.connectionId(), 1, 0).getSuccess());

        assertTrue(fixture.backend().prepare(
            fixture.connectionId(), 2, "").getSuccess());
        OperationResponse empty = fixture.backend().execute(fixture.connectionId(), 2, 0);
        assertTrue(empty.getSuccess());
        assertFalse(empty.hasResult());
        assertFalse(empty.hasPage());
    }

    @Test
    void execDirectClearsTheCatalogCursorForANonQuery() {
        Connected fixture = connected();
        assertTrue(fixture.backend().getTables(
            fixture.connectionId(), 1, null, null, null, null, 1).getSuccess());

        assertTrue(fixture.backend().execDirect(
            fixture.connectionId(), 1, "set nocount on", 0).getSuccess());

        assertTrue(fixture.backend().fetch(
            fixture.connectionId(), 1, 0).getPage().getRowsList().isEmpty());
    }

    @Test
    void execDirectClearsThePreparedStatement() {
        Connected fixture = connected();
        assertTrue(fixture.backend().prepare(
            fixture.connectionId(), 1, "set nocount on").getSuccess());
        // A direct execution replaces the prepared state, so a later execute
        // is HY010 even though a direct cursor is open.
        assertTrue(fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select customer_id from customers order by customer_id",
            1).getSuccess());
        assertFalse(fixture.backend().fetch(
            fixture.connectionId(), 1, 0).getPage().getRowsList().isEmpty());

        assertEquals(
            "HY010", fixture.backend().execute(fixture.connectionId(), 1, 0).getSqlState());
    }

    @Test
    void executeRequiresAPreparedStatement() {
        Connected fixture = connected();

        assertEquals("HY010", fixture.backend()
            .execute(fixture.connectionId(), 1, 0).getSqlState());

        // Unknown SQL prepares and surfaces its deferred error at execute,
        // where a catalog miss is HYC00.
        assertTrue(fixture.backend().prepare(
            fixture.connectionId(), 1, "select * from missing_table").getSuccess());
        OperationResponse response = fixture.backend().execute(fixture.connectionId(), 1, 0);
        assertCatalogMiss(response);
    }

    @Test
    void executeRequiresConnectedConnection() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();

        assertEquals("08003", backend.execute(connectionId, 1, 0).getSqlState());
        assertEquals("08003", backend.execute(99, 1, 0).getSqlState());
    }

    @Test
    void preparedStateIsDroppedByFreeStmtAndDisconnect() {
        Connected fixture = connected();

        assertTrue(fixture.backend().prepare(
            fixture.connectionId(), 1,
            "select customer_id from customers order by customer_id").getSuccess());
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 1).getSuccess());
        assertEquals("HY010", fixture.backend()
            .execute(fixture.connectionId(), 1, 0).getSqlState());

        assertTrue(fixture.backend().prepare(
            fixture.connectionId(), 2, "set nocount on").getSuccess());
        assertTrue(fixture.backend().disconnect(fixture.connectionId()).getSuccess());
        assertTrue(fixture.backend().connect(fixture.connectionId(), "DSN=mock").getSuccess());
        assertEquals("HY010", fixture.backend()
            .execute(fixture.connectionId(), 2, 0).getSqlState());
    }

    @Test
    void freesAStatementAndItsCursor() {
        Connected fixture = connected();
        assertTrue(fixture.backend().execDirect(
            fixture.connectionId(),
            7,
            "select customer_id from customers order by customer_id",
            0).getSuccess());

        OperationResponse response = fixture.backend().freeStmt(fixture.connectionId(), 7);

        assertTrue(response.getSuccess());
        assertEquals(fixture.connectionId(), response.getConnectionId());
        assertTrue(fixture.backend().fetch(fixture.connectionId(), 7, 0)
            .getPage().getRowsList().isEmpty());
    }

    @Test
    void oneStatementPerConnectionHasResultsPending() {
        Connected fixture = connected();
        String select = "select customer_id from customers order by customer_id";

        assertTrue(fixture.backend().execDirect(
            fixture.connectionId(), 1, select, 0).getSuccess());
        // Re-executing the same statement replaces its own cursor.
        assertTrue(fixture.backend().execDirect(
            fixture.connectionId(), 1, select, 0).getSuccess());

        // A second statement cannot open a cursor while the first holds the
        // connection, and the failed call leaves the second statement idle.
        OperationResponse busy = fixture.backend().execDirect(
            fixture.connectionId(), 2, select, 0);
        assertFalse(busy.getSuccess());
        assertEquals("HY000", busy.getSqlState());
        assertEquals(
            "Connection is busy with results for another hstmt",
            busy.getErrorMessage());
        assertTrue(fixture.backend().fetch(fixture.connectionId(), 2, 0)
            .getPage().getRowsList().isEmpty());

        // Freeing the first statement releases the connection.
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 1).getSuccess());
        assertTrue(fixture.backend().execDirect(
            fixture.connectionId(), 2, select, 0).getSuccess());
    }

    @Test
    void freeCursorReleasesTheSlotAndKeepsThePreparedState() {
        Connected fixture = connected();
        String select = "select customer_id from customers order by customer_id";

        assertTrue(fixture.backend().execDirect(
            fixture.connectionId(), 1, select, 0).getSuccess());
        assertFalse(fixture.backend().execDirect(
            fixture.connectionId(), 2, select, 0).getSuccess());

        // A cursor close releases the connection so a second statement can
        // execute, without freeing the first statement.
        assertTrue(fixture.backend().freeCursor(fixture.connectionId(), 1).getSuccess());
        assertTrue(fixture.backend().execDirect(
            fixture.connectionId(), 2, select, 0).getSuccess());
        assertTrue(fixture.backend().freeCursor(fixture.connectionId(), 2).getSuccess());

        // Close is not free: a prepared statement survives a cursor close and
        // is executable again. The release is idempotent.
        assertTrue(fixture.backend().prepare(
            fixture.connectionId(), 3, select).getSuccess());
        assertTrue(fixture.backend().execute(
            fixture.connectionId(), 3, 0).getSuccess());
        assertTrue(fixture.backend().freeCursor(fixture.connectionId(), 3).getSuccess());
        assertTrue(fixture.backend().execute(
            fixture.connectionId(), 3, 0).getSuccess());
        assertTrue(fixture.backend().freeCursor(fixture.connectionId(), 3).getSuccess());
    }

    @Test
    void getTablesReturnsTheSampleCatalog() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().getTables(
            fixture.connectionId(), 1, null, null, null, null, 0);

        assertTrue(response.getSuccess());
        assertEquals(5, response.getResult().getColumnsCount());
        assertEquals("TABLE_CAT", response.getResult().getColumns(0).getName());
        assertEquals("TABLE_SCHEM", response.getResult().getColumns(1).getName());
        assertEquals("TABLE_NAME", response.getResult().getColumns(2).getName());
        assertEquals("TABLE_TYPE", response.getResult().getColumns(3).getName());
        assertEquals("REMARKS", response.getResult().getColumns(4).getName());
        assertEquals(2, response.getPage().getRowsCount());
        assertFalse(response.getPage().getHasMore());
        assertTrue(response.getPage().getRows(0).getCells(0).getNull());
        assertTrue(response.getPage().getRows(0).getCells(1).getNull());
        assertEquals("customers",
            response.getPage().getRows(0).getCells(2).getValue().getText());
        assertEquals("TABLE",
            response.getPage().getRows(0).getCells(3).getValue().getText());
        assertTrue(response.getPage().getRows(0).getCells(4).getNull());
        assertEquals("orders",
            response.getPage().getRows(1).getCells(2).getValue().getText());
    }

    @Test
    void getTablesAppliesThePatternAndValueListFilters() {
        Connected fixture = connected();

        OperationResponse exact = fixture.backend().getTables(
            fixture.connectionId(), 1, null, null, "customers", null, 0);
        assertEquals(1, exact.getPage().getRowsCount());
        assertEquals("customers",
            exact.getPage().getRows(0).getCells(2).getValue().getText());
        // The connection allows one active statement at a time.
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 1).getSuccess());

        OperationResponse wildcard = fixture.backend().getTables(
            fixture.connectionId(), 2, null, null, "c%", null, 0);
        assertEquals(1, wildcard.getPage().getRowsCount());
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 2).getSuccess());

        OperationResponse noMatch = fixture.backend().getTables(
            fixture.connectionId(), 3, null, null, "no_such_table_xyz", null, 0);
        assertTrue(noMatch.getSuccess());
        assertTrue(noMatch.getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 3).getSuccess());

        // An empty TableType applies no restriction in the sample backend.
        OperationResponse emptyType = fixture.backend().getTables(
            fixture.connectionId(), 4, null, null, null, "", 0);
        assertEquals(2, emptyType.getPage().getRowsCount());
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 4).getSuccess());

        OperationResponse view = fixture.backend().getTables(
            fixture.connectionId(), 5, null, null, null, "'VIEW'", 0);
        assertTrue(view.getPage().getRowsList().isEmpty());
    }

    @Test
    void getTablesTreatsAnEmptyFilterAsTheEmptyString() {
        Connected fixture = connected();

        OperationResponse emptyTable = fixture.backend().getTables(
            fixture.connectionId(), 1, null, null, "", null, 0);
        assertTrue(emptyTable.getPage().getRowsList().isEmpty());

        // The sample has NULL catalog/schema, so any non-null filter is no
        // match.
        assertTrue(fixture.backend().getTables(
            fixture.connectionId(), 2, "", null, null, null, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getTables(
            fixture.connectionId(), 3, null, "%", null, null, 0)
            .getPage().getRowsList().isEmpty());
    }

    @Test
    void getTablesPagesWithFetch() {
        Connected fixture = connected();

        OperationResponse first = fixture.backend().getTables(
            fixture.connectionId(), 1, null, null, null, null, 1);
        assertEquals(1, first.getPage().getRowsCount());
        assertTrue(first.getPage().getHasMore());

        OperationResponse second = fixture.backend().fetch(fixture.connectionId(), 1, 1);
        assertEquals(1, second.getPage().getRowsCount());
        assertFalse(second.getPage().getHasMore());
        assertTrue(fixture.backend().fetch(fixture.connectionId(), 1, 1)
            .getPage().getRowsList().isEmpty());
    }

    @Test
    void getTablesRequiresConnectedConnection() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();

        assertEquals("08003", backend.getTables(
            connectionId, 1, null, null, null, null, 0).getSqlState());
        assertEquals("08003", backend.getTables(
            99, 1, null, null, null, null, 0).getSqlState());
    }

    @Test
    void getTablesClearsThePreparedStatement() {
        Connected fixture = connected();
        assertTrue(fixture.backend().prepare(
            fixture.connectionId(),
            1,
            "select customer_id from customers order by customer_id").getSuccess());

        assertTrue(fixture.backend().getTables(
            fixture.connectionId(), 1, null, null, null, null, 0).getSuccess());

        assertEquals("HY010",
            fixture.backend().execute(fixture.connectionId(), 1, 0).getSqlState());
    }

    @Test
    void getColumnsReturnsTheSampleCatalog() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().getColumns(
            fixture.connectionId(), 1, null, null, null, null, 0);

        assertTrue(response.getSuccess());
        assertEquals(18, response.getResult().getColumnsCount());
        assertEquals("TABLE_CAT", response.getResult().getColumns(0).getName());
        assertEquals("COLUMN_NAME", response.getResult().getColumns(3).getName());
        assertEquals("IS_NULLABLE", response.getResult().getColumns(17).getName());
        List<Row> rows = collectColumns(
            fixture.backend(), fixture.connectionId(), 1, response);
        assertEquals(14, rows.size());
        assertTrue(rows.get(0).getCells(0).getNull());
        assertTrue(rows.get(0).getCells(1).getNull());
        assertEquals("customers", rows.get(0).getCells(2).getValue().getText());
        assertEquals("customer_id", rows.get(0).getCells(3).getValue().getText());
        assertEquals(4, rows.get(0).getCells(4).getValue().getInteger());
        assertEquals("int", rows.get(0).getCells(5).getValue().getText());
        assertEquals("NO", rows.get(0).getCells(17).getValue().getText());
    }

    @Test
    void getPrimaryKeysReturnsTheSampleKeys() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().getPrimaryKeys(
            fixture.connectionId(), 1, null, null, "customers", 0);

        assertTrue(response.getSuccess());
        assertEquals(6, response.getResult().getColumnsCount());
        List<Row> rows = collectColumns(
            fixture.backend(), fixture.connectionId(), 1, response);
        assertEquals(1, rows.size());
        assertTrue(rows.get(0).getCells(0).getNull());
        assertTrue(rows.get(0).getCells(1).getNull());
        assertEquals("customers", rows.get(0).getCells(2).getValue().getText());
        assertEquals("customer_id", rows.get(0).getCells(3).getValue().getText());
        assertEquals(1, rows.get(0).getCells(4).getValue().getInteger());
        assertEquals("PK_customers", rows.get(0).getCells(5).getValue().getText());
    }

    @Test
    void getPrimaryKeyTableIsLiteral() {
        Connected fixture = connected();

        assertTrue(fixture.backend().getPrimaryKeys(
            fixture.connectionId(), 1, null, null, "c%", 0).getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getPrimaryKeys(
            fixture.connectionId(), 2, null, null, "", 0).getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getPrimaryKeys(
            fixture.connectionId(), 3, "flex_odbc_test", null, "customers", 0)
            .getPage().getRowsList().isEmpty());
    }

    @Test
    void getStatisticsReturnsTheTableStatisticAndIndex() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().getStatistics(
            fixture.connectionId(), 1, null, null, "customers", 1, 0, 0);

        assertTrue(response.getSuccess());
        assertEquals(13, response.getResult().getColumnsCount());
        List<Row> rows = collectColumns(
            fixture.backend(), fixture.connectionId(), 1, response);
        assertEquals(2, rows.size());
        assertEquals(0, rows.get(0).getCells(6).getValue().getInteger());
        assertEquals(6, rows.get(0).getCells(10).getValue().getInteger());
        assertEquals("PK_customers", rows.get(1).getCells(5).getValue().getText());
        assertEquals("customer_id", rows.get(1).getCells(8).getValue().getText());
    }

    @Test
    void getStatisticsTableIsLiteral() {
        Connected fixture = connected();

        assertTrue(fixture.backend().getStatistics(
            fixture.connectionId(), 1, null, null, "c%", 1, 0, 0).getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getStatistics(
            fixture.connectionId(), 2, null, null, "order_", 1, 0, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getStatistics(
            fixture.connectionId(), 3, null, null, "", 1, 0, 0).getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getStatistics(
            fixture.connectionId(), 4, "flex_odbc_test", null, "customers", 1, 0, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getStatistics(
            fixture.connectionId(), 5, null, "dbo", "customers", 1, 0, 0)
            .getPage().getRowsList().isEmpty());
    }

    @Test
    void getSpecialColumnsReturnsThePrimaryKeyColumn() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().getSpecialColumns(
            fixture.connectionId(), 1, null, null, "customers", 1, 0, 0, 0);

        assertTrue(response.getSuccess());
        assertEquals(8, response.getResult().getColumnsCount());
        List<Row> rows = collectColumns(
            fixture.backend(), fixture.connectionId(), 1, response);
        assertEquals(1, rows.size());
        assertEquals(0, rows.get(0).getCells(0).getValue().getInteger());
        assertEquals("customer_id", rows.get(0).getCells(1).getValue().getText());
        assertEquals(4, rows.get(0).getCells(2).getValue().getInteger());
        assertEquals("INTEGER", rows.get(0).getCells(3).getValue().getText());
        assertEquals(10, rows.get(0).getCells(4).getValue().getInteger());
        assertEquals(4, rows.get(0).getCells(5).getValue().getInteger());
        assertEquals(0, rows.get(0).getCells(6).getValue().getInteger());
        assertEquals(1, rows.get(0).getCells(7).getValue().getInteger());
    }

    @Test
    void getSpecialColumnsRowverAndOtherScopesAreEmpty() {
        Connected fixture = connected();

        assertTrue(fixture.backend().getSpecialColumns(
            fixture.connectionId(), 1, null, null, "customers", 2, 0, 0, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getSpecialColumns(
            fixture.connectionId(), 2, null, null, "customers", 1, 1, 0, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getSpecialColumns(
            fixture.connectionId(), 3, null, null, "c%", 1, 0, 0, 0)
            .getPage().getRowsList().isEmpty());
    }

    @Test
    void getProceduresReturnsTheSampleCatalog() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().getProcedures(
            fixture.connectionId(), 1, null, "d%", "usp_%", 0);

        assertTrue(response.getSuccess());
        assertEquals(8, response.getResult().getColumnsCount());
        List<Row> rows = collectColumns(
            fixture.backend(), fixture.connectionId(), 1, response);
        assertEquals(2, rows.size());
        assertEquals("dbo", rows.get(0).getCells(1).getValue().getText());
        assertEquals("usp_customers", rows.get(0).getCells(2).getValue().getText());
        assertEquals(2, rows.get(0).getCells(7).getValue().getInteger());
    }

    @Test
    void getProceduresCatalogIsLiteral() {
        Connected fixture = connected();

        assertTrue(fixture.backend().getProcedures(
            fixture.connectionId(), 1, "flex_odbc_test", null, null, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getProcedures(
            fixture.connectionId(), 2, "fl%", null, null, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getProcedures(
            fixture.connectionId(), 3, "", null, null, 0)
            .getPage().getRowsList().isEmpty());
    }

    @Test
    void getProceduresSchemaAndProcArePatterns() {
        Connected fixture = connected();

        assertEquals(1, fixture.backend().getProcedures(
            fixture.connectionId(), 1, null, null, "usp_customer_", 0)
            .getPage().getRowsList().size());
        assertTrue(fixture.backend().getProcedures(
            fixture.connectionId(), 2, null, null, "no_such_proc_xyz", 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getProcedures(
            fixture.connectionId(), 3, null, null, "", 0)
            .getPage().getRowsList().isEmpty());
    }

    @Test
    void getTablePrivilegesReturnsTheSampleCatalog() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().getTablePrivileges(
            fixture.connectionId(), 1, null, "d%", "customer_", 0);

        assertTrue(response.getSuccess());
        assertEquals(7, response.getResult().getColumnsCount());
        List<Row> rows = collectColumns(
            fixture.backend(), fixture.connectionId(), 1, response);
        assertEquals(5, rows.size());
        assertTrue(rows.get(0).getCells(0).getNull());
        assertEquals("dbo", rows.get(0).getCells(1).getValue().getText());
        assertEquals("customers", rows.get(0).getCells(2).getValue().getText());
        assertEquals("dbo", rows.get(0).getCells(3).getValue().getText());
        assertEquals("dbo", rows.get(0).getCells(4).getValue().getText());
        assertEquals("DELETE", rows.get(0).getCells(5).getValue().getText());
        assertEquals("YES", rows.get(0).getCells(6).getValue().getText());
    }

    @Test
    void getTablePrivilegesCatalogIsLiteral() {
        Connected fixture = connected();

        assertTrue(fixture.backend().getTablePrivileges(
            fixture.connectionId(), 1, "flex_odbc_test", null, null, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getTablePrivileges(
            fixture.connectionId(), 2, "fl%", null, null, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getTablePrivileges(
            fixture.connectionId(), 3, "", null, null, 0)
            .getPage().getRowsList().isEmpty());
    }

    @Test
    void getTablePrivilegesSchemaAndTableArePatterns() {
        Connected fixture = connected();

        assertEquals(5, collectColumns(
            fixture.backend(), fixture.connectionId(), 1,
            fixture.backend().getTablePrivileges(
                fixture.connectionId(), 1, null, null, "custom%", 0)).size());
        assertTrue(fixture.backend().getTablePrivileges(
            fixture.connectionId(), 2, null, null, "no_such_table_xyz", 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getTablePrivileges(
            fixture.connectionId(), 3, null, null, "", 0)
            .getPage().getRowsList().isEmpty());
    }

    @Test
    void getColumnPrivilegesReturnsTheSampleCatalog() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().getColumnPrivileges(
            fixture.connectionId(), 1, null, "dbo", "customers", "name", 0);

        assertTrue(response.getSuccess());
        assertEquals(8, response.getResult().getColumnsCount());
        List<Row> rows = collectColumns(
            fixture.backend(), fixture.connectionId(), 1, response);
        assertEquals(4, rows.size());
        assertTrue(rows.get(0).getCells(0).getNull());
        assertEquals("dbo", rows.get(0).getCells(1).getValue().getText());
        assertEquals("customers", rows.get(0).getCells(2).getValue().getText());
        assertEquals("name", rows.get(0).getCells(3).getValue().getText());
        assertEquals("dbo", rows.get(0).getCells(4).getValue().getText());
        assertEquals("dbo", rows.get(0).getCells(5).getValue().getText());
        assertEquals("INSERT", rows.get(0).getCells(6).getValue().getText());
        assertEquals("YES", rows.get(0).getCells(7).getValue().getText());

        // The connection allows one active statement at a time.
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 1).getSuccess());
        // Rows are ordered by TABLE_CAT, TABLE_SCHEM, TABLE_NAME, COLUMN_NAME,
        // PRIVILEGE: active/INSERT first, rating/UPDATE last.
        List<Row> all = collectColumns(
            fixture.backend(), fixture.connectionId(), 2,
            fixture.backend().getColumnPrivileges(
                fixture.connectionId(), 2, null, null, "customers", null, 0));
        assertEquals(28, all.size());
        assertEquals("active", all.get(0).getCells(3).getValue().getText());
        assertEquals("INSERT", all.get(0).getCells(6).getValue().getText());
        assertEquals("rating", all.get(27).getCells(3).getValue().getText());
        assertEquals("UPDATE", all.get(27).getCells(6).getValue().getText());
    }

    @Test
    void getColumnPrivilegesNamesAreLiteralAndColumnIsAPattern() {
        Connected fixture = connected();

        assertTrue(fixture.backend().getColumnPrivileges(
            fixture.connectionId(), 1, "fl%", null, "customers", null, 0)
            .getPage().getRowsList().isEmpty());
        // The connection allows one active statement at a time.
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 1).getSuccess());
        assertTrue(fixture.backend().getColumnPrivileges(
            fixture.connectionId(), 2, null, "d%", "customers", null, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 2).getSuccess());
        assertTrue(fixture.backend().getColumnPrivileges(
            fixture.connectionId(), 3, null, null, "custom%", null, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 3).getSuccess());
        assertEquals(4, collectColumns(
            fixture.backend(), fixture.connectionId(), 4,
            fixture.backend().getColumnPrivileges(
                fixture.connectionId(), 4, null, null, "customers", "cust%", 0)).size());
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 4).getSuccess());
        assertTrue(fixture.backend().getColumnPrivileges(
            fixture.connectionId(), 5, null, null, "customers", "", 0)
            .getPage().getRowsList().isEmpty());
    }

    @Test
    void getProcedureColumnsReturnsTheSampleCatalog() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().getProcedureColumns(
            fixture.connectionId(), 1, null, "d%", "usp_%", "@RETURN%", 0);

        assertTrue(response.getSuccess());
        assertEquals(19, response.getResult().getColumnsCount());
        List<Row> rows = collectColumns(
            fixture.backend(), fixture.connectionId(), 1, response);
        assertEquals(2, rows.size());
        assertEquals("dbo", rows.get(0).getCells(1).getValue().getText());
        assertEquals("usp_customers", rows.get(0).getCells(2).getValue().getText());
        assertEquals("@RETURN_VALUE", rows.get(0).getCells(3).getValue().getText());
        assertEquals(5, rows.get(0).getCells(4).getValue().getInteger());
    }

    @Test
    void getProcedureColumnsCatalogIsLiteral() {
        Connected fixture = connected();

        assertTrue(fixture.backend().getProcedureColumns(
            fixture.connectionId(), 1, "flex_odbc_test", null, null, null, 0)
            .getPage().getRowsList().isEmpty());
        // The connection allows one active statement at a time.
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 1).getSuccess());
        assertTrue(fixture.backend().getProcedureColumns(
            fixture.connectionId(), 2, "fl%", null, null, null, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 2).getSuccess());
        // The empty literal denotes procedures without a catalog, which is
        // every sample procedure.
        OperationResponse response = fixture.backend().getProcedureColumns(
            fixture.connectionId(), 3, "", null, null, null, 0);
        List<Row> rows = collectColumns(
            fixture.backend(), fixture.connectionId(), 3, response);
        assertEquals(2, rows.size());
        assertEquals("usp_customers", rows.get(0).getCells(2).getValue().getText());
        assertEquals("usp_orders", rows.get(1).getCells(2).getValue().getText());
    }

    @Test
    void getProcedureColumnsSchemaProcAndColumnArePatterns() {
        Connected fixture = connected();

        assertEquals(1, fixture.backend().getProcedureColumns(
            fixture.connectionId(), 1, null, null, "usp_customer_", null, 0)
            .getPage().getRowsList().size());
        assertTrue(fixture.backend().getProcedureColumns(
            fixture.connectionId(), 2, null, null, "no_such_proc_xyz", null, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getProcedureColumns(
            fixture.connectionId(), 3, null, null, null, "no_such_column_xyz", 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getProcedureColumns(
            fixture.connectionId(), 4, null, null, "", null, 0)
            .getPage().getRowsList().isEmpty());
    }

    @Test
    void getForeignKeysReturnsTheSamplePair() {
        Connected fixture = connected();

        OperationResponse response = fixture.backend().getForeignKeys(
            fixture.connectionId(), 1, null, null, "customers", null, null, null, 0);

        assertTrue(response.getSuccess());
        assertEquals(14, response.getResult().getColumnsCount());
        List<Row> rows = collectColumns(
            fixture.backend(), fixture.connectionId(), 1, response);
        assertEquals(1, rows.size());
        assertTrue(rows.get(0).getCells(0).getNull());
        assertTrue(rows.get(0).getCells(1).getNull());
        assertEquals("customers", rows.get(0).getCells(2).getValue().getText());
        assertEquals("customer_id", rows.get(0).getCells(3).getValue().getText());
        assertTrue(rows.get(0).getCells(4).getNull());
        assertTrue(rows.get(0).getCells(5).getNull());
        assertEquals("orders", rows.get(0).getCells(6).getValue().getText());
        assertEquals("customer_id", rows.get(0).getCells(7).getValue().getText());
        assertEquals(1, rows.get(0).getCells(8).getValue().getInteger());
        assertEquals(1, rows.get(0).getCells(9).getValue().getInteger());
        assertEquals(1, rows.get(0).getCells(10).getValue().getInteger());
        assertEquals("FK_orders_customers", rows.get(0).getCells(11).getValue().getText());
        assertEquals("PK_customers", rows.get(0).getCells(12).getValue().getText());
        assertEquals(7, rows.get(0).getCells(13).getValue().getInteger());
    }

    @Test
    void getForeignKeyTableIsLiteralAndModeSelecting() {
        Connected fixture = connected();

        assertEquals(1, fixture.backend().getForeignKeys(
            fixture.connectionId(), 1, null, null, null, null, null, "orders", 0)
            .getPage().getRowsCount());
        // The connection allows one active statement at a time.
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 1).getSuccess());
        assertEquals(1, fixture.backend().getForeignKeys(
            fixture.connectionId(), 2, null, null, "customers", null, null, null, 0)
            .getPage().getRowsCount());
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 2).getSuccess());
        assertTrue(fixture.backend().getForeignKeys(
            fixture.connectionId(), 3, null, null, "c%", null, null, null, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 3).getSuccess());
        assertTrue(fixture.backend().getForeignKeys(
            fixture.connectionId(), 4, null, null, null, null, "dbo", "orders", 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 4).getSuccess());
        assertTrue(fixture.backend().getForeignKeys(
            fixture.connectionId(), 5, null, null, "orders", null, null, "customers", 0)
            .getPage().getRowsList().isEmpty());
    }

    @Test
    void getColumnsAppliesTheTableAndColumnFilters() {
        Connected fixture = connected();

        OperationResponse table = fixture.backend().getColumns(
            fixture.connectionId(), 1, null, null, "customers", null, 0);
        assertEquals(7, collectColumns(
            fixture.backend(), fixture.connectionId(), 1, table).size());
        // The connection allows one active statement at a time.
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 1).getSuccess());

        OperationResponse wildcard = fixture.backend().getColumns(
            fixture.connectionId(), 2, null, null, "c%", null, 0);
        assertEquals(7, collectColumns(
            fixture.backend(), fixture.connectionId(), 2, wildcard).size());
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 2).getSuccess());

        OperationResponse column = fixture.backend().getColumns(
            fixture.connectionId(), 3, null, null, "customers", "name", 0);
        List<Row> columnRows = collectColumns(
            fixture.backend(), fixture.connectionId(), 3, column);
        assertEquals(1, columnRows.size());
        assertEquals("name", columnRows.get(0).getCells(3).getValue().getText());
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 3).getSuccess());

        OperationResponse infix = fixture.backend().getColumns(
            fixture.connectionId(), 4, null, null, "customers", "%e%", 0);
        assertEquals(5, collectColumns(
            fixture.backend(), fixture.connectionId(), 4, infix).size());
        assertTrue(fixture.backend().freeStmt(fixture.connectionId(), 4).getSuccess());

        OperationResponse noMatch = fixture.backend().getColumns(
            fixture.connectionId(), 5, null, null, "no_such_table_xyz", null, 0);
        assertTrue(noMatch.getSuccess());
        assertTrue(noMatch.getPage().getRowsList().isEmpty());
    }

    @Test
    void getColumnsTreatsAnEmptyFilterAsTheEmptyString() {
        Connected fixture = connected();

        assertTrue(fixture.backend().getColumns(
            fixture.connectionId(), 1, null, null, "", null, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getColumns(
            fixture.connectionId(), 2, null, null, "customers", "", 0)
            .getPage().getRowsList().isEmpty());

        // The sample has NULL catalog/schema, so any non-null filter is no
        // match.
        assertTrue(fixture.backend().getColumns(
            fixture.connectionId(), 3, "", null, null, null, 0)
            .getPage().getRowsList().isEmpty());
        assertTrue(fixture.backend().getColumns(
            fixture.connectionId(), 4, null, "%", null, null, 0)
            .getPage().getRowsList().isEmpty());
    }

    @Test
    void getColumnsPagesWithFetch() {
        Connected fixture = connected();

        OperationResponse first = fixture.backend().getColumns(
            fixture.connectionId(), 1, null, null, null, null, 1);
        assertEquals(1, first.getPage().getRowsCount());
        assertTrue(first.getPage().getHasMore());

        OperationResponse second = fixture.backend().fetch(fixture.connectionId(), 1, 1);
        assertEquals(1, second.getPage().getRowsCount());
        assertTrue(second.getPage().getHasMore());
        assertTrue(fixture.backend().fetch(fixture.connectionId(), 1, 0)
            .getPage().getHasMore());
    }

    @Test
    void getColumnsRequiresConnectedConnection() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();

        assertEquals("08003", backend.getColumns(
            connectionId, 1, null, null, null, null, 0).getSqlState());
        assertEquals("08003", backend.getColumns(
            99, 1, null, null, null, null, 0).getSqlState());
    }

    @Test
    void getColumnsClearsThePreparedAndTableState() {
        Connected fixture = connected();
        assertTrue(fixture.backend().prepare(
            fixture.connectionId(),
            1,
            "select customer_id from customers order by customer_id").getSuccess());
        assertTrue(fixture.backend().getTables(
            fixture.connectionId(), 1, null, null, null, null, 1).getSuccess());

        OperationResponse response = fixture.backend().getColumns(
            fixture.connectionId(), 1, null, null, null, null, 0);
        assertTrue(response.getSuccess());

        assertEquals("HY010",
            fixture.backend().execute(fixture.connectionId(), 1, 0).getSqlState());
        // The table cursor was replaced by the column cursor.
        assertEquals(14, collectColumns(
            fixture.backend(), fixture.connectionId(), 1, response).size());
    }

    @Test
    void answersConnectionInformation() {
        Connected fixture = connected();

        GetInfoResponse name = fixture.backend().getInfo(fixture.connectionId(), 17);
        assertTrue(name.getSuccess());
        assertFalse(name.getText().isEmpty());

        GetInfoResponse version = fixture.backend().getInfo(fixture.connectionId(), 18);
        assertTrue(version.getSuccess());
        assertFalse(version.getText().isEmpty());

        assertEquals("HYC00", fixture.backend().getInfo(fixture.connectionId(), 9999).getSqlState());
    }

    @Test
    void getInfoRequiresConnectedConnection() {
        CsvBackend backend = TestData.backend();
        long connectionId = backend.allocConnect().getConnectionId();

        assertEquals("08003", backend.getInfo(connectionId, 17).getSqlState());
        assertEquals("08003", backend.getInfo(99, 17).getSqlState());
    }

    @Test
    void loadingMissingDirectoryFails() {
        IllegalStateException error = assertThrows(
            IllegalStateException.class,
            () -> CsvBackend.load(Path.of("flex-odbc-missing-data")));

        assertTrue(error.getMessage().contains("customers.csv"));
    }

    @Test
    void rejectsImpossibleCalendarDates() throws IOException {
        Path directory = Files.createTempDirectory("flex-odbc-bad-date-");
        try {
            Files.writeString(
                directory.resolve("customers.csv"),
                "customer_id,name,country,created_at,credit_limit,active,rating\n"
                    + "1,Alice,US,2023-02-31T00:00:00Z,5000.00,true,4.5\n");
            Files.writeString(
                directory.resolve("orders.csv"),
                "order_id,customer_id,revenue,order_ts,discount_rate,quantity,paid\n");

            IllegalArgumentException error = assertThrows(
                IllegalArgumentException.class,
                () -> CsvBackend.load(directory));

            assertTrue(error.getMessage().contains("2023-02-31"));
        } finally {
            Files.deleteIfExists(directory.resolve("customers.csv"));
            Files.deleteIfExists(directory.resolve("orders.csv"));
            Files.deleteIfExists(directory);
        }
    }

    @Test
    void pageDefaultsToTwoRows() {
        Connected fixture = connected();
        OperationResponse response = fixture.backend().execDirect(
            fixture.connectionId(),
            1,
            "select customer_id from customers order by customer_id",
            1);
        Page page = response.getPage();

        assertEquals(1, page.getRowsCount());
        assertTrue(page.getHasMore());
    }

    private static OAuth2Auth oauth2(String token, String tokenType) {
        return OAuth2Auth.newBuilder()
            .setAccessToken(token)
            .setTokenType(tokenType)
            .setExpiresAtUnixSeconds(1800)
            .setScope("read")
            .setIssuer("issuer")
            .build();
    }

    @Test
    void refreshAuthAcceptsAndReplacesTheHeldToken() {
        Connected fixture = connected();
        CsvBackend backend = fixture.backend();
        long connectionId = fixture.connectionId();

        RefreshAuthResponse first =
            backend.refreshAuth(connectionId, oauth2("first", "Bearer"));
        assertTrue(first.getSuccess());
        assertTrue(first.getSqlState().isEmpty());
        assertTrue(first.getErrorMessage().isEmpty());
        assertEquals("first", backend.heldToken(connectionId).accessToken());

        RefreshAuthResponse second =
            backend.refreshAuth(connectionId, oauth2("second", "bearer"));
        assertTrue(second.getSuccess());
        assertEquals("second", backend.heldToken(connectionId).accessToken());
    }

    @Test
    void refreshAuthRejectsAnUnknownClosedOrFreedConnection() {
        Connected fixture = connected();
        CsvBackend backend = fixture.backend();
        long connectionId = fixture.connectionId();

        assertEquals("08003",
            backend.refreshAuth(99, oauth2("token", "Bearer")).getSqlState());
        assertTrue(backend.disconnect(connectionId).getSuccess());
        assertEquals("08003",
            backend.refreshAuth(connectionId, oauth2("token", "Bearer")).getSqlState());

        long other = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(other, "DSN=mock").getSuccess());
        assertTrue(backend.freeConnect(other).getSuccess());
        assertEquals("08003",
            backend.refreshAuth(other, oauth2("token", "Bearer")).getSqlState());
    }

    @Test
    void refreshAuthRejectsMalformedMaterialAndKeepsTheHeldToken() {
        Connected fixture = connected();
        CsvBackend backend = fixture.backend();
        long connectionId = fixture.connectionId();
        assertTrue(backend.refreshAuth(connectionId, oauth2("kept", "Bearer")).getSuccess());

        OAuth2Auth[] malformed = {
            null,
            oauth2("", "Bearer"),
            oauth2("replacement", ""),
            oauth2("replacement", "Basic"),
        };
        for (OAuth2Auth auth : malformed) {
            RefreshAuthResponse reply = backend.refreshAuth(connectionId, auth);
            assertFalse(reply.getSuccess());
            assertEquals("HY000", reply.getSqlState());
            assertEquals("kept", backend.heldToken(connectionId).accessToken());
        }
    }

    @Test
    void disconnectDropsAndZeroizesTheHeldToken() {
        Connected fixture = connected();
        CsvBackend backend = fixture.backend();
        long connectionId = fixture.connectionId();
        assertTrue(backend.refreshAuth(connectionId, oauth2("first", "Bearer")).getSuccess());
        AtomicBoolean zeroized = new AtomicBoolean();
        backend.heldToken(connectionId).setZeroizeProbe(() -> zeroized.set(true));

        assertTrue(backend.disconnect(connectionId).getSuccess());

        assertTrue(zeroized.get());
        assertNull(backend.heldToken(connectionId));
    }

    @Test
    void freeConnectDropsAndZeroizesTheHeldToken() {
        Connected fixture = connected();
        CsvBackend backend = fixture.backend();
        long connectionId = fixture.connectionId();
        assertTrue(backend.refreshAuth(connectionId, oauth2("first", "Bearer")).getSuccess());
        AtomicBoolean zeroized = new AtomicBoolean();
        backend.heldToken(connectionId).setZeroizeProbe(() -> zeroized.set(true));

        assertTrue(backend.freeConnect(connectionId).getSuccess());

        assertTrue(zeroized.get());
        assertNull(backend.heldToken(connectionId));
    }

    @Test
    void aReplacedTokenIsZeroized() {
        Connected fixture = connected();
        CsvBackend backend = fixture.backend();
        long connectionId = fixture.connectionId();
        assertTrue(backend.refreshAuth(connectionId, oauth2("first", "Bearer")).getSuccess());
        AtomicInteger zeroized = new AtomicInteger();
        backend.heldToken(connectionId).setZeroizeProbe(zeroized::incrementAndGet);

        assertTrue(backend.refreshAuth(connectionId, oauth2("second", "Bearer")).getSuccess());

        assertEquals(1, zeroized.get());
        assertEquals("second", backend.heldToken(connectionId).accessToken());
    }

    @Test
    void freeEnvDropsEveryHeldToken() {
        Connected fixture = connected();
        CsvBackend backend = fixture.backend();
        long first = fixture.connectionId();
        assertTrue(backend.refreshAuth(first, oauth2("first", "Bearer")).getSuccess());
        long second = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(second, "DSN=mock").getSuccess());
        assertTrue(backend.refreshAuth(second, oauth2("second", "Bearer")).getSuccess());
        AtomicBoolean firstZeroized = new AtomicBoolean();
        AtomicBoolean secondZeroized = new AtomicBoolean();
        backend.heldToken(first).setZeroizeProbe(() -> firstZeroized.set(true));
        backend.heldToken(second).setZeroizeProbe(() -> secondZeroized.set(true));

        assertTrue(backend.freeEnv().getSuccess());

        assertTrue(firstZeroized.get());
        assertTrue(secondZeroized.get());
        assertNull(backend.heldToken(first));
        assertNull(backend.heldToken(second));
    }

    @Test
    void cancelledScanReturnsHy008WithNoPage() {
        Connected fixture = connectedLarge();
        CsvBackend backend = fixture.backend();
        long id = fixture.connectionId();

        CountingCancel token = new CountingCancel(5);
        backend.setCancel(token);
        assertCancelled(backend.execDirect(id, 1, CUSTOMER_IDS, 1000));
        assertTrue(token.observations() <= 6, "exec_direct stops within one interval");

        backend.setCancel(CancelToken.never());
        assertTrue(backend.prepare(id, 2, CUSTOMER_IDS).getSuccess());
        token = new CountingCancel(5);
        backend.setCancel(token);
        assertCancelled(backend.execute(id, 2, 1000));
        assertTrue(token.observations() <= 6, "execute stops within one interval");

        backend.setCancel(CancelToken.never());
        assertTrue(backend.execDirect(id, 3, CUSTOMER_IDS, 10).getSuccess());
        // A page is at most the sample's two-row page, so the page loop can
        // only observe a handful of rows per call.
        token = new CountingCancel(3);
        backend.setCancel(token);
        assertCancelled(backend.fetch(id, 3, 1000));
        assertTrue(token.observations() <= 4, "fetch stops within one interval");

        // A catalog page loop observes the token too: one check per row and
        // one before committing the page.
        backend.setCancel(CancelToken.never());
        token = new CountingCancel(2);
        backend.setCancel(token);
        assertCancelled(backend.getTables(id, 3, null, null, null, null, 1000));
        assertTrue(token.observations() <= 3, "the catalog page stops within one interval");
    }

    @Test
    void untrippedTokenReturnsTheNormalPage() {
        Connected fixture = connectedLarge();
        CountingCancel token = new CountingCancel(Integer.MAX_VALUE);
        fixture.backend().setCancel(token);

        OperationResponse reply =
            fixture.backend().execDirect(fixture.connectionId(), 1, CUSTOMER_IDS, 1000);
        assertTrue(reply.getSuccess());
        assertTrue(reply.hasResult());
        assertEquals(2, reply.getPage().getRowsCount(), "the normal two-row page");
        assertTrue(reply.getPage().getHasMore());
        assertTrue(token.observations() >= LARGE_ROWS, "the scan ran over every source row");
    }

    @Test
    void cancelLeavesThePriorStatementStateUnchanged() {
        Connected fixture = connectedLarge();
        CsvBackend backend = fixture.backend();
        long id = fixture.connectionId();
        OperationResponse first = backend.execDirect(id, 1, CUSTOMER_IDS, 10);
        assertTrue(first.getSuccess());
        assertEquals(2, first.getPage().getRowsCount());

        // The cancelled execution would replace the open cursor.
        CountingCancel token = new CountingCancel(3);
        backend.setCancel(token);
        assertCancelled(backend.execDirect(id, 1, CUSTOMER_NAMES, 10));
        assertTrue(token.observations() <= 4, "the walk stops within one interval");

        // The prior cursor is still fetchable from where it stopped.
        backend.setCancel(CancelToken.never());
        OperationResponse page = backend.fetch(id, 1, 10);
        assertTrue(page.getSuccess());
        assertEquals(2, page.getPage().getRowsCount(), "the prior cursor still pages");
        assertTrue(page.getPage().getHasMore());

        // A cancelled catalog page leaves the same cursor untouched.
        backend.setCancel(new CountingCancel(2));
        assertCancelled(backend.getTables(id, 1, null, null, null, null, 1000));
        backend.setCancel(CancelToken.never());
        page = backend.fetch(id, 1, 10);
        assertTrue(page.getSuccess());
        assertEquals(2, page.getPage().getRowsCount(), "the prior cursor still pages");
        assertTrue(page.getPage().getHasMore());

        // A cancelled execute keeps the prepared text, so a later execute works.
        Connected second = connectedLarge();
        assertTrue(second.backend().prepare(second.connectionId(), 1, CUSTOMER_IDS).getSuccess());
        second.backend().setCancel(new CountingCancel(3));
        assertCancelled(second.backend().execute(second.connectionId(), 1, 10));
        second.backend().setCancel(CancelToken.never());
        assertTrue(second.backend().execute(second.connectionId(), 1, 10).getSuccess());
    }
}
