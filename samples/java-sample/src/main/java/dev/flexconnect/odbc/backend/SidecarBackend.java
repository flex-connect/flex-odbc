package dev.flexconnect.odbc.backend;

import dev.flexconnect.odbc.model.CancelToken;
import dev.flexconnect.odbc.proto.AttributeResponse;
import dev.flexconnect.odbc.proto.AuthMaterial;
import dev.flexconnect.odbc.proto.DescribeParamResponse;
import dev.flexconnect.odbc.proto.EnumerateResponse;
import dev.flexconnect.odbc.proto.EnumerateScope;
import dev.flexconnect.odbc.proto.GetInfoResponse;
import dev.flexconnect.odbc.proto.OAuth2Auth;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.proto.Parameter;
import dev.flexconnect.odbc.proto.RefreshAuthResponse;
import dev.flexconnect.odbc.proto.SetPosRequest;
import dev.flexconnect.odbc.view.ResponseFactory;
import java.util.List;

/** The implementer surface for the versioned sidecar protocol. */
public interface SidecarBackend {
    /**
     * Install the token the backend observes between scanned rows for the
     * next request. A backend that cannot interrupt ignores it.
     */
    default void setCancel(CancelToken cancel) {
    }

    /**
     * Record the host's {@code HelloRequest.supports_parameter_arrays} bit
     * (ADR 0029). A backend that does not model parameter arrays ignores it.
     */
    default void setHostSupportsParameterArrays(boolean supported) {
    }

    /**
     * Connections under this backend that are currently connected. The server
     * treats a nonzero count as activity when deciding whether a channel is
     * idle. The default reports none.
     */
    default int connectedCount() {
        return 0;
    }

    OperationResponse allocEnv();

    OperationResponse freeEnv();

    OperationResponse setEnvAttr(int attribute, long value);

    OperationResponse allocConnect();

    /**
     * Open a connection without authentication material, delegating to the
     * three-argument {@link #connect(long, String, AuthMaterial)} with
     * {@code auth} null.
     */
    default OperationResponse connect(long connectionId, String connectionString) {
        return connect(connectionId, connectionString, null);
    }

    /**
     * Open the data source. When {@code auth} is present it is authoritative
     * and the connection string's credential keys are not parsed.
     */
    OperationResponse connect(long connectionId, String connectionString, AuthMaterial auth);

    OperationResponse disconnect(long connectionId);

    OperationResponse freeConnect(long connectionId);

    /** Replace the access token a connection holds for later operations. */
    RefreshAuthResponse refreshAuth(long connectionId, OAuth2Auth auth);

    OperationResponse freeStmt(long connectionId, long statementId);

    /**
     * Release the statement's cursor state (active-cursor slot, pending page,
     * catalog cursor, and static snapshot) while keeping its prepared text,
     * retained direct-execute text, and attributes. Idempotent.
     */
    OperationResponse freeCursor(long connectionId, long statementId);

    /**
     * Store one forwarded statement attribute by its raw ODBC identifier and
     * value; the backend owns the policy (ADR 0012 decision 3). A null
     * {@code integer} is a non-integer or missing value.
     */
    AttributeResponse setAttribute(
            long connectionId, long statementId, int attribute, Long integer);

    /** Read one forwarded statement attribute by its raw identifier. */
    AttributeResponse getAttribute(long connectionId, long statementId, int attribute);

    /**
     * Store one forwarded connection attribute by its raw ODBC identifier and
     * value; the backend owns the per-connection store and policy. Exactly one
     * of {@code integer} and {@code text} is non-null; both null is the null
     * ValuePtr.
     */
    AttributeResponse setConnectionAttribute(
            long connectionId, int attribute, Long integer, String text);

    /** Read one forwarded connection attribute by its raw identifier. */
    AttributeResponse getConnectionAttribute(long connectionId, int attribute);

    OperationResponse prepare(long connectionId, long statementId, String query);

    DescribeParamResponse describeParam(
            long connectionId, long statementId, int parameterNumber);

