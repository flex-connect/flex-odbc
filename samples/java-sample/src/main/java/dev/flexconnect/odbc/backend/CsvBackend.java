package dev.flexconnect.odbc.backend;

import dev.flexconnect.odbc.backend.seam.BackendException;
import dev.flexconnect.odbc.backend.seam.Connection;
import dev.flexconnect.odbc.backend.seam.InfoValue;
import dev.flexconnect.odbc.backend.seam.QueryResult;
import dev.flexconnect.odbc.backend.seam.Statement;
import dev.flexconnect.odbc.controller.SessionBackend;
import dev.flexconnect.odbc.data.CsvDataSource;
import dev.flexconnect.odbc.model.CancelToken;
import dev.flexconnect.odbc.model.ColumnCatalog;
import dev.flexconnect.odbc.model.ColumnFilters;
import dev.flexconnect.odbc.model.ColumnPrivilegeFilters;
import dev.flexconnect.odbc.model.ColumnPrivilegesCatalog;
import dev.flexconnect.odbc.model.ColumnSpec;
import dev.flexconnect.odbc.model.DataCell;
import dev.flexconnect.odbc.model.DataPage;
import dev.flexconnect.odbc.model.DataRow;
import dev.flexconnect.odbc.model.ForeignKeyCatalog;
import dev.flexconnect.odbc.model.ForeignKeyFilters;
import dev.flexconnect.odbc.model.ParameterSubstitution;
import dev.flexconnect.odbc.model.ParameterSubstitutionException;
import dev.flexconnect.odbc.model.PrimaryKeyCatalog;
import dev.flexconnect.odbc.model.PrimaryKeyFilters;
import dev.flexconnect.odbc.model.ProcedureColumnsCatalog;
import dev.flexconnect.odbc.model.ProcedureColumnsFilters;
import dev.flexconnect.odbc.model.ProceduresCatalog;
import dev.flexconnect.odbc.model.ProceduresFilters;
import dev.flexconnect.odbc.model.QueryCatalog;
import dev.flexconnect.odbc.model.QueryEvaluator;
import dev.flexconnect.odbc.model.QueryNormalizer;
import dev.flexconnect.odbc.model.QuerySelection;
import dev.flexconnect.odbc.model.ResultSchema;
import dev.flexconnect.odbc.model.RowCursor;
import dev.flexconnect.odbc.model.SampleData;
import dev.flexconnect.odbc.model.SpecialColumnFilters;
import dev.flexconnect.odbc.model.SpecialColumnsCatalog;
import dev.flexconnect.odbc.model.StatisticsCatalog;
import dev.flexconnect.odbc.model.StatisticsFilters;
import dev.flexconnect.odbc.model.TableCatalog;
import dev.flexconnect.odbc.model.TableFilters;
import dev.flexconnect.odbc.model.TablePrivilegeFilters;
import dev.flexconnect.odbc.model.TablePrivilegesCatalog;
import dev.flexconnect.odbc.proto.AttributeResponse;
import dev.flexconnect.odbc.proto.AuthMaterial;
import dev.flexconnect.odbc.proto.Cell;
import dev.flexconnect.odbc.proto.Column;
import dev.flexconnect.odbc.proto.DescribeParamResponse;
import dev.flexconnect.odbc.proto.GetInfoResponse;
import dev.flexconnect.odbc.proto.OAuth2Auth;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.proto.Page;
import dev.flexconnect.odbc.proto.Parameter;
import dev.flexconnect.odbc.proto.RefreshAuthResponse;
import dev.flexconnect.odbc.proto.Row;
import dev.flexconnect.odbc.proto.SetPosOperation;
import dev.flexconnect.odbc.proto.SetPosRequest;
import dev.flexconnect.odbc.proto.SetPosValue;
import dev.flexconnect.odbc.view.ResponseFactory;
import dev.flexconnect.odbc.view.ResultProjection;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * A backend that answers the fixture queries from the source CSVs. The wire
 * surface and its SQLSTATE policy are shared; a subclass such as
 * {@link H2Backend} replaces the query-evaluation hook and the sample name
 * without changing the wire behavior.
 */
public class CsvBackend implements SessionBackend {
    private static final int SQL_ATTR_ODBC_VERSION = 200;

    @Override
    public boolean supportsSetPos() {
        return true;
    }

    // The forwarded statement attribute identifiers and discrete values the
    // sample policy recognizes (ADR 0012 decision 3).
    private static final int SQL_ATTR_NOSCAN = 2;
    private static final int SQL_ATTR_MAX_LENGTH = 3;
    private static final int SQL_ATTR_ASYNC_ENABLE = 4;
    private static final int SQL_ATTR_KEYSET_SIZE = 8;
    private static final int SQL_ATTR_SIMULATE_CURSOR = 10;
    private static final int SQL_ATTR_USE_BOOKMARKS = 12;
    private static final int SQL_ATTR_ENABLE_AUTO_IPD = 15;
    private static final int SQL_ATTR_FETCH_BOOKMARK_PTR = 16;
    private static final int SQL_ATTR_PARAM_BIND_OFFSET_PTR = 17;
    private static final int SQL_ATTR_PARAM_BIND_TYPE = 18;
    private static final int SQL_ATTR_PARAM_OPERATION_PTR = 19;
    private static final int SQL_ATTR_PARAM_STATUS_PTR = 20;
    private static final int SQL_ATTR_PARAMS_PROCESSED_PTR = 21;
    private static final int SQL_ATTR_PARAMSET_SIZE = 22;
    private static final int SQL_ATTR_ROW_OPERATION_PTR = 24;
    private static final int SQL_ATTR_METADATA_ID = 10014;

    // The forwarded connection attribute identifiers and discrete values the
    // sample policy recognizes (ADR 0012 decision 3).
    private static final int SQL_ATTR_ACCESS_MODE = 101;
    private static final int SQL_ATTR_AUTOCOMMIT = 102;
    private static final int SQL_ATTR_LOGIN_TIMEOUT = 103;
    private static final int SQL_ATTR_TRACE = 104;
    private static final int SQL_ATTR_TRACEFILE = 105;
    private static final int SQL_ATTR_TRANSLATE_LIB = 106;
    private static final int SQL_ATTR_TRANSLATE_OPTION = 107;
    private static final int SQL_ATTR_TXN_ISOLATION = 108;
    private static final int SQL_ATTR_CURRENT_CATALOG = 109;
    private static final int SQL_ATTR_ODBC_CURSORS = 110;
    private static final int SQL_ATTR_QUIET_MODE = 111;
    private static final int SQL_ATTR_PACKET_SIZE = 112;
    private static final int SQL_ATTR_CONNECTION_TIMEOUT = 113;
    private static final int SQL_ATTR_DISCONNECT_BEHAVIOR = 114;
    private static final int SQL_ATTR_ENLIST_IN_DTC = 1207;
    private static final int SQL_ATTR_ENLIST_IN_XA = 1208;
    private static final int SQL_ATTR_AUTO_IPD = 10001;

    private static final long SQL_MODE_READ_WRITE = 0;
    private static final long SQL_MODE_READ_ONLY = 1;
    private static final long SQL_AUTOCOMMIT_OFF = 0;
    private static final long SQL_AUTOCOMMIT_ON = 1;
    private static final long SQL_TXN_READ_UNCOMMITTED = 1;
    private static final long SQL_TXN_READ_COMMITTED = 2;
    private static final long SQL_TXN_REPEATABLE_READ = 4;
    private static final long SQL_TXN_SERIALIZABLE = 8;
    private static final long SQL_DRIVER_NOPROMPT = 0;
    private static final long SQL_DRIVER_COMPLETE = 1;
    private static final long SQL_DRIVER_PROMPT = 2;
    private static final long SQL_DRIVER_COMPLETE_REQUIRED = 3;

    private static final long SQL_NOSCAN_OFF = 0;
    private static final long SQL_NOSCAN_ON = 1;
    private static final long SQL_ASYNC_ENABLE_OFF = 0;
    private static final long SQL_ASYNC_ENABLE_ON = 1;
    private static final long SQL_UB_OFF = 0;
    private static final long SQL_UB_ON = 1;
    private static final long SQL_UB_VARIABLE = 2;

