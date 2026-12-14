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
import dev.flexconnect.odbc.model.QueryCatalog;
import dev.flexconnect.odbc.model.ResultSchema;
import dev.flexconnect.odbc.model.SpecialColumnFilters;
import dev.flexconnect.odbc.model.StatisticsFilters;
import dev.flexconnect.odbc.model.TableFilters;
import dev.flexconnect.odbc.model.TablePrivilegeFilters;
import dev.flexconnect.odbc.support.TestData;
import java.util.ArrayList;
import java.util.List;
import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

/**
 * Normalized ANSI query path for {@link H2Backend} behind the sample seam
 * (ADR 0015 section 2, ADR 0018 sections 1, 3, 5, and 7).
 *
 * <p>The CSV seam is the parity oracle: the same normalized text returns the
 * same catalog-owned descriptor, every row, and the same forward-only page
 * fields through both factories. H2 executes the text exactly as received; a
 * catalog key H2 cannot parse is a backend failure, not a model fallback.
 */
class H2QueryPathTest {
    private static final String CONNECTION_STRING = "DSN=mock";
    private static final int MAX_ROWS = 2;
    private static final int CUSTOMER_ROWS = 6;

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

    /** The normalized ANSI text H2 accepts, compared row for row with the CSV seam. */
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

    /**
     * The seam type {@link H2Backend} must implement (ADR 0018 section 1).
     * Until it does, test compilation fails only here.
     */
    private static ConnectionFactory factory(H2Backend backend) {
        return backend;
    }

    @Test
    void executeMatchesTheCsvSeamAcrossAcceptedQueries() throws BackendException {
        H2Backend h2 = H2Backend.load(TestData.dataDir());
        try {
            for (String sql : PARITY_QUERIES) {
                Collected expected = collect(TestData.backend(), sql, MAX_ROWS);
                Collected actual = collect(factory(h2), sql, MAX_ROWS);

                assertEquals(expected.schema(), actual.schema(), sql);
                assertEquals(expected.rows(), actual.rows(), sql);
                assertEquals(expected.hasMore(), actual.hasMore(), sql);
                assertEquals(expected.firstRows(), actual.firstRows(), sql);
                assertEquals(expected.rowCounts(), actual.rowCounts(), sql);
            }
        } finally {
            h2.close();
        }
    }

    @Test
    void executePagesLikeTheCsvSeam() throws BackendException {
        String sql = "select customer_id from customers order by customer_id";
        H2Backend h2 = H2Backend.load(TestData.dataDir());
        try (Connection connection = factory(h2).connect(CONNECTION_STRING);
                Statement statement = connection.createStatement()) {
            QueryResult first = statement.execute(sql, MAX_ROWS);
            assertEquals(MAX_ROWS, first.page().rows().size());
            assertTrue(first.page().hasMore());
            assertEquals(first.schema(), statement.schema());

            DataPage second = statement.fetch(MAX_ROWS);
            assertEquals(MAX_ROWS, second.rows().size());
            assertTrue(second.hasMore());

            DataPage third = statement.fetch(MAX_ROWS);
            assertEquals(MAX_ROWS, third.rows().size());
            assertFalse(third.hasMore());

            assertEquals(DataPage.EMPTY, statement.fetch(MAX_ROWS));
            assertEquals(DataPage.EMPTY, statement.fetch(MAX_ROWS));

            Collected collected = collect(factory(h2), sql, MAX_ROWS);
            assertEquals(CUSTOMER_ROWS, collected.rows().size());
            assertEquals(List.of(true, true, false), collected.hasMore());
        } finally {
            h2.close();
        }
    }

    @Test
    void resultMetadataComesFromTheCatalog() throws BackendException {
        String sql = "select name from customers order by customer_id";
        H2Backend h2 = H2Backend.load(TestData.dataDir());
        try (Connection connection = factory(h2).connect(CONNECTION_STRING);
                Statement statement = connection.createStatement()) {
            QueryResult result = statement.execute(sql, MAX_ROWS);

            // The catalog's WVARCHAR(64), not H2's JDBC VARCHAR metadata.
            assertEquals(new ResultSchema(List.of(
                new ColumnSpec("name", -9, 64, 0, false))), result.schema());
            assertEquals(QueryCatalog.lookup(sql).schema(), result.schema());
            assertEquals(result.schema(), statement.schema());
        } finally {
            h2.close();
        }
    }