    default OperationResponse execDirect(
            long connectionId, long statementId, String query, int maxRows) {
        return execDirect(connectionId, statementId, query, List.of(), maxRows);
    }

    default OperationResponse execDirect(
            long connectionId,
            long statementId,
            String query,
            List<Parameter> parameters,
            int maxRows) {
        return execDirect(connectionId, statementId, query, parameters, maxRows, false, 0);
    }

    OperationResponse execDirect(
            long connectionId,
            long statementId,
            String query,
            List<Parameter> parameters,
            int maxRows,
            boolean staticCursor,
            long rowLimit);

    default OperationResponse execute(long connectionId, long statementId, int maxRows) {
        return execute(connectionId, statementId, List.of(), maxRows);
    }

    default OperationResponse execute(
            long connectionId, long statementId, List<Parameter> parameters, int maxRows) {
        return execute(connectionId, statementId, parameters, maxRows, false, 0);
    }

    OperationResponse execute(
            long connectionId,
            long statementId,
            List<Parameter> parameters,
            int maxRows,
            boolean staticCursor,
            long rowLimit);

    default OperationResponse fetch(long connectionId, long statementId, int maxRows) {
        return fetch(connectionId, statementId, maxRows, 0, 0, 0);
    }

    default OperationResponse fetch(
            long connectionId, long statementId, int maxRows, long startRow) {
        return fetch(connectionId, statementId, maxRows, startRow, 0, 0);
    }

    /**
     * Fetch a page. A nonzero {@code bookmark} is a 1-based snapshot position
     * and the page starts at {@code bookmark + bookmarkOffset}; {@code
     * startRow} addresses a later static page when there is no bookmark.
     */
    OperationResponse fetch(
            long connectionId,
            long statementId,
            int maxRows,
            long startRow,
            long bookmark,
            long bookmarkOffset);

    /**
     * Whether this backend can position, refresh, update, or delete one row of
     * a static snapshot. Advertised on the hello reply.
     */
    default boolean supportsSetPos() {
        return false;
    }

    /**
     * Position, refresh, update, or delete one row of a static snapshot
     * (ADR 0010 decision 13). A backend without snapshot mutation answers
     * {@code HYC00}.
     */
    default OperationResponse setPos(
            long connectionId, long statementId, SetPosRequest request) {
        return ResponseFactory.failure("HYC00", "SQLSetPos is not supported");
    }

    /**
     * Advance to the next result set or row count of an executed batch,
     * discarding the current one. A statement with no batch remaining answers
     * {@code NO_DATA}.
     */
    OperationResponse moreResults(long connectionId, long statementId, int maxRows);

    OperationResponse getTables(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String table,
            String tableType,
            int maxRows);

    OperationResponse getColumns(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String table,
            String column,
            int maxRows);

    OperationResponse getPrimaryKeys(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String table,
            int maxRows);

    OperationResponse getStatistics(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String table,
            int unique,
            int reserved,
            int maxRows);

    OperationResponse getSpecialColumns(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String table,
            int identifierType,
            int scope,
            int nullable,
            int maxRows);

    OperationResponse getProcedures(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String proc,
            int maxRows);

    OperationResponse getProcedureColumns(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String proc,
            String column,
            int maxRows);

    OperationResponse getTablePrivileges(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String table,
            int maxRows);

    OperationResponse getColumnPrivileges(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String table,
            String column,
            int maxRows);

    OperationResponse getForeignKeys(
            long connectionId,
            long statementId,
            String pkCatalog,
            String pkSchema,
            String pkTable,
            String fkCatalog,
            String fkSchema,
            String fkTable,
            int maxRows);

    GetInfoResponse getInfo(long connectionId, int infoType);

    /**
     * Answer the setup enumeration probe for one scope (ADR 0019). A scope the
     * backend does not offer is the frozen per-scope refusal
     * ({@code supported = false}), never a failure.
     */
    EnumerateResponse enumerate(long connectionId, EnumerateScope scope, int maxItems);
}
