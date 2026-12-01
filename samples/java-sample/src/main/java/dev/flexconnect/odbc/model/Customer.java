package dev.flexconnect.odbc.model;

/** One customer row from the fixture data. */
public record Customer(
        long customerId,
        String name,
        String country,
        String createdAt,
        double creditLimit,
        boolean active,
        double rating) {
}
