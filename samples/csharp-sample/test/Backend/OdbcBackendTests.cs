using System;
using System.Collections.Generic;
using System.Linq;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Backend;
using FlexOdbc.Sidecar.CSharp.Model;
using Xunit;

namespace FlexOdbc.Sidecar.CSharp.Tests;

public class OdbcBackendTests
{
    private const ulong StatementId = 7;
    private static readonly string[] OneColumn = { "c" };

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

    [Fact]
    public void ExecDirectExactlyMaxRowsDoesNotReadAhead()
    {
        FakeRowReader reader = Reader(OneColumn, Rows("1", "2", "3"));
        using var backend = new OdbcBackend();
        (ulong connectionId, _) = Attach(backend, reader);

        OperationResponse response = backend.ExecDirect(connectionId, StatementId, "SELECT 1", 3);

        Assert.True(response.Success);
        Assert.Equal(new[] { "1", "2", "3" }, Texts(response.Page));
        Assert.False(response.Page.HasMore);
        Assert.Equal(3, reader.SuccessfulReads);
        Assert.True(reader.Disposed);
    }

    [Fact]
    public void ExecDirectRetainsTheLookaheadRow()
    {
        FakeRowReader reader = Reader(OneColumn, Rows("1", "2", "3"));
        using var backend = new OdbcBackend();
        (ulong connectionId, _) = Attach(backend, reader);

        OperationResponse first = backend.ExecDirect(connectionId, StatementId, "SELECT 1", 2);
        Assert.Equal(new[] { "1", "2" }, Texts(first.Page));
        Assert.True(first.Page.HasMore);
        Assert.Equal(3, reader.SuccessfulReads);

        OperationResponse next = backend.Fetch(connectionId, StatementId, 2);
        Assert.Equal(new[] { "3" }, Texts(next.Page));
        Assert.False(next.Page.HasMore);
        Assert.True(reader.Disposed);
    }

    [Fact]
    public void FetchChainsThreePagesWithoutLoss()
    {
        FakeRowReader reader = Reader(OneColumn, Rows("1", "2", "3", "4", "5"));
        using var backend = new OdbcBackend();
        (ulong connectionId, _) = Attach(backend, reader);

        var pages = new List<OperationResponse>
        {
            backend.ExecDirect(connectionId, StatementId, "SELECT 1", 2),
        };
        while (pages[^1].Page.HasMore)
        {
            pages.Add(backend.Fetch(connectionId, StatementId, 2));
        }

        Assert.Equal(new[] { 2, 2, 1 }, pages.Select(page => page.Page.Rows.Count).ToArray());
        Assert.Equal(new[] { true, true, false }, pages.Select(page => page.Page.HasMore).ToArray());
        Assert.Equal(
            new[] { "1", "2", "3", "4", "5" },
            pages.SelectMany(page => Texts(page.Page)).ToArray());
        Assert.True(reader.Disposed);
    }

    [Fact]
    public void ExecDirectZeroRows()
    {
        FakeRowReader reader = Reader(OneColumn);
        using var backend = new OdbcBackend();
        (ulong connectionId, _) = Attach(backend, reader);

        OperationResponse first = backend.ExecDirect(connectionId, StatementId, "SELECT 1", 2);
        Assert.True(first.Success);
        Assert.Empty(first.Page.Rows);
        Assert.False(first.Page.HasMore);
        Assert.True(reader.Disposed);
        int readCalls = reader.ReadCalls;

        OperationResponse next = backend.Fetch(connectionId, StatementId, 2);
        Assert.True(next.Success);
        Assert.Empty(next.Page.Rows);
        Assert.False(next.Page.HasMore);
        Assert.Equal(readCalls, reader.ReadCalls);
    }

    [Fact]
    public void ExecDirectMaxRowsZeroDrainsOnePage()
    {
        FakeRowReader reader = Reader(OneColumn, Rows("1", "2", "3", "4"));
        using var backend = new OdbcBackend();
        (ulong connectionId, _) = Attach(backend, reader);

        OperationResponse first = backend.ExecDirect(connectionId, StatementId, "SELECT 1", 0);
        Assert.Equal(new[] { "1", "2", "3", "4" }, Texts(first.Page));
        Assert.False(first.Page.HasMore);
        Assert.Equal(4, reader.SuccessfulReads);
        Assert.True(reader.Disposed);

        OperationResponse next = backend.Fetch(connectionId, StatementId, 0);
        Assert.True(next.Success);
        Assert.Empty(next.Page.Rows);
        Assert.False(next.Page.HasMore);
        Assert.Equal(4, reader.SuccessfulReads);
    }

