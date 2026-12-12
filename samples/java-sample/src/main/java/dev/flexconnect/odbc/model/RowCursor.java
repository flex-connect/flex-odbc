package dev.flexconnect.odbc.model;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/** One statement's ordered result rows and the index of the next page. */
public final class RowCursor {
    private List<DataRow> rows;
    /** Rows a positioned delete tombstoned; the insensitive snapshot keeps
     * the row so a later fetch still serves it. */
    private final Set<Integer> deleted = new HashSet<>();
    private int next;

    public RowCursor(List<DataRow> rows) {
        this.rows = new ArrayList<>(rows);
    }

    /** The snapshot row at a 1-based absolute row number, or null. */
    public DataRow row(long rowNumber) {
        if (rowNumber < 1 || rowNumber > rows.size()) {
            return null;
        }
        return rows.get((int) (rowNumber - 1));
    }

    /** Replace one cell of a 1-based absolute row. */
    public boolean setCell(long rowNumber, int column, DataCell cell) {
        DataRow row = row(rowNumber);
        if (row == null || column < 0 || column >= row.cells().size()) {
            return false;
        }
        List<DataCell> cells = new ArrayList<>(row.cells());
        cells.set(column, cell);
        rows.set((int) (rowNumber - 1), new DataRow(cells));
        return true;
    }

    /** Tombstone a 1-based absolute row. */
    public void markDeleted(long rowNumber) {
        if (rowNumber >= 1 && rowNumber <= rows.size()) {
            deleted.add((int) (rowNumber - 1));
        }
    }

    /** Whether a 1-based absolute row was tombstoned. */
    public boolean isDeleted(long rowNumber) {
        return rowNumber >= 1
            && rowNumber <= rows.size()
            && deleted.contains((int) (rowNumber - 1));
    }

    public DataPage takePage(int maxRows) {
        return tryTakePage(maxRows, CancelToken.never());
    }

    /**
     * Take the next page unless the token trips while it is assembled. The
     * cursor's position is unchanged when the token trips, and the return is
     * null so the caller can report HY008.
     */
    public DataPage tryTakePage(int maxRows, CancelToken cancel) {
        int size = PagePolicy.pageSize(maxRows);
        int end = Math.min(next + size, rows.size());
        List<DataRow> pageRows = new ArrayList<>();
        for (int index = next; index < end; index++) {
            if (cancel.isCancelled()) {
                return null;
            }
            pageRows.add(rows.get(index));
        }
        if (cancel.isCancelled()) {
            return null;
        }
        next = end;
        return new DataPage(pageRows, next < rows.size());
    }

    /**
     * Take the page starting at a 1-based absolute row (0 = the initial page).
     * {@code rowCount} is the snapshot's total. An empty page echoes the
     * requested start, and {@code hasMore} is set only when rows remain after
     * this page. The return is null and the cursor is unchanged when the
     * token trips.
     */
    public DataPage takeStaticPage(int maxRows, long startRow, long rowCount) {
        return tryTakeStaticPage(maxRows, startRow, rowCount, CancelToken.never());
    }

    /** {@link #takeStaticPage} that stops and returns null when cancelled. */
    public DataPage tryTakeStaticPage(
            int maxRows, long startRow, long rowCount, CancelToken cancel) {
        int size = PagePolicy.pageSize(maxRows);
        int start = startRow == 0 ? next : (int) Math.min(startRow - 1, Integer.MAX_VALUE);
        int end = Math.min(start + size, rows.size());
        List<DataRow> pageRows = new ArrayList<>();
        for (int index = start; index < end; index++) {
            if (cancel.isCancelled()) {
                return null;
            }
            pageRows.add(rows.get(index));
        }
        if (cancel.isCancelled()) {
            return null;
        }
        next = end;
        long firstRow = startRow > 0 ? startRow : pageRows.isEmpty() ? 0 : start + 1L;
        boolean hasMore = !pageRows.isEmpty()
            && firstRow + pageRows.size() - 1 < rowCount;
        return new DataPage(pageRows, hasMore, firstRow, rowCount);
    }

    /**
     * Take a catalog snapshot's initial page, reporting its total and first
     * row so a static catalog cursor can page by absolute row.
     */
    public DataPage takeCatalogPage(int maxRows) {
        return tryTakeCatalogPage(maxRows, CancelToken.never());
    }

    /**
     * Take a catalog snapshot's initial page, observing {@code cancel}; null
     * means the page was not built and the cursor did not advance.
     */
    public DataPage tryTakeCatalogPage(int maxRows, CancelToken cancel) {
        return tryTakeStaticPage(maxRows, 0, rowCount(), cancel);
    }

    /** Truncate the retained snapshot to a SQL_ATTR_MAX_ROWS limit. */
    public void truncate(long rowLimit) {
        if (rowLimit > 0 && rowLimit < rows.size()) {
            rows = new ArrayList<>(rows.subList(0, (int) rowLimit));
            deleted.removeIf(index -> index >= rows.size());
        }
    }

    /** The snapshot's total row count. */
    public int rowCount() {
        return rows.size();
    }
}
