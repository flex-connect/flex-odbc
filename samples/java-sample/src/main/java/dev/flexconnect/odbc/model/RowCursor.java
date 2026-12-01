package dev.flexconnect.odbc.model;

import java.util.ArrayList;
import java.util.List;

/** One statement's ordered result rows and the index of the next page. */
public final class RowCursor {
    private final List<DataRow> rows;
    private int next;

    public RowCursor(List<DataRow> rows) {
        this.rows = rows;
    }

    public DataPage takePage(int maxRows) {
        int size = PagePolicy.pageSize(maxRows);
        int end = Math.min(next + size, rows.size());
        List<DataRow> pageRows = new ArrayList<>();
        for (int index = next; index < end; index++) {
            pageRows.add(rows.get(index));
        }
        next = end;
        return new DataPage(pageRows, next < rows.size());
    }
}