    @Test
    void allTypesMetadataComesFromTheCatalog() throws BackendException {
        String sql = "select customer_id, name, country, created_at, credit_limit,"
            + " active, rating from customers order by customer_id";
        H2Backend h2 = H2Backend.load(TestData.dataDir());
        try (Connection connection = factory(h2).connect(CONNECTION_STRING);
                Statement statement = connection.createStatement()) {
            QueryResult result = statement.execute(sql, MAX_ROWS);

            assertEquals(new ResultSchema(List.of(
                new ColumnSpec("customer_id", 4, 10, 0, false),
                new ColumnSpec("name", -9, 64, 0, false),
                new ColumnSpec("country", 12, 2, 0, false),
                new ColumnSpec("created_at", 93, 23, 3, false),
                new ColumnSpec("credit_limit", 3, 10, 2, false),
                new ColumnSpec("active", -7, 1, 0, false),
                new ColumnSpec("rating", 6, 53, 0, false))), result.schema());
            assertEquals(QueryCatalog.lookup(sql).schema(), result.schema());
        } finally {
            h2.close();
        }
    }

    @Test
    void catalogFunctionsComeFromTheCatalog() throws BackendException {
        H2Backend h2 = H2Backend.load(TestData.dataDir());
        try {
            assertCatalogParity(h2, "tables",
                statement -> statement.tables(TABLES, MAX_ROWS), 2);
            assertCatalogParity(h2, "columns",
                statement -> statement.columns(CUSTOMERS_COLUMNS, MAX_ROWS), 7);
            assertCatalogParity(h2, "primaryKeys",
                statement -> statement.primaryKeys(CUSTOMERS_PRIMARY_KEY, MAX_ROWS), 1);
            assertCatalogParity(h2, "foreignKeys",
                statement -> statement.foreignKeys(ORDERS_TO_CUSTOMERS, MAX_ROWS), 1);
            assertCatalogParity(h2, "statistics",
                statement -> statement.statistics(CUSTOMERS_STATISTICS, MAX_ROWS), 2);
            assertCatalogParity(h2, "specialColumns",
                statement -> statement.specialColumns(CUSTOMERS_SPECIAL_COLUMNS, MAX_ROWS), 1);
            assertCatalogParity(h2, "procedures",
                statement -> statement.procedures(PROCEDURES, MAX_ROWS), 2);
            assertCatalogParity(h2, "procedureColumns",
                statement -> statement.procedureColumns(PROCEDURE_COLUMNS, MAX_ROWS), 2);
            assertCatalogParity(h2, "tablePrivileges",
                statement -> statement.tablePrivileges(TABLE_PRIVILEGES, MAX_ROWS), 10);
            assertCatalogParity(h2, "columnPrivileges",
                statement -> statement.columnPrivileges(CUSTOMERS_COLUMN_PRIVILEGES, MAX_ROWS), 28);
        } finally {
            h2.close();
        }
    }

    @Test
    void normalizedTextRunsAsReceived() throws BackendException {
        // The host normalizer rewrites the bracketed alias to a double-quoted
        // ANSI identifier. Built from char constants so the source stays ASCII.
        String alias = "caf" + (char) 0x00E9 + (char) 0xD83D + (char) 0xDE00;
        String sql = "select name as \"" + alias + "\" from customers where 1 = 0";
        H2Backend h2 = H2Backend.load(TestData.dataDir());
        try (Connection connection = factory(h2).connect(CONNECTION_STRING);
                Statement statement = connection.createStatement()) {
            QueryResult result = statement.execute(sql, MAX_ROWS);

            assertEquals(new ResultSchema(List.of(
                new ColumnSpec(alias, -9, 64, 0, false))), result.schema());
            assertEquals(QueryCatalog.lookup(sql).schema(), result.schema());
            assertTrue(result.page().rows().isEmpty());

            // The raw bracketed spelling is not a catalog key: no fallback.
            BackendException raw = assertThrows(BackendException.class,
                () -> statement.execute(
                    "select name as [" + alias + "] from customers where 1 = 0", MAX_ROWS));
            assertEquals("HYC00", raw.sqlState());
        } finally {
            h2.close();
        }
    }

