using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Backend;
using Xunit;

namespace FlexOdbc.Sidecar.CSharp.Tests;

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
    public void RefreshAuthRejectsANonOpenConnection()
    {
        using var backend = new OdbcBackend();
        var auth = new OAuth2Auth
        {
            AccessToken = "token",
            TokenType = "Bearer",
        };
        ulong allocated = backend.AllocConnect().ConnectionId;

        Assert.Equal("08003", backend.RefreshAuth(99, auth).SqlState);
        Assert.Equal("08003", backend.RefreshAuth(allocated, auth).SqlState);
        Assert.True(backend.FreeConnect(allocated).Success);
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
