# C# starter (Phase 0)

Task `0-csharp-starter`, branch `feat/csharp-starter`. This is a
sample-and-CI reduction, not a new ODBC entrypoint. There is no SQL Server
capture, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no
`PENDING_REPLAY` entry, and nothing under `tools/sqlserver-baseline/` or
`test-data/expected/` changes.

The C# sample becomes the same reduced CSV starter as `0-rust-starter`: the
all-types `customer_types` query and the 20 KB `longvarchar_20kb` query over
the CSV fixture (the latter added by `longvarchar-200kb-fixture`); every other statement,
catalog call, forwarded attribute, and `SQLSetPos` returns
`SQL_ERROR`/`HYC00` with a diagnostic; the sample declares its gaps in
`HelloResponse.unimplemented_functions`. The C# sample has no Driver Manager,
so it must never answer `IM001`. `prepare`/`describe_param` survive because
the harness lifecycle probes them. The `OdbcBackend`/`--odbc` second backend is
deleted; the CSV backend is the sample's only backend.

## Normative sources

- `docs/adr/0015-sample-implementations-and-conformance-tiers.md` §1, §4, §5,
  §6, §8. §1 makes the C# sample a minimal CSV starter; §6 says every other
  statement or catalog call returns `HYC00` and never `IM001`; §8 gives the
  declaration/`--case` migration contract.
- `docs/test-specs/phase-0/harness-unsupported.md` — the harness contract that
  consumes the declaration; `--case` filters `query_baselines::query_cases()`
  only; `--allow-unsupported` without `--replay` is accepted and has no effect.
- `docs/test-specs/phase-0/rust-starter.md` — the parallel, already-merged
  starter and the behavior template. Its C1/C2/C3/C4 dispositions apply here.
- `docs/archive/deferred.md` item "2026-12-12 — ADR 0015 starter tier wording conflicts
  with the skip rule": the starter gate is lifecycle plus
  `--queries --case customer_types --case longvarchar_20kb`; the full function-replay wave is the mock
  and Java obligation. `0-csharp-starter` follows that reading.
- `proto/driver.proto` — `repeated string unimplemented_functions = 13`
  (additive ADR 0015 field).
- `.claude/rules/odbc-behavior.md` — `SQLGetFunctions` is host-local and reports
  driver support from `sdk/src/odbc/functions.rs`; a backend `HYC00` is not a
  driver-support bitmap change.
- `sdk/src/odbc/parameters.rs` — the host's `SQLNumParams` marker scan that the
  retained sample scan must match.
- Reference pages, each fetched once for this spec:
  - https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetfunctions-function?view=sql-server-ver17
  - https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/appendix-a-odbc-error-codes?view=sql-server-ver17
  - https://learn.microsoft.com/en-us/sql/odbc/reference/odbc-programmer-s-reference?view=sql-server-ver17

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### SQLGetFunctions — Summary

> **SQLGetFunctions** returns information about whether a driver supports a
> specific ODBC function. This function is implemented in the Driver Manager; it
> can also be implemented in drivers. If a driver implements **SQLGetFunctions**,
> the Driver Manager calls the function in the driver. Otherwise, it executes
> the function itself.

### SQLGetFunctions — Arguments

> *FunctionId* [Input] A **#define** value that identifies the ODBC function of
> interest; **SQL\_API\_ODBC3\_ALL\_FUNCTIONS orSQL\_API\_ALL\_FUNCTIONS**.
> **SQL\_API\_ODBC3\_ALL\_FUNCTIONS** is used by an ODBC 3\*.x\* application to
> determine support of ODBC 3\*.x\* and earlier functions.
> **SQL\_API\_ALL\_FUNCTIONS** is used by an ODBC 2\*.x\* application to
> determine support of ODBC 2\*.x\* and earlier functions.

> *SupportedPtr* [Output] If *FunctionId* identifies a single ODBC function,
> *SupportedPtr* points to a single SQLUSMALLINT value that is SQL\_TRUE if the
> specified function is supported by the driver, and SQL\_FALSE if it is not
> supported.

### SQLGetFunctions — Returns

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLGetFunctions — Diagnostics

> When **SQLGetFunctions** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
> associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
> *HandleType* of SQL\_HANDLE\_DBC and a *Handle* of *ConnectionHandle*. The
> following table lists the SQLSTATE values commonly returned by
> **SQLGetFunctions** and explains each one in the context of this function; the
> notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
> Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
> unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) **SQLGetFunctions** was called before **SQLConnect**, **SQLBrowseConnect**, or **SQLDriverConnect**. (DM) **SQLBrowseConnect** was called for the *ConnectionHandle* and returned SQL\_NEED\_DATA. This function was called before **SQLBrowseConnect** returned SQL\_SUCCESS\_WITH\_INFO or SQL\_SUCCESS. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *ConnectionHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY095 | Function type out of range | (DM) An invalid *FunctionId* value was specified. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |

### SQLGetFunctions — Comments

> **SQLGetFunctions** always returns that **SQLGetFunctions**, **SQLDataSources**,
> and **SQLDrivers** are supported. It does this because these functions are
> implemented in the Driver Manager.

Applicable rule: the reference reports *driver* support. A starter's `HYC00` is
a data-source limitation on one sidecar call, not a change to the driver's
support bitmap. `SQLGetFunctions` therefore stays host-owned and is never a
skippable function; the declaration list is a backend capability, never a
driver-support bitmap.

### Appendix A — SQLSTATE classes

> The character string value returned for an SQLSTATE consists of a two-character
> class value followed by a three-character subclass value. A class value of "01"
> indicates a warning and is accompanied by a return code of SQL\_SUCCESS\_WITH\_INFO.
> Class values other than "01," except for the class "IM," indicate an error and
> are accompanied by a return value of SQL\_ERROR. The class "IM" is specific to
> warnings and errors that derive from the implementation of ODBC itself. The
> subclass value "000" in any class indicates that there is no subclass for that
> SQLSTATE. The assignment of class and subclass values is defined by SQL-92.

| SQLSTATE | Error | Can be returned from |
| --- | --- | --- |
| HYC00 | Optional feature not implemented | **SQLBindCol** **SQLBindParameter** **SQLBulkOperations** **SQLColAttribute** **SQLColumnPrivileges** **SQLColumns** **SQLDriverConnect** **SQLEndTran** **SQLExecDirect** **SQLExecute** **SQLExtendedFetch** **SQLFetch** **SQLFetchScroll** **SQLForeignKeys** **SQLGetConnectAttr** **SQLGetData** **SQLGetEnvAttr** **SQLGetInfo** **SQLGetStmtAttr** **SQLGetTypeInfo** **SQLParamData** **SQLPrepare** **SQLPrimaryKeys** **SQLProcedureColumns** **SQLProcedures** **SQLSetConnectAttr** **SQLSetEnvAttr** **SQLSetPos** **SQLSetStmtAttr** **SQLSpecialColumns** **SQLStatistics** **SQLTablePrivileges** **SQLTables** |
| IM001 | Driver does not support this function | All ODBC functions except: **SQLAllocHandle** **SQLDataSources** **SQLDrivers** **SQLFreeHandle** **SQLGetFunctions** |

