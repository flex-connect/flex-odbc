using System.Collections.Generic;
using System.Linq;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Data;
using FlexOdbc.Sidecar.CSharp.Model;
using FlexOdbc.Sidecar.CSharp.View;

namespace FlexOdbc.Sidecar.CSharp.Backend
{
    /// <summary>A backend that answers the fixture queries from the source CSVs.</summary>
    public sealed class CsvBackend : ISidecarBackend
    {
        public bool SupportsStaticCursor => true;

        private const int SqlAttrOdbcVersion = 200;

        private readonly QueryEvaluator evaluator;
        private readonly Dictionary<ulong, bool> connections = new();
        private readonly Dictionary<(ulong Connection, ulong Statement), RowCursor> cursors = new();
        private readonly Dictionary<(ulong Connection, ulong Statement), string> prepared = new();
        // The one statement on a connection with results pending
        // (SQL_MAX_CONCURRENT_ACTIVITIES is 1).
        private readonly Dictionary<ulong, ulong> activeStatement = new();
        // Connections on which `set nocount on` suppresses affected-row counts.
        private readonly HashSet<ulong> nocount = new();
        private ulong nextConnectionId = 1;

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

        public OperationResponse AllocEnv()
        {
            return ResponseFactory.Success();
        }

        public OperationResponse FreeEnv()
        {
            connections.Clear();
            cursors.Clear();
            prepared.Clear();
            activeStatement.Clear();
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
                    && auth.KindCase != AuthMaterial.KindOneofCase.Basic)
                {
                    return ResponseFactory.Failure(
                        "28000",
                        "the sample accepts only anonymous or Basic authentication");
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
                    if (material.ApiKey.Name.Length == 0)
                    {
                        return "ApiKey.name is empty";
                    }
                    if (material.ApiKey.Value.Length == 0)
                    {
                        return "ApiKey.value is empty";
                    }
                    if (material.ApiKey.Location != ApiKeyLocation.Header
                        && material.ApiKey.Location != ApiKeyLocation.Query)
                    {
                        return "ApiKey.location is unknown";
                    }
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
                activeStatement.Remove(connectionId);
                nocount.Remove(connectionId);
                return ResponseFactory.Success(connectionId);
            }
            return ResponseFactory.Failure("08003", "connection not open");
        }

        public OperationResponse FreeConnect(ulong connectionId)
        {
            connections.Remove(connectionId);
            DropCursors(connectionId);
            DropPrepared(connectionId);
            activeStatement.Remove(connectionId);
            nocount.Remove(connectionId);
            return ResponseFactory.Success(connectionId);
        }

        public OperationResponse FreeStmt(ulong connectionId, ulong statementId)
        {
            cursors.Remove((connectionId, statementId));
            prepared.Remove((connectionId, statementId));
            Deactivate(connectionId, statementId);
            return ResponseFactory.Success(connectionId);
        }

        public OperationResponse Prepare(ulong connectionId, ulong statementId, string query)
        {
            if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
            {
                return ResponseFactory.Failure("08003", "connection not open");
            }

            // A new statement operation replaces the statement's catalog cursor.
            cursors.Remove((connectionId, statementId));
            QuerySpec? spec = QueryCatalog.Lookup(QueryNormalizer.Normalize(query));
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
            if (!prepared.TryGetValue((connectionId, statementId), out string? query))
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
                return ResponseFactory.Failure(error.SqlState, error.Message);
            }
            string normalized = QueryNormalizer.Normalize(substituted);
            QuerySpec? selected = QueryCatalog.Lookup(normalized);
            if (selected is null)
            {
                return ResponseFactory.Failure("HY000", "unknown query");
            }
            // A searched DML reports its affected-row outcome, or NO_DATA when
            // no row matched. Its cursor is replaced by no result.
            if (selected.Kind == QueryKind.AffectedRows)
            {
                cursors.Remove((connectionId, statementId));
                Deactivate(connectionId, statementId);
                return nocount.Contains(connectionId)
                    ? ResponseFactory.Success(connectionId)
                    : ResponseFactory.SuccessWithAffectedRows(connectionId, selected.AffectedRows ?? 0);
            }
            if (selected.Kind == QueryKind.NoRowsAffected)
            {
                cursors.Remove((connectionId, statementId));
                Deactivate(connectionId, statementId);
                return ResponseFactory.NoData(connectionId);
            }
            // A non-query succeeds without a result set or page; its cursor is
            // replaced by no result, so it releases the connection's slot.
            if (selected.Kind == QueryKind.NonQuery)
            {
                cursors.Remove((connectionId, statementId));
                Deactivate(connectionId, statementId);
                if (normalized == "set nocount on")
                {
                    nocount.Add(connectionId);
                }
                return ResponseFactory.Success(connectionId);
            }
            if (IsBusy(connectionId, statementId))
            {
                return BusyFailure();
            }

