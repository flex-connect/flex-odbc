using System;
using System.Collections.Generic;
using System.Linq;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Data;
using FlexOdbc.Sidecar.CSharp.Model;
using FlexOdbc.Sidecar.CSharp.View;

namespace FlexOdbc.Sidecar.CSharp.Backend;

/// <summary>
/// The reduced CSV starter: the <c>customer_types</c> and
/// <c>longvarchar_20kb</c> fixture queries and <c>HYC00</c> for every other
/// data operation (ADR 0015 decision 6). It never answers
/// <c>IM001</c>, the Driver Manager's classification, because this sample has
/// no Driver Manager in front of it.
/// </summary>
public sealed class CsvBackend : ISidecarBackend
{
    /// <summary>The all-types fixture query the starter implements.</summary>
    public const string CustomerTypesSql =
        "select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id";

    /// <summary>The 20 KB LONGVARCHAR fixture query, folded by QueryNormalizer.</summary>
    public const string LongVarchar20KbSql = "select long_text from longvarchar_fixture";

    /// <summary>The diagnostic every unimplemented data operation carries.</summary>
    private const string StarterGap =
        "the C# starter sample implements only the customer_types and longvarchar_20kb queries";

    public bool SupportsStaticCursor => true;

    public bool SupportsSetPos => true;

    public bool SupportsBookmarks => true;

    public int ConnectedCount => connections.Values.Count(connected => connected);

    // The cancellation check for the operation currently in flight. The router
    // installs one per call; the default is never cancelled.
    private ICancelToken cancel = NeverCancelToken.Instance;
    private readonly SampleData data;
    private readonly Dictionary<ulong, bool> connections = new();
    private readonly Dictionary<(ulong Connection, ulong Statement), RowCursor> cursors = new();
    // The `?` marker count recorded by prepare for each statement.
    private readonly Dictionary<(ulong Connection, ulong Statement), int> preparedMarkers = new();
    // The access token held per open connection after a refresh.
    private readonly Dictionary<ulong, HeldToken> tokens = new();
    // The allow_ui value acknowledged from each connection's integrated marker.
    private readonly Dictionary<ulong, bool> integratedAllowUi = new();

    // The source kind ("store" or "file") acknowledged from each connection's
    // certificate marker. No real store, file, or TLS certificate is loaded.
    private readonly Dictionary<ulong, string> certificateSource = new();
    private ulong nextConnectionId = 1;

    private CsvBackend(SampleData data)
    {
        this.data = data;
    }

    /// <summary>Load from <c>FLEX_ODBC_SAMPLE_DATA</c> at startup.</summary>
    public static CsvBackend LoadFromEnvironment()
    {
        return new CsvBackend(CsvDataSource.LoadFromEnvironment());
    }

    /// <summary>Load from an explicit directory (also used by unit tests).</summary>
    public static CsvBackend Load(string directory)
    {
        return new CsvBackend(CsvDataSource.Load(directory));
    }

    /// <summary>Build a backend over an in-memory data set (unit tests).</summary>
    internal static CsvBackend FromSample(SampleData data)
    {
        return new CsvBackend(data);
    }

    /// <summary>Install the cancellation check for the current call.</summary>
    public void SetCancel(ICancelToken token)
    {
        cancel = token;
    }

    private bool IsConnected(ulong connectionId)
    {
        return connections.TryGetValue(connectionId, out bool connected) && connected;
    }

    /// <summary>An unimplemented data operation: <c>HYC00</c> with a diagnostic.</summary>
    private static OperationResponse StarterGapFor(string feature)
    {
        return ResponseFactory.Failure("HYC00", $"{StarterGap}: {feature}");
    }

    /// <summary>Whether the text names the all-types fixture query.</summary>
    private static bool IsCustomerTypes(string query)
    {
        return QueryNormalizer.Normalize(query) == CustomerTypesSql;
    }

