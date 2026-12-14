package dev.flexconnect.odbc.backend;

import dev.flexconnect.odbc.data.CsvDataSource;
import dev.flexconnect.odbc.model.Customer;
import dev.flexconnect.odbc.model.DecimalValue;
import dev.flexconnect.odbc.model.Order;
import dev.flexconnect.odbc.model.SampleData;
import dev.flexconnect.odbc.model.TimestampValue;
import java.math.BigDecimal;
import java.nio.file.Path;
import java.sql.Connection;
import java.sql.DriverManager;
import java.sql.PreparedStatement;
import java.sql.SQLException;
import java.sql.Statement;
import java.time.LocalDateTime;
import java.util.List;
import java.util.concurrent.atomic.AtomicLong;

/**
 * A named in-memory H2 database seeded once from the CSV fixture. The
 * connection is held for the instance's life; {@link #close()} drops the
 * database. JDBC lives only in this class (ADR 0015 section 2, ADR 0018
 * section 7).
 */
public final class H2Backend {
    private static final String NAME_PREFIX = "flex_odbc_";
    private static final String USER = "sa";
    private static final String PASSWORD = "";
    private static final AtomicLong NEXT_NAME = new AtomicLong();

    private final String url;
    private Connection connection;

    private H2Backend(String url, Connection connection) {
        this.url = url;
        this.connection = connection;
    }

    /** Load the fixture named by {@code FLEX_ODBC_SAMPLE_DATA} into a new database. */
    public static H2Backend loadFromEnvironment() {
        return build(CsvDataSource.loadFromEnvironment());
    }

    /** Load the fixture in {@code directory} into a new database. */
    public static H2Backend load(Path directory) {
        return build(CsvDataSource.load(directory));
    }

    /** The JDBC URL of this instance's database. */
    public String url() {
        return url;
    }

    /** Close the connection, dropping the in-memory database; idempotent. */
    public void close() {
        Connection current = connection;
        if (current == null) {
            return;
        }
        connection = null;
        try {
            current.close();
        } catch (SQLException ex) {
            throw new IllegalStateException("failed to close " + url, ex);
        }
    }

    private static H2Backend build(SampleData data) {
        String url = "jdbc:h2:mem:" + NAME_PREFIX + NEXT_NAME.incrementAndGet()
            + ";DATABASE_TO_LOWER=TRUE";
        Connection connection;
        try {
            connection = DriverManager.getConnection(url, USER, PASSWORD);
        } catch (SQLException ex) {
            throw new IllegalStateException("failed to open " + url, ex);
        }
        try {
            createSchema(connection);
            seedCustomers(connection, data.customers());
            seedOrders(connection, data.orders());
        } catch (SQLException ex) {
            closeQuietly(connection);
            throw new IllegalStateException("failed to seed " + url, ex);
        }
        return new H2Backend(url, connection);
    }

    private static void createSchema(Connection connection) throws SQLException {
        try (Statement statement = connection.createStatement()) {
            statement.execute("create schema dbo");
            statement.execute("create table dbo.customers ("
                + "customer_id INTEGER NOT NULL, "
                + "name VARCHAR(64) NOT NULL, "
                + "country VARCHAR(2) NOT NULL, "
                + "created_at TIMESTAMP(3) NOT NULL, "
                + "credit_limit DECIMAL(10,2) NOT NULL, "
                + "active BOOLEAN NOT NULL, "
                + "rating DOUBLE PRECISION NOT NULL)");
            statement.execute("create table dbo.orders ("
                + "order_id INTEGER NOT NULL, "
                + "customer_id INTEGER NOT NULL, "
                + "revenue DECIMAL(10,2) NOT NULL, "
                + "order_ts TIMESTAMP(3) NOT NULL, "
                + "discount_rate DOUBLE PRECISION NOT NULL, "
                + "quantity INTEGER NOT NULL, "
                + "paid BOOLEAN NOT NULL)");
        }
    }

    private static void seedCustomers(Connection connection, List<Customer> customers)
            throws SQLException {
        String sql = "insert into dbo.customers (customer_id, name, country, created_at,"
            + " credit_limit, active, rating) values (?, ?, ?, ?, ?, ?, ?)";
        try (PreparedStatement statement = connection.prepareStatement(sql)) {
            for (Customer customer : customers) {
                statement.setInt(1, (int) customer.customerId());
                statement.setString(2, customer.name());
                statement.setString(3, customer.country());
                statement.setObject(4, toLocalDateTime(customer.createdAt()));
                statement.setBigDecimal(5, toBigDecimal(customer.creditLimit()));
                statement.setBoolean(6, customer.active());
                statement.setDouble(7, customer.rating());
                statement.addBatch();
            }
            statement.executeBatch();
        }
    }

    private static void seedOrders(Connection connection, List<Order> orders)
            throws SQLException {
        String sql = "insert into dbo.orders (order_id, customer_id, revenue, order_ts,"
            + " discount_rate, quantity, paid) values (?, ?, ?, ?, ?, ?, ?)";
        try (PreparedStatement statement = connection.prepareStatement(sql)) {
            for (Order order : orders) {
                statement.setInt(1, (int) order.orderId());
                statement.setInt(2, (int) order.customerId());
                statement.setBigDecimal(3, toBigDecimal(order.revenue()));
                statement.setObject(4, toLocalDateTime(order.orderTs()));
                statement.setDouble(5, order.discountRate());
                statement.setInt(6, (int) order.quantity());
                statement.setBoolean(7, order.paid());
                statement.addBatch();
            }
            statement.executeBatch();
        }
    }

    private static BigDecimal toBigDecimal(DecimalValue value) {
        return BigDecimal.valueOf(value.unscaled(), value.scale());
    }

    private static LocalDateTime toLocalDateTime(TimestampValue value) {
        return LocalDateTime.of(
            value.year(),
            value.month(),
            value.day(),
            value.hour(),
            value.minute(),
            value.second(),
            value.nanosecond());
    }

    private static void closeQuietly(Connection connection) {
        try {
            connection.close();
        } catch (SQLException ignored) {
            // The seed failure is the error worth reporting.
        }
    }
}
