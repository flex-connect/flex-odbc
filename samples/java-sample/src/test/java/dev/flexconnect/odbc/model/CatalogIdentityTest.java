package dev.flexconnect.odbc.model;

import org.junit.jupiter.api.Test;

import java.util.HashSet;
import java.util.List;
import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

/**
 * The sample catalog's identity and filter semantics: {@code flex_odbc_test} is
 * the catalog and {@code dbo} the schema for every catalog function. Each
 * function's filters follow the reference: {@code SQLTables} treats all three
 * names as search patterns, {@code SQLColumns} treats the catalog as a literal
 * and the rest as patterns, and {@code SQLPrimaryKeys}/{@code SQLForeignKeys}
 * treat every name as a literal. A null filter is unconstrained and a
 * zero-length filter matches only the empty name. The one exception is {@code
 * SQLTables}' Power BI schema enumeration: an empty schema together with an
 * empty table under a concrete catalog returns one schema row
 * (flex-powerbi-connector required-changes §4.1), while an empty schema with a
 * null table keeps the literal rule.
 *
 * <p>{@code SQLStatistics}, {@code SQLSpecialColumns},
 * {@code SQLTablePrivileges}, and {@code SQLColumnPrivileges} keep their
 * sample row values (NULL catalog, statistics/special-columns rows without a
 * schema, privilege rows with the {@code dbo} schema). Under
 * {@code SQL_ATTR_METADATA_ID = SQL_TRUE} they reconcile with the mock
 * sidecar: catalog and schema filters are identifiers matched against
 * {@code flex_odbc_test} and {@code dbo}, while the other name filters use the
 * same identifier rules. {@code SQL_FALSE} keeps the catalog-less behavior.
 */
class CatalogIdentityTest {
    private static final String CATALOG = "flex_odbc_test";
    private static final String SCHEMA = "dbo";

    private static String text(DataCell cell) {
        return cell instanceof DataCell.TextCell text ? text.value() : null;
    }

    // SQLTables

    @Test
    void tableRowsReportTheCatalogAndSchema() {
        List<DataRow> rows = TableCatalog.rows(TableFilters.NONE);

        assertEquals(2, rows.size());
        assertEquals(CATALOG, text(rows.get(0).cells().get(0)));
        assertEquals(SCHEMA, text(rows.get(0).cells().get(1)));
        assertEquals("customers", text(rows.get(0).cells().get(2)));
        assertEquals("TABLE", text(rows.get(0).cells().get(3)));
        assertEquals(DataCell.NULL, rows.get(0).cells().get(4));
        assertEquals("orders", text(rows.get(1).cells().get(2)));
    }

    @Test
    void tableFiltersMatchTheIdentity() {
        assertEquals(2,
            TableCatalog.rows(new TableFilters(CATALOG, SCHEMA, null, null)).size());
        assertEquals(1,
            TableCatalog.rows(new TableFilters(CATALOG, SCHEMA, "customers", null)).size());
        assertTrue(TableCatalog.rows(
            new TableFilters("other_catalog", SCHEMA, null, null)).isEmpty());
        assertTrue(TableCatalog.rows(
            new TableFilters(CATALOG, "other_schema", null, null)).isEmpty());
    }

    @Test
    void tableFiltersAreSearchPatterns() {
        assertEquals(2, TableCatalog.rows(
            new TableFilters("flex%", "d%", "%", null)).size());
        assertEquals(1, TableCatalog.rows(
            new TableFilters(null, null, "_ustomers", null)).size());
        assertTrue(TableCatalog.rows(
            new TableFilters(null, null, "customers_", null)).isEmpty());
        assertEquals(2, TableCatalog.rows(
            new TableFilters(null, null, null, "TABLE")).size());
        assertTrue(TableCatalog.rows(
            new TableFilters(null, null, null, "VIEW")).isEmpty());
        assertEquals(2, TableCatalog.rows(
            new TableFilters(null, null, null, "")).size());
    }

    @Test
    void tableZeroLengthFiltersMatchOnlyTheEmptyName() {
        assertTrue(TableCatalog.rows(new TableFilters("", null, null, null)).isEmpty());
        assertTrue(TableCatalog.rows(new TableFilters(null, "", null, null)).isEmpty());
        assertTrue(TableCatalog.rows(new TableFilters(null, null, "", null)).isEmpty());
    }

