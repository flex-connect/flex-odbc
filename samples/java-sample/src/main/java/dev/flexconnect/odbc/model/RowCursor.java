package dev.flexconnect.odbc.model;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.IntPredicate;

/** One statement's provider-backed result cursor. */
public final class RowCursor implements AutoCloseable {
    /** Returns one row's encoded protobuf length for its bookmark. */
    @FunctionalInterface
    public interface RowSizer {
        int rowLength(DataRow row, long bookmark);
    }

    private final PageProvider provider;
    /** Rows a positioned update replaced; the snapshot keeps the override. */
    private final Map<Long, DataRow> overrides = new HashMap<>();
    /** Rows a positioned delete tombstoned; the insensitive snapshot keeps
     * the row so a later fetch still serves it. */
    private final Set<Long> deleted = new HashSet<>();
    private DataPage buffered = DataPage.EMPTY;
    private long next;
    private long rowLimit;
    private final int total;
    private boolean released;
    private boolean staticMode;
    private boolean exhausted;

    public RowCursor(PageProvider provider) {
        this.provider = provider;
        this.total = provider.rowCount();
    }

    /** The number of rows currently buffered by the cursor (at most one page). */
    public int bufferedRows() {
        return buffered.rows().size();
    }

    public DataPage takePage(int maxRows) {
        return takePage(maxRows, 0, null);
    }

    /** {@link #takePage} bounded by encoded Page bytes. */
    public DataPage takePage(int maxRows, int maxBytes, RowSizer rowSizer) {
        return tryTakePage(maxRows, CancelToken.never(), maxBytes, rowSizer);
    }

    /**
     * Take the next page unless the token trips while it is assembled. The
     * cursor's position is unchanged when the token trips, and the return is
     * null so the caller can report HY008.
     */
    public DataPage tryTakePage(int maxRows, CancelToken cancel) {
        return tryTakePage(maxRows, cancel, 0, null);
    }

    /**
     * {@link #tryTakePage(int, CancelToken)} that also stops at the encoded
     * Page byte bound; {@code maxBytes = 0} disables the byte stop.
     */
    public DataPage tryTakePage(
            int maxRows, CancelToken cancel, int maxBytes, RowSizer rowSizer) {
        if (released || exhausted) {
            return DataPage.EMPTY;
        }
        int size = PagePolicy.pageSize(maxRows);
        if (rowLimit > 0) {
            if (next >= rowLimit) {
                exhausted = true;
                if (!staticMode) {
                    close();
                }
                return DataPage.EMPTY;
            }
            size = (int) Math.min(size, rowLimit - next);
        }
        long start = next;
        DataPage page = provider.fetchPage(start, size, cancel, maxBytes, rowSizer);
        if (page == null) {
            return null;
        }
        int totalRows = page.rows().size();
        int kept = trimRows(
            page.rows(),
            maxBytes,
            page.firstRow(),
            page.rowCount(),
            rowSizer,
            count -> (count < totalRows || page.hasMore())
                && (rowLimit == 0 || start + count < rowLimit));
        List<DataRow> rows = kept == totalRows
            ? page.rows()
            : new ArrayList<>(page.rows().subList(0, kept));
        next = start + kept;
        boolean hasMore = (kept < totalRows || page.hasMore())
            && (rowLimit == 0 || next < rowLimit);
        DataPage result = new DataPage(rows, hasMore);
        buffered = result;
        if (!hasMore) {
            exhausted = true;
            if (!staticMode) {
                close();
            }
        }
        return result;
    }

    /**
     * Take the page starting at a 1-based absolute row (0 = the initial page).
     * {@code rowCount} is the snapshot's total. An empty page echoes the
     * requested start, and {@code hasMore} is set only when rows remain after
     * this page. The return is null and the cursor is unchanged when the
     * token trips.
     */
    public DataPage takeStaticPage(int maxRows, long startRow, long rowCount) {
        return takeStaticPage(maxRows, startRow, rowCount, 0, null);
    }

    /** {@link #takeStaticPage} bounded by encoded Page bytes. */
    public DataPage takeStaticPage(
            int maxRows, long startRow, long rowCount, int maxBytes, RowSizer rowSizer) {
        return tryTakeStaticPage(
            maxRows, startRow, rowCount, CancelToken.never(), maxBytes, rowSizer);
    }

    /** {@link #takeStaticPage} that stops and returns null when cancelled. */
    public DataPage tryTakeStaticPage(
            int maxRows, long startRow, long rowCount, CancelToken cancel) {
        return tryTakeStaticPage(maxRows, startRow, rowCount, cancel, 0, null);
    }

    /** {@link #tryTakeStaticPage(int, long, long, CancelToken)} with a byte bound. */
    public DataPage tryTakeStaticPage(
            int maxRows,
            long startRow,
            long rowCount,
            CancelToken cancel,
            int maxBytes,
            RowSizer rowSizer) {
        staticMode = true;
        if (released) {
            return new DataPage(
                List.of(), false, startRow > 0 ? startRow : 0, rowCount);
        }
        int size = PagePolicy.pageSize(maxRows);
        long start = startRow == 0 ? next : startRow - 1;
        if (rowLimit > 0) {
            if (start >= rowLimit) {
                return new DataPage(
                    List.of(), false, startRow > 0 ? startRow : 0, rowCount);
            }
            size = (int) Math.min(size, rowLimit - start);
        }
        DataPage page = provider.fetchPage(start, size, cancel, maxBytes, rowSizer);
        if (page == null) {
            return null;
        }
        long firstRow = startRow > 0
            ? startRow
            : page.rows().isEmpty() ? 0 : start + 1;
        int kept = trimRows(
            page.rows(),
            maxBytes,
            firstRow,
            rowCount,
            rowSizer,
            count -> count > 0 && firstRow + count - 1 < rowCount);
        List<DataRow> rows = kept == page.rows().size()
            ? page.rows()
            : new ArrayList<>(page.rows().subList(0, kept));
        next = start + kept;
        boolean hasMore = kept > 0
            && firstRow + kept - 1 < rowCount;
        DataPage result = new DataPage(rows, hasMore, firstRow, rowCount);
        buffered = result;
        return result;
    }

