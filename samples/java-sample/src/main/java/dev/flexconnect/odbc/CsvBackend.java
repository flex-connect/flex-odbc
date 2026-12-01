package dev.flexconnect.odbc;

import com.google.protobuf.ByteString;
import dev.flexconnect.odbc.proto.Cell;
import dev.flexconnect.odbc.proto.Column;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.proto.Page;
import dev.flexconnect.odbc.proto.Result;
import dev.flexconnect.odbc.proto.Row;
import java.io.IOException;
import java.math.BigDecimal;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TreeMap;

/** A backend that answers the fixture queries from the source CSVs. */
public final class CsvBackend implements SidecarBackend {
    private static final int SQL_ATTR_ODBC_VERSION = 200;
    private static final int PAGE_ROWS = 2;
    private static final String SAMPLE_DATA_ENV = "FLEX_ODBC_SAMPLE_DATA";

    private final List<Customer> customers;
    private final List<Order> orders;
    private final Map<Long, Boolean> connections = new HashMap<>();
    private final Map<Key, Cursor> cursors = new HashMap<>();
    private long nextConnectionId = 1;

    private CsvBackend(List<Customer> customers, List<Order> orders) {
        this.customers = customers;
        this.orders = orders;
    }

    /** Load from {@code FLEX_ODBC_SAMPLE_DATA} at startup. */
    public static CsvBackend loadFromEnvironment() {
        String directory = System.getenv(SAMPLE_DATA_ENV);
        if (directory == null || directory.isBlank()) {
            throw new IllegalStateException(SAMPLE_DATA_ENV + " is not set");
        }
        return load(Path.of(directory));
    }

    /** Load from an explicit directory (also used by unit tests). */
    public static CsvBackend load(Path directory) {
        return new CsvBackend(loadCustomers(directory), loadOrders(directory));
    }

    @Override
    public OperationResponse allocEnv() {
        return SidecarServer.success(0);
    }

    @Override
    public OperationResponse freeEnv() {
        connections.clear();
        cursors.clear();
        return SidecarServer.success(0);
    }

    @Override
    public OperationResponse setEnvAttr(int attribute, long value) {
        if (attribute != SQL_ATTR_ODBC_VERSION) {
            return SidecarServer.failure("HY092", "unsupported environment attribute");
        }
        if (value != 2 && value != 3) {
            return SidecarServer.failure("HY024", "invalid SQL_ATTR_ODBC_VERSION value");
        }
        return SidecarServer.success(0);
    }

    @Override
    public OperationResponse allocConnect() {
        long connectionId = nextConnectionId;
        nextConnectionId++;
        connections.put(connectionId, Boolean.FALSE);
        return SidecarServer.success(connectionId);
    }

    @Override
    public OperationResponse connect(long connectionId, String connectionString) {
        if (!connections.containsKey(connectionId)) {
            return SidecarServer.failure("HY000", "unknown connection id");
        }
        if (connectionString == null || connectionString.isBlank()) {
            return SidecarServer.failure("08001", "the connection string is empty");
        }
        if (connectionString.contains("FAIL")) {
            return SidecarServer.failure(
                "28000",
                "the CSV backend rejects connection strings containing FAIL");
        }
        connections.put(connectionId, Boolean.TRUE);
        return SidecarServer.success(connectionId);
    }

    @Override
    public OperationResponse disconnect(long connectionId) {
        if (Boolean.TRUE.equals(connections.get(connectionId))) {
            connections.put(connectionId, Boolean.FALSE);
            dropCursors(connectionId);
            return SidecarServer.success(connectionId);
        }
        return SidecarServer.failure("08003", "connection not open");
    }

    @Override
    public OperationResponse freeConnect(long connectionId) {
        connections.remove(connectionId);
        dropCursors(connectionId);
        return SidecarServer.success(connectionId);
    }

    @Override
    public OperationResponse freeStmt(long connectionId, long statementId) {
        cursors.remove(new Key(connectionId, statementId));
        return SidecarServer.success(connectionId);
    }

