package dev.flexconnect.odbc.backend;

import dev.flexconnect.odbc.backend.seam.BackendException;
import dev.flexconnect.odbc.backend.seam.Connection;
import dev.flexconnect.odbc.backend.seam.ConnectionFactory;
import dev.flexconnect.odbc.backend.seam.QueryResult;
import dev.flexconnect.odbc.backend.seam.Statement;
import dev.flexconnect.odbc.model.ColumnSpec;
import dev.flexconnect.odbc.model.DataCell;
import dev.flexconnect.odbc.model.DataPage;
import dev.flexconnect.odbc.model.DataRow;
import dev.flexconnect.odbc.model.ResultSchema;
import dev.flexconnect.odbc.proto.Cell;
import dev.flexconnect.odbc.proto.Column;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.proto.Page;
import dev.flexconnect.odbc.proto.Row;
import dev.flexconnect.odbc.support.TestData;
import dev.flexconnect.odbc.view.ResultProjection;
import java.util.ArrayList;
import java.util.List;
import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertEquals;

/**
 * Golden parity test for the sample connection seam (ADR 0018). The same
 * scenario runs through a test-local seam adapter over a {@link SidecarBackend}
 * and directly through the same backend; every descriptor, row, and page field
 * must match. The scenario spans three pages so the fetch path is compared.
 */
class ConnectionFactoryGoldenTest {
    private static final String SQL =
        "select customer_id from customers order by customer_id";
    private static final String CONNECTION_STRING = "DSN=mock";
    private static final int MAX_ROWS = 2;
    private static final long DIRECT_STATEMENT_ID = 1;
    private static final int EXPECTED_PAGES = 3;
    private static final int EXPECTED_ROWS = 6;

    @Test
    void seamAndSidecarBackendReturnTheSameResult() throws BackendException {
        SidecarBackend backend = TestData.backend();

        Outcome throughSeam = throughSeam(backend);
        Outcome direct = throughSidecar(backend);

        assertEquals(direct.schema(), throughSeam.schema());
        assertEquals(direct.rows(), throughSeam.rows());
        assertEquals(direct.hasMore(), throughSeam.hasMore());
        assertEquals(direct.firstRows(), throughSeam.firstRows());
        assertEquals(direct.rowCounts(), throughSeam.rowCounts());
        assertEquals(EXPECTED_PAGES, throughSeam.hasMore().size());
        assertEquals(EXPECTED_ROWS, throughSeam.rows().size());
    }

    /** Route A: the seam, carried by the test-local adapter. */
    private static Outcome throughSeam(SidecarBackend backend) throws BackendException {
        ConnectionFactory factory = new AdapterFactory(backend);
        try (Connection connection = factory.connect(CONNECTION_STRING);
                Statement statement = connection.createStatement()) {
            QueryResult first = statement.execute(SQL, MAX_ROWS);
            assertEquals(first.schema(), statement.schema());
            Outcome outcome = new Outcome(first.schema());
            outcome.add(first.page());
            while (outcome.lastHasMore()) {
                outcome.add(statement.fetch(MAX_ROWS));
            }
            return outcome;
        }
    }

    /** Route B: the same backend calls with no seam. */
    private static Outcome throughSidecar(SidecarBackend backend) throws BackendException {
        long connectionId = requireSuccess(backend.allocConnect()).getConnectionId();
        try {
            requireSuccess(backend.connect(connectionId, CONNECTION_STRING));
            try {
                OperationResponse first = requireSuccess(backend.execDirect(
                    connectionId, DIRECT_STATEMENT_ID, SQL, List.of(), MAX_ROWS, false, 0));
                Outcome outcome = new Outcome(schemaOf(first));
                outcome.add(pageOf(first));
                while (outcome.lastHasMore()) {
                    outcome.add(pageOf(requireSuccess(backend.fetch(
                        connectionId, DIRECT_STATEMENT_ID, MAX_ROWS, 0, 0, 0))));
                }
                return outcome;
            } finally {
                backend.freeStmt(connectionId, DIRECT_STATEMENT_ID);
            }
        } finally {
            backend.disconnect(connectionId);
            backend.freeConnect(connectionId);
        }
    }

    private static OperationResponse requireSuccess(OperationResponse response)
            throws BackendException {
        if (!response.getSuccess()) {
            throw new BackendException(response.getSqlState(), response.getErrorMessage());
        }
        return response;
    }

    /** The shared proto-to-model mapping both routes use. */
    private static ResultSchema schemaOf(OperationResponse response) {
        List<ColumnSpec> columns = new ArrayList<>();
        for (Column column : response.getResult().getColumnsList()) {
            columns.add(new ColumnSpec(
                column.getName(),
                column.getTypeCode(),
                column.getColumnSize(),
                column.getDecimalDigits(),
                column.getNullable()));
        }
        return new ResultSchema(columns);
    }

