package dev.flexconnect.odbc.model;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

/** Applies a query spec to the loaded fixture data. */
public final class QueryEvaluator {
    private final SampleData data;

    public QueryEvaluator(SampleData data) {
        this.data = data;
    }

    /**
     * Apply {@code spec}, observing {@code cancel} before every scanned source
     * row. A null return means the call was cancelled before the rows were
     * complete.
     */
    public QuerySelection evaluate(QueryCatalog.Spec spec, CancelToken cancel) {
        List<DataRow> rows;
        switch (spec.kind()) {
            case EMPTY:
            case NON_QUERY:
            case NO_ROWS:
                rows = new ArrayList<>();
                break;
            case CUSTOMER_IDS:
                rows = customerIdRows(cancel);
                break;
            case CUSTOMER_NAMES:
                rows = nameRows(cancel);
                break;
            case CUSTOMER_NAME_BY_ID:
                rows = customerNameByIdRows(spec.customerId(), cancel);
                break;
            case CUSTOMER_ID_AND_NAME:
                rows = customerIdNameRows(cancel);
                break;
            case CUSTOMER_IDS_FIRST_TWO:
                rows = firstRows(customerIdRows(cancel), 2);
                break;
            case CUSTOMER_ID_NAME_FIRST_TWO:
                rows = firstRows(customerIdNameRows(cancel), 2);
                break;
            case ORDER_IDS_FIRST_THREE:
                rows = firstColumns(orderTypeRows(cancel), 3, 1);
                break;
            case ORDER_IDS_CUSTOMERS_REVENUE_FIRST_THREE:
                rows = firstColumns(orderTypeRows(cancel), 3, 3);
                break;
            case NULLABLE_VALUE:
                rows = List.of(DataRow.of(DataCell.NULL));
                break;
            case NULLABLE_VALUES:
                rows = nullableValueRows(cancel);
                break;
            case UNNAMED_EXPRESSION:
                rows = List.of(DataRow.of(DataCell.integer(2)));
                break;
            case CUSTOMER_TYPES:
                rows = customerTypeRows(cancel);
                break;
            case ORDER_TYPES:
                rows = orderTypeRows(cancel);
                break;
            case ORDER_REVENUES:
                rows = orderRevenueRows(cancel);
                break;
            case COUNTRY_REVENUE:
                rows = countryRevenueRows(cancel);
                break;
            case CREDIT_LIMITS:
                rows = singleCustomerColumn(
                    customer -> DataCell.decimal(customer.creditLimit()), cancel);
                break;
            case RATINGS:
                rows = singleCustomerColumn(
                    customer -> DataCell.real(customer.rating()), cancel);
                break;
            case ACTIVE_FLAGS:
                rows = singleCustomerColumn(
                    customer -> DataCell.bit(customer.active()), cancel);
                break;
            case CREATED_AT_VALUES:
                rows = singleCustomerColumn(
                    customer -> DataCell.timestamp(customer.createdAt()), cancel);
                break;
            case COUNTRIES:
                rows = singleCustomerColumn(
                    customer -> DataCell.text(customer.country()), cancel);
                break;
            case CUSTOMER_METADATA:
                rows = customerMetadataRows(cancel);
                break;
            case BINARY_VALUE:
                rows = List.of(DataRow.of(DataCell.binary(new byte[] {0x00, 0x01, (byte) 0xff})));
                break;
            case GUID_VALUE:
                rows = List.of(DataRow.of(DataCell.binary(GUID_BYTES.clone())));
                break;
            case NUMERIC_TEXT:
                rows = List.of(DataRow.of(DataCell.text("1234.56")));
                break;
            case INVALID_NUMERIC_TEXT:
                rows = List.of(DataRow.of(DataCell.text("12x")));
                break;
            case DATE_TEXT:
                rows = List.of(DataRow.of(DataCell.text("2023-01-15")));
                break;
            case TIME_TEXT:
                rows = List.of(DataRow.of(DataCell.text("10:30:00")));
                break;
            case TIMESTAMP_TEXT:
                rows = List.of(DataRow.of(DataCell.text("2023-01-15 10:30:00")));
                break;
            case INVALID_TEMPORAL_TEXT:
                rows = List.of(DataRow.of(DataCell.text("2023-13-45")));
                break;
            case INTERVAL_OVERFLOW_TEXT:
                rows = List.of(DataRow.of(DataCell.text("INTERVAL '163' YEAR")));
                break;
            case INTERVAL_INVALID_TEXT:
                rows = List.of(DataRow.of(DataCell.text("INTERVAL 'abc' YEAR")));
                break;
            case INTERVAL_LITERALS:
                rows = List.of(intervalLiteralsRow());
                break;
            default:
                rows = new ArrayList<>();
                break;
        }
        if (rows == null) {
            return null;
        }
        return new QuerySelection(spec.schema(), rows);
    }

