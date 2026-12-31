using System;
using System.Collections.Generic;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Backend;
using FlexOdbc.Sidecar.CSharp.Controller;
using Xunit;

namespace FlexOdbc.Sidecar.CSharp.Tests;

public class RequestRouterTests
{
    private static readonly string[] StarterGaps =
    {
        "SQLColumnPrivileges",
        "SQLColumns",
        "SQLForeignKeys",
        "SQLGetConnectAttr",
        "SQLGetStmtAttr",
        "SQLPrimaryKeys",
        "SQLProcedureColumns",
        "SQLProcedures",
        "SQLSetConnectAttr",
        "SQLSetStmtAttr",
        "SQLSpecialColumns",
        "SQLStatistics",
        "SQLTablePrivileges",
        "SQLTables",
    };

    [Fact]
    public void HelloDeclaresTheStarterGaps()
    {
        CsvBackend backend = FixtureData.Backend();
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 5,
            Hello = new HelloRequest(),
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.Equal(Response.BodyOneofCase.Hello, result.Response.BodyCase);
        HelloResponse hello = result.Response.Hello;
        Assert.Equal(1u, hello.Version);
        Assert.Equal(5ul, result.Response.RequestId);
        Assert.Equal(StarterGaps, hello.UnimplementedFunctions);
        // The starter keeps every other hello capability bit unchanged.
        Assert.True(hello.SupportsCancel);
        Assert.True(hello.SupportsAuthMaterial);
        Assert.True(hello.SupportsAuthConfig);
        Assert.True(hello.SupportsStaticCursor);
        Assert.True(hello.SupportsBookmarks);
        Assert.True(hello.SupportsSetPos);
        Assert.True(hello.SupportsOutputParameters);
        Assert.True(hello.SupportsAuthRefresh);
        Assert.True(hello.SupportsIntegratedAuth);
        Assert.True(hello.SupportsCertificateAuth);
    }

    [Fact]
    public void HelloAdvertisesSupportsCertificateAuth()
    {
        CsvBackend backend = FixtureData.Backend();
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 21,
            Hello = new HelloRequest(),
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.Equal(Response.BodyOneofCase.Hello, result.Response.BodyCase);
        Assert.True(result.Response.Hello.SupportsCertificateAuth);
    }

    [Fact]
    public void Hello_OmitsEnumerationCapability()
    {
        CsvBackend backend = FixtureData.Backend();
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 22,
            Hello = new HelloRequest(),
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.Equal(Response.BodyOneofCase.Hello, result.Response.BodyCase);
        Assert.False(result.Response.Hello.SupportsEnumeration);
    }

