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

    public QuerySelection evaluate(QueryCatalog.Spec spec) {
        List<DataRow> rows;
        switch (spec.kind()) {
            case EMPTY:
            case NON_QUERY:
            case NO_ROWS:
                rows = new ArrayList<>();
                break;
            case CUSTOMER_IDS:
                rows = customerIdRows();
                break;
            case CUSTOMER_NAMES:
                rows = nameRows();
                break;
            case CUSTOMER_NAME_BY_ID:
                rows = customerNameByIdRows(spec.customerId());
                break;
            case CUSTOMER_ID_AND_NAME:
                rows = customerIdNameRows();
                break;
            case NULLABLE_VALUE:
                rows = List.of(DataRow.of(DataCell.NULL));
                break;
            case NULLABLE_VALUES:
                rows = nullableValueRows();
                break;
            case CUSTOMER_TYPES:
                rows = customerTypeRows();
                break;
            case ORDER_TYPES:
                rows = orderTypeRows();
                break;
            case ORDER_REVENUES:
                rows = orderRevenueRows();
                break;
            case COUNTRY_REVENUE:
                rows = countryRevenueRows();
                break;
            case CREDIT_LIMITS:
                rows = singleCustomerColumn(customer -> DataCell.decimal(customer.creditLimit()));
                break;
            case RATINGS:
                rows = singleCustomerColumn(customer -> DataCell.real(customer.rating()));
                break;
            case ACTIVE_FLAGS:
                rows = singleCustomerColumn(customer -> DataCell.bit(customer.active()));
                break;
            case CREATED_AT_VALUES:
                rows = singleCustomerColumn(customer -> DataCell.timestamp(customer.createdAt()));
                break;
            case COUNTRIES:
                rows = singleCustomerColumn(customer -> DataCell.text(customer.country()));
                break;
            case CUSTOMER_METADATA:
                rows = customerMetadataRows();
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

    private List<DataRow> singleCustomerColumn(
            java.util.function.Function<Customer, DataCell> cell) {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            rows.add(DataRow.of(cell.apply(customer)));
        }
        return rows;
    }

    private List<DataRow> nullableValueRows() {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            rows.add(DataRow.of(DataCell.NULL));
        }
        return rows;
    }

    private List<DataRow> customerMetadataRows() {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            rows.add(DataRow.of(
                DataCell.timestamp(customer.createdAt()),
                DataCell.bit(customer.active()),
                DataCell.real(customer.rating())));
        }
        return rows;
    }

    private List<DataRow> customerIdRows() {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            rows.add(DataRow.of(DataCell.integer(customer.customerId())));
        }
        return rows;
    }

    private List<DataRow> nameRows() {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            rows.add(DataRow.of(DataCell.text(customer.name())));
        }
        return rows;
    }

    private List<DataRow> customerNameByIdRows(Long customerId) {
        List<DataRow> rows = new ArrayList<>();
        if (customerId == null) {
            return rows;
        }
        for (Customer customer : sortedCustomers()) {
            if (customer.customerId() == customerId) {
                rows.add(DataRow.of(DataCell.text(customer.name())));
            }
        }
        return rows;
    }

    private List<DataRow> customerIdNameRows() {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
            rows.add(DataRow.of(
                DataCell.integer(customer.customerId()),
                DataCell.text(customer.name())));
        }
        return rows;
    }

    private List<DataRow> customerTypeRows() {
        List<DataRow> rows = new ArrayList<>();
        for (Customer customer : sortedCustomers()) {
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

    private List<DataRow> orderTypeRows() {
        List<Order> sorted = new ArrayList<>(data.orders());
        sorted.sort(Comparator.comparingLong(order -> order.orderId()));
        List<DataRow> rows = new ArrayList<>();
        for (Order order : sorted) {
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

    private List<DataRow> orderRevenueRows() {
        List<Order> sorted = new ArrayList<>(data.orders());
        sorted.sort(Comparator.comparingLong(order -> order.orderId()));
        List<DataRow> rows = new ArrayList<>();
        for (Order order : sorted) {
            rows.add(DataRow.of(DataCell.decimal(order.revenue())));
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
            totals.merge(customer.country(), order.revenue().unscaled(), (left, right) ->
                Math.addExact(left, right));
        }
        List<DataRow> rows = new ArrayList<>();
        for (Map.Entry<String, Long> entry : totals.entrySet()) {
            rows.add(DataRow.of(
                DataCell.text(entry.getKey()),
                DataCell.decimal(new DecimalValue(entry.getValue(), 2))));
        }
        return rows;
    }
}