    [Fact]
    public void FetchMaxRowsZeroDrainsTheRemainder()
    {
        FakeRowReader reader = Reader(OneColumn, Rows("1", "2", "3", "4", "5"));
        using var backend = new OdbcBackend();
        (ulong connectionId, _) = Attach(backend, reader);

        OperationResponse first = backend.ExecDirect(connectionId, StatementId, "SELECT 1", 2);
        Assert.Equal(2, first.Page.Rows.Count);
        Assert.True(first.Page.HasMore);

        OperationResponse next = backend.Fetch(connectionId, StatementId, 0);
        Assert.Equal(new[] { "3", "4", "5" }, Texts(next.Page));
        Assert.False(next.Page.HasMore);
        Assert.Equal(5, reader.SuccessfulReads);
        Assert.True(reader.Disposed);
    }

    [Fact]
    public void ExecDirectReplacesTheCursor()
    {
        FakeRowReader first = Reader(OneColumn, Rows("a1", "a2", "a3"));
        FakeRowReader second = Reader(OneColumn, Rows("b1"));
        using var backend = new OdbcBackend();
        (ulong connectionId, _) = Attach(backend, first, second);

        OperationResponse replacedWith = backend.ExecDirect(connectionId, StatementId, "A", 2);
        Assert.True(replacedWith.Page.HasMore);
        Assert.False(first.Disposed);

        OperationResponse secondPage = backend.ExecDirect(connectionId, StatementId, "B", 2);
        Assert.True(first.Disposed);
        Assert.Equal(new[] { "b1" }, Texts(secondPage.Page));
        Assert.False(secondPage.Page.HasMore);

        OperationResponse next = backend.Fetch(connectionId, StatementId, 2);
        Assert.Empty(next.Page.Rows);
        Assert.False(next.Page.HasMore);
    }

