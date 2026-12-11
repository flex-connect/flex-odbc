using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Backend;
using FlexOdbc.Sidecar.CSharp.Controller;
using Xunit;

namespace FlexOdbc.Sidecar.CSharp.Tests;

public class AttributePolicyTests
{
    private const int SqlAttrNoscan = 2;
    private const int SqlAttrMaxLength = 3;
    private const int SqlAttrAsyncEnable = 4;
    private const int SqlAttrKeysetSize = 8;
    private const int SqlAttrSimulateCursor = 10;
    private const int SqlAttrUseBookmarks = 12;
    private const int SqlAttrEnableAutoIpd = 15;
    private const int SqlAttrParamBindType = 18;
    private const int SqlAttrParamsetSize = 22;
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
            RequestId = 21,
            SetAttribute = new SetAttributeRequest
            {
                Scope = AttributeScope.Statement,
                ConnectionId = connectionId,
                StatementId = 1,
                Attribute = attribute,
                Integer = value,
            },
        };
        RoutingResult result = RequestRouter.Route(request, backend);
        Assert.Equal(Response.BodyOneofCase.Attribute, result.Response.BodyCase);
        return result.Response.Attribute;
    }

    private static AttributeResponse Get(CsvBackend backend, ulong connectionId, int attribute)
    {
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 22,
            GetAttribute = new GetAttributeRequest
            {
                Scope = AttributeScope.Statement,
                ConnectionId = connectionId,
                StatementId = 1,
                Attribute = attribute,
            },
        };
        RoutingResult result = RequestRouter.Route(request, backend);
        Assert.Equal(Response.BodyOneofCase.Attribute, result.Response.BodyCase);
        return result.Response.Attribute;
    }

    [Fact]
    public void StatementAttributePolicyMatchesTheReferenceTable()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.True(Set(backend, connectionId, SqlAttrNoscan, 1).Success);
        Assert.Equal(1ul, Get(backend, connectionId, SqlAttrNoscan).Integer);

        foreach (ulong value in new ulong[] { 1, 2 })
        {
            AttributeResponse bookmarks = Set(backend, connectionId, SqlAttrUseBookmarks, value);
            Assert.False(bookmarks.Success);
            Assert.Equal("HYC00", bookmarks.SqlState);
        }
        AttributeResponse reply = Set(backend, connectionId, SqlAttrUseBookmarks, 99);
        Assert.False(reply.Success);
        Assert.Equal("HY024", reply.SqlState);
        Assert.Equal(0ul, Get(backend, connectionId, SqlAttrUseBookmarks).Integer);

        reply = Set(backend, connectionId, SqlAttrAsyncEnable, 1);
        Assert.False(reply.Success);
        Assert.Equal("HYC00", reply.SqlState);
        Assert.Equal(0ul, Get(backend, connectionId, SqlAttrAsyncEnable).Integer);

        reply = Set(backend, connectionId, SqlAttrKeysetSize, 3);
        Assert.True(reply.Success);
        Assert.Equal("01S02", reply.SqlState);
        Assert.Equal(0ul, reply.Integer);
        Assert.Equal(0ul, Get(backend, connectionId, SqlAttrKeysetSize).Integer);
        reply = Set(backend, connectionId, SqlAttrKeysetSize, ulong.MaxValue);
        Assert.False(reply.Success);
        Assert.Equal("HY024", reply.SqlState);

        reply = Set(backend, connectionId, SqlAttrEnableAutoIpd, 1);
        Assert.False(reply.Success);
        Assert.Equal("HYC00", reply.SqlState);
        Assert.Equal(0ul, Get(backend, connectionId, SqlAttrEnableAutoIpd).Integer);

        int[] forwarded =
        {
            SqlAttrMetadataId,
            SqlAttrMaxLength,
            SqlAttrSimulateCursor,
            SqlAttrParamBindType,
            SqlAttrParamsetSize,
        };
        foreach (int attribute in forwarded)
        {
            reply = Set(backend, connectionId, attribute, 0);
            Assert.False(reply.Success);
            Assert.Equal("HYC00", reply.SqlState);
            reply = Get(backend, connectionId, attribute);
            Assert.False(reply.Success);
            Assert.Equal("HYC00", reply.SqlState);
        }

        reply = Set(backend, connectionId, SqlAttrNoscan, 7);
        Assert.False(reply.Success);
        Assert.Equal("HY024", reply.SqlState);

        reply = Set(backend, connectionId, 9999, 0);
        Assert.False(reply.Success);
        Assert.Equal("HY092", reply.SqlState);
        Assert.Equal("HY092", Get(backend, connectionId, 9999).SqlState);
    }

    [Fact]
    public void NonStatementScopeIsRejected()
    {
        CsvBackend backend = FixtureData.Backend();
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 23,
            SetAttribute = new SetAttributeRequest
            {
                Scope = AttributeScope.Connection,
                ConnectionId = 1,
                StatementId = 1,
                Attribute = SqlAttrNoscan,
                Integer = 1,
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.Equal(Response.BodyOneofCase.Attribute, result.Response.BodyCase);
        Assert.Equal("HY092", result.Response.Attribute.SqlState);
    }

    [Fact]
    public void FreeStatementDropsStoredAttributes()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(Set(backend, connectionId, SqlAttrNoscan, 1).Success);
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Equal(0ul, Get(backend, connectionId, SqlAttrNoscan).Integer);
    }
}
