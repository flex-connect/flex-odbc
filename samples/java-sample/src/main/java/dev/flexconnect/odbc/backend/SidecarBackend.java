package dev.flexconnect.odbc.backend;

import dev.flexconnect.odbc.proto.DescribeParamResponse;
import dev.flexconnect.odbc.proto.GetInfoResponse;
import dev.flexconnect.odbc.proto.OperationResponse;

/** The implementer surface for the versioned sidecar protocol. */
public interface SidecarBackend {
    OperationResponse allocEnv();

    OperationResponse freeEnv();

    OperationResponse setEnvAttr(int attribute, long value);

    OperationResponse allocConnect();

    OperationResponse connect(long connectionId, String connectionString);

    OperationResponse disconnect(long connectionId);

    OperationResponse freeConnect(long connectionId);

    OperationResponse freeStmt(long connectionId, long statementId);

    OperationResponse prepare(long connectionId, long statementId, String query);

    DescribeParamResponse describeParam(
            long connectionId, long statementId, int parameterNumber);

    OperationResponse execDirect(long connectionId, long statementId, String query, int maxRows);

    OperationResponse execute(long connectionId, long statementId, int maxRows);

    OperationResponse fetch(long connectionId, long statementId, int maxRows);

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

    GetInfoResponse getInfo(long connectionId, int infoType);
}
