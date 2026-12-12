using System;
using System.Collections.Generic;
using System.Linq;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Data;
using FlexOdbc.Sidecar.CSharp.Model;
using FlexOdbc.Sidecar.CSharp.View;

namespace FlexOdbc.Sidecar.CSharp.Backend;

/// <summary>A backend that answers the fixture queries from the source CSVs.</summary>
public sealed class CsvBackend : ISidecarBackend
{
    public bool SupportsStaticCursor => true;

    public bool SupportsSetPos => true;

    public bool SupportsBookmarks => true;

    // The cancellation check for the operation currently in flight. The router
    // installs one per call; the default is never cancelled.
    private ICancelToken cancel = NeverCancelToken.Instance;

    /// <summary>Install the cancellation check for the current call.</summary>
    public void SetCancel(ICancelToken token)
    {
        cancel = token;
    }

    private const int SqlAttrOdbcVersion = 200;

    // The forwarded statement attribute identifiers and discrete values the
    // sample policy recognizes (ADR 0012 decision 3).
    private const int SqlAttrNoscan = 2;
    private const int SqlAttrMaxLength = 3;
    private const int SqlAttrAsyncEnable = 4;
    private const int SqlAttrKeysetSize = 8;
    private const int SqlAttrSimulateCursor = 10;
    private const int SqlAttrUseBookmarks = 12;
    private const int SqlAttrEnableAutoIpd = 15;
    private const int SqlAttrFetchBookmarkPtr = 16;
    private const int SqlAttrParamBindOffsetPtr = 17;
    private const int SqlAttrParamBindType = 18;
    private const int SqlAttrParamOperationPtr = 19;
    private const int SqlAttrParamStatusPtr = 20;
    private const int SqlAttrParamsProcessedPtr = 21;
    private const int SqlAttrParamsetSize = 22;
    private const int SqlAttrRowOperationPtr = 24;
    private const int SqlAttrMetadataId = 10014;

    // The forwarded connection attribute identifiers and discrete values the
    // sample policy recognizes (ADR 0012 decision 3).
    private const int SqlAttrAccessMode = 101;
    private const int SqlAttrAutocommit = 102;
    private const int SqlAttrLoginTimeout = 103;
    private const int SqlAttrTrace = 104;
    private const int SqlAttrTracefile = 105;
    private const int SqlAttrTranslateLib = 106;
    private const int SqlAttrTranslateOption = 107;
    private const int SqlAttrTxnIsolation = 108;
    private const int SqlAttrCurrentCatalog = 109;
    private const int SqlAttrOdbcCursors = 110;
    private const int SqlAttrQuietMode = 111;
    private const int SqlAttrPacketSize = 112;
    private const int SqlAttrConnectionTimeout = 113;
    private const int SqlAttrDisconnectBehavior = 114;
    private const int SqlAttrEnlistInDtc = 1207;
    private const int SqlAttrEnlistInXa = 1208;
    private const int SqlAttrAutoIpd = 10001;

    private const ulong SqlModeReadWrite = 0;
    private const ulong SqlModeReadOnly = 1;
    private const ulong SqlAutocommitOff = 0;
    private const ulong SqlAutocommitOn = 1;
    private const ulong SqlTxnReadUncommitted = 1;
    private const ulong SqlTxnReadCommitted = 2;
    private const ulong SqlTxnRepeatableRead = 4;
    private const ulong SqlTxnSerializable = 8;
    private const ulong SqlDriverNoprompt = 0;
    private const ulong SqlDriverComplete = 1;
    private const ulong SqlDriverPrompt = 2;
    private const ulong SqlDriverCompleteRequired = 3;

    private const ulong SqlNoscanOff = 0;
    private const ulong SqlNoscanOn = 1;
    private const ulong SqlAsyncEnableOff = 0;
    private const ulong SqlAsyncEnableOn = 1;
    private const ulong SqlUbOff = 0;
    private const ulong SqlUbOn = 1;
    private const ulong SqlUbVariable = 2;

    private readonly QueryEvaluator evaluator;
    private readonly Dictionary<ulong, bool> connections = new();
    private readonly Dictionary<(ulong Connection, ulong Statement), RowCursor> cursors = new();
    private readonly Dictionary<(ulong Connection, ulong Statement), string> prepared = new();
    // The original text of a successful direct execute, before parameter
    // substitution, kept while its cursor is live for DescribeParam.
    private readonly Dictionary<(ulong Connection, ulong Statement), string> directExecuted = new();
    // The remaining result sets and row counts of an executed batch, in order.
    // The first result was returned by the execute itself.
    private readonly Dictionary<(ulong Connection, ulong Statement), List<BatchItem>> batchResults = new();
    // The one statement on a connection with results pending
    // (SQL_MAX_CONCURRENT_ACTIVITIES is 1).
    private readonly Dictionary<ulong, ulong> activeStatement = new();
    // Connections on which `set nocount on` suppresses affected-row counts.
    private readonly HashSet<ulong> nocount = new();
    // The access token held per open connection after a refresh.
    private readonly Dictionary<ulong, HeldToken> tokens = new();
    // The allow_ui value acknowledged from each connection's integrated marker.
    private readonly Dictionary<ulong, bool> integratedAllowUi = new();
    // Forwarded statement attribute values stored by the sample policy, keyed
    // by statement and raw SQL_ATTR_* identifier.
    private readonly Dictionary<(ulong Connection, ulong Statement), Dictionary<int, ulong>>
        statementAttributes = new();
    // Forwarded connection attribute values, created with the connection and
    // cleared by FreeConnect; it survives connect and disconnect.
    private readonly Dictionary<ulong, ConnectionAttributeStore> connectionAttributes = new();
    private ulong nextConnectionId = 1;

    /// <summary>The per-connection forwarded attribute store.</summary>
    private sealed class ConnectionAttributeStore
    {
        public Dictionary<int, ulong> Integers { get; } = new();
        public string? Catalog { get; set; }
    }

    /// <summary>
    /// One remaining batch result: a statement to evaluate when it is reached,
    /// or a row-count-only searched DML (<see cref="Query"/> null).
    /// </summary>
    private sealed record BatchItem(string? Query, ulong AffectedRows);

