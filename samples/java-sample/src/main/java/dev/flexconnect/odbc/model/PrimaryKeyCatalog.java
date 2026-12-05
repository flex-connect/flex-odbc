package dev.flexconnect.odbc.model;

import java.util.List;

/**
 * The sample data source's primary-key catalog. It has no catalog or schema, so
 * {@code TABLE_CAT} and {@code TABLE_SCHEM} are NULL; the
 * {@code customers.customer_id} and {@code orders.order_id} keys are sequence 1.
 */
public final class PrimaryKeyCatalog {
    private static final int SQL_SMALLINT = 5;
    private static final int SQL_WVARCHAR = -9;

    private record SamplePrimaryKey(String table, String column, String pkName) {
    }

    private static final List<SamplePrimaryKey> SAMPLE_PRIMARY_KEYS = List.of(
        new SamplePrimaryKey("customers", "customer_id", "PK_customers"),
        new SamplePrimaryKey("orders", "order_id", "PK_orders"));

    private PrimaryKeyCatalog() {
    }

    /** The six reference columns of a SQLPrimaryKeys result set. */
    public static ResultSchema schema() {
        return new ResultSchema(List.of(
            new ColumnSpec("TABLE_CAT", SQL_WVARCHAR, 128, 0, true),
            new ColumnSpec("TABLE_SCHEM", SQL_WVARCHAR, 128, 0, true),
            new ColumnSpec("TABLE_NAME", SQL_WVARCHAR, 128, 0, false),
            new ColumnSpec("COLUMN_NAME", SQL_WVARCHAR, 128, 0, false),
            new ColumnSpec("KEY_SEQ", SQL_SMALLINT, 5, 0, false),
            new ColumnSpec("PK_NAME", SQL_WVARCHAR, 128, 0, true)));
    }

    /** Apply the literal filters to the sample catalog. */
    public static List<DataRow> rows(PrimaryKeyFilters filters) {
        // The sample has no catalog or schema, so only a null filter matches.
        if (filters.catalog() != null || filters.schema() != null) {
            return List.of();
        }
        return SAMPLE_PRIMARY_KEYS.stream()
            .filter(key -> key.table().equals(filters.table()))
            .map(PrimaryKeyCatalog::row)
            .toList();
    }

    private static DataRow row(SamplePrimaryKey key) {
        return DataRow.of(
            DataCell.NULL,
            DataCell.NULL,
            DataCell.text(key.table()),
            DataCell.text(key.column()),
            DataCell.integer(1),
            DataCell.text(key.pkName()));
    }
}
