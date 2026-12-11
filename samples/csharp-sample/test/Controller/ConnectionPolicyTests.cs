using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Backend;
using FlexOdbc.Sidecar.CSharp.Controller;
using Xunit;

namespace FlexOdbc.Sidecar.CSharp.Tests;

/// <summary>The forwarded connection attribute policy (ADR 0012).</summary>
public class ConnectionPolicyTests
{
    private const int SqlAttrAccessMode = 101;
    private const int SqlAttrAutocommit = 102;
    private const int SqlAttrLoginTimeout = 103;
    private const int SqlAttrTrace = 104;
    private const int SqlAttrTxnIsolation = 108;
    private const int SqlAttrCurrentCatalog = 109;
    private const int SqlAttrQuietMode = 111;
    private const int SqlAttrPacketSize = 112;
    private const int SqlAttrConnectionTimeout = 113;
    private const int SqlAttrAutoIpd = 10001;
    private const int SqlAttrMetadataId = 10014;

    private static (CsvBackend Backend, ulong ConnectionId) Connected()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        return (backend, connectionId);
    }

    private static AttributeResponse Set(
        CsvBackend backend,
        ulong connectionId,
        int attribute,
        ulong value)
    {
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 31,
            SetAttribute = new SetAttributeRequest
            {
                Scope = AttributeScope.Connection,
                ConnectionId = connectionId,
                StatementId = 0,
                Attribute = attribute,
                Integer = value,
            },
        };
        RoutingResult result = RequestRouter.Route(request, backend);
        Assert.Equal(Response.BodyOneofCase.Attribute, result.Response.BodyCase);
        return result.Response.Attribute;
    }

    private static AttributeResponse SetText(
        CsvBackend backend,
        ulong connectionId,
        int attribute,
        string text)
    {
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 32,
            SetAttribute = new SetAttributeRequest
            {
                Scope = AttributeScope.Connection,
                ConnectionId = connectionId,
                Attribute = attribute,
                Text = text,
            },
        };
        RoutingResult result = RequestRouter.Route(request, backend);
        return result.Response.Attribute;
    }

    private static AttributeResponse SetNull(
        CsvBackend backend,
        ulong connectionId,
        int attribute)
    {
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 33,
            SetAttribute = new SetAttributeRequest
            {
                Scope = AttributeScope.Connection,
                ConnectionId = connectionId,
                Attribute = attribute,
                Null = true,
            },
        };
        RoutingResult result = RequestRouter.Route(request, backend);
        return result.Response.Attribute;
    }

    private static AttributeResponse Get(CsvBackend backend, ulong connectionId, int attribute)
    {
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 34,
            GetAttribute = new GetAttributeRequest
            {
                Scope = AttributeScope.Connection,
                ConnectionId = connectionId,
                Attribute = attribute,
            },
        };
        RoutingResult result = RequestRouter.Route(request, backend);
        Assert.Equal(Response.BodyOneofCase.Attribute, result.Response.BodyCase);
        return result.Response.Attribute;
    }

    [Fact]
    public void ConnectionAttributePolicyMatchesTheReferenceTable()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.Equal(0ul, Get(backend, connectionId, SqlAttrAccessMode).Integer);
        Assert.True(Set(backend, connectionId, SqlAttrAccessMode, 1).Success);
        Assert.Equal(1ul, Get(backend, connectionId, SqlAttrAccessMode).Integer);
        Assert.Equal("HY024", Set(backend, connectionId, SqlAttrAccessMode, 99).SqlState);

        Assert.True(Set(backend, connectionId, SqlAttrLoginTimeout, 30).Success);
        Assert.Equal(30ul, Get(backend, connectionId, SqlAttrLoginTimeout).Integer);
        Assert.Equal(
            "HY024",
            Set(backend, connectionId, SqlAttrConnectionTimeout, ulong.MaxValue).SqlState);
        Assert.Equal(0ul, Get(backend, connectionId, SqlAttrConnectionTimeout).Integer);
        Assert.True(Set(backend, connectionId, SqlAttrPacketSize, 4096).Success);
        Assert.Equal(4096ul, Get(backend, connectionId, SqlAttrPacketSize).Integer);
        Assert.True(Set(backend, connectionId, SqlAttrQuietMode, 0x1234).Success);
        Assert.Equal(0x1234ul, Get(backend, connectionId, SqlAttrQuietMode).Integer);

        Assert.Equal("HYC00", Set(backend, connectionId, SqlAttrAutocommit, 0).SqlState);
        Assert.Equal("HYC00", Set(backend, connectionId, SqlAttrTxnIsolation, 8).SqlState);
        Assert.Equal("HY092", Set(backend, connectionId, SqlAttrAutoIpd, 0).SqlState);
        Assert.Equal(0ul, Get(backend, connectionId, SqlAttrAutoIpd).Integer);

        foreach (int attribute in new[] { SqlAttrMetadataId, SqlAttrTrace })
        {
            Assert.Equal("HYC00", Set(backend, connectionId, attribute, 0).SqlState);
            Assert.Equal("HYC00", Get(backend, connectionId, attribute).SqlState);
        }

        Assert.Equal("HY092", Set(backend, connectionId, 9999, 0).SqlState);
        Assert.Equal("HY092", Get(backend, connectionId, 9999).SqlState);
    }

    [Fact]
    public void CurrentCatalogRoundTripsAndReportsNoData()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        AttributeResponse unset = Get(backend, connectionId, SqlAttrCurrentCatalog);
        Assert.False(unset.Success);
        Assert.Equal(OperationStatus.NoData, unset.Status);

        Assert.True(SetText(backend, connectionId, SqlAttrCurrentCatalog, "sales").Success);
        AttributeResponse catalog = Get(backend, connectionId, SqlAttrCurrentCatalog);
        Assert.True(catalog.Success);
        Assert.Equal("sales", catalog.Text);

        Assert.Equal("HY009", SetNull(backend, connectionId, SqlAttrCurrentCatalog).SqlState);
    }

    [Fact]
    public void ConnectionStoreIsPerConnectionAndSurvivesDisconnect()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong first = backend.AllocConnect().ConnectionId;
        ulong second = backend.AllocConnect().ConnectionId;

        Assert.True(Set(backend, first, SqlAttrAccessMode, 1).Success);
        Assert.Equal(0ul, Get(backend, second, SqlAttrAccessMode).Integer);

        Assert.True(backend.Connect(first, "DSN=mock").Success);
        Assert.True(backend.Disconnect(first).Success);
        Assert.Equal(1ul, Get(backend, first, SqlAttrAccessMode).Integer);

        backend.FreeConnect(first);
        Assert.Equal("HY000", Get(backend, first, SqlAttrAccessMode).SqlState);
    }
}