    private CsvBackend(SampleData data)
    {
        evaluator = new QueryEvaluator(data);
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

    public OperationResponse AllocEnv()
    {
        return ResponseFactory.Success();
    }

    public OperationResponse FreeEnv()
    {
        connections.Clear();
        cursors.Clear();
        prepared.Clear();
        directExecuted.Clear();
        batchResults.Clear();
        activeStatement.Clear();
        statementAttributes.Clear();
        connectionAttributes.Clear();
        RefreshAuthRules.ClearAll(tokens);
        return ResponseFactory.Success();
    }

    public OperationResponse SetEnvAttr(int attribute, long value)
    {
        if (attribute != SqlAttrOdbcVersion)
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
        connectionAttributes[connectionId] = new ConnectionAttributeStore();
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
                && auth.KindCase != AuthMaterial.KindOneofCase.Integrated)
            {
                return ResponseFactory.Failure(
                    "28000",
                    "the sample accepts only anonymous, Basic, or integrated authentication");
            }
            if (auth.KindCase == AuthMaterial.KindOneofCase.Integrated)
            {
                // Recorded only: the CSV backend never prompts or runs SSPI.
                integratedAllowUi[connectionId] = auth.Integrated.AllowUi;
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
            DropCursors(connectionId);
            DropPrepared(connectionId);
            DropDirectExecuted(connectionId);
            DropBatchResults(connectionId);
            DropStatementAttributes(connectionId);
            activeStatement.Remove(connectionId);
            nocount.Remove(connectionId);
            DropToken(connectionId);
            integratedAllowUi.Remove(connectionId);
            return ResponseFactory.Success(connectionId);
        }
        return ResponseFactory.Failure("08003", "connection not open");
    }

    public OperationResponse FreeConnect(ulong connectionId)
    {
        connections.Remove(connectionId);
        DropCursors(connectionId);
        DropPrepared(connectionId);
        DropDirectExecuted(connectionId);
        DropBatchResults(connectionId);
        DropStatementAttributes(connectionId);
        connectionAttributes.Remove(connectionId);
        activeStatement.Remove(connectionId);
        nocount.Remove(connectionId);
        DropToken(connectionId);
        integratedAllowUi.Remove(connectionId);
        return ResponseFactory.Success(connectionId);
    }

    public RefreshAuthResponse RefreshAuth(ulong connectionId, OAuth2Auth? auth)
    {
        bool connected = connections.TryGetValue(connectionId, out bool open) && open;
        return RefreshAuthRules.Apply(connected, connectionId, auth, tokens);
    }

    /// <summary>Drop and zeroize a connection's held token.</summary>
    private void DropToken(ulong connectionId)
    {
        if (tokens.Remove(connectionId, out HeldToken? token))
        {
            token.Clear();
        }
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

    public OperationResponse FreeCursor(ulong connectionId, ulong statementId)
    {
        // A cursor close discards the cursor and pending results but keeps the
        // prepared text, retained direct-execute text, and attributes.
        cursors.Remove((connectionId, statementId));
        batchResults.Remove((connectionId, statementId));
        Deactivate(connectionId, statementId);
        return ResponseFactory.Success(connectionId);
    }

    public OperationResponse FreeStmt(ulong connectionId, ulong statementId)
    {
        cursors.Remove((connectionId, statementId));
        batchResults.Remove((connectionId, statementId));
        prepared.Remove((connectionId, statementId));
        directExecuted.Remove((connectionId, statementId));
        statementAttributes.Remove((connectionId, statementId));
        Deactivate(connectionId, statementId);
        return ResponseFactory.Success(connectionId);
    }

    public AttributeResponse SetAttribute(
        ulong connectionId,
        ulong statementId,
        int attribute,
        ulong? integer)
    {
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.AttributeFailure("08003", "connection not open");
        }
        if (!integer.HasValue)
        {
            return ResponseFactory.AttributeFailure("HY024", "invalid attribute value");
        }
        if (!statementAttributes.TryGetValue((connectionId, statementId), out var store))
        {
            store = new Dictionary<int, ulong>();
            statementAttributes[(connectionId, statementId)] = store;
        }
        return SetAttributePolicy(store, attribute, integer.Value);
    }

