using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp;
using Xunit;

namespace FlexOdbc.Sidecar.CSharp.Tests
{
    internal static class FixtureData
    {
        public static string DataDirectory()
        {
            var directory = new DirectoryInfo(AppContext.BaseDirectory);
            while (directory is not null)
            {
                string candidate = Path.Combine(
                    directory.FullName,
                    "test-harness",
                    "data",
                    "customers.csv");
                if (File.Exists(candidate))
                {
                    return Path.GetDirectoryName(candidate)!;
                }
                directory = directory.Parent;
            }
            throw new DirectoryNotFoundException(
                $"test-harness/data not found above {AppContext.BaseDirectory}");
        }

        public static CsvBackend Backend()
        {
            return CsvBackend.Load(DataDirectory());
        }
    }

    public class SidecarServerTests
    {
        [Fact]
        public void HelloUsesProtocolVersionOne()
        {
            using var backend = new OdbcBackend();
            var request = new Request
            {
                ProtocolVersion = 1,
                RequestId = 5,
                Hello = new HelloRequest(),
            };

            Response response = SidecarServer.Handle(request, backend, out bool close);

            Assert.False(close);
            Assert.Equal(Response.BodyOneofCase.Hello, response.BodyCase);
            Assert.Equal(1u, response.Hello.Version);
            Assert.Equal(5ul, response.RequestId);
        }

        [Fact]
        public void RejectsWrongProtocolVersionAndCloses()
        {
            using var backend = new OdbcBackend();
            var request = new Request
            {
                ProtocolVersion = 2,
                RequestId = 6,
                Hello = new HelloRequest(),
            };

            Response response = SidecarServer.Handle(request, backend, out bool close);

            Assert.True(close);
            Assert.Equal(Response.BodyOneofCase.Operation, response.BodyCase);
            Assert.False(response.Operation.Success);
            Assert.Equal("08001", response.Operation.SqlState);
        }

        [Fact]
        public void FreeEnvClosesTheSidecar()
        {
            using var backend = new OdbcBackend();
            var request = new Request
            {
                ProtocolVersion = 1,
                RequestId = 7,
                FreeEnv = new FreeEnvRequest(),
            };

            Response response = SidecarServer.Handle(request, backend, out bool close);

            Assert.True(close);
            Assert.True(response.Operation.Success);
        }

        [Fact]
        public void DispatchesAllocEnv()
        {
            using var backend = new OdbcBackend();
            var request = new Request
            {
                ProtocolVersion = 1,
                RequestId = 8,
                AllocEnv = new AllocEnvRequest(),
            };

            Response response = SidecarServer.Handle(request, backend, out bool close);

            Assert.False(close);
            Assert.True(response.Operation.Success);
        }

        [Fact]
        public void DispatchesExecDirect()
        {
            CsvBackend backend = FixtureData.Backend();
            ulong connectionId = backend.AllocConnect().ConnectionId;
            Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
            var request = new Request
            {
                ProtocolVersion = 1,
                RequestId = 9,
                ExecDirect = new ExecDirectRequest
                {
                    ConnectionId = connectionId,
                    StatementId = 1,
                    Query = "select customer_id from customers order by customer_id",
                    MaxRows = 0,
                },
            };

            Response response = SidecarServer.Handle(request, backend, out bool close);

            Assert.False(close);
            Assert.True(response.Operation.Success);
            Assert.Single(response.Operation.Result.Columns);
            Assert.Equal(2, response.Operation.Page.Rows.Count);
            Assert.True(response.Operation.Page.HasMore);
        }

        [Fact]
        public void DispatchesFetch()
        {
            CsvBackend backend = FixtureData.Backend();
            ulong connectionId = backend.AllocConnect().ConnectionId;
            Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
            var request = new Request
            {
                ProtocolVersion = 1,
                RequestId = 11,
                Fetch = new FetchRequest
                {
                    ConnectionId = connectionId,
                    StatementId = 1,
                    MaxRows = 0,
                },
            };

            Response response = SidecarServer.Handle(request, backend, out bool close);

            Assert.False(close);
            Assert.True(response.Operation.Success);
            Assert.Empty(response.Operation.Page.Rows);
        }

        [Fact]
        public void RejectsPrepareAsNotImplemented()
        {
            CsvBackend backend = FixtureData.Backend();
            var request = new Request
            {
                ProtocolVersion = 1,
                RequestId = 10,
                Prepare = new PrepareRequest
                {
                    ConnectionId = 1,
                    StatementId = 1,
                    Query = "select 1",
                },
            };

            Response response = SidecarServer.Handle(request, backend, out bool close);

            Assert.False(close);
            Assert.False(response.Operation.Success);
            Assert.Equal("HY010", response.Operation.SqlState);
        }
    }