    /**
     * The reference's SQL_ALL_CATALOGS enumeration: the catalog filter is
     * {@code "%"} and the schema and table filters are empty strings. The
     * result lists the data source's catalogs, and every column except
     * TABLE_CAT is NULL.
     */
    @Test
    void allCatalogsReturnsTheSingleCatalogRow() {
        // TableType is not part of the reference's enumeration condition.
        for (String tableType : new String[] {"", "TABLE", null}) {
            List<DataRow> rows = TableCatalog.rows(
                new TableFilters("%", "", "", tableType));

            assertEquals(1, rows.size(), "tableType [" + tableType + "]");
            assertEquals(CATALOG, text(rows.get(0).cells().get(0)));
            assertEquals(DataCell.NULL, rows.get(0).cells().get(1));
            assertEquals(DataCell.NULL, rows.get(0).cells().get(2));
            assertEquals(DataCell.NULL, rows.get(0).cells().get(3));
            assertEquals(DataCell.NULL, rows.get(0).cells().get(4));
        }
    }

    /**
     * The enumeration needs the exact catalog/schema/table names: the catalog
     * {@code "%"}, an empty-string schema, and an empty-string table. Any
     * other shape keeps the ordinary pattern/value-list semantics already
     * pinned above.
     */
    @Test
    void catalogEnumerationNeedsTheEmptySchemaAndTableNames() {
        assertEquals(2, TableCatalog.rows(
            new TableFilters("%", null, null, null)).size());
        assertEquals(2, TableCatalog.rows(
            new TableFilters("%", "dbo", null, "")).size());
        assertTrue(TableCatalog.rows(
            new TableFilters("%", "", "customers", "")).isEmpty());
        assertTrue(TableCatalog.rows(
            new TableFilters("", "", "", "")).isEmpty());
        assertTrue(TableCatalog.rows(
            new TableFilters("flex%", "", "", "")).isEmpty());
    }

    /**
     * The catalog-scoped schema enumeration Power BI uses: an empty-string
     * schema together with an empty-string table under a concrete catalog
     * returns one row per distinct schema, {@code (catalog, schema, NULL, NULL,
     * NULL)}. This is a documented divergence from the reference's literal
     * zero-length-pattern rule (which returns no rows); the empty schema with a
     * null table keeps the literal rule.
     */
    @Test
    void emptySchemaWithEmptyTableEnumeratesTheSchema() {
        List<DataRow> rows = TableCatalog.rows(
            new TableFilters(CATALOG, "", "", null));

        assertEquals(1, rows.size());
        assertEquals(CATALOG, text(rows.get(0).cells().get(0)));
        assertEquals(SCHEMA, text(rows.get(0).cells().get(1)));
        assertEquals(DataCell.NULL, rows.get(0).cells().get(2));
        assertEquals(DataCell.NULL, rows.get(0).cells().get(3));
        assertEquals(DataCell.NULL, rows.get(0).cells().get(4));
    }

    /**
     * The empty-schema boundary: with a null table name, the empty schema keeps
     * the reference's literal meaning (tables without a schema) and returns no
     * rows for the sample catalog.
     */
    @Test
    void emptySchemaWithNullTableMatchesNoTable() {
        assertTrue(TableCatalog.rows(
            new TableFilters(CATALOG, "", null, null)).isEmpty());
    }

    /** An ordinary schema search pattern returns the two sample tables. */
    @Test
    void schemaWildcardReturnsBothTables() {
        assertEquals(2, TableCatalog.rows(
            new TableFilters(CATALOG, "%", null, null)).size());
    }

    /**
     * SQL_ALL_CATALOGS keeps precedence over the schema enumeration: the
     * {@code "%"} catalog with empty schema and table still returns the one
     * catalog row, not a schema row.
     */
    @Test
    void allCatalogsTakesPrecedenceOverSchemaEnumeration() {
        List<DataRow> rows = TableCatalog.rows(
            new TableFilters("%", "", "", null));

        assertEquals(1, rows.size());
        assertEquals(CATALOG, text(rows.get(0).cells().get(0)));
        assertEquals(DataCell.NULL, rows.get(0).cells().get(1));
        assertEquals(DataCell.NULL, rows.get(0).cells().get(2));
        assertEquals(DataCell.NULL, rows.get(0).cells().get(3));
        assertEquals(DataCell.NULL, rows.get(0).cells().get(4));
    }