    /** The shared proto-to-model mapping both routes use. */
    private static DataPage pageOf(OperationResponse response) {
        Page page = response.getPage();
        List<DataRow> rows = new ArrayList<>();
        for (Row row : page.getRowsList()) {
            List<DataCell> cells = new ArrayList<>();
            for (Cell cell : row.getCellsList()) {
                cells.add(ResultProjection.toDataCell(cell));
            }
            rows.add(new DataRow(cells));
        }
        return new DataPage(rows, page.getHasMore(), page.getFirstRow(), page.getRowCount());
    }

    /** One route's full result: descriptor, every row, and every page's fields. */
    private static final class Outcome {
        private final ResultSchema schema;
        private final List<DataRow> rows = new ArrayList<>();
        private final List<Boolean> hasMore = new ArrayList<>();
        private final List<Long> firstRows = new ArrayList<>();
        private final List<Long> rowCounts = new ArrayList<>();

        Outcome(ResultSchema schema) {
            this.schema = schema;
        }

        void add(DataPage page) {
            rows.addAll(page.rows());
            hasMore.add(page.hasMore());
            firstRows.add(page.firstRow());
            rowCounts.add(page.rowCount());
        }

        ResultSchema schema() {
            return schema;
        }

        List<DataRow> rows() {
            return rows;
        }

        List<Boolean> hasMore() {
            return hasMore;
        }

        List<Long> firstRows() {
            return firstRows;
        }

        List<Long> rowCounts() {
            return rowCounts;
        }

        boolean lastHasMore() {
            return !hasMore.isEmpty() && hasMore.get(hasMore.size() - 1);
        }
    }

    /**
     * Contract scaffolding: the seam over a {@link SidecarBackend}. It maps a
     * failed operation to the seam's single checked failure channel. It is not
     * production behavior; the real factories replace it in later slices.
     */
    private static final class AdapterFactory implements ConnectionFactory {
        private final SidecarBackend backend;

        AdapterFactory(SidecarBackend backend) {
            this.backend = backend;
        }

        @Override
        public Connection connect(String connectionString) throws BackendException {
            long connectionId = requireSuccess(backend.allocConnect()).getConnectionId();
            try {
                requireSuccess(backend.connect(connectionId, connectionString));
            } catch (BackendException error) {
                backend.freeConnect(connectionId);
                throw error;
            }
            return new AdapterConnection(backend, connectionId);
        }
    }

    /** Contract scaffolding: one seam connection over a backend connection id. */
    private static final class AdapterConnection implements Connection {
        private final SidecarBackend backend;
        private final long connectionId;
        private final List<AdapterStatement> statements = new ArrayList<>();
        private long nextStatementId = 1;
        private boolean closed;

        AdapterConnection(SidecarBackend backend, long connectionId) {
            this.backend = backend;
            this.connectionId = connectionId;
        }

        @Override
        public Statement createStatement() {
            AdapterStatement statement =
                new AdapterStatement(backend, connectionId, nextStatementId);
            nextStatementId++;
            statements.add(statement);
            return statement;
        }

        @Override
        public void close() {
            if (closed) {
                return;
            }
            closed = true;
            for (AdapterStatement statement : List.copyOf(statements)) {
                statement.close();
            }
            backend.disconnect(connectionId);
            backend.freeConnect(connectionId);
        }
    }

    /** Contract scaffolding: one seam statement over a backend statement id. */
    private static final class AdapterStatement implements Statement {
        private final SidecarBackend backend;
        private final long connectionId;
        private final long statementId;
        private ResultSchema schema = ResultSchema.empty();
        private boolean closed;

        AdapterStatement(SidecarBackend backend, long connectionId, long statementId) {
            this.backend = backend;
            this.connectionId = connectionId;
            this.statementId = statementId;
        }

        @Override
        public QueryResult execute(String sql, int maxRows) throws BackendException {
            OperationResponse response = requireSuccess(backend.execDirect(
                connectionId, statementId, sql, List.of(), maxRows, false, 0));
            schema = schemaOf(response);
            return new QueryResult(schema, pageOf(response));
        }

        @Override
        public DataPage fetch(int maxRows) throws BackendException {
            return pageOf(requireSuccess(backend.fetch(
                connectionId, statementId, maxRows, 0, 0, 0)));
        }

        @Override
        public ResultSchema schema() {
            return schema;
        }

        @Override
        public void close() {
            if (closed) {
                return;
            }
            closed = true;
            backend.freeStmt(connectionId, statementId);
        }
    }
}
