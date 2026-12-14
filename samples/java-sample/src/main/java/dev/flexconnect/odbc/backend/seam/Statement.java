package dev.flexconnect.odbc.backend.seam;

import dev.flexconnect.odbc.model.DataPage;
import dev.flexconnect.odbc.model.ResultSchema;

/**
 * One statement owned by a sample connection (ADR 0018).
 *
 * <p>Statement ids are backend-internal and never appear in the seam.
 */
public interface Statement extends AutoCloseable {
    /**
     * Execute a statement directly and return its result descriptor and first
     * bounded page.
     *
     * <p>A later {@code execute} replaces this statement's cursor.
     *
     * @param sql the statement text
     * @param maxRows the maximum rows in the returned page
     * @return the result descriptor and first page
     * @throws BackendException when the backend rejects or fails the execution
     */
    QueryResult execute(String sql, int maxRows) throws BackendException;

    /**
     * Advance the current cursor and return the next bounded page.
     *
     * <p>An exhausted cursor returns {@link DataPage#EMPTY}.
     *
     * @param maxRows the maximum rows in the returned page
     * @return the next page, or {@link DataPage#EMPTY} when exhausted
     * @throws BackendException when the backend fails the fetch
     */
    DataPage fetch(int maxRows) throws BackendException;

    /**
     * Report the descriptor of the current or last result.
     *
     * <p>{@link ResultSchema#empty()} means there is no result set.
     *
     * @return the current or last result descriptor
     */
    ResultSchema schema();

    /**
     * Free this statement on its connection.
     *
     * <p>Close is best-effort and throws no checked exception.
     */
    @Override
    void close();
}
