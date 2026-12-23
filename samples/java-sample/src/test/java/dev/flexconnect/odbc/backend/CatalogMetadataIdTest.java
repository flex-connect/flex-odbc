package dev.flexconnect.odbc.backend;

import dev.flexconnect.odbc.model.ColumnCatalog;
import dev.flexconnect.odbc.model.ColumnFilters;
import dev.flexconnect.odbc.model.ColumnPrivilegeFilters;
import dev.flexconnect.odbc.model.ColumnPrivilegesCatalog;
import dev.flexconnect.odbc.model.ForeignKeyCatalog;
import dev.flexconnect.odbc.model.ForeignKeyFilters;
import dev.flexconnect.odbc.model.PrimaryKeyCatalog;
import dev.flexconnect.odbc.model.PrimaryKeyFilters;
import dev.flexconnect.odbc.model.ProcedureColumnsCatalog;
import dev.flexconnect.odbc.model.ProcedureColumnsFilters;
import dev.flexconnect.odbc.model.ProceduresCatalog;
import dev.flexconnect.odbc.model.ProceduresFilters;
import dev.flexconnect.odbc.model.SpecialColumnFilters;
import dev.flexconnect.odbc.model.SpecialColumnsCatalog;
import dev.flexconnect.odbc.model.StatisticsCatalog;
import dev.flexconnect.odbc.model.StatisticsFilters;
import dev.flexconnect.odbc.model.TableCatalog;
import dev.flexconnect.odbc.model.TableFilters;
import dev.flexconnect.odbc.model.TablePrivilegeFilters;
import dev.flexconnect.odbc.model.TablePrivilegesCatalog;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.support.TestData;
import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

/** SQL_ATTR_METADATA_ID identifier semantics across the Java catalog models. */
class CatalogMetadataIdTest {
    private static final int SQL_ATTR_METADATA_ID = 10014;
    private static final long STATEMENT_ID = 1;
    private static final int MAX_ROWS = 10;

    @Test
    void tablesAndColumnsApplyIdentifiersOnlyWhenTrue() {
        assertEquals(1, TableCatalog.rows(
            new TableFilters("FLEX_ODBC_TEST  ", "DBO  ", "CUSTOMERS  ", null), true).size());
        assertEquals(1, TableCatalog.rows(
            new TableFilters("  \"flex_odbc_test\"  ", "\"dbo\"", "\"customers\"", null),
            true).size());
        assertTrue(TableCatalog.rows(
            new TableFilters("\"FLEX_ODBC_TEST\"", "dbo", "customers", null), true).isEmpty());
        assertTrue(TableCatalog.rows(
            new TableFilters("flex_odbc_test", "dbo", "%", null), true).isEmpty());
        assertTrue(TableCatalog.rows(
            new TableFilters("flex_odbc_test", "dbo", "order_", null), true).isEmpty());

        // TableType is unaffected under SQL_TRUE.
        assertEquals(1, TableCatalog.rows(
            new TableFilters("flex_odbc_test", "dbo", "customers", "'TABLE','VIEW'"),
            true).size());
        assertTrue(TableCatalog.rows(
            new TableFilters("flex_odbc_test", "dbo", "customers", "'VIEW'"), true).isEmpty());

        // A null TableType and SQL_ALL_TABLE_TYPES ("%") select all table types.
        assertEquals(1, TableCatalog.rows(
            new TableFilters("flex_odbc_test", "dbo", "customers", "%"), true).size());
        assertEquals(1, TableCatalog.rows(
            new TableFilters("flex_odbc_test", "dbo", "customers", "%"), false).size());
        assertEquals(2, TableCatalog.rows(
            new TableFilters(null, null, null, "%"), false).size());
        assertEquals(1, TableCatalog.rows(
            new TableFilters("flex_odbc_test", "dbo", "customers", null), true).size());
        assertEquals(1, TableCatalog.rows(
            new TableFilters("flex_odbc_test", "dbo", "customers", null), false).size());

        // SQL_ALL_CATALOGS and schema enumeration are SQL_FALSE-only.
        assertTrue(TableCatalog.rows(new TableFilters("%", "", "", null), true).isEmpty());
        assertEquals(1, TableCatalog.rows(new TableFilters("%", "", "", null), false).size());
        assertTrue(TableCatalog.rows(
            new TableFilters("flex_odbc_test", "", "", null), true).isEmpty());
        assertEquals(1, TableCatalog.rows(
            new TableFilters("flex_odbc_test", "", "", null), false).size());

        // SQL_FALSE keeps case-sensitive literals and pattern wildcards.
        assertEquals(1, TableCatalog.rows(
            new TableFilters("flex_odbc_test", "dbo", "order_", null), false).size());
        assertTrue(TableCatalog.rows(
            new TableFilters("flex_odbc_test", "dbo", "CUSTOMERS", null), false).isEmpty());

        assertEquals(1, ColumnCatalog.rows(
            new ColumnFilters("FLEX_ODBC_TEST  ", "DBO  ", "CUSTOMERS  ", "CUSTOMER_ID  "),
            true).size());
        assertEquals(1, ColumnCatalog.rows(
            new ColumnFilters(
                "  \"flex_odbc_test\"  ", "\"dbo\"", "\"customers\"", "\"active\""),
            true).size());
        assertTrue(ColumnCatalog.rows(
            new ColumnFilters("flex_odbc_test", "dbo", "customers", "%"), true).isEmpty());
        assertTrue(ColumnCatalog.rows(
            new ColumnFilters("flex_odbc_test", "dbo", "customers", "customer_%"), true)
            .isEmpty());
        assertTrue(ColumnCatalog.rows(
            new ColumnFilters("flex_odbc_test", "dbo", "customers", "customer_%"), false)
            .size() > 0);
    }