    private static int trimRows(
            List<DataRow> rows,
            int maxBytes,
            long firstRow,
            long rowCount,
            RowSizer rowSizer,
            IntPredicate hasMoreForCount) {
        if (maxBytes <= 0) {
            return rows.size();
        }
        if (rowSizer == null) {
            throw new IllegalArgumentException(
                "rowSizer is required when maxBytes is set");
        }
        if (rows.isEmpty()) {
            return rows.size();
        }
        int kept = 0;
        int rowBytes = 0;
        int framing = (firstRow != 0 ? 1 + PagePolicy.varintLength(firstRow) : 0)
            + (rowCount != 0 ? 1 + PagePolicy.varintLength(rowCount) : 0);
        for (int index = 0; index < rows.size(); index++) {
            long bookmark = firstRow > 0 ? firstRow + index : 0;
            int field = PagePolicy.rowFieldLength(
                rowSizer.rowLength(rows.get(index), bookmark));
            int candidate = kept + 1;
            int length = rowBytes + field + framing
                + (hasMoreForCount.test(candidate) ? 2 : 0);
            if (length > maxBytes && kept > 0) {
                break;
            }
            rowBytes += field;
            kept = candidate;
        }
        return kept;
    }

    /**
     * Take a catalog snapshot's initial page, reporting its total and first
     * row so a static catalog cursor can page by absolute row.
     */
    public DataPage takeCatalogPage(int maxRows) {
        return takeCatalogPage(maxRows, 0, null);
    }

    /** {@link #takeCatalogPage} bounded by encoded Page bytes. */
    public DataPage takeCatalogPage(int maxRows, int maxBytes, RowSizer rowSizer) {
        return tryTakeCatalogPage(maxRows, CancelToken.never(), maxBytes, rowSizer);
    }

    /**
     * Take a catalog snapshot's initial page, observing {@code cancel}; null
     * means the page was not built and the cursor did not advance.
     */
    public DataPage tryTakeCatalogPage(int maxRows, CancelToken cancel) {
        return tryTakeCatalogPage(maxRows, cancel, 0, null);
    }

    /** {@link #tryTakeCatalogPage(int, CancelToken)} with a byte bound. */
    public DataPage tryTakeCatalogPage(
            int maxRows, CancelToken cancel, int maxBytes, RowSizer rowSizer) {
        return tryTakeStaticPage(maxRows, 0, rowCount(), cancel, maxBytes, rowSizer);
    }

    /** Whether the cursor serves a static snapshot. */
    public boolean isStatic() {
        return staticMode;
    }

    /** Truncate the retained snapshot to a SQL_ATTR_MAX_ROWS limit. */
    public void truncate(long rowLimit) {
        if (rowLimit > 0 && (total < 0 || rowLimit <= total)) {
            this.rowLimit = rowLimit;
            deleted.removeIf(rowNumber -> rowNumber > rowLimit);
            overrides.keySet().removeIf(rowNumber -> rowNumber > rowLimit);
        }
    }

    /** The snapshot row at a 1-based absolute row number, or null. */
    public DataRow row(long rowNumber) {
        if (rowNumber < 1 || rowNumber > rowCount()) {
            return null;
        }
        DataRow overridden = overrides.get(rowNumber);
        if (overridden != null) {
            return overridden;
        }
        return provider.row(rowNumber);
    }

    /** Replace one cell of a 1-based absolute row. */
    public boolean setCell(long rowNumber, int column, DataCell cell) {
        DataRow row = row(rowNumber);
        if (row == null || column < 0 || column >= row.cells().size()) {
            return false;
        }
        List<DataCell> cells = new ArrayList<>(row.cells());
        cells.set(column, cell);
        overrides.put(rowNumber, new DataRow(cells));
        return true;
    }

    /** Tombstone a 1-based absolute row. */
    public void markDeleted(long rowNumber) {
        if (rowNumber >= 1 && rowNumber <= rowCount()) {
            deleted.add(rowNumber);
        }
    }

    /** Whether a 1-based absolute row was tombstoned. */
    public boolean isDeleted(long rowNumber) {
        return rowNumber >= 1
            && rowNumber <= rowCount()
            && deleted.contains(rowNumber);
    }

    /** The snapshot's total row count. */
    public int rowCount() {
        int count = total < 0 ? 0 : total;
        if (rowLimit > 0 && count > rowLimit) {
            count = (int) rowLimit;
        }
        return count;
    }

    /** Release the provider exactly once. */
    @Override
    public void close() {
        if (released) {
            return;
        }
        released = true;
        buffered = DataPage.EMPTY;
        provider.close();
    }
}