    [Fact]
    public void Enumerate_ReportsUnsupported()
    {
        CsvBackend backend = FixtureData.Backend();
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 23,
            Enumerate = new EnumerateRequest
            {
                ConnectionId = 1,
                Scope = EnumerateScope.Databases,
                MaxItems = 0,
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.Equal(Response.BodyOneofCase.Operation, result.Response.BodyCase);
        Assert.False(result.Response.Operation.Success);
        Assert.Equal("HYC00", result.Response.Operation.SqlState);
    }

    [Fact]
    public void AuthConfigListsCertificate()
    {
        CsvBackend backend = FixtureData.Backend();
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 22,
            AuthConfig = new AuthConfigRequest(),
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.Equal(Response.BodyOneofCase.AuthConfig, result.Response.BodyCase);
        Assert.Contains(AuthMethod.Certificate, result.Response.AuthConfig.Methods);
    }

    [Fact]
    public void RoutesCertificateConnectRequest()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 23,
            Connect = new ConnectRequest
            {
                ConnectionId = connectionId,
                ConnectionString =
                    "DSN=mock;CertificateThumbprint=0123456789abcdef0123456789abcdef01234567",
                Auth = new AuthMaterial
                {
                    Certificate = new CertificateAuth
                    {
                        Store = new StoreCertificate
                        {
                            Store = CertificateStore.CurrentUser,
                            Thumbprint = "0123456789abcdef0123456789abcdef01234567",
                        },
                    },
                },
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.Equal(Response.BodyOneofCase.Operation, result.Response.BodyCase);
        Assert.True(result.Response.Operation.Success);
        Assert.Equal("store", backend.CertificateSourceForTest(connectionId));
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
        Assert.Equal(StarterGaps, result.Response.Hello.UnimplementedFunctions);
    }

    [Fact]
    public void HelloAdvertisesSupportsIntegratedAuth()
    {
        CsvBackend backend = FixtureData.Backend();
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 18,
            Hello = new HelloRequest(),
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.Equal(Response.BodyOneofCase.Hello, result.Response.BodyCase);
        Assert.True(result.Response.Hello.SupportsIntegratedAuth);
    }

    [Fact]
    public void AuthConfigListsIntegrated()
    {
        CsvBackend backend = FixtureData.Backend();
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 19,
            AuthConfig = new AuthConfigRequest(),
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.Equal(Response.BodyOneofCase.AuthConfig, result.Response.BodyCase);
        Assert.Contains(AuthMethod.Integrated, result.Response.AuthConfig.Methods);
    }

    [Fact]
    public void RoutesIntegratedConnectRequest()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 20,
            Connect = new ConnectRequest
            {
                ConnectionId = connectionId,
                ConnectionString = "DSN=mock;Trusted_Connection=yes",
                Auth = new AuthMaterial
                {
                    Integrated = new IntegratedAuth { AllowUi = true },
                },
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.Equal(Response.BodyOneofCase.Operation, result.Response.BodyCase);
        Assert.True(result.Response.Operation.Success);
        Assert.True(backend.IntegratedAllowUiForTest(connectionId));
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
        CsvBackend backend = FixtureData.Backend();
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
        CsvBackend backend = FixtureData.Backend();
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
        CsvBackend backend = FixtureData.Backend();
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
                Query = CsvBackend.CustomerTypesSql,
                MaxRows = 0,
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.True(result.Response.Operation.Success);
        Assert.Equal(7, result.Response.Operation.Result.Columns.Count);
        Assert.Equal(2, result.Response.Operation.Page.Rows.Count);
        Assert.True(result.Response.Operation.Page.HasMore);
        Assert.Equal(
            "Alice",
            result.Response.Operation.Page.Rows[0].Cells[1].Value.Text);
    }

    [Fact]
    public void DispatchesFetch()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        Assert.True(backend.ExecDirect(
            connectionId,
            1,
            CsvBackend.CustomerTypesSql,
            0).Success);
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
        Assert.Equal(2, result.Response.Operation.Page.Rows.Count);
        Assert.True(result.Response.Operation.Page.HasMore);
        Assert.Equal(
            "Carol",
            result.Response.Operation.Page.Rows[0].Cells[1].Value.Text);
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
        Assert.False(result.Response.Operation.Success);
        Assert.Equal("HYC00", result.Response.Operation.SqlState);
        Assert.False(string.IsNullOrEmpty(result.Response.Operation.ErrorMessage));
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
        Assert.False(result.Response.Operation.Success);
        Assert.Equal("HYC00", result.Response.Operation.SqlState);
        Assert.False(string.IsNullOrEmpty(result.Response.Operation.ErrorMessage));
    }

    [Fact]
    public void DispatchesGetTypeInfoAsUnsupportedWithoutClosing()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 24,
            GetTypeInfo = new GetTypeInfoRequest
            {
                ConnectionId = connectionId,
                StatementId = 1,
                DataType = 0,
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.Equal(Response.BodyOneofCase.Operation, result.Response.BodyCase);
        Assert.False(result.Response.Operation.Success);
        Assert.Equal("HYC00", result.Response.Operation.SqlState);
    }

