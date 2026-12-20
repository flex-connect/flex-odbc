package dev.flexconnect.odbc.backend;

import dev.flexconnect.odbc.backend.seam.BackendException;
import dev.flexconnect.odbc.backend.seam.Connection;
import dev.flexconnect.odbc.backend.seam.ConnectionFactory;
import dev.flexconnect.odbc.backend.seam.InfoValue;
import dev.flexconnect.odbc.backend.seam.QueryResult;
import dev.flexconnect.odbc.backend.seam.Statement;
import dev.flexconnect.odbc.model.CancelToken;
import dev.flexconnect.odbc.model.ColumnFilters;
import dev.flexconnect.odbc.model.ColumnPrivilegeFilters;
import dev.flexconnect.odbc.model.DataPage;
import dev.flexconnect.odbc.model.ForeignKeyFilters;
import dev.flexconnect.odbc.model.PrimaryKeyFilters;
import dev.flexconnect.odbc.model.ProcedureColumnsFilters;
import dev.flexconnect.odbc.model.ProceduresFilters;
import dev.flexconnect.odbc.model.ResultSchema;
import dev.flexconnect.odbc.model.SpecialColumnFilters;
import dev.flexconnect.odbc.model.StatisticsFilters;
import dev.flexconnect.odbc.model.TableFilters;
import dev.flexconnect.odbc.model.TablePrivilegeFilters;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.support.TestData;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.atomic.AtomicInteger;
import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

/**
 * The wire query path streams from the seam {@link Statement} page by page and
 * releases it on exhaustion and on every cursor-release path. Catalog, escape,
 * and arbitrary-result cursors are provider-backed.
 */
class H2CursorStreamingTest {
    private static final String CUSTOMER_IDS_SQL =
        "select customer_id from customers order by customer_id";
    private static final String ESCAPE_SQL = "{call usp_customers}";
    private static final String ARBITRARY_SQL =
        "select customer_id, name from customers where customer_id > 0 order by customer_id";
    private static final String ARBITRARY_DECIMAL_SQL =
        "select credit_limit from customers where customer_id > 0 order by customer_id";
    private static final int PAGE_ROWS = 2;

    private record Fixture(CountingBackend backend, long connectionId) {
    }

    private static Fixture fixture() {
        CountingBackend backend = new CountingBackend(TestData.backend());
        long connectionId = backend.allocConnect().getConnectionId();
        assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
        return new Fixture(backend, connectionId);
    }

    private static void assertPagesToExhaustion(
            Fixture fixture, long statementId, int expectedRows) {
        OperationResponse first = fixture.backend().execDirect(
            fixture.connectionId(), statementId, CUSTOMER_IDS_SQL, PAGE_ROWS);
        assertTrue(first.getSuccess(), first.getErrorMessage());
        assertEquals(PAGE_ROWS, first.getPage().getRowsCount());
        assertTrue(first.getPage().getHasMore());
        CountingStatement statement = fixture.backend().statements.get(0);
        assertEquals(1, statement.executeCalls.get());
        assertEquals(0, statement.fetchCalls.get());

        int delivered = first.getPage().getRowsCount();
        while (delivered < expectedRows) {
            OperationResponse next = fixture.backend().fetch(
                fixture.connectionId(), statementId, PAGE_ROWS);
            assertTrue(next.getSuccess(), next.getErrorMessage());
            delivered += next.getPage().getRowsCount();
            assertEquals(delivered < expectedRows, next.getPage().getHasMore());
        }
        assertEquals(expectedRows, delivered);
        assertEquals(1, statement.closeCalls.get());
        assertEquals(1, fixture.backend().connectionsClosed.get());
    }