    @Test
    void tsqlOnlyCatalogTextIsRejectedByH2() throws BackendException {
        H2Backend h2 = H2Backend.load(TestData.dataDir());
        try (Connection connection = factory(h2).connect(CONNECTION_STRING);
                Statement statement = connection.createStatement()) {
            assertRejectedByH2(statement, "set nocount on");
            assertRejectedByH2(statement,
                "select cast('6f9619ff-8b86-d011-b42d-00c04fc964ff' as uniqueidentifier)"
                    + " as guid_value");
        } finally {
            h2.close();
        }
    }

    @Test
    void plainAnsiDmlExecutesOnH2() throws BackendException {
        H2Backend h2 = H2Backend.load(TestData.dataDir());
        try (Connection connection = factory(h2).connect(CONNECTION_STRING);
                Statement statement = connection.createStatement()) {
            QueryResult result = statement.execute(
                "update customers set name = name where customer_id <= 2", MAX_ROWS);
            assertEquals(ResultSchema.empty(), result.schema());
            assertEquals(DataPage.EMPTY, result.page());
            assertEquals(ResultSchema.empty(), statement.schema());

            QueryResult after = statement.execute(
                "select customer_id from customers order by customer_id", MAX_ROWS);
            assertEquals(MAX_ROWS, after.page().rows().size());
            assertTrue(after.page().hasMore());
        } finally {
            h2.close();
        }
    }

    @Test
    void emptyCatalogSchemaReturnsAnEmptyResult() throws BackendException {
        H2Backend h2 = H2Backend.load(TestData.dataDir());
        try (Connection connection = factory(h2).connect(CONNECTION_STRING);
                Statement statement = connection.createStatement()) {
            QueryResult result = statement.execute("select 1", MAX_ROWS);
            assertEquals(ResultSchema.empty(), result.schema());
            assertEquals(DataPage.EMPTY, result.page());
            assertEquals(DataPage.EMPTY, statement.fetch(MAX_ROWS));

            QueryResult next = statement.execute("select 1 + 1", MAX_ROWS);
            assertEquals(DataCell.integer(2), next.page().rows().get(0).cells().get(0));
        } finally {
            h2.close();
        }
    }

    @Test
    void unknownQueryIsHyc00() throws BackendException {
        H2Backend h2 = H2Backend.load(TestData.dataDir());
        try (Connection connection = factory(h2).connect(CONNECTION_STRING);
                Statement statement = connection.createStatement()) {
            BackendException error = assertThrows(BackendException.class,
                () -> statement.execute("select * from nowhere", MAX_ROWS));
            assertEquals("HYC00", error.sqlState());
            assertFalse(error.getMessage().isEmpty());
        } finally {
            h2.close();
        }
    }

    @Test
    void infoReturnsSampleOwnedValues() throws BackendException {
        H2Backend h2 = H2Backend.load(TestData.dataDir());
        try (Connection connection = factory(h2).connect(CONNECTION_STRING)) {
            assertEquals(new InfoValue.Text("flex-odbc H2 sample"), connection.info(17));
            assertEquals(new InfoValue.Text("0.1.0"), connection.info(18));

            BackendException error =
                assertThrows(BackendException.class, () -> connection.info(9999));
            assertEquals("HYC00", error.sqlState());
            assertFalse(error.getMessage().isEmpty());
        } finally {
            h2.close();
        }
    }

    @Test
    void connectionStringIsAcceptedAndIgnored() throws BackendException {
        H2Backend h2 = H2Backend.load(TestData.dataDir());
        try {
            for (String connectionString : new String[] {CONNECTION_STRING, ""}) {
                try (Connection connection = factory(h2).connect(connectionString);
                        Statement statement = connection.createStatement()) {
                    QueryResult result = statement.execute(
                        "select customer_id from customers order by customer_id", MAX_ROWS);
                    assertEquals(MAX_ROWS, result.page().rows().size());
                }
            }
        } finally {
            h2.close();
        }
    }