    @Override
    public OperationResponse execDirect(
        long connectionId, long statementId, String query, int maxRows) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return SidecarServer.failure("08003", "connection not open");
        }
        Selection selected = select(normalize(query));
        if (selected == null) {
            return SidecarServer.failure("HY000", "unknown query");
        }
        Cursor cursor = new Cursor(selected.rows());
        Page page = cursor.takePage(maxRows);
        cursors.put(new Key(connectionId, statementId), cursor);
        return SidecarServer.success(connectionId, selected.result(), page);
    }

    @Override
    public OperationResponse fetch(long connectionId, long statementId, int maxRows) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return SidecarServer.failure("08003", "connection not open");
        }
        Cursor cursor = cursors.get(new Key(connectionId, statementId));
        Page page = cursor == null ? Page.getDefaultInstance() : cursor.takePage(maxRows);
        return SidecarServer.successWithPage(connectionId, page);
    }

    private void dropCursors(long connectionId) {
        cursors.keySet().removeIf(key -> key.connection == connectionId);
    }

    private Selection select(String query) {
        switch (query) {
            case "":
            case "select 1":
                return new Selection(Result.getDefaultInstance(), List.of());
            case "select customer_id from customers order by customer_id":
                return new Selection(customerIdResult(), customerIdRows());
            case "select name from customers order by customer_id":
                return new Selection(nameResult(), nameRows());
            case "select customer_id, name from customers order by customer_id":
                return new Selection(customerIdNameResult(), customerIdNameRows());
            case "select cast(null as int) as nullable_value":
                return new Selection(
                    nullableResult(),
                    List.of(Row.newBuilder()
                        .addCells(Cell.newBuilder().setNull(true))
                        .build()));
            case "select customer_id from customers where 1 = 0":
                return new Selection(customerIdResult(), List.of());
            case "select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id":
                return new Selection(customerTypesResult(), customerTypeRows());
            case "select order_id, customer_id, revenue, order_ts, discount_rate, quantity, paid from orders order by order_id":
                return new Selection(orderTypesResult(), orderTypeRows());
            case "select c.country, sum(o.revenue) as revenue from customers c join orders o on c.customer_id = o.customer_id group by c.country order by c.country":
                return new Selection(countryRevenueResult(), countryRevenueRows());
            default:
                return null;
        }
    }

    private List<Customer> sortedCustomers() {
        List<Customer> sorted = new ArrayList<>(customers);
        sorted.sort(Comparator.comparingLong(customer -> customer.customerId));
        return sorted;
    }

    private List<Row> customerIdRows() {
        List<Row> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            rows.add(textRow(Long.toString(customer.customerId)));
        }
        return rows;
    }

    private List<Row> nameRows() {
        List<Row> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            rows.add(textRow(customer.name));
        }
        return rows;
    }

    private List<Row> customerIdNameRows() {
        List<Row> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            rows.add(textRow(Long.toString(customer.customerId), customer.name));
        }
        return rows;
    }

    private List<Row> customerTypeRows() {
        List<Row> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            rows.add(textRow(
                Long.toString(customer.customerId),
                customer.name,
                customer.country,
                customer.createdAt,
                String.format(Locale.ROOT, "%.2f", customer.creditLimit),
                customer.active ? "true" : "false",
                formatFloat(customer.rating)));
        }
        return rows;
    }

    private List<Row> orderTypeRows() {
        List<Order> sorted = new ArrayList<>(orders);
        sorted.sort(Comparator.comparingLong(order -> order.orderId));
        List<Row> rows = new ArrayList<>();
        for (Order order : sorted) {
            rows.add(textRow(
                Long.toString(order.orderId),
                Long.toString(order.customerId),
                formatMoneyCents(order.revenueCents),
                order.orderTs,
                formatFloat(order.discountRate),
                Long.toString(order.quantity),
                order.paid ? "true" : "false"));
        }
        return rows;
    }

    private List<Row> countryRevenueRows() {
        Map<String, Long> totals = new TreeMap<>();
        for (Order order : orders) {
            Customer customer = customers.stream()
                .filter(candidate -> candidate.customerId == order.customerId)
                .findFirst()
                .orElse(null);
            if (customer == null) {
                continue;
            }
            totals.merge(customer.country, order.revenueCents, (left, right) ->
                Math.addExact(left, right));
        }
        List<Row> rows = new ArrayList<>();
        for (Map.Entry<String, Long> entry : totals.entrySet()) {
            rows.add(textRow(entry.getKey(), formatMoneyCents(entry.getValue())));
        }
        return rows;
    }

    private static String normalize(String query) {
        String[] parts = query.trim().split("\\s+");
        List<String> words = new ArrayList<>();
        for (String part : parts) {
            if (!part.isEmpty()) {
                words.add(part);
            }
        }
        return String.join(" ", words).toLowerCase(Locale.ROOT);
    }

    private static Row textRow(String... values) {
        Row.Builder row = Row.newBuilder();
        for (String value : values) {
            byte[] bytes = value.getBytes(StandardCharsets.UTF_8);
            row.addCells(Cell.newBuilder()
                .setNull(false)
                .setIndicator(bytes.length)
                .setValue(ByteString.copyFrom(bytes)));
        }
        return row.build();
    }

    private static Column column(
        String name, int typeCode, long columnSize, int decimalDigits, boolean nullable) {
        return Column.newBuilder()
            .setName(name)
            .setTypeCode(typeCode)
            .setColumnSize(columnSize)
            .setDecimalDigits(decimalDigits)
            .setNullable(nullable)
            .build();
    }

    private static Result result(Column... columns) {
        return Result.newBuilder().addAllColumns(Arrays.asList(columns)).build();
    }

    private static Result customerIdResult() {
        return result(column("customer_id", 4, 10, 0, false));
    }

    private static Result nameResult() {
        return result(column("name", -9, 64, 0, false));
    }

    private static Result customerIdNameResult() {
        return result(
            column("customer_id", 4, 10, 0, false),
            column("name", -9, 64, 0, false));
    }

    private static Result nullableResult() {
        return result(column("nullable_value", 4, 10, 0, true));
    }

    private static Result customerTypesResult() {
        return result(
            column("customer_id", 4, 10, 0, false),
            column("name", -9, 64, 0, false),
            column("country", 12, 2, 0, false),
            column("created_at", 93, 23, 3, false),
            column("credit_limit", 3, 10, 2, false),
            column("active", -7, 1, 0, false),
            column("rating", 8, 53, 0, false));
    }

    private static Result orderTypesResult() {
        return result(
            column("order_id", 4, 10, 0, false),
            column("customer_id", 4, 10, 0, false),
            column("revenue", 3, 10, 2, false),
            column("order_ts", 93, 23, 3, false),
            column("discount_rate", 8, 53, 0, false),
            column("quantity", 4, 10, 0, false),
            column("paid", -7, 1, 0, false));
    }

    private static Result countryRevenueResult() {
        return result(
            column("country", 12, 2, 0, false),
            column("revenue", 3, 10, 2, false));
    }

    private static List<Customer> loadCustomers(Path directory) {
        String file = "customers.csv";
        Path path = directory.resolve(file);
        List<CsvRow> rows = readCsv(
            directory,
            file,
            new String[] {
                "customer_id",
                "name",
                "country",
                "created_at",
                "credit_limit",
                "active",
                "rating",
            });
        List<Customer> customers = new ArrayList<>();
        for (CsvRow row : rows) {
            try {
                customers.add(new Customer(
                    Long.parseLong(row.fields[0]),
                    row.fields[1],
                    row.fields[2],
                    parseTimestamp(row.fields[3]),
                    parseF64(row.fields[4]),
                    parseBool(row.fields[5]),
                    parseF64(row.fields[6])));
            } catch (RuntimeException ex) {
                throw new IllegalArgumentException(
                    path + ":" + row.line + ": " + ex.getMessage(), ex);
            }
        }
        return customers;
    }

    private static List<Order> loadOrders(Path directory) {
        String file = "orders.csv";
        Path path = directory.resolve(file);
        List<CsvRow> rows = readCsv(
            directory,
            file,
            new String[] {
                "order_id",
                "customer_id",
                "revenue",
                "order_ts",
                "discount_rate",
                "quantity",
                "paid",
            });
        List<Order> orders = new ArrayList<>();
        for (CsvRow row : rows) {
            try {
                orders.add(new Order(
                    Long.parseLong(row.fields[0]),
                    Long.parseLong(row.fields[1]),
                    parseMoneyCents(row.fields[2]),
                    parseTimestamp(row.fields[3]),
                    parseF64(row.fields[4]),
                    Long.parseLong(row.fields[5]),
                    parseBool(row.fields[6])));
            } catch (RuntimeException ex) {
                throw new IllegalArgumentException(
                    path + ":" + row.line + ": " + ex.getMessage(), ex);
            }
        }
        return orders;
    }

    private static List<CsvRow> readCsv(Path directory, String file, String[] expectedHeader) {
        Path path = directory.resolve(file);
        List<String> lines;
        try {
            lines = Files.readAllLines(path);
        } catch (IOException ex) {
            throw new IllegalStateException(path + ": " + ex.getMessage(), ex);
        }
        List<CsvRow> rows = new ArrayList<>();
        boolean headerSeen = false;
        for (int index = 0; index < lines.size(); index++) {
            int lineNumber = index + 1;
            String line = lines.get(index).trim();
            if (line.isEmpty() || line.startsWith("#")) {
                continue;
            }
            String[] fields = line.split(",", -1);
            for (int field = 0; field < fields.length; field++) {
                fields[field] = fields[field].trim();
            }
            if (!headerSeen) {
                if (!Arrays.equals(fields, expectedHeader)) {
                    throw new IllegalStateException(
                        path + ":" + lineNumber + ": unexpected header " + Arrays.toString(fields));
                }
                headerSeen = true;
                continue;
            }
            if (fields.length != expectedHeader.length) {
                throw new IllegalStateException(
                    path + ":" + lineNumber + ": expected " + expectedHeader.length
                        + " fields, got " + fields.length);
            }
            rows.add(new CsvRow(lineNumber, fields));
        }
        if (!headerSeen) {
            throw new IllegalStateException(path + ": missing header");
        }
        return rows;
    }

    private static double parseF64(String value) {
        double parsed = Double.parseDouble(value);
        if (!Double.isFinite(parsed)) {
            throw new IllegalArgumentException("invalid number " + value);
        }
        return parsed;
    }

    private static boolean parseBool(String value) {
        switch (value.toLowerCase(Locale.ROOT)) {
            case "true":
            case "1":
                return true;
            case "false":
            case "0":
                return false;
            default:
                throw new IllegalArgumentException("invalid boolean " + value);
        }
    }

    private static String parseTimestamp(String value) {
        String text = value.trim();
        boolean validShape = text.length() == 20
            && text.charAt(4) == '-'
            && text.charAt(7) == '-'
            && text.charAt(10) == 'T'
            && text.charAt(13) == ':'
            && text.charAt(16) == ':'
            && text.charAt(19) == 'Z'
            && isDigits(text, 0, 4)
            && isDigits(text, 5, 2)
            && isDigits(text, 8, 2)
            && isDigits(text, 11, 2)
            && isDigits(text, 14, 2)
            && isDigits(text, 17, 2);
        boolean validRanges = false;
        if (validShape) {
            int year = number(text, 0, 4);
            int month = number(text, 5, 2);
            int day = number(text, 8, 2);
            int hour = number(text, 11, 2);
            int minute = number(text, 14, 2);
            int second = number(text, 17, 2);
            boolean validDate = day >= 1 && day <= daysInMonth(year, month);
            validRanges = validDate
                && hour <= 23
                && minute <= 59
                && second <= 59;
        }
        if (!validShape || !validRanges) {
            throw new IllegalArgumentException(
                "invalid timestamp " + value + "; expected YYYY-MM-DDTHH:MM:SSZ");
        }
        return text;
    }

    private static boolean isDigits(String value, int start, int length) {
        for (int index = start; index < start + length; index++) {
            if (!Character.isDigit(value.charAt(index))) {
                return false;
            }
        }
        return true;
    }

    private static int number(String value, int start, int length) {
        return Integer.parseInt(value.substring(start, start + length));
    }

    private static boolean isLeapYear(int year) {
        return year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    }

    private static int daysInMonth(int year, int month) {
        switch (month) {
            case 1:
            case 3:
            case 5:
            case 7:
            case 8:
            case 10:
            case 12:
                return 31;
            case 4:
            case 6:
            case 9:
            case 11:
                return 30;
            case 2:
                return isLeapYear(year) ? 29 : 28;
            default:
                return 0;
        }
    }

    private static String formatFloat(double value) {
        if (value == Math.rint(value)
            && value >= Long.MIN_VALUE
            && value <= Long.MAX_VALUE) {
            return Long.toString((long) value);
        }
        return Double.toString(value);
    }

    private static long parseMoneyCents(String value) {
        String text = value.trim();
        long sign = 1;
        if (text.startsWith("-")) {
            sign = -1;
            text = text.substring(1);
        }
        int dot = text.indexOf('.');
        String whole = dot >= 0 ? text.substring(0, dot) : text;
        String fraction = dot >= 0 ? text.substring(dot + 1) : "";
        if (fraction.length() > 2) {
            throw new IllegalArgumentException("invalid money value " + value);
        }
        long wholeValue = whole.isEmpty() ? 0 : Long.parseLong(whole);
        long fractionValue = Long.parseLong((fraction + "00").substring(0, 2));
        return sign * Math.addExact(Math.multiplyExact(wholeValue, 100), fractionValue);
    }

    private static String formatMoneyCents(long cents) {
        return BigDecimal.valueOf(cents, 2).toPlainString();
    }

    private record Key(long connection, long statement) {}

    private record CsvRow(int line, String[] fields) {}

    private record Selection(Result result, List<Row> rows) {}

    private record Customer(
        long customerId,
        String name,
        String country,
        String createdAt,
        double creditLimit,
        boolean active,
        double rating) {}

    private record Order(
        long orderId,
        long customerId,
        long revenueCents,
        String orderTs,
        double discountRate,
        long quantity,
        boolean paid) {}

    private static final class Cursor {
        private final List<Row> rows;
        private int next;

        Cursor(List<Row> rows) {
            this.rows = rows;
        }

        Page takePage(int maxRows) {
            int size = maxRows != 0 && maxRows < PAGE_ROWS ? maxRows : PAGE_ROWS;
            int end = Math.min(next + size, rows.size());
            Page.Builder page = Page.newBuilder().setHasMore(end < rows.size());
            for (int index = next; index < end; index++) {
                page.addRows(rows.get(index));
            }
            next = end;
            return page.build();
        }
    }
}