    // SQLColumns
    @Test
    void columnRowsReportTheCatalogAndSchema() {
        List<DataRow> rows = ColumnCatalog.rows(ColumnFilters.NONE);

        assertEquals(14, rows.size());
        assertEquals(CATALOG, text(rows.get(0).cells().get(0)));
        assertEquals(SCHEMA, text(rows.get(0).cells().get(1)));
        assertEquals("customers", text(rows.get(0).cells().get(2)));
        assertEquals("customer_id", text(rows.get(0).cells().get(3)));
    }

    @Test
    void columnFiltersMatchTheIdentity() {
        assertEquals(14, ColumnCatalog.rows(
            new ColumnFilters(CATALOG, SCHEMA, null, null)).size());
        assertEquals(7, ColumnCatalog.rows(
            new ColumnFilters(CATALOG, SCHEMA, "customers", null)).size());
        assertTrue(ColumnCatalog.rows(
            new ColumnFilters("other_catalog", SCHEMA, null, null)).isEmpty());
        assertTrue(ColumnCatalog.rows(
            new ColumnFilters(CATALOG, "other_schema", null, null)).isEmpty());
    }

    @Test
    void columnSchemaTableAndColumnAreSearchPatterns() {
        assertEquals(14, ColumnCatalog.rows(
            new ColumnFilters(null, "d%", null, null)).size());
        assertEquals(7, ColumnCatalog.rows(
            new ColumnFilters(null, null, "c%", null)).size());
        assertEquals(5, ColumnCatalog.rows(
            new ColumnFilters(null, null, "customers", "%e%")).size());
    }

    @Test
    void columnCatalogIsLiteral() {
        assertTrue(ColumnCatalog.rows(
            new ColumnFilters("flex%", null, null, null)).isEmpty());
        assertTrue(ColumnCatalog.rows(
            new ColumnFilters("FLEX_ODBC_TEST", null, null, null)).isEmpty());
    }

    @Test
    void columnZeroLengthFiltersMatchOnlyTheEmptyName() {
        assertTrue(ColumnCatalog.rows(
            new ColumnFilters("", null, null, null)).isEmpty());
        assertTrue(ColumnCatalog.rows(
            new ColumnFilters(null, "", null, null)).isEmpty());
        assertTrue(ColumnCatalog.rows(
            new ColumnFilters(null, null, "", null)).isEmpty());
        assertTrue(ColumnCatalog.rows(
            new ColumnFilters(null, null, "customers", "")).isEmpty());
    }

    /**
     * Every {@code SQLColumns} {@code TYPE_NAME} is one of the host
     * {@code SQLGetTypeInfo} catalog's seven canonical names. The sample uses
     * all seven, and the three names it previously misspelled report the
     * driver's spellings.
     */
    @Test
    void columnsTypeNamesMatchTheHostCatalog() {
        List<DataRow> rows = ColumnCatalog.rows(ColumnFilters.NONE);

        // COLUMN_NAME is cell 3 and TYPE_NAME is cell 5; the customers table
        // leads the catalog.
        assertEquals("integer", text(rows.get(0).cells().get(5)));
        assertEquals("nvarchar", text(rows.get(1).cells().get(5)));
        assertEquals("double precision", text(rows.get(6).cells().get(5)));
        // The four names that already agreed.
        assertEquals("varchar", text(rows.get(2).cells().get(5)));
        assertEquals("timestamp", text(rows.get(3).cells().get(5)));
        assertEquals("decimal", text(rows.get(4).cells().get(5)));
        assertEquals("bit", text(rows.get(5).cells().get(5)));

        Set<String> typeNames = new HashSet<>();
        for (DataRow row : rows) {
            typeNames.add(text(row.cells().get(5)));
        }
        assertEquals(
            Set.of("nvarchar", "bit", "decimal", "integer", "double precision",
                "varchar", "timestamp"),
            typeNames);
    }

    // SQLPrimaryKeys

    @Test
    void primaryKeyRowsReportTheCatalogAndSchema() {
        List<DataRow> rows = PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters(null, null, "customers"));

