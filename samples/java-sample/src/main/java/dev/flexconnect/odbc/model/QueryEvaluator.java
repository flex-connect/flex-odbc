package dev.flexconnect.odbc.model;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TreeMap;

/** Applies a query spec to the loaded fixture data. */
public final class QueryEvaluator {
    private final SampleData data;

    public QueryEvaluator(SampleData data) {
        this.data = data;
    }

    public QuerySelection evaluate(QueryCatalog.Spec spec) {
        List<DataRow> rows;
        switch (spec.kind()) {
            case EMPTY:
            case NO_ROWS:
                rows = new ArrayList<>();
                break;
            case CUSTOMER_IDS:
                rows = customerIdRows();
                break;
            case CUSTOMER_NAMES:
                rows = nameRows();
                break;
            case CUSTOMER_ID_AND_NAME:
                rows = customerIdNameRows();
                break;
            case NULLABLE_VALUE:
                rows = List.of(DataRow.of(DataCell.NULL));
                break;
            case CUSTOMER_TYPES:
                rows = customerTypeRows();
                break;
            case ORDER_TYPES:
                rows = orderTypeRows();
                break;
            case COUNTRY_REVENUE:
                rows = countryRevenueRows();
                break;
            default:
                rows = new ArrayList<>();
                break;
        }
        return new QuerySelection(spec.schema(), rows);
    }

    private List<Customer> sortedCustomers() {
        List<Customer> sorted = new ArrayList<>(data.customers());
        sorted.sort(Comparator.comparingLong(customer -> customer.customerId()));
        return sorted;
    }

    private List<DataRow> customerIdRows() {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            rows.add(textRow(Long.toString(customer.customerId())));
        }
        return rows;
    }

    private List<DataRow> nameRows() {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            rows.add(textRow(customer.name()));
        }
        return rows;
    }

    private List<DataRow> customerIdNameRows() {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            rows.add(textRow(Long.toString(customer.customerId()), customer.name()));
        }
        return rows;
    }

    private List<DataRow> customerTypeRows() {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            rows.add(textRow(
                Long.toString(customer.customerId()),
                customer.name(),
                customer.country(),
                customer.createdAt(),
                String.format(Locale.ROOT, "%.2f", customer.creditLimit()),
                customer.active() ? "true" : "false",
                formatFloat(customer.rating())));
        }
        return rows;
    }

    private List<DataRow> orderTypeRows() {
        List<Order> sorted = new ArrayList<>(data.orders());
        sorted.sort(Comparator.comparingLong(order -> order.orderId()));
        List<DataRow> rows = new ArrayList<>();
        for (Order order : sorted) {
            rows.add(textRow(
                Long.toString(order.orderId()),
                Long.toString(order.customerId()),
                Money.formatCents(order.revenueCents()),
                order.orderTs(),
                formatFloat(order.discountRate()),
                Long.toString(order.quantity()),
                order.paid() ? "true" : "false"));
        }
        return rows;
    }

    private List<DataRow> countryRevenueRows() {
        Map<String, Long> totals = new TreeMap<>();
        for (Order order : data.orders()) {
            Customer customer = data.customers().stream()
                .filter(candidate -> candidate.customerId() == order.customerId())
                .findFirst()
                .orElse(null);
            if (customer == null) {
                continue;
            }
            totals.merge(customer.country(), order.revenueCents(), (left, right) ->
                Math.addExact(left, right));
        }
        List<DataRow> rows = new ArrayList<>();
        for (Map.Entry<String, Long> entry : totals.entrySet()) {
            rows.add(textRow(entry.getKey(), Money.formatCents(entry.getValue())));
        }
        return rows;
    }

    private static DataRow textRow(String... values) {
        List<DataCell> cells = new ArrayList<>();
        for (String value : values) {
            cells.add(DataCell.text(value));
        }
        return new DataRow(cells);
    }

    private static String formatFloat(double value) {
        if (value == Math.rint(value)
                && value >= Long.MIN_VALUE
                && value <= Long.MAX_VALUE) {
            return Long.toString((long) value);
        }
        return Double.toString(value);
    }
}