Applicable rule: `HYC00` means "optional feature not implemented" and is a
driver-returnable error for the data calls above. `IM001` is the Driver
Manager's "Driver does not support this function" classification. ADR 0015 §6
requires a starter to answer `HYC00`, **never** `IM001`; the C# sample has no
Driver Manager to produce `IM001`, and the host's own `IM001` paths (unusable
configuration) are not the backend's.

### ODBC Programmer's Reference — scope

> The Open Database Connectivity (ODBC) Programmer's Reference provides
> comprehensive documentation for developing applications that use the ODBC
> interface to connect to SQL Server and other data sources.

> [API Reference](syntax/odbc-reference) contains syntax and semantic
> information for all ODBC functions.

Applicable rule: the function reference and Appendix A decide semantics and
SQLSTATEs. The starter reduction is a backend capability decision (ADR 0015),
not a change to any host entrypoint or driver-support bitmap.

## Surviving interface

The sample keeps the full `ISidecarBackend` shape and the v1 envelope routes,
but only the entries below do work. Method names are the C# backend names;
the ODBC entrypoint is named in parentheses where it differs.

| Surface | Behavior after the reduction |
|---|---|
| `hello` | Every remaining capability bit — `SupportsCancel`, `SupportsAuthMaterial`, `SupportsAuthConfig`, `SupportsStaticCursor`, `SupportsBookmarks`, `SupportsSetPos`, `SupportsOutputParameters`, `SupportsAuthRefresh`, `SupportsIntegratedAuth` — stays `true`; `SupportsNormalizedSql`/`supports_normalized_sql` is removed (field 12 reserved, ADR 0017 §7 stage 2; see "Normalized-only starter catalogs"); `UnimplementedFunctions` is the exact 14-name list below. The advertised static/bookmark support is honored by the static `exec_direct` path. |
| `AllocEnv`, `SetEnvAttr`, `FreeEnv` | Unchanged (success; `SetEnvAttr` keeps its `HY024`/`HY092` validation). |
| `AllocConnect`, `Connect`, `Disconnect`, `FreeConnect` | Unchanged; the connection set, connected flag, held tokens, and integrated marker survive. |
| `AuthConfig`, `RefreshAuth`, `Cancel` (router) | Unchanged (not ODBC entrypoints; routing and token lifecycle survive). |
| `GetInfo(SQL_DBMS_NAME)` (17) | `"flex-odbc CSV sample"` (unchanged). |
| `GetInfo(SQL_DBMS_VER)` (18) | `"0.1.0"` (unchanged). |
| `GetInfo` any other type | `SQL_ERROR`/`HYC00` with a diagnostic (unchanged). |
| `ExecDirect` of the `customer_types` SQL | Success; the 7-column `Result` and a 2-row first `Page`; later `Fetch` pages are 2 + 2 + 2 rows then an empty page with `has_more = false`. |
| `ExecDirect` of the `customer_types` SQL with `staticCursor = true` | Static initial page with `first_row` and `row_count` (the snapshot total) set; a nonzero `rowLimit` truncates the truth rows before the page is taken. `rowLimit = 3` gives `row_count = 3` and pages 2 + 1, then stop. The default forward path (`staticCursor = false`, `rowLimit = 0`) is unchanged. |
| `ExecDirect` of any other text | `SQL_ERROR`/`HYC00` with a diagnostic (today it is `HY000` "unknown query"). A new execution replaces the statement's cursor, including when the text is not one of the fixture queries. |
| `Prepare` | Success for any text; records the `?` marker count for `DescribeParam`; clears the statement's cursor. For the `customer_types` text it returns the 7-column `Result` metadata and for `longvarchar_20kb` the 1-column `long_text` metadata (the retained known-select path); any other text returns success with no `Result`. No text validation (unknown SQL still prepares). |
| `DescribeParam` | One record per `?` marker from the prepared text: `SQL_VARCHAR` (12), size `10 * n`, 0 decimals, nullable = 1. A number below 1 or past the marker count is `SQL_ERROR`/`07009`; no prepared text is `HY010`. It answers from the prepared text only; a successful `ExecDirect` installs no describe state (the host defers describing a directly executed statement). |
| `Prepare`/`DescribeParam` marker scan | The retained scan counts a `?` outside SQL string literals (doubled quote escape), double-quoted identifiers (doubled quote escape), `--` line comments, and nested `/* */` block comments; brackets are ordinary text, and an unterminated construct swallows the rest. This matches `sdk/src/odbc/parameters.rs` and the Rust starter's `model/markers.rs`. |
| `Execute` | `SQL_ERROR`/`HYC00` with a diagnostic after a successful prepare (and on a connected statement generally). The reduced starter never executes prepared text; the lifecycle never probes it. An unconnected connection stays `08003`. |
| `Fetch` with an open fixture cursor | Next page (forward, static by `startRow`, or by bookmark); success with `has_more` per `PagePolicy.PageRows = 2`. |
| `Fetch` with no cursor | `SQL_ERROR`/`HYC00` with a diagnostic (today it returns a successful empty page). |
| `SetPos` | `SQL_ERROR`/`HYC00` with a diagnostic (today it updates/refreshes the snapshot). |
| `MoreResults` | `OperationStatus.NO_DATA` (success false, no diagnostic); the host maps it to `SQL_NO_DATA`. There is no batch. |
| `FreeCursor`, `FreeStmt` | Success; release the cursor, and for `FreeStmt` the prepared markers and attributes. These are cleanup, not optional features, and the host's close/free paths send them. An unconnected connection still succeeds (unchanged). |
| `GetTables`, `GetColumns`, `GetPrimaryKeys`, `GetForeignKeys`, `GetStatistics`, `GetSpecialColumns`, `GetProcedures`, `GetProcedureColumns`, `GetTablePrivileges`, `GetColumnPrivileges` | `SQL_ERROR`/`HYC00` with a diagnostic (today they return catalog rows). |
| `SetAttribute`, `GetAttribute`, `SetConnectionAttribute`, `GetConnectionAttribute` | `SQL_ERROR`/`HYC00` with a diagnostic for every forwarded id (host-owned ids never reach the sidecar). An unconnected connection stays `08003`. |
| Query normalization | `QueryNormalizer.Normalize` (whitespace collapse plus lowercase) is a comparison fold only, not the host normalizer; it does not transform T-SQL. The catalog keys are the host normalizer's ANSI output for `customer_types` and `longvarchar_20kb` (see "Normalized-only starter catalogs"). |
| `customer_types` and `longvarchar_20kb` results | Exactly the captured `query-baselines.json` cases (see the expected result below). |

### Deleted surface

- `Backend/OdbcBackend.cs`, `Backend/OdbcConnectionSource.cs`,
  `Backend/OdbcRowReader.cs`, `Backend/IBackendConnection.cs`,
  `Model/IRowReader.cs`, and `Model/BufferedCursor.cs` (the ODBC reader stack).
  Remove the `System.Data.Odbc` package reference from `Sidecar.csproj`.
- `Model/ParameterSubstitution.cs` — the substitution and output-parameter API
  is deleted; the marker scan moves to `Model/MarkerScan.cs` (class
  `MarkerScan`, mirroring `samples/rust-sample/src/model/markers.rs`).