    [Fact]
    public void ExecuteReplacesTheCursor()
    {
        FakeRowReader first = Reader(OneColumn, Rows("a1", "a2", "a3"));
        FakeRowReader second = Reader(OneColumn, Rows("b1"));
        using var backend = new OdbcBackend();
        (ulong connectionId, _) = Attach(backend, first, second);

        Assert.True(backend.Prepare(connectionId, StatementId, "B").Success);
        OperationResponse replacedWith = backend.ExecDirect(connectionId, StatementId, "A", 2);
        Assert.True(replacedWith.Page.HasMore);
        Assert.False(first.Disposed);

        OperationResponse secondPage = backend.Execute(connectionId, StatementId, 2);
        Assert.True(first.Disposed);
        Assert.Equal(new[] { "b1" }, Texts(secondPage.Page));
        Assert.False(secondPage.Page.HasMore);

        OperationResponse next = backend.Fetch(connectionId, StatementId, 2);
        Assert.Empty(next.Page.Rows);
        Assert.False(next.Page.HasMore);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void FreeCursorAndFreeStmtDropCursorState(bool freeCursor)
    {
        FakeRowReader reader = Reader(OneColumn, Rows("1", "2", "3"));
        using var backend = new OdbcBackend();
        (ulong connectionId, _) = Attach(backend, reader);

        OperationResponse first = backend.ExecDirect(connectionId, StatementId, "SELECT 1", 2);
        Assert.True(first.Page.HasMore);

        OperationResponse released = freeCursor
            ? backend.FreeCursor(connectionId, StatementId)
            : backend.FreeStmt(connectionId, StatementId);
        Assert.True(released.Success);
        Assert.True(reader.Disposed);

        OperationResponse next = backend.Fetch(connectionId, StatementId, 2);
        Assert.True(next.Success);
        Assert.Empty(next.Page.Rows);
        Assert.False(next.Page.HasMore);

        OperationResponse again = freeCursor
            ? backend.FreeCursor(connectionId, StatementId)
            : backend.FreeStmt(connectionId, StatementId);
        Assert.True(again.Success);
    }

    [Theory]
    [InlineData("disconnect")]
    [InlineData("free-connect")]
    [InlineData("free-env")]
    [InlineData("dispose")]
    public void ConnectionReleaseDropsCursorState(string release)
    {
        FakeRowReader reader = Reader(OneColumn, Rows("1", "2", "3"));
        var backend = new OdbcBackend();
        (ulong connectionId, _) = Attach(backend, reader);
        backend.ExecDirect(connectionId, StatementId, "SELECT 1", 2);
        Assert.False(reader.Disposed);

        switch (release)
        {
            case "disconnect":
                Assert.True(backend.Disconnect(connectionId).Success);
                break;
            case "free-connect":
                Assert.True(backend.FreeConnect(connectionId).Success);
                Assert.True(backend.FreeConnect(connectionId).Success);
                break;
            case "free-env":
                Assert.True(backend.FreeEnv().Success);
                Assert.True(backend.FreeEnv().Success);
                break;
            default:
                backend.Dispose();
                break;
        }

        Assert.True(reader.Disposed);
        Assert.Equal("08003", backend.Fetch(connectionId, StatementId, 2).SqlState);
        backend.Dispose();
    }

    [Fact]
    public void FetchPastEndStaysEmpty()
    {
        FakeRowReader reader = Reader(OneColumn, Rows("1", "2", "3"));
        using var backend = new OdbcBackend();
        (ulong connectionId, _) = Attach(backend, reader);

        OperationResponse first = backend.ExecDirect(connectionId, StatementId, "SELECT 1", 2);
        Assert.True(first.Page.HasMore);
        OperationResponse last = backend.Fetch(connectionId, StatementId, 2);
        Assert.Equal(new[] { "3" }, Texts(last.Page));
        Assert.False(last.Page.HasMore);
        int readCalls = reader.ReadCalls;

        OperationResponse next = backend.Fetch(connectionId, StatementId, 2);
        Assert.True(next.Success);
        Assert.Empty(next.Page.Rows);
        Assert.False(next.Page.HasMore);
        Assert.Equal(readCalls, reader.ReadCalls);
    }

    [Fact]
    public void FetchWithoutCursorIsAnEmptyPage()
    {
        FakeRowReader reader = Reader(OneColumn, Rows("1"));
        using var backend = new OdbcBackend();
        (ulong connectionId, _) = Attach(backend, reader);

        OperationResponse before = backend.Fetch(connectionId, StatementId, 2);
        Assert.True(before.Success);
        Assert.Empty(before.Page.Rows);
        Assert.False(before.Page.HasMore);

        backend.ExecDirect(connectionId, StatementId, "SELECT 1", 2);
        Assert.True(backend.FreeCursor(connectionId, StatementId).Success);
        OperationResponse after = backend.Fetch(connectionId, StatementId, 2);
        Assert.True(after.Success);
        Assert.Empty(after.Page.Rows);
        Assert.False(after.Page.HasMore);
    }

    [Fact]
    public void PagesNeverExceedMaxRows()
    {
        FakeRowReader reader = Reader(
            OneColumn,
            Rows("1", "2", "3", "4", "5", "6", "7"));
        using var backend = new OdbcBackend();
        (ulong connectionId, _) = Attach(backend, reader);

        var pages = new List<OperationResponse>
        {
            backend.ExecDirect(connectionId, StatementId, "SELECT 1", 2),
        };
        while (pages[^1].Page.HasMore)
        {
            pages.Add(backend.Fetch(connectionId, StatementId, 2));
        }

        int collected = 0;
        foreach (OperationResponse page in pages)
        {
            Assert.True(page.Page.Rows.Count <= 2);
            collected += page.Page.Rows.Count;
            Assert.Equal(collected < 7, page.Page.HasMore);
        }
        Assert.Equal(
            new[] { "1", "2", "3", "4", "5", "6", "7" },
            pages.SelectMany(page => Texts(page.Page)).ToArray());
        Assert.True(reader.Disposed);
    }

    private static (ulong ConnectionId, FakeConnection Connection) Attach(
        OdbcBackend backend,
        params FakeRowReader[] readers)
    {
        ulong connectionId = backend.AllocConnect().ConnectionId;
        var connection = new FakeConnection(readers);
        backend.AttachConnectionForTest(connectionId, connection);
        return (connectionId, connection);
    }

    private static FakeRowReader Reader(string[] columns, params string[][] rows)
    {
        return new FakeRowReader(columns, rows);
    }

    private static string[][] Rows(params string[] values)
    {
        return values.Select(value => new[] { value }).ToArray();
    }

    private static string[] Texts(Page page)
    {
        return page.Rows.Select(row => row.Cells[0].Value.Text).ToArray();
    }
}

/// <summary>An in-memory row source that counts successful reads and disposal.</summary>
internal sealed class FakeRowReader : IRowReader
{
    private readonly string[] columns;
    private readonly IReadOnlyList<string[]> rows;
    private int next;

    public FakeRowReader(string[] columns, IReadOnlyList<string[]> rows)
    {
        this.columns = columns;
        this.rows = rows;
    }

    public int FieldCount => columns.Length;

    public int ReadCalls { get; private set; }

    public int SuccessfulReads { get; private set; }

    public bool Disposed { get; private set; }

    public string GetName(int ordinal) => columns[ordinal];

    public DataCell GetValue(int ordinal) => DataCell.FromText(rows[next - 1][ordinal]);

    public bool Read()
    {
        ReadCalls++;
        if (next >= rows.Count)
        {
            return false;
        }
        next++;
        SuccessfulReads++;
        return true;
    }

    public void Dispose() => Disposed = true;
}

/// <summary>An open connection that answers executions from queued fake readers.</summary>
internal sealed class FakeConnection : IBackendConnection
{
    private readonly Queue<FakeRowReader> readers;

    public FakeConnection(params FakeRowReader[] readers)
    {
        this.readers = new Queue<FakeRowReader>(readers);
    }

    public List<string> Queries { get; } = new();

    public bool Disposed { get; private set; }

    public string ServerVersion => "fake";

    public IRowReader Execute(string query)
    {
        Queries.Add(query);
        return readers.Dequeue();
    }

    public void Dispose() => Disposed = true;
}