            // A direct execution replaces the statement's catalog cursor.
            cursors.Remove((connectionId, statementId));
            Activate(connectionId, statementId);
            QuerySelection selection = evaluator.Evaluate(selected);
            var cursor = new RowCursor(selection.Rows);
            if (staticCursor)
            {
                cursor.Truncate(rowLimit);
            }
            DataPage page = staticCursor
                ? cursor.TakeStaticPage(maxRows, 0, (ulong)cursor.RowCount)
                : cursor.TakePage(maxRows);
            cursors[(connectionId, statementId)] = cursor;
            return ResponseFactory.Success(
                connectionId,
                ResultProjection.ToResult(selection.Schema),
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
            QuerySpec? spec = QueryCatalog.Lookup(normalized);
            if (spec is null)
            {
                cursors.Remove((connectionId, statementId));
                return ResponseFactory.Failure("HY000", "unknown query");
            }
            // A searched DML reports its affected-row outcome, or NO_DATA when
            // no row matched; the prepared query is kept for re-execution.
            if (spec.Kind == QueryKind.AffectedRows)
            {
                cursors.Remove((connectionId, statementId));
                Deactivate(connectionId, statementId);
                return nocount.Contains(connectionId)
                    ? ResponseFactory.Success(connectionId)
                    : ResponseFactory.SuccessWithAffectedRows(connectionId, spec.AffectedRows ?? 0);
            }
            if (spec.Kind == QueryKind.NoRowsAffected)
            {
                cursors.Remove((connectionId, statementId));
                Deactivate(connectionId, statementId);
                return ResponseFactory.NoData(connectionId);
            }
            // A non-query and an empty statement succeed without a result or
            // page; the prepared query is kept for a later re-execution.
            if (spec.Kind == QueryKind.NonQuery || spec.Kind == QueryKind.Empty)
            {
                cursors.Remove((connectionId, statementId));
                Deactivate(connectionId, statementId);
                if (normalized == "set nocount on")
                {
                    nocount.Add(connectionId);
                }
                return ResponseFactory.Success(connectionId);
            }
            if (IsBusy(connectionId, statementId))
            {
                return BusyFailure();
            }
            cursors.Remove((connectionId, statementId));
            Activate(connectionId, statementId);

            QuerySelection selection = evaluator.Evaluate(spec);
            var cursor = new RowCursor(selection.Rows);
            if (staticCursor)
            {
                cursor.Truncate(rowLimit);
            }
            DataPage page = staticCursor
                ? cursor.TakeStaticPage(maxRows, 0, (ulong)cursor.RowCount)
                : cursor.TakePage(maxRows);
            cursors[(connectionId, statementId)] = cursor;
            return ResponseFactory.Success(
                connectionId,
                ResultProjection.ToResult(selection.Schema),
                ResultProjection.ToPage(page));
        }