    [Fact]
    public void DispatchesBulkAsUnsupportedWithoutClosing()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        var request = new Request
        {
            ProtocolVersion = 1,
            RequestId = 25,
            Bulk = new BulkRequest
            {
                ConnectionId = connectionId,
                StatementId = 1,
                Operation = BulkOperation.Add,
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.Equal(Response.BodyOneofCase.Operation, result.Response.BodyCase);
        Assert.False(result.Response.Operation.Success);
        Assert.Equal("HYC00", result.Response.Operation.SqlState);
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
            CsvBackend.CustomerTypesSql).Success);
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
        Assert.False(result.Response.Operation.Success);
        Assert.Equal("HYC00", result.Response.Operation.SqlState);
        Assert.False(string.IsNullOrEmpty(result.Response.Operation.ErrorMessage));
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
                Query = CsvBackend.CustomerTypesSql,
            },
        };

        RoutingResult result = RequestRouter.Route(request, backend);

        Assert.False(result.Close);
        Assert.True(result.Response.Operation.Success);
        Assert.Equal(7, result.Response.Operation.Result.Columns.Count);
        Assert.Null(result.Response.Operation.Page);

        // The lifecycle's marker-only text prepares without metadata.
        var lifecycle = new Request
        {
            ProtocolVersion = 1,
            RequestId = 11,
            Prepare = new PrepareRequest
            {
                ConnectionId = connectionId,
                StatementId = 2,
                Query = "select customer_id from customers where customer_id = ?",
            },
        };
        RoutingResult lifecycleResult = RequestRouter.Route(lifecycle, backend);
        Assert.True(lifecycleResult.Response.Operation.Success);
        Assert.Null(lifecycleResult.Response.Operation.Result);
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

    [Fact]
    public void DispatchesEveryProtocolV1Body()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        Assert.True(backend.Prepare(
            connectionId,
            12,
            "select customer_id from customers where customer_id = ?").Success);

        var cases = new (string Name, Request Request, Response.BodyOneofCase Body, bool Close)[]
        {
            ("hello", new Request { Hello = new HelloRequest() },
                Response.BodyOneofCase.Hello, false),
            ("alloc_env", new Request { AllocEnv = new AllocEnvRequest() },
                Response.BodyOneofCase.Operation, false),
            ("set_env_attr", new Request
                {
                    SetEnvAttr = new SetEnvAttrRequest { Attribute = 200, Value = 3 },
                }, Response.BodyOneofCase.Operation, false),
            ("alloc_connect", new Request { AllocConnect = new AllocConnectRequest() },
                Response.BodyOneofCase.Operation, false),
            ("connect", new Request
                {
                    Connect = new ConnectRequest
                    {
                        ConnectionId = connectionId,
                        ConnectionString = "DSN=mock",
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("auth_config", new Request { AuthConfig = new AuthConfigRequest() },
                Response.BodyOneofCase.AuthConfig, false),
            ("refresh_auth", new Request
                {
                    RefreshAuth = new RefreshAuthRequest
                    {
                        ConnectionId = connectionId,
                        Auth = new OAuth2Auth
                        {
                            AccessToken = "refreshed",
                            TokenType = "Bearer",
                        },
                    },
                }, Response.BodyOneofCase.RefreshAuth, false),
            ("get_info", new Request
                {
                    GetInfo = new GetInfoRequest
                    {
                        ConnectionId = connectionId,
                        InfoType = 17,
                    },
                }, Response.BodyOneofCase.GetInfo, false),
            ("get_type_info", new Request
                {
                    GetTypeInfo = new GetTypeInfoRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 14,
                        DataType = 0,
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("bulk", new Request
                {
                    Bulk = new BulkRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 14,
                        Operation = BulkOperation.Add,
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("get_tables", new Request
                {
                    GetTables = new GetTablesRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 2,
                        Table = "c%",
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("get_columns", new Request
                {
                    GetColumns = new GetColumnsRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 3,
                        Table = "customers",
                        Column = "%e%",
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("get_primary_keys", new Request
                {
                    GetPrimaryKeys = new GetPrimaryKeysRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 4,
                        Table = "customers",
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("get_foreign_keys", new Request
                {
                    GetForeignKeys = new GetForeignKeysRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 5,
                        FkTable = "orders",
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("get_statistics", new Request
                {
                    GetStatistics = new GetStatisticsRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 6,
                        Table = "customers",
                        Unique = 1,
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("get_special_columns", new Request
                {
                    GetSpecialColumns = new GetSpecialColumnsRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 7,
                        Table = "customers",
                        IdentifierType = 1,
                        Scope = 0,
                        Nullable = 1,
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("get_procedures", new Request
                {
                    GetProcedures = new GetProceduresRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 8,
                        Proc = "%",
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("get_procedure_columns", new Request
                {
                    GetProcedureColumns = new GetProcedureColumnsRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 9,
                        Proc = "%",
                        Column = "%",
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("get_table_privileges", new Request
                {
                    GetTablePrivileges = new GetTablePrivilegesRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 10,
                        Table = "customers",
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("get_column_privileges", new Request
                {
                    GetColumnPrivileges = new GetColumnPrivilegesRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 11,
                        Table = "customers",
                        Column = "%",
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("prepare", new Request
                {
                    Prepare = new PrepareRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 12,
                        Query = "select customer_id from customers where customer_id = ?",
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("execute", new Request
                {
                    Execute = new ExecuteRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 12,
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("exec_direct", new Request
                {
                    ExecDirect = new ExecDirectRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 13,
                        Query = CsvBackend.CustomerTypesSql,
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("fetch", new Request
                {
                    Fetch = new FetchRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 13,
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("free_stmt", new Request
                {
                    FreeStmt = new FreeStmtRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 13,
                    },
                }, Response.BodyOneofCase.Operation, false),
            ("describe_param", new Request
                {
                    DescribeParam = new DescribeParamRequest
                    {
                        ConnectionId = connectionId,
                        StatementId = 12,
                        ParameterNumber = 1,
                    },
                }, Response.BodyOneofCase.DescribeParam, false),
            ("disconnect", new Request
                {
                    Disconnect = new DisconnectRequest { ConnectionId = connectionId },
                }, Response.BodyOneofCase.Operation, false),
            ("free_connect", new Request
                {
                    FreeConnect = new FreeConnectRequest { ConnectionId = connectionId },
                }, Response.BodyOneofCase.Operation, false),
            ("free_env", new Request { FreeEnv = new FreeEnvRequest() },
                Response.BodyOneofCase.Operation, true),
            ("cancel", new Request
                {
                    Cancel = new CancelRequest { TargetRequestId = 999 },
                }, Response.BodyOneofCase.Cancel, false),
        };

        ulong requestId = 1;
        foreach (var testCase in cases)
        {
            Request request = testCase.Request;
            request.ProtocolVersion = 1;
            request.RequestId = requestId;

            RoutingResult result;
            try
            {
                result = RequestRouter.Route(request, backend);
            }
            catch (Exception error)
            {
                Assert.Fail($"{testCase.Name} panicked: {error.Message}");
                return;
            }

            Assert.Equal(testCase.Body, result.Response.BodyCase);
            Assert.Equal(requestId, result.Response.RequestId);
            Assert.Equal(1u, result.Response.ProtocolVersion);
            Assert.Equal(testCase.Close, result.Close);
            Assert.False(
                result.Response.BodyCase == Response.BodyOneofCase.Operation
                    && result.Response.Operation.SqlState == "08001",
                $"{testCase.Name} returned the generic 08001 reply");
            requestId++;
        }

        // The router never sees a real cancel (the gRPC layer intercepts it),
        // so its cancel branch is the HYC00 refusal.
        Response cancel = RequestRouter.Route(
            new Request
            {
                ProtocolVersion = 1,
                RequestId = requestId,
                Cancel = new CancelRequest { TargetRequestId = 999 },
            },
            backend).Response;
        Assert.False(cancel.Cancel.Accepted);
        Assert.False(cancel.Cancel.Success);
        Assert.Equal("HYC00", cancel.Cancel.SqlState);

        RoutingResult empty = RequestRouter.Route(
            new Request { ProtocolVersion = 1, RequestId = requestId + 1 },
            backend);
        Assert.True(empty.Close);
        Assert.Equal(Response.BodyOneofCase.Operation, empty.Response.BodyCase);
        Assert.False(empty.Response.Operation.Success);
        Assert.Equal("08001", empty.Response.Operation.SqlState);

        RoutingResult wrongVersion = RequestRouter.Route(
            new Request
            {
                ProtocolVersion = 2,
                RequestId = requestId + 2,
                Hello = new HelloRequest(),
            },
            backend);
        Assert.True(wrongVersion.Close);
        Assert.Equal(Response.BodyOneofCase.Operation, wrongVersion.Response.BodyCase);
        Assert.False(wrongVersion.Response.Operation.Success);
        Assert.Equal("08001", wrongVersion.Response.Operation.SqlState);
    }

    private static (CsvBackend Backend, ulong ConnectionId) ConnectedRouter()
    {
        CsvBackend backend = FixtureData.Backend();
        ulong connectionId = backend.AllocConnect().ConnectionId;
        Assert.True(backend.Connect(connectionId, "DSN=mock").Success);
        return (backend, connectionId);
    }

    private static OperationResponse RouteOperation(Request request, CsvBackend backend)
    {
        RoutingResult result = RequestRouter.Route(request, backend);
        Assert.False(result.Close);
        Assert.Equal(Response.BodyOneofCase.Operation, result.Response.BodyCase);
        return result.Response.Operation;
    }

    private static OperationResponse ExecDirect(
        CsvBackend backend,
        ulong connectionId,
        string query,
        uint maxRows,
        uint maxBytes,
        bool staticCursor = false)
    {
        return RouteOperation(
            new Request
            {
                ProtocolVersion = 1,
                RequestId = 1,
                ExecDirect = new ExecDirectRequest
                {
                    ConnectionId = connectionId,
                    StatementId = 1,
                    Query = query,
                    MaxRows = maxRows,
                    MaxBytes = maxBytes,
                    StaticCursor = staticCursor,
                },
            },
            backend);
    }

    private static OperationResponse Fetch(
        CsvBackend backend,
        ulong connectionId,
        uint maxRows,
        uint maxBytes,
        ulong startRow = 0,
        ulong bookmark = 0,
        long bookmarkOffset = 0)
    {
        return RouteOperation(
            new Request
            {
                ProtocolVersion = 1,
                RequestId = 2,
                Fetch = new FetchRequest
                {
                    ConnectionId = connectionId,
                    StatementId = 1,
                    MaxRows = maxRows,
                    MaxBytes = maxBytes,
                    StartRow = startRow,
                    Bookmark = bookmark,
                    BookmarkOffset = bookmarkOffset,
                },
            },
            backend);
    }

    private static Page PageWithRows(Page framing, params Row[] rows)
    {
        var page = new Page
        {
            HasMore = framing.HasMore,
            FirstRow = framing.FirstRow,
            RowCount = framing.RowCount,
        };
        foreach (Row row in rows)
        {
            page.Rows.Add(row);
        }
        return page;
    }

    private static List<Row> CollectRemainingRows(
        CsvBackend backend,
        ulong connectionId,
        OperationResponse first)
    {
        var rows = new List<Row>(first.Page.Rows);
        bool hasMore = first.Page.HasMore;
        int pages = 0;
        while (hasMore)
        {
            OperationResponse next = Fetch(backend, connectionId, 0, 0);
            Assert.True(next.Success, next.ErrorMessage);
            rows.AddRange(next.Page.Rows);
            hasMore = next.Page.HasMore;
            pages++;
            Assert.True(pages < 100, "fetch loop did not terminate");
        }
        return rows;
    }

    [Fact]
    public void ExecDirectRespectsMaxBytesAndPageRows()
    {
        (CsvBackend backend, ulong connectionId) = ConnectedRouter();

        OperationResponse baseline = ExecDirect(
            backend, connectionId, CsvBackend.CustomerTypesSql, 0, 0);
        Assert.True(baseline.Success, baseline.ErrorMessage);
        Assert.Equal(2, baseline.Page.Rows.Count);
        Assert.True(baseline.Page.HasMore);

        int oneRowLength = PageWithRows(baseline.Page, baseline.Page.Rows[0]).CalculateSize();
        int fullPageLength = PageWithRows(
            baseline.Page, baseline.Page.Rows[0], baseline.Page.Rows[1]).CalculateSize();
        Assert.True(oneRowLength > 1);
        Assert.True(fullPageLength > oneRowLength);
        Assert.Equal(baseline.Page.CalculateSize(), fullPageLength);

        OperationResponse bounded = ExecDirect(
            backend, connectionId, CsvBackend.CustomerTypesSql, 0, (uint)oneRowLength);
        Assert.True(bounded.Success, bounded.ErrorMessage);
        Assert.Single(bounded.Page.Rows);
        Assert.True(bounded.Page.HasMore);
        Assert.True(bounded.Page.CalculateSize() <= oneRowLength);

        OperationResponse atLeastOne = ExecDirect(
            backend, connectionId, CsvBackend.CustomerTypesSql, 0, (uint)(oneRowLength - 1));
        Assert.True(atLeastOne.Success, atLeastOne.ErrorMessage);
        Assert.Single(atLeastOne.Page.Rows);
        Assert.True(atLeastOne.Page.HasMore);

        OperationResponse exact = ExecDirect(
            backend, connectionId, CsvBackend.CustomerTypesSql, 0, (uint)fullPageLength);
        Assert.True(exact.Success, exact.ErrorMessage);
        Assert.Equal(2, exact.Page.Rows.Count);
        Assert.True(exact.Page.HasMore);
    }

    [Fact]
    public void ExecDirectMaxBytesSplitsPagesWithoutLoss()
    {
        (CsvBackend baselineBackend, ulong baselineConnection) = ConnectedRouter();
        OperationResponse baselineFirst = ExecDirect(
            baselineBackend, baselineConnection, CsvBackend.CustomerTypesSql, 0, 0);
        Assert.True(baselineFirst.Success, baselineFirst.ErrorMessage);
        List<Row> fullRows = CollectRemainingRows(
            baselineBackend, baselineConnection, baselineFirst);
        Assert.Equal(6, fullRows.Count);

        int oneRowLength = PageWithRows(
            baselineFirst.Page, baselineFirst.Page.Rows[0]).CalculateSize();
        Assert.True(baselineFirst.Page.CalculateSize() > oneRowLength);

        (CsvBackend splitBackend, ulong splitConnection) = ConnectedRouter();
        OperationResponse split = ExecDirect(
            splitBackend, splitConnection, CsvBackend.CustomerTypesSql, 0, (uint)oneRowLength);
        Assert.True(split.Success, split.ErrorMessage);
        Assert.Single(split.Page.Rows);
        Assert.True(split.Page.HasMore);
        Assert.True(split.Page.CalculateSize() <= oneRowLength);

        List<Row> collected = CollectRemainingRows(splitBackend, splitConnection, split);
        Assert.Equal(fullRows.Count, collected.Count);
        for (int index = 0; index < fullRows.Count; index++)
        {
            Assert.Equal(fullRows[index], collected[index]);
        }
    }

    [Fact]
    public void FetchRespectsMaxBytesAndContinuation()
    {
        (CsvBackend baselineBackend, ulong baselineConnection) = ConnectedRouter();
        OperationResponse baselineFirst = ExecDirect(
            baselineBackend, baselineConnection, CsvBackend.CustomerTypesSql, 0, 0);
        Assert.True(baselineFirst.Success, baselineFirst.ErrorMessage);
        List<Row> fullRows = CollectRemainingRows(
            baselineBackend, baselineConnection, baselineFirst);
        Assert.Equal(6, fullRows.Count);

        (CsvBackend probeBackend, ulong probeConnection) = ConnectedRouter();
        OperationResponse execOne = ExecDirect(
            probeBackend, probeConnection, CsvBackend.CustomerTypesSql, 1, 0);
        Assert.True(execOne.Success, execOne.ErrorMessage);
        Assert.Single(execOne.Page.Rows);
        OperationResponse fetchBaseline = Fetch(probeBackend, probeConnection, 0, 0);
        Assert.True(fetchBaseline.Success, fetchBaseline.ErrorMessage);
        Assert.Equal(2, fetchBaseline.Page.Rows.Count);
        Assert.True(fetchBaseline.Page.HasMore);

        int oneRowLength = PageWithRows(
            fetchBaseline.Page, fetchBaseline.Page.Rows[0]).CalculateSize();
        int twoRowLength = PageWithRows(
            fetchBaseline.Page,
            fetchBaseline.Page.Rows[0],
            fetchBaseline.Page.Rows[1]).CalculateSize();
        Assert.True(twoRowLength > oneRowLength);

        (CsvBackend boundedBackend, ulong boundedConnection) = ConnectedRouter();
        Assert.True(ExecDirect(
            boundedBackend, boundedConnection, CsvBackend.CustomerTypesSql, 1, 0).Success);
        OperationResponse bounded = Fetch(
            boundedBackend, boundedConnection, 0, (uint)oneRowLength);
        Assert.True(bounded.Success, bounded.ErrorMessage);
        Assert.Single(bounded.Page.Rows);
        Assert.True(bounded.Page.HasMore);
        Assert.True(bounded.Page.CalculateSize() <= oneRowLength);

        (CsvBackend underBackend, ulong underConnection) = ConnectedRouter();
        Assert.True(ExecDirect(
            underBackend, underConnection, CsvBackend.CustomerTypesSql, 1, 0).Success);
        OperationResponse atLeastOne = Fetch(
            underBackend, underConnection, 0, (uint)(oneRowLength - 1));
        Assert.True(atLeastOne.Success, atLeastOne.ErrorMessage);
        Assert.Single(atLeastOne.Page.Rows);
        Assert.True(atLeastOne.Page.HasMore);

        (CsvBackend continuationBackend, ulong continuationConnection) = ConnectedRouter();
        OperationResponse exec = ExecDirect(
            continuationBackend, continuationConnection, CsvBackend.CustomerTypesSql, 1, 0);
        Assert.True(exec.Success, exec.ErrorMessage);
        OperationResponse split = Fetch(
            continuationBackend, continuationConnection, 0, (uint)oneRowLength);
        Assert.True(split.Success, split.ErrorMessage);
        Assert.Single(split.Page.Rows);
        var collected = new List<Row>(exec.Page.Rows);
        collected.AddRange(CollectRemainingRows(
            continuationBackend, continuationConnection, split));
        Assert.Equal(fullRows.Count, collected.Count);
        for (int index = 0; index < fullRows.Count; index++)
        {
            Assert.Equal(fullRows[index], collected[index]);
        }
    }

    [Fact]
    public void StaticCursorAndBookmarkFetchRespectMaxBytes()
    {
        (CsvBackend backend, ulong connectionId) = ConnectedRouter();

        OperationResponse baseline = ExecDirect(
            backend, connectionId, CsvBackend.CustomerTypesSql, 0, 0, staticCursor: true);
        Assert.True(baseline.Success, baseline.ErrorMessage);
        Assert.Equal(2, baseline.Page.Rows.Count);
        Assert.True(baseline.Page.HasMore);
        Assert.Equal(1UL, baseline.Page.FirstRow);
        Assert.Equal(6UL, baseline.Page.RowCount);

        int oneRowLength = PageWithRows(baseline.Page, baseline.Page.Rows[0]).CalculateSize();
        OperationResponse bounded = ExecDirect(
            backend,
            connectionId,
            CsvBackend.CustomerTypesSql,
            0,
            (uint)oneRowLength,
            staticCursor: true);
        Assert.True(bounded.Success, bounded.ErrorMessage);
        Assert.Single(bounded.Page.Rows);
        Assert.True(bounded.Page.HasMore);
        Assert.Equal(1UL, bounded.Page.FirstRow);
        Assert.Equal(6UL, bounded.Page.RowCount);
        Assert.True(bounded.Page.CalculateSize() <= oneRowLength);

        OperationResponse probe = ExecDirect(
            backend, connectionId, CsvBackend.CustomerTypesSql, 0, 0, staticCursor: true);
        Assert.True(probe.Success, probe.ErrorMessage);
        OperationResponse bookmarkBaseline = Fetch(
            backend, connectionId, 0, 0, bookmark: 1);
        Assert.True(bookmarkBaseline.Success, bookmarkBaseline.ErrorMessage);
        Assert.Equal(2, bookmarkBaseline.Page.Rows.Count);
        Assert.True(bookmarkBaseline.Page.HasMore);
        int bookmarkOneRowLength = PageWithRows(
            bookmarkBaseline.Page, bookmarkBaseline.Page.Rows[0]).CalculateSize();

        Assert.True(ExecDirect(
            backend, connectionId, CsvBackend.CustomerTypesSql, 0, 0, staticCursor: true).Success);
        OperationResponse bookmarkBounded = Fetch(
            backend, connectionId, 0, (uint)bookmarkOneRowLength, bookmark: 1);
        Assert.True(bookmarkBounded.Success, bookmarkBounded.ErrorMessage);
        Assert.Single(bookmarkBounded.Page.Rows);
        Assert.True(bookmarkBounded.Page.HasMore);
        Assert.True(bookmarkBounded.Page.CalculateSize() <= bookmarkOneRowLength);
    }

    [Fact]
    public void ExecDirectLongVarcharLargerThanMaxBytesReturnsOneRow()
    {
        (CsvBackend backend, ulong connectionId) = ConnectedRouter();
        OperationResponse reply = ExecDirect(
            backend, connectionId, CsvBackend.LongVarchar20KbSql, 0, 16);
        Assert.True(reply.Success, reply.ErrorMessage);
        Assert.Single(reply.Page.Rows);
        Assert.False(reply.Page.HasMore);
        Assert.True(reply.Page.CalculateSize() > 16);
        Assert.Equal(20000, reply.Page.Rows[0].Cells[0].Value.Text.Length);
    }
}
