package dev.flexconnect.odbc.backend.seam;

/**
 * One sample connection over a data source (ADR 0018).
 *
 * <p>A connection owns the statements it creates. Connection ids are
 * backend-internal and never appear in the seam.
 */
public interface Connection extends AutoCloseable {
    /**
     * Allocate a statement owned by this connection.
     *
     * @return a statement bound to this connection
     */
    Statement createStatement();

    /**
     * Close this connection, freeing its live statements first.
     *
     * <p>Close is best-effort and throws no checked exception.
     */
    @Override
    void close();
}