- The ten catalog modules (`TableCatalog`, `ColumnCatalog`, `PrimaryKeyCatalog`,
  `ForeignKeyCatalog`, `StatisticsCatalog`, `SpecialColumnsCatalog`,
  `ProceduresCatalog`, `ProcedureColumnsCatalog`, `TablePrivilegesCatalog`,
  `ColumnPrivilegesCatalog`) and `Model/QuerySelection.cs` remain only if still
  reachable; `QueryEvaluator`/`QueryCatalog`/`QueryKind` reduce to the
  `customer_types` and `longvarchar_20kb` queries. `Order`/`Money`/`SampleData`/`Data/` stay so both
  fixture CSVs still load. Batch planning (`SplitStatements`/`PlanBatch`/
  `ExecuteBatch`), `nocount`, the active-statement slot, output parameters, and
  searched-DML state are deleted.
- The `GrpcOptions.UseOdbc` property, the `--odbc` flag, and the
  `CsvSessionFactory(bool useOdbc)` parameter. The factory always returns
  `CsvBackend.LoadFromEnvironment()`. `--odbc` becomes an unknown flag (exit 2,
  stderr usage) rather than a silent no-op.

### Surviving `GrpcOptions` / usage

```text
usage: csharp-sidecar --tls-cert <PEM> --tls-key <PEM>
           [--bind <ADDR>] [--client-ca <PEM>] [--token-file <PATH>]
           [--idle-timeout-ms <N>] [--principal <NAME>]
```

`--tls-cert`, `--tls-key`, one of `--client-ca`/`--token-file`, `--bind`
(default `127.0.0.1:8443`), `--idle-timeout-ms` (default 300000), and
`--principal` are unchanged. `--odbc` is removed.

## Declared `unimplemented_functions` (exact)

The declared list names only the #530 classifier's `Sidecar` calls that the
starter declines; `SQLPrepare` and `SQLDescribeParam` are sidecar-attributed but
are retained for the lifecycle probe, so they are not declared. The list must
never name a `HostLocal` or `HostPreRoundTrip` call (`SQLExecDirect`,
`SQLExecute`, `SQLFetch`, `SQLGetInfo`, the connect entrypoints); the harness
names such a declaration stale. There are no wide (`...W`) names: the
declaration names are the ANSI call names in the classifier.

Exactly these 14 strings, lexicographically sorted (order is not semantically
significant; the test pins it for determinism):

```text
SQLColumnPrivileges
SQLColumns
SQLForeignKeys
SQLGetConnectAttr
SQLGetStmtAttr
SQLPrimaryKeys
SQLProcedureColumns
SQLProcedures
SQLSetConnectAttr
SQLSetStmtAttr
SQLSpecialColumns
SQLStatistics
SQLTablePrivileges
SQLTables
```

`SQLGetFunctions` is not declarable (host-owned, per the reference digest).

The list is defined once (for example `ResponseFactory.UnimplementedFunctions`)
and used by `HelloResponse.UnimplementedFunctions`; the unit test asserts the
routed reply, not a second literal.

## Normalized-only starter catalogs (task `0-starters-normalized`)

Task `0-starters-normalized` (Phase 0) makes the starter sample adopt a
normalized-only query catalog under ADR 0017 §2/§3/§7, matching the Rust
starter. This task adds no capture and no driver behavior: no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no `PENDING_REPLAY` entry,
and nothing under `tools/sqlserver-baseline/` or `test-data/expected/` changes.
The host normalizer and its wire wiring are already in place; the sample no
longer advertises a capability bit and keys its one catalog on the normalized
text.

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17

### Reference digest

Re-fetched once for this task (page `updated_at` 2026-08-24) and identical to
the digest in `docs/test-specs/phase-0/sql-normalization.md`, which this section
reuses **by pointer** for the full sixteen-row SQLSTATE table and the argument
rules. The statements it relies on, verbatim:

- **Summary.** SQLNativeSql returns the SQL string as modified by the driver.
  SQLNativeSql does not execute the SQL statement.
- **Returns.** SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or
  SQL_INVALID_HANDLE.
- *InStatementText* [Input] SQL text string to be translated.