        assertEquals(1, rows.size());
        assertEquals(CATALOG, text(rows.get(0).cells().get(0)));
        assertEquals(SCHEMA, text(rows.get(0).cells().get(1)));
        assertEquals("customers", text(rows.get(0).cells().get(2)));
    }

    @Test
    void primaryKeyExactFiltersMatch() {
        assertEquals(1, PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters(CATALOG, SCHEMA, "customers")).size());
        assertTrue(PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters("other_catalog", SCHEMA, "customers")).isEmpty());
        assertTrue(PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters(CATALOG, "other_schema", "customers")).isEmpty());
        assertTrue(PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters(CATALOG, SCHEMA, "orders_extra")).isEmpty());
    }

    @Test
    void primaryKeyFiltersAreLiteral() {
        assertTrue(PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters("flex%", null, "customers")).isEmpty());
        assertTrue(PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters(null, "d%", "customers")).isEmpty());
        assertTrue(PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters(null, null, "c%")).isEmpty());
        assertTrue(PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters(null, null, "_ustomers")).isEmpty());
    }

    @Test
    void primaryKeyZeroLengthFiltersMatchOnlyTheEmptyName() {
        assertTrue(PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters("", null, "customers")).isEmpty());
        assertTrue(PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters(null, "", "customers")).isEmpty());
        assertTrue(PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters(null, null, "")).isEmpty());
        assertTrue(PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters(null, null, null)).isEmpty());
    }

    @Test
    void primaryKeyNullCatalogAndSchemaAreUnconstrained() {
        assertEquals(1, PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters(null, null, "customers")).size());
        assertEquals(1, PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters(null, null, "orders")).size());
    }

    // SQLForeignKeys

    @Test
    void foreignKeyRowsReportTheCatalogAndSchema() {
        List<DataRow> rows = ForeignKeyCatalog.rows(
            new ForeignKeyFilters(null, null, "customers", null, null, null));

        assertEquals(1, rows.size());
        assertEquals(CATALOG, text(rows.get(0).cells().get(0)));
        assertEquals(SCHEMA, text(rows.get(0).cells().get(1)));
        assertEquals("customers", text(rows.get(0).cells().get(2)));
        assertEquals(CATALOG, text(rows.get(0).cells().get(4)));
        assertEquals(SCHEMA, text(rows.get(0).cells().get(5)));
        assertEquals("orders", text(rows.get(0).cells().get(6)));
    }

    @Test
    void foreignKeyExactFiltersMatch() {
        assertEquals(1, ForeignKeyCatalog.rows(
            new ForeignKeyFilters(CATALOG, SCHEMA, "customers", null, null, null)).size());
        assertEquals(1, ForeignKeyCatalog.rows(
            new ForeignKeyFilters(null, null, null, CATALOG, SCHEMA, "orders")).size());
        assertEquals(1, ForeignKeyCatalog.rows(
            new ForeignKeyFilters(
                CATALOG, SCHEMA, "customers", CATALOG, SCHEMA, "orders")).size());
    }

    @Test
    void foreignKeyFiltersAreLiteral() {
        assertTrue(ForeignKeyCatalog.rows(
            new ForeignKeyFilters("flex%", null, "customers", null, null, null)).isEmpty());
        assertTrue(ForeignKeyCatalog.rows(
            new ForeignKeyFilters(null, "d%", "customers", null, null, null)).isEmpty());
        assertTrue(ForeignKeyCatalog.rows(
            new ForeignKeyFilters(null, null, "c%", null, null, null)).isEmpty());
        assertTrue(ForeignKeyCatalog.rows(
            new ForeignKeyFilters(null, null, null, null, "d%", "orders")).isEmpty());
        assertTrue(ForeignKeyCatalog.rows(
            new ForeignKeyFilters("other_catalog", SCHEMA, "customers", null, null, null))
            .isEmpty());
        assertTrue(ForeignKeyCatalog.rows(
            new ForeignKeyFilters(null, null, null, "other_catalog", SCHEMA, "orders"))
            .isEmpty());
    }

    @Test
    void foreignKeyZeroLengthFiltersMatchOnlyTheEmptyName() {
        assertTrue(ForeignKeyCatalog.rows(
            new ForeignKeyFilters("", null, "customers", null, null, null)).isEmpty());
        assertTrue(ForeignKeyCatalog.rows(
            new ForeignKeyFilters(null, "", "customers", null, null, null)).isEmpty());
        assertTrue(ForeignKeyCatalog.rows(
            new ForeignKeyFilters(null, null, null, "", null, "orders")).isEmpty());
        assertTrue(ForeignKeyCatalog.rows(
            new ForeignKeyFilters(null, null, null, null, "", "orders")).isEmpty());
    }

    @Test
    void foreignKeyNullCatalogAndSchemaAreUnconstrained() {
        assertEquals(1, ForeignKeyCatalog.rows(
            new ForeignKeyFilters(null, null, "customers", null, null, null)).size());
        assertEquals(1, ForeignKeyCatalog.rows(
            new ForeignKeyFilters(null, null, null, null, null, "orders")).size());
    }

    @Test
    void foreignKeyRequiresAtLeastOneTableName() {
        assertTrue(ForeignKeyCatalog.rows(ForeignKeyFilters.NONE).isEmpty());
        assertTrue(ForeignKeyCatalog.rows(
            new ForeignKeyFilters(null, null, "orders", null, null, "customers")).isEmpty());
        assertTrue(ForeignKeyCatalog.rows(
            new ForeignKeyFilters(CATALOG, SCHEMA, "orders", null, null, "customers"))
            .isEmpty());
    }

    // SQLStatistics

    @Test
    void statisticsTrueMatchesTheReconciledIdentity() {
        List<DataRow> rows = StatisticsCatalog.rows(
            new StatisticsFilters("FLEX_ODBC_TEST  ", "DBO  ", "CUSTOMERS  ", 1, 0), true);

        assertEquals(2, rows.size());
        assertEquals(DataCell.NULL, rows.get(0).cells().get(0));
        assertEquals(DataCell.NULL, rows.get(0).cells().get(1));
        assertEquals("customers", text(rows.get(0).cells().get(2)));
        assertEquals(DataCell.NULL, rows.get(0).cells().get(3));
        assertEquals(DataCell.integer(0), rows.get(0).cells().get(6));
        assertEquals(DataCell.integer(6), rows.get(0).cells().get(10));
        assertEquals(DataCell.integer(1), rows.get(0).cells().get(11));
        assertEquals(DataCell.integer(0), rows.get(1).cells().get(3));
        assertEquals("PK_customers", text(rows.get(1).cells().get(5)));
        assertEquals(DataCell.integer(1), rows.get(1).cells().get(6));
        assertEquals("customer_id", text(rows.get(1).cells().get(8)));
        assertEquals("A", text(rows.get(1).cells().get(9)));

        List<DataRow> orders = StatisticsCatalog.rows(
            new StatisticsFilters(
                "  \"flex_odbc_test\"  ", "\"dbo\"", "\"orders\"", 0, 0), true);
        assertEquals(2, orders.size());
        assertEquals("orders", text(orders.get(0).cells().get(2)));
        assertEquals("PK_orders", text(orders.get(1).cells().get(5)));

        // A quoted identifier is case-sensitive; wildcards are literal; the
        // empty identifier matches only the empty name.
        assertTrue(StatisticsCatalog.rows(
            new StatisticsFilters(CATALOG, SCHEMA, "\"CUSTOMERS\"", 1, 0), true).isEmpty());
        assertTrue(StatisticsCatalog.rows(
            new StatisticsFilters(CATALOG, SCHEMA, "%", 1, 0), true).isEmpty());
        assertTrue(StatisticsCatalog.rows(
            new StatisticsFilters(CATALOG, SCHEMA, "customer_", 1, 0), true).isEmpty());
        assertTrue(StatisticsCatalog.rows(
            new StatisticsFilters(CATALOG, SCHEMA, "customer_%", 1, 0), true).isEmpty());
        assertTrue(StatisticsCatalog.rows(
            new StatisticsFilters("", SCHEMA, "customers", 1, 0), true).isEmpty());
        assertTrue(StatisticsCatalog.rows(
            new StatisticsFilters("\"\"", SCHEMA, "customers", 1, 0), true).isEmpty());
        assertTrue(StatisticsCatalog.rows(
            new StatisticsFilters(CATALOG, "", "customers", 1, 0), true).isEmpty());
        assertTrue(StatisticsCatalog.rows(
            new StatisticsFilters(CATALOG, SCHEMA, "", 1, 0), true).isEmpty());
        assertTrue(StatisticsCatalog.rows(
            new StatisticsFilters(null, SCHEMA, "customers", 1, 0), true).isEmpty());
        assertTrue(StatisticsCatalog.rows(
            new StatisticsFilters(CATALOG, null, "customers", 1, 0), true).isEmpty());
        assertTrue(StatisticsCatalog.rows(
            new StatisticsFilters(CATALOG, SCHEMA, null, 1, 0), true).isEmpty());

        // SQL_FALSE keeps the catalog-less sample.
        assertEquals(2, StatisticsCatalog.rows(
            new StatisticsFilters(null, null, "customers", 1, 0), false).size());
        assertTrue(StatisticsCatalog.rows(
            new StatisticsFilters(CATALOG, SCHEMA, "customers", 1, 0), false).isEmpty());
    }

    // SQLSpecialColumns

    @Test
    void specialColumnsTrueMatchesTheReconciledIdentity() {
        List<DataRow> rows = SpecialColumnsCatalog.rows(
            new SpecialColumnFilters("FLEX_ODBC_TEST  ", "DBO  ", "CUSTOMERS  ", 1, 0, 0),
            true);

        assertEquals(1, rows.size());
        assertEquals(DataCell.integer(0), rows.get(0).cells().get(0));
        assertEquals("customer_id", text(rows.get(0).cells().get(1)));
        assertEquals(DataCell.integer(4), rows.get(0).cells().get(2));
        assertEquals("INTEGER", text(rows.get(0).cells().get(3)));
        assertEquals(DataCell.integer(10), rows.get(0).cells().get(4));
        assertEquals(DataCell.integer(4), rows.get(0).cells().get(5));
        assertEquals(DataCell.integer(0), rows.get(0).cells().get(6));
        assertEquals(DataCell.integer(1), rows.get(0).cells().get(7));

        List<DataRow> orders = SpecialColumnsCatalog.rows(
            new SpecialColumnFilters(
                "  \"flex_odbc_test\"  ", "\"dbo\"", "\"orders\"", 1, 0, 0), true);
        assertEquals(1, orders.size());
        assertEquals("order_id", text(orders.get(0).cells().get(1)));

        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters(CATALOG, SCHEMA, "\"CUSTOMERS\"", 1, 0, 0), true)
            .isEmpty());
        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters(CATALOG, "\"DBO\"", "customers", 1, 0, 0), true)
            .isEmpty());
        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters(CATALOG, SCHEMA, "%", 1, 0, 0), true).isEmpty());
        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters(CATALOG, SCHEMA, "custom%", 1, 0, 0), true).isEmpty());
        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters(CATALOG, SCHEMA, "customer_", 1, 0, 0), true).isEmpty());
        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters("", SCHEMA, "customers", 1, 0, 0), true).isEmpty());
        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters("\"\"", SCHEMA, "customers", 1, 0, 0), true).isEmpty());
        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters(CATALOG, "", "customers", 1, 0, 0), true).isEmpty());
        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters(CATALOG, SCHEMA, "", 1, 0, 0), true).isEmpty());
        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters(null, SCHEMA, "customers", 1, 0, 0), true).isEmpty());
        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters(CATALOG, null, "customers", 1, 0, 0), true).isEmpty());
        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters(CATALOG, SCHEMA, null, 1, 0, 0), true).isEmpty());

        // IdentifierType and Scope still gate the result.
        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters(CATALOG, SCHEMA, "customers", 2, 0, 0), true).isEmpty());
        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters(CATALOG, SCHEMA, "customers", 1, 1, 0), true).isEmpty());

        // SQL_FALSE keeps the catalog-less sample.
        assertEquals(1, SpecialColumnsCatalog.rows(
            new SpecialColumnFilters(null, null, "customers", 1, 0, 0), false).size());
        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters(CATALOG, SCHEMA, "customers", 1, 0, 0), false).isEmpty());
    }

    // SQLTablePrivileges

    @Test
    void tablePrivilegesTrueMatchesTheReconciledIdentity() {
        List<DataRow> rows = TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters("FLEX_ODBC_TEST  ", "DBO  ", "CUSTOMERS  "), true);

        assertEquals(5, rows.size());
        assertEquals(DataCell.NULL, rows.get(0).cells().get(0));
        assertEquals("dbo", text(rows.get(0).cells().get(1)));
        assertEquals("customers", text(rows.get(0).cells().get(2)));
        assertEquals("dbo", text(rows.get(0).cells().get(3)));
        assertEquals("dbo", text(rows.get(0).cells().get(4)));
        assertEquals("DELETE", text(rows.get(0).cells().get(5)));
        assertEquals("YES", text(rows.get(0).cells().get(6)));
        assertEquals("UPDATE", text(rows.get(4).cells().get(5)));

        List<DataRow> orders = TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters(
                "  \"flex_odbc_test\"  ", "\"dbo\"", "\"orders\""), true);
        assertEquals(5, orders.size());
        assertEquals("orders", text(orders.get(0).cells().get(2)));
        assertEquals("UPDATE", text(orders.get(4).cells().get(5)));

        assertTrue(TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters(CATALOG, SCHEMA, "\"CUSTOMERS\""), true).isEmpty());
        assertTrue(TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters(CATALOG, "\"DBO\"", "customers"), true).isEmpty());
        assertTrue(TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters(CATALOG, SCHEMA, "%"), true).isEmpty());
        assertTrue(TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters(CATALOG, SCHEMA, "c%"), true).isEmpty());
        assertTrue(TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters(CATALOG, SCHEMA, "customer_"), true).isEmpty());
        assertTrue(TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters("", SCHEMA, "customers"), true).isEmpty());
        assertTrue(TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters("\"\"", SCHEMA, "customers"), true).isEmpty());
        assertTrue(TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters(CATALOG, "", "customers"), true).isEmpty());
        assertTrue(TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters(CATALOG, SCHEMA, ""), true).isEmpty());
        assertTrue(TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters(null, SCHEMA, "customers"), true).isEmpty());
        assertTrue(TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters(CATALOG, null, "customers"), true).isEmpty());
        assertTrue(TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters(CATALOG, SCHEMA, null), true).isEmpty());

        // SQL_FALSE keeps the catalog-less sample and its pattern filters.
        assertEquals(5, TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters(null, "d%", "customer_"), false).size());
        assertTrue(TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters(CATALOG, SCHEMA, "customers"), false).isEmpty());
    }

    // SQLColumnPrivileges

    @Test
    void columnPrivilegesTrueMatchesTheReconciledIdentity() {
        List<DataRow> rows = ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(
                "FLEX_ODBC_TEST  ", "DBO  ", "CUSTOMERS  ", "CUSTOMER_ID  "), true);

        assertEquals(4, rows.size());
        assertEquals(DataCell.NULL, rows.get(0).cells().get(0));
        assertEquals("dbo", text(rows.get(0).cells().get(1)));
        assertEquals("customers", text(rows.get(0).cells().get(2)));
        assertEquals("customer_id", text(rows.get(0).cells().get(3)));
        assertEquals("dbo", text(rows.get(0).cells().get(4)));
        assertEquals("dbo", text(rows.get(0).cells().get(5)));
        assertEquals("INSERT", text(rows.get(0).cells().get(6)));
        assertEquals("YES", text(rows.get(0).cells().get(7)));
        assertEquals("UPDATE", text(rows.get(3).cells().get(6)));

        List<DataRow> active = ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(
                "  \"flex_odbc_test\"  ", "\"dbo\"", "\"customers\"", "\"active\""), true);
        assertEquals(4, active.size());
        assertEquals("active", text(active.get(0).cells().get(3)));

        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(CATALOG, SCHEMA, "customers", "\"ACTIVE\""), true)
            .isEmpty());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(CATALOG, SCHEMA, "\"CUSTOMERS\"", "active"), true)
            .isEmpty());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(CATALOG, "\"DBO\"", "customers", "active"), true)
            .isEmpty());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(CATALOG, SCHEMA, "%", "active"), true).isEmpty());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(CATALOG, SCHEMA, "c%", "active"), true).isEmpty());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(CATALOG, SCHEMA, "customers", "%"), true).isEmpty());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(CATALOG, SCHEMA, "customers", "customer_%"), true)
            .isEmpty());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters("", SCHEMA, "customers", "active"), true).isEmpty());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters("\"\"", SCHEMA, "customers", "active"), true)
            .isEmpty());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(CATALOG, "", "customers", "active"), true).isEmpty());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(CATALOG, SCHEMA, "", "active"), true).isEmpty());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(CATALOG, SCHEMA, "customers", ""), true).isEmpty());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(null, SCHEMA, "customers", "active"), true).isEmpty());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(CATALOG, null, "customers", "active"), true).isEmpty());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(CATALOG, SCHEMA, null, "active"), true).isEmpty());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(CATALOG, SCHEMA, "customers", null), true).isEmpty());

        // SQL_FALSE keeps the catalog-less sample and its column pattern.
        assertEquals(4, ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(null, "dbo", "customers", "name"), false).size());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(CATALOG, SCHEMA, "customers", "active"), false)
            .isEmpty());
    }
}
