package dev.flexconnect.odbc.model;

import java.util.List;

/** A schema plus the full row list for one normalized query. */
public record QuerySelection(ResultSchema schema, List<DataRow> rows) {
    public QuerySelection {
        rows = List.copyOf(rows);
    }
}
