package dev.flexconnect.odbc.controller;

import dev.flexconnect.odbc.backend.SidecarBackend;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.view.ResponseFactory;

/** Statement-level operations. */
public final class StatementHandler {
    private StatementHandler() {
    }

    public static OperationResponse prepare(
            SidecarBackend backend,
            long connectionId,
            long statementId,
            String query) {
        return backend.prepare(connectionId, statementId, query);
    }

    public static OperationResponse execDirect(
            SidecarBackend backend,
            long connectionId,
            long statementId,
            String query,
            int maxRows) {
        return backend.execDirect(connectionId, statementId, query, maxRows);
    }

    public static OperationResponse fetch(
            SidecarBackend backend, long connectionId, long statementId, int maxRows) {
        return backend.fetch(connectionId, statementId, maxRows);
    }

    public static OperationResponse freeStmt(
            SidecarBackend backend, long connectionId, long statementId) {
        return backend.freeStmt(connectionId, statementId);
    }

    /** {@code SQLExecute} is reserved and answered {@code HY010}. */
    public static OperationResponse unsupported() {
        return ResponseFactory.failure("HY010", "not implemented");
    }
}