    /// <summary>Whether the text names the 20 KB LONGVARCHAR fixture query.</summary>
    private static bool IsLongVarchar20Kb(string query)
    {
        return QueryNormalizer.Normalize(query) == LongVarchar20KbSql;
    }

    /// <summary>Remove and release one statement's cursor.</summary>
    private void RemoveCursor((ulong Connection, ulong Statement) key)
    {
        if (cursors.Remove(key, out RowCursor? cursor))
        {
            cursor.Release();
        }
    }

    /// <summary>Release every cursor and clear the cursor map.</summary>
    private void ClearCursors()
    {
        foreach (RowCursor cursor in cursors.Values)
        {
            cursor.Release();
        }
        cursors.Clear();
    }

    /// <summary>Replace one statement's cursor, releasing the previous one.</summary>
    private void PutCursor((ulong Connection, ulong Statement) key, RowCursor cursor)
    {
        RemoveCursor(key);
        cursors[key] = cursor;
    }

    public OperationResponse AllocEnv()
    {
        return ResponseFactory.Success();
    }

    public OperationResponse FreeEnv()
    {
        connections.Clear();
        ClearCursors();
        preparedMarkers.Clear();
        integratedAllowUi.Clear();
        certificateSource.Clear();
        RefreshAuthRules.ClearAll(tokens);
        return ResponseFactory.Success();
    }

    public OperationResponse SetEnvAttr(int attribute, long value)
    {
        if (attribute != 200)
        {
            return ResponseFactory.Failure("HY092", "unsupported environment attribute");
        }
        if (value != 2 && value != 3)
        {
            return ResponseFactory.Failure("HY024", "invalid SQL_ATTR_ODBC_VERSION value");
        }
        return ResponseFactory.Success();
    }

    public OperationResponse AllocConnect()
    {
        ulong connectionId = nextConnectionId++;
        connections[connectionId] = false;
        return ResponseFactory.Success(connectionId);
    }

    public OperationResponse Connect(
        ulong connectionId,
        string connectionString,
        AuthMaterial? auth = null)
    {
        if (!connections.ContainsKey(connectionId))
        {
            return ResponseFactory.Failure("HY000", "unknown connection id");
        }
        if (auth is not null)
        {
            string? error = ValidateMaterial(auth);
            if (error is not null)
            {
                return ResponseFactory.Failure("HY000", error);
            }
            if (auth.KindCase != AuthMaterial.KindOneofCase.Anonymous
                && auth.KindCase != AuthMaterial.KindOneofCase.Basic
                && auth.KindCase != AuthMaterial.KindOneofCase.Integrated
                && auth.KindCase != AuthMaterial.KindOneofCase.Certificate)
            {
                return ResponseFactory.Failure(
                    "28000",
                    "the sample accepts only anonymous, Basic, integrated, or certificate authentication");
            }
            if (auth.KindCase == AuthMaterial.KindOneofCase.Integrated)
            {
                // Recorded only: the CSV backend never prompts or runs SSPI.
                integratedAllowUi[connectionId] = auth.Integrated.AllowUi;
            }
            if (auth.KindCase == AuthMaterial.KindOneofCase.Certificate)
            {
                // Recorded only: the CSV backend loads no real certificate.
                certificateSource[connectionId] =
                    auth.Certificate.SourceCase == CertificateAuth.SourceOneofCase.Store
                        ? "store"
                        : "file";
            }
            connections[connectionId] = true;
            return ResponseFactory.Success(connectionId);
        }
        if (string.IsNullOrWhiteSpace(connectionString))
        {
            return ResponseFactory.Failure("08001", "the connection string is empty");
        }
        if (connectionString.Contains("FAIL"))
        {
            return ResponseFactory.Failure(
                "28000",
                "the CSV backend rejects connection strings containing FAIL");
        }
        connections[connectionId] = true;
        return ResponseFactory.Success(connectionId);
    }