    public AttributeResponse GetAttribute(
        ulong connectionId,
        ulong statementId,
        int attribute)
    {
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.AttributeFailure("08003", "connection not open");
        }
        if (!statementAttributes.TryGetValue((connectionId, statementId), out var store))
        {
            store = new Dictionary<int, ulong>();
        }
        return GetAttributePolicy(store, attribute);
    }

    public AttributeResponse SetConnectionAttribute(
        ulong connectionId,
        int attribute,
        ulong? integer,
        string? text)
    {
        if (!connectionAttributes.TryGetValue(connectionId, out ConnectionAttributeStore? store))
        {
            return ResponseFactory.AttributeFailure("HY000", "unknown connection id");
        }
        return SetConnectionAttributePolicy(store, attribute, integer, text);
    }

    public AttributeResponse GetConnectionAttribute(ulong connectionId, int attribute)
    {
        if (!connectionAttributes.TryGetValue(connectionId, out ConnectionAttributeStore? store))
        {
            return ResponseFactory.AttributeFailure("HY000", "unknown connection id");
        }
        return GetConnectionAttributePolicy(store, attribute);
    }

    public OperationResponse Prepare(ulong connectionId, ulong statementId, string query)
    {
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }

        // A new statement operation replaces the statement's catalog cursor.
        cursors.Remove((connectionId, statementId));
        // A prepared batch reports the first statement's metadata; the
        // remaining statements run when SQLMoreResults advances.
        List<string> statements = SplitStatements(query);
        string first = statements.Count > 0 ? statements[0] : query;
        QuerySpec? spec = QueryCatalog.Lookup(QueryNormalizer.Normalize(first));
        prepared[(connectionId, statementId)] = query;

        // A non-query prepares without a result set, and unknown SQL also
        // succeeds with no metadata because validation is deferred to
        // execute.
        if (spec is null || spec.Kind == QueryKind.NonQuery || QueryCatalog.IsSearchedDml(spec.Kind))
        {
            return ResponseFactory.Success(connectionId);
        }
        return ResponseFactory.SuccessWithResult(
            connectionId,
            ResultProjection.ToResult(spec.Schema));
    }

    public DescribeParamResponse DescribeParam(
        ulong connectionId,
        ulong statementId,
        uint parameterNumber)
    {
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.DescribeParamFailure("08003", "connection not open");
        }
        string? query;
        if (!prepared.TryGetValue((connectionId, statementId), out query)
            && !directExecuted.TryGetValue((connectionId, statementId), out query))
        {
            return ResponseFactory.DescribeParamFailure("HY010", "statement is not prepared");
        }
        int markers = ParameterMarkerCount(query);
        if (parameterNumber == 0 || parameterNumber > markers)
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
        ulong rowLimit = 0)
    {
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }

        string substituted;
        try
        {
            substituted = ParameterSubstitution.Substitute(query, parameters);
        }
        catch (ParameterSubstitutionException error)
        {
            // A failed substitution replaces the statement's prepared and
            // retained text, before any scan observes the cancel token.
            prepared.Remove((connectionId, statementId));
            directExecuted.Remove((connectionId, statementId));
            return ResponseFactory.Failure(error.SqlState, error.Message);
        }
        string normalized = QueryNormalizer.Normalize(substituted);
        List<string> statements = SplitStatements(substituted);
        if (statements.Count > 1)
        {
            OperationResponse reply = ExecuteBatch(connectionId, statementId, statements, maxRows);
            if (reply.Success)
            {
                prepared.Remove((connectionId, statementId));
                directExecuted[(connectionId, statementId)] = query;
            }
            return ParameterSubstitution.AttachOutputParameters(reply, query, parameters);
        }
        QuerySpec? selected = QueryCatalog.Lookup(normalized);
        if (selected is null)
        {
            // Unknown SQL still replaces the prepared and direct-execute state.
            prepared.Remove((connectionId, statementId));
            directExecuted.Remove((connectionId, statementId));
            batchResults.Remove((connectionId, statementId));
            return ResponseFactory.Failure("HY000", "unknown query");
        }
        // A searched DML reports its affected-row outcome, or NO_DATA when
        // no row matched. Its cursor is replaced by no result.
        if (selected.Kind == QueryKind.AffectedRows)
        {
            batchResults.Remove((connectionId, statementId));
            prepared.Remove((connectionId, statementId));
            cursors.Remove((connectionId, statementId));
            Deactivate(connectionId, statementId);
            directExecuted[(connectionId, statementId)] = query;
            return ParameterSubstitution.AttachOutputParameters(
                nocount.Contains(connectionId)
                    ? ResponseFactory.SuccessWithUnavailableAffectedRows(connectionId)
                    : ResponseFactory.SuccessWithAffectedRows(connectionId, selected.AffectedRows ?? 0),
                query,
                parameters);
        }
        if (selected.Kind == QueryKind.NoRowsAffected)
        {
            batchResults.Remove((connectionId, statementId));
            prepared.Remove((connectionId, statementId));
            cursors.Remove((connectionId, statementId));
            Deactivate(connectionId, statementId);
            return ResponseFactory.NoData(connectionId);
        }
        // A non-query succeeds without a result set or page; its cursor is
        // replaced by no result, so it releases the connection's slot.
        if (selected.Kind == QueryKind.NonQuery)
        {
            batchResults.Remove((connectionId, statementId));
            prepared.Remove((connectionId, statementId));
            cursors.Remove((connectionId, statementId));
            Deactivate(connectionId, statementId);
            if (normalized == "set nocount on")
            {
                nocount.Add(connectionId);
            }
            directExecuted[(connectionId, statementId)] = query;
            return ParameterSubstitution.AttachOutputParameters(
                ResponseFactory.Success(connectionId),
                query,
                parameters);
        }
        if (IsBusy(connectionId, statementId))
        {
            return BusyFailure();
        }

        // Scan and build the page before replacing any statement state, so a
        // cancel leaves the prior cursor and text untouched.
        QuerySelection? selection = evaluator.Evaluate(selected, cancel);
        if (selection is null)
        {
            return ResponseFactory.Cancelled();
        }
        var cursor = new RowCursor(selection.Rows);
        if (staticCursor)
        {
            cursor.Truncate(rowLimit);
        }
        DataPage? page = staticCursor
            ? cursor.TryTakeStaticPage(maxRows, 0, (ulong)cursor.RowCount, cancel)
            : cursor.TryTakePage(maxRows, cancel);
        if (page is null)
        {
            return ResponseFactory.Cancelled();
        }
        batchResults.Remove((connectionId, statementId));
        prepared.Remove((connectionId, statementId));
        cursors.Remove((connectionId, statementId));
        Activate(connectionId, statementId);
        cursors[(connectionId, statementId)] = cursor;
        directExecuted[(connectionId, statementId)] = query;
        return ParameterSubstitution.AttachOutputParameters(
            ResponseFactory.Success(
                connectionId,
                ResultProjection.ToResult(selection.Schema),
                ResultProjection.ToPage(page)),
            query,
            parameters);
    }

    public OperationResponse Execute(
        ulong connectionId,
        ulong statementId,
        uint maxRows,
        IReadOnlyList<Parameter>? parameters = null,
        bool staticCursor = false,
        ulong rowLimit = 0)
    {
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        if (!prepared.TryGetValue((connectionId, statementId), out string? query))
        {
            return ResponseFactory.Failure("HY010", "statement is not prepared");
        }

        string substituted;
        try
        {
            substituted = ParameterSubstitution.Substitute(query, parameters);
        }
        catch (ParameterSubstitutionException error)
        {
            return ResponseFactory.Failure(error.SqlState, error.Message);
        }
        // Executing the prepared statement replaces the statement's catalog
        // cursor, including when the statement is a non-query.
        string normalized = QueryNormalizer.Normalize(substituted);
        List<string> statements = SplitStatements(substituted);
        if (statements.Count > 1)
        {
            return ParameterSubstitution.AttachOutputParameters(
                ExecuteBatch(connectionId, statementId, statements, maxRows),
                query,
                parameters);
        }
        QuerySpec? spec = QueryCatalog.Lookup(normalized);
        if (spec is null)
        {
            batchResults.Remove((connectionId, statementId));
            cursors.Remove((connectionId, statementId));
            return ResponseFactory.Failure("HY000", "unknown query");
        }
        // A searched DML reports its affected-row outcome, or NO_DATA when
        // no row matched; the prepared query is kept for re-execution.
        if (spec.Kind == QueryKind.AffectedRows)
        {
            batchResults.Remove((connectionId, statementId));
            cursors.Remove((connectionId, statementId));
            Deactivate(connectionId, statementId);
            return ParameterSubstitution.AttachOutputParameters(
                nocount.Contains(connectionId)
                    ? ResponseFactory.SuccessWithUnavailableAffectedRows(connectionId)
                    : ResponseFactory.SuccessWithAffectedRows(connectionId, spec.AffectedRows ?? 0),
                query,
                parameters);
        }
        if (spec.Kind == QueryKind.NoRowsAffected)
        {
            batchResults.Remove((connectionId, statementId));
            cursors.Remove((connectionId, statementId));
            Deactivate(connectionId, statementId);
            return ResponseFactory.NoData(connectionId);
        }
        // A non-query and an empty statement succeed without a result or
        // page; the prepared query is kept for a later re-execution.
        if (spec.Kind == QueryKind.NonQuery || spec.Kind == QueryKind.Empty)
        {
            batchResults.Remove((connectionId, statementId));
            cursors.Remove((connectionId, statementId));
            Deactivate(connectionId, statementId);
            if (normalized == "set nocount on")
            {
                nocount.Add(connectionId);
            }
            return ParameterSubstitution.AttachOutputParameters(
                ResponseFactory.Success(connectionId),
                query,
                parameters);
        }
        if (IsBusy(connectionId, statementId))
        {
            return BusyFailure();
        }
        // Scan and build the page before replacing the cursor, so a cancel
        // leaves the prior cursor and prepared text untouched.
        QuerySelection? selection = evaluator.Evaluate(spec, cancel);
        if (selection is null)
        {
            return ResponseFactory.Cancelled();
        }
        var cursor = new RowCursor(selection.Rows);
        if (staticCursor)
        {
            cursor.Truncate(rowLimit);
        }
        DataPage? page = staticCursor
            ? cursor.TryTakeStaticPage(maxRows, 0, (ulong)cursor.RowCount, cancel)
            : cursor.TryTakePage(maxRows, cancel);
        if (page is null)
        {
            return ResponseFactory.Cancelled();
        }
        batchResults.Remove((connectionId, statementId));
        cursors.Remove((connectionId, statementId));
        Activate(connectionId, statementId);
        cursors[(connectionId, statementId)] = cursor;
        return ParameterSubstitution.AttachOutputParameters(
            ResponseFactory.Success(
                connectionId,
                ResultProjection.ToResult(selection.Schema),
                ResultProjection.ToPage(page)),
            query,
            parameters);
    }

    public OperationResponse Fetch(
        ulong connectionId,
        ulong statementId,
        uint maxRows,
        ulong startRow = 0,
        ulong bookmark = 0,
        long bookmarkOffset = 0)
    {
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        DataPage? page;
        if (cursors.TryGetValue((connectionId, statementId), out RowCursor? cursor))
        {
            ulong total = (ulong)cursor.RowCount;
            if (bookmark != 0 && bookmark > total)
            {
                return ResponseFactory.Failure("HY111", "invalid bookmark value");
            }
            if (bookmark != 0)
            {
                System.Int128 target = (System.Int128)bookmark + bookmarkOffset;
                if (target < 1)
                {
                    page = new DataPage(
                        Array.Empty<DataRow>(),
                        false,
                        0,
                        total);
                }
                else if (target > (System.Int128)total)
                {
                    page = new DataPage(
                        Array.Empty<DataRow>(),
                        false,
                        (ulong)target,
                        total);
                }
                else
                {
                    page = cursor.TryTakeStaticPage(maxRows, (ulong)target, total, cancel);
                }
            }
            else
            {
                page = startRow > 0
                    ? cursor.TryTakeStaticPage(maxRows, startRow, total, cancel)
                    : cursor.TryTakePage(maxRows, cancel);
            }
        }
        else
        {
            page = DataPage.Empty;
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
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }
        if (!cursors.TryGetValue((connectionId, statementId), out RowCursor? cursor))
        {
            return ResponseFactory.Failure("HY010", "statement has no cursor");
        }
        if (request.RowNumber == 0)
        {
            return ResponseFactory.Failure("HY109", "row number 0 is not a positioned row");
        }
        if (cursor.Row(request.RowNumber) is null)
        {
            return ResponseFactory.Failure("HY109", "row number is beyond the snapshot");
        }
        if (cursor.IsDeleted(request.RowNumber))
        {
            return ResponseFactory.Failure("HY109", "the target row was deleted");
        }
        switch (request.Operation)
        {
            case SetPosOperation.Refresh:
                DataRow row = cursor.Row(request.RowNumber)!;
                var page = new DataPage(
                    new List<DataRow> { row },
                    false,
                    request.RowNumber,
                    (ulong)cursor.RowCount);
                return ResponseFactory.SuccessWithPage(
                    connectionId,
                    ResultProjection.ToPage(page));
            case SetPosOperation.Update:
                foreach (SetPosValue value in request.Values)
                {
                    if (value.Column == 0)
                    {
                        return ResponseFactory.Failure("HY090", "invalid column number");
                    }
                    DataCell cell = value.Value is null
                        ? DataCell.Null
                        : ResultProjection.ToDataCell(value.Value);
                    if (!cursor.SetCell(request.RowNumber, (int)value.Column - 1, cell))
                    {
                        return ResponseFactory.Failure("HY090", "invalid column number");
                    }
                }
                return ResponseFactory.Success(connectionId);
            case SetPosOperation.Delete:
                cursor.MarkDeleted(request.RowNumber);
                return ResponseFactory.Success(connectionId);
            default:
                return ResponseFactory.Failure("HY092", "invalid SQLSetPos operation");
        }
    }

    public OperationResponse MoreResults(ulong connectionId, ulong statementId, uint maxRows)
    {
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }

        var key = (connectionId, statementId);
        if (!batchResults.TryGetValue(key, out List<BatchItem>? items) || items.Count == 0)
        {
            // No batch remains (a single-statement execute or an exhausted
            // batch). The statement releases the connection's slot.
            batchResults.Remove(key);
            cursors.Remove(key);
            Deactivate(connectionId, statementId);
            return ResponseFactory.NoData(connectionId);
        }

        BatchItem item = items[0];
        bool exhausted = items.Count == 1;
        OperationResponse reply;
        if (item.Query is null)
        {
            items.RemoveAt(0);
            // Advancing discards the current result set and its fetch state.
            cursors.Remove(key);
            reply = nocount.Contains(connectionId)
                ? ResponseFactory.SuccessWithUnavailableAffectedRows(connectionId)
                : ResponseFactory.SuccessWithAffectedRows(connectionId, item.AffectedRows);
        }
        else
        {
            QuerySpec? spec = QueryCatalog.Lookup(QueryNormalizer.Normalize(item.Query));
            if (spec is null)
            {
                return ResponseFactory.Failure("HY000", "unknown query");
            }
            // Build the next result before consuming the batch item, so a
            // cancel leaves the prior result and the batch untouched.
            QuerySelection? selection = evaluator.Evaluate(spec, cancel);
            if (selection is null)
            {
                return ResponseFactory.Cancelled();
            }
            var cursor = new RowCursor(selection.Rows);
            DataPage? page = cursor.TryTakePage(maxRows, cancel);
            if (page is null)
            {
                return ResponseFactory.Cancelled();
            }
            items.RemoveAt(0);
            // Advancing discards the current result set and its fetch state.
            cursors.Remove(key);
            cursors[key] = cursor;
            reply = ResponseFactory.Success(
                connectionId,
                ResultProjection.ToResult(selection.Schema),
                ResultProjection.ToPage(page));
        }
        if (exhausted)
        {
            batchResults.Remove(key);
            Deactivate(connectionId, statementId);
        }
        return reply;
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
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }

        if (IsBusy(connectionId, statementId))
        {
            return BusyFailure();
        }
        var filters = new TableFilters(catalog, schema, table, tableType);
        var cursor = new RowCursor(TableCatalog.Rows(filters));
        DataPage? page = cursor.TryTakeCatalogPage(maxRows, cancel);
        if (page is null)
        {
            return ResponseFactory.Cancelled();
        }
        Activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.Remove((connectionId, statementId));
        cursors[(connectionId, statementId)] = cursor;
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(TableCatalog.Schema()),
            ResultProjection.ToPage(page));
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
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }

        if (IsBusy(connectionId, statementId))
        {
            return BusyFailure();
        }
        var filters = new ColumnFilters(catalog, schema, table, column);
        var cursor = new RowCursor(ColumnCatalog.Rows(filters));
        DataPage? page = cursor.TryTakeCatalogPage(maxRows, cancel);
        if (page is null)
        {
            return ResponseFactory.Cancelled();
        }
        Activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.Remove((connectionId, statementId));
        cursors[(connectionId, statementId)] = cursor;
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(ColumnCatalog.Schema()),
            ResultProjection.ToPage(page));
    }

    public OperationResponse GetPrimaryKeys(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string table,
        uint maxRows)
    {
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }

        if (IsBusy(connectionId, statementId))
        {
            return BusyFailure();
        }
        var filters = new PrimaryKeyFilters(catalog, schema, table);
        var cursor = new RowCursor(PrimaryKeyCatalog.Rows(filters));
        DataPage? page = cursor.TryTakeCatalogPage(maxRows, cancel);
        if (page is null)
        {
            return ResponseFactory.Cancelled();
        }
        Activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.Remove((connectionId, statementId));
        cursors[(connectionId, statementId)] = cursor;
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(PrimaryKeyCatalog.Schema()),
            ResultProjection.ToPage(page));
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
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }

        if (IsBusy(connectionId, statementId))
        {
            return BusyFailure();
        }
        var filters = new StatisticsFilters(catalog, schema, table, unique, reserved);
        var cursor = new RowCursor(StatisticsCatalog.Rows(filters));
        DataPage? page = cursor.TryTakeCatalogPage(maxRows, cancel);
        if (page is null)
        {
            return ResponseFactory.Cancelled();
        }
        Activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.Remove((connectionId, statementId));
        cursors[(connectionId, statementId)] = cursor;
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(StatisticsCatalog.Schema()),
            ResultProjection.ToPage(page));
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
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }

        if (IsBusy(connectionId, statementId))
        {
            return BusyFailure();
        }
        var filters = new SpecialColumnFilters(
            catalog, schema, table, identifierType, scope, nullable);
        var cursor = new RowCursor(SpecialColumnsCatalog.Rows(filters));
        DataPage? page = cursor.TryTakeCatalogPage(maxRows, cancel);
        if (page is null)
        {
            return ResponseFactory.Cancelled();
        }
        Activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.Remove((connectionId, statementId));
        cursors[(connectionId, statementId)] = cursor;
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(SpecialColumnsCatalog.Schema()),
            ResultProjection.ToPage(page));
    }

    public OperationResponse GetProcedures(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? proc,
        uint maxRows)
    {
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }

        if (IsBusy(connectionId, statementId))
        {
            return BusyFailure();
        }
        var filters = new ProceduresFilters(catalog, schema, proc);
        var cursor = new RowCursor(ProceduresCatalog.Rows(filters));
        DataPage? page = cursor.TryTakeCatalogPage(maxRows, cancel);
        if (page is null)
        {
            return ResponseFactory.Cancelled();
        }
        Activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.Remove((connectionId, statementId));
        cursors[(connectionId, statementId)] = cursor;
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(ProceduresCatalog.Schema()),
            ResultProjection.ToPage(page));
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
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }

        if (IsBusy(connectionId, statementId))
        {
            return BusyFailure();
        }
        var filters = new ProcedureColumnFilters(catalog, schema, proc, column);
        var cursor = new RowCursor(ProcedureColumnsCatalog.Rows(filters));
        DataPage? page = cursor.TryTakeCatalogPage(maxRows, cancel);
        if (page is null)
        {
            return ResponseFactory.Cancelled();
        }
        Activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.Remove((connectionId, statementId));
        cursors[(connectionId, statementId)] = cursor;
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(ProcedureColumnsCatalog.Schema()),
            ResultProjection.ToPage(page));
    }

    public OperationResponse GetTablePrivileges(
        ulong connectionId,
        ulong statementId,
        string? catalog,
        string? schema,
        string? table,
        uint maxRows)
    {
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }

        if (IsBusy(connectionId, statementId))
        {
            return BusyFailure();
        }
        var filters = new TablePrivilegeFilters(catalog, schema, table);
        var cursor = new RowCursor(TablePrivilegesCatalog.Rows(filters));
        DataPage? page = cursor.TryTakeCatalogPage(maxRows, cancel);
        if (page is null)
        {
            return ResponseFactory.Cancelled();
        }
        Activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.Remove((connectionId, statementId));
        cursors[(connectionId, statementId)] = cursor;
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(TablePrivilegesCatalog.Schema()),
            ResultProjection.ToPage(page));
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
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }

        if (IsBusy(connectionId, statementId))
        {
            return BusyFailure();
        }
        var filters = new ColumnPrivilegeFilters(catalog, schema, table, column);
        var cursor = new RowCursor(ColumnPrivilegesCatalog.Rows(filters));
        DataPage? page = cursor.TryTakeCatalogPage(maxRows, cancel);
        if (page is null)
        {
            return ResponseFactory.Cancelled();
        }
        Activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.Remove((connectionId, statementId));
        cursors[(connectionId, statementId)] = cursor;
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(ColumnPrivilegesCatalog.Schema()),
            ResultProjection.ToPage(page));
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
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
        {
            return ResponseFactory.Failure("08003", "connection not open");
        }

        if (IsBusy(connectionId, statementId))
        {
            return BusyFailure();
        }
        var filters = new ForeignKeyFilters(
            pkCatalog, pkSchema, pkTable, fkCatalog, fkSchema, fkTable);
        var cursor = new RowCursor(ForeignKeyCatalog.Rows(filters));
        DataPage? page = cursor.TryTakeCatalogPage(maxRows, cancel);
        if (page is null)
        {
            return ResponseFactory.Cancelled();
        }
        Activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.Remove((connectionId, statementId));
        cursors[(connectionId, statementId)] = cursor;
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(ForeignKeyCatalog.Schema()),
            ResultProjection.ToPage(page));
    }

    public GetInfoResponse GetInfo(ulong connectionId, uint infoType)
    {
        if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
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

    /// <summary>Count <c>?</c> parameter markers with the substitution scan.</summary>
    private static int ParameterMarkerCount(string query)
    {
        return ParameterSubstitution.MarkerPositions(query).Count;
    }

    /// <summary>
    /// Split an executed batch at semicolons. The fixture batches contain no
    /// semicolon inside a literal, quoted identifier, or comment.
    /// </summary>
    private static List<string> SplitStatements(string query)
    {
        return query
            .Split(';')
            .Select(statement => statement.Trim())
            .Where(statement => statement.Length > 0)
            .ToList();
    }

    /// <summary>
    /// Classify the non-first statements of a batch into the results
    /// <see cref="MoreResults"/> serves in order. Unknown SQL is null.
    /// </summary>
    private static List<BatchItem>? PlanBatch(IReadOnlyList<string> statements)
    {
        var items = new List<BatchItem>();
        for (int index = 1; index < statements.Count; index++)
        {
            QuerySpec? spec = QueryCatalog.Lookup(QueryNormalizer.Normalize(statements[index]));
            if (spec is null)
            {
                return null;
            }
            items.Add(spec.Kind switch
            {
                QueryKind.AffectedRows => new BatchItem(null, spec.AffectedRows ?? 0),
                // A searched DML that matched no rows still advances with
                // SQL_SUCCESS in a batch; SQLRowCount reports SQL_NO_DATA.
                QueryKind.NoRowsAffected or QueryKind.NonQuery or QueryKind.Empty =>
                    new BatchItem(null, 0),
                _ => new BatchItem(statements[index], 0),
            });
        }
        return items;
    }

    /// <summary>
    /// Execute a multi-statement batch: return the first result and retain the
    /// rest for <see cref="MoreResults"/>.
    /// </summary>
    private OperationResponse ExecuteBatch(
        ulong connectionId,
        ulong statementId,
        IReadOnlyList<string> statements,
        uint maxRows)
    {
        if (IsBusy(connectionId, statementId))
        {
            return BusyFailure();
        }
        List<BatchItem>? items = PlanBatch(statements);
        if (items is null)
        {
            return ResponseFactory.Failure("HY000", "unknown query");
        }
        QuerySpec? spec = QueryCatalog.Lookup(QueryNormalizer.Normalize(statements[0]));
        if (spec is null)
        {
            return ResponseFactory.Failure("HY000", "unknown query");
        }
        var key = (connectionId, statementId);
        if (spec.Kind == QueryKind.AffectedRows
            || spec.Kind == QueryKind.NoRowsAffected
            || spec.Kind == QueryKind.NonQuery
            || spec.Kind == QueryKind.Empty)
        {
            cursors.Remove(key);
            batchResults[key] = items;
            Activate(connectionId, statementId);
            if (spec.Kind == QueryKind.AffectedRows)
            {
                return nocount.Contains(connectionId)
                    ? ResponseFactory.SuccessWithUnavailableAffectedRows(connectionId)
                    : ResponseFactory.SuccessWithAffectedRows(connectionId, spec.AffectedRows ?? 0);
            }
            if (spec.Kind == QueryKind.NoRowsAffected)
            {
                return ResponseFactory.NoData(connectionId);
            }
            return ResponseFactory.Success(connectionId);
        }
        // A result set scans and builds its page before the batch state is
        // replaced, so a cancel leaves the prior state untouched.
        QuerySelection? selection = evaluator.Evaluate(spec, cancel);
        if (selection is null)
        {
            return ResponseFactory.Cancelled();
        }
        var cursor = new RowCursor(selection.Rows);
        DataPage? page = cursor.TryTakePage(maxRows, cancel);
        if (page is null)
        {
            return ResponseFactory.Cancelled();
        }
        cursors.Remove(key);
        batchResults[key] = items;
        Activate(connectionId, statementId);
        cursors[key] = cursor;
        return ResponseFactory.Success(
            connectionId,
            ResultProjection.ToResult(selection.Schema),
            ResultProjection.ToPage(page));
    }

    private void DropBatchResults(ulong connectionId)
    {
        foreach (var key in batchResults.Keys.Where(key => key.Connection == connectionId).ToList())
        {
            batchResults.Remove(key);
        }
    }

    private void DropCursors(ulong connectionId)
    {
        foreach (var key in cursors.Keys.Where(key => key.Connection == connectionId).ToList())
        {
            cursors.Remove(key);
        }
    }

    /// <summary>Whether another statement on the connection has results pending.</summary>
    private bool IsBusy(ulong connectionId, ulong statementId)
    {
        return activeStatement.TryGetValue(connectionId, out ulong active) && active != statementId;
    }

    /// <summary>Record that this statement now has results pending.</summary>
    private void Activate(ulong connectionId, ulong statementId)
    {
        activeStatement[connectionId] = statementId;
    }

    /// <summary>Release the slot when this statement is the one holding it.</summary>
    private void Deactivate(ulong connectionId, ulong statementId)
    {
        if (activeStatement.TryGetValue(connectionId, out ulong active) && active == statementId)
        {
            activeStatement.Remove(connectionId);
        }
    }

    /// <summary>The captured SQL Server busy error.</summary>
    private static OperationResponse BusyFailure()
    {
        return ResponseFactory.Failure(
            "HY000",
            "Connection is busy with results for another hstmt");
    }

    private void DropPrepared(ulong connectionId)
    {
        foreach (var key in prepared.Keys.Where(key => key.Connection == connectionId).ToList())
        {
            prepared.Remove(key);
        }
    }

    private void DropDirectExecuted(ulong connectionId)
    {
        foreach (var key in directExecuted.Keys.Where(key => key.Connection == connectionId).ToList())
        {
            directExecuted.Remove(key);
        }
    }

    private void DropStatementAttributes(ulong connectionId)
    {
        foreach (var key in statementAttributes.Keys
                     .Where(key => key.Connection == connectionId)
                     .ToList())
        {
            statementAttributes.Remove(key);
        }
    }

    /// <summary>Apply the forwarded set policy to one stored attribute.</summary>
    private static AttributeResponse SetAttributePolicy(
        Dictionary<int, ulong> store,
        int attribute,
        ulong value)
    {
        switch (attribute)
        {
            case SqlAttrNoscan:
                if (value == SqlNoscanOff || value == SqlNoscanOn)
                {
                    store[attribute] = value;
                    return ResponseFactory.AttributeSuccess(null);
                }
                return ResponseFactory.AttributeFailure("HY024", "invalid SQL_ATTR_NOSCAN value");
            case SqlAttrUseBookmarks:
                if (value == SqlUbOff)
                {
                    store[attribute] = value;
                    return ResponseFactory.AttributeSuccess(null);
                }
                return value is SqlUbOn or SqlUbVariable
                    ? ResponseFactory.AttributeFailure("HYC00", "bookmarks are not implemented")
                    : ResponseFactory.AttributeFailure(
                        "HY024",
                        "invalid SQL_ATTR_USE_BOOKMARKS value");
            case SqlAttrAsyncEnable:
                if (value == SqlAsyncEnableOff)
                {
                    store[attribute] = value;
                    return ResponseFactory.AttributeSuccess(null);
                }
                return value == SqlAsyncEnableOn
                    ? ResponseFactory.AttributeFailure(
                        "HYC00",
                        "asynchronous execution is not implemented")
                    : ResponseFactory.AttributeFailure(
                        "HY024",
                        "invalid SQL_ATTR_ASYNC_ENABLE value");
            case SqlAttrKeysetSize:
                if ((long)value < 0)
                {
                    return ResponseFactory.AttributeFailure(
                        "HY024",
                        "SQL_ATTR_KEYSET_SIZE must not be negative");
                }
                store[attribute] = 0;
                return value == 0
                    ? ResponseFactory.AttributeSuccess(null)
                    : ResponseFactory.AttributeWarning(0);
            case SqlAttrEnableAutoIpd:
                if (value == 0)
                {
                    store[attribute] = value;
                    return ResponseFactory.AttributeSuccess(null);
                }
                return value == 1
                    ? ResponseFactory.AttributeFailure(
                        "HYC00",
                        "automatic IPD population is not implemented")
                    : ResponseFactory.AttributeFailure(
                        "HY024",
                        "invalid SQL_ATTR_ENABLE_AUTO_IPD value");
            case SqlAttrMetadataId:
                return ResponseFactory.AttributeFailure(
                    "HYC00",
                    "metadata identifiers are not implemented");
            case SqlAttrMaxLength:
                return ResponseFactory.AttributeFailure(
                    "HYC00",
                    "SQL_ATTR_MAX_LENGTH is not implemented");
            case SqlAttrSimulateCursor:
                return ResponseFactory.AttributeFailure(
                    "HYC00",
                    "cursor simulation is not implemented");
            case SqlAttrFetchBookmarkPtr:
            case SqlAttrParamBindOffsetPtr:
            case SqlAttrParamBindType:
            case SqlAttrParamOperationPtr:
            case SqlAttrParamStatusPtr:
            case SqlAttrParamsProcessedPtr:
            case SqlAttrParamsetSize:
            case SqlAttrRowOperationPtr:
                return ResponseFactory.AttributeFailure(
                    "HYC00",
                    "parameter arrays and bookmark pointers are not implemented");
            default:
                return ResponseFactory.AttributeFailure(
                    "HY092",
                    "invalid attribute/option identifier");
        }
    }

    /// <summary>Apply the forwarded get policy to one stored attribute.</summary>
    private static AttributeResponse GetAttributePolicy(
        Dictionary<int, ulong> store,
        int attribute)
    {
        switch (attribute)
        {
            case SqlAttrNoscan:
                return ResponseFactory.AttributeSuccess(
                    store.TryGetValue(attribute, out ulong noscan) ? noscan : SqlNoscanOff);
            case SqlAttrUseBookmarks:
                return ResponseFactory.AttributeSuccess(SqlUbOff);
            case SqlAttrAsyncEnable:
                return ResponseFactory.AttributeSuccess(SqlAsyncEnableOff);
            case SqlAttrKeysetSize:
            case SqlAttrEnableAutoIpd:
                return ResponseFactory.AttributeSuccess(0);
            case SqlAttrMetadataId:
                return ResponseFactory.AttributeFailure(
                    "HYC00",
                    "metadata identifiers are not implemented");
            case SqlAttrMaxLength:
                return ResponseFactory.AttributeFailure(
                    "HYC00",
                    "SQL_ATTR_MAX_LENGTH is not implemented");
            case SqlAttrSimulateCursor:
                return ResponseFactory.AttributeFailure(
                    "HYC00",
                    "cursor simulation is not implemented");
            case SqlAttrFetchBookmarkPtr:
            case SqlAttrParamBindOffsetPtr:
            case SqlAttrParamBindType:
            case SqlAttrParamOperationPtr:
            case SqlAttrParamStatusPtr:
            case SqlAttrParamsProcessedPtr:
            case SqlAttrParamsetSize:
            case SqlAttrRowOperationPtr:
                return ResponseFactory.AttributeFailure(
                    "HYC00",
                    "parameter arrays and bookmark pointers are not implemented");
            default:
                return ResponseFactory.AttributeFailure(
                    "HY092",
                    "invalid attribute/option identifier");
        }
    }

    private static AttributeResponse SetConnectionAttributePolicy(
        ConnectionAttributeStore store,
        int attribute,
        ulong? integer,
        string? text)
    {
        if (attribute == SqlAttrCurrentCatalog)
        {
            if (text is not null)
            {
                store.Catalog = text;
                return ResponseFactory.AttributeSuccess(null);
            }
            return integer.HasValue
                ? ResponseFactory.AttributeFailure("HY024", "invalid attribute value")
                : ResponseFactory.AttributeFailure("HY009", "Invalid use of null pointer");
        }
        if (!integer.HasValue)
        {
            return ResponseFactory.AttributeFailure("HY024", "invalid attribute value");
        }
        ulong value = integer.Value;
        switch (attribute)
        {
            case SqlAttrAccessMode:
                if (value == SqlModeReadWrite || value == SqlModeReadOnly)
                {
                    store.Integers[attribute] = value;
                    return ResponseFactory.AttributeSuccess(null);
                }
                return ResponseFactory.AttributeFailure(
                    "HY024", "invalid SQL_ATTR_ACCESS_MODE value");
            case SqlAttrAutocommit:
                if (value == SqlAutocommitOn)
                {
                    store.Integers[attribute] = value;
                    return ResponseFactory.AttributeSuccess(null);
                }
                return value == SqlAutocommitOff
                    ? ResponseFactory.AttributeFailure(
                        "HYC00", "transaction support is not implemented")
                    : ResponseFactory.AttributeFailure(
                        "HY024", "invalid SQL_ATTR_AUTOCOMMIT value");
            case SqlAttrLoginTimeout:
            case SqlAttrConnectionTimeout:
            case SqlAttrPacketSize:
                if ((long)value < 0)
                {
                    return ResponseFactory.AttributeFailure(
                        "HY024", "the attribute must not be negative");
                }
                store.Integers[attribute] = value;
                return ResponseFactory.AttributeSuccess(null);
            case SqlAttrQuietMode:
                store.Integers[attribute] = value;
                return ResponseFactory.AttributeSuccess(null);
            case SqlAttrTxnIsolation:
                if (value == SqlTxnReadCommitted)
                {
                    store.Integers[attribute] = value;
                    return ResponseFactory.AttributeSuccess(null);
                }
                return value is SqlTxnReadUncommitted or SqlTxnRepeatableRead
                        or SqlTxnSerializable
                    ? ResponseFactory.AttributeFailure(
                        "HYC00", "transaction isolation levels are not implemented")
                    : ResponseFactory.AttributeFailure(
                        "HY024", "invalid SQL_ATTR_TXN_ISOLATION value");
            case SqlAttrAsyncEnable:
                if (value == SqlAsyncEnableOff)
                {
                    store.Integers[attribute] = value;
                    return ResponseFactory.AttributeSuccess(null);
                }
                return value == SqlAsyncEnableOn
                    ? ResponseFactory.AttributeFailure(
                        "HYC00", "asynchronous execution is not implemented")
                    : ResponseFactory.AttributeFailure(
                        "HY024", "invalid SQL_ATTR_ASYNC_ENABLE value");
            case SqlAttrDisconnectBehavior:
                if (value == SqlDriverNoprompt)
                {
                    store.Integers[attribute] = value;
                    return ResponseFactory.AttributeSuccess(null);
                }
                return value is SqlDriverComplete or SqlDriverPrompt
                        or SqlDriverCompleteRequired
                    ? ResponseFactory.AttributeFailure(
                        "HYC00", "disconnect prompting is not implemented")
                    : ResponseFactory.AttributeFailure(
                        "HY024", "invalid SQL_ATTR_DISCONNECT_BEHAVIOR value");
            case SqlAttrAutoIpd:
                return ResponseFactory.AttributeFailure(
                    "HY092",
                    "invalid attribute/option identifier: the attribute is read-only");
            case SqlAttrMetadataId:
                return ResponseFactory.AttributeFailure(
                    "HYC00", "metadata identifiers are not implemented");
            case SqlAttrTrace:
            case SqlAttrTracefile:
            case SqlAttrTranslateLib:
            case SqlAttrTranslateOption:
            case SqlAttrOdbcCursors:
            case SqlAttrEnlistInDtc:
            case SqlAttrEnlistInXa:
                return ResponseFactory.AttributeFailure(
                    "HYC00",
                    "this attribute is managed by the Driver Manager or the environment");
            default:
                return ResponseFactory.AttributeFailure(
                    "HY092", "invalid attribute/option identifier");
        }
    }

    private static AttributeResponse GetConnectionAttributePolicy(
        ConnectionAttributeStore store,
        int attribute)
    {
        switch (attribute)
        {
            case SqlAttrAccessMode:
                return ResponseFactory.AttributeSuccess(
                    store.Integers.TryGetValue(attribute, out ulong accessMode)
                        ? accessMode
                        : SqlModeReadWrite);
            case SqlAttrLoginTimeout:
            case SqlAttrConnectionTimeout:
            case SqlAttrPacketSize:
            case SqlAttrQuietMode:
                return ResponseFactory.AttributeSuccess(
                    store.Integers.TryGetValue(attribute, out ulong stored) ? stored : 0);
            case SqlAttrCurrentCatalog:
                return store.Catalog is null
                    ? ResponseFactory.AttributeNoData()
                    : ResponseFactory.AttributeTextSuccess(store.Catalog);
            case SqlAttrAutocommit:
                return ResponseFactory.AttributeSuccess(SqlAutocommitOn);
            case SqlAttrTxnIsolation:
                return ResponseFactory.AttributeSuccess(SqlTxnReadCommitted);
            case SqlAttrAsyncEnable:
                return ResponseFactory.AttributeSuccess(SqlAsyncEnableOff);
            case SqlAttrDisconnectBehavior:
                return ResponseFactory.AttributeSuccess(SqlDriverNoprompt);
            case SqlAttrAutoIpd:
                return ResponseFactory.AttributeSuccess(0);
            case SqlAttrMetadataId:
                return ResponseFactory.AttributeFailure(
                    "HYC00", "metadata identifiers are not implemented");
            case SqlAttrTrace:
            case SqlAttrTracefile:
            case SqlAttrTranslateLib:
            case SqlAttrTranslateOption:
            case SqlAttrOdbcCursors:
            case SqlAttrEnlistInDtc:
            case SqlAttrEnlistInXa:
                return ResponseFactory.AttributeFailure(
                    "HYC00",
                    "this attribute is managed by the Driver Manager or the environment");
            default:
                return ResponseFactory.AttributeFailure(
                    "HY092", "invalid attribute/option identifier");
        }
    }
}
