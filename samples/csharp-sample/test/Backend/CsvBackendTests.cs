using System;
using System.Collections.Generic;
using System.IO;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Backend;
using FlexOdbc.Sidecar.CSharp.Model;
using Xunit;

namespace FlexOdbc.Sidecar.CSharp.Tests;

public class CsvBackendTests
{
    private static (CsvBackend Backend, ulong ConnectionId) Connected()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        return (backend, connectionId);
    }

    private static Parameter IntegerParameter(uint number, long integer)
    {
        return new Parameter
        {
            Number = number,
            SqlType = 4,
            Value = new Cell { Null = false, Value = new Value { Integer = integer } },
        };
    }

    private static List<Row> CollectColumns(
        CsvBackend backend,
        ulong connectionId,
        ulong statementId,
        OperationResponse first)
    {
        var rows = new List<Row>(first.Page.Rows);
        bool hasMore = first.Page.HasMore;
        while (hasMore)
        {
            OperationResponse next = backend.Fetch(connectionId, statementId, 0);
            rows.AddRange(next.Page.Rows);
            hasMore = next.Page.HasMore;
        }
        return rows;
    }

    [Fact]
    public void AllocatesConnectsAndDisconnects()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.True(backend.Disconnect(connectionId).Success);
        Assert.True(backend.FreeConnect(connectionId).Success);
    }

    [Fact]
    public void AcceptsTheIntegratedMarker()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;

        foreach (bool allowUi in new[] { false, true })
        {
            OperationResponse reply = backend.Connect(
                connectionId,
                "DSN=mock;Trusted_Connection=yes",
                new AuthMaterial
                {
                    Integrated = new IntegratedAuth { AllowUi = allowUi },
                });

            Assert.True(reply.Success, reply.ErrorMessage);
            Assert.Equal(allowUi, backend.IntegratedAllowUiForTest(connectionId));
        }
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
        Assert.Equal(1L, response.Page.Rows[0].Cells[0].Value.Integer);
        Assert.Equal(2L, response.Page.Rows[1].Cells[0].Value.Integer);
    }

    [Fact]
    public void StaticExecuteRetainsABoundedSnapshotAndPagesByStartRow()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.ExecDirect(
            connectionId,
            1,
            "select customer_id from customers order by customer_id",
            0,
            null,
            staticCursor: true,
            rowLimit: 3);

        Assert.True(response.Success);
        Assert.Equal(2, response.Page.Rows.Count);
        Assert.Equal(1UL, response.Page.FirstRow);
        Assert.Equal(3UL, response.Page.RowCount);
        Assert.True(response.Page.HasMore);

        OperationResponse second = backend.Fetch(connectionId, 1, 0, 3);
        Assert.Single(second.Page.Rows);
        Assert.Equal(3UL, second.Page.FirstRow);
        Assert.Equal(3UL, second.Page.RowCount);
        Assert.False(second.Page.HasMore);

        // A request past the end echoes the requested start.
        OperationResponse past = backend.Fetch(connectionId, 1, 0, 4);
        Assert.Empty(past.Page.Rows);
        Assert.Equal(4UL, past.Page.FirstRow);
        Assert.Equal(3UL, past.Page.RowCount);
    }

    [Fact]
    public void StaticPagesCarryBookmarksAndFetchByBookmark()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.ExecDirect(
            connectionId,
            1,
            "select customer_id from customers order by customer_id",
            2,
            null,
            staticCursor: true);
        Assert.True(response.Success);
        Assert.Equal(1UL, response.Page.FirstRow);
        Assert.Equal(1UL, response.Page.Rows[0].Bookmark);
        Assert.Equal(2UL, response.Page.Rows[1].Bookmark);

        // A bookmark fetch resolves the named row plus its offset.
        OperationResponse byBookmark = backend.Fetch(connectionId, 1, 2, 0, 2);
        Assert.True(byBookmark.Success);
        Assert.Equal(2UL, byBookmark.Page.FirstRow);
        Assert.Equal(2UL, byBookmark.Page.Rows[0].Bookmark);

        OperationResponse offset = backend.Fetch(connectionId, 1, 2, 0, 1, 1);
        Assert.True(offset.Success);
        Assert.Equal(2UL, offset.Page.FirstRow);
        Assert.Equal(2UL, offset.Page.Rows[0].Bookmark);

        // A bookmark past the snapshot is the reference's invalid bookmark.
        OperationResponse past = backend.Fetch(connectionId, 1, 2, 0, 99);
        Assert.False(past.Success);
        Assert.Equal("HY111", past.SqlState);
    }

    [Fact]
    public void AdvertisesBookmarkSupport()
    {
        CsvBackend backend = FixtureData.Backend();

        Assert.True(backend.SupportsStaticCursor);
        Assert.True(backend.SupportsBookmarks);
        Assert.True(backend.SupportsSetPos);
    }

    [Fact]
    public void SetPosUpdatesAndRefreshesTheStaticSnapshot()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(
            backend.ExecDirect(
                connectionId,
                1,
                "select customer_id from customers order by customer_id",
                0,
                staticCursor: true)
                .Success);

        var update = new SetPosRequest
        {
            ConnectionId = connectionId,
            StatementId = 1,
            RowNumber = 1,
            Operation = SetPosOperation.Update,
        };
        update.Values.Add(new SetPosValue
        {
            Column = 1,
            Value = new Cell
            {
                Null = false,
                Value = new Value { Integer = 42 },
            },
        });
        Assert.True(backend.SetPos(connectionId, 1, update).Success);

        var refresh = new SetPosRequest
        {
            ConnectionId = connectionId,
            StatementId = 1,
            RowNumber = 1,
            Operation = SetPosOperation.Refresh,
        };
        OperationResponse refreshed = backend.SetPos(connectionId, 1, refresh);
        Assert.True(refreshed.Success);
        Assert.Equal(42L, refreshed.Page.Rows[0].Cells[0].Value.Integer);
    }

    [Fact]
    public void CatalogPagesReportTheSnapshotAndSliceByStartRow()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse first = backend.GetTables(
            connectionId, 1, null, null, null, null, 1);
        Assert.Single(first.Page.Rows);
        Assert.Equal(1UL, first.Page.FirstRow);
        Assert.Equal(2UL, first.Page.RowCount);
        Assert.True(first.Page.HasMore);

        OperationResponse second = backend.Fetch(connectionId, 1, 1, 2);
        Assert.Single(second.Page.Rows);
        Assert.Equal(2UL, second.Page.FirstRow);
        Assert.Equal(2UL, second.Page.RowCount);
        Assert.False(second.Page.HasMore);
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
    public void NonQuerySucceedsWithoutAResultOrPage()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.ExecDirect(
            connectionId,
            1,
            "set nocount on",
            0);

        Assert.True(response.Success);
        Assert.Null(response.Result);
        Assert.Null(response.Page);

        // A DDL non-query's count does not apply, so it carries no
        // unavailable-count flag.
        OperationResponse ddl = backend.ExecDirect(
            connectionId,
            1,
            "create table #row_count_temp (id int not null, name varchar(20) null)",
            0);
        Assert.True(ddl.Success);
        Assert.False(ddl.HasAffectedRows);
        Assert.False(ddl.HasAffectedRowsUnavailable);
    }

    [Fact]
    public void SearchedDmlReportsItsAffectedRowCount()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse update = backend.ExecDirect(
            connectionId,
            1,
            "update customers set name = name where customer_id <= 2",
            0);
        Assert.True(update.Success);
        Assert.True(update.HasAffectedRows);
        Assert.Equal(2UL, update.AffectedRows);
        Assert.Null(update.Result);
        Assert.Null(update.Page);

        OperationResponse insert = backend.ExecDirect(
            connectionId,
            1,
            "insert into #row_count_temp (id, name) values (1, 'a')",
            0);
        Assert.True(insert.HasAffectedRows);
        Assert.Equal(1UL, insert.AffectedRows);

        OperationResponse delete = backend.ExecDirect(
            connectionId,
            1,
            "delete from #row_count_temp where id <= 2",
            0);
        Assert.True(delete.HasAffectedRows);
        Assert.Equal(2UL, delete.AffectedRows);

        // NOCOUNT is connection-scoped and suppresses the count.
        Assert.True(backend.ExecDirect(connectionId, 1, "set nocount on", 0).Success);
        OperationResponse suppressed = backend.ExecDirect(
            connectionId,
            1,
            "update customers set name = name where customer_id <= 2",
            0);
        Assert.True(suppressed.Success);
        Assert.False(suppressed.HasAffectedRows);
        Assert.True(suppressed.HasAffectedRowsUnavailable);
    }

    [Fact]
    public void ZeroRowSearchedDmlIsNoData()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse update = backend.ExecDirect(
            connectionId,
            1,
            "update #row_count_temp set name = name where id = 99",
            0);
        Assert.False(update.Success);
        Assert.Equal(OperationStatus.NoData, update.Status);
        Assert.Null(update.Result);
        Assert.Null(update.Page);

        OperationResponse delete = backend.ExecDirect(
            connectionId,
            1,
            "delete from #row_count_temp where id = 99",
            0);
        Assert.False(delete.Success);
        Assert.Equal(OperationStatus.NoData, delete.Status);
    }

    [Fact]
    public void PreparedSearchedDmlReportsItsAffectedRowCount()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.True(
            backend.Prepare(
                connectionId,
                1,
                "update customers set name = name where customer_id <= 2").Success);
        OperationResponse executed = backend.Execute(connectionId, 1, 0);
        Assert.True(executed.Success);
        Assert.True(executed.HasAffectedRows);
        Assert.Equal(2UL, executed.AffectedRows);
        Assert.Null(executed.Result);
        Assert.Null(executed.Page);
    }

    [Fact]
    public void PreparedSearchedDmlUnderNocountReportsAnUnavailableCount()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.True(
            backend.Prepare(
                connectionId,
                1,
                "update customers set name = name where customer_id <= 2").Success);
        Assert.True(backend.ExecDirect(connectionId, 2, "set nocount on", 0).Success);

        OperationResponse executed = backend.Execute(connectionId, 1, 0);
        Assert.True(executed.Success);
        Assert.False(executed.HasAffectedRows);
        Assert.True(executed.HasAffectedRowsUnavailable);
        Assert.Null(executed.Result);
        Assert.Null(executed.Page);

        // A prepared DDL non-query does not set the flag.
        Assert.True(
            backend.Prepare(
                connectionId,
                1,
                "create table #row_count_temp (id int not null, name varchar(20) null)").Success);
        OperationResponse ddl = backend.Execute(connectionId, 1, 0);
        Assert.True(ddl.Success);
        Assert.False(ddl.HasAffectedRows);
        Assert.False(ddl.HasAffectedRowsUnavailable);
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
        Assert.Equal("Alice", customers.Page.Rows[0].Cells[1].Value.Text);
        Assert.Equal(500_000L, customers.Page.Rows[0].Cells[4].Value.DecimalValue.Unscaled);
        Assert.Equal(2, customers.Page.Rows[0].Cells[4].Value.DecimalValue.Scale);
        Assert.True(customers.Page.Rows[0].Cells[5].Value.Bit);

        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        OperationResponse revenue = backend.ExecDirect(
            connectionId,
            2,
            "select c.country, sum(o.revenue) as revenue from customers c join orders o on c.customer_id = o.customer_id group by c.country order by c.country",
            0);
        Assert.Equal("CA", revenue.Page.Rows[0].Cells[0].Value.Text);
        Assert.Equal(5_025L, revenue.Page.Rows[0].Cells[1].Value.DecimalValue.Unscaled);
    }

    [Fact]
    public void PrepareReturnsTheCatalogMetadataForAKnownSelect()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.Prepare(
            connectionId,
            1,
            "select customer_id, name from customers order by customer_id");

        Assert.True(response.Success);
        Assert.Equal(2, response.Result.Columns.Count);
        Assert.Equal("customer_id", response.Result.Columns[0].Name);
        Assert.Equal("name", response.Result.Columns[1].Name);
        Assert.Null(response.Page);
    }

    [Fact]
    public void PrepareSucceedsWithoutMetadataForNonQueryOrUnknownSql()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse nonQuery = backend.Prepare(connectionId, 1, "set nocount on");
        Assert.True(nonQuery.Success);
        Assert.Null(nonQuery.Result);
        Assert.Null(nonQuery.Page);

        OperationResponse unknown =
            backend.Prepare(connectionId, 2, "select * from missing_table");
        Assert.True(unknown.Success);
        Assert.Null(unknown.Result);
    }

    [Fact]
    public void PrepareClearsTheCatalogCursor()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.GetTables(
            connectionId, 1, null, null, null, null, 1).Success);
        Assert.NotEmpty(backend.Fetch(connectionId, 1, 0).Page.Rows);

        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select customer_id from customers order by customer_id").Success);

        Assert.Empty(backend.Fetch(connectionId, 1, 0).Page.Rows);
    }

    [Fact]
    public void PrepareRequiresAConnectedConnection()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;

        Assert.Equal("08003", backend.Prepare(connectionId, 1, "select 1").SqlState);
        Assert.Equal("08003", backend.Prepare(99, 1, "select 1").SqlState);
    }

    [Fact]
    public void DescribeParamReportsEachMarker()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select customer_id from customers where customer_id = ? and name = ?").Success);

        DescribeParamResponse first = backend.DescribeParam(connectionId, 1, 1);
        Assert.True(first.Success);
        Assert.Equal(12, first.Parameter.DataType);
        Assert.Equal(10UL, first.Parameter.ColumnSize);
        Assert.Equal(0, first.Parameter.DecimalDigits);
        Assert.Equal(1, first.Parameter.Nullable);

        DescribeParamResponse second = backend.DescribeParam(connectionId, 1, 2);
        Assert.True(second.Success);
        Assert.Equal(20UL, second.Parameter.ColumnSize);
    }

    [Fact]
    public void DescribeParamRejectsAMissingStatementOrParameter()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.Equal("08003", backend.DescribeParam(connectionId, 1, 1).SqlState);
        Assert.Equal("08003", backend.DescribeParam(99, 1, 1).SqlState);

        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        Assert.Equal("HY010", backend.DescribeParam(connectionId, 1, 1).SqlState);

        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select customer_id from customers where customer_id = ?").Success);
        Assert.Equal("07009", backend.DescribeParam(connectionId, 1, 0).SqlState);
        Assert.Equal("07009", backend.DescribeParam(connectionId, 1, 2).SqlState);
    }

    [Fact]
    public void DescribeParamIgnoresAMarkerInsideAStringLiteral()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select '?' from customers where customer_id = ?").Success);

        Assert.True(backend.DescribeParam(connectionId, 1, 1).Success);
        Assert.Equal("07009", backend.DescribeParam(connectionId, 1, 2).SqlState);
    }

    [Fact]
    public void DescribeParamAnswersAfterASuccessfulDirectExecute()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        // A prior prepare on the same statement must not answer the describe:
        // its two markers would otherwise make parameter 2 valid.
        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select customer_id from customers where customer_id = ? and name = ?").Success);
        OperationResponse executed = backend.ExecDirect(
            connectionId,
            1,
            "select name from customers where customer_id = ?",
            0,
            new[] { IntegerParameter(1, 2) });
        Assert.True(executed.Success, executed.SqlState);

        DescribeParamResponse first = backend.DescribeParam(connectionId, 1, 1);
        Assert.True(first.Success);
        Assert.Equal(10UL, first.Parameter.ColumnSize);
        // The retained text is the original query, so its single marker
        // answers parameter 1 and a number past it is 07009.
        Assert.Equal("07009", backend.DescribeParam(connectionId, 1, 2).SqlState);

        // Freeing the statement drops the retained direct-execute text.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Equal("HY010", backend.DescribeParam(connectionId, 1, 1).SqlState);
    }

    [Fact]
    public void ExecuteRunsThePreparedQuery()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select customer_id, name from customers order by customer_id").Success);

        OperationResponse response = backend.Execute(connectionId, 1, 0);

        Assert.True(response.Success);
        Assert.Equal(2, response.Result.Columns.Count);
        Assert.Equal("customer_id", response.Result.Columns[0].Name);
        Assert.Equal(2, response.Page.Rows.Count);
        Assert.True(response.Page.HasMore);
        Assert.Equal(1L, response.Page.Rows[0].Cells[0].Value.Integer);
    }

    [Fact]
    public void ExecuteCanRunThePreparedQueryAgain()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select customer_id from customers order by customer_id").Success);

        Assert.True(backend.Execute(connectionId, 1, 0).Success);
        OperationResponse second = backend.Execute(connectionId, 1, 0);

        Assert.True(second.Success);
        Assert.Equal(2, second.Page.Rows.Count);
        Assert.Equal(1L, second.Page.Rows[0].Cells[0].Value.Integer);
    }

    [Fact]
    public void ExecuteSucceedsWithoutAResultForNonQueryOrEmptyStatement()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.True(backend.Prepare(connectionId, 1, "set nocount on").Success);
        OperationResponse nonQuery = backend.Execute(connectionId, 1, 0);
        Assert.True(nonQuery.Success);
        Assert.Null(nonQuery.Result);
        Assert.Null(nonQuery.Page);
        // A non-query has no cursor, so it executes again.
        Assert.True(backend.Execute(connectionId, 1, 0).Success);

        Assert.True(backend.Prepare(connectionId, 2, string.Empty).Success);
        OperationResponse empty = backend.Execute(connectionId, 2, 0);
        Assert.True(empty.Success);
        Assert.Null(empty.Result);
        Assert.Null(empty.Page);
    }

    [Fact]
    public void ExecDirectClearsTheCatalogCursorForANonQuery()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.GetTables(
            connectionId, 1, null, null, null, null, 1).Success);

        Assert.True(backend.ExecDirect(connectionId, 1, "set nocount on", 0).Success);

        Assert.Empty(backend.Fetch(connectionId, 1, 0).Page.Rows);
    }

    [Fact]
    public void ExecDirectClearsThePreparedStatement()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.Prepare(connectionId, 1, "set nocount on").Success);
        // A direct execution replaces the prepared state, so a later execute
        // is HY010 even though a direct cursor is open.
        Assert.True(backend.ExecDirect(
            connectionId,
            1,
            "select customer_id from customers order by customer_id",
            1).Success);
        Assert.NotEmpty(backend.Fetch(connectionId, 1, 0).Page.Rows);

        Assert.Equal("HY010", backend.Execute(connectionId, 1, 0).SqlState);
    }

    [Fact]
    public void ExecuteRequiresAPreparedStatement()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.Equal("HY010", backend.Execute(connectionId, 1, 0).SqlState);

        // Unknown SQL prepares and surfaces its deferred error at execute.
        Assert.True(backend.Prepare(connectionId, 1, "select * from missing_table").Success);
        OperationResponse response = backend.Execute(connectionId, 1, 0);
        Assert.False(response.Success);
        Assert.Equal("HY000", response.SqlState);
    }

    [Fact]
    public void ExecDirectSubstitutesBoundParameters()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.ExecDirect(
            connectionId,
            1,
            "select name from customers where customer_id = ?",
            0,
            new[] { IntegerParameter(1, 2) });

        Assert.True(response.Success);
        Assert.Single(response.Result.Columns);
        Assert.Single(response.Page.Rows);
        Assert.Equal("Bob", response.Page.Rows[0].Cells[0].Value.Text);
    }

    [Fact]
    public void ExecuteSubstitutesTheCurrentParameterValues()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select name from customers where customer_id = ?").Success);

        OperationResponse first = backend.Execute(
            connectionId,
            1,
            0,
            new[] { IntegerParameter(1, 1) });
        Assert.Equal("Alice", first.Page.Rows[0].Cells[0].Value.Text);

        OperationResponse second = backend.Execute(
            connectionId,
            1,
            0,
            new[] { IntegerParameter(1, 2) });
        Assert.Equal("Bob", second.Page.Rows[0].Cells[0].Value.Text);
    }

    private static Parameter OutputParameter(uint number, int sqlType)
    {
        return new Parameter
        {
            Number = number,
            SqlType = sqlType,
            InputOutputType = 4,
        };
    }

    [Fact]
    public void ExecDirectAttachesDeterministicOutputParameters()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        var inputOutput = new Parameter
        {
            Number = 1,
            SqlType = 4,
            Value = new Cell { Null = false, Value = new Value { Integer = 1 } },
            InputOutputType = 2,
        };
        OperationResponse response = backend.ExecDirect(
            connectionId,
            1,
            "select name from customers where customer_id = ?",
            0,
            new[] { inputOutput });

        Assert.True(response.Success);
        Assert.Equal("Alice", response.Page.Rows[0].Cells[0].Value.Text);
        OutputParameter output = Assert.Single(response.OutputParameters);
        Assert.Equal(1u, output.Number);
        Assert.Equal(41L, output.Value.Value.Integer);

        OperationResponse inputOnly = backend.ExecDirect(
            connectionId,
            1,
            "select name from customers where customer_id = ?",
            0,
            new[] { IntegerParameter(1, 2) });
        Assert.Empty(inputOnly.OutputParameters);
    }

    [Fact]
    public void OutputOnlyBindingsAreNotSubstitutedAndOutputNullIsANullCell()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select name from customers where customer_id = 1").Success);

        OperationResponse response = backend.Execute(
            connectionId,
            1,
            0,
            new[] { OutputParameter(1, 12) });
        Assert.True(response.Success);
        OutputParameter output = Assert.Single(response.OutputParameters);
        Assert.Equal("output-1", output.Value.Value.Text);

        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select name from customers where customer_id = 1 -- OUTPUT_NULL").Success);
        OperationResponse nulls = backend.Execute(
            connectionId,
            1,
            0,
            new[] { OutputParameter(1, 12) });
        Assert.True(nulls.Success);
        Assert.True(Assert.Single(nulls.OutputParameters).Value.Null);

        OperationResponse failed = backend.ExecDirect(
            connectionId,
            1,
            "not modeled",
            0,
            new[] { OutputParameter(1, 12) });
        Assert.False(failed.Success);
        Assert.Empty(failed.OutputParameters);
    }

    [Fact]
    public void AMarkerCountMismatchIs07002()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.ExecDirect(
            connectionId,
            1,
            "select name from customers where customer_id = ?",
            0);

        Assert.False(response.Success);
        Assert.Equal("07002", response.SqlState);
    }

    [Fact]
    public void ExecuteRequiresAConnectedConnection()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;

        Assert.Equal("08003", backend.Execute(connectionId, 1, 0).SqlState);
        Assert.Equal("08003", backend.Execute(99, 1, 0).SqlState);
    }

    [Fact]
    public void PreparedStateIsDroppedByFreeStmtAndDisconnect()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select customer_id from customers order by customer_id").Success);
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Equal("HY010", backend.Execute(connectionId, 1, 0).SqlState);

        Assert.True(backend.Prepare(connectionId, 2, "set nocount on").Success);
        Assert.True(backend.Disconnect(connectionId).Success);
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        Assert.Equal("HY010", backend.Execute(connectionId, 2, 0).SqlState);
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
    public void OneStatementPerConnectionHasResultsPending()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        const string Select =
            "select customer_id from customers order by customer_id";

        Assert.True(backend.ExecDirect(connectionId, 1, Select, 0).Success);
        // Re-executing the same statement replaces its own cursor.
        Assert.True(backend.ExecDirect(connectionId, 1, Select, 0).Success);

        // A second statement cannot open a cursor while the first holds the
        // connection, and the failed call leaves the second statement idle.
        OperationResponse busy = backend.ExecDirect(connectionId, 2, Select, 0);
        Assert.False(busy.Success);
        Assert.Equal("HY000", busy.SqlState);
        Assert.Equal(
            "Connection is busy with results for another hstmt",
            busy.ErrorMessage);
        Assert.Empty(backend.Fetch(connectionId, 2, 0).Page.Rows);

        // Freeing the first statement releases the connection.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.True(backend.ExecDirect(connectionId, 2, Select, 0).Success);
    }

    [Fact]
    public void FreeCursorReleasesTheSlotAndKeepsThePreparedState()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        const string Select =
            "select customer_id from customers order by customer_id";

        Assert.True(backend.ExecDirect(connectionId, 1, Select, 0).Success);
        Assert.False(backend.ExecDirect(connectionId, 2, Select, 0).Success);

        // A cursor close releases the connection so a second statement can
        // execute, without freeing the first statement.
        Assert.True(backend.FreeCursor(connectionId, 1).Success);
        Assert.True(backend.ExecDirect(connectionId, 2, Select, 0).Success);
        Assert.True(backend.FreeCursor(connectionId, 2).Success);

        // Close is not free: a prepared statement survives a cursor close and
        // is executable again. The release is idempotent.
        Assert.True(backend.Prepare(connectionId, 3, Select).Success);
        Assert.True(backend.Execute(connectionId, 3, 0).Success);
        Assert.True(backend.FreeCursor(connectionId, 3).Success);
        Assert.True(backend.Execute(connectionId, 3, 0).Success);
        Assert.True(backend.FreeCursor(connectionId, 3).Success);
    }

    [Fact]
    public void GetTablesReturnsTheSampleCatalog()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.GetTables(
            connectionId, 1, null, null, null, null, 0);

        Assert.True(response.Success);
        Assert.Equal(5, response.Result.Columns.Count);
        Assert.Equal("TABLE_CAT", response.Result.Columns[0].Name);
        Assert.Equal("TABLE_SCHEM", response.Result.Columns[1].Name);
        Assert.Equal("TABLE_NAME", response.Result.Columns[2].Name);
        Assert.Equal("TABLE_TYPE", response.Result.Columns[3].Name);
        Assert.Equal("REMARKS", response.Result.Columns[4].Name);
        Assert.Equal(2, response.Page.Rows.Count);
        Assert.False(response.Page.HasMore);
        Assert.True(response.Page.Rows[0].Cells[0].Null);
        Assert.True(response.Page.Rows[0].Cells[1].Null);
        Assert.Equal("customers", response.Page.Rows[0].Cells[2].Value.Text);
        Assert.Equal("TABLE", response.Page.Rows[0].Cells[3].Value.Text);
        Assert.True(response.Page.Rows[0].Cells[4].Null);
        Assert.Equal("orders", response.Page.Rows[1].Cells[2].Value.Text);
    }

    [Fact]
    public void GetTablesAppliesThePatternAndValueListFilters()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse exact = backend.GetTables(
            connectionId, 1, null, null, "customers", null, 0);
        Assert.Single(exact.Page.Rows);
        Assert.Equal("customers", exact.Page.Rows[0].Cells[2].Value.Text);
        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);

        OperationResponse wildcard = backend.GetTables(
            connectionId, 2, null, null, "c%", null, 0);
        Assert.Single(wildcard.Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 2).Success);

        OperationResponse noMatch = backend.GetTables(
            connectionId, 3, null, null, "no_such_table_xyz", null, 0);
        Assert.True(noMatch.Success);
        Assert.Empty(noMatch.Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 3).Success);

        // An empty TableType applies no restriction in the sample backend.
        OperationResponse emptyType = backend.GetTables(
            connectionId, 4, null, null, null, string.Empty, 0);
        Assert.Equal(2, emptyType.Page.Rows.Count);
        Assert.True(backend.FreeStmt(connectionId, 4).Success);

        OperationResponse view = backend.GetTables(
            connectionId, 5, null, null, null, "'VIEW'", 0);
        Assert.Empty(view.Page.Rows);
    }

    [Fact]
    public void GetTablesTreatsAnEmptyFilterAsTheEmptyString()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse emptyTable = backend.GetTables(
            connectionId, 1, null, null, string.Empty, null, 0);
        Assert.Empty(emptyTable.Page.Rows);
        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);

        // The sample has NULL catalog/schema, so any non-null filter is no
        // match.
        Assert.Empty(backend.GetTables(
            connectionId, 2, string.Empty, null, null, null, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 2).Success);
        Assert.Empty(backend.GetTables(
            connectionId, 3, null, "%", null, null, 0).Page.Rows);
    }

    [Fact]
    public void GetTablesPagesWithFetch()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse first = backend.GetTables(
            connectionId, 1, null, null, null, null, 1);
        Assert.Single(first.Page.Rows);
        Assert.True(first.Page.HasMore);

        OperationResponse second = backend.Fetch(connectionId, 1, 1);
        Assert.Single(second.Page.Rows);
        Assert.False(second.Page.HasMore);
        Assert.Empty(backend.Fetch(connectionId, 1, 1).Page.Rows);
    }

    [Fact]
    public void GetTablesRequiresAConnectedConnection()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;

        Assert.Equal("08003", backend.GetTables(
            connectionId, 1, null, null, null, null, 0).SqlState);
        Assert.Equal("08003", backend.GetTables(
            99, 1, null, null, null, null, 0).SqlState);
    }

    [Fact]
    public void GetTablesClearsThePreparedStatement()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select customer_id from customers order by customer_id").Success);

        Assert.True(backend.GetTables(
            connectionId, 1, null, null, null, null, 0).Success);

        Assert.Equal("HY010", backend.Execute(connectionId, 1, 0).SqlState);
    }

    [Fact]
    public void GetColumnsReturnsTheSampleCatalog()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.GetColumns(
            connectionId, 1, null, null, null, null, 0);

        Assert.True(response.Success);
        Assert.Equal(18, response.Result.Columns.Count);
        Assert.Equal("TABLE_CAT", response.Result.Columns[0].Name);
        Assert.Equal("COLUMN_NAME", response.Result.Columns[3].Name);
        Assert.Equal("IS_NULLABLE", response.Result.Columns[17].Name);
        List<Row> rows = CollectColumns(backend, connectionId, 1, response);
        Assert.Equal(14, rows.Count);
        Assert.True(rows[0].Cells[0].Null);
        Assert.True(rows[0].Cells[1].Null);
        Assert.Equal("customers", rows[0].Cells[2].Value.Text);
        Assert.Equal("customer_id", rows[0].Cells[3].Value.Text);
        Assert.Equal(4L, rows[0].Cells[4].Value.Integer);
        Assert.Equal("int", rows[0].Cells[5].Value.Text);
        Assert.Equal("NO", rows[0].Cells[17].Value.Text);
    }

    [Fact]
    public void GetColumnsAppliesTheTableAndColumnFilters()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse table = backend.GetColumns(
            connectionId, 1, null, null, "customers", null, 0);
        Assert.Equal(7, CollectColumns(backend, connectionId, 1, table).Count);
        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);

        OperationResponse wildcard = backend.GetColumns(
            connectionId, 2, null, null, "c%", null, 0);
        Assert.Equal(7, CollectColumns(backend, connectionId, 2, wildcard).Count);
        Assert.True(backend.FreeStmt(connectionId, 2).Success);

        OperationResponse column = backend.GetColumns(
            connectionId, 3, null, null, "customers", "name", 0);
        List<Row> columnRows = CollectColumns(backend, connectionId, 3, column);
        Assert.Single(columnRows);
        Assert.Equal("name", columnRows[0].Cells[3].Value.Text);
        Assert.True(backend.FreeStmt(connectionId, 3).Success);

        OperationResponse infix = backend.GetColumns(
            connectionId, 4, null, null, "customers", "%e%", 0);
        Assert.Equal(5, CollectColumns(backend, connectionId, 4, infix).Count);
        Assert.True(backend.FreeStmt(connectionId, 4).Success);

        OperationResponse noMatch = backend.GetColumns(
            connectionId, 5, null, null, "no_such_table_xyz", null, 0);
        Assert.True(noMatch.Success);
        Assert.Empty(noMatch.Page.Rows);
    }

    [Fact]
    public void GetColumnsTreatsAnEmptyFilterAsTheEmptyString()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.Empty(backend.GetColumns(
            connectionId, 1, null, null, string.Empty, null, 0).Page.Rows);
        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Empty(backend.GetColumns(
            connectionId, 2, null, null, "customers", string.Empty, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 2).Success);

        // The sample has NULL catalog/schema, so any non-null filter is no
        // match.
        Assert.Empty(backend.GetColumns(
            connectionId, 3, string.Empty, null, null, null, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 3).Success);
        Assert.Empty(backend.GetColumns(
            connectionId, 4, null, "%", null, null, 0).Page.Rows);
    }

    [Fact]
    public void GetColumnsPagesWithFetch()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse first = backend.GetColumns(
            connectionId, 1, null, null, null, null, 1);
        Assert.Single(first.Page.Rows);
        Assert.True(first.Page.HasMore);

        OperationResponse second = backend.Fetch(connectionId, 1, 1);
        Assert.Single(second.Page.Rows);
        Assert.True(second.Page.HasMore);
        Assert.True(backend.Fetch(connectionId, 1, 0).Page.HasMore);
    }

    [Fact]
    public void GetColumnsRequiresAConnectedConnection()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;

        Assert.Equal("08003", backend.GetColumns(
            connectionId, 1, null, null, null, null, 0).SqlState);
        Assert.Equal("08003", backend.GetColumns(
            99, 1, null, null, null, null, 0).SqlState);
    }

    [Fact]
    public void GetColumnsClearsThePreparedAndTableState()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select customer_id from customers order by customer_id").Success);
        Assert.True(backend.GetTables(
            connectionId, 1, null, null, null, null, 1).Success);

        OperationResponse response = backend.GetColumns(
            connectionId, 1, null, null, null, null, 0);
        Assert.True(response.Success);

        Assert.Equal("HY010", backend.Execute(connectionId, 1, 0).SqlState);
        // The table cursor was replaced by the column cursor.
        Assert.Equal(14, CollectColumns(backend, connectionId, 1, response).Count);
    }

    [Fact]
    public void GetPrimaryKeysReturnsTheSampleKeys()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.GetPrimaryKeys(
            connectionId, 1, null, null, "customers", 0);
        Assert.True(response.Success);
        Assert.Equal(6, response.Result.Columns.Count);
        List<Row> rows = CollectColumns(backend, connectionId, 1, response);
        Assert.Single(rows);
        Assert.True(rows[0].Cells[0].Null);
        Assert.True(rows[0].Cells[1].Null);
        Assert.Equal("customers", rows[0].Cells[2].Value.Text);
        Assert.Equal("customer_id", rows[0].Cells[3].Value.Text);
        Assert.Equal(1L, rows[0].Cells[4].Value.Integer);
        Assert.Equal("PK_customers", rows[0].Cells[5].Value.Text);
    }

    [Fact]
    public void GetPrimaryKeyTableIsLiteral()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.Empty(backend.GetPrimaryKeys(
            connectionId, 1, null, null, "c%", 0).Page.Rows);
        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Empty(backend.GetPrimaryKeys(
            connectionId, 2, null, null, string.Empty, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 2).Success);
        Assert.Empty(backend.GetPrimaryKeys(
            connectionId, 3, "flex_odbc_test", null, "customers", 0).Page.Rows);
    }

    [Fact]
    public void GetStatisticsReturnsTheTableStatisticAndIndex()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.GetStatistics(
            connectionId, 1, null, null, "customers", 1, 0, 0);
        Assert.True(response.Success);
        Assert.Equal(13, response.Result.Columns.Count);
        List<Row> rows = CollectColumns(backend, connectionId, 1, response);
        Assert.Equal(2, rows.Count);
        Assert.Equal(0L, rows[0].Cells[6].Value.Integer);
        Assert.Equal(6L, rows[0].Cells[10].Value.Integer);
        Assert.Equal("PK_customers", rows[1].Cells[5].Value.Text);
        Assert.Equal("customer_id", rows[1].Cells[8].Value.Text);
    }

    [Fact]
    public void GetStatisticsTableIsLiteral()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.Empty(backend.GetStatistics(
            connectionId, 1, null, null, "c%", 1, 0, 0).Page.Rows);
        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Empty(backend.GetStatistics(
            connectionId, 2, null, null, "order_", 1, 0, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 2).Success);
        Assert.Empty(backend.GetStatistics(
            connectionId, 3, null, null, string.Empty, 1, 0, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 3).Success);
        Assert.Empty(backend.GetStatistics(
            connectionId, 4, "flex_odbc_test", null, "customers", 1, 0, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 4).Success);
        Assert.Empty(backend.GetStatistics(
            connectionId, 5, null, "dbo", "customers", 1, 0, 0).Page.Rows);
    }

    [Fact]
    public void GetStatisticsBothUniqueValuesKeepTheTableStatistic()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        foreach (ushort unique in new ushort[] { 0, 1 })
        {
            OperationResponse response = backend.GetStatistics(
                connectionId, (ulong)(unique + 1), null, null, "customers", unique, 0, 0);
            List<Row> rows = CollectColumns(
                backend, connectionId, (ulong)(unique + 1), response);
            Assert.Equal(2, rows.Count);
            Assert.Equal(0L, rows[0].Cells[6].Value.Integer);
            // The connection allows one active statement at a time.
            Assert.True(backend.FreeStmt(connectionId, (ulong)(unique + 1)).Success);
        }
    }

    [Fact]
    public void GetSpecialColumnsReturnsThePrimaryKeyColumn()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.GetSpecialColumns(
            connectionId, 1, null, null, "customers", 1, 0, 0, 0);
        Assert.True(response.Success);
        Assert.Equal(8, response.Result.Columns.Count);
        List<Row> rows = CollectColumns(backend, connectionId, 1, response);
        Assert.Single(rows);
        Assert.Equal(0L, rows[0].Cells[0].Value.Integer);
        Assert.Equal("customer_id", rows[0].Cells[1].Value.Text);
        Assert.Equal(4L, rows[0].Cells[2].Value.Integer);
        Assert.Equal("INTEGER", rows[0].Cells[3].Value.Text);
        Assert.Equal(10L, rows[0].Cells[4].Value.Integer);
        Assert.Equal(4L, rows[0].Cells[5].Value.Integer);
        Assert.Equal(0L, rows[0].Cells[6].Value.Integer);
        Assert.Equal(1L, rows[0].Cells[7].Value.Integer);
    }

    [Fact]
    public void GetSpecialColumnsRowverAndOtherScopesAreEmpty()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.Empty(backend.GetSpecialColumns(
            connectionId, 1, null, null, "customers", 2, 0, 0, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Empty(backend.GetSpecialColumns(
            connectionId, 2, null, null, "customers", 1, 1, 0, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 2).Success);
        Assert.Empty(backend.GetSpecialColumns(
            connectionId, 3, null, null, "c%", 1, 0, 0, 0).Page.Rows);
    }

    [Fact]
    public void GetProceduresReturnsTheSampleCatalog()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.GetProcedures(
            connectionId, 1, null, "d%", "usp_%", 0);
        Assert.True(response.Success);
        Assert.Equal(8, response.Result.Columns.Count);
        List<Row> rows = CollectColumns(backend, connectionId, 1, response);
        Assert.Equal(2, rows.Count);
        Assert.Equal("dbo", rows[0].Cells[1].Value.Text);
        Assert.Equal("usp_customers", rows[0].Cells[2].Value.Text);
        Assert.Equal(2L, rows[0].Cells[7].Value.Integer);
    }

    [Fact]
    public void GetProceduresCatalogIsLiteral()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.Empty(backend.GetProcedures(
            connectionId, 1, "flex_odbc_test", null, null, 0).Page.Rows);
        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Empty(backend.GetProcedures(
            connectionId, 2, "fl%", null, null, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 2).Success);
        Assert.Empty(backend.GetProcedures(
            connectionId, 3, string.Empty, null, null, 0).Page.Rows);
    }

    [Fact]
    public void GetProceduresSchemaAndProcArePatterns()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.Single(backend.GetProcedures(
            connectionId, 1, null, null, "usp_customer_", 0).Page.Rows);
        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Empty(backend.GetProcedures(
            connectionId, 2, null, null, "no_such_proc_xyz", 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 2).Success);
        Assert.Empty(backend.GetProcedures(
            connectionId, 3, null, null, string.Empty, 0).Page.Rows);
    }

    [Fact]
    public void GetTablePrivilegesReturnsTheSampleCatalog()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.GetTablePrivileges(
            connectionId, 1, null, "d%", "customer_", 0);
        Assert.True(response.Success);
        Assert.Equal(7, response.Result.Columns.Count);
        List<Row> rows = CollectColumns(backend, connectionId, 1, response);
        Assert.Equal(5, rows.Count);
        Assert.True(rows[0].Cells[0].Null);
        Assert.Equal("dbo", rows[0].Cells[1].Value.Text);
        Assert.Equal("customers", rows[0].Cells[2].Value.Text);
        Assert.Equal("dbo", rows[0].Cells[3].Value.Text);
        Assert.Equal("dbo", rows[0].Cells[4].Value.Text);
        Assert.Equal("DELETE", rows[0].Cells[5].Value.Text);
        Assert.Equal("YES", rows[0].Cells[6].Value.Text);
    }

    [Fact]
    public void GetTablePrivilegesCatalogIsLiteral()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.Empty(backend.GetTablePrivileges(
            connectionId, 1, "flex_odbc_test", null, null, 0).Page.Rows);
        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Empty(backend.GetTablePrivileges(
            connectionId, 2, "fl%", null, null, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 2).Success);
        Assert.Empty(backend.GetTablePrivileges(
            connectionId, 3, string.Empty, null, null, 0).Page.Rows);
    }

    [Fact]
    public void GetTablePrivilegesSchemaAndTableArePatterns()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.Equal(5, CollectColumns(
            backend, connectionId, 1,
            backend.GetTablePrivileges(
                connectionId, 1, null, null, "custom%", 0)).Count);
        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Empty(backend.GetTablePrivileges(
            connectionId, 2, null, null, "no_such_table_xyz", 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 2).Success);
        Assert.Empty(backend.GetTablePrivileges(
            connectionId, 3, null, null, string.Empty, 0).Page.Rows);
    }

    [Fact]
    public void GetColumnPrivilegesReturnsTheSampleCatalog()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.GetColumnPrivileges(
            connectionId, 1, null, "dbo", "customers", "name", 0);
        Assert.True(response.Success);
        Assert.Equal(8, response.Result.Columns.Count);
        List<Row> rows = CollectColumns(backend, connectionId, 1, response);
        Assert.Equal(4, rows.Count);
        Assert.True(rows[0].Cells[0].Null);
        Assert.Equal("dbo", rows[0].Cells[1].Value.Text);
        Assert.Equal("customers", rows[0].Cells[2].Value.Text);
        Assert.Equal("name", rows[0].Cells[3].Value.Text);
        Assert.Equal("dbo", rows[0].Cells[4].Value.Text);
        Assert.Equal("dbo", rows[0].Cells[5].Value.Text);
        Assert.Equal("INSERT", rows[0].Cells[6].Value.Text);
        Assert.Equal("YES", rows[0].Cells[7].Value.Text);

        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        // Rows are ordered by TABLE_CAT, TABLE_SCHEM, TABLE_NAME,
        // COLUMN_NAME, PRIVILEGE: active/INSERT first, rating/UPDATE last.
        List<Row> all = CollectColumns(
            backend, connectionId, 2,
            backend.GetColumnPrivileges(
                connectionId, 2, null, null, "customers", null, 0));
        Assert.Equal(28, all.Count);
        Assert.Equal("active", all[0].Cells[3].Value.Text);
        Assert.Equal("INSERT", all[0].Cells[6].Value.Text);
        Assert.Equal("rating", all[27].Cells[3].Value.Text);
        Assert.Equal("UPDATE", all[27].Cells[6].Value.Text);
    }

    [Fact]
    public void GetColumnPrivilegesNamesAreLiteralAndColumnIsAPattern()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.Empty(backend.GetColumnPrivileges(
            connectionId, 1, "fl%", null, "customers", null, 0).Page.Rows);
        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Empty(backend.GetColumnPrivileges(
            connectionId, 2, null, "d%", "customers", null, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 2).Success);
        Assert.Empty(backend.GetColumnPrivileges(
            connectionId, 3, null, null, "custom%", null, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 3).Success);
        Assert.Equal(4, CollectColumns(
            backend, connectionId, 4,
            backend.GetColumnPrivileges(
                connectionId, 4, null, null, "customers", "cust%", 0)).Count);
        Assert.True(backend.FreeStmt(connectionId, 4).Success);
        Assert.Empty(backend.GetColumnPrivileges(
            connectionId, 5, null, null, "customers", string.Empty, 0).Page.Rows);
    }

    [Fact]
    public void GetProcedureColumnsReturnsTheSampleCatalog()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.GetProcedureColumns(
            connectionId, 1, null, "d%", "usp_%", "@RETURN%", 0);
        Assert.True(response.Success);
        Assert.Equal(19, response.Result.Columns.Count);
        List<Row> rows = CollectColumns(backend, connectionId, 1, response);
        Assert.Equal(2, rows.Count);
        Assert.Equal("dbo", rows[0].Cells[1].Value.Text);
        Assert.Equal("usp_customers", rows[0].Cells[2].Value.Text);
        Assert.Equal("@RETURN_VALUE", rows[0].Cells[3].Value.Text);
        Assert.Equal(5L, rows[0].Cells[4].Value.Integer);
    }

    [Fact]
    public void GetProcedureColumnsCatalogIsLiteral()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.Empty(backend.GetProcedureColumns(
            connectionId, 1, "flex_odbc_test", null, null, null, 0).Page.Rows);
        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Empty(backend.GetProcedureColumns(
            connectionId, 2, "fl%", null, null, null, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 2).Success);
        // The empty literal denotes procedures without a catalog, which is
        // every sample procedure.
        OperationResponse response = backend.GetProcedureColumns(
            connectionId, 3, string.Empty, null, null, null, 0);
        List<Row> rows = CollectColumns(backend, connectionId, 3, response);
        Assert.Equal(2, rows.Count);
        Assert.Equal("usp_customers", rows[0].Cells[2].Value.Text);
        Assert.Equal("usp_orders", rows[1].Cells[2].Value.Text);
    }

    [Fact]
    public void GetProcedureColumnsSchemaProcAndColumnArePatterns()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.Single(backend.GetProcedureColumns(
            connectionId, 1, null, null, "usp_customer_", null, 0).Page.Rows);
        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Empty(backend.GetProcedureColumns(
            connectionId, 2, null, null, "no_such_proc_xyz", null, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 2).Success);
        Assert.Empty(backend.GetProcedureColumns(
            connectionId, 3, null, null, null, "no_such_column_xyz", 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 3).Success);
        Assert.Empty(backend.GetProcedureColumns(
            connectionId, 4, null, null, string.Empty, null, 0).Page.Rows);
    }

    [Fact]
    public void GetForeignKeysReturnsTheSamplePair()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.GetForeignKeys(
            connectionId, 1, null, null, "customers", null, null, null, 0);
        Assert.True(response.Success);
        Assert.Equal(14, response.Result.Columns.Count);
        List<Row> rows = CollectColumns(backend, connectionId, 1, response);
        Assert.Single(rows);
        Assert.True(rows[0].Cells[0].Null);
        Assert.True(rows[0].Cells[1].Null);
        Assert.Equal("customers", rows[0].Cells[2].Value.Text);
        Assert.Equal("customer_id", rows[0].Cells[3].Value.Text);
        Assert.True(rows[0].Cells[4].Null);
        Assert.True(rows[0].Cells[5].Null);
        Assert.Equal("orders", rows[0].Cells[6].Value.Text);
        Assert.Equal("customer_id", rows[0].Cells[7].Value.Text);
        Assert.Equal(1L, rows[0].Cells[8].Value.Integer);
        Assert.Equal(1L, rows[0].Cells[9].Value.Integer);
        Assert.Equal(1L, rows[0].Cells[10].Value.Integer);
        Assert.Equal("FK_orders_customers", rows[0].Cells[11].Value.Text);
        Assert.Equal("PK_customers", rows[0].Cells[12].Value.Text);
        Assert.Equal(7L, rows[0].Cells[13].Value.Integer);
    }

    [Fact]
    public void GetForeignKeyTableIsLiteralAndModeSelecting()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.Single(backend.GetForeignKeys(
            connectionId, 1, null, null, null, null, null, "orders", 0).Page.Rows);
        // The connection allows one active statement at a time.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Single(backend.GetForeignKeys(
            connectionId, 2, null, null, "customers", null, null, null, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 2).Success);
        Assert.Empty(backend.GetForeignKeys(
            connectionId, 3, null, null, "c%", null, null, null, 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 3).Success);
        Assert.Empty(backend.GetForeignKeys(
            connectionId, 4, null, null, null, null, "dbo", "orders", 0).Page.Rows);
        Assert.True(backend.FreeStmt(connectionId, 4).Success);
        Assert.Empty(backend.GetForeignKeys(
            connectionId, 5, null, null, "orders", null, null, "customers", 0).Page.Rows);
    }

    [Fact]
    public void AnswersConnectionInformation()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        GetInfoResponse name = backend.GetInfo(connectionId, 17);
        Assert.True(name.Success);
        Assert.False(string.IsNullOrEmpty(name.Text));

        GetInfoResponse version = backend.GetInfo(connectionId, 18);
        Assert.True(version.Success);
        Assert.False(string.IsNullOrEmpty(version.Text));

        Assert.Equal("HYC00", backend.GetInfo(connectionId, 9999).SqlState);
    }

    [Fact]
    public void GetInfoRequiresAConnectedConnection()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;

        Assert.Equal("08003", backend.GetInfo(connectionId, 17).SqlState);
        Assert.Equal("08003", backend.GetInfo(99, 17).SqlState);
    }

    private static OAuth2Auth OAuth2(string token, string tokenType)
    {
        return new OAuth2Auth
        {
            AccessToken = token,
            TokenType = tokenType,
            ExpiresAtUnixSeconds = 1800,
            Scope = "read",
            Issuer = "issuer",
        };
    }

    [Fact]
    public void RefreshAuthAcceptsAndReplacesTheHeldToken()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        RefreshAuthResponse first = backend.RefreshAuth(connectionId, OAuth2("first", "Bearer"));
        Assert.True(first.Success);
        Assert.Empty(first.SqlState);
        Assert.Empty(first.ErrorMessage);
        Assert.Equal("first", backend.HeldTokenForTest(connectionId)!.AccessToken);

        RefreshAuthResponse second = backend.RefreshAuth(connectionId, OAuth2("second", "bearer"));
        Assert.True(second.Success);
        Assert.Equal("second", backend.HeldTokenForTest(connectionId)!.AccessToken);
    }

    [Fact]
    public void RefreshAuthRejectsAnUnknownClosedOrFreedConnection()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.Equal("08003", backend.RefreshAuth(99, OAuth2("token", "Bearer")).SqlState);
        Assert.True(backend.Disconnect(connectionId).Success);
        Assert.Equal(
            "08003",
            backend.RefreshAuth(connectionId, OAuth2("token", "Bearer")).SqlState);

        ulong other = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(other, "DSN=mock").Success);
        Assert.True(backend.FreeConnect(other).Success);
        Assert.Equal("08003", backend.RefreshAuth(other, OAuth2("token", "Bearer")).SqlState);
    }

    [Fact]
    public void RefreshAuthRejectsMalformedMaterialAndKeepsTheHeldToken()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.RefreshAuth(connectionId, OAuth2("kept", "Bearer")).Success);

        OAuth2Auth?[] malformed =
        {
            null,
            OAuth2(string.Empty, "Bearer"),
            OAuth2("replacement", string.Empty),
            OAuth2("replacement", "Basic"),
        };
        foreach (OAuth2Auth? auth in malformed)
        {
            RefreshAuthResponse reply = backend.RefreshAuth(connectionId, auth);
            Assert.False(reply.Success);
            Assert.Equal("HY000", reply.SqlState);
            Assert.Equal("kept", backend.HeldTokenForTest(connectionId)!.AccessToken);
        }
    }

    [Fact]
    public void DisconnectDropsAndZeroizesTheHeldToken()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.RefreshAuth(connectionId, OAuth2("first", "Bearer")).Success);
        bool zeroized = false;
        backend.HeldTokenForTest(connectionId)!.ZeroizeProbe = () => zeroized = true;

        Assert.True(backend.Disconnect(connectionId).Success);

        Assert.True(zeroized);
        Assert.Null(backend.HeldTokenForTest(connectionId));
    }

    [Fact]
    public void FreeConnectDropsAndZeroizesTheHeldToken()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.RefreshAuth(connectionId, OAuth2("first", "Bearer")).Success);
        bool zeroized = false;
        backend.HeldTokenForTest(connectionId)!.ZeroizeProbe = () => zeroized = true;

        Assert.True(backend.FreeConnect(connectionId).Success);

        Assert.True(zeroized);
        Assert.Null(backend.HeldTokenForTest(connectionId));
    }

    [Fact]
    public void AReplacedTokenIsZeroized()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.RefreshAuth(connectionId, OAuth2("first", "Bearer")).Success);
        int zeroized = 0;
        backend.HeldTokenForTest(connectionId)!.ZeroizeProbe = () => zeroized++;

        Assert.True(backend.RefreshAuth(connectionId, OAuth2("second", "Bearer")).Success);

        Assert.Equal(1, zeroized);
        Assert.Equal("second", backend.HeldTokenForTest(connectionId)!.AccessToken);
    }

    [Fact]
    public void FreeEnvDropsEveryHeldToken()
    {
        (CsvBackend backend, ulong first) = Connected();
        Assert.True(backend.RefreshAuth(first, OAuth2("first", "Bearer")).Success);
        ulong second = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(second, "DSN=mock").Success);
        Assert.True(backend.RefreshAuth(second, OAuth2("second", "Bearer")).Success);
        bool firstZeroized = false;
        bool secondZeroized = false;
        backend.HeldTokenForTest(first)!.ZeroizeProbe = () => firstZeroized = true;
        backend.HeldTokenForTest(second)!.ZeroizeProbe = () => secondZeroized = true;

        Assert.True(backend.FreeEnv().Success);

        Assert.True(firstZeroized);
        Assert.True(secondZeroized);
        Assert.Null(backend.HeldTokenForTest(first));
        Assert.Null(backend.HeldTokenForTest(second));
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

    private const string CustomerIds =
        "select customer_id from customers order by customer_id";

    private const string CustomerNames =
        "select name from customers order by customer_id";

    private const int LargeRows = 200;

    /// <summary>
    /// A deterministic token double: counts observations and reports cancelled
    /// once the count reaches <c>tripAt</c>.
    /// </summary>
    private sealed class CountingCancel : ICancelToken
    {
        private readonly int tripAt;
        private int observations;

        public CountingCancel(int tripAt)
        {
            this.tripAt = tripAt;
        }

        public bool IsCancelled =>
            System.Threading.Interlocked.Increment(ref observations) >= tripAt;

        public int Observations => System.Threading.Volatile.Read(ref observations);
    }

    private static (CsvBackend Backend, ulong ConnectionId) LargeConnected()
    {
        var customers = new List<Customer>();
        for (int number = 1; number <= LargeRows; number++)
        {
            customers.Add(new Customer
            {
                CustomerId = number,
                Name = $"customer-{number}",
                Country = "US",
                Active = true,
                Rating = 1.0,
            });
        }
        CsvBackend backend = CsvBackend.FromSample(new SampleData { Customers = customers });
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        return (backend, connectionId);
    }

    private static void AssertCancelled(OperationResponse reply)
    {
        Assert.False(reply.Success);
        Assert.Equal("HY008", reply.SqlState);
        Assert.Equal("the operation was cancelled", reply.ErrorMessage);
        Assert.Equal(OperationStatus.Error, reply.Status);
        Assert.Null(reply.Result);
        Assert.Null(reply.Page);
    }

    [Fact]
    public void CancelledScanReturnsHy008WithNoPage()
    {
        (CsvBackend backend, ulong connectionId) = LargeConnected();

        var token = new CountingCancel(5);
        backend.SetCancel(token);
        OperationResponse reply = backend.ExecDirect(connectionId, 1, CustomerIds, 1000);
        AssertCancelled(reply);
        Assert.True(token.Observations <= 6, "exec_direct stops within one check interval");

        backend.SetCancel(NeverCancelToken.Instance);
        Assert.True(backend.Prepare(connectionId, 2, CustomerIds).Success);
        token = new CountingCancel(5);
        backend.SetCancel(token);
        reply = backend.Execute(connectionId, 2, 1000);
        AssertCancelled(reply);
        Assert.True(token.Observations <= 6, "execute stops within one check interval");

        backend.SetCancel(NeverCancelToken.Instance);
        Assert.True(backend.ExecDirect(connectionId, 3, CustomerIds, 10).Success);
        // A page is at most the sample's two-row page.
        token = new CountingCancel(3);
        backend.SetCancel(token);
        reply = backend.Fetch(connectionId, 3, 1000);
        AssertCancelled(reply);
        Assert.True(token.Observations <= 4, "fetch stops within one check interval");

        // A catalog page loop observes the token too: one check per row and
        // one before committing the page.
        backend.SetCancel(NeverCancelToken.Instance);
        token = new CountingCancel(2);
        backend.SetCancel(token);
        reply = backend.GetTables(connectionId, 3, null, null, null, null, 1000);
        AssertCancelled(reply);
        Assert.True(
            token.Observations <= 3,
            "the catalog page stops within one check interval");
    }

    [Fact]
    public void UntrippedTokenReturnsTheNormalPage()
    {
        (CsvBackend backend, ulong connectionId) = LargeConnected();
        var token = new CountingCancel(int.MaxValue);
        backend.SetCancel(token);

        OperationResponse reply = backend.ExecDirect(connectionId, 1, CustomerIds, 1000);

        Assert.True(reply.Success);
        Assert.NotNull(reply.Result);
        Assert.Equal(2, reply.Page.Rows.Count);
        Assert.True(reply.Page.HasMore);
        Assert.True(
            token.Observations >= LargeRows,
            "the scan ran over every source row");
    }

    [Fact]
    public void CancelLeavesThePriorStatementStateUnchanged()
    {
        (CsvBackend backend, ulong connectionId) = LargeConnected();
        backend.SetCancel(NeverCancelToken.Instance);
        OperationResponse first = backend.ExecDirect(connectionId, 1, CustomerIds, 10);
        Assert.True(first.Success);
        Assert.Equal(2, first.Page.Rows.Count);

        var token = new CountingCancel(3);
        backend.SetCancel(token);
        AssertCancelled(backend.ExecDirect(connectionId, 1, CustomerNames, 10));
        Assert.True(token.Observations <= 4, "the walk stops within one check interval");

        backend.SetCancel(NeverCancelToken.Instance);
        OperationResponse page = backend.Fetch(connectionId, 1, 10);
        Assert.Equal(2, page.Page.Rows.Count);
        Assert.True(page.Page.HasMore);

        // A cancelled catalog page leaves the same cursor untouched.
        backend.SetCancel(new CountingCancel(2));
        AssertCancelled(backend.GetTables(connectionId, 1, null, null, null, null, 1000));
        backend.SetCancel(NeverCancelToken.Instance);
        page = backend.Fetch(connectionId, 1, 10);
        Assert.Equal(2, page.Page.Rows.Count);
        Assert.True(page.Page.HasMore);

        (CsvBackend preparedBackend, ulong preparedConnection) = LargeConnected();
        Assert.True(preparedBackend.Prepare(preparedConnection, 1, CustomerIds).Success);
        preparedBackend.SetCancel(new CountingCancel(3));
        AssertCancelled(preparedBackend.Execute(preparedConnection, 1, 10));
        preparedBackend.SetCancel(NeverCancelToken.Instance);
        Assert.True(preparedBackend.Execute(preparedConnection, 1, 10).Success);
    }
}