    public class OdbcBackendTests
    {
        [Fact]
        public void AllocConnectReturnsUniqueIds()
        {
            using var backend = new OdbcBackend();

            OperationResponse first = backend.AllocConnect();
            OperationResponse second = backend.AllocConnect();

            Assert.True(first.Success && second.Success);
            Assert.NotEqual(first.ConnectionId, second.ConnectionId);
        }

        [Fact]
        public void EmptyConnectionStringIsRejected()
        {
            using var backend = new OdbcBackend();
            ulong connectionId = backend.AllocConnect().ConnectionId;

            OperationResponse response = backend.Connect(connectionId, "  ");

            Assert.False(response.Success);
            Assert.Equal("08001", response.SqlState);
        }

        [Fact]
        public void UnknownConnectionsAreRejected()
        {
            using var backend = new OdbcBackend();

            Assert.Equal("HY000", backend.Connect(99, "DSN=mock").SqlState);
            Assert.Equal("08003", backend.Disconnect(99).SqlState);
        }

        [Fact]
        public void ValidatesEnvironmentAttributes()
        {
            using var backend = new OdbcBackend();

            Assert.True(backend.SetEnvAttr(200, 3).Success);
            Assert.Equal("HY024", backend.SetEnvAttr(200, 99).SqlState);
            Assert.Equal("HY092", backend.SetEnvAttr(1234, 3).SqlState);
        }

        [Fact]
        public void AllocatesAndFreesConnections()
        {
            using var backend = new OdbcBackend();
            OperationResponse allocated = backend.AllocConnect();

            Assert.True(allocated.Success);
            Assert.Equal("08003", backend.Disconnect(allocated.ConnectionId).SqlState);
            Assert.True(backend.FreeConnect(allocated.ConnectionId).Success);
        }
    }

    public class CsvBackendTests
    {
        private static (CsvBackend Backend, ulong ConnectionId) Connected()
        {
            CsvBackend backend = FixtureData.Backend();
            ulong connectionId = backend.AllocConnect().ConnectionId;
            Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
            return (backend, connectionId);
        }

        [Fact]
        public void AllocatesConnectsAndDisconnects()
        {
            (CsvBackend backend, ulong connectionId) = Connected();

            Assert.True(backend.Disconnect(connectionId).Success);
            Assert.True(backend.FreeConnect(connectionId).Success);
        }

        [Fact]
        public void RejectsFailingConnectionString()
        {
            CsvBackend backend = FixtureData.Backend();
            ulong connectionId = backend.AllocConnect().ConnectionId;

            Assert.Equal("08001", backend.Connect(connectionId, "  ").SqlState);
            Assert.Equal("28000", backend.Connect(connectionId, "DSN=FAIL").SqlState);
        }

        [Fact]
        public void RejectsUnknownConnections()
        {
            CsvBackend backend = FixtureData.Backend();

            Assert.Equal("HY000", backend.Connect(99, "DSN=mock").SqlState);
            Assert.Equal("08003", backend.Disconnect(99).SqlState);
        }

        [Fact]
        public void ValidatesEnvironmentAttributes()
        {
            CsvBackend backend = FixtureData.Backend();

            Assert.True(backend.SetEnvAttr(200, 3).Success);
            Assert.Equal("HY024", backend.SetEnvAttr(200, 99).SqlState);
            Assert.Equal("HY092", backend.SetEnvAttr(1234, 3).SqlState);
        }

        [Fact]
        public void ExecDirectReturnsTheFirstPage()
        {
            (CsvBackend backend, ulong connectionId) = Connected();

            OperationResponse response = backend.ExecDirect(
                connectionId,
                1,
                "select customer_id from customers order by customer_id",
                0);

            Assert.True(response.Success);
            Assert.Equal("customer_id", response.Result.Columns[0].Name);
            Assert.Equal(2, response.Page.Rows.Count);
            Assert.True(response.Page.HasMore);
            Assert.Equal("1", response.Page.Rows[0].Cells[0].Value.ToStringUtf8());
            Assert.Equal("2", response.Page.Rows[1].Cells[0].Value.ToStringUtf8());
        }

        [Fact]
        public void PagesContinueUntilNoRowsRemain()
        {
            (CsvBackend backend, ulong connectionId) = Connected();
            backend.ExecDirect(
                connectionId,
                1,
                "select customer_id from customers order by customer_id",
                0);

            Assert.Equal(2, backend.Fetch(connectionId, 1, 0).Page.Rows.Count);
            OperationResponse last = backend.Fetch(connectionId, 1, 0);
            Assert.Equal(2, last.Page.Rows.Count);
            Assert.False(last.Page.HasMore);
            Assert.Empty(backend.Fetch(connectionId, 1, 0).Page.Rows);
        }