The reference leaves the transformation to the driver ("as modified by the
driver") and defines no normalization mapping, so ADR 0017 §2/§3 is the
normative source for the catalog text. This task adds no entrypoint argument and
no SQLSTATE.

### Catalog rule (normative)

1. **No capability bit.** The starter `hello` reply no longer carries
   `SupportsNormalizedSql` (`samples/csharp-sample/src/View/ResponseFactory.cs`);
   field 12 is reserved by ADR 0017 §7 stage 2 and the host normalizes
   unconditionally. Every other capability bit (`SupportsCancel`,
   `SupportsAuthMaterial`, `SupportsAuthConfig`, `SupportsStaticCursor`,
   `SupportsBookmarks`, `SupportsSetPos`, `SupportsOutputParameters`,
   `SupportsAuthRefresh`, `SupportsIntegratedAuth`) stays unchanged.
2. **Exactly two catalog keys.** The catalog stores the host normalizer's ANSI
   output for the `customer_types` and `longvarchar_20kb` query-tier cases,
   exactly:

   ```text
   select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id
   select long_text from longvarchar_fixture
   ```

   Those values are already `CsvBackend.CustomerTypesSql` and
   `CsvBackend.LongVarchar20KbSql` and are host normalizer fixed points. There
   is no raw T-SQL key, no dual catalog, no mode selection, and no
   raw-to-normalized fallback: a miss is a miss.
3. **The sample-local `QueryNormalizer` is a comparison fold only.** The
   whitespace-collapse + lowercase fold in
   `samples/csharp-sample/src/Model/QueryNormalizer.cs` is the same role the
   mock's `normalize_sql` plays under the exact-catalog rule. It is **not** the
   host normalizer and must never transform T-SQL; it only folds both sides so
   casing and spacing do not affect an exact-text match. The catalog stores the
   normalized text.
4. **No T-SQL handling in the sample.** A T-SQL-only spelling that reaches the
   backend unnormalized does not match the catalog and is `SQL_ERROR`/`HYC00`
   with a diagnostic. Examples: a plain `TOP` (`select top 6 ...`), a bracketed
   identifier (`select [customer_id], ...`), and an ODBC `{ fn ... }` escape.
   The host normalizes unconditionally, so it makes the query tier receive
   normalized text (see the "Host wiring" section of
   `docs/test-specs/phase-0/sql-normalization.md`); the sample adds no T-SQL
   handling.

### Exact unit tests

| Test id | Location | Assertion |
|---|---|---|
| `HelloDeclaresTheStarterGaps` | `samples/csharp-sample/test/Controller/RequestRouterTests.cs` | The hello has no `SupportsNormalizedSql` field (removed; field 12 reserved), so the old `Assert.False(hello.SupportsNormalizedSql)` is deleted; the exact 14-name `StarterGaps`, and every other capability bit, are unchanged. |
| `ExecDirectMatchesOnlyTheNormalizedCatalog` | `samples/csharp-sample/test/Backend/CsvBackendTests.cs` | `ExecDirect` of `CsvBackend.CustomerTypesSql` (one of the normalized keys) returns success with the 7 columns and first page; the raw T-SQL variant `select top 6 customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id` reaching the backend unchanged is `!success`, `SqlState == "HYC00"`, with a non-empty message (never `IM001`, never `HY000`). The bracketed-identifier and `{ fn ... }` spellings are `HYC00` the same way. |

### Expected outcomes

| Check | Sample | Expected |
|---|---|---|
| hello capability | C# starter | no `SupportsNormalizedSql` field (field 12 reserved); every other bit unchanged |
| `ExecDirect` of the normalized keys | C# starter | `SQL_SUCCESS`; the `customer_types` 7-column first page and the `longvarchar_20kb` 1-column first page |
| raw T-SQL spelling at the backend | C# starter | `SQL_ERROR`/`HYC00` with a diagnostic |
| query tier (normalization unconditional) | C# starter via the host | host sends the normalized text; `PASS  customer_types` and `PASS  longvarchar_20kb` |

### Replay plan

- `DriverApi` methods needed: none new.
- Replay test location and scenario filter: none. No `ScenarioDefinition` is
  added or changed, so `replay`/`portability` do not apply (`n/a`), the golden
  set is unchanged, and no capture is involved.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: not applicable (`step_matches` is not used).

### Conflicts / pending

- No capture conflict and no reference ambiguity: no SQL Server capture is
  involved, the reference leaves the transformation to the driver, and
  ADR 0017 §2/§3 is the sole normative source for the catalog text. No
  `docs/archive/deferred.md` entry is needed.
- The capability bit was removed by `0-drop-normalized-capability`
  (ADR 0017 §7 stage 2): the starter sets no `SupportsNormalizedSql` field and
  field 12 is reserved.

## CI and script contract

### `.github/workflows/ci.yml` — job `samples_csharp` (name `C# sample`)

Keep the job key and required-check name stable. Add the starter inputs to the
existing `with:` block:

```yaml
        with:
          sidecar-prefix: dotnet
          sidecar-path: 'samples\csharp-sample\src\bin\Release\net10.0\CSharpSidecar.dll'
          allow-unsupported: 'true'
          case: 'customer_types,longvarchar_20kb'
```

`dotnet test` and the release build steps stay. Java keeps its replay wave;
the mock jobs are unchanged.

### `.github/actions/sample-conformance/action.yml`

**No change needed.** It already has optional `allow-unsupported` (default
`'false'`) and `case` (default `''`) inputs and forwards them (lines 12-19 and
26-36).

### `scripts/sample-conformance.ps1`

**No change needed.** `-AllowUnsupported` already selects the query-only starter
path (`Get-StarterQueryArgs`: `--queries` plus repeated `--case`, defaulting to
`customer_types` and `longvarchar_20kb`, no `--replay`/`--allow-unsupported`) at lines 42-48 and
176-187, and `-SelfTest` already probes it at lines 129-144. The base `--dll`
lifecycle stays first and unchanged.

### `scripts/test.ps1`

- Parallel `Invoke-HarnessMatrix`: replace `replay-csharp` (line 315) with a
  query-only job, `@('--library', '--queries') + $csharpCaseArgs +
  @('--sidecar', $csharp)`, where `$csharpCaseArgs` is the caller's `-Case` when
  non-empty and `@('--case', 'customer_types', '--case', 'longvarchar_20kb')` otherwise (same shape as
  `$rustCaseArgs`). It sends no `--replay`, `--parameters`, or
  `--allow-unsupported`.
- Sequential branch: the C# sample (index 1) runs `@('--queries') +
  $csharpCaseArgs`; the Rust sample (index 0) keeps its query-only job; the Java
  sample (index 2) keeps `@('--replay', '--queries', '--parameters') +
  $sequentialCaseArgs`. Delete the `--allow-unsupported` append (line 600):
  neither starter runs a replay wave now.
- The `-AllowUnsupported` switch stays accepted for CLI compatibility but no
  invocation forwards it; document it as a no-op for the sample matrix. The
  lifecycle jobs (`lifecycle-csharp`, `library-lifecycle`, etc.) are unchanged.
- No `--parameters` for the starter: see C2.

## Test inventory — `samples/csharp-sample/test`

Disposition: **S** = survives unchanged, **R** = rewritten (name given), **P** =
pruned. New tests are in "Test cases the coder must add". Method counts; xunit
theories count once.

### `Backend/CsvBackendTests.cs` (93 methods)

| # | Test | Disposition |
|---|---|---|
| 1 | `AllocatesConnectsAndDisconnects` | S |
| 2 | `AcceptsTheIntegratedMarker` | S |
| 3 | `RejectsFailingConnectionString` | S |
| 4 | `RejectsUnknownConnections` | S |
| 5 | `ValidatesEnvironmentAttributes` | S |
| 6 | `ExecDirectReturnsTheFirstPage` | R → customer_types first page (7 columns, 2 rows) |
| 7 | `StaticExecuteRetainsABoundedSnapshotAndPagesByStartRow` | R → customer_types static page (`rowLimit = 3`) |
| 8 | `StaticPagesCarryBookmarksAndFetchByBookmark` | R → customer_types static bookmarks |
| 9 | `AdvertisesBookmarkSupport` | S (all three bits stay true) |
| 10 | `SetPosUpdatesAndRefreshesTheStaticSnapshot` | R → `SetPosIsHyc00` |
| 11 | `CatalogPagesReportTheSnapshotAndSliceByStartRow` | P (fold into `CatalogCallsAreHyc00`) |
| 12 | `PagesContinueUntilNoRowsRemain` | R → customer_types 2 + 2 + 2 then empty |
| 13 | `ExecDirectReturnsNoRowsForAnEmptyResultSet` | P |
| 14 | `FetchReturnsAnEmptyPage` | R → `FetchWithoutACursorIsHyc00` |
| 15 | `FetchRequiresAConnectedConnection` | S (08003) |
| 16 | `ExecDirectRequiresAConnectedConnection` | S (08003) |
| 17 | `RejectsUnknownQueries` | R → `ExecDirectUnknownQueryIsHyc00` (never IM001/HY000) |
| 18 | `NonQuerySucceedsWithoutAResultOrPage` | P |
| 19 | `SearchedDmlReportsItsAffectedRowCount` | P |
| 20 | `ZeroRowSearchedDmlIsNoData` | P |
| 21 | `PreparedSearchedDmlReportsItsAffectedRowCount` | P |
| 22 | `PreparedSearchedDmlUnderNocountReportsAnUnavailableCount` | P |
| 23 | `QueryCasesReturnTheExpectedShapes` | P (superseded by the customer_types baseline test) |
| 24 | `PrepareReturnsTheCatalogMetadataForAKnownSelect` | R → `PrepareReturnsCustomerTypesMetadata` |
| 25 | `PrepareSucceedsWithoutMetadataForNonQueryOrUnknownSql` | R → `PrepareSucceedsForAnyText` |
| 26 | `PrepareClearsTheCatalogCursor` | P (catalog has no cursor) |
| 27 | `PrepareRequiresAConnectedConnection` | S (08003) |
| 28 | `DescribeParamReportsEachMarker` | S |
| 29 | `DescribeParamRejectsAMissingStatementOrParameter` | S (08003/HY010/07009) |
| 30 | `DescribeParamIgnoresAMarkerInsideAStringLiteral` | S |
| 31 | `DescribeParamAnswersAfterASuccessfulDirectExecute` | P (host never describes a directly executed statement) |
| 32 | `ExecuteRunsThePreparedQuery` | R → `ExecuteIsHyc00` |
| 33 | `ExecuteCanRunThePreparedQueryAgain` | P |
| 34 | `ExecuteSucceedsWithoutAResultForNonQueryOrEmptyStatement` | P (covered by `ExecuteIsHyc00`) |
| 35 | `ExecDirectClearsTheCatalogCursorForANonQuery` | P |
| 36 | `ExecDirectClearsThePreparedStatement` | P (cursor replacement covered by the unknown-query test) |
| 37 | `ExecuteRequiresAPreparedStatement` | P (execute is HYC00 regardless; covered) |
| 38 | `ExecDirectSubstitutesBoundParameters` | P (substitution deleted) |
| 39 | `ExecuteSubstitutesTheCurrentParameterValues` | P |
| 40 | `ExecDirectAttachesDeterministicOutputParameters` | P |
| 41 | `OutputOnlyBindingsAreNotSubstitutedAndOutputNullIsANullCell` | P |
| 42 | `AMarkerCountMismatchIs07002` | P |
| 43 | `ExecuteRequiresAConnectedConnection` | S (08003) |
| 44 | `PreparedStateIsDroppedByFreeStmtAndDisconnect` | R → `PrepareStateIsDroppedByFreeStmtAndDisconnect` (describe after free is HY010) |
| 45 | `FreesAStatementAndItsCursor` | R → free_stmt succeeds and the following fetch is HYC00 |
| 46 | `OneStatementPerConnectionHasResultsPending` | P (no busy slot in the starter) |
| 47 | `FreeCursorReleasesTheSlotAndKeepsThePreparedState` | R → `FreeCursorClearsTheCursorAndKeepsPreparedState` |
| 48 | `GetTablesReturnsTheSampleCatalog` | P |
| 49 | `GetTablesAppliesThePatternAndValueListFilters` | P |
| 50 | `GetTablesTreatsAnEmptyFilterAsTheEmptyString` | P |
| 51 | `GetTablesPagesWithFetch` | P |
| 52 | `GetTablesRequiresAConnectedConnection` | P |
| 53 | `GetTablesClearsThePreparedStatement` | P |
| 54 | `GetColumnsReturnsTheSampleCatalog` | P |
| 55 | `GetColumnsAppliesTheTableAndColumnFilters` | P |
| 56 | `GetColumnsTreatsAnEmptyFilterAsTheEmptyString` | P |
| 57 | `GetColumnsPagesWithFetch` | P |
| 58 | `GetColumnsRequiresAConnectedConnection` | P |
| 59 | `GetColumnsClearsThePreparedAndTableState` | P |
| 60 | `GetPrimaryKeysReturnsTheSampleKeys` | P |
| 61 | `GetPrimaryKeyTableIsLiteral` | P |
| 62 | `GetStatisticsReturnsTheTableStatisticAndIndex` | P |
| 63 | `GetStatisticsTableIsLiteral` | P |
| 64 | `GetStatisticsBothUniqueValuesKeepTheTableStatistic` | P |
| 65 | `GetSpecialColumnsReturnsThePrimaryKeyColumn` | P |
| 66 | `GetSpecialColumnsRowverAndOtherScopesAreEmpty` | P |
| 67 | `GetProceduresReturnsTheSampleCatalog` | P |
| 68 | `GetProceduresCatalogIsLiteral` | P |
| 69 | `GetProceduresSchemaAndProcArePatterns` | P |
| 70 | `GetTablePrivilegesReturnsTheSampleCatalog` | P |
| 71 | `GetTablePrivilegesCatalogIsLiteral` | P |
| 72 | `GetTablePrivilegesSchemaAndTableArePatterns` | P |
| 73 | `GetColumnPrivilegesReturnsTheSampleCatalog` | P |
| 74 | `GetColumnPrivilegesNamesAreLiteralAndColumnIsAPattern` | P |
| 75 | `GetProcedureColumnsReturnsTheSampleCatalog` | P |
| 76 | `GetProcedureColumnsCatalogIsLiteral` | P |
| 77 | `GetProcedureColumnsSchemaProcAndColumnArePatterns` | P |
| 78 | `GetForeignKeysReturnsTheSamplePair` | P |
| 79 | `GetForeignKeyTableIsLiteralAndModeSelecting` | P |
| 80 | `AnswersConnectionInformation` | S (17/18 and other `HYC00`) |
| 81 | `GetInfoRequiresAConnectedConnection` | S (08003) |
| 82 | `RefreshAuthAcceptsAndReplacesTheHeldToken` | S |
| 83 | `RefreshAuthRejectsAnUnknownClosedOrFreedConnection` | S |
| 84 | `RefreshAuthRejectsMalformedMaterialAndKeepsTheHeldToken` | S |
| 85 | `DisconnectDropsAndZeroizesTheHeldToken` | S |
| 86 | `FreeConnectDropsAndZeroizesTheHeldToken` | S |
| 87 | `AReplacedTokenIsZeroized` | S |
| 88 | `FreeEnvDropsEveryHeldToken` | S |
| 89 | `LoadingAMissingDirectoryFails` | S |
| 90 | `RejectsImpossibleCalendarDates` | S |
| 91 | `CancelledScanReturnsHy008WithNoPage` | R → customer_types `ExecDirect` only (drop the execute/catalog steps) |
| 92 | `UntrippedTokenReturnsTheNormalPage` | R → customer_types `ExecDirect` |
| 93 | `CancelLeavesThePriorStatementStateUnchanged` | P (only `ExecDirect` scans now, so there is no scanning `Execute` state to preserve; the two `ExecDirect` tests above are the Rust starter's full cancellation set) |

Totals: 24 S, 16 R, 53 P.

### `Backend/OdbcBackendTests.cs` (28 methods, 33 cases)

P — delete the file and class with `OdbcBackend`
(`AllocConnectReturnsUniqueIds`, `EmptyConnectionStringIsRejected`,
`UnknownConnectionsAreRejected`, `ValidatesEnvironmentAttributes`,
`RefreshAuthRejectsANonOpenConnection`, `AllocatesAndFreesConnections`,
`ExecDirectExactlyMaxRowsDoesNotReadAhead`, `ExecDirectRetainsTheLookaheadRow`,
`FetchChainsThreePagesWithoutLoss`, `ExecDirectZeroRows`,
`ExecDirectMaxRowsZeroDrainsOnePage`, `FetchMaxRowsZeroDrainsTheRemainder`,
`ExecDirectReplacesTheCursor`, `ExecuteReplacesTheCursor`,
`FreeCursorAndFreeStmtDropCursorState` theory,
`ConnectionReleaseDropsCursorState` theory, `FetchPastEndStaysEmpty`,
`FetchWithoutCursorIsAnEmptyPage`, `PagesNeverExceedMaxRows`,
`ExecDirectMapsIntegerColumn`, `ExecDirectMapsDecimalColumn`,
`ExecDirectMapsDoubleColumn`, `ExecDirectMapsBitColumn`,
`ExecDirectMapsVarcharColumn`, `ExecDirectMapsTimestampColumn`,
`SchemaNullabilityMapsToDescribeColFlags`, `NullCellInTypedColumnStaysNull`,
`UnmappedClrTypeFallsBackToVarcharText`). The CSV equivalents are covered by
the `customer_types` and HYC00 tests.

### `Controller/AttributePolicyTests.cs` (3 methods)

P — `StatementAttributePolicyMatchesTheReferenceTable`,
`UnspecifiedScopeIsRejected`, `FreeStatementDropsStoredAttributes`. Attributes
are `HYC00` now; covered by `ForwardedAttributesAreHyc00`. Delete the file.

### `Controller/ConnectionPolicyTests.cs` (3 methods)

P — `ConnectionAttributePolicyMatchesTheReferenceTable`,
`CurrentCatalogRoundTripsAndReportsNoData`,
`ConnectionStoreIsPerConnectionAndSurvivesDisconnect`. Delete the file.

### `Controller/RequestRouterTests.cs` (21 methods)

| Test | Disposition |
|---|---|
| `HelloUsesProtocolVersionOne` | R → `HelloDeclaresTheStarterGaps` over `CsvBackend` (version, request id, exact 14-name declaration, every other capability bit unchanged) |
| `CsvBackendHelloAdvertisesStaticCursor` | S; extend to assert the exact 14-name declaration and every other capability bit unchanged |
| `HelloAdvertisesSupportsIntegratedAuth` | S |
| `AuthConfigListsIntegrated` | S |
| `RoutesIntegratedConnectRequest` | S |
| `DispatchesRefreshAuthToItsOwnReplyBody` | S |
| `RefreshAuthReplyCarriesTheRejectionState` | S |
| `RejectsWrongProtocolVersionAndCloses` | R → use `CsvBackend` (`OdbcBackend` deleted) |
| `FreeEnvClosesTheSidecar` | R → use `CsvBackend` |
| `DispatchesAllocEnv` | R → use `CsvBackend` |
| `DispatchesExecDirect` | R → the `customer_types` SQL (7 columns, 2 rows) |
| `DispatchesExecDirectParameters` | P (substitution deleted) |
| `DispatchesFetch` | R → open the `customer_types` cursor, then fetch the next page |
| `DispatchesGetTables` | R → `HYC00` |
| `DispatchesGetColumns` | R → `HYC00` |
| `DispatchesGetInfo` | S (17) |
| `DispatchesExecute` | R → `HYC00` |
| `DispatchesExecuteParameters` | P |
| `DispatchesPrepare` | R → success (metadata only for `customer_types`, or the lifecycle marker text) |
| `DispatchesDescribeParam` | S |
| `DispatchesEveryProtocolV1Body` | R → change the `exec_direct`/`fetch` bodies to `customer_types`; the remaining bodies still only assert the routing shape (HYC00 is acceptable except the generic `08001`) |

Totals: 8 S, 11 R, 2 P.

### `Model/ParameterSubstitutionTests.cs` (8 methods)

P — all eight (`SubstitutesMarkersInOrder`, `ANullCellBecomesTheNullLiteral`,
`DecimalAndTimestampValuesRenderAsLiterals`, `ACountOrNumberMismatchIs07002`,
`OutputRecordsAreOrderedAndDeterministic`,
`OutputOnlyBindingsDoNotTakePartInSubstitution`,
`OutputNullMakesEveryOutputANullCellAndUnknownTypesAreOmitted`,
`QuotedAndCommentedMarkersAreLiterals`). The marker scan is re-covered by the
new `MarkerScan` test; there was no direct scanner test before.

### `Server/GrpcServerTests.cs` (24 methods)

23 S. `GrpcFlagsRequireTlsAndCredential` is R: remove the `parsed.UseOdbc`
assertion (line 345) and assert `--odbc` is now an unknown flag (exit/usage
error). The server-level tests use `RequestPrepare`/`RequestGetInfo` only, both
retained, so `PolicyAllowObservesIdentityAndContext`,
`PolicyDenyDescribeParamReturns42000DescribeParamReply`, and the rest survive.

### Helpers

`FixtureData.cs`, `Server/GrpcTestSupport.cs`, and `Sidecar.Tests.csproj` are S.

### Count

Current source suite: 181 methods (the 169 in `DEVELOPMENT.md:381` is already
stale). After pruning/rewriting the total is about 90 methods. Do not pin a
number in the docs; after `dotnet test` is green, update
`DEVELOPMENT.md:381` to the reported count and to the reduced description.

## Test cases the coder must add

| Test id | Location | Assertion |
|---|---|---|
| `HelloDeclaresTheStarterGaps` | `test/Controller/RequestRouterTests.cs` | The routed `HelloResponse.UnimplementedFunctions` equals the exact 14-name list; the hello has no `SupportsNormalizedSql` field (removed; field 12 reserved; see "Normalized-only starter catalogs"); every other capability bit (cancel/auth/static/bookmarks/set_pos/output/auth_refresh/integrated) is unchanged and true. |
| `CustomerTypesResultMatchesTheQueryBaseline` | `test/Backend/CsvBackendTests.cs` | `ExecDirect(CustomerTypesSql)` returns the 7-column result and metadata below; pages are 2 + 2 + 2 rows with `has_more` true/true/false, then an empty page; row 1 and row 6 cells match. The matcher keeps whitespace-collapse + lowercase. |
| `StaticExecDirectReturnsAStaticPage` | same | `ExecDirect(..., staticCursor: true, rowLimit: 0)` gives `first_row = 1`, `row_count = 6` (2 rows in the page); `rowLimit = 3` gives `row_count = 3` and pages 2 + 1 then stop. Default forward `ExecDirect` is unchanged. |
| `ExecDirectUnknownQueryIsHyc00` | same | A non-fixture query (e.g. `select * from nowhere`) is `!success`, `sql_state == "HYC00"`, non-empty message; never `IM001`, never `HY000`; a prior `customer_types` cursor is cleared. |
| `PrepareAndDescribeParamReportMarkers` | same | `Prepare` of the two-marker lifecycle text and of arbitrary/markerless text both succeed; `DescribeParam(1)` = `(12, 10, 0, 1)`, `(2)` size 20, `(3)` is `07009`; markerless then `(1)` is `07009`. `FreeStmt` drops the prepared markers, so a later `DescribeParam(1)` is `HY010`. |
| `MarkerScanMatchesTheHost` | `test/Model/MarkerScanTests.cs` (new) | Mirror `sdk/src/odbc/parameters.rs:145-171`: `select ? -- and a ?` + newline + `from t /* ? /* nested ? */ ? */` reports 1; `select 'it''s ?' , "a""?" , [a]]?] , ?` reports 2 (brackets are ordinary text); `select /* unterminated ?` reports 0; plain `select ? ... ?` counts both. |
| `CatalogCallsAreHyc00` | `CsvBackendTests` | Each of the ten catalog methods with default filters returns `HYC00` with a non-empty message. |
| `ForwardedAttributesAreHyc00` | same | Statement and connection `set`/`get` attribute handlers return `HYC00` with a non-empty message. |
| `SetPosIsHyc00` | same | `SetPos` with any operation returns `HYC00`. |
| `ExecuteIsHyc00` | same | `Prepare` any text then `Execute` returns `HYC00`; an unconnected connection is `08003`. |
| `FetchWithoutACursorIsHyc00` | same | A fresh connected statement's `Fetch` is `HYC00`. |
| `FetchPagesTheCustomerTypesCursor` | same | After `ExecDirect`, three fetches return 2/2/2 rows then an empty page with `has_more = false`. |
| `MoreResultsIsNoDataWithoutABatch` | same | `MoreResults` returns `OperationStatus.NoData`, `success == false`, no diagnostic; the host maps it to `SQL_NO_DATA`. |
| `FreeCursorAndFreeStmtSucceed` | same | `FreeCursor` releases the cursor and keeps the prepared markers; `FreeStmt` releases both; both are idempotent and succeed on an unconnected id. |
| `LifecycleGetInfoReportsDbmsNameAndVersion` | same | 17 = `"flex-odbc CSV sample"`, 18 = `"0.1.0"`, another type `HYC00`; an unconnected connection is `08003`. |
| `CustomerTypesSql` constant | `src/Backend/CsvBackend.cs` | One `public const string CustomerTypesSql = "select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id"`; the matcher and tests use it (no second literal). |
| `sample_conformance_self_test` | `scripts/sample-conformance.ps1 -SelfTest` | Unchanged; already exercises the query-only starter path against the strict mock. |

Prune every test under "Test inventory" marked P and keep the suite compiling
with `dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --nologo`.

Expected `customer_types` result (from `test-data/expected/query-baselines.json`
case `customer_types` / `customers.csv`): columns `customer_id` (SQL_INTEGER 4,
10, 0, not nullable), `name` (SQL_WVARCHAR -9, 64, 0, not nullable), `country`
(SQL_VARCHAR 12, 2, 0, not nullable), `created_at` (SQL_TYPE_TIMESTAMP 93, 23,
3, not nullable), `credit_limit` (SQL_DECIMAL 3, 10, 2, not nullable),
`active` (SQL_BIT -7, 1, 0, not nullable), `rating` (SQL_DOUBLE 8, 53, 0, not
nullable). Rows ordered by `customer_id`: `(1, Alice, US, 2023-01-15 10:30:00,
5000.00, true, 4.5)` through `(6, Frank, US, 2023-06-30 23:59:59, 0.00, false,
1.0)`.

## Expected outcomes

| Invocation | Sidecar | Expected |
|---|---|---|
| lifecycle (`--library` or `--dll`, no tier flags) | reduced C# starter | success, including the `prepare`/`describe_param` marker probe |
| `--queries --case customer_types --case longvarchar_20kb` | reduced C# starter | `PASS  customer_types` and `PASS  longvarchar_20kb`; 7 rows, 0 failed |
| `--allow-unsupported` with no `--replay` | reduced C# starter | accepted, no effect |
| `--replay --allow-unsupported --queries --case customer_types --case longvarchar_20kb` | reduced C# starter | non-zero (HostPreRoundTrip scenarios fail); not a gate (C1) |
| starter mode (`-AllowUnsupported`) | `scripts/sample-conformance.ps1` | lifecycle + two query cases, no replay wave |
| `dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj` | sample unit suite | green; pruned/rewritten inventory applied |
| `--odbc` | reduced C# starter | unknown flag: stderr usage, exit 2 |
| `-SelfTest` | strict mock | unchanged strict behavior |
| default (Java, mock) | replay wave | unchanged |

## Replay plan

- `DriverApi` methods needed: none new.
- Replay test location and scenario filter: none. No `ScenarioDefinition` is
  added or changed, so there is no `replay`/`portability` classification and no
  golden set change. Every new test is a sample unit test, a router test, the
  PowerShell self-test, or a CI/gate job.
- `PENDING_REPLAY` entries this spec adds or removes: none. No
  `function-baselines.json`/`query-baselines.json` case, attribution table, or
  `REQUIRED_SCENARIOS` entry changes.
- Assertions: not applicable (`step_matches` is not used).

## Pre-implementation evidence

- The sample advertises no gaps: `ResponseFactory.Hello`
  (`samples/csharp-sample/src/View/ResponseFactory.cs:122-154`) sets no
  `UnimplementedFunctions`, sets all remaining capability bits, and carries no
  `SupportsNormalizedSql` field (removed; field 12 reserved).
- The second backend exists: `Backend/OdbcBackend.cs`,
  `Backend/OdbcConnectionSource.cs`, `Backend/OdbcRowReader.cs`,
  `Backend/IBackendConnection.cs`, `Model/IRowReader.cs`,
  `Model/BufferedCursor.cs`; `Sidecar.csproj:18` references `System.Data.Odbc`.
- `--odbc` is parsed and selects the backend: `Server/GrpcOptions.cs:31`
  (`UseOdbc`), `:49-54` (flag), `:128` (assignment), `:145-148` (usage),
  `:176-177` (`CsvSessionFactory(options.UseOdbc)`), `:249-264` (factory). The
  C# unit test asserts `parsed.UseOdbc` false
  (`test/Server/GrpcServerTests.cs:345`).
- The full surface answers today: `Backend/CsvBackend.cs:482` (`ExecDirect`,
  unknown SQL `HY000` at 522-529), `:611` (`Execute`), `:728` (`Fetch`,
  no-cursor empty page at 779-782), `:792` (`SetPos`), `:853` (`MoreResults`),
  `:920`-`:1272` (ten catalog methods), `:369-427` (forwarded attributes),
  `:429` (`Prepare`), `:457` (`DescribeParam`), `:1274` (`GetInfo`).
- The query surface is the full catalog: `Model/QueryCatalog.cs:4-46`
  (`QueryKind`), `:64` (`Lookup`), `:156-157` (`customer_types`), `:248-258`
  (its 7-column schema). `Model/QueryEvaluator.cs:47` evaluates it.
- The matcher is whitespace-collapse + lowercase:
  `Model/QueryNormalizer.cs:6-12`.
- The marker scan is `Model/MarkerScan.cs`; it skips literals, double-quoted
  identifiers, and nested `/* */` comments, and treats brackets as ordinary
  text, matching `sdk/src/odbc/parameters.rs` and
  `samples/rust-sample/src/model/markers.rs`.
  `ParameterSubstitution.Substitute` starts at `:102`; its output-parameter
  API is the deleted surface.
- Red-first sample tests under the reduction:
  `RejectsUnknownQueries` expects `HY000` (`test/Backend/CsvBackendTests.cs:329-342`);
  `FetchReturnsAnEmptyPage` expects a successful empty page (`:298-307`);
  `ExecuteRunsThePreparedQuery` and `ExecuteCanRunThePreparedQueryAgain` expect
  success (`:660-693`); `SetPosUpdatesAndRefreshesTheStaticSnapshot` expects
  success (`:203-244`); the catalog tests expect rows (`:995-1640`); the
  output-parameter/substitution tests (`:758-897`) and all of
  `Model/ParameterSubstitutionTests.cs` expect the deleted API.
  `AnswersConnectionInformation` already expects `HYC00` for another InfoType
  (`:1642-1655`) and survives.
- CI passes only the sidecar path today: `ci.yml:486-490`
  (`samples_csharp`). `action.yml:12-19` already defines the starter inputs.
- `scripts/test.ps1:315` runs `replay-csharp` with
  `--replay --queries --parameters --allow-unsupported`; the sequential C#
  branch (`:594-601`) does the same and appends `--allow-unsupported`.
- `scripts/sample-conformance.ps1:42-48,176-187` already selects the query-only
  starter path; `:129-144` already self-tests it.
- Docs that still claim the ODBC backend: `BUILD.md:442-443,458`;
  `DEVELOPMENT.md:238-240,381,759-766`;
  `samples/csharp-sample/README.md:6-9,29-33,40,65-68,94-101,111-118`;
  `docs/developer/sidecar-guide.md:825-836,898-912`;
  `docs/test-specs/phase-2/query-tier.md:379-532,589-595` (the `--odbc`
  cursor/metadata contract) and `docs/test-specs/phase-5/sql-attributes.md:684,958`
  (references to the pruned policy tests); `docs/test-specs/phase-0/rust-starter.md:252`
  ("`samples_csharp` ... keep their current `with:` blocks" is now stale).

### Documentation updates the coder must make

- `BUILD.md:442-443,457-460`: the C# sample is a CSV starter; remove
  `--odbc`/`System.Data.Odbc`.
- `DEVELOPMENT.md:238-240`: only the Java sample keeps the catalog modules.
- `DEVELOPMENT.md:381`: the reduced suite count/description (after the run).
- `DEVELOPMENT.md:759-766`: CSV-only backend, no `OdbcBackend`, no `--odbc`.
- `samples/csharp-sample/README.md`: remove `--odbc`/`OdbcBackend` from the
  intro, usage block, run notes, layer tour, and the harness example (use
  `--queries --case customer_types --case longvarchar_20kb`).
- `docs/developer/sidecar-guide.md:825-836`: the golden replay runs against the mock and
  the Java sample, not "unchanged against the C# and Java samples"; the C#
  starter is lifecycle plus `--queries --case customer_types --case longvarchar_20kb`. Update the
  full-matrix claim (Java and the C# server suite exercise the retained
  surface; catalog/execute/set_pos/attributes are declared gaps).
- `docs/developer/sidecar-guide.md:898-912`: the C# sample is CSV-only and the `Backend`
  list is the starter's retained surface; note that it declares the catalog,
  attribute, execute, and set_pos gaps rather than implementing them.
- `docs/test-specs/phase-2/query-tier.md:379-532,589-595`: mark the `--odbc`
  cursor and metadata contracts superseded by this starter reduction and the
  test file removal.
- `docs/test-specs/phase-5/sql-attributes.md:684,958`: note the pruned
  `AttributePolicyTests`/`ConnectionPolicyTests`.
- `docs/test-specs/phase-0/rust-starter.md:252`: correct the sentence that says
  the C# job keeps its current `with:` block.

## Post-implementation acceptance commands

Run from the repository root in PowerShell.

```powershell
dotnet build samples\csharp-sample\src\Sidecar.csproj -c Release --nologo
dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --nologo
cargo build -q -p flex-odbc-test-harness
cargo build -q --release -p flex-odbc
$sidecar = "dotnet samples\csharp-sample\src\bin\Release\net10.0\CSharpSidecar.dll"
target\debug\flex-odbc-test-harness.exe --library --sidecar $sidecar
target\debug\flex-odbc-test-harness.exe --library --queries --case customer_types --case longvarchar_20kb --sidecar $sidecar
target\debug\flex-odbc-test-harness.exe --dll target\release\flex_odbc.dll --sidecar $sidecar
target\debug\flex-odbc-test-harness.exe --library --allow-unsupported --sidecar $sidecar
.\scripts\sample-conformance.ps1 -SelfTest
.\scripts\gate.ps1
git diff --stat -- test-data tools
```

The build, `dotnet test`, the three lifecycle/query harness runs, the
`--allow-unsupported` no-op run, the self-test, and the gate must pass; the
last line must be empty. The `C# sample` CI job must be green with the new
`with:` values, and the `Rust sample`, `Java sample`, and mock jobs unchanged.
A deliberate `--replay --allow-unsupported --queries --case customer_types --case longvarchar_20kb` run
is expected non-zero and is not acceptance (C1).

