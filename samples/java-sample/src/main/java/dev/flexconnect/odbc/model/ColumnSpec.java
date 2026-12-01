package dev.flexconnect.odbc.model;

/** One column of a result descriptor. */
public record ColumnSpec(
        String name,
        int typeCode,
        long columnSize,
        int decimalDigits,
        boolean nullable) {
}
