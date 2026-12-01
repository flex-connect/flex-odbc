using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp;
using Xunit;

namespace FlexOdbc.Sidecar.CSharp.Tests
{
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
            var backend = new DemoBackend();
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
                    Query = "select 1",
                    MaxRows = 0,
                },
            };

            Response response = SidecarServer.Handle(request, backend, out bool close);

            Assert.False(close);
            Assert.True(response.Operation.Success);
            Assert.Single(response.Operation.Result.Columns);
            Assert.Equal(6, response.Operation.Page.Rows.Count);
        }

        [Fact]
        public void DispatchesFetch()
        {
            var backend = new DemoBackend();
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
            var backend = new DemoBackend();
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
    {        [Fact]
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

    public class DemoBackendTests
    {
        [Fact]
        public void AllocatesConnectsAndDisconnects()
        {
            var backend = new DemoBackend();
            OperationResponse allocated = backend.AllocConnect();
            ulong connectionId = allocated.ConnectionId;

            Assert.True(allocated.Success);
            Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
            Assert.True(backend.Disconnect(connectionId).Success);
            Assert.True(backend.FreeConnect(connectionId).Success);
        }

        [Fact]
        public void RejectsFailingConnectionString()
        {
            var backend = new DemoBackend();
            ulong connectionId = backend.AllocConnect().ConnectionId;

            Assert.Equal("08001", backend.Connect(connectionId, "  ").SqlState);
            Assert.Equal("28000", backend.Connect(connectionId, "DSN=FAIL").SqlState);
        }

        [Fact]
        public void FreesAStatement()
        {
            var backend = new DemoBackend();
            ulong connectionId = backend.AllocConnect().ConnectionId;

            OperationResponse response = backend.FreeStmt(connectionId, 7);

            Assert.True(response.Success);
            Assert.Equal(connectionId, response.ConnectionId);
        }

        [Fact]
        public void ValidatesEnvironmentAttributes()
        {
            var backend = new DemoBackend();

            Assert.True(backend.SetEnvAttr(200, 3).Success);
            Assert.Equal("HY024", backend.SetEnvAttr(200, 99).SqlState);
            Assert.Equal("HY092", backend.SetEnvAttr(1234, 3).SqlState);
        }

        [Fact]
        public void ExecDirectReturnsSixRows()
        {
            var backend = new DemoBackend();
            ulong connectionId = backend.AllocConnect().ConnectionId;
            Assert.True(backend.Connect(connectionId, "DSN=mock").Success);

            OperationResponse response = backend.ExecDirect(
                connectionId,
                1,
                "select customer_id from customers order by customer_id",
                0);

            Assert.True(response.Success);
            Assert.Single(response.Result.Columns);
            Assert.Equal(6, response.Page.Rows.Count);
            Assert.False(response.Page.HasMore);
            Assert.False(response.Page.Rows[0].Cells[0].Null);
            Assert.Equal("1", response.Page.Rows[0].Cells[0].Value.ToStringUtf8());
            Assert.Equal(1, response.Page.Rows[0].Cells[0].Indicator);
        }

        [Fact]
        public void ExecDirectReturnsNoRowsForAnEmptyResultSet()
        {
            var backend = new DemoBackend();
            ulong connectionId = backend.AllocConnect().ConnectionId;
            Assert.True(backend.Connect(connectionId, "DSN=mock").Success);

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
            var backend = new DemoBackend();
            ulong connectionId = backend.AllocConnect().ConnectionId;
            Assert.True(backend.Connect(connectionId, "DSN=mock").Success);

            OperationResponse response = backend.Fetch(connectionId, 1, 0);

            Assert.True(response.Success);
            Assert.Empty(response.Page.Rows);
        }

        [Fact]
        public void FetchRequiresAConnectedConnection()
        {
            var backend = new DemoBackend();
            ulong connectionId = backend.AllocConnect().ConnectionId;

            Assert.Equal("08003", backend.Fetch(connectionId, 1, 0).SqlState);
            Assert.Equal("08003", backend.Fetch(99, 1, 0).SqlState);
        }

        [Fact]
        public void ExecDirectRequiresAConnectedConnection()
        {
            var backend = new DemoBackend();
            ulong connectionId = backend.AllocConnect().ConnectionId;

            Assert.Equal("08003", backend.ExecDirect(connectionId, 1, "select 1", 0).SqlState);
            Assert.Equal("08003", backend.ExecDirect(99, 1, "select 1", 0).SqlState);
        }
    }
}