        public OperationResponse Fetch(
            ulong connectionId,
            ulong statementId,
            uint maxRows,
            ulong startRow = 0)
        {
            if (!connections.TryGetValue(connectionId, out bool connected) || !connected)
            {
                return ResponseFactory.Failure("08003", "connection not open");
            }
            DataPage page;
            if (cursors.TryGetValue((connectionId, statementId), out RowCursor? cursor))
            {
                page = startRow > 0
                    ? cursor.TakeStaticPage(maxRows, startRow, (ulong)cursor.RowCount)
                    : cursor.TakePage(maxRows);
            }
            else
            {
                page = DataPage.Empty;
            }
            return ResponseFactory.SuccessWithPage(
                connectionId,
                ResultProjection.ToPage(page));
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
            Activate(connectionId, statementId);
            // A catalog call replaces the statement's query state.
            prepared.Remove((connectionId, statementId));
            var filters = new TableFilters(catalog, schema, table, tableType);
            var cursor = new RowCursor(TableCatalog.Rows(filters));
            DataPage page = cursor.TakeCatalogPage(maxRows);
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
            Activate(connectionId, statementId);
            // A catalog call replaces the statement's query state.
            prepared.Remove((connectionId, statementId));
            var filters = new ColumnFilters(catalog, schema, table, column);
            var cursor = new RowCursor(ColumnCatalog.Rows(filters));
            DataPage page = cursor.TakeCatalogPage(maxRows);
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
            Activate(connectionId, statementId);
            // A catalog call replaces the statement's query state.
            prepared.Remove((connectionId, statementId));
            var filters = new PrimaryKeyFilters(catalog, schema, table);
            var cursor = new RowCursor(PrimaryKeyCatalog.Rows(filters));
            DataPage page = cursor.TakeCatalogPage(maxRows);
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
            Activate(connectionId, statementId);
            // A catalog call replaces the statement's query state.
            prepared.Remove((connectionId, statementId));
            var filters = new StatisticsFilters(catalog, schema, table, unique, reserved);
            var cursor = new RowCursor(StatisticsCatalog.Rows(filters));
            DataPage page = cursor.TakeCatalogPage(maxRows);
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
            Activate(connectionId, statementId);
            // A catalog call replaces the statement's query state.
            prepared.Remove((connectionId, statementId));
            var filters = new SpecialColumnFilters(
                catalog, schema, table, identifierType, scope, nullable);
            var cursor = new RowCursor(SpecialColumnsCatalog.Rows(filters));
            DataPage page = cursor.TakeCatalogPage(maxRows);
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
            Activate(connectionId, statementId);
            // A catalog call replaces the statement's query state.
            prepared.Remove((connectionId, statementId));
            var filters = new ProceduresFilters(catalog, schema, proc);
            var cursor = new RowCursor(ProceduresCatalog.Rows(filters));
            DataPage page = cursor.TakeCatalogPage(maxRows);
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
            Activate(connectionId, statementId);
            // A catalog call replaces the statement's query state.
            prepared.Remove((connectionId, statementId));
            var filters = new ProcedureColumnFilters(catalog, schema, proc, column);
            var cursor = new RowCursor(ProcedureColumnsCatalog.Rows(filters));
            DataPage page = cursor.TakeCatalogPage(maxRows);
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
            Activate(connectionId, statementId);
            // A catalog call replaces the statement's query state.
            prepared.Remove((connectionId, statementId));
            var filters = new TablePrivilegeFilters(catalog, schema, table);
            var cursor = new RowCursor(TablePrivilegesCatalog.Rows(filters));
            DataPage page = cursor.TakeCatalogPage(maxRows);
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
            Activate(connectionId, statementId);
            // A catalog call replaces the statement's query state.
            prepared.Remove((connectionId, statementId));
            var filters = new ColumnPrivilegeFilters(catalog, schema, table, column);
            var cursor = new RowCursor(ColumnPrivilegesCatalog.Rows(filters));
            DataPage page = cursor.TakeCatalogPage(maxRows);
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
            Activate(connectionId, statementId);
            // A catalog call replaces the statement's query state.
            prepared.Remove((connectionId, statementId));
            var filters = new ForeignKeyFilters(
                pkCatalog, pkSchema, pkTable, fkCatalog, fkSchema, fkTable);
            var cursor = new RowCursor(ForeignKeyCatalog.Rows(filters));
            DataPage page = cursor.TakeCatalogPage(maxRows);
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
    }
}