    private final QueryEvaluator evaluator;
    // The token the current request observes between scanned rows.
    private CancelToken cancel = CancelToken.never();
    private final Map<Long, Boolean> connections = new HashMap<>();
    private final Map<Key, RowCursor> cursors = new HashMap<>();
    private final Map<Key, String> prepared = new HashMap<>();
    // The original text of a successful direct execute, before parameter
    // substitution, kept while its cursor is live for describeParam.
    private final Map<Key, String> directExecuted = new HashMap<>();
    // The remaining result sets and row counts of an executed batch, in order.
    // The first result was returned by the execute itself.
    private final Map<Key, List<BatchItem>> batchResults = new HashMap<>();
    // The one statement on a connection with results pending
    // (SQL_MAX_CONCURRENT_ACTIVITIES is 1).
    private final Map<Long, Long> activeStatement = new HashMap<>();
    // Connections on which `set nocount on` suppresses affected-row counts.
    private final Set<Long> nocount = new HashSet<>();
    // The access token held per open connection after a refresh.
    private final Map<Long, HeldToken> tokens = new HashMap<>();

    /** The allow_ui value acknowledged from each connection's integrated marker. */
    private final Map<Long, Boolean> integratedAllowUi = new HashMap<>();
    // Forwarded statement attribute values stored by the sample policy, keyed
    // by statement and raw SQL_ATTR_* identifier.
    private final Map<Key, Map<Integer, Long>> statementAttributes = new HashMap<>();
    // Forwarded connection attribute values, created with the connection and
    // cleared by freeConnect; it survives connect and disconnect.
    private final Map<Long, ConnectionAttributeStore> connectionAttributes = new HashMap<>();
    private long nextConnectionId = 1;

    /** The per-connection forwarded attribute store. */
    private static final class ConnectionAttributeStore {
        private final Map<Integer, Long> integers = new HashMap<>();
        private String catalog;
    }

    /**
     * One remaining batch result: a statement to evaluate when it is reached
     * ({@code query} non-null), or a row-count-only searched DML.
     */
    private record BatchItem(String query, long affectedRows) {
        static BatchItem ofSelect(String query) {
            return new BatchItem(query, 0);
        }

        static BatchItem ofCount(long affectedRows) {
            return new BatchItem(null, affectedRows);
        }

        boolean isCount() {
            return query == null;
        }
    }

    protected CsvBackend(SampleData data) {
        this.evaluator = new QueryEvaluator(data);
    }

    /**
     * Evaluate one catalog query. The CSV default scans the loaded fixture and
     * ignores {@code sql}; a subclass may execute {@code sql} through another
     * data source. A null return means the evaluation was cancelled.
     */
    protected QuerySelection evaluate(
            QueryCatalog.Spec spec, String sql, CancelToken cancel)
            throws BackendException {
        return evaluator.evaluate(spec, cancel);
    }

    /** The DBMS name this backend reports for wire {@code getInfo} type 17. */
    protected String sampleName() {
        return "flex-odbc CSV sample";
    }

    /** Load from {@code FLEX_ODBC_SAMPLE_DATA} at startup. */
    public static CsvBackend loadFromEnvironment() {
        return new CsvBackend(CsvDataSource.loadFromEnvironment());
    }

    /** Load from an explicit directory (also used by unit tests). */
    public static CsvBackend load(Path directory) {
        return new CsvBackend(CsvDataSource.load(directory));
    }

    /** Build over explicit data (unit tests). */
    static CsvBackend fromData(SampleData data) {
        return new CsvBackend(data);
    }

    @Override
    public void setCancel(CancelToken cancel) {
        this.cancel = cancel;
    }

    @Override
    public OperationResponse allocEnv() {
        return ResponseFactory.success(0);
    }

    @Override
    public OperationResponse freeEnv() {
        connections.clear();
        cursors.clear();
        prepared.clear();
        directExecuted.clear();
        batchResults.clear();
        activeStatement.clear();
        nocount.clear();
        statementAttributes.clear();
        connectionAttributes.clear();
        HeldToken.clearAll(tokens);
        return ResponseFactory.success(0);
    }

    @Override
    public OperationResponse setEnvAttr(int attribute, long value) {
        if (attribute != SQL_ATTR_ODBC_VERSION) {
            return ResponseFactory.failure("HY092", "unsupported environment attribute");
        }
        if (value != 2 && value != 3) {
            return ResponseFactory.failure("HY024", "invalid SQL_ATTR_ODBC_VERSION value");
        }
        return ResponseFactory.success(0);
    }

    @Override
    public OperationResponse allocConnect() {
        long connectionId = nextConnectionId;
        nextConnectionId++;
        connections.put(connectionId, Boolean.FALSE);
        connectionAttributes.put(connectionId, new ConnectionAttributeStore());
        return ResponseFactory.success(connectionId);
    }

    @Override
    public Connection connect(String connectionString) throws BackendException {
        long connectionId = requireSuccess(allocConnect()).getConnectionId();
        try {
            requireSuccess(connect(connectionId, connectionString));
        } catch (BackendException error) {
            freeConnect(connectionId);
            throw error;
        }
        return new SeamConnection(this, connectionId);
    }

    @Override
    public OperationResponse connect(
            long connectionId, String connectionString, AuthMaterial auth) {
        if (!connections.containsKey(connectionId)) {
            return ResponseFactory.failure("HY000", "unknown connection id");
        }
        if (auth != null) {
            String error = validateMaterial(auth);
            if (error != null) {
                return ResponseFactory.failure("HY000", error);
            }
            if (auth.getKindCase() != AuthMaterial.KindCase.ANONYMOUS
                    && auth.getKindCase() != AuthMaterial.KindCase.BASIC
                    && auth.getKindCase() != AuthMaterial.KindCase.INTEGRATED) {
                return ResponseFactory.failure(
                    "28000",
                    "the sample accepts only anonymous, Basic, or integrated authentication");
            }
            if (auth.getKindCase() == AuthMaterial.KindCase.INTEGRATED) {
                // Recorded only: the CSV backend never prompts or runs SSPI.
                integratedAllowUi.put(connectionId, auth.getIntegrated().getAllowUi());
            }
            connections.put(connectionId, Boolean.TRUE);
            return ResponseFactory.success(connectionId);
        }
        if (connectionString == null || connectionString.isBlank()) {
            return ResponseFactory.failure("08001", "the connection string is empty");
        }
        if (connectionString.contains("FAIL")) {
            return ResponseFactory.failure(
                "28000",
                "the CSV backend rejects connection strings containing FAIL");
        }
        connections.put(connectionId, Boolean.TRUE);
        return ResponseFactory.success(connectionId);
    }

    /** Validate a received material exactly as the wire-shape rules do. */
    private static String validateMaterial(AuthMaterial material) {
        switch (material.getKindCase()) {
            case KIND_NOT_SET:
                return "auth material carries no kind";
            case ANONYMOUS:
                return null;
            case BASIC:
                return material.getBasic().getUser().isEmpty()
                    ? "Basic.user is empty" : null;
            case UID_ONLY:
                return material.getUidOnly().getUser().isEmpty()
                    ? "UidOnly.user is empty" : null;
            case BEARER:
                return material.getBearer().getToken().isEmpty()
                    ? "Bearer.token is empty" : null;
            case API_KEY:
                return material.getApiKey().getValue().isEmpty()
                    ? "ApiKey.value is empty" : null;
            case INTEGRATED:
                // The marker is acknowledged, not authenticated: no SSPI.
                return null;
            case OAUTH2:
                if (material.getOauth2().getAccessToken().isEmpty()) {
                    return "OAuth2.access_token is empty";
                }
                if (material.getOauth2().getTokenType().isEmpty()) {
                    return "OAuth2.token_type is empty";
                }
                if (!material.getOauth2().getTokenType().equalsIgnoreCase("Bearer")) {
                    return "OAuth2.token_type is not Bearer";
                }
                return null;
            default:
                return "auth material carries an unknown kind";
        }
    }

    @Override
    public OperationResponse disconnect(long connectionId) {
        if (Boolean.TRUE.equals(connections.get(connectionId))) {
            connections.put(connectionId, Boolean.FALSE);
            dropCursors(connectionId);
            dropPrepared(connectionId);
            dropDirectExecuted(connectionId);
            dropBatchResults(connectionId);
            dropStatementAttributes(connectionId);
            activeStatement.remove(connectionId);
            nocount.remove(connectionId);
            dropToken(connectionId);
            integratedAllowUi.remove(connectionId);
            return ResponseFactory.success(connectionId);
        }
        return ResponseFactory.failure("08003", "connection not open");
    }

    @Override
    public OperationResponse freeConnect(long connectionId) {
        connections.remove(connectionId);
        dropCursors(connectionId);
        dropPrepared(connectionId);
        dropDirectExecuted(connectionId);
        dropBatchResults(connectionId);
        dropStatementAttributes(connectionId);
        activeStatement.remove(connectionId);
        nocount.remove(connectionId);
        connectionAttributes.remove(connectionId);
        dropToken(connectionId);
        integratedAllowUi.remove(connectionId);
        return ResponseFactory.success(connectionId);
    }

