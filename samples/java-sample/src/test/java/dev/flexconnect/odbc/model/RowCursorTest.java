package dev.flexconnect.odbc.model;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.atomic.AtomicInteger;
import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

/** Provider-backed cursor paging and release behavior. */
class RowCursorTest {
    private static final class CountingProvider implements PageProvider {
        private final List<DataRow> rows;
        private final AtomicInteger pageRequests = new AtomicInteger();
        private final AtomicInteger releases = new AtomicInteger();

        CountingProvider(List<DataRow> rows) {
            this.rows = rows;
        }

        @Override
        public int rowCount() {
            return rows.size();
        }

        @Override
        public DataPage fetchPage(long start, int size, CancelToken cancel) {
            pageRequests.incrementAndGet();
            int from = (int) Math.min(start, rows.size());
            int to = Math.min(from + size, rows.size());
            List<DataRow> page = new ArrayList<>();
            for (int index = from; index < to; index++) {
                if (cancel.isCancelled()) {
                    return null;
                }
                page.add(rows.get(index));
            }
            if (cancel.isCancelled()) {
                return null;
            }
            return new DataPage(page, to < rows.size());
        }

        @Override
        public void close() {
            releases.incrementAndGet();
        }
    }

    private static List<DataRow> sixRows() {
        List<DataRow> rows = new ArrayList<>();
        for (int number = 1; number <= 6; number++) {
            rows.add(DataRow.of(DataCell.integer(number)));
        }
        return rows;
    }

    @Test
    void cursorPagesWithAtMostOnePageBuffered() {
        CountingProvider provider = new CountingProvider(sixRows());
        RowCursor cursor = new RowCursor(provider);
        List<List<DataRow>> pages = new ArrayList<>();
        while (true) {
            DataPage page = cursor.tryTakePage(0, CancelToken.never());
            assertTrue(cursor.bufferedRows() <= PagePolicy.PAGE_ROWS);
            pages.add(page.rows());
            if (!page.hasMore()) {
                break;
            }
        }
        List<DataRow> expected = sixRows();
        assertEquals(
            List.of(
                expected.subList(0, 2),
                expected.subList(2, 4),
                expected.subList(4, 6)),
            pages);
        assertEquals(3, provider.pageRequests.get());
    }

    @Test
    void cursorReleasesTheProviderOnExhaustionAndRelease() {
        CountingProvider provider = new CountingProvider(sixRows());
        RowCursor cursor = new RowCursor(provider);
        while (true) {
            DataPage page = cursor.tryTakePage(0, CancelToken.never());
            if (!page.hasMore()) {
                break;
            }
        }
        assertEquals(1, provider.releases.get());
        cursor.close();
        assertEquals(1, provider.releases.get());

        CountingProvider secondProvider = new CountingProvider(sixRows());
        RowCursor second = new RowCursor(secondProvider);
        second.tryTakePage(0, CancelToken.never());
        second.close();
        assertEquals(1, secondProvider.releases.get());
        second.close();
        assertEquals(1, secondProvider.releases.get());
    }
}