    @Test
    void remainingCatalogsApplyIdentifierSemantics() {
        assertEquals(1, PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters("FLEX_ODBC_TEST  ", "DBO  ", "CUSTOMERS  "), true).size());
        assertEquals(1, PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters("\"flex_odbc_test\"", "\"dbo\"", "\"orders\""), true).size());
        assertEquals(1, PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters("flex_odbc_test", "dbo", "CUSTOMERS"), true).size());
        assertTrue(PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters("flex_odbc_test", "dbo", "\"CUSTOMERS\""), true).isEmpty());
        assertTrue(PrimaryKeyCatalog.rows(
            new PrimaryKeyFilters("flex_odbc_test", "dbo", "c%"), true).isEmpty());

        assertEquals(1, ForeignKeyCatalog.rows(
            new ForeignKeyFilters(
                "FLEX_ODBC_TEST  ", "DBO  ", "CUSTOMERS  ", "flex_odbc_test", "dbo",
                "ORDERS  "),
            true).size());
        assertTrue(ForeignKeyCatalog.rows(
            new ForeignKeyFilters(
                "flex_odbc_test", "dbo", "\"CUSTOMERS\"", "flex_odbc_test", "dbo", "orders"),
            true).isEmpty());
        assertTrue(ForeignKeyCatalog.rows(
            new ForeignKeyFilters(
                "flex_odbc_test", "dbo", "customers", "flex_odbc_test", "dbo", null),
            true).isEmpty());

        assertEquals(2, StatisticsCatalog.rows(
            new StatisticsFilters("\"\"", "", "CUSTOMERS  ", 1, 0), true).size());
        assertTrue(StatisticsCatalog.rows(
            new StatisticsFilters("", "", "c%", 1, 0), true).isEmpty());
        assertTrue(StatisticsCatalog.rows(
            new StatisticsFilters("flex_odbc_test", "dbo", "customers", 1, 0), true).isEmpty());

        assertEquals(1, SpecialColumnsCatalog.rows(
            new SpecialColumnFilters("", "  \"\"  ", "CUSTOMERS  ", 1, 0, 0), true).size());
        assertEquals(1, SpecialColumnsCatalog.rows(
            new SpecialColumnFilters("", "", "\"customers\"", 1, 0, 0), true).size());
        assertTrue(SpecialColumnsCatalog.rows(
            new SpecialColumnFilters("", "", "\"CUSTOMERS\"", 1, 0, 0), true).isEmpty());

        assertEquals(1, ProceduresCatalog.rows(
            new ProceduresFilters("", "DBO  ", "USP_ORDERS  "), true).size());
        assertEquals(1, ProceduresCatalog.rows(
            new ProceduresFilters(
                "  \"\"  ", "\"dbo\"", "\"usp_orders\""),
            true).size());
        assertTrue(ProceduresCatalog.rows(
            new ProceduresFilters("", "dbo", "USP_%"), true).isEmpty());
        assertTrue(ProceduresCatalog.rows(
            new ProceduresFilters("", "dbo", "usp_customer_"), true).isEmpty());

        assertEquals(1, ProcedureColumnsCatalog.rows(
            new ProcedureColumnsFilters(
                "", "DBO  ", "USP_CUSTOMERS  ", "@return_value  "),
            true).size());
        assertEquals(1, ProcedureColumnsCatalog.rows(
            new ProcedureColumnsFilters(
                "\"\"", "\"dbo\"", "\"usp_orders\"", "\"@RETURN_VALUE\""),
            true).size());
        assertTrue(ProcedureColumnsCatalog.rows(
            new ProcedureColumnsFilters("", "dbo", "usp_customers", "@RETURN%"), true)
            .isEmpty());

        assertEquals(5, TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters("", "DBO  ", "CUSTOMERS  "), true).size());
        assertEquals(5, TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters("\"\"", "\"dbo\"", "\"orders\""), true).size());
        assertTrue(TablePrivilegesCatalog.rows(
            new TablePrivilegeFilters("", "dbo", "c%"), true).isEmpty());

        assertEquals(4, ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters("", "DBO  ", "CUSTOMERS  ", "CUSTOMER_ID  "), true)
            .size());
        assertEquals(4, ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters(
                "\"\"", "\"dbo\"", "\"customers\"", "\"active\""),
            true).size());
        assertTrue(ColumnPrivilegesCatalog.rows(
            new ColumnPrivilegeFilters("", "dbo", "customers", "%"), true).isEmpty());
    }

    @Test
    void backendResolvesScopeAndRejectsNullIdentifiersUnderTrue() {
        H2Backend backend = TestData.backend();
        try {
            long connectionId = backend.allocConnect().getConnectionId();
            assertTrue(backend.connect(connectionId, "DSN=mock").getSuccess());
            assertTrue(backend.setAttribute(
                connectionId, STATEMENT_ID, SQL_ATTR_METADATA_ID, 1L).getSuccess());

            assertEquals("HY009", backend.getTables(
                connectionId, STATEMENT_ID, null, "dbo", "customers", null, MAX_ROWS)
                .getSqlState());
            assertEquals("HY009", backend.getColumns(
                connectionId, STATEMENT_ID, "flex_odbc_test", null, "customers", null, MAX_ROWS)
                .getSqlState());
            assertEquals("HY009", backend.getPrimaryKeys(
                connectionId, STATEMENT_ID, "flex_odbc_test", "dbo", null, MAX_ROWS)
                .getSqlState());
            assertEquals("HY009", backend.getForeignKeys(
                connectionId, STATEMENT_ID,
                "flex_odbc_test", "dbo", "customers",
                "flex_odbc_test", "dbo", null, MAX_ROWS)
                .getSqlState());
            assertEquals("HY009", backend.getStatistics(
                connectionId, STATEMENT_ID, null, "", "customers", 1, 0, MAX_ROWS)
                .getSqlState());
            assertEquals("HY009", backend.getSpecialColumns(
                connectionId, STATEMENT_ID, "", null, "customers", 1, 0, 0, MAX_ROWS)
                .getSqlState());
            assertEquals("HY009", backend.getProcedures(
                connectionId, STATEMENT_ID, "", "dbo", null, MAX_ROWS).getSqlState());
            assertEquals("HY009", backend.getProcedureColumns(
                connectionId, STATEMENT_ID, "", "dbo", "usp_customers", null, MAX_ROWS)
                .getSqlState());
            assertEquals("HY009", backend.getTablePrivileges(
                connectionId, STATEMENT_ID, "", "dbo", null, MAX_ROWS).getSqlState());
            assertEquals("HY009", backend.getColumnPrivileges(
                connectionId, STATEMENT_ID, "", "dbo", "customers", null, MAX_ROWS)
                .getSqlState());

            // A statement override beats the connection value in both directions.
            assertTrue(backend.setConnectionAttribute(
                connectionId, SQL_ATTR_METADATA_ID, 1L, null).getSuccess());
            assertTrue(backend.setAttribute(
                connectionId, STATEMENT_ID, SQL_ATTR_METADATA_ID, 0L).getSuccess());
            OperationResponse success = backend.getTables(
                connectionId, STATEMENT_ID, "flex_odbc_test", "dbo", "customers", null, MAX_ROWS);
            assertTrue(success.getSuccess());
            assertEquals(1, success.getPage().getRowsCount());
            backend.freeCursor(connectionId, STATEMENT_ID);

            // Freeing the statement drops its override, so a new statement inherits.
            backend.freeStmt(connectionId, STATEMENT_ID);
            OperationResponse inherited = backend.getTables(
                connectionId, 2, null, "dbo", "customers", null, MAX_ROWS);
            assertEquals("HY009", inherited.getSqlState());
            backend.freeCursor(connectionId, 2);
            backend.freeConnect(connectionId);
        } finally {
            backend.close();
        }
    }
}