    @Override
    public RefreshAuthResponse refreshAuth(long connectionId, OAuth2Auth auth) {
        boolean connected = Boolean.TRUE.equals(connections.get(connectionId));
        HeldToken.RefreshOutcome outcome =
                HeldToken.apply(connected, connectionId, auth, tokens);
        if (!outcome.success()) {
            return ResponseFactory.refreshAuthFailure(
                    outcome.sqlState(), outcome.errorMessage());
        }
        return ResponseFactory.refreshAuthSuccess();
    }

    /** Drop and zeroize a connection's held token. */
    private void dropToken(long connectionId) {
        HeldToken token = tokens.remove(connectionId);
        if (token != null) {
            token.clear();
        }
    }

    /** The held token for a connection; used by tests. */
    HeldToken heldToken(long connectionId) {
        return tokens.get(connectionId);
    }

    /** The recorded integrated allow_ui value; used by tests. */
    public Boolean integratedAllowUi(long connectionId) {
        return integratedAllowUi.get(connectionId);
    }

    @Override
    public OperationResponse freeCursor(long connectionId, long statementId) {
        // A cursor close discards the cursor and pending results but keeps the
        // prepared text, retained direct-execute text, and attributes.
        cursors.remove(new Key(connectionId, statementId));
        batchResults.remove(new Key(connectionId, statementId));
        deactivate(connectionId, statementId);
        return ResponseFactory.success(connectionId);
    }

    @Override
    public OperationResponse freeStmt(long connectionId, long statementId) {
        cursors.remove(new Key(connectionId, statementId));
        batchResults.remove(new Key(connectionId, statementId));
        prepared.remove(new Key(connectionId, statementId));
        directExecuted.remove(new Key(connectionId, statementId));
        statementAttributes.remove(new Key(connectionId, statementId));
        deactivate(connectionId, statementId);
        return ResponseFactory.success(connectionId);
    }