    /// <summary>Validate a received material exactly as the wire-shape rules do.</summary>
    private static string? ValidateMaterial(AuthMaterial material)
    {
        switch (material.KindCase)
        {
            case AuthMaterial.KindOneofCase.None:
                return "auth material carries no kind";
            case AuthMaterial.KindOneofCase.Anonymous:
                return null;
            case AuthMaterial.KindOneofCase.Basic:
                return material.Basic.User.Length == 0 ? "Basic.user is empty" : null;
            case AuthMaterial.KindOneofCase.UidOnly:
                return material.UidOnly.User.Length == 0 ? "UidOnly.user is empty" : null;
            case AuthMaterial.KindOneofCase.Bearer:
                return material.Bearer.Token.Length == 0 ? "Bearer.token is empty" : null;
            case AuthMaterial.KindOneofCase.ApiKey:
                return material.ApiKey.Value.Length == 0 ? "ApiKey.value is empty" : null;
            case AuthMaterial.KindOneofCase.Integrated:
                // The marker is acknowledged, not authenticated: no SSPI.
                return null;
            case AuthMaterial.KindOneofCase.Certificate:
                // The marker is routed only: no real store or file is opened.
                return material.Certificate.SourceCase switch
                {
                    CertificateAuth.SourceOneofCase.Store
                        when material.Certificate.Store.Store
                            is CertificateStore.Unspecified
                            or CertificateStore.CurrentUser
                            or CertificateStore.LocalMachine => null,
                    CertificateAuth.SourceOneofCase.Store =>
                        "StoreCertificate.store is not a known value",
                    CertificateAuth.SourceOneofCase.File
                        when material.Certificate.File.CertificateFile.Length > 0 => null,
                    CertificateAuth.SourceOneofCase.File =>
                        "FileCertificate.certificate_file is empty",
                    _ => "CertificateAuth carries no source",
                };
            case AuthMaterial.KindOneofCase.Oauth2:
                if (material.Oauth2.AccessToken.Length == 0)
                {
                    return "OAuth2.access_token is empty";
                }
                if (material.Oauth2.TokenType.Length == 0)
                {
                    return "OAuth2.token_type is empty";
                }
                if (!string.Equals(
                    material.Oauth2.TokenType,
                    "Bearer",
                    System.StringComparison.OrdinalIgnoreCase))
                {
                    return "OAuth2.token_type is not Bearer";
                }
                return null;
            default:
                return "auth material carries an unknown kind";
        }
    }

    public OperationResponse Disconnect(ulong connectionId)
    {
        if (connections.TryGetValue(connectionId, out bool connected) && connected)
        {
            connections[connectionId] = false;
            DropConnectionState(connectionId);
            return ResponseFactory.Success(connectionId);
        }
        return ResponseFactory.Failure("08003", "connection not open");
    }

    public OperationResponse FreeConnect(ulong connectionId)
    {
        connections.Remove(connectionId);
        DropConnectionState(connectionId);
        return ResponseFactory.Success(connectionId);
    }

    public RefreshAuthResponse RefreshAuth(ulong connectionId, OAuth2Auth? auth)
    {
        bool connected = IsConnected(connectionId);
        return RefreshAuthRules.Apply(connected, connectionId, auth, tokens);
    }

    /// <summary>Drop every per-connection cursor, marker, token, and marker flag.</summary>
    private void DropConnectionState(ulong connectionId)
    {
        foreach (var key in cursors.Keys
                     .Where(key => key.Connection == connectionId)
                     .ToList())
        {
            RemoveCursor(key);
        }
        foreach (var key in preparedMarkers.Keys
                     .Where(key => key.Connection == connectionId)
                     .ToList())
        {
            preparedMarkers.Remove(key);
        }
        if (tokens.Remove(connectionId, out HeldToken? token))
        {
            token.Clear();
        }
        integratedAllowUi.Remove(connectionId);
        certificateSource.Remove(connectionId);
    }

