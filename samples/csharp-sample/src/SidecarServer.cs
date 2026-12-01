using FlexConnect.Odbc.Proto;
using Google.Protobuf;
using System.Data.Odbc;
using System.Text;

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
        OperationResponse ExecDirect(ulong connectionId, ulong statementId, string query, uint maxRows);
        OperationResponse Fetch(ulong connectionId, ulong statementId, uint maxRows);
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
                case Request.BodyOneofCase.ExecDirect:
                    response.Operation = backend.ExecDirect(
                        request.ExecDirect.ConnectionId,
                        request.ExecDirect.StatementId,
                        request.ExecDirect.Query,
                        request.ExecDirect.MaxRows);
                    break;
                case Request.BodyOneofCase.Fetch:
                    response.Operation = backend.Fetch(
                        request.Fetch.ConnectionId,
                        request.Fetch.StatementId,
                        request.Fetch.MaxRows);
                    break;
                case Request.BodyOneofCase.Prepare:
                case Request.BodyOneofCase.Execute:
                    response.Operation = Failure("HY010", "not implemented");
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
            return new OperationResponse
            {
                Success = true,
                ConnectionId = connectionId,
            };
        }

        public static OperationResponse Success(ulong connectionId, Result result, Page page)
        {
            return new OperationResponse
            {
                Success = true,
                ConnectionId = connectionId,
                Result = result,
                Page = page,
            };
        }

        public static OperationResponse SuccessWithPage(ulong connectionId, Page page)
        {
            return new OperationResponse
            {
                Success = true,
                ConnectionId = connectionId,
                Page = page,
            };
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

        public OperationResponse ExecDirect(
            ulong connectionId,
            ulong statementId,
            string query,
            uint maxRows)
        {
            if (!connections.TryGetValue(connectionId, out OdbcConnection? connection)
                || connection is null)
            {
                return SidecarServer.Failure("08003", "connection not open");
            }
            if (string.IsNullOrEmpty(query))
            {
                return SidecarServer.Success(connectionId, new Result(), new Page());
            }

            try
            {
                using OdbcCommand command = connection.CreateCommand();
                command.CommandText = query;
                using OdbcDataReader reader = command.ExecuteReader();

                var result = new Result();
                for (int i = 0; i < reader.FieldCount; i++)
                {
                    result.Columns.Add(new Column
                    {
                        Name = reader.GetName(i),
                        TypeCode = 0,
                        ColumnSize = 0,
                        DecimalDigits = 0,
                        Nullable = true,
                    });
                }

                var page = new Page();
                if (maxRows == 0)
                {
                    while (reader.Read())
                    {
                        page.Rows.Add(ReadRow(reader));
                    }
                }
                else
                {
                    while (page.Rows.Count < maxRows && reader.Read())
                    {
                        page.Rows.Add(ReadRow(reader));
                    }
                    if (page.Rows.Count >= maxRows && reader.Read())
                    {
                        page.HasMore = true;
                    }
                }
                return SidecarServer.Success(connectionId, result, page);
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

        public OperationResponse Fetch(ulong connectionId, ulong statementId, uint maxRows)
        {
            if (!connections.TryGetValue(connectionId, out OdbcConnection? connection)
                || connection is null)
            {
                return SidecarServer.Failure("08003", "connection not open");
            }
            // The ODBC backend has no cursor state yet; ExecDirect has already
            // delivered the result page.
            return SidecarServer.SuccessWithPage(connectionId, new Page());
        }

        private static Row ReadRow(OdbcDataReader reader)
        {
            var row = new Row();
            for (int i = 0; i < reader.FieldCount; i++)
            {
                object value = reader.GetValue(i);
                if (value is DBNull)
                {
                    row.Cells.Add(new Cell { Null = true });
                }
                else
                {
                    byte[] bytes = Encoding.UTF8.GetBytes(value.ToString() ?? string.Empty);
                    row.Cells.Add(new Cell
                    {
                        Null = false,
                        Indicator = bytes.Length,
                        Value = ByteString.CopyFrom(bytes),
                    });
                }
            }
            return row;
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
