using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Backend;

namespace FlexOdbc.Sidecar.CSharp.Controller
{
    /// <summary>Connection-level operations.</summary>
    internal static class ConnectionHandler
    {
        public static OperationResponse AllocConnect(ISidecarBackend backend)
        {
            return backend.AllocConnect();
        }

        public static OperationResponse Connect(
            ISidecarBackend backend,
            ulong connectionId,
            string connectionString,
            AuthMaterial? auth)
        {
            return backend.Connect(connectionId, connectionString, auth);
        }

        public static OperationResponse Disconnect(ISidecarBackend backend, ulong connectionId)
        {
            return backend.Disconnect(connectionId);
        }

        public static OperationResponse FreeConnect(ISidecarBackend backend, ulong connectionId)
        {
            return backend.FreeConnect(connectionId);
        }

        public static GetInfoResponse GetInfo(
            ISidecarBackend backend,
            ulong connectionId,
            uint infoType)
        {
            return backend.GetInfo(connectionId, infoType);
        }
    }
}