    /// <summary>The held token for a connection; used by tests.</summary>
    internal HeldToken? HeldTokenForTest(ulong connectionId)
    {
        return tokens.TryGetValue(connectionId, out HeldToken? token) ? token : null;
    }

    /// <summary>The recorded integrated allow_ui value; used by tests.</summary>
    internal bool? IntegratedAllowUiForTest(ulong connectionId)
    {
        return integratedAllowUi.TryGetValue(connectionId, out bool allowUi)
            ? allowUi
            : null;
    }

    /// <summary>The recorded certificate source kind; used by tests.</summary>
    internal string? CertificateSourceForTest(ulong connectionId)
    {
        return certificateSource.TryGetValue(connectionId, out string? source)
            ? source
            : null;
    }

    public OperationResponse FreeCursor(ulong connectionId, ulong statementId)
    {
        // A cursor close discards the cursor but keeps the prepared markers;
        // the host's close path sends it.
        RemoveCursor((connectionId, statementId));
        return ResponseFactory.Success(connectionId);
    }

    public OperationResponse FreeStmt(ulong connectionId, ulong statementId)
    {
        RemoveCursor((connectionId, statementId));
        preparedMarkers.Remove((connectionId, statementId));
        return ResponseFactory.Success(connectionId);
    }

    public AttributeResponse SetAttribute(
        ulong connectionId,
        ulong statementId,
        int attribute,
        ulong? integer)
    {
        return ForwardedAttributeFailure(connectionId);
    }

    public AttributeResponse GetAttribute(
        ulong connectionId,
        ulong statementId,
        int attribute)
    {
        return ForwardedAttributeFailure(connectionId);
    }

    public AttributeResponse SetConnectionAttribute(
        ulong connectionId,
        int attribute,
        ulong? integer,
        string? text)
    {
        return ForwardedAttributeFailure(connectionId);
    }

    public AttributeResponse GetConnectionAttribute(ulong connectionId, int attribute)
    {
        return ForwardedAttributeFailure(connectionId);
    }

    /// <summary>The forwarded attribute handlers share one connection gate and one gap.</summary>
    private AttributeResponse ForwardedAttributeFailure(ulong connectionId)
    {
        if (!IsConnected(connectionId))
        {
            return ResponseFactory.AttributeFailure("08003", "connection not open");
        }
        return ResponseFactory.AttributeFailure("HYC00", StarterGap);
    }

    public OperationResponse Prepare(ulong connectionId, ulong statementId, string query)
    {
        if (!IsConnected(connectionId))
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // Preparation succeeds for any text; the lifecycle tier probes it and
        // describe_param reports the recorded markers. A new statement
        // operation replaces the statement's cursor.
        RemoveCursor((connectionId, statementId));
        preparedMarkers[(connectionId, statementId)] = MarkerScan.Positions(query).Count;
        if (IsCustomerTypes(query))
        {
            return ResponseFactory.SuccessWithResult(
                connectionId,
                ResultProjection.ToResult(QueryCatalog.CustomerTypes));
        }
        if (IsLongVarchar20Kb(query))
        {
            return ResponseFactory.SuccessWithResult(
                connectionId,
                ResultProjection.ToResult(QueryCatalog.LongVarchar20Kb));
        }
        return ResponseFactory.Success(connectionId);
    }

    public DescribeParamResponse DescribeParam(
        ulong connectionId,
        ulong statementId,
        uint parameterNumber)
    {
        if (!IsConnected(connectionId))
        {
            return ResponseFactory.DescribeParamFailure("08003", "connection not open");
        }
        if (!preparedMarkers.TryGetValue((connectionId, statementId), out int markers))
        {
            return ResponseFactory.DescribeParamFailure(
                "HY010",
                "statement is not prepared");
        }
        if (parameterNumber == 0 || parameterNumber > (uint)markers)
        {
            return ResponseFactory.DescribeParamFailure("07009", "invalid parameter number");
        }
        // The fixture database has no parameter metadata, so report the same
        // deterministic shape as the mock: VARCHAR(10 * n), nullable.
        return ResponseFactory.DescribeParamMetadata(12, 10UL * parameterNumber, 0, 1);
    }