    @Override
    public AttributeResponse setAttribute(
            long connectionId, long statementId, int attribute, Long integer) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.attributeFailure("08003", "connection not open");
        }
        if (integer == null) {
            return ResponseFactory.attributeFailure("HY024", "invalid attribute value");
        }
        Map<Integer, Long> store = statementAttributes.computeIfAbsent(
                new Key(connectionId, statementId), key -> new HashMap<>());
        return setAttributePolicy(store, attribute, integer);
    }

    @Override
    public AttributeResponse getAttribute(
            long connectionId, long statementId, int attribute) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.attributeFailure("08003", "connection not open");
        }
        Map<Integer, Long> store = statementAttributes.getOrDefault(
                new Key(connectionId, statementId), Map.of());
        return getAttributePolicy(store, attribute);
    }

    @Override
    public AttributeResponse setConnectionAttribute(
            long connectionId, int attribute, Long integer, String text) {
        ConnectionAttributeStore store = connectionAttributes.get(connectionId);
        if (store == null) {
            return ResponseFactory.attributeFailure("HY000", "unknown connection id");
        }
        return setConnectionAttributePolicy(store, attribute, integer, text);
    }

    @Override
    public AttributeResponse getConnectionAttribute(long connectionId, int attribute) {
        ConnectionAttributeStore store = connectionAttributes.get(connectionId);
        if (store == null) {
            return ResponseFactory.attributeFailure("HY000", "unknown connection id");
        }
        return getConnectionAttributePolicy(store, attribute);
    }

    @Override
    public OperationResponse prepare(long connectionId, long statementId, String query) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        // A new statement operation replaces the statement's catalog cursor.
        cursors.remove(new Key(connectionId, statementId));
        // A prepared batch reports the first statement's metadata; the
        // remaining statements run when SQLMoreResults advances.
        List<String> statements = splitStatements(query);
        String first = statements.isEmpty() ? query : statements.get(0);
        QueryCatalog.Spec selected = QueryCatalog.lookup(QueryNormalizer.normalize(first));
        prepared.put(new Key(connectionId, statementId), query);

        // A non-query prepares without a result set, and unknown SQL also
        // succeeds with no metadata because validation is deferred to execute.
        if (selected == null
            || selected.kind() == QueryCatalog.Kind.NON_QUERY
            || QueryCatalog.isSearchedDml(selected.kind())) {
            return ResponseFactory.success(connectionId);
        }
        return ResponseFactory.successWithResult(
            connectionId, ResultProjection.toResult(selected.schema()));
    }

    @Override
    public DescribeParamResponse describeParam(
            long connectionId, long statementId, int parameterNumber) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.describeParamFailure("08003", "connection not open");
        }
        String query = prepared.get(new Key(connectionId, statementId));
        if (query == null) {
            query = directExecuted.get(new Key(connectionId, statementId));
        }
        if (query == null) {
            return ResponseFactory.describeParamFailure("HY010", "statement is not prepared");
        }
        int markers = parameterMarkerCount(query);
        if (parameterNumber < 1 || parameterNumber > markers) {
            return ResponseFactory.describeParamFailure("07009", "invalid parameter number");
        }
        // The fixture database has no parameter metadata, so report the same
        // deterministic shape as the mock: VARCHAR(10 * n), nullable.
        return ResponseFactory.describeParamMetadata(12, 10L * parameterNumber, 0, 1);
    }

    @Override
    public OperationResponse execDirect(
            long connectionId,
            long statementId,
            String query,
            List<Parameter> parameters,
            int maxRows,
            boolean staticCursor,
            long rowLimit) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        Key key = new Key(connectionId, statementId);
        String substituted;
        try {
            substituted = ParameterSubstitution.substitute(query, parameters);
        } catch (ParameterSubstitutionException error) {
            // A failed substitution replaces the statement's prepared and
            // retained text, before any scan observes the cancel token.
            prepared.remove(key);
            directExecuted.remove(key);
            return ResponseFactory.failure(error.getSqlState(), error.getMessage());
        }
        String normalized = QueryNormalizer.normalize(substituted);
        List<String> statements = splitStatements(substituted);
        if (statements.size() > 1) {
            OperationResponse reply =
                executeBatch(connectionId, statementId, statements, maxRows);
            if (reply.getSuccess()) {
                prepared.remove(key);
                directExecuted.put(key, query);
            }
            return ParameterSubstitution.attachOutputParameters(reply, query, parameters);
        }
        QueryCatalog.Spec selected = QueryCatalog.lookup(normalized);
        if (selected == null) {
            batchResults.remove(key);
            prepared.remove(key);
            directExecuted.remove(key);
            return ResponseFactory.failure("HYC00", "unknown query");
        }
        // A searched DML reports its affected-row outcome, or NO_DATA when no
        // row matched; its cursor is replaced by no result.
        if (selected.kind() == QueryCatalog.Kind.AFFECTED_ROWS) {
            batchResults.remove(key);
            prepared.remove(key);
            cursors.remove(key);
            deactivate(connectionId, statementId);
            directExecuted.put(key, query);
            return ParameterSubstitution.attachOutputParameters(
                nocount.contains(connectionId)
                    ? ResponseFactory.successWithUnavailableAffectedRows(connectionId)
                    : ResponseFactory.successWithAffectedRows(
                        connectionId, selected.affectedRows()),
                query,
                parameters);
        }
        if (selected.kind() == QueryCatalog.Kind.NO_ROWS_AFFECTED) {
            batchResults.remove(key);
            prepared.remove(key);
            cursors.remove(key);
            deactivate(connectionId, statementId);
            return ResponseFactory.noData(connectionId);
        }
        // A non-query succeeds without a result set or page; its cursor is
        // replaced by no result, so it releases the connection's slot.
        if (selected.kind() == QueryCatalog.Kind.NON_QUERY) {
            batchResults.remove(key);
            prepared.remove(key);
            cursors.remove(key);
            deactivate(connectionId, statementId);
            if (normalized.equals("set nocount on")) {
                nocount.add(connectionId);
            }
            directExecuted.put(key, query);
            return ParameterSubstitution.attachOutputParameters(
                ResponseFactory.success(connectionId), query, parameters);
        }
        if (isBusy(connectionId, statementId)) {
            return busyFailure();
        }
        // Scan and build the page before replacing any statement state, so a
        // cancel leaves the prior cursor and text untouched.
        QuerySelection selection;
        try {
            selection = evaluate(selected, substituted, cancel);
        } catch (BackendException error) {
            return ResponseFactory.failure(error.sqlState(), error.getMessage());
        }
        if (selection == null) {
            return ResponseFactory.cancelled();
        }
        RowCursor cursor = new RowCursor(selection.rows());
        if (staticCursor) {
            cursor.truncate(rowLimit);
        }
        DataPage page = staticCursor
            ? cursor.tryTakeStaticPage(maxRows, 0, cursor.rowCount(), cancel)
            : cursor.tryTakePage(maxRows, cancel);
        if (page == null) {
            return ResponseFactory.cancelled();
        }
        // A direct execution replaces the statement's catalog cursor.
        batchResults.remove(key);
        prepared.remove(key);
        cursors.remove(key);
        activate(connectionId, statementId);
        cursors.put(key, cursor);
        directExecuted.put(key, query);
        return ParameterSubstitution.attachOutputParameters(
            ResponseFactory.success(
                connectionId,
                ResultProjection.toResult(selection.schema()),
                ResultProjection.toPage(page)),
            query,
            parameters);
    }

    @Override
    public OperationResponse execute(
            long connectionId,
            long statementId,
            List<Parameter> parameters,
            int maxRows,
            boolean staticCursor,
            long rowLimit) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        String query = prepared.get(new Key(connectionId, statementId));
        if (query == null) {
            return ResponseFactory.failure("HY010", "statement is not prepared");
        }
        String substituted;
        try {
            substituted = ParameterSubstitution.substitute(query, parameters);
        } catch (ParameterSubstitutionException error) {
            return ResponseFactory.failure(error.getSqlState(), error.getMessage());
        }
        Key key = new Key(connectionId, statementId);
        // Executing the prepared statement replaces the statement's catalog
        // cursor, including when the statement is a non-query.
        String normalized = QueryNormalizer.normalize(substituted);
        List<String> statements = splitStatements(substituted);
        if (statements.size() > 1) {
            return ParameterSubstitution.attachOutputParameters(
                executeBatch(connectionId, statementId, statements, maxRows),
                query,
                parameters);
        }
        QueryCatalog.Spec selected = QueryCatalog.lookup(normalized);
        if (selected == null) {
            batchResults.remove(key);
            cursors.remove(key);
            return ResponseFactory.failure("HYC00", "unknown query");
        }
        // A searched DML reports its affected-row outcome, or NO_DATA when no
        // row matched; the prepared query is kept for re-execution.
        if (selected.kind() == QueryCatalog.Kind.AFFECTED_ROWS) {
            batchResults.remove(key);
            cursors.remove(key);
            deactivate(connectionId, statementId);
            return ParameterSubstitution.attachOutputParameters(
                nocount.contains(connectionId)
                    ? ResponseFactory.successWithUnavailableAffectedRows(connectionId)
                    : ResponseFactory.successWithAffectedRows(
                        connectionId, selected.affectedRows()),
                query,
                parameters);
        }
        if (selected.kind() == QueryCatalog.Kind.NO_ROWS_AFFECTED) {
            batchResults.remove(key);
            cursors.remove(key);
            deactivate(connectionId, statementId);
            return ResponseFactory.noData(connectionId);
        }
        // A non-query and an empty statement succeed without a result or page;
        // the prepared query is kept for a later re-execution.
        if (selected.kind() == QueryCatalog.Kind.NON_QUERY
            || selected.kind() == QueryCatalog.Kind.EMPTY) {
            batchResults.remove(key);
            cursors.remove(key);
            deactivate(connectionId, statementId);
            if (normalized.equals("set nocount on")) {
                nocount.add(connectionId);
            }
            return ParameterSubstitution.attachOutputParameters(
                ResponseFactory.success(connectionId), query, parameters);
        }
        if (isBusy(connectionId, statementId)) {
            return busyFailure();
        }
        // Scan and build the page before replacing the cursor, so a cancel
        // leaves the prior cursor and prepared text untouched.
        QuerySelection selection;
        try {
            selection = evaluate(selected, substituted, cancel);
        } catch (BackendException error) {
            return ResponseFactory.failure(error.sqlState(), error.getMessage());
        }
        if (selection == null) {
            return ResponseFactory.cancelled();
        }
        RowCursor cursor = new RowCursor(selection.rows());
        if (staticCursor) {
            cursor.truncate(rowLimit);
        }
        DataPage page = staticCursor
            ? cursor.tryTakeStaticPage(maxRows, 0, cursor.rowCount(), cancel)
            : cursor.tryTakePage(maxRows, cancel);
        if (page == null) {
            return ResponseFactory.cancelled();
        }
        batchResults.remove(key);
        cursors.remove(key);
        activate(connectionId, statementId);
        cursors.put(key, cursor);
        return ParameterSubstitution.attachOutputParameters(
            ResponseFactory.success(
                connectionId,
                ResultProjection.toResult(selection.schema()),
                ResultProjection.toPage(page)),
            query,
            parameters);
    }

    @Override
    public OperationResponse fetch(
            long connectionId,
            long statementId,
            int maxRows,
            long startRow,
            long bookmark,
            long bookmarkOffset) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        RowCursor cursor = cursors.get(new Key(connectionId, statementId));
        DataPage page;
        if (cursor == null) {
            page = DataPage.EMPTY;
        } else {
            long total = cursor.rowCount();
            if (bookmark != 0 && (bookmark < 0 || bookmark > total)) {
                return ResponseFactory.failure("HY111", "invalid bookmark value");
            }
            if (bookmark != 0) {
                long target;
                try {
                    target = Math.addExact(bookmark, bookmarkOffset);
                } catch (ArithmeticException overflow) {
                    target = bookmarkOffset > 0 ? Long.MAX_VALUE : Long.MIN_VALUE;
                }
                if (target < 1) {
                    page = new DataPage(List.of(), false, 0, total);
                } else if (target > total) {
                    page = new DataPage(List.of(), false, target, total);
                } else {
                    page = cursor.tryTakeStaticPage(maxRows, target, total, cancel);
                }
            } else if (startRow > 0) {
                page = cursor.tryTakeStaticPage(maxRows, startRow, total, cancel);
            } else {
                page = cursor.tryTakePage(maxRows, cancel);
            }
        }
        if (page == null) {
            return ResponseFactory.cancelled();
        }
        return ResponseFactory.successWithPage(connectionId, ResultProjection.toPage(page));
    }

    @Override
    public OperationResponse setPos(
            long connectionId, long statementId, SetPosRequest request) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        RowCursor cursor = cursors.get(new Key(connectionId, statementId));
        if (cursor == null) {
            return ResponseFactory.failure("HY010", "statement has no cursor");
        }
        if (request.getRowNumber() == 0) {
            return ResponseFactory.failure("HY109", "row number 0 is not a positioned row");
        }
        if (cursor.row(request.getRowNumber()) == null) {
            return ResponseFactory.failure("HY109", "row number is beyond the snapshot");
        }
        if (cursor.isDeleted(request.getRowNumber())) {
            return ResponseFactory.failure("HY109", "the target row was deleted");
        }
        SetPosOperation operation = request.getOperation();
        if (operation == SetPosOperation.SET_POS_OPERATION_REFRESH) {
            DataRow row = cursor.row(request.getRowNumber());
            DataPage page = new DataPage(
                List.of(row), false, request.getRowNumber(), cursor.rowCount());
            return ResponseFactory.successWithPage(connectionId, ResultProjection.toPage(page));
        }
        if (operation == SetPosOperation.SET_POS_OPERATION_UPDATE) {
            for (SetPosValue value : request.getValuesList()) {
                if (value.getColumn() == 0) {
                    return ResponseFactory.failure("HY090", "invalid column number");
                }
                DataCell cell = value.hasValue()
                    ? ResultProjection.toDataCell(value.getValue())
                    : new DataCell.NullCell();
                if (!cursor.setCell(
                        request.getRowNumber(), (int) value.getColumn() - 1, cell)) {
                    return ResponseFactory.failure("HY090", "invalid column number");
                }
            }
            return ResponseFactory.success(connectionId);
        }
        if (operation == SetPosOperation.SET_POS_OPERATION_DELETE) {
            cursor.markDeleted(request.getRowNumber());
            return ResponseFactory.success(connectionId);
        }
        return ResponseFactory.failure("HY092", "invalid SQLSetPos operation");
    }

    @Override
    public OperationResponse moreResults(long connectionId, long statementId, int maxRows) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        Key key = new Key(connectionId, statementId);
        List<BatchItem> items = batchResults.get(key);
        if (items == null || items.isEmpty()) {
            // No batch remains (a single-statement execute or an exhausted
            // batch). The statement releases the connection's slot.
            batchResults.remove(key);
            cursors.remove(key);
            deactivate(connectionId, statementId);
            return ResponseFactory.noData(connectionId);
        }
        BatchItem item = items.get(0);
        boolean exhausted = items.size() == 1;
        OperationResponse reply;
        if (item.isCount()) {
            items.remove(0);
            // Advancing discards the current result set and its fetch state.
            cursors.remove(key);
            reply = nocount.contains(connectionId)
                ? ResponseFactory.successWithUnavailableAffectedRows(connectionId)
                : ResponseFactory.successWithAffectedRows(connectionId, item.affectedRows());
        } else {
            QueryCatalog.Spec spec = QueryCatalog.lookup(QueryNormalizer.normalize(item.query()));
            if (spec == null) {
                return ResponseFactory.failure("HYC00", "unknown query");
            }
            // Build the next result before consuming the batch item, so a
            // cancel leaves the prior result and the batch untouched.
            QuerySelection selection;
            try {
                selection = evaluate(spec, item.query(), cancel);
            } catch (BackendException error) {
                return ResponseFactory.failure(error.sqlState(), error.getMessage());
            }
            if (selection == null) {
                return ResponseFactory.cancelled();
            }
            RowCursor cursor = new RowCursor(selection.rows());
            DataPage page = cursor.tryTakePage(maxRows, cancel);
            if (page == null) {
                return ResponseFactory.cancelled();
            }
            items.remove(0);
            // Advancing discards the current result set and its fetch state.
            cursors.remove(key);
            cursors.put(key, cursor);
            reply = ResponseFactory.success(
                connectionId,
                ResultProjection.toResult(selection.schema()),
                ResultProjection.toPage(page));
        }
        if (exhausted) {
            batchResults.remove(key);
            deactivate(connectionId, statementId);
        }
        return reply;
    }

    @Override
    public OperationResponse getTables(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String table,
            String tableType,
            int maxRows) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        if (isBusy(connectionId, statementId)) {
            return busyFailure();
        }
        RowCursor cursor = new RowCursor(
            TableCatalog.rows(new TableFilters(catalog, schema, table, tableType)));
        DataPage page = cursor.tryTakeCatalogPage(maxRows, cancel);
        if (page == null) {
            return ResponseFactory.cancelled();
        }
        activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.remove(new Key(connectionId, statementId));
        cursors.put(new Key(connectionId, statementId), cursor);
        return ResponseFactory.success(
            connectionId,
            ResultProjection.toResult(TableCatalog.schema()),
            ResultProjection.toPage(page));
    }

    @Override
    public OperationResponse getColumns(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String table,
            String column,
            int maxRows) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        if (isBusy(connectionId, statementId)) {
            return busyFailure();
        }
        RowCursor cursor = new RowCursor(
            ColumnCatalog.rows(new ColumnFilters(catalog, schema, table, column)));
        DataPage page = cursor.tryTakeCatalogPage(maxRows, cancel);
        if (page == null) {
            return ResponseFactory.cancelled();
        }
        activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.remove(new Key(connectionId, statementId));
        cursors.put(new Key(connectionId, statementId), cursor);
        return ResponseFactory.success(
            connectionId,
            ResultProjection.toResult(ColumnCatalog.schema()),
            ResultProjection.toPage(page));
    }

    @Override
    public OperationResponse getPrimaryKeys(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String table,
            int maxRows) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        if (isBusy(connectionId, statementId)) {
            return busyFailure();
        }
        RowCursor cursor = new RowCursor(
            PrimaryKeyCatalog.rows(new PrimaryKeyFilters(catalog, schema, table)));
        DataPage page = cursor.tryTakeCatalogPage(maxRows, cancel);
        if (page == null) {
            return ResponseFactory.cancelled();
        }
        activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.remove(new Key(connectionId, statementId));
        cursors.put(new Key(connectionId, statementId), cursor);
        return ResponseFactory.success(
            connectionId,
            ResultProjection.toResult(PrimaryKeyCatalog.schema()),
            ResultProjection.toPage(page));
    }

    @Override
    public OperationResponse getStatistics(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String table,
            int unique,
            int reserved,
            int maxRows) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        if (isBusy(connectionId, statementId)) {
            return busyFailure();
        }
        RowCursor cursor = new RowCursor(
            StatisticsCatalog.rows(new StatisticsFilters(catalog, schema, table, unique, reserved)));
        DataPage page = cursor.tryTakeCatalogPage(maxRows, cancel);
        if (page == null) {
            return ResponseFactory.cancelled();
        }
        activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.remove(new Key(connectionId, statementId));
        cursors.put(new Key(connectionId, statementId), cursor);
        return ResponseFactory.success(
            connectionId,
            ResultProjection.toResult(StatisticsCatalog.schema()),
            ResultProjection.toPage(page));
    }

    @Override
    public OperationResponse getSpecialColumns(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String table,
            int identifierType,
            int scope,
            int nullable,
            int maxRows) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        if (isBusy(connectionId, statementId)) {
            return busyFailure();
        }
        RowCursor cursor = new RowCursor(
            SpecialColumnsCatalog.rows(new SpecialColumnFilters(
                catalog, schema, table, identifierType, scope, nullable)));
        DataPage page = cursor.tryTakeCatalogPage(maxRows, cancel);
        if (page == null) {
            return ResponseFactory.cancelled();
        }
        activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.remove(new Key(connectionId, statementId));
        cursors.put(new Key(connectionId, statementId), cursor);
        return ResponseFactory.success(
            connectionId,
            ResultProjection.toResult(SpecialColumnsCatalog.schema()),
            ResultProjection.toPage(page));
    }

    @Override
    public OperationResponse getProcedures(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String proc,
            int maxRows) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        if (isBusy(connectionId, statementId)) {
            return busyFailure();
        }
        RowCursor cursor =
            new RowCursor(ProceduresCatalog.rows(new ProceduresFilters(catalog, schema, proc)));
        DataPage page = cursor.tryTakeCatalogPage(maxRows, cancel);
        if (page == null) {
            return ResponseFactory.cancelled();
        }
        activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.remove(new Key(connectionId, statementId));
        cursors.put(new Key(connectionId, statementId), cursor);
        return ResponseFactory.success(
            connectionId,
            ResultProjection.toResult(ProceduresCatalog.schema()),
            ResultProjection.toPage(page));
    }

    @Override
    public OperationResponse getTablePrivileges(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String table,
            int maxRows) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        if (isBusy(connectionId, statementId)) {
            return busyFailure();
        }
        RowCursor cursor = new RowCursor(
            TablePrivilegesCatalog.rows(new TablePrivilegeFilters(catalog, schema, table)));
        DataPage page = cursor.tryTakeCatalogPage(maxRows, cancel);
        if (page == null) {
            return ResponseFactory.cancelled();
        }
        activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.remove(new Key(connectionId, statementId));
        cursors.put(new Key(connectionId, statementId), cursor);
        return ResponseFactory.success(
            connectionId,
            ResultProjection.toResult(TablePrivilegesCatalog.schema()),
            ResultProjection.toPage(page));
    }

    @Override
    public OperationResponse getColumnPrivileges(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String table,
            String column,
            int maxRows) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        if (isBusy(connectionId, statementId)) {
            return busyFailure();
        }
        RowCursor cursor = new RowCursor(
            ColumnPrivilegesCatalog.rows(
                new ColumnPrivilegeFilters(catalog, schema, table, column)));
        DataPage page = cursor.tryTakeCatalogPage(maxRows, cancel);
        if (page == null) {
            return ResponseFactory.cancelled();
        }
        activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.remove(new Key(connectionId, statementId));
        cursors.put(new Key(connectionId, statementId), cursor);
        return ResponseFactory.success(
            connectionId,
            ResultProjection.toResult(ColumnPrivilegesCatalog.schema()),
            ResultProjection.toPage(page));
    }

    @Override
    public OperationResponse getProcedureColumns(
            long connectionId,
            long statementId,
            String catalog,
            String schema,
            String proc,
            String column,
            int maxRows) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        if (isBusy(connectionId, statementId)) {
            return busyFailure();
        }
        RowCursor cursor = new RowCursor(
            ProcedureColumnsCatalog.rows(
                new ProcedureColumnsFilters(catalog, schema, proc, column)));
        DataPage page = cursor.tryTakeCatalogPage(maxRows, cancel);
        if (page == null) {
            return ResponseFactory.cancelled();
        }
        activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.remove(new Key(connectionId, statementId));
        cursors.put(new Key(connectionId, statementId), cursor);
        return ResponseFactory.success(
            connectionId,
            ResultProjection.toResult(ProcedureColumnsCatalog.schema()),
            ResultProjection.toPage(page));
    }

    @Override
    public OperationResponse getForeignKeys(
            long connectionId,
            long statementId,
            String pkCatalog,
            String pkSchema,
            String pkTable,
            String fkCatalog,
            String fkSchema,
            String fkTable,
            int maxRows) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.failure("08003", "connection not open");
        }
        if (isBusy(connectionId, statementId)) {
            return busyFailure();
        }
        RowCursor cursor = new RowCursor(ForeignKeyCatalog.rows(
            new ForeignKeyFilters(pkCatalog, pkSchema, pkTable, fkCatalog, fkSchema, fkTable)));
        DataPage page = cursor.tryTakeCatalogPage(maxRows, cancel);
        if (page == null) {
            return ResponseFactory.cancelled();
        }
        activate(connectionId, statementId);
        // A catalog call replaces the statement's query state.
        prepared.remove(new Key(connectionId, statementId));
        cursors.put(new Key(connectionId, statementId), cursor);
        return ResponseFactory.success(
            connectionId,
            ResultProjection.toResult(ForeignKeyCatalog.schema()),
            ResultProjection.toPage(page));
    }

    @Override
    public GetInfoResponse getInfo(long connectionId, int infoType) {
        if (!Boolean.TRUE.equals(connections.get(connectionId))) {
            return ResponseFactory.infoFailure("08003", "connection not open");
        }
        return switch (infoType) {
            case 17 -> ResponseFactory.infoText(sampleName());
            case 18 -> ResponseFactory.infoText("0.1.0");
            default -> ResponseFactory.infoFailure("HYC00", "unsupported information type");
        };
    }

    /** Count {@code ?} markers with the substitution scan. */
    private static int parameterMarkerCount(String query) {
        return ParameterSubstitution.markerPositions(query).size();
    }

    /**
     * Split an executed batch at semicolons. The fixture batches contain no
     * semicolon inside a literal, quoted identifier, or comment.
     */
    private static List<String> splitStatements(String query) {
        List<String> statements = new ArrayList<>();
        for (String statement : query.split(";")) {
            String trimmed = statement.trim();
            if (!trimmed.isEmpty()) {
                statements.add(trimmed);
            }
        }
        return statements;
    }

    /**
     * Classify the non-first statements of a batch into the results
     * {@link #moreResults} serves in order. Unknown SQL is null.
     */
    private static List<BatchItem> planBatch(List<String> statements) {
        List<BatchItem> items = new ArrayList<>();
        for (int index = 1; index < statements.size(); index++) {
            QueryCatalog.Spec spec =
                QueryCatalog.lookup(QueryNormalizer.normalize(statements.get(index)));
            if (spec == null) {
                return null;
            }
            switch (spec.kind()) {
                case AFFECTED_ROWS:
                    items.add(BatchItem.ofCount(
                        spec.affectedRows() == null ? 0 : spec.affectedRows()));
                    break;
                // A searched DML that matched no rows still advances with
                // SQL_SUCCESS in a batch; SQLRowCount reports SQL_NO_DATA.
                case NO_ROWS_AFFECTED:
                case NON_QUERY:
                case EMPTY:
                    items.add(BatchItem.ofCount(0));
                    break;
                default:
                    items.add(BatchItem.ofSelect(statements.get(index)));
                    break;
            }
        }
        return items;
    }

    /**
     * Execute a multi-statement batch: return the first result and retain the
     * rest for {@link #moreResults}.
     */
    private OperationResponse executeBatch(
            long connectionId, long statementId, List<String> statements, int maxRows) {
        if (isBusy(connectionId, statementId)) {
            return busyFailure();
        }
        List<BatchItem> items = planBatch(statements);
        if (items == null) {
            return ResponseFactory.failure("HYC00", "unknown query");
        }
        QueryCatalog.Spec spec = QueryCatalog.lookup(QueryNormalizer.normalize(statements.get(0)));
        if (spec == null) {
            return ResponseFactory.failure("HYC00", "unknown query");
        }
        Key key = new Key(connectionId, statementId);
        switch (spec.kind()) {
            case AFFECTED_ROWS:
                cursors.remove(key);
                batchResults.put(key, items);
                activate(connectionId, statementId);
                return nocount.contains(connectionId)
                    ? ResponseFactory.successWithUnavailableAffectedRows(connectionId)
                    : ResponseFactory.successWithAffectedRows(
                        connectionId, spec.affectedRows() == null ? 0 : spec.affectedRows());
            case NO_ROWS_AFFECTED:
                cursors.remove(key);
                batchResults.put(key, items);
                activate(connectionId, statementId);
                return ResponseFactory.noData(connectionId);
            case NON_QUERY:
            case EMPTY:
                cursors.remove(key);
                batchResults.put(key, items);
                activate(connectionId, statementId);
                return ResponseFactory.success(connectionId);
            default:
                break;
        }
        // Scan and build the first page before opening the batch, so a cancel
        // leaves the prior cursor and batch state untouched.
        QuerySelection selection;
        try {
            selection = evaluate(spec, statements.get(0), cancel);
        } catch (BackendException error) {
            return ResponseFactory.failure(error.sqlState(), error.getMessage());
        }
        if (selection == null) {
            return ResponseFactory.cancelled();
        }
        RowCursor cursor = new RowCursor(selection.rows());
        DataPage page = cursor.tryTakePage(maxRows, cancel);
        if (page == null) {
            return ResponseFactory.cancelled();
        }
        cursors.remove(key);
        batchResults.put(key, items);
        activate(connectionId, statementId);
        cursors.put(key, cursor);
        return ResponseFactory.success(
            connectionId,
            ResultProjection.toResult(selection.schema()),
            ResultProjection.toPage(page));
    }

    private void dropCursors(long connectionId) {
        cursors.keySet().removeIf(key -> key.connection() == connectionId);
    }

    /** Whether another statement on the connection has results pending. */
    private boolean isBusy(long connectionId, long statementId) {
        Long active = activeStatement.get(connectionId);
        return active != null && active != statementId;
    }

    /** Record that this statement now has results pending. */
    private void activate(long connectionId, long statementId) {
        activeStatement.put(connectionId, statementId);
    }

    /** Release the slot when this statement is the one holding it. */
    private void deactivate(long connectionId, long statementId) {
        Long active = activeStatement.get(connectionId);
        if (active != null && active == statementId) {
            activeStatement.remove(connectionId);
        }
    }

    /** The captured SQL Server busy error. */
    private static OperationResponse busyFailure() {
        return ResponseFactory.failure(
            "HY000", "Connection is busy with results for another hstmt");
    }

    private void dropPrepared(long connectionId) {
        prepared.keySet().removeIf(key -> key.connection() == connectionId);
    }

    private void dropDirectExecuted(long connectionId) {
        directExecuted.keySet().removeIf(key -> key.connection() == connectionId);
    }

    private void dropBatchResults(long connectionId) {
        batchResults.keySet().removeIf(key -> key.connection() == connectionId);
    }

    private void dropStatementAttributes(long connectionId) {
        statementAttributes.keySet().removeIf(key -> key.connection() == connectionId);
    }

    /** Apply the forwarded set policy to one stored attribute. */
    private static AttributeResponse setAttributePolicy(
            Map<Integer, Long> store, int attribute, long value) {
        switch (attribute) {
            case SQL_ATTR_NOSCAN:
                if (value == SQL_NOSCAN_OFF || value == SQL_NOSCAN_ON) {
                    store.put(attribute, value);
                    return ResponseFactory.attributeSuccess(null);
                }
                return ResponseFactory.attributeFailure(
                        "HY024", "invalid SQL_ATTR_NOSCAN value");
            case SQL_ATTR_USE_BOOKMARKS:
                if (value == SQL_UB_OFF) {
                    store.put(attribute, value);
                    return ResponseFactory.attributeSuccess(null);
                }
                return value == SQL_UB_ON || value == SQL_UB_VARIABLE
                        ? ResponseFactory.attributeFailure(
                            "HYC00", "bookmarks are not implemented")
                        : ResponseFactory.attributeFailure(
                            "HY024", "invalid SQL_ATTR_USE_BOOKMARKS value");
            case SQL_ATTR_ASYNC_ENABLE:
                if (value == SQL_ASYNC_ENABLE_OFF) {
                    store.put(attribute, value);
                    return ResponseFactory.attributeSuccess(null);
                }
                return value == SQL_ASYNC_ENABLE_ON
                        ? ResponseFactory.attributeFailure(
                            "HYC00", "asynchronous execution is not implemented")
                        : ResponseFactory.attributeFailure(
                            "HY024", "invalid SQL_ATTR_ASYNC_ENABLE value");
            case SQL_ATTR_KEYSET_SIZE:
                if (value < 0) {
                    return ResponseFactory.attributeFailure(
                            "HY024", "SQL_ATTR_KEYSET_SIZE must not be negative");
                }
                store.put(attribute, 0L);
                return value == 0
                        ? ResponseFactory.attributeSuccess(null)
                        : ResponseFactory.attributeWarning(0);
            case SQL_ATTR_ENABLE_AUTO_IPD:
                if (value == 0) {
                    store.put(attribute, value);
                    return ResponseFactory.attributeSuccess(null);
                }
                return value == 1
                        ? ResponseFactory.attributeFailure(
                            "HYC00", "automatic IPD population is not implemented")
                        : ResponseFactory.attributeFailure(
                            "HY024", "invalid SQL_ATTR_ENABLE_AUTO_IPD value");
            case SQL_ATTR_METADATA_ID:
                return ResponseFactory.attributeFailure(
                        "HYC00", "metadata identifiers are not implemented");
            case SQL_ATTR_MAX_LENGTH:
                return ResponseFactory.attributeFailure(
                        "HYC00", "SQL_ATTR_MAX_LENGTH is not implemented");
            case SQL_ATTR_SIMULATE_CURSOR:
                return ResponseFactory.attributeFailure(
                        "HYC00", "cursor simulation is not implemented");
            case SQL_ATTR_FETCH_BOOKMARK_PTR:
            case SQL_ATTR_PARAM_BIND_OFFSET_PTR:
            case SQL_ATTR_PARAM_BIND_TYPE:
            case SQL_ATTR_PARAM_OPERATION_PTR:
            case SQL_ATTR_PARAM_STATUS_PTR:
            case SQL_ATTR_PARAMS_PROCESSED_PTR:
            case SQL_ATTR_PARAMSET_SIZE:
            case SQL_ATTR_ROW_OPERATION_PTR:
                return ResponseFactory.attributeFailure(
                        "HYC00",
                        "parameter arrays and bookmark pointers are not implemented");
            default:
                return ResponseFactory.attributeFailure(
                        "HY092", "invalid attribute/option identifier");
        }
    }

    /** Apply the forwarded get policy to one stored attribute. */
    private static AttributeResponse getAttributePolicy(
            Map<Integer, Long> store, int attribute) {
        switch (attribute) {
            case SQL_ATTR_NOSCAN:
                return ResponseFactory.attributeSuccess(
                        store.getOrDefault(attribute, SQL_NOSCAN_OFF));
            case SQL_ATTR_USE_BOOKMARKS:
                return ResponseFactory.attributeSuccess(SQL_UB_OFF);
            case SQL_ATTR_ASYNC_ENABLE:
                return ResponseFactory.attributeSuccess(SQL_ASYNC_ENABLE_OFF);
            case SQL_ATTR_KEYSET_SIZE:
            case SQL_ATTR_ENABLE_AUTO_IPD:
                return ResponseFactory.attributeSuccess(0L);
            case SQL_ATTR_METADATA_ID:
                return ResponseFactory.attributeFailure(
                        "HYC00", "metadata identifiers are not implemented");
            case SQL_ATTR_MAX_LENGTH:
                return ResponseFactory.attributeFailure(
                        "HYC00", "SQL_ATTR_MAX_LENGTH is not implemented");
            case SQL_ATTR_SIMULATE_CURSOR:
                return ResponseFactory.attributeFailure(
                        "HYC00", "cursor simulation is not implemented");
            case SQL_ATTR_FETCH_BOOKMARK_PTR:
            case SQL_ATTR_PARAM_BIND_OFFSET_PTR:
            case SQL_ATTR_PARAM_BIND_TYPE:
            case SQL_ATTR_PARAM_OPERATION_PTR:
            case SQL_ATTR_PARAM_STATUS_PTR:
            case SQL_ATTR_PARAMS_PROCESSED_PTR:
            case SQL_ATTR_PARAMSET_SIZE:
            case SQL_ATTR_ROW_OPERATION_PTR:
                return ResponseFactory.attributeFailure(
                        "HYC00",
                        "parameter arrays and bookmark pointers are not implemented");
            default:
                return ResponseFactory.attributeFailure(
                        "HY092", "invalid attribute/option identifier");
        }
    }

    /** Apply the forwarded set policy to one stored connection attribute. */
    private static AttributeResponse setConnectionAttributePolicy(
            ConnectionAttributeStore store, int attribute, Long integer, String text) {
        if (attribute == SQL_ATTR_CURRENT_CATALOG) {
            if (text != null) {
                store.catalog = text;
                return ResponseFactory.attributeSuccess(null);
            }
            return integer != null
                    ? ResponseFactory.attributeFailure("HY024", "invalid attribute value")
                    : ResponseFactory.attributeFailure("HY009", "Invalid use of null pointer");
        }
        if (integer == null) {
            return ResponseFactory.attributeFailure("HY024", "invalid attribute value");
        }
        long value = integer;
        switch (attribute) {
            case SQL_ATTR_ACCESS_MODE:
                if (value == SQL_MODE_READ_WRITE || value == SQL_MODE_READ_ONLY) {
                    store.integers.put(attribute, value);
                    return ResponseFactory.attributeSuccess(null);
                }
                return ResponseFactory.attributeFailure(
                        "HY024", "invalid SQL_ATTR_ACCESS_MODE value");
            case SQL_ATTR_AUTOCOMMIT:
                if (value == SQL_AUTOCOMMIT_ON) {
                    store.integers.put(attribute, value);
                    return ResponseFactory.attributeSuccess(null);
                }
                return value == SQL_AUTOCOMMIT_OFF
                        ? ResponseFactory.attributeFailure(
                            "HYC00", "transaction support is not implemented")
                        : ResponseFactory.attributeFailure(
                            "HY024", "invalid SQL_ATTR_AUTOCOMMIT value");
            case SQL_ATTR_LOGIN_TIMEOUT:
            case SQL_ATTR_CONNECTION_TIMEOUT:
            case SQL_ATTR_PACKET_SIZE:
                if (value < 0) {
                    return ResponseFactory.attributeFailure(
                            "HY024", "the attribute must not be negative");
                }
                store.integers.put(attribute, value);
                return ResponseFactory.attributeSuccess(null);
            case SQL_ATTR_QUIET_MODE:
                store.integers.put(attribute, value);
                return ResponseFactory.attributeSuccess(null);
            case SQL_ATTR_TXN_ISOLATION:
                if (value == SQL_TXN_READ_COMMITTED) {
                    store.integers.put(attribute, value);
                    return ResponseFactory.attributeSuccess(null);
                }
                return value == SQL_TXN_READ_UNCOMMITTED
                                || value == SQL_TXN_REPEATABLE_READ
                                || value == SQL_TXN_SERIALIZABLE
                        ? ResponseFactory.attributeFailure(
                            "HYC00", "transaction isolation levels are not implemented")
                        : ResponseFactory.attributeFailure(
                            "HY024", "invalid SQL_ATTR_TXN_ISOLATION value");
            case SQL_ATTR_ASYNC_ENABLE:
                if (value == SQL_ASYNC_ENABLE_OFF) {
                    store.integers.put(attribute, value);
                    return ResponseFactory.attributeSuccess(null);
                }
                return value == SQL_ASYNC_ENABLE_ON
                        ? ResponseFactory.attributeFailure(
                            "HYC00", "asynchronous execution is not implemented")
                        : ResponseFactory.attributeFailure(
                            "HY024", "invalid SQL_ATTR_ASYNC_ENABLE value");
            case SQL_ATTR_DISCONNECT_BEHAVIOR:
                if (value == SQL_DRIVER_NOPROMPT) {
                    store.integers.put(attribute, value);
                    return ResponseFactory.attributeSuccess(null);
                }
                return value == SQL_DRIVER_COMPLETE
                                || value == SQL_DRIVER_PROMPT
                                || value == SQL_DRIVER_COMPLETE_REQUIRED
                        ? ResponseFactory.attributeFailure(
                            "HYC00", "disconnect prompting is not implemented")
                        : ResponseFactory.attributeFailure(
                            "HY024", "invalid SQL_ATTR_DISCONNECT_BEHAVIOR value");
            case SQL_ATTR_AUTO_IPD:
                return ResponseFactory.attributeFailure(
                        "HY092",
                        "invalid attribute/option identifier: the attribute is read-only");
            case SQL_ATTR_METADATA_ID:
                return ResponseFactory.attributeFailure(
                        "HYC00", "metadata identifiers are not implemented");
            case SQL_ATTR_TRACE:
            case SQL_ATTR_TRACEFILE:
            case SQL_ATTR_TRANSLATE_LIB:
            case SQL_ATTR_TRANSLATE_OPTION:
            case SQL_ATTR_ODBC_CURSORS:
            case SQL_ATTR_ENLIST_IN_DTC:
            case SQL_ATTR_ENLIST_IN_XA:
                return ResponseFactory.attributeFailure(
                        "HYC00",
                        "this attribute is managed by the Driver Manager or the environment");
            default:
                return ResponseFactory.attributeFailure(
                        "HY092", "invalid attribute/option identifier");
        }
    }

    /** Apply the forwarded get policy to one stored connection attribute. */
    private static AttributeResponse getConnectionAttributePolicy(
            ConnectionAttributeStore store, int attribute) {
        switch (attribute) {
            case SQL_ATTR_ACCESS_MODE:
                return ResponseFactory.attributeSuccess(
                        store.integers.getOrDefault(attribute, SQL_MODE_READ_WRITE));
            case SQL_ATTR_LOGIN_TIMEOUT:
            case SQL_ATTR_CONNECTION_TIMEOUT:
            case SQL_ATTR_PACKET_SIZE:
            case SQL_ATTR_QUIET_MODE:
                return ResponseFactory.attributeSuccess(
                        store.integers.getOrDefault(attribute, 0L));
            case SQL_ATTR_CURRENT_CATALOG:
                return store.catalog != null
                        ? ResponseFactory.attributeTextSuccess(store.catalog)
                        : ResponseFactory.attributeNoData();
            case SQL_ATTR_AUTOCOMMIT:
                return ResponseFactory.attributeSuccess(SQL_AUTOCOMMIT_ON);
            case SQL_ATTR_TXN_ISOLATION:
                return ResponseFactory.attributeSuccess(SQL_TXN_READ_COMMITTED);
            case SQL_ATTR_ASYNC_ENABLE:
                return ResponseFactory.attributeSuccess(SQL_ASYNC_ENABLE_OFF);
            case SQL_ATTR_DISCONNECT_BEHAVIOR:
                return ResponseFactory.attributeSuccess(SQL_DRIVER_NOPROMPT);
            case SQL_ATTR_AUTO_IPD:
                return ResponseFactory.attributeSuccess(0L);
            case SQL_ATTR_METADATA_ID:
                return ResponseFactory.attributeFailure(
                        "HYC00", "metadata identifiers are not implemented");
            case SQL_ATTR_TRACE:
            case SQL_ATTR_TRACEFILE:
            case SQL_ATTR_TRANSLATE_LIB:
            case SQL_ATTR_TRANSLATE_OPTION:
            case SQL_ATTR_ODBC_CURSORS:
            case SQL_ATTR_ENLIST_IN_DTC:
            case SQL_ATTR_ENLIST_IN_XA:
                return ResponseFactory.attributeFailure(
                        "HYC00",
                        "this attribute is managed by the Driver Manager or the environment");
            default:
                return ResponseFactory.attributeFailure(
                        "HY092", "invalid attribute/option identifier");
        }
    }

    /** Map a failed operation reply to the seam's checked failure channel. */
    private static OperationResponse requireSuccess(OperationResponse response)
            throws BackendException {
        if (!response.getSuccess()) {
            throw new BackendException(response.getSqlState(), response.getErrorMessage());
        }
        return response;
    }

    /** Project one operation reply's result descriptor onto the sample model. */
    private static ResultSchema schemaOf(OperationResponse response) {
        List<ColumnSpec> columns = new ArrayList<>();
        for (Column column : response.getResult().getColumnsList()) {
            columns.add(new ColumnSpec(
                column.getName(),
                column.getTypeCode(),
                column.getColumnSize(),
                column.getDecimalDigits(),
                column.getNullable()));
        }
        return new ResultSchema(columns);
    }

    /** Project one operation reply's bounded page onto the sample model. */
    private static DataPage pageOf(OperationResponse response) {
        Page page = response.getPage();
        List<DataRow> rows = new ArrayList<>();
        for (Row row : page.getRowsList()) {
            List<DataCell> cells = new ArrayList<>();
            for (Cell cell : row.getCellsList()) {
                cells.add(ResultProjection.toDataCell(cell));
            }
            rows.add(new DataRow(cells));
        }
        return new DataPage(rows, page.getHasMore(), page.getFirstRow(), page.getRowCount());
    }

    /** A seam connection over one backend connection id. */
    private static final class SeamConnection implements Connection {
        private final CsvBackend backend;
        private final long connectionId;
        private final List<SeamStatement> statements = new ArrayList<>();
        private long nextStatementId = 1;
        private boolean closed;

        SeamConnection(CsvBackend backend, long connectionId) {
            this.backend = backend;
            this.connectionId = connectionId;
        }

        @Override
        public Statement createStatement() {
            SeamStatement statement =
                new SeamStatement(backend, connectionId, nextStatementId);
            nextStatementId++;
            statements.add(statement);
            return statement;
        }

        @Override
        public InfoValue info(int infoType) throws BackendException {
            GetInfoResponse response = backend.getInfo(connectionId, infoType);
            if (!response.getSuccess()) {
                throw new BackendException(response.getSqlState(), response.getErrorMessage());
            }
            return switch (response.getValueCase()) {
                case TEXT -> new InfoValue.Text(response.getText());
                case NUMBER -> new InfoValue.Numeric(response.getNumber());
                default -> throw new BackendException(
                    "HY000", "the info reply carries no value");
            };
        }

        @Override
        public void close() {
            if (closed) {
                return;
            }
            closed = true;
            for (SeamStatement statement : List.copyOf(statements)) {
                statement.close();
            }
            backend.disconnect(connectionId);
            backend.freeConnect(connectionId);
        }
    }

    /** A seam statement over one backend statement id. */
    private static final class SeamStatement implements Statement {
        private final CsvBackend backend;
        private final long connectionId;
        private final long statementId;
        private ResultSchema schema = ResultSchema.empty();
        private boolean closed;

        SeamStatement(CsvBackend backend, long connectionId, long statementId) {
            this.backend = backend;
            this.connectionId = connectionId;
            this.statementId = statementId;
        }

        @Override
        public QueryResult execute(String sql, int maxRows) throws BackendException {
            return catalog(backend.execDirect(
                connectionId, statementId, sql, List.of(), maxRows, false, 0));
        }

        @Override
        public DataPage fetch(int maxRows) throws BackendException {
            return pageOf(requireSuccess(backend.fetch(
                connectionId, statementId, maxRows, 0, 0, 0)));
        }

        @Override
        public ResultSchema schema() {
            return schema;
        }

        @Override
        public QueryResult tables(TableFilters filters, int maxRows) throws BackendException {
            return catalog(backend.getTables(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.table(),
                filters.tableType(),
                maxRows));
        }

        @Override
        public QueryResult columns(ColumnFilters filters, int maxRows) throws BackendException {
            return catalog(backend.getColumns(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.table(),
                filters.column(),
                maxRows));
        }

        @Override
        public QueryResult primaryKeys(PrimaryKeyFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getPrimaryKeys(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.table(),
                maxRows));
        }

        @Override
        public QueryResult foreignKeys(ForeignKeyFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getForeignKeys(
                connectionId,
                statementId,
                filters.pkCatalog(),
                filters.pkSchema(),
                filters.pkTable(),
                filters.fkCatalog(),
                filters.fkSchema(),
                filters.fkTable(),
                maxRows));
        }

        @Override
        public QueryResult statistics(StatisticsFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getStatistics(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.table(),
                filters.unique(),
                filters.reserved(),
                maxRows));
        }

        @Override
        public QueryResult specialColumns(SpecialColumnFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getSpecialColumns(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.table(),
                filters.identifierType(),
                filters.scope(),
                filters.nullable(),
                maxRows));
        }

        @Override
        public QueryResult procedures(ProceduresFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getProcedures(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.proc(),
                maxRows));
        }

        @Override
        public QueryResult procedureColumns(ProcedureColumnsFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getProcedureColumns(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.proc(),
                filters.column(),
                maxRows));
        }

        @Override
        public QueryResult tablePrivileges(TablePrivilegeFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getTablePrivileges(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.table(),
                maxRows));
        }

        @Override
        public QueryResult columnPrivileges(ColumnPrivilegeFilters filters, int maxRows)
                throws BackendException {
            return catalog(backend.getColumnPrivileges(
                connectionId,
                statementId,
                filters.catalog(),
                filters.schema(),
                filters.table(),
                filters.column(),
                maxRows));
        }

        @Override
        public void close() {
            if (closed) {
                return;
            }
            closed = true;
            backend.freeStmt(connectionId, statementId);
        }

        /** Map a backend catalog reply to the descriptor and first page. */
        private QueryResult catalog(OperationResponse response) throws BackendException {
            OperationResponse success = requireSuccess(response);
            schema = schemaOf(success);
            return new QueryResult(schema, pageOf(success));
        }
    }

    private record Key(long connection, long statement) {
    }
}