    @Test
    void closeIsIdempotentAndKeepsTheDatabaseQueryable() throws BackendException {
        H2Backend h2 = H2Backend.load(TestData.dataDir());
        Connection first = factory(h2).connect(CONNECTION_STRING);
        Statement statement = first.createStatement();
        try {
            QueryResult result = statement.execute(
                "select customer_id from customers order by customer_id", MAX_ROWS);
            assertEquals(MAX_ROWS, result.page().rows().size());
        } finally {
            statement.close();
            statement.close();
            first.close();
            first.close();
        }

        // A connection close frees its statements but keeps the database.
        try (Connection second = factory(h2).connect(CONNECTION_STRING);
                Statement secondStatement = second.createStatement()) {
            QueryResult result = secondStatement.execute(
                "select customer_id from customers order by customer_id", MAX_ROWS);
            assertEquals(MAX_ROWS, result.page().rows().size());
        }

        // The factory close drops the database; both calls are idempotent.
        h2.close();
        h2.close();
        assertThrows(BackendException.class,
            () -> factory(h2).connect(CONNECTION_STRING));
    }

    /** Collect the descriptor, every row, and every page field across the cursor. */
    private static Collected collect(ConnectionFactory factory, String sql, int maxRows)
            throws BackendException {
        try (Connection connection = factory.connect(CONNECTION_STRING);
                Statement statement = connection.createStatement()) {
            QueryResult first = statement.execute(sql, maxRows);
            assertEquals(first.schema(), statement.schema());
            Collected collected = new Collected(first.schema());
            collected.add(first.page());
            while (collected.lastHasMore()) {
                collected.add(statement.fetch(maxRows));
            }
            return collected;
        }
    }

    /** Compare one catalog call through the H2 and CSV seam factories. */
    private static void assertCatalogParity(
            H2Backend h2, String name, CatalogCall call, int expectedRows)
            throws BackendException {
        Collected expected = collectCatalog(TestData.backend(), call, MAX_ROWS);
        Collected actual = collectCatalog(factory(h2), call, MAX_ROWS);

        assertEquals(expected.schema(), actual.schema(), name);
        assertEquals(expected.rows(), actual.rows(), name);
        assertEquals(expected.hasMore(), actual.hasMore(), name);
        assertEquals(expected.firstRows(), actual.firstRows(), name);
        assertEquals(expected.rowCounts(), actual.rowCounts(), name);
        assertEquals(expectedRows, actual.rows().size(), name);
    }

    /** Collect one catalog call's descriptor and pages across the cursor. */
    private static Collected collectCatalog(
            ConnectionFactory factory, CatalogCall call, int maxRows)
            throws BackendException {
        try (Connection connection = factory.connect(CONNECTION_STRING);
                Statement statement = connection.createStatement()) {
            QueryResult first = call.call(statement);
            assertEquals(first.schema(), statement.schema());
            Collected collected = new Collected(first.schema());
            collected.add(first.page());
            while (collected.lastHasMore()) {
                collected.add(statement.fetch(maxRows));
            }
            return collected;
        }
    }

    /** A catalog text H2 cannot parse reaches H2, so it is not a catalog miss. */
    private static void assertRejectedByH2(Statement statement, String sql) {
        BackendException error = assertThrows(BackendException.class,
            () -> statement.execute(sql, MAX_ROWS));
        assertEquals(5, error.sqlState().length(), error.sqlState());
        assertNotEquals("HYC00", error.sqlState(),
            "the text must reach H2, not fall back to the catalog");
        assertFalse(error.getMessage().isEmpty());
    }

    @FunctionalInterface
    private interface CatalogCall {
        QueryResult call(Statement statement) throws BackendException;
    }

    /** One route's full result: descriptor, every row, and every page's fields. */
    private static final class Collected {
        private final ResultSchema schema;
        private final List<DataRow> rows = new ArrayList<>();
        private final List<Boolean> hasMore = new ArrayList<>();
        private final List<Long> firstRows = new ArrayList<>();
        private final List<Long> rowCounts = new ArrayList<>();

        Collected(ResultSchema schema) {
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
}