    public OperationResponse ExecDirect(
        ulong connectionId,
        ulong statementId,
        string query,
        uint maxRows,
        IReadOnlyList<Parameter>? parameters = null,
        bool staticCursor = false,
        ulong rowLimit = 0,
        uint maxBytes = 0)
    {
        if (!IsConnected(connectionId))
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // A new execution replaces the statement's cursor, including when the
        // text is not one of the implemented queries.
        RemoveCursor((connectionId, statementId));
        ResultSchema schema;
        IPageProvider provider;
        if (IsCustomerTypes(query))
        {
            schema = QueryCatalog.CustomerTypes;
            provider = new CustomerTypesPageProvider(data);
        }
        else if (IsLongVarchar20Kb(query))
        {
            schema = QueryCatalog.LongVarchar20Kb;
            provider = new LongVarchar20KbPageProvider();
        }
        else
        {
            return StarterGapFor("this statement");
        }
        // Build the page before committing the cursor, so a cancel leaves the
        // prior state untouched.
        var cursor = new RowCursor(provider);
        if (staticCursor)
        {
            cursor.Truncate(rowLimit);
        }
        ulong total = (ulong)cursor.RowCount;
        DataPage? page = staticCursor
            ? cursor.TryTakeStaticPage(
                maxRows,
                0,
                total,
                cancel,
                maxBytes,
                ResultProjection.RowLength)
            : cursor.TryTakePage(
                maxRows,
                cancel,
                maxBytes,
                ResultProjection.RowLength);
        if (page is null)
        {
            cursor.Release();
            return ResponseFactory.Cancelled();
        }
        PutCursor((connectionId, statementId), cursor);
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(schema),
            ResultProjection.ToPage(page));
    }

    public OperationResponse Execute(
        ulong connectionId,
        ulong statementId,
        uint maxRows,
        IReadOnlyList<Parameter>? parameters = null,
        bool staticCursor = false,
        ulong rowLimit = 0)
    {
        if (!IsConnected(connectionId))
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // The reduced starter never executes prepared text; the lifecycle never
        // probes execute.
        return StarterGapFor("SQLExecute");
    }

    public OperationResponse Fetch(
        ulong connectionId,
        ulong statementId,
        uint maxRows,
        ulong startRow = 0,
        ulong bookmark = 0,
        long bookmarkOffset = 0,
        uint maxBytes = 0)
    {
        if (!IsConnected(connectionId))
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        if (!cursors.TryGetValue((connectionId, statementId), out RowCursor? cursor))
        {
            return StarterGapFor("SQLFetch without an open cursor");
        }
        ulong total = (ulong)cursor.RowCount;
        if (bookmark != 0 && bookmark > total)
        {
            // The native error mirrors the SQLSTATE's numeric part, and the
            // record names the row the invalid bookmark targeted.
            return ResponseFactory.FailureWithRecord(
                "HY111", "invalid bookmark value", 111, (long)bookmark, 0, string.Empty);
        }
        DataPage? page;
        if (bookmark != 0)
        {
            System.Int128 target = (System.Int128)bookmark + bookmarkOffset;
            if (target < 1)
            {
                page = new DataPage(Array.Empty<DataRow>(), false, 0, total);
            }
            else if (target > (System.Int128)total)
            {
                page = new DataPage(Array.Empty<DataRow>(), false, (ulong)target, total);
            }
            else
            {
                page = cursor.TryTakeStaticPage(
                    maxRows,
                    (ulong)target,
                    total,
                    cancel,
                    maxBytes,
                    ResultProjection.RowLength);
            }
        }
        else
        {
            page = startRow > 0 || cursor.IsStatic
                ? cursor.TryTakeStaticPage(
                    maxRows,
                    startRow,
                    total,
                    cancel,
                    maxBytes,
                    ResultProjection.RowLength)
                : cursor.TryTakePage(
                    maxRows,
                    cancel,
                    maxBytes,
                    ResultProjection.RowLength);
        }
        if (page is null)
        {
            return ResponseFactory.Cancelled();
        }
        return ResponseFactory.SuccessWithPage(
            connectionId,
            ResultProjection.ToPage(page));
    }

    public OperationResponse SetPos(
        ulong connectionId,
        ulong statementId,
        SetPosRequest request)
    {
        // SetPos is a forwarded data operation, not cleanup: the starter
        // declines it with HYC00 (ADR 0015 decision 6).
        return StarterGapFor("SQLSetPos");
    }

    public OperationResponse MoreResults(ulong connectionId, ulong statementId, uint maxRows)
    {
        if (!IsConnected(connectionId))
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        // No statement is a batch: an exhausted batch is SQL_NO_DATA and
        // releases the statement's cursor.
        RemoveCursor((connectionId, statementId));
        return ResponseFactory.NoData(connectionId);
    }

    public OperationResponse GetTables(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? table,
        string? tableType,
        uint maxRows)
    {
        return CatalogGap(connectionId, "SQLTables");
    }

    public OperationResponse GetColumns(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? table,
        string? column,
        uint maxRows)
    {
        return CatalogGap(connectionId, "SQLColumns");
    }

    public OperationResponse GetPrimaryKeys(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        uint maxRows)
    {
        return CatalogGap(connectionId, "SQLPrimaryKeys");
    }

    public OperationResponse GetStatistics(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        ushort unique,
        ushort reserved,
        uint maxRows)
    {
        return CatalogGap(connectionId, "SQLStatistics");
    }

    public OperationResponse GetSpecialColumns(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        ushort identifierType,
        ushort scope,
        ushort nullable,
        uint maxRows)
    {
        return CatalogGap(connectionId, "SQLSpecialColumns");
    }

    public OperationResponse GetProcedures(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? proc,
        uint maxRows)
    {
        return CatalogGap(connectionId, "SQLProcedures");
    }

    public OperationResponse GetProcedureColumns(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? proc,
        string? column,
        uint maxRows)
    {
        return CatalogGap(connectionId, "SQLProcedureColumns");
    }

    public OperationResponse GetTablePrivileges(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? table,
        uint maxRows)
    {
        return CatalogGap(connectionId, "SQLTablePrivileges");
    }

    public OperationResponse GetColumnPrivileges(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        string? column,
        uint maxRows)
    {
        return CatalogGap(connectionId, "SQLColumnPrivileges");
    }

    public OperationResponse GetForeignKeys(
        ulong connectionId,
        ulong statementId,
        string? pkCatalog,
        string? pkSchema,
        string? pkTable,
        string? fkCatalog,
        string? fkSchema,
        string? fkTable,
        uint maxRows)
    {
        return CatalogGap(connectionId, "SQLForeignKeys");
    }

    /// <summary>The catalog calls share one connection gate and one gap diagnostic.</summary>
    private OperationResponse CatalogGap(ulong connectionId, string feature)
    {
        if (!IsConnected(connectionId))
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        return StarterGapFor(feature);
    }

    public GetInfoResponse GetInfo(ulong connectionId, uint infoType)
    {
        if (!IsConnected(connectionId))
        {
            return ResponseFactory.InfoFailure("08003", "connection not open");
        }
        return infoType switch
        {
            17 => ResponseFactory.InfoText("flex-odbc CSV sample"),
            18 => ResponseFactory.InfoText("0.1.0"),
            _ => ResponseFactory.InfoFailure("HYC00", "unsupported information type"),
        };
    }
}