    @Test
    void queryPathStreamsFromTheSeamStatement() {
        Fixture streaming = fixture();
        assertPagesToExhaustion(streaming, 1, 6);

        Fixture freeCursor = fixture();
        assertTrue(freeCursor.backend().execDirect(
            freeCursor.connectionId(), 1, CUSTOMER_IDS_SQL, PAGE_ROWS).getSuccess());
        CountingStatement freeCursorStatement = freeCursor.backend().statements.get(0);
        freeCursor.backend().freeCursor(freeCursor.connectionId(), 1);
        assertEquals(1, freeCursorStatement.closeCalls.get());
        assertEquals(1, freeCursor.backend().connectionsClosed.get());

        Fixture freeStmt = fixture();
        assertTrue(freeStmt.backend().execDirect(
            freeStmt.connectionId(), 1, CUSTOMER_IDS_SQL, PAGE_ROWS).getSuccess());
        CountingStatement freeStmtStatement = freeStmt.backend().statements.get(0);
        freeStmt.backend().freeStmt(freeStmt.connectionId(), 1);
        assertEquals(1, freeStmtStatement.closeCalls.get());
        assertEquals(1, freeStmt.backend().connectionsClosed.get());

        Fixture moreResults = fixture();
        assertTrue(moreResults.backend().execDirect(
            moreResults.connectionId(), 1, CUSTOMER_IDS_SQL, PAGE_ROWS).getSuccess());
        CountingStatement moreResultsStatement = moreResults.backend().statements.get(0);
        moreResults.backend().moreResults(moreResults.connectionId(), 1, PAGE_ROWS);
        assertEquals(1, moreResultsStatement.closeCalls.get());
        assertEquals(1, moreResults.backend().connectionsClosed.get());

        Fixture disconnect = fixture();
        assertTrue(disconnect.backend().execDirect(
            disconnect.connectionId(), 1, CUSTOMER_IDS_SQL, PAGE_ROWS).getSuccess());
        CountingStatement disconnectStatement = disconnect.backend().statements.get(0);
        disconnect.backend().disconnect(disconnect.connectionId());
        assertEquals(1, disconnectStatement.closeCalls.get());
        assertEquals(1, disconnect.backend().connectionsClosed.get());

        Fixture freeConnect = fixture();
        assertTrue(freeConnect.backend().execDirect(
            freeConnect.connectionId(), 1, CUSTOMER_IDS_SQL, PAGE_ROWS).getSuccess());
        CountingStatement freeConnectStatement = freeConnect.backend().statements.get(0);
        freeConnect.backend().freeConnect(freeConnect.connectionId());
        assertEquals(1, freeConnectStatement.closeCalls.get());
        assertEquals(1, freeConnect.backend().connectionsClosed.get());

        Fixture freeEnv = fixture();
        assertTrue(freeEnv.backend().execDirect(
            freeEnv.connectionId(), 1, CUSTOMER_IDS_SQL, PAGE_ROWS).getSuccess());
        CountingStatement freeEnvStatement = freeEnv.backend().statements.get(0);
        freeEnv.backend().freeEnv();
        assertEquals(1, freeEnvStatement.closeCalls.get());
        assertEquals(1, freeEnv.backend().connectionsClosed.get());

        Fixture replacement = fixture();
        assertTrue(replacement.backend().execDirect(
            replacement.connectionId(), 1, CUSTOMER_IDS_SQL, PAGE_ROWS).getSuccess());
        CountingStatement replacedStatement = replacement.backend().statements.get(0);
        assertTrue(replacement.backend().execDirect(
            replacement.connectionId(), 1, CUSTOMER_IDS_SQL, PAGE_ROWS).getSuccess());
        assertEquals(1, replacedStatement.closeCalls.get());
        assertEquals(1, replacement.backend().connectionsClosed.get());
    }

