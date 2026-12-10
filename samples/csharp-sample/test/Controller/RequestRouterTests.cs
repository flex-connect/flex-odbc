using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Backend;
using FlexOdbc.Sidecar.CSharp.Controller;
using Xunit;

namespace FlexOdbc.Sidecar.CSharp.Tests;

public class RequestRouterTests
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

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.Equal(Response.BodyOneofCase.Hello, result.Response.BodyCase);
        Assert.Equal(1u, result.Response.Hello.Version);
        Assert.Equal(5ul, result.Response.RequestId);
        // The ODBC backend cannot retain a bounded snapshot.
        Assert.False(result.Response.Hello.SupportsStaticCursor);
    }

    [Fact]
    public void CsvBackendHelloAdvertisesStaticCursor()
    {
        CsvBackend backend = FixtureData.Backend();
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 16,
            Hello = new HelloRequest(),
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.Equal(Response.BodyOneofCase.Hello, result.Response.BodyCase);
        Assert.True(result.Response.Hello.SupportsStaticCursor);
        Assert.True(result.Response.Hello.SupportsAuthRefresh);
    }

    [Fact]
    public void DispatchesRefreshAuthToItsOwnReplyBody()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 17,
            RefreshAuth = new RefreshAuthRequest
            {
                ConnectionId = connectionId,
                Auth = new OAuth2Auth
                {
                    AccessToken = "refreshed",
                    TokenType = "Bearer",
                },
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.Equal(Response.BodyOneofCase.RefreshAuth, result.Response.BodyCase);
        Assert.True(result.Response.RefreshAuth.Success);
        Assert.Equal(
            "refreshed",
            backend.HeldTokenForTest(connectionId)!.AccessToken);
    }

    [Fact]
    public void RefreshAuthReplyCarriesTheRejectionState()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 18,
            RefreshAuth = new RefreshAuthRequest
            {
                ConnectionId = connectionId,
                Auth = new OAuth2Auth
                {
                    AccessToken = string.Empty,
                    TokenType = "Bearer",
                },
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.Equal(Response.BodyOneofCase.RefreshAuth, result.Response.BodyCase);
        Assert.False(result.Response.RefreshAuth.Success);
        Assert.Equal("HY000", result.Response.RefreshAuth.SqlState);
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

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.True(result.Close);
        Assert.Equal(Response.BodyOneofCase.Operation, result.Response.BodyCase);
        Assert.False(result.Response.Operation.Success);
        Assert.Equal("08001", result.Response.Operation.SqlState);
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

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.True(result.Close);
        Assert.True(result.Response.Operation.Success);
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

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.True(result.Response.Operation.Success);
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

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.True(result.Response.Operation.Success);
        Assert.Single(result.Response.Operation.Result.Columns);
        Assert.Equal(2, result.Response.Operation.Page.Rows.Count);
        Assert.True(result.Response.Operation.Page.HasMore);
    }

    [Fact]
    public void DispatchesExecDirectParameters()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 10,
            ExecDirect = new ExecDirectRequest
            {
                ConnectionId = connectionId,
                StatementId = 1,
                Query = "select name from customers where customer_id = ?",
                MaxRows = 0,
                Parameters =
                {
                    new Parameter
                    {
                        Number = 1,
                        SqlType = 4,
                        Value = new Cell
                        {
                            Null = false,
                            Value = new Value { Integer = 2 },
                        },
                    },
                },
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.True(result.Response.Operation.Success);
        Assert.Equal("Bob", result.Response.Operation.Page.Rows[0].Cells[0].Value.Text);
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

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.True(result.Response.Operation.Success);
        Assert.Empty(result.Response.Operation.Page.Rows);
    }

    [Fact]
    public void DispatchesGetTables()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 14,
            GetTables = new GetTablesRequest
            {
                ConnectionId = connectionId,
                StatementId = 1,
                Table = "c%",
                MaxRows = 0,
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.True(result.Response.Operation.Success);
        Assert.Equal(5, result.Response.Operation.Result.Columns.Count);
        Assert.Single(result.Response.Operation.Page.Rows);
        Assert.Equal(
            "customers",
            result.Response.Operation.Page.Rows[0].Cells[2].Value.Text);
    }

    [Fact]
    public void DispatchesGetColumns()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 15,
            GetColumns = new GetColumnsRequest
            {
                ConnectionId = connectionId,
                StatementId = 1,
                Table = "customers",
                Column = "%e%",
                MaxRows = 0,
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.True(result.Response.Operation.Success);
        Assert.Equal(18, result.Response.Operation.Result.Columns.Count);
        Assert.Equal(2, result.Response.Operation.Page.Rows.Count);
        Assert.True(result.Response.Operation.Page.HasMore);
        Assert.Equal(
            "customer_id",
            result.Response.Operation.Page.Rows[0].Cells[3].Value.Text);
    }

    [Fact]
    public void DispatchesGetInfo()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 12,
            GetInfo = new GetInfoRequest
            {
                ConnectionId = connectionId,
                InfoType = 17,
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.Equal(Response.BodyOneofCase.GetInfo, result.Response.BodyCase);
        Assert.True(result.Response.GetInfo.Success);
        Assert.False(string.IsNullOrEmpty(result.Response.GetInfo.Text));
    }

    [Fact]
    public void DispatchesExecute()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select customer_id from customers order by customer_id").Success);
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 13,
            Execute = new ExecuteRequest
            {
                ConnectionId = connectionId,
                StatementId = 1,
                MaxRows = 0,
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.True(result.Response.Operation.Success);
        Assert.Single(result.Response.Operation.Result.Columns);
        Assert.Equal(2, result.Response.Operation.Page.Rows.Count);
    }

    [Fact]
    public void DispatchesExecuteParameters()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select name from customers where customer_id = ?").Success);
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 15,
            Execute = new ExecuteRequest
            {
                ConnectionId = connectionId,
                StatementId = 1,
                MaxRows = 0,
                Parameters =
                {
                    new Parameter
                    {
                        Number = 1,
                        SqlType = 4,
                        Value = new Cell
                        {
                            Null = false,
                            Value = new Value { Integer = 4 },
                        },
                    },
                },
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.True(result.Response.Operation.Success);
        Assert.Equal("Dan", result.Response.Operation.Page.Rows[0].Cells[0].Value.Text);
    }

    [Fact]
    public void DispatchesPrepare()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 10,
            Prepare = new PrepareRequest
            {
                ConnectionId = connectionId,
                StatementId = 1,
                Query = "select customer_id, name from customers order by customer_id",
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.True(result.Response.Operation.Success);
        Assert.Equal(2, result.Response.Operation.Result.Columns.Count);
        Assert.Null(result.Response.Operation.Page);
    }

    [Fact]
    public void DispatchesDescribeParam()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select customer_id from customers where customer_id = ?").Success);
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 14,
            DescribeParam = new DescribeParamRequest
            {
                ConnectionId = connectionId,
                StatementId = 1,
                ParameterNumber = 1,
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.Equal(Response.BodyOneofCase.DescribeParam, result.Response.BodyCase);
        Assert.True(result.Response.DescribeParam.Success);
        Assert.Equal(12, result.Response.DescribeParam.Parameter.DataType);
        Assert.Equal(10UL, result.Response.DescribeParam.Parameter.ColumnSize);
        Assert.Equal(1, result.Response.DescribeParam.Parameter.Nullable);
    }
}
