package dev.flexconnect.odbc.backend;

import dev.flexconnect.odbc.backend.seam.BackendException;
import dev.flexconnect.odbc.backend.seam.Connection;
import dev.flexconnect.odbc.backend.seam.ConnectionFactory;
import dev.flexconnect.odbc.backend.seam.InfoValue;
import dev.flexconnect.odbc.backend.seam.QueryResult;
import dev.flexconnect.odbc.backend.seam.Statement;
import dev.flexconnect.odbc.model.ColumnFilters;
import dev.flexconnect.odbc.model.ColumnPrivilegeFilters;
import dev.flexconnect.odbc.model.ColumnSpec;
import dev.flexconnect.odbc.model.DataCell;
import dev.flexconnect.odbc.model.DataPage;
import dev.flexconnect.odbc.model.DataRow;
import dev.flexconnect.odbc.model.ForeignKeyFilters;
import dev.flexconnect.odbc.model.PrimaryKeyFilters;
import dev.flexconnect.odbc.model.ProcedureColumnsFilters;
import dev.flexconnect.odbc.model.ProceduresFilters;
import dev.flexconnect.odbc.model.ResultSchema;
import dev.flexconnect.odbc.model.SpecialColumnFilters;
import dev.flexconnect.odbc.model.StatisticsFilters;
import dev.flexconnect.odbc.model.TableFilters;
import dev.flexconnect.odbc.model.TablePrivilegeFilters;
import dev.flexconnect.odbc.proto.Cell;
import dev.flexconnect.odbc.proto.Column;
import dev.flexconnect.odbc.proto.GetInfoResponse;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.proto.Page;
import dev.flexconnect.odbc.proto.Row;
import dev.flexconnect.odbc.view.ResultProjection;
import java.util.ArrayList;
import java.util.List;

/**
 * Contract scaffolding for the sample connection seam (ADR 0018). It implements
 * the full seam over a {@link SidecarBackend} in test code only: it proves the
 * seam can carry the backend's results and gives the parity oracle for later
 * backend implementations. It is not production behavior; the real factories
 * replace it in later slices.
 *
 * <p>The three shared helpers map the wire shape to the sample-owned model and
 * are used by every parity test, so both routes compare through one projection.
 */
final class SeamAdapter {
    private SeamAdapter() {
    }

    /** Build a factory whose connections and statements run over {@code backend}. */
    static ConnectionFactory factory(SidecarBackend backend) {
        return new Factory(backend);
    }

    /** Map a failed operation reply to the seam's single checked failure channel. */
    static OperationResponse requireSuccess(OperationResponse response)
            throws BackendException {
        if (!response.getSuccess()) {
            throw new BackendException(response.getSqlState(), response.getErrorMessage());
        }
        return response;
    }

    /** The shared proto-to-model mapping for a result descriptor. */
    static ResultSchema schemaOf(OperationResponse response) {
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

    /** The shared proto-to-model mapping for one bounded page. */
    static DataPage pageOf(OperationResponse response) {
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

    /** Contract scaffolding: the seam over a backend connection. */
    private static final class Factory implements ConnectionFactory {
        private final SidecarBackend backend;

        Factory(SidecarBackend backend) {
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
        public InfoValue info(int infoType) throws BackendException {
            GetInfoResponse response = backend.getInfo(connectionId, infoType);
            if (!response.getSuccess()) {
                throw new BackendException(response.getSqlState(), response.getErrorMessage());
            }
            return switch (response.getValueCase()) {
                case TEXT -> new InfoValue.Text(response.getText());
                case NUMBER -> new InfoValue.Numeric(response.getNumber());
                default -> throw new BackendException("HY000", "the info reply carries no value");
            };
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
            return catalog(backend.execDirect(
                connectionId, statementId, sql, List.of(), maxRows, false, 0));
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
        public QueryResult tables(TableFilters filters, int maxRows) throws BackendException {
            return catalog(backend.getTables(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.table(),
                filters.tableType(),
                maxRows));
        }

        @Override
        public QueryResult columns(ColumnFilters filters, int maxRows) throws BackendException {
            return catalog(backend.getColumns(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.table(),
                filters.column(),
                maxRows));
        }

        @Override
        public QueryResult primaryKeys(PrimaryKeyFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getPrimaryKeys(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.table(),
                maxRows));
        }

        @Override
        public QueryResult foreignKeys(ForeignKeyFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getForeignKeys(
                connectionId,
                statementId,
                filters.pkCatalog(),
                filters.pkSchema(),
                filters.pkTable(),
                filters.fkCatalog(),
                filters.fkSchema(),
                filters.fkTable(),
                maxRows));
        }

        @Override
        public QueryResult statistics(StatisticsFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getStatistics(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.table(),
                filters.unique(),
                filters.reserved(),
                maxRows));
        }

        @Override
        public QueryResult specialColumns(SpecialColumnFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getSpecialColumns(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.table(),
                filters.identifierType(),
                filters.scope(),
                filters.nullable(),
                maxRows));
        }

        @Override
        public QueryResult procedures(ProceduresFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getProcedures(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.proc(),
                maxRows));
        }

        @Override
        public QueryResult procedureColumns(ProcedureColumnsFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getProcedureColumns(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.proc(),
                filters.column(),
                maxRows));
        }

        @Override
        public QueryResult tablePrivileges(TablePrivilegeFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getTablePrivileges(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.table(),
                maxRows));
        }

        @Override
        public QueryResult columnPrivileges(ColumnPrivilegeFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getColumnPrivileges(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.table(),
                filters.column(),
                maxRows));
        }

        @Override
        public void close() {
            if (closed) {
                return;
            }
            closed = true;
            backend.freeStmt(connectionId, statementId);
        }

        /** Map a backend catalog reply to the descriptor and first page. */
        private QueryResult catalog(OperationResponse response) throws BackendException {
            OperationResponse success = requireSuccess(response);
            schema = schemaOf(success);
            return new QueryResult(schema, pageOf(success));
        }
    }
}
