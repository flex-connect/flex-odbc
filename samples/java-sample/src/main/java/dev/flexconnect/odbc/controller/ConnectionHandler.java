package dev.flexconnect.odbc.controller;

import dev.flexconnect.odbc.backend.SidecarBackend;
import dev.flexconnect.odbc.proto.AuthMaterial;
import dev.flexconnect.odbc.proto.GetInfoResponse;
import dev.flexconnect.odbc.proto.OperationResponse;

/** Connection-level operations. */
public final class ConnectionHandler {
    private ConnectionHandler() {
    }

    public static OperationResponse allocConnect(SidecarBackend backend) {
        return backend.allocConnect();
    }

    public static OperationResponse connect(
            SidecarBackend backend,
            long connectionId,
            String connectionString,
            AuthMaterial auth) {
        return backend.connect(connectionId, connectionString, auth);
    }

    public static OperationResponse disconnect(SidecarBackend backend, long connectionId) {
        return backend.disconnect(connectionId);
    }

    public static OperationResponse freeConnect(SidecarBackend backend, long connectionId) {
        return backend.freeConnect(connectionId);
    }

    public static GetInfoResponse getInfo(
            SidecarBackend backend, long connectionId, int infoType) {
        return backend.getInfo(connectionId, infoType);
    }
}