        [Fact]
        public void ExecDirectReturnsNoRowsForAnEmptyResultSet()
        {
            (CsvBackend backend, ulong connectionId) = Connected();

            OperationResponse response = backend.ExecDirect(
                connectionId,
                1,
                "select customer_id from customers where 1 = 0",
                0);

            Assert.True(response.Success);
            Assert.Single(response.Result.Columns);
            Assert.Empty(response.Page.Rows);
        }

        [Fact]
        public void FetchReturnsAnEmptyPage()
        {
            (CsvBackend backend, ulong connectionId) = Connected();

            OperationResponse response = backend.Fetch(connectionId, 1, 0);

            Assert.True(response.Success);
            Assert.Empty(response.Page.Rows);
        }

        [Fact]
        public void FetchRequiresAConnectedConnection()
        {
            CsvBackend backend = FixtureData.Backend();
            ulong connectionId = backend.AllocConnect().ConnectionId;

            Assert.Equal("08003", backend.Fetch(connectionId, 1, 0).SqlState);
            Assert.Equal("08003", backend.Fetch(99, 1, 0).SqlState);
        }

        [Fact]
        public void ExecDirectRequiresAConnectedConnection()
        {
            CsvBackend backend = FixtureData.Backend();
            ulong connectionId = backend.AllocConnect().ConnectionId;

            Assert.Equal("08003", backend.ExecDirect(connectionId, 1, "select 1", 0).SqlState);
            Assert.Equal("08003", backend.ExecDirect(99, 1, "select 1", 0).SqlState);
        }

        [Fact]
        public void RejectsUnknownQueries()
        {
            (CsvBackend backend, ulong connectionId) = Connected();

            OperationResponse response = backend.ExecDirect(
                connectionId,
                1,
                "select * from nowhere",
                0);

            Assert.False(response.Success);
            Assert.Equal("HY000", response.SqlState);
        }

        [Fact]
        public void QueryCasesReturnTheExpectedShapes()
        {
            (CsvBackend backend, ulong connectionId) = Connected();

            OperationResponse customers = backend.ExecDirect(
                connectionId,
                1,
                "select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id",
                0);
            Assert.Equal(7, customers.Result.Columns.Count);
            Assert.Equal("name", customers.Result.Columns[1].Name);
            Assert.Equal(2, customers.Page.Rows.Count);
            Assert.Equal("Alice", customers.Page.Rows[0].Cells[1].Value.ToStringUtf8());
            Assert.Equal("5000.00", customers.Page.Rows[0].Cells[4].Value.ToStringUtf8());
            Assert.Equal("true", customers.Page.Rows[0].Cells[5].Value.ToStringUtf8());

            OperationResponse revenue = backend.ExecDirect(
                connectionId,
                2,
                "select c.country, sum(o.revenue) as revenue from customers c join orders o on c.customer_id = o.customer_id group by c.country order by c.country",
                0);
            Assert.Equal("CA", revenue.Page.Rows[0].Cells[0].Value.ToStringUtf8());
            Assert.Equal("50.25", revenue.Page.Rows[0].Cells[1].Value.ToStringUtf8());
        }

        [Fact]
        public void FreesAStatementAndItsCursor()
        {
            (CsvBackend backend, ulong connectionId) = Connected();
            Assert.True(backend.ExecDirect(
                connectionId,
                7,
                "select customer_id from customers order by customer_id",
                0).Success);

            OperationResponse response = backend.FreeStmt(connectionId, 7);

            Assert.True(response.Success);
            Assert.Equal(connectionId, response.ConnectionId);
            Assert.Empty(backend.Fetch(connectionId, 7, 0).Page.Rows);
        }

        [Fact]
        public void LoadingAMissingDirectoryFails()
        {
            InvalidOperationException error = Assert.Throws<InvalidOperationException>(
                () => CsvBackend.Load(Path.Combine(Path.GetTempPath(), "flex-odbc-missing-data")));

            Assert.Contains("customers.csv", error.Message);
        }

        [Fact]
        public void RejectsImpossibleCalendarDates()
        {
            string directory = Path.Combine(
                Path.GetTempPath(),
                "flex-odbc-bad-date-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(directory);
            try
            {
                File.WriteAllText(
                    Path.Combine(directory, "customers.csv"),
                    "customer_id,name,country,created_at,credit_limit,active,rating\n"
                    + "1,Alice,US,2023-02-31T00:00:00Z,5000.00,true,4.5\n");
                File.WriteAllText(
                    Path.Combine(directory, "orders.csv"),
                    "order_id,customer_id,revenue,order_ts,discount_rate,quantity,paid\n");

                InvalidOperationException error = Assert.Throws<InvalidOperationException>(
                    () => CsvBackend.Load(directory));

                Assert.Contains("2023-02-31", error.Message);
            }
            finally
            {
                Directory.Delete(directory, true);
            }
        }
    }
}
