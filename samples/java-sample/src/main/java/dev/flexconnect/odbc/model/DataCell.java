package dev.flexconnect.odbc.model;

/** One result cell: SQL NULL or its text form. */
public record DataCell(boolean isNull, String text) {
    public static final DataCell NULL = new DataCell(true, "");

    /** A non-NULL cell with the given text. */
    public static DataCell text(String value) {
        return new DataCell(false, value);
    }
}
