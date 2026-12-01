package dev.flexconnect.odbc.model;

/** One order row from the fixture data; revenue is kept in exact cents. */
public record Order(
        long orderId,
        long customerId,
        long revenueCents,
        String orderTs,
        double discountRate,
        long quantity,
        boolean paid) {
}