## Conflicts / pending

### C1 — ADR 0015 §4 vs §8: a HYC00 starter cannot pass the full function wave

- The disposition recorded in `docs/archive/deferred.md` for `0-rust-starter` applies
  verbatim: the function-replay tier gates the mock and Java only; a starter is
  gated on lifecycle plus its selected query case. The task record's `--replay`
  acceptance note is superseded. This spec changes no baseline,
  `PENDING_REPLAY`, or attribution entry. No new `docs/archive/deferred.md` item is
  needed.

### C2 — `--parameters` cannot run against the reduced starter

- `--case` filters only `query_baselines::query_cases()`, and the goal deletes
  parameter substitution. The two parameter cases would fail, so the starter
  invocation omits `--parameters` in `scripts/test.ps1`,
  `scripts/sample-conformance.ps1` starter mode, and CI. If a later task
  extends `--case` to the parameter tier, add `--parameters` back.

### C3 — the declaration is not exercised by the starter gate

- With no replay wave, the harness never measures skip coverage or raises a
  stale declaration for the 14 names. Their honesty is pinned by
  `HelloDeclaresTheStarterGaps` and the `HYC00` unit tests, not by the coverage
  table. `SQLPrepare`/`SQLDescribeParam` are deliberately absent because the
  lifecycle probes them and the starter implements them.

