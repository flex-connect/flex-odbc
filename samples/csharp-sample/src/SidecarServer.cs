using FlexConnect.Odbc.Proto;
using System.Data.Odbc;

namespace FlexOdbc.Sidecar.CSharp
{
    /// <summary>The implementer surface for the versioned sidecar protocol.</summary>
    public interface ISidecarBackend
    {
        OperationResponse AllocEnv();
        OperationResponse FreeEnv();
        OperationResponse SetEnvAttr(int attribute, long value);
        OperationResponse AllocConnect();
        OperationResponse Connect(ulong connectionId, string connectionString);
        OperationResponse Disconnect(ulong connectionId);
        OperationResponse FreeConnect(ulong connectionId);
        OperationResponse FreeStmt(ulong connectionId, ulong statementId);
    }

    /// <summary>Dispatches envelope requests to the backend.</summary>
    public static class SidecarServer
    {
        public const uint ProtocolVersion = 1;

        public static Response Handle(Request request, ISidecarBackend backend, out bool close)
        {
            close = false;
            if (request.ProtocolVersion != ProtocolVersion)
            {
                close = true;
                return Operation(
                    request.RequestId,
                    Failure("08001", "unsupported protocol version"));
            }

            var response = new Response
            {
                ProtocolVersion = ProtocolVersion,
                RequestId = request.RequestId,
            };

            switch (request.BodyCase)
            {
                case Request.BodyOneofCase.Hello:
                    response.Hello = new HelloResponse
                    {
                        Version = ProtocolVersion,
                        Implementation = "csharp-sidecar",
                    };
                    break;
                case Request.BodyOneofCase.AllocEnv:
                    response.Operation = backend.AllocEnv();
                    break;
                case Request.BodyOneofCase.FreeEnv:
                    response.Operation = backend.FreeEnv();
                    close = true;
                    break;
                case Request.BodyOneofCase.SetEnvAttr:
                    response.Operation = backend.SetEnvAttr(
                        request.SetEnvAttr.Attribute,
                        request.SetEnvAttr.Value);
                    break;
                case Request.BodyOneofCase.AllocConnect:
                    response.Operation = backend.AllocConnect();
                    break;
                case Request.BodyOneofCase.Connect:
                    response.Operation = backend.Connect(
                        request.Connect.ConnectionId,
                        request.Connect.ConnectionString);
                    break;
                case Request.BodyOneofCase.Disconnect:
                    response.Operation = backend.Disconnect(request.Disconnect.ConnectionId);
                    break;
                case Request.BodyOneofCase.FreeConnect:
                    response.Operation = backend.FreeConnect(request.FreeConnect.ConnectionId);
                    break;
                case Request.BodyOneofCase.FreeStmt:
                    response.Operation = backend.FreeStmt(
                        request.FreeStmt.ConnectionId,
                        request.FreeStmt.StatementId);
                    break;
                default:
                    close = true;
                    response.Operation = Failure("08001", "request had no body");
                    break;
            }

            return response;
        }

        public static OperationResponse Success(ulong connectionId = 0)
        {
            return new OperationResponse { Success = true, ConnectionId = connectionId };
        }

        public static OperationResponse Failure(string sqlState, string message)
        {
            return new OperationResponse
            {
                Success = false,
                SqlState = sqlState,
                ErrorMessage = message,
            };
        }

        private static Response Operation(ulong requestId, OperationResponse operation)
        {
            return new Response
            {
                ProtocolVersion = ProtocolVersion,
                RequestId = requestId,
                Operation = operation,
            };
        }
    }

    /// <summary>Connects to the data source through System.Data.Odbc.</summary>
    public sealed class OdbcBackend : ISidecarBackend, IDisposable
    {
        private const int SqlAttrOdbcVersion = 200;

        private readonly Dictionary<ulong, OdbcConnection?> connections = new();
        private ulong nextConnectionId = 1;

        public OperationResponse AllocEnv()
        {
            return SidecarServer.Success();
        }

        public OperationResponse FreeEnv()
        {
            DisposeConnections();
            return SidecarServer.Success();
        }

        public OperationResponse SetEnvAttr(int attribute, long value)
        {
            if (attribute != SqlAttrOdbcVersion)
            {
                return SidecarServer.Failure("HY092", "unsupported environment attribute");
            }
            if (value != 2 && value != 3)
            {
                return SidecarServer.Failure("HY024", "invalid SQL_ATTR_ODBC_VERSION value");
            }
            return SidecarServer.Success();
        }

        public OperationResponse AllocConnect()
        {
            ulong connectionId = nextConnectionId++;
            connections[connectionId] = null;
            return SidecarServer.Success(connectionId);
        }

        public OperationResponse Connect(ulong connectionId, string connectionString)
        {
            if (!connections.ContainsKey(connectionId))
            {
                return SidecarServer.Failure("HY000", "unknown connection id");
            }
            if (string.IsNullOrWhiteSpace(connectionString))
            {
                return SidecarServer.Failure("08001", "the connection string is empty");
            }

            try
            {
                var connection = new OdbcConnection(connectionString);
                connection.Open();
                connections[connectionId]?.Dispose();
                connections[connectionId] = connection;
                return SidecarServer.Success(connectionId);
            }
            catch (OdbcException ex)
            {
                string sqlState = ex.Errors.Count > 0 ? ex.Errors[0].SQLState : "HY000";
                return SidecarServer.Failure(sqlState, ex.Message);
            }
            catch (Exception ex)
            {
                return SidecarServer.Failure("HY000", ex.Message);
            }
        }

        public OperationResponse Disconnect(ulong connectionId)
        {
            if (connections.TryGetValue(connectionId, out OdbcConnection? connection)
                && connection is not null)
            {
                connection.Dispose();
                connections[connectionId] = null;
                return SidecarServer.Success(connectionId);
            }
            return SidecarServer.Failure("08003", "connection not open");
        }

        public OperationResponse FreeConnect(ulong connectionId)
        {
            if (connections.Remove(connectionId, out OdbcConnection? connection))
            {
                connection?.Dispose();
            }
            return SidecarServer.Success(connectionId);
        }

        public OperationResponse FreeStmt(ulong connectionId, ulong statementId)
        {
            return SidecarServer.Success(connectionId);
        }

        public void Dispose()
        {
            DisposeConnections();
        }

        private void DisposeConnections()
        {
            foreach (OdbcConnection? connection in connections.Values)
            {
                connection?.Dispose();
            }
            connections.Clear();
        }
    }
}
