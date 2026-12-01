using FlexConnect.Odbc.Proto;
using Google.Protobuf;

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
                return SidecarServer.Success(connectionId, DemoResult(query), DemoPage(query));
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

        private static Result DemoResult(string query)
        {
            string name = "customer_id";
            int typeCode = 4;
            ulong columnSize = 10;
            bool nullable = false;
            if (query.Contains("select cast(null as int) as nullable_value"))
            {
                name = "nullable_value";
                nullable = true;
            }
            else if (query.Contains("select name from customers order by customer_id"))
            {
                name = "name";
                typeCode = -9;
                columnSize = 64;
            }

            var result = new Result();
            result.Columns.Add(new Column
            {
                Name = name,
                TypeCode = typeCode,
                ColumnSize = columnSize,
                Nullable = nullable,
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
            if (query.Contains("select cast(null as int) as nullable_value"))
            {
                var row = new Row();
                row.Cells.Add(new Cell { Null = true });
                page.Rows.Add(row);
                return page;
            }
            if (query.Contains("select name from customers order by customer_id"))
            {
                AddTextRows(page, new[] { "Alice", "Bob", "Carol", "Dan", "Eve", "Frank" });
                return page;
            }
            if (query.Contains("select customer_id from customers order by customer_id"))
            {
                AddTextRows(page, new[] { "1", "2", "3", "4", "5", "6" });
                return page;
            }
            for (int i = 0; i < 6; i++)
            {
                page.Rows.Add(new Row());
            }
            return page;
        }

        private static void AddTextRows(Page page, string[] values)
        {
            foreach (string value in values)
            {
                var row = new Row();
                row.Cells.Add(new Cell
                {
                    Null = false,
                    Indicator = value.Length,
                    Value = ByteString.CopyFromUtf8(value),
                });
                page.Rows.Add(row);
            }
        }
    }
}
