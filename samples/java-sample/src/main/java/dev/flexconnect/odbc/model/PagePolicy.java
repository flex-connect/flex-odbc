package dev.flexconnect.odbc.model;

/** Rows per page unless the caller asks for a smaller non-zero page. */
public final class PagePolicy {
    public static final int PAGE_ROWS = 2;

    private PagePolicy() {
    }

    public static int pageSize(int maxRows) {
        if (maxRows > 0 && maxRows < PAGE_ROWS) {
            return maxRows;
        }
        return PAGE_ROWS;
    }

    /** Protobuf varint length of a non-negative value. */
    public static int varintLength(long value) {
        int length = 1;
        while ((value & ~0x7FL) != 0) {
            value >>>= 7;
            length++;
        }
        return length;
    }

    /** Encoded length of one repeated Row field in a Page. */
    public static int rowFieldLength(int rowBytes) {
        return 1 + varintLength(rowBytes) + rowBytes;
    }
}
