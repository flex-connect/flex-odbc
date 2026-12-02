using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Backend;
using FlexOdbc.Sidecar.CSharp.View;

namespace FlexOdbc.Sidecar.CSharp.Controller
{
    /// <summary>Statement-level operations.</summary>
    internal static class StatementHandler
    {
        public static OperationResponse Prepare(
            ISidecarBackend backend,
            ulong connectionId,
            ulong statementId,
            string query)
        {
            return backend.Prepare(connectionId, statementId, query);
        }

        public static OperationResponse ExecDirect(
            ISidecarBackend backend,
            ulong connectionId,
            ulong statementId,
            string query,
            uint maxRows)
        {
            return backend.ExecDirect(connectionId, statementId, query, maxRows);
        }

        public static OperationResponse Fetch(
            ISidecarBackend backend,
            ulong connectionId,
            ulong statementId,
            uint maxRows)
        {
            return backend.Fetch(connectionId, statementId, maxRows);
        }

        public static OperationResponse FreeStmt(
            ISidecarBackend backend,
            ulong connectionId,
            ulong statementId)
        {
            return backend.FreeStmt(connectionId, statementId);
        }

        /// <summary><c>SQLExecute</c> is reserved and answered <c>HY010</c>.</summary>
        public static OperationResponse Unsupported()
        {
            return ResponseFactory.Failure("HY010", "not implemented");
        }
    }
}
