package dev.flexconnect.odbc.model;

import java.util.List;

/**
 * The sample data source's foreign-key catalog. It has no catalog or schema, so
 * the four catalog/schema columns are NULL. The sample has one relationship:
 * {@code orders.customer_id} refers to {@code customers.customer_id}.
 */
public final class ForeignKeyCatalog {
    private static final int SQL_SMALLINT = 5;
    private static final int SQL_WVARCHAR = -9;

    private record SampleForeignKey(
            String pkTable,
            String pkColumn,
            String fkTable,
            String fkColumn,
            String fkName,
            String pkName) {
    }

    private static final SampleForeignKey SAMPLE = new SampleForeignKey(
        "customers", "customer_id", "orders", "customer_id",
        "FK_orders_customers", "PK_customers");

    private ForeignKeyCatalog() {
    }

    /** The fourteen reference columns of a SQLForeignKeys result set. */
    public static ResultSchema schema() {
        return new ResultSchema(List.of(
            new ColumnSpec("PKTABLE_CAT", SQL_WVARCHAR, 128, 0, true),
            new ColumnSpec("PKTABLE_SCHEM", SQL_WVARCHAR, 128, 0, true),
            new ColumnSpec("PKTABLE_NAME", SQL_WVARCHAR, 128, 0, false),
            new ColumnSpec("PKCOLUMN_NAME", SQL_WVARCHAR, 128, 0, false),
            new ColumnSpec("FKTABLE_CAT", SQL_WVARCHAR, 128, 0, true),
            new ColumnSpec("FKTABLE_SCHEM", SQL_WVARCHAR, 128, 0, true),
            new ColumnSpec("FKTABLE_NAME", SQL_WVARCHAR, 128, 0, false),
            new ColumnSpec("FKCOLUMN_NAME", SQL_WVARCHAR, 128, 0, false),
            new ColumnSpec("KEY_SEQ", SQL_SMALLINT, 5, 0, false),
            new ColumnSpec("UPDATE_RULE", SQL_SMALLINT, 5, 0, true),
            new ColumnSpec("DELETE_RULE", SQL_SMALLINT, 5, 0, true),
            new ColumnSpec("FK_NAME", SQL_WVARCHAR, 128, 0, true),
            new ColumnSpec("PK_NAME", SQL_WVARCHAR, 128, 0, true),
            new ColumnSpec("DEFERRABILITY", SQL_SMALLINT, 5, 0, true)));
    }

    /** Apply the literal filters to the sample catalog. */
    public static List<DataRow> rows(ForeignKeyFilters filters) {
        // The sample has no catalog or schema, so only a null filter matches.
        if (filters.pkCatalog() != null || filters.pkSchema() != null
                || filters.fkCatalog() != null || filters.fkSchema() != null) {
            return List.of();
        }
        return matches(filters) ? List.of(row()) : List.of();
    }

    private static boolean matches(ForeignKeyFilters filters) {
        boolean pkMatches = filters.pkTable() == null
            ? false
            : filters.pkTable().equals(SAMPLE.pkTable());
        boolean fkMatches = filters.fkTable() == null
            ? false
            : filters.fkTable().equals(SAMPLE.fkTable());
        return (filters.pkTable() == null || pkMatches)
            && (filters.fkTable() == null || fkMatches)
            && (filters.pkTable() != null || filters.fkTable() != null);
    }

    private static DataRow row() {
        return DataRow.of(
            DataCell.NULL,
            DataCell.NULL,
            DataCell.text(SAMPLE.pkTable()),
            DataCell.text(SAMPLE.pkColumn()),
            DataCell.NULL,
            DataCell.NULL,
            DataCell.text(SAMPLE.fkTable()),
            DataCell.text(SAMPLE.fkColumn()),
            DataCell.integer(1),
            DataCell.integer(1),
            DataCell.integer(1),
            DataCell.text(SAMPLE.fkName()),
            DataCell.text(SAMPLE.pkName()),
            DataCell.integer(7));
    }
}
