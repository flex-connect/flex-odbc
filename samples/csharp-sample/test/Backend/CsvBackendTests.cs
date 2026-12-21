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
    public void AcceptsTheCertificateMarker()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;

        OperationResponse store = backend.Connect(
            connectionId,
            "DSN=mock;CertificateThumbprint=0123456789abcdef0123456789abcdef01234567",
            new AuthMaterial
            {
                Certificate = new CertificateAuth
                {
                    Store = new StoreCertificate
                    {
                        Store = CertificateStore.CurrentUser,
                        Thumbprint = "0123456789abcdef0123456789abcdef01234567",
                    },
                },
            });
        Assert.True(store.Success, store.ErrorMessage);
        Assert.Equal("store", backend.CertificateSourceForTest(connectionId));

        OperationResponse file = backend.Connect(
            connectionId,
            @"DSN=mock;CertificateFile=C:\flex-test\client.pfx",
            new AuthMaterial
            {
                Certificate = new CertificateAuth
                {
                    File = new FileCertificate
                    {
                        CertificateFile = @"C:\flex-test\client.pfx",
                    },
                },
            });
        Assert.True(file.Success, file.ErrorMessage);
        Assert.Equal("file", backend.CertificateSourceForTest(connectionId));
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
    public void AdvertisesBookmarkSupport()
    {
        CsvBackend backend = FixtureData.Backend();

        Assert.True(backend.SupportsStaticCursor);
        Assert.True(backend.SupportsBookmarks);
        Assert.True(backend.SupportsSetPos);
    }

    /// <summary>
    /// The captured <c>customer_types</c> baseline: the 7-column result, a
    /// 2 + 2 + 2 page sequence, then an empty page, with the first and last
    /// rows checked cell by cell.
    /// </summary>
    [Fact]
    public void CustomerTypesResultMatchesTheQueryBaseline()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.ExecDirect(
            connectionId,
            1,
            CsvBackend.CustomerTypesSql,
            0);

        Assert.True(response.Success, response.ErrorMessage);
        Result result = response.Result!;
        Assert.Equal(7, result.Columns.Count);
        var columns = new (string, int, ulong, int, bool)[result.Columns.Count];
        for (int index = 0; index < result.Columns.Count; index++)
        {
            Column column = result.Columns[index];
            columns[index] = (
                column.Name,
                column.TypeCode,
                column.ColumnSize,
                column.DecimalDigits,
                column.Nullable);
        }
        Assert.Equal(
            new[]
            {
                ("customer_id", 4, 10UL, 0, false),
                ("name", -9, 64UL, 0, false),
                ("country", 12, 2UL, 0, false),
                ("created_at", 93, 23UL, 3, false),
                ("credit_limit", 3, 10UL, 2, false),
                ("active", -7, 1UL, 0, false),
                ("rating", 6, 53UL, 0, false),
            },
            columns);

        Page first = response.Page!;
        Assert.Equal(2, first.Rows.Count);
        Assert.True(first.HasMore);
        Row alice = first.Rows[0];
        Assert.Equal(1L, alice.Cells[0].Value.Integer);
        Assert.Equal("Alice", alice.Cells[1].Value.Text);
        Assert.Equal("US", alice.Cells[2].Value.Text);
        Assert.Equal(2023, alice.Cells[3].Value.Timestamp.Year);
        Assert.Equal(1u, alice.Cells[3].Value.Timestamp.Month);
        Assert.Equal(15u, alice.Cells[3].Value.Timestamp.Day);
        Assert.Equal(10u, alice.Cells[3].Value.Timestamp.Hour);
        Assert.Equal(30u, alice.Cells[3].Value.Timestamp.Minute);
        Assert.Equal(0u, alice.Cells[3].Value.Timestamp.Second);
        Assert.Equal(500_000L, alice.Cells[4].Value.DecimalValue.Unscaled);
        Assert.Equal(2, alice.Cells[4].Value.DecimalValue.Scale);
        Assert.True(alice.Cells[5].Value.Bit);
        Assert.Equal(4.5, alice.Cells[6].Value.DoubleValue);

        Page second = backend.Fetch(connectionId, 1, 0).Page!;
        Assert.Equal(2, second.Rows.Count);
        Assert.True(second.HasMore);

        Page third = backend.Fetch(connectionId, 1, 0).Page!;
        Assert.Equal(2, third.Rows.Count);
        Assert.False(third.HasMore);
        Row frank = third.Rows[1];
        Assert.Equal(6L, frank.Cells[0].Value.Integer);
        Assert.Equal("Frank", frank.Cells[1].Value.Text);
        Assert.Equal("US", frank.Cells[2].Value.Text);
        Assert.Equal(2023, frank.Cells[3].Value.Timestamp.Year);
        Assert.Equal(6u, frank.Cells[3].Value.Timestamp.Month);
        Assert.Equal(30u, frank.Cells[3].Value.Timestamp.Day);
        Assert.Equal(23u, frank.Cells[3].Value.Timestamp.Hour);
        Assert.Equal(59u, frank.Cells[3].Value.Timestamp.Minute);
        Assert.Equal(59u, frank.Cells[3].Value.Timestamp.Second);
        Assert.Equal(0L, frank.Cells[4].Value.DecimalValue.Unscaled);
        Assert.Equal(2, frank.Cells[4].Value.DecimalValue.Scale);
        Assert.False(frank.Cells[5].Value.Bit);
        Assert.Equal(1.0, frank.Cells[6].Value.DoubleValue);

        Page exhausted = backend.Fetch(connectionId, 1, 0).Page!;
        Assert.Empty(exhausted.Rows);
        Assert.False(exhausted.HasMore);
    }

    /// <summary>
    /// The captured <c>longvarchar_200kb</c> baseline: one LONGVARCHAR column
    /// and one 200,000-byte row.
    /// </summary>
    [Fact]
    public void LongVarchar200KbResultMatchesTheQueryBaseline()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        string hostSql =
            "select cast(REPEAT(cast('a' as varchar(max)), 200000) as text) as long_text";
        foreach ((ulong statement, string text) in new[]
                 {
                     (1UL, CsvBackend.LongVarchar200KbSql),
                     (2UL, hostSql),
                 })
        {
            OperationResponse response = backend.ExecDirect(
                connectionId,
                statement,
                text,
                0);

            Assert.True(response.Success, response.ErrorMessage);
            Result result = response.Result!;
            Column column = Assert.Single(result.Columns);
            Assert.Equal("long_text", column.Name);
            Assert.Equal(-1, column.TypeCode);
            Assert.Equal(2_147_483_647UL, column.ColumnSize);
            Assert.Equal(0, column.DecimalDigits);
            Assert.True(column.Nullable);

            Page first = response.Page!;
            Row row = Assert.Single(first.Rows);
            Assert.Single(row.Cells);
            Assert.Equal(200_000, row.Cells[0].Value.Text.Length);
            Assert.All(row.Cells[0].Value.Text, character => Assert.Equal('a', character));

            Page exhausted = backend.Fetch(connectionId, statement, 0).Page!;
            Assert.Empty(exhausted.Rows);
            Assert.False(exhausted.HasMore);
        }
    }

    [Fact]
    public void LongVarchar200KbProviderHandlesCancelAndEmptyPages()
    {
        var provider = new LongVarchar200KbPageProvider();
        Assert.Equal(1, provider.RowCount);

        // A cancel observed before the row is built returns null.
        Assert.Null(provider.FetchPage(0, 2, new CountingCancel(1)));

        // A cancel observed before the page is committed also returns null.
        Assert.Null(provider.FetchPage(0, 2, new CountingCancel(2)));

        // start > 0 and size == 0 both build an empty page.
        DataPage pastStart = provider.FetchPage(1, 2, NeverCancelToken.Instance)!;
        Assert.Empty(pastStart.Rows);
        Assert.False(pastStart.HasMore);
        DataPage zeroSize = provider.FetchPage(0, 0, NeverCancelToken.Instance)!;
        Assert.Empty(zeroSize.Rows);
        Assert.False(zeroSize.HasMore);

        // The first page carries the one 200,000-byte cell.
        DataPage first = provider.FetchPage(0, 2, NeverCancelToken.Instance)!;
        DataRow row = Assert.Single(first.Rows);
        DataCell.TextCell cell = Assert.IsType<DataCell.TextCell>(Assert.Single(row.Cells));
        Assert.Equal(200_000, cell.Value.Length);
        Assert.False(first.HasMore);

        // Row(1) is the long row; Row(2) is past the end.
        Assert.NotNull(provider.Row(1));
        Assert.Null(provider.Row(2));
    }

    [Fact]
    public void PrepareReturnsLongVarchar200KbMetadata()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.Prepare(
            connectionId,
            1,
            CsvBackend.LongVarchar200KbSql);

        Assert.True(response.Success, response.ErrorMessage);
        Column column = Assert.Single(response.Result.Columns);
        Assert.Equal("long_text", column.Name);
        Assert.Equal(-1, column.TypeCode);
        Assert.Equal(2_147_483_647UL, column.ColumnSize);
        Assert.Equal(0, column.DecimalDigits);
        Assert.True(column.Nullable);
        Assert.Null(response.Page);
    }

    [Fact]
    public void StaticExecDirectReturnsAStaticPage()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.ExecDirect(
            connectionId,
            1,
            CsvBackend.CustomerTypesSql,
            0,
            null,
            staticCursor: true,
            rowLimit: 0);
        Assert.True(response.Success, response.ErrorMessage);
        Assert.Equal(1UL, response.Page.FirstRow);
        Assert.Equal(6UL, response.Page.RowCount);
        Assert.Equal(2, response.Page.Rows.Count);
        Assert.True(response.Page.HasMore);

        OperationResponse limited = backend.ExecDirect(
            connectionId,
            2,
            CsvBackend.CustomerTypesSql,
            0,
            null,
            staticCursor: true,
            rowLimit: 3);
        Assert.True(limited.Success, limited.ErrorMessage);
        Assert.Equal(1UL, limited.Page.FirstRow);
        Assert.Equal(3UL, limited.Page.RowCount);
        Assert.Equal(2, limited.Page.Rows.Count);
        Assert.True(limited.Page.HasMore);
        OperationResponse next = backend.Fetch(connectionId, 2, 0);
        Assert.Single(next.Page.Rows);
        Assert.False(next.Page.HasMore);
    }

    [Fact]
    public void StaticPagesCarryBookmarksAndFetchByBookmark()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.ExecDirect(
            connectionId,
            1,
            CsvBackend.CustomerTypesSql,
            2,
            null,
            staticCursor: true);
        Assert.True(response.Success, response.ErrorMessage);
        Assert.Equal(1UL, response.Page.FirstRow);
        Assert.Equal(1UL, response.Page.Rows[0].Bookmark);
        Assert.Equal(2UL, response.Page.Rows[1].Bookmark);

        OperationResponse byBookmark = backend.Fetch(connectionId, 1, 2, 0, 2);
        Assert.True(byBookmark.Success);
        Assert.Equal(2UL, byBookmark.Page.FirstRow);
        Assert.Equal(2UL, byBookmark.Page.Rows[0].Bookmark);

        OperationResponse offset = backend.Fetch(connectionId, 1, 2, 0, 1, 1);
        Assert.True(offset.Success);
        Assert.Equal(2UL, offset.Page.FirstRow);
        Assert.Equal(2UL, offset.Page.Rows[0].Bookmark);

        // A bookmark past the snapshot is the reference's invalid bookmark, and
        // its full record names the native error and the targeted row.
        OperationResponse past = backend.Fetch(connectionId, 1, 2, 0, 99);
        Assert.False(past.Success);
        Assert.Equal("HY111", past.SqlState);
        Diagnostic record = Assert.Single(past.Diagnostics);
        Assert.Equal("HY111", record.SqlState);
        Assert.Equal(111, record.NativeError);
        Assert.Equal(99L, record.RowNumber);
        Assert.Equal(0, record.ColumnNumber);
    }

    [Fact]
    public void SetPosIsHyc00()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        foreach (SetPosOperation operation in new[]
                 {
                     SetPosOperation.Refresh,
                     SetPosOperation.Update,
                     SetPosOperation.Delete,
                 })
        {
            var request = new SetPosRequest
            {
                ConnectionId = connectionId,
                StatementId = 1,
                RowNumber = 1,
                Operation = operation,
            };
            OperationResponse reply = backend.SetPos(connectionId, 1, request);
            Assert.False(reply.Success, operation.ToString());
            Assert.Equal("HYC00", reply.SqlState);
            Assert.False(string.IsNullOrEmpty(reply.ErrorMessage));
        }
    }

    [Fact]
    public void FetchPagesTheCustomerTypesCursor()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.ExecDirect(
            connectionId,
            1,
            CsvBackend.CustomerTypesSql,
            0).Success);

        OperationResponse second = backend.Fetch(connectionId, 1, 0);
        Assert.Equal(2, second.Page.Rows.Count);
        Assert.True(second.Page.HasMore);

        OperationResponse third = backend.Fetch(connectionId, 1, 0);
        Assert.Equal(2, third.Page.Rows.Count);
        Assert.False(third.Page.HasMore);

        OperationResponse exhausted = backend.Fetch(connectionId, 1, 0);
        Assert.Empty(exhausted.Page.Rows);
        Assert.False(exhausted.Page.HasMore);
    }

    [Fact]
    public void FetchWithoutACursorIsHyc00()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.Fetch(connectionId, 1, 0);

        Assert.False(response.Success);
        Assert.Equal("HYC00", response.SqlState);
        Assert.False(string.IsNullOrEmpty(response.ErrorMessage));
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

        Assert.Equal("08003", backend.ExecDirect(
            connectionId, 1, CsvBackend.CustomerTypesSql, 0).SqlState);
        Assert.Equal("08003", backend.ExecDirect(
            99, 1, CsvBackend.CustomerTypesSql, 0).SqlState);
    }

    [Fact]
    public void ExecDirectUnknownQueryIsHyc00()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.ExecDirect(
            connectionId,
            1,
            CsvBackend.CustomerTypesSql,
            0).Success);

        OperationResponse response = backend.ExecDirect(
            connectionId,
            1,
            "select * from nowhere",
            0);

        Assert.False(response.Success);
        Assert.Equal("HYC00", response.SqlState);
        Assert.False(string.IsNullOrEmpty(response.ErrorMessage));
        Assert.NotEqual("IM001", response.SqlState);
        Assert.NotEqual("HY000", response.SqlState);
        // The failed execution replaced the statement's prior cursor.
        Assert.Equal("HYC00", backend.Fetch(connectionId, 1, 0).SqlState);
    }

    [Fact]
    public void ExecDirectMatchesOnlyTheNormalizedCatalog()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse normalized = backend.ExecDirect(
            connectionId,
            1,
            CsvBackend.CustomerTypesSql,
            0);
        Assert.True(normalized.Success, normalized.ErrorMessage);
        Assert.Equal(7, normalized.Result!.Columns.Count);
        Assert.Equal(2, normalized.Page!.Rows.Count);
        Assert.True(normalized.Page.HasMore);

        // T-SQL-only spellings reach the backend unnormalized here and match no
        // catalog key: there are two normalized keys and no raw fallback.
        string[] rawVariants =
        {
            "select top 6 customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id",
            "select [customer_id], name, country, created_at, credit_limit, active, rating from customers order by customer_id",
            "select { fn convert(name, SQL_VARCHAR) } from customers order by customer_id",
        };
        for (int index = 0; index < rawVariants.Length; index++)
        {
            string text = rawVariants[index];
            OperationResponse response = backend.ExecDirect(
                connectionId,
                (ulong)(index + 2),
                text,
                0);

            Assert.False(response.Success, text);
            Assert.Equal("HYC00", response.SqlState);
            Assert.False(string.IsNullOrEmpty(response.ErrorMessage), text);
            Assert.NotEqual("IM001", response.SqlState);
            Assert.NotEqual("HY000", response.SqlState);
        }
    }

    [Fact]
    public void PrepareReturnsCustomerTypesMetadata()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse response = backend.Prepare(
            connectionId,
            1,
            CsvBackend.CustomerTypesSql);

        Assert.True(response.Success, response.ErrorMessage);
        Assert.Equal(7, response.Result.Columns.Count);
        Assert.Equal("customer_id", response.Result.Columns[0].Name);
        Assert.Null(response.Page);
    }

    [Fact]
    public void PrepareSucceedsForAnyText()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        foreach (string text in new[]
                 {
                     "set nocount on",
                     "select * from missing_table",
                     "select 1",
                 })
        {
            OperationResponse response = backend.Prepare(connectionId, 1, text);
            Assert.True(response.Success, text);
            Assert.Null(response.Result);
            Assert.Null(response.Page);
        }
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
    public void PrepareAndDescribeParamReportMarkers()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        string markerQuery =
            "select customer_id from customers where customer_id = ? and name = ?";
        Assert.True(backend.Prepare(connectionId, 1, markerQuery).Success);
        Assert.True(backend.Prepare(connectionId, 2, "select * from nowhere").Success);
        Assert.True(backend.Prepare(connectionId, 3, "select 1").Success);

        DescribeParamResponse first = backend.DescribeParam(connectionId, 1, 1);
        Assert.True(first.Success, first.ErrorMessage);
        Assert.Equal(
            (12, 10UL, 0, 1),
            (
                first.Parameter.DataType,
                first.Parameter.ColumnSize,
                first.Parameter.DecimalDigits,
                first.Parameter.Nullable));
        DescribeParamResponse second = backend.DescribeParam(connectionId, 1, 2);
        Assert.True(second.Success, second.ErrorMessage);
        Assert.Equal(20UL, second.Parameter.ColumnSize);

        foreach (uint number in new[] { 0u, 3u })
        {
            DescribeParamResponse past = backend.DescribeParam(connectionId, 1, number);
            Assert.False(past.Success, $"parameter {number}");
            Assert.True(
                past.SqlState == "07009",
                $"parameter {number}: {past.SqlState}");
        }

        // Markerless text prepares, but has no parameter to describe.
        Assert.Equal("07009", backend.DescribeParam(connectionId, 3, 1).SqlState);

        // Nothing is prepared for this statement.
        Assert.Equal("HY010", backend.DescribeParam(connectionId, 9, 1).SqlState);

        // FreeStmt drops the prepared markers.
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Equal("HY010", backend.DescribeParam(connectionId, 1, 1).SqlState);
    }

    [Fact]
    public void ExecuteIsHyc00()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.Prepare(connectionId, 1, CsvBackend.CustomerTypesSql).Success);

        OperationResponse response = backend.Execute(connectionId, 1, 0);

        Assert.False(response.Success);
        Assert.Equal("HYC00", response.SqlState);
        Assert.False(string.IsNullOrEmpty(response.ErrorMessage));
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
    public void PrepareStateIsDroppedByFreeStmtAndDisconnect()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        Assert.True(backend.Prepare(
            connectionId,
            1,
            "select customer_id from customers where customer_id = ?").Success);
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Equal("HY010", backend.DescribeParam(connectionId, 1, 1).SqlState);

        Assert.True(backend.Prepare(
            connectionId,
            2,
            "select customer_id from customers where customer_id = ?").Success);
        Assert.True(backend.Disconnect(connectionId).Success);
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        Assert.Equal("HY010", backend.DescribeParam(connectionId, 2, 1).SqlState);
    }

    [Fact]
    public void CatalogCallsAreHyc00()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        OperationResponse[] replies =
        {
            backend.GetTables(connectionId, 1, null, null, null, null, 0),
            backend.GetColumns(connectionId, 1, null, null, null, null, 0),
            backend.GetPrimaryKeys(connectionId, 1, null, null, "customers", 0),
            backend.GetForeignKeys(connectionId, 1, null, null, null, null, null, null, 0),
            backend.GetStatistics(connectionId, 1, null, null, "customers", 0, 0, 0),
            backend.GetSpecialColumns(connectionId, 1, null, null, "customers", 1, 0, 0, 0),
            backend.GetProcedures(connectionId, 1, null, null, null, 0),
            backend.GetProcedureColumns(connectionId, 1, null, null, null, null, 0),
            backend.GetTablePrivileges(connectionId, 1, null, null, null, 0),
            backend.GetColumnPrivileges(connectionId, 1, null, null, "customers", null, 0),
        };

        for (int index = 0; index < replies.Length; index++)
        {
            Assert.False(replies[index].Success, $"catalog call {index}");
            Assert.True(
                replies[index].SqlState == "HYC00",
                $"catalog call {index} returned {replies[index].SqlState}");
            Assert.False(
                string.IsNullOrEmpty(replies[index].ErrorMessage),
                $"catalog call {index}");
        }
    }

    [Fact]
    public void ForwardedAttributesAreHyc00()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        foreach (int attribute in new[] { 2, 109, 9999 })
        {
            AttributeResponse setStatement = backend.SetAttribute(
                connectionId, 1, attribute, 1);
            Assert.False(setStatement.Success, $"statement set {attribute}");
            Assert.True(
                setStatement.SqlState == "HYC00",
                $"statement set {attribute} returned {setStatement.SqlState}");
            Assert.False(
                string.IsNullOrEmpty(setStatement.ErrorMessage),
                $"statement set {attribute}");

            AttributeResponse getStatement = backend.GetAttribute(
                connectionId, 1, attribute);
            Assert.False(getStatement.Success, $"statement get {attribute}");
            Assert.True(
                getStatement.SqlState == "HYC00",
                $"statement get {attribute} returned {getStatement.SqlState}");
            Assert.False(
                string.IsNullOrEmpty(getStatement.ErrorMessage),
                $"statement get {attribute}");

            AttributeResponse setConnection = backend.SetConnectionAttribute(
                connectionId, attribute, 1, null);
            Assert.False(setConnection.Success, $"connection set {attribute}");
            Assert.True(
                setConnection.SqlState == "HYC00",
                $"connection set {attribute} returned {setConnection.SqlState}");
            Assert.False(
                string.IsNullOrEmpty(setConnection.ErrorMessage),
                $"connection set {attribute}");

            AttributeResponse getConnection = backend.GetConnectionAttribute(
                connectionId, attribute);
            Assert.False(getConnection.Success, $"connection get {attribute}");
            Assert.True(
                getConnection.SqlState == "HYC00",
                $"connection get {attribute} returned {getConnection.SqlState}");
            Assert.False(
                string.IsNullOrEmpty(getConnection.ErrorMessage),
                $"connection get {attribute}");
        }
    }

    [Fact]
    public void FreeCursorClearsTheCursorAndKeepsPreparedState()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.ExecDirect(
            connectionId,
            1,
            CsvBackend.CustomerTypesSql,
            0).Success);

        Assert.True(backend.FreeCursor(connectionId, 1).Success);
        Assert.Equal("HYC00", backend.Fetch(connectionId, 1, 0).SqlState);

        Assert.True(backend.Prepare(
            connectionId,
            2,
            "select customer_id from customers where customer_id = ?").Success);
        Assert.True(backend.FreeCursor(connectionId, 2).Success);
        Assert.True(backend.DescribeParam(connectionId, 2, 1).Success);
    }

    [Fact]
    public void FreeCursorAndFreeStmtSucceed()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.ExecDirect(
            connectionId,
            1,
            CsvBackend.CustomerTypesSql,
            0).Success);

        Assert.True(backend.FreeCursor(connectionId, 1).Success);
        Assert.Equal("HYC00", backend.Fetch(connectionId, 1, 0).SqlState);
        Assert.True(backend.FreeCursor(connectionId, 1).Success);

        Assert.True(backend.ExecDirect(
            connectionId,
            1,
            CsvBackend.CustomerTypesSql,
            0).Success);
        Assert.True(backend.FreeStmt(connectionId, 1).Success);
        Assert.Equal("HYC00", backend.Fetch(connectionId, 1, 0).SqlState);
        Assert.True(backend.FreeStmt(connectionId, 1).Success);

        // Cleanup succeeds on an unconnected statement id.
        ulong unconnected = backend.AllocConnect().ConnectionId;
        Assert.True(backend.FreeCursor(unconnected, 5).Success);
        Assert.True(backend.FreeStmt(unconnected, 5).Success);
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

    [Fact]
    public void LifecycleGetInfoReportsDbmsNameAndVersion()
    {
        (CsvBackend backend, ulong connectionId) = Connected();

        foreach ((uint infoType, string expected) in new[]
                 {
                     (17u, "flex-odbc CSV sample"),
                     (18u, "0.1.0"),
                 })
        {
            GetInfoResponse reply = backend.GetInfo(connectionId, infoType);
            Assert.True(reply.Success, $"info type {infoType}");
            Assert.Equal(expected, reply.Text);
        }

        Assert.Equal("HYC00", backend.GetInfo(connectionId, 9999).SqlState);

        CsvBackend unconnected = FixtureData.Backend();
        ulong other = unconnected.AllocConnect().ConnectionId;
        Assert.Equal("08003", unconnected.GetInfo(other, 17).SqlState);
    }

    [Fact]
    public void MoreResultsIsNoDataWithoutABatch()
    {
        (CsvBackend backend, ulong connectionId) = Connected();
        Assert.True(backend.ExecDirect(
            connectionId,
            1,
            CsvBackend.CustomerTypesSql,
            0).Success);

        OperationResponse reply = backend.MoreResults(connectionId, 1, 0);

        Assert.False(reply.Success);
        Assert.Equal(OperationStatus.NoData, reply.Status);
        Assert.Empty(reply.SqlState);
        Assert.Empty(reply.ErrorMessage);
        Assert.Equal("HYC00", backend.Fetch(connectionId, 1, 0).SqlState);

        OperationResponse fresh = backend.MoreResults(connectionId, 2, 0);
        Assert.Equal(OperationStatus.NoData, fresh.Status);
        Assert.False(fresh.Success);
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
        OperationResponse reply = backend.ExecDirect(
            connectionId, 1, CsvBackend.CustomerTypesSql, 1000);
        AssertCancelled(reply);
        Assert.True(token.Observations <= 6, "exec_direct stops within one check interval");
    }

    [Fact]
    public void UntrippedTokenReturnsTheNormalPage()
    {
        (CsvBackend backend, ulong connectionId) = LargeConnected();
        var token = new CountingCancel(int.MaxValue);
        backend.SetCancel(token);

        OperationResponse reply = backend.ExecDirect(
            connectionId, 1, CsvBackend.CustomerTypesSql, 1000);

        Assert.True(reply.Success);
        Assert.NotNull(reply.Result);
        Assert.Equal(2, reply.Page.Rows.Count);
        Assert.True(reply.Page.HasMore);
        Assert.True(
            token.Observations >= LargeRows,
            "the scan ran over every source row");
    }
}