    private List<Customer> sortedCustomers() {
        List<Customer> sorted = new ArrayList<>(data.customers());
        sorted.sort(Comparator.comparingLong(customer -> customer.customerId()));
        return sorted;
    }

    private List<DataRow> singleCustomerColumn(
            java.util.function.Function<Customer, DataCell> cell, CancelToken cancel) {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            if (cancel.isCancelled()) {
                return null;
            }
            rows.add(DataRow.of(cell.apply(customer)));
        }
        return rows;
    }

    private List<DataRow> nullableValueRows(CancelToken cancel) {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            if (cancel.isCancelled()) {
                return null;
            }
            rows.add(DataRow.of(DataCell.NULL));
        }
        return rows;
    }

    private List<DataRow> customerMetadataRows(CancelToken cancel) {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            if (cancel.isCancelled()) {
                return null;
            }
            rows.add(DataRow.of(
                DataCell.timestamp(customer.createdAt()),
                DataCell.bit(customer.active()),
                DataCell.real(customer.rating())));
        }
        return rows;
    }

    private List<DataRow> customerIdRows(CancelToken cancel) {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            if (cancel.isCancelled()) {
                return null;
            }
            rows.add(DataRow.of(DataCell.integer(customer.customerId())));
        }
        return rows;
    }

    private List<DataRow> nameRows(CancelToken cancel) {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            if (cancel.isCancelled()) {
                return null;
            }
            rows.add(DataRow.of(DataCell.text(customer.name())));
        }
        return rows;
    }

    private List<DataRow> customerNameByIdRows(Long customerId, CancelToken cancel) {
        List<DataRow> rows = new ArrayList<>();
        if (customerId == null) {
            return rows;
        }
        for (Customer customer : sortedCustomers()) {
            if (cancel.isCancelled()) {
                return null;
            }
            if (customer.customerId() == customerId) {
                rows.add(DataRow.of(DataCell.text(customer.name())));
            }
        }
        return rows;
    }

    private List<DataRow> customerIdNameRows(CancelToken cancel) {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            if (cancel.isCancelled()) {
                return null;
            }
            rows.add(DataRow.of(
                DataCell.integer(customer.customerId()),
                DataCell.text(customer.name())));
        }
        return rows;
    }

    private List<DataRow> customerTypeRows(CancelToken cancel) {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            if (cancel.isCancelled()) {
                return null;
            }
            rows.add(DataRow.of(
                DataCell.integer(customer.customerId()),
                DataCell.text(customer.name()),
                DataCell.text(customer.country()),
                DataCell.timestamp(customer.createdAt()),
                DataCell.decimal(customer.creditLimit()),
                DataCell.bit(customer.active()),
                DataCell.real(customer.rating())));
        }
        return rows;
    }

    private static List<DataRow> firstRows(List<DataRow> rows, int count) {
        if (rows == null) {
            return null;
        }
        return List.copyOf(rows.subList(0, Math.min(count, rows.size())));
    }

    private static List<DataRow> firstColumns(List<DataRow> rows, int rowCount, int columnCount) {
        if (rows == null) {
            return null;
        }
        List<DataRow> selected = new ArrayList<>();
        for (DataRow row : firstRows(rows, rowCount)) {
            selected.add(new DataRow(row.cells().subList(0, columnCount)));
        }
        return selected;
    }

    private List<DataRow> orderTypeRows(CancelToken cancel) {
        List<Order> sorted = new ArrayList<>(data.orders());
        sorted.sort(Comparator.comparingLong(order -> order.orderId()));
        List<DataRow> rows = new ArrayList<>();
        for (Order order : sorted) {
            if (cancel.isCancelled()) {
                return null;
            }
            rows.add(DataRow.of(
                DataCell.integer(order.orderId()),
                DataCell.integer(order.customerId()),
                DataCell.decimal(order.revenue()),
                DataCell.timestamp(order.orderTs()),
                DataCell.real(order.discountRate()),
                DataCell.integer(order.quantity()),
                DataCell.bit(order.paid())));
        }
        return rows;
    }

    private List<DataRow> orderRevenueRows(CancelToken cancel) {
        List<Order> sorted = new ArrayList<>(data.orders());
        sorted.sort(Comparator.comparingLong(order -> order.orderId()));
        List<DataRow> rows = new ArrayList<>();
        for (Order order : sorted) {
            if (cancel.isCancelled()) {
                return null;
            }
            rows.add(DataRow.of(DataCell.decimal(order.revenue())));
        }
        return rows;
    }

    private List<DataRow> countryRevenueRows(CancelToken cancel) {
        Map<String, Long> totals = new TreeMap<>();
        for (Order order : data.orders()) {
            if (cancel.isCancelled()) {
                return null;
            }
            Customer customer = data.customers().stream()
                .filter(candidate -> candidate.customerId() == order.customerId())
                .findFirst()
                .orElse(null);
            if (customer == null) {
                continue;
            }
            totals.merge(customer.country(), order.revenue().unscaled(), (left, right) ->
                Math.addExact(left, right));
        }
        List<DataRow> rows = new ArrayList<>();
        for (Map.Entry<String, Long> entry : totals.entrySet()) {
            if (cancel.isCancelled()) {
                return null;
            }
            rows.add(DataRow.of(
                DataCell.text(entry.getKey()),
                DataCell.decimal(new DecimalValue(entry.getValue(), 2))));
        }
        return rows;
    }

    private static DataRow intervalLiteralsRow() {
        return DataRow.of(
            DataCell.text("INTERVAL '63' YEAR"),
            DataCell.text("INTERVAL '11' MONTH"),
            DataCell.text("INTERVAL '63' DAY"),
            DataCell.text("INTERVAL '12' HOUR"),
            DataCell.text("INTERVAL '39' MINUTE"),
            DataCell.text("INTERVAL '59.163' SECOND(3)"),
            DataCell.text("INTERVAL '63-11' YEAR TO MONTH"),
            DataCell.text("INTERVAL '63 12' DAY TO HOUR"),
            DataCell.text("INTERVAL '63 12:39' DAY TO MINUTE"),
            DataCell.text("INTERVAL '63 12:39:59.163' DAY TO SECOND(3)"),
            DataCell.text("INTERVAL '12:39' HOUR TO MINUTE"),
            DataCell.text("INTERVAL '12:39:59.163' HOUR TO SECOND(3)"),
            DataCell.text("INTERVAL '39:59.163' MINUTE TO SECOND(3)"));
    }

    /** The canonical 16 GUID bytes the fixture's `uniqueidentifier` literal names. */
    private static final byte[] GUID_BYTES = {
        0x6f, (byte) 0x96, 0x19, (byte) 0xff, (byte) 0x8b, (byte) 0x86, (byte) 0xd0, 0x11,
        (byte) 0xb4, 0x2d, 0x00, (byte) 0xc0, 0x4f, (byte) 0xc9, 0x64, (byte) 0xff,
    };
}
