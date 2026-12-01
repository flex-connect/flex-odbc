package dev.flexconnect.odbc.model;

import java.util.List;

/** A bounded batch of result rows. */
public record DataPage(List<DataRow> rows, boolean hasMore) {
    public static final DataPage EMPTY = new DataPage(List.of(), false);

    public DataPage {
        rows = List.copyOf(rows);
    }
}
