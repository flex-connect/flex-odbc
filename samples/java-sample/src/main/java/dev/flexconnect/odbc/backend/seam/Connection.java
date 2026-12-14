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
     * Report one connection-scoped {@code SQLGetInfo} value.
     *
     * <p>The value is a sample-owned type, not the wire reply. A backend
     * failure is a {@link BackendException} carrying the SQLSTATE.
     *
     * @param infoType the {@code SQL_INFO_*} identifier
     * @return the sample-owned information value
     * @throws BackendException when the backend rejects or fails the call
     */
    InfoValue info(int infoType) throws BackendException;

    /**
     * Close this connection, freeing its live statements first.
     *
     * <p>Close is best-effort and throws no checked exception.
     */
    @Override
    void close();
}