### C4 — the marker scan changes to match the host

- The current C# scan (`ParameterSubstitution.MarkerPositions`) stops at the
  first `]` and first `*/`; it does not honor the `]]` escape or nested block
  comments. The plan requires parity with `sdk/src/odbc/parameters.rs`, so the
  retained scan is brought to the host/Rust algorithm. This is a sample
  alignment, not a SQL Server capture deviation; no `docs/archive/deferred.md` item is
  recorded.

### C5 — advertised capability bits outlive their handlers

- The architect keeps `SupportsSetPos` and `SupportsOutputParameters` true while
  `SetPos` returns `HYC00` and output parameters are deleted, mirroring the
  Rust starter's hello (which no longer carries the removed normalized-SQL
  field). This is intentional; the harness skip rule
  cannot attribute a `HostLocal` `SetPos` `HYC00`, and the starter gate does not
  run the replay wave. `SupportsStaticCursor`/`SupportsBookmarks` are honored by
  the `customer_types` static path.

### C6 — the C# CI job and `test.ps1` keep their keys

- `samples_csharp`/`C# sample` and the internal job name `replay-csharp` stay
  stable so the required check is not renamed; only their arguments become
  query-only. `action.yml`/`sample-conformance.ps1` need no change; the coder
  only adds the two `with:` inputs and makes `test.ps1` forward the starter
  shape.
