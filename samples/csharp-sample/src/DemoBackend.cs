using FlexConnect.Odbc.Proto;

namespace FlexOdbc.Sidecar.CSharp
{
    /// <summary>A placeholder backend with an in-memory connection table.</summary>
    public sealed class DemoBackend : ISidecarBackend
    {
        private const int SqlAttrOdbcVersion = 200;

        private readonly Dictionary<ulong, bool> connections = new();
        private ulong nextConnectionId = 1;

        public OperationResponse AllocEnv()
        {
            return SidecarServer.Success();
        }

        public OperationResponse FreeEnv()
        {
            connections.Clear();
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
            connections[connectionId] = false;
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
            if (connectionString.Contains("FAIL"))
            {
                return SidecarServer.Failure(
                    "28000",
                    "the demo backend rejects connection strings containing FAIL");
            }
            connections[connectionId] = true;
            return SidecarServer.Success(connectionId);
        }

        public OperationResponse Disconnect(ulong connectionId)
        {
            if (connections.TryGetValue(connectionId, out bool connected) && connected)
            {
                connections[connectionId] = false;
                return SidecarServer.Success(connectionId);
            }
            return SidecarServer.Failure("08003", "connection not open");
        }

        public OperationResponse FreeConnect(ulong connectionId)
        {
            connections.Remove(connectionId);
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
            if (connections.TryGetValue(connectionId, out bool connected) && connected)
            {
                return SidecarServer.Success(connectionId, DemoResult(), DemoPage(query));
            }
            return SidecarServer.Failure("08003", "connection not open");
        }

        public OperationResponse Fetch(ulong connectionId, ulong statementId, uint maxRows)
        {
            if (connections.TryGetValue(connectionId, out bool connected) && connected)
            {
                return SidecarServer.SuccessWithPage(connectionId, new Page());
            }
            return SidecarServer.Failure("08003", "connection not open");
        }

        private static Result DemoResult()
        {
            var result = new Result();
            result.Columns.Add(new Column
            {
                Name = "customer_id",
                TypeCode = 4,
                ColumnSize = 10,
                Nullable = false,
            });
            return result;
        }

        private static Page DemoPage(string query)
        {
            var page = new Page();
            if (string.IsNullOrEmpty(query) || query.Contains("where 1 = 0"))
            {
                return page;
            }
            for (int i = 0; i < 6; i++)
            {
                page.Rows.Add(new Row());
            }
            return page;
        }
    }
}