    @Test
    void catalogEscapeAndArbitraryCursorsUseProviders() {
        Fixture catalog = fixture();
        OperationResponse tables = catalog.backend().getTables(
            catalog.connectionId(), 1, null, null, null, null, 1);
        assertTrue(tables.getSuccess(), tables.getErrorMessage());
        assertEquals(1, tables.getPage().getRowsCount());
        assertTrue(tables.getPage().getHasMore());
        assertTrue(catalog.backend().statements.isEmpty());
        OperationResponse nextTable = catalog.backend().fetch(
            catalog.connectionId(), 1, 1);
        assertTrue(nextTable.getSuccess(), nextTable.getErrorMessage());
        assertEquals(1, nextTable.getPage().getRowsCount());
        assertFalse(nextTable.getPage().getHasMore());

        Fixture escape = fixture();
        OperationResponse escapeFirst = escape.backend().execDirect(
            escape.connectionId(), 1, ESCAPE_SQL, PAGE_ROWS);
        assertTrue(escapeFirst.getSuccess(), escapeFirst.getErrorMessage());
        assertEquals(PAGE_ROWS, escapeFirst.getPage().getRowsCount());
        assertTrue(escapeFirst.getPage().getHasMore());
        CountingStatement escapeStatement = escape.backend().statements.get(0);
        assertEquals(1, escapeStatement.executeCalls.get());
        assertEquals(0, escapeStatement.fetchCalls.get());
        OperationResponse escapeSecond = escape.backend().fetch(
            escape.connectionId(), 1, PAGE_ROWS);
        assertEquals(PAGE_ROWS, escapeSecond.getPage().getRowsCount());
        assertTrue(escapeSecond.getPage().getHasMore());
        assertEquals(1, escapeStatement.fetchCalls.get());
        OperationResponse escapeThird = escape.backend().fetch(
            escape.connectionId(), 1, PAGE_ROWS);
        assertEquals(PAGE_ROWS, escapeThird.getPage().getRowsCount());
        assertFalse(escapeThird.getPage().getHasMore());
        assertEquals(2, escapeStatement.fetchCalls.get());
        assertEquals(1, escapeStatement.closeCalls.get());

        Fixture arbitrary = fixture();
        OperationResponse arbitraryFirst = arbitrary.backend().execDirect(
            arbitrary.connectionId(), 1, ARBITRARY_SQL, PAGE_ROWS);
        assertTrue(arbitraryFirst.getSuccess(), arbitraryFirst.getErrorMessage());
        assertEquals(PAGE_ROWS, arbitraryFirst.getPage().getRowsCount());
        assertTrue(arbitraryFirst.getPage().getHasMore());
        CountingStatement arbitraryStatement = arbitrary.backend().statements.get(0);
        assertEquals(1, arbitraryStatement.executeCalls.get());
        assertEquals(0, arbitraryStatement.fetchCalls.get());
        OperationResponse arbitrarySecond = arbitrary.backend().fetch(
            arbitrary.connectionId(), 1, PAGE_ROWS);
        assertEquals(PAGE_ROWS, arbitrarySecond.getPage().getRowsCount());
        assertTrue(arbitrarySecond.getPage().getHasMore());
        assertEquals(1, arbitraryStatement.fetchCalls.get());
        OperationResponse arbitraryThird = arbitrary.backend().fetch(
            arbitrary.connectionId(), 1, PAGE_ROWS);
        assertEquals(PAGE_ROWS, arbitraryThird.getPage().getRowsCount());
        assertFalse(arbitraryThird.getPage().getHasMore());
        assertEquals(2, arbitraryStatement.fetchCalls.get());
        assertEquals(1, arbitraryStatement.closeCalls.get());

        Fixture decimal = fixture();
        OperationResponse decimalFirst = decimal.backend().execDirect(
            decimal.connectionId(), 1, ARBITRARY_DECIMAL_SQL, PAGE_ROWS);
        assertTrue(decimalFirst.getSuccess(), decimalFirst.getErrorMessage());
        assertEquals(PAGE_ROWS, decimalFirst.getPage().getRowsCount());
        assertTrue(decimalFirst.getPage().getHasMore());
        CountingStatement decimalStatement = decimal.backend().statements.get(0);
        assertEquals(1, decimalStatement.executeCalls.get());
        assertEquals(0, decimalStatement.fetchCalls.get());
        OperationResponse decimalSecond = decimal.backend().fetch(
            decimal.connectionId(), 1, PAGE_ROWS);
        assertEquals(PAGE_ROWS, decimalSecond.getPage().getRowsCount());
        assertTrue(decimalSecond.getPage().getHasMore());
        assertEquals(1, decimalStatement.fetchCalls.get());
        OperationResponse decimalThird = decimal.backend().fetch(
            decimal.connectionId(), 1, PAGE_ROWS);
        assertEquals(PAGE_ROWS, decimalThird.getPage().getRowsCount());
        assertFalse(decimalThird.getPage().getHasMore());
        assertEquals(2, decimalStatement.fetchCalls.get());
        assertEquals(1, decimalStatement.closeCalls.get());
    }

    /** A wire backend whose seam connections and statements count their calls. */
    private static final class CountingBackend extends WireBackend
            implements ConnectionFactory {
        private final H2Backend delegate;
        private final List<CountingStatement> statements = new ArrayList<>();
        private final AtomicInteger connectionsClosed = new AtomicInteger();

        CountingBackend(H2Backend delegate) {
            this.delegate = delegate;
        }

        @Override
        public Connection connect(String connectionString) throws BackendException {
            return new CountingConnection(
                delegate.connect(connectionString), statements, connectionsClosed);
        }

        @Override
        protected String sampleName() {
            return "counting";
        }
    }

    private static final class CountingConnection implements Connection {
        private final Connection inner;
        private final List<CountingStatement> statements;
        private final AtomicInteger connectionsClosed;
        private boolean closed;

        CountingConnection(
                Connection inner,
                List<CountingStatement> statements,
                AtomicInteger connectionsClosed) {
            this.inner = inner;
            this.statements = statements;
            this.connectionsClosed = connectionsClosed;
        }

        @Override
        public Statement createStatement() {
            CountingStatement statement = new CountingStatement(inner.createStatement());
            statements.add(statement);
            return statement;
        }

        @Override
        public InfoValue info(int infoType) throws BackendException {
            return inner.info(infoType);
        }

        @Override
        public List<String> schemas() throws BackendException {
            return inner.schemas();
        }

        @Override
        public void close() {
            if (closed) {
                return;
            }
            closed = true;
            connectionsClosed.incrementAndGet();
            inner.close();
        }
    }

    private static final class CountingStatement implements Statement {
        private final Statement inner;
        private final AtomicInteger executeCalls = new AtomicInteger();
        private final AtomicInteger fetchCalls = new AtomicInteger();
        private final AtomicInteger closeCalls = new AtomicInteger();
        private boolean closed;

        CountingStatement(Statement inner) {
            this.inner = inner;
        }

        @Override
        public QueryResult execute(String sql, int maxRows) throws BackendException {
            executeCalls.incrementAndGet();
            return inner.execute(sql, maxRows);
        }

        @Override
        public QueryResult execute(String sql, int maxRows, CancelToken cancel)
                throws BackendException {
            executeCalls.incrementAndGet();
            return inner.execute(sql, maxRows, cancel);
        }

        @Override
        public DataPage fetch(int maxRows) throws BackendException {
            fetchCalls.incrementAndGet();
            return inner.fetch(maxRows);
        }

        @Override
        public DataPage fetch(int maxRows, CancelToken cancel) throws BackendException {
            fetchCalls.incrementAndGet();
            return inner.fetch(maxRows, cancel);
        }

        @Override
        public QueryResult tables(TableFilters filters, int maxRows)
                throws BackendException {
            return inner.tables(filters, maxRows);
        }

        @Override
        public QueryResult columns(ColumnFilters filters, int maxRows)
                throws BackendException {
            return inner.columns(filters, maxRows);
        }

        @Override
        public QueryResult primaryKeys(PrimaryKeyFilters filters, int maxRows)
                throws BackendException {
            return inner.primaryKeys(filters, maxRows);
        }

        @Override
        public QueryResult foreignKeys(ForeignKeyFilters filters, int maxRows)
                throws BackendException {
            return inner.foreignKeys(filters, maxRows);
        }

        @Override
        public QueryResult statistics(StatisticsFilters filters, int maxRows)
                throws BackendException {
            return inner.statistics(filters, maxRows);
        }

        @Override
        public QueryResult specialColumns(SpecialColumnFilters filters, int maxRows)
                throws BackendException {
            return inner.specialColumns(filters, maxRows);
        }

        @Override
        public QueryResult procedures(ProceduresFilters filters, int maxRows)
                throws BackendException {
            return inner.procedures(filters, maxRows);
        }

        @Override
        public QueryResult procedureColumns(ProcedureColumnsFilters filters, int maxRows)
                throws BackendException {
            return inner.procedureColumns(filters, maxRows);
        }

        @Override
        public QueryResult tablePrivileges(TablePrivilegeFilters filters, int maxRows)
                throws BackendException {
            return inner.tablePrivileges(filters, maxRows);
        }

        @Override
        public QueryResult columnPrivileges(ColumnPrivilegeFilters filters, int maxRows)
                throws BackendException {
            return inner.columnPrivileges(filters, maxRows);
        }

        @Override
        public ResultSchema schema() {
            return inner.schema();
        }

        @Override
        public void close() {
            if (closed) {
                return;
            }
            closed = true;
            closeCalls.incrementAndGet();
            inner.close();
        }
    }
}
