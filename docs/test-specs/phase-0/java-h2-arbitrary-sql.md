# Java H2 arbitrary-SQL execution path (Phase 0, task `java-h2-arbitrary-sql`)

> **Superseded for bracket handling by ADR 0043:** the host leaves a bracketed
> identifier unchanged; `H2Backend` translates it to an ANSI double-quoted
> identifier for H2, so the raw bracketed spelling executes instead of failing
> with H2's SQLSTATE. The bracketed-spelling statements below record the
> original design.

`H2Backend` stops rejecting SQL the checked-in `QueryCatalog` does not
recognise. The catalog stays the fast path for the fixture queries and for
every catalog/metadata operation, but an ordinary-SQL catalog miss now executes
the host-normalized text on H2 through JDBC. A result set derives its wire
descriptor from `java.sql.ResultSetMetaData`, a searched DML reports its JDBC
update count, a DDL/`SET` statement is a plain non-query, and a batch advances
through the same fallback. The wire fallback delegates to the seam, so a wire
`{call ...}`/`{escape ...}`/`{guid '...'}` now serves the catalog-owned escape
records the seam already serves. Wire bytes, host, proto, escapes, parameter
substitution, pagination, and cancel stay unchanged. This is the Power BI
DirectQuery gap: aggregates that the fixture catalog does not enumerate must
reach H2 instead of failing `HYC00` with "unknown query".

This is sample-only. No ODBC reference page is fetched and no SQL Server
capture exists: ADR 0015 §2, ADR 0017 §3, and ADR 0018 §1/§3/§5 are normative,
and the task goal (Power BI DirectQuery, zero `HYC00`) is the authority for the
arbitrary fallback. Nothing under `tools/sqlserver-baseline/`,
`test-data/expected/`, `sdk/`, `proto/`, or `test-harness/` changes; no
`ScenarioDefinition`, `REQUIRED_SCENARIOS`, or `PENDING_REPLAY` entry is added.
The architect records the ADR-narrowing scope decision and the residual
JDBC-shaped metadata in `docs/archive/deferred.md`, and closes the open "H2 wire
execution does not serve the ODBC escapes" item this slice resolves.

## Reference

- No ODBC reference page applies: this is a sample-internal backend behind the
  sample seam, not an ODBC entrypoint, and no SQLSTATE surface or wire message
  changes shape. There is no SQL Server capture for this behaviour. ADR 0015
  §2, ADR 0017 §3, and ADR 0018 §1/§3/§5 own it.
- `docs/adr/0015-sample-implementations-and-conformance-tiers.md` §2
  (normalized ANSI execution; catalog-owned metadata; catalog-owned escapes).
- `docs/adr/0017-host-sql-normalization.md` §3 (`{call}`/`{escape}`/`{guid}`
  pass-through).
- `docs/adr/0018-connection-factory-seam.md` §1 (JDBC confined to the
  backend), §3 (the seam contract), §5 (catalog-owned metadata and escapes).
- Task goal: Power BI DirectQuery aggregates must reach H2 with zero `HYC00`
  (see the `java-h2-*` phase row in ADR 0018 §7 and
  `docs/test-specs/phase-4/power-bi-directquery-trace.md`).
- Prior fixtures: `docs/test-specs/phase-0/java-h2-query-path.md` (the
  normalized ANSI path and catalog ownership this slice extends) and
  `docs/test-specs/phase-0/java-h2-procedures-escapes.md` (the seam-owned
  escapes the wire fallback now reaches).

## Reference digest

Verbatim from ADR 0015 §2, the normalized-ANSI bullet:

```text
- H2 executes the host-normalized ANSI text the sidecar receives under ADR
  0017. Normalization is unconditional (ADR 0017 §7 stage 2): the sample no
  longer advertises a capability, and field 12 of `HelloResponse` is reserved.
  There is no `H2_EXECUTABLE`/`MODEL` per-query dispatch and no T-SQL
  dialect branch: one normalized statement shape reaches the backend, and the
  backend never translates T-SQL. A construct the normalizer leaves in T-SQL
  is either accepted by H2 as written or rejected.
```

Verbatim from ADR 0015 §2, the metadata bullet (the sentence this slice
narrows for the arbitrary fallback only):

```text
- The checked-in `ColumnCatalog`/`ResultSchema` model remains the source of
  result metadata and the catalog functions. The backend does **not** derive
  metadata from JDBC: H2's type names, sizes, and `INFORMATION_SCHEMA` rows do
  not reproduce the captured SQL Server-shaped baselines.
```

Verbatim from ADR 0015 §2, the escape-results bullet:

```text
- The catalog supplies the result metadata and the sidecar-owned escape
  results. `{call ...}`, `{escape ...}`, and `{guid '...'}` pass through the
  host normalizer unchanged (ADR 0017 §3); the backend handles them itself and
  returns the catalog's deterministic records rather than translating them to
  H2 syntax or `DatabaseMetaData`/`INFORMATION_SCHEMA` queries.
```

Verbatim from ADR 0017 §3, the pass-through paragraph:

```text
`{call ...}`, `{escape 'c'}`, and `{guid '...'}` are passed through unchanged
and are sidecar-owned. Translating `{call}` needs the database's
procedure-call syntax, and translating `{escape}` means rewriting the
associated `LIKE` predicate into an `ESCAPE` clause; the conservative
normalizer does neither. `{guid '...'}` is supported only when the data source
supports the GUID type, per the reference.
```

Verbatim from ADR 0018 §1:

```text
The gRPC router constructs sessions through `SessionBackend`, which combines
`SidecarBackend` with `ConnectionFactory`; `H2Backend` implements the seam and
the package-private `WireBackend` implements the wire surface it shares.
JDBC stays inside `H2Backend` and never appears in a seam signature or in
`SidecarBackend`.
```

Verbatim from ADR 0018 §3, the execute/fetch/schema/close rules:

```text
- `execute` is direct execution: it returns the result descriptor and the
  first bounded page. A later `execute` replaces the statement's cursor.
- `fetch` advances the cursor and returns the next bounded page. An exhausted
  cursor returns `DataPage.EMPTY`.
- `schema` reports the descriptor of the current or last result;
  `ResultSchema.empty()` means there is no result set.
- `close` frees a statement on the connection, and a connection's close frees
  its live statements. Close is best-effort and throws no checked exception,
  mirroring the host's best-effort `free_stmt` before a local free.
- `BackendException` is the only checked failure channel. It carries the
  five-character SQLSTATE and a human-readable message, so callers see the
  same error vocabulary the wire uses without seeing a protobuf message.
```

Verbatim from ADR 0018 §3, the result-set-only note this slice completes:

```text
This slice lands the result-set path. Non-query outcomes (affected rows,
row-count results, batches) and prepared execution are added with the sample
interfaces in the follow-on slice; `QueryResult` grows then, and the golden
test stays valid because it exercises a result set.
```

Verbatim from ADR 0018 §5, the catalog rule:

```text
Metadata stays catalog-owned: never `DatabaseMetaData`, never
`INFORMATION_SCHEMA`, and no `java.sql` types.
```

The digest is silent on the concrete JDBC metadata map, the non-query
classification, and the update-count carriage; the settled design below pins
them. No capture or reference ambiguity is involved.

## Scope decision

The catalog stays authoritative for the fixture queries and for every
catalog/metadata operation. A recognised query keeps `QueryCatalog`'s
`ResultSchema` and its deterministic kinds (`EMPTY`, `NON_QUERY`,
`AFFECTED_ROWS`, `NO_ROWS_AFFECTED`); `SQLTables`, `SQLColumns`, and the other
catalog calls keep their checked-in model rows and schemas. The JDBC-derived
metadata rule applies **only** to the arbitrary fallback: a text with no
catalog entry and no catalog-owned escape record executes on H2 and describes
its result set from `java.sql.ResultSetMetaData`.

This narrows ADR 0015 §2's blanket "does not derive metadata from JDBC"
sentence for this slice; the ADR is not edited. ADR 0018 §5 still holds for
every catalog function and every recognised query, and its "no `java.sql`
types" rule still holds for every seam signature: `ResultSetMetaData` is used
only inside `H2Backend`, never `DatabaseMetaData` and never
`INFORMATION_SCHEMA`. The task goal — Power BI DirectQuery aggregates reaching
H2 with zero `HYC00` — is the authority for the fallback.

## Implementation

1. **Catalog fast path unchanged.** `Statement.execute` still computes
   `normalized = QueryNormalizer.normalize(sql)` and consults
   `EscapeCatalog.lookup(normalized)` then `QueryCatalog.lookup(normalized)`.
   A recognised query keeps `spec.schema()` verbatim and its existing kind
   behaviour. The ten catalog methods are untouched.
2. **Remove the null-lookup rejection on the H2 path.** An ordinary-SQL
   catalog miss no longer throws `HYC00` "unknown query"; the text executes on
   H2 through JDBC. This applies to the seam and, through it, to wire
   `execDirect`, prepared `execute`, `moreResults`, and batches.
3. **Escapes stay first and unchanged.** `EscapeCatalog` hits serve the
   catalog-owned records exactly as today. Escape-shaped text is any normalized
   text containing `{call`, `{escape`, or `{guid`, wherever it occurs; text the
   model does not recognise keeps `HYC00`: the escape layer owns that shape, so
   it never reaches H2. This preserves the pre-slice outcome for an escape
   prefix inside a string literal. Only ordinary SQL falls through to H2.
4. **Arbitrary-path metadata from `ResultSetMetaData`.** On a result set:
   - `name` = `getColumnLabel(i)`;
   - `type_code` = the `java.sql.Types` → ODBC SQL type map below;
   - `column_size` = `getPrecision(i)`;
   - `decimal_digits` = `getScale(i)` for a decimal type, otherwise `0`;
   - `nullable` = `isNullable(i) != ResultSetMetaData.columnNoNulls`.
   The map: `DECIMAL`/`NUMERIC` → 3, `INTEGER` → 4, `BIGINT` → -5,
   `SMALLINT` → 5, `TINYINT` → -6, `REAL` → 7, `FLOAT` → 6, `DOUBLE` → 8,
   `BIT`/`BOOLEAN` → -7, `CHAR` → 1, `VARCHAR` → 12, `LONGVARCHAR` → -1,
   `BINARY` → -2, `VARBINARY` → -3, `TIMESTAMP` → 93. H2 `TINYINT` is signed;
   ODBC `SQL_TINYINT` (-6) is signed or unsigned and the host accepts the union
   range -128..=255, so it maps to `SQL_TINYINT` (column size 3, decimal digits
   0) and delivers negative values under type -6 (see
   `docs/test-specs/phase-10/java-signed-tinyint.md`).
   `DATE`/`TIME` and other wire types with no representable ODBC code are a
   residual for `java-power-bi-gaps`; no wire type is invented.
5. **Arbitrary-path values.** Reuse the existing per-type cell conversion,
   extending it only for mapped codes it does not yet handle (`-5`, `-6`, `2`,
   `1`, `7`, `-3`, ...). SQL NULL is `DataCell.NULL`. Values of an
   unrepresentable type keep the existing `HY000` failure.
6. **Non-query outcome.** When `jdbcStatement.execute(sql)` is false:
   - a searched DML (`INSERT`/`UPDATE`/`DELETE`/`MERGE`, classified by the
     normalized text's leading keyword) reports `getUpdateCount()` as the
     affected-row count, including an explicit `0`;
   - any other non-result statement (DDL, `SET`, ...) is a plain success with
     no count. H2 2.3.232 returns `getUpdateCount() == 0` for DDL, not `-1`, so
     the leading-keyword classification is the discriminator (architect
     decision, recorded below).
   `nocount` suppresses the arbitrary DML count exactly as the catalog path
   does.
7. **The seam carries the update count.** `backend/seam/QueryResult` grows an
   update-count field so `OperationResponse.affected_rows` is populated for
   arbitrary DML; an absent count means plain non-query. `proto/` does not
   change, and no `java.sql` type enters the seam signature.
8. **Wire fallback for every entrypoint.** Wire `execDirect`, prepared
   `execute`, `moreResults`, and a multi-statement batch all use the same
   fallback. A batch statement that misses the catalog is evaluated literally
   and its result, count, or none is served on advance. `splitStatements`,
   `ParameterSubstitution`, static-cursor `rowLimit`, the cancel token, and
   `isBusy`/`activate` slot behaviour are unchanged.
9. **Prepare and describe are unchanged.** `prepare` of unrecognised SQL still
   succeeds with no metadata and defers validation to execute; `describeParam`
   is unchanged.
10. **Wire escapes now serve the catalog records.** Because the wire fallback
    delegates to the seam, a wire `{call usp_customers}`, `{call usp_orders}`,
    `{escape ...}`, or `{guid '...'}` returns the same catalog-owned schema and
    rows the seam returns. Today the wire answers `HYC00`; this is the fix.
11. **JDBC confinement.** All new JDBC stays in `backend/H2Backend.java`; the
    `jdbcStaysConfinedToTheH2Backend` test stays green.

## Tests

Every scenario is an in-process JUnit 5 test. Seam scenarios live in
`samples/java-sample/src/test/java/dev/flexconnect/odbc/backend/H2QueryPathTest.java`;
wire scenarios live in `H2WireBackendTest.java`. Each test builds a fresh
backend (`H2Backend.load(TestData.dataDir())` or `TestData.backend()`) so DML
never leaks between tests.

| # | Scenario | File | What it proves |
|---|---|---|---|
| 1 | `normalizedTextRunsAsReceived` (revised) | `H2QueryPathTest` | the double-quoted alias keeps the catalog schema; the raw bracketed spelling executes on H2 and fails with H2's five-character SQLSTATE, not `HYC00` |
| 2 | `unknownTableFailsWithTheH2SqlState` (renamed from `unknownQueryIsHyc00`) | `H2QueryPathTest` | `select * from nowhere` reaches H2 and fails `42S02`, never `HYC00` |
| 3 | `arbitrarySelectMetadataComesFromJdbc` (new) | `H2QueryPathTest` | an aliased join-free select with no catalog entry derives label/type/size/scale/nullable from JDBC and pages 2/2/2 |
| 4 | `arbitrarySelectMapsJdbcTypesToWireTypes` (new) | `H2QueryPathTest` | the full JDBC→ODBC map (-5, 5, -6, 7, 1, 3, -3, 93, -7) and per-type cell conversion |
| 5 | `arbitraryAggregatesReturnJdbcMetadataAndValues` (new) | `H2QueryPathTest` | `count(*)` (-5), `sum` (3/20/2), and `group by` (12/2 plus 3/20/2) return JDBC metadata and fixture values, paged |
| 6 | `recognizedFixtureQueryKeepsItsCatalogSchema` (new guard) | `H2QueryPathTest` | an arbitrary `select name from customers` reports JDBC `VARCHAR` 12 while the recognised key still reports catalog `WVARCHAR` -9 |
| 7 | `execDirectRunsUnnormalizedTextOnH2` (revised from `execDirectMatchesOnlyTheNormalizedCatalog`) | `H2WireBackendTest` | normalized alias keeps the catalog schema; raw `[...]` fails on H2; unnormalized `TOP` succeeds with JDBC metadata (12/64); raw `{fn convert}` fails with H2's SQLSTATE |
| 8 | `unknownTableReachesH2` (renamed from `rejectsUnknownQueries`) | `H2WireBackendTest` | `select * from nowhere` fails `42S02`, not `HYC00`, with a diagnostic |
| 9 | `executeRequiresAPreparedStatement` (revised arm) | `H2WireBackendTest` | unknown prepared SQL still prepares, then execute fails with H2's SQLSTATE |
| 10 | `arbitrarySelectReturnsJdbcDerivedMetadata` (new) | `H2WireBackendTest` | wire `execDirect` serves an arbitrary select with JDBC-derived column metadata and rows |
| 11 | `arbitraryDmlReportsTheJdbcUpdateCount` (new) | `H2WireBackendTest` | wire update/insert report 4/1 and a zero-row delete reports an explicit `0` via `OperationResponse.affected_rows` |
| 12 | `arbitraryDdlSucceedsWithoutACount` (new) | `H2WireBackendTest` | arbitrary DDL is a plain success with no result, page, or count |
| 13 | `arbitraryBatchServesEachResultOnAdvance` (new) | `H2WireBackendTest` | an arbitrary aggregate + update + DDL batch serves count 6, then 4, then none, then `NO_DATA` |
| 14 | `preparedUnknownSelectReturnsJdbcMetadata` (new) | `H2WireBackendTest` | unknown SQL prepares with no metadata (unchanged) and execute returns the JDBC descriptor and rows |
| 15 | `wireCallEscapeServesTheCatalogRows` (new) | `H2WireBackendTest` | wire `{call usp_customers}` returns the catalog-owned 2-column/6-row escape result, paged |
| 16 | `arbitraryDmlUnderNocountReportsUnavailableCount` (review revision) | `H2WireBackendTest` | after `set nocount on`, an arbitrary DML reports `affected_rows_unavailable`, not a count |

Unchanged and kept green: `resultMetadataComesFromTheCatalog`,
`allTypesMetadataComesFromTheCatalog`, the catalog-method and parity tests,
`H2QueryFixtureCoverageTest` (3/3), `H2ProceduresEscapesTest` (including
`unknownCallIsHyc00` and `unknownEscapesAreHyc00`), `catalogLookupCovers...`,
`H2BackendTest`, `CatalogSeamParityTest`, `ConnectionFactoryGoldenTest`,
`WireBackendParityTest`, `RequestRouterTest`, `ConnectionPolicyTest`,
`AttributePolicyTest`, and the server tests.

## Expected outcomes

| # | Expected |
|---|---|
| 1 | schema `(alias -9/64/0/false)`, zero rows; the raw `[...]` text throws `BackendException` with a five-character state that is not `HYC00` (H2 `42000`) and a non-empty message |
| 2 | `BackendException("42S02", <non-empty>)` |
| 3 | schema `(customer_ref 4/32/0/false, customer_name 12/64/0/false)`; pages 2/2/2 with `hasMore` `true,true,false`; rows `(1,Alice)..(6,Frank)`; exhausted fetch is `DataPage.EMPTY` |
| 4 | schema `(big -5/64/0/true, small 5/16/0/true, tiny -6/3/0/true, r 7/24/0/true, ch 1/2/0/true, num 3/10/2/true, vb -3/2/0/true, ts 93/29/0/true, b -7/1/0/true)`; one row `(1,1,-1,1.5,"ab",1.00,0x0102,2024-01-02 03:04:05.123,true)` (the signed `TINYINT` delivers -1 under the `SQL_TINYINT` mapping; see `docs/test-specs/phase-10/java-signed-tinyint.md`) |
| 5 | `n` = `(-5/64/0/true)`, one row `6`; `total` = `(3/20/2/true)`, one row `19001.25`; grouped = `(country 12/2/0/false, total 3/20/2/true)`, pages 2/2, rows `(CA,7500.00),(DE,1000.00),(FR,3000.75),(US,7500.50)` |
| 6 | arbitrary schema type code 12; catalog key schema equals `QueryCatalog.lookup` and is `(name -9/64/0/false)` |
| 7 | normalized alias `-9/64`; raw `[...]` failure (5-char, not `HYC00`); `TOP` success with `(name 12/64)` and one `Alice` row; raw `{fn convert}` failure (5-char, not `HYC00`) |
| 8 | failure with `42S02`, non-empty message, no result |
| 9 | execute-before-prepare is `HY010`; after preparing `select * from missing_table`, execute fails with a five-character state that is not `HYC00` (`42S02`) |
| 10 | `(customer_ref 4/32/0/false, customer_name 12/64/0/false)`, 2 rows, `hasMore`; first row `(1,Alice)` |
| 11 | update -> `hasAffectedRows` 4; insert -> 1; zero-row delete -> `hasAffectedRows` 0; each with no result and no page |
| 12 | success, no `affectedRows`, no `affectedRowsUnavailable`, no result, no page |
| 13 | first result `(n -5/64/0/true)` one row `6`; `moreResults` -> `affectedRows` 4; next -> success with no count/result; next -> `NO_DATA` |
| 14 | prepare success with no result; execute success with `(customer_ref 4/32/0/false, customer_name 12/64/0/false)`, 2 rows, first `(1,Alice)` |
| 15 | `(customer_id 4/10, name -9/64)`, first page `(1,Alice),(2,Bob)`, `hasMore`; collected 6 rows ending `(6,Frank)` |
| 16 | `set nocount on` succeeds; the arbitrary update succeeds with `affected_rows_unavailable` set, no `affected_rows`, no result, no page |

## Test pin (normative)

1. **Fallback boundary.** Only ordinary SQL with no `QueryCatalog` entry takes
   the arbitrary path; a recognised query keeps its catalog `ResultSchema`, a
   catalog/metadata call keeps its model rows, and escape-shaped text (any
   occurrence of `{call`, `{escape`, or `{guid`) stays with the escape layer (a
   recognised spelling serves its record, any other spelling is `HYC00`).
2. **Metadata map.** The map, sizes, and decimal-digit rule are exactly §4
   above. `column_size` is `getPrecision`, so an H2 `INTEGER` reports 32 and a
   `VARCHAR(64)` reports 64; `decimal_digits` is `getScale` only for a mapped
   decimal type (3).
3. **Nullability.** `isNullable() != columnNoNulls` makes a `NOT NULL` table
   column false and an expression (`columnNullableUnknown`, 2) true. The
   fixture pins both.
4. **Non-query counts.** A searched DML (leading keyword `INSERT`, `UPDATE`,
   `DELETE`, or `MERGE`) returns its JDBC update count, including `0`. DDL and
   `SET` are plain successes with no count. `nocount` suppresses the count on
   the arbitrary DML path as on the catalog path.
5. **Seam carriage.** `QueryResult` carries the update count; the wire maps it
   to `OperationResponse.affected_rows` and maps an absent count to a plain
   success. `proto/` is untouched.
6. **Wire delegation.** `execDirect`, `execute`, `moreResults`, and batches
   route a catalog miss through the same seam fallback; `prepare` and
   `describeParam` keep today's behaviour; the wire escape delegation is the
   documented fix.
7. **H2-confined JDBC.** New JDBC stays in `backend/H2Backend.java`; no seam
   signature names a `java.sql` type.
8. **Unchanged and green.** Every test listed under "Unchanged and kept
   green" stays green.

This fixture is **test-first**. With the fixture in place and before the
implementation, `test-compile` passes and the focused run is red only on the
scenarios below.

Captured on this branch before the implementation:

```text
H2QueryFixtureCoverageTest: Tests run: 3, Failures: 0, Errors: 0
H2QueryPathTest:            Tests run: 17, Failures: 2, Errors: 4
H2WireBackendTest:          Tests run: 91, Failures: 9, Errors: 0
```

The review revision adds scenario 16 (`H2WireBackendTest` now runs 92 tests);
it is red before the arbitrary path exists and green after.

Red scenarios and their first error line:

```text
H2QueryPathTest.normalizedTextRunsAsReceived
  the text must reach H2, not fall back to the catalog: expected not HYC00
H2QueryPathTest.unknownTableFailsWithTheH2SqlState
  expected: <42S02> but was: <HYC00>
H2QueryPathTest.arbitrarySelectMetadataComesFromJdbc
  BackendException: unknown query
H2QueryPathTest.arbitrarySelectMapsJdbcTypesToWireTypes
  BackendException: unknown query
H2QueryPathTest.arbitraryAggregatesReturnJdbcMetadataAndValues
  BackendException: unknown query
H2QueryPathTest.recognizedFixtureQueryKeepsItsCatalogSchema
  BackendException: unknown query
H2WireBackendTest.execDirectRunsUnnormalizedTextOnH2
  expected not HYC00 but was HYC00
H2WireBackendTest.unknownTableReachesH2
  expected not HYC00 but was HYC00
H2WireBackendTest.executeRequiresAPreparedStatement
  expected not HYC00 but was HYC00
H2WireBackendTest.arbitrarySelectReturnsJdbcDerivedMetadata
  HYC00: expected success true but was false
H2WireBackendTest.arbitraryDmlReportsTheJdbcUpdateCount
  HYC00: expected success true but was false
H2WireBackendTest.arbitraryDdlSucceedsWithoutACount
  HYC00: expected success true but was false
H2WireBackendTest.arbitraryBatchServesEachResultOnAdvance
  HYC00: expected success true but was false
H2WireBackendTest.preparedUnknownSelectReturnsJdbcMetadata
  HYC00: expected success true but was false
H2WireBackendTest.wireCallEscapeServesTheCatalogRows
  HYC00: expected success true but was false
```

Every other test in the three classes passes. After implementation, all three
classes pass.

## Replay plan

- `DriverApi` methods needed: none; this task does not touch the harness.
- New `ScenarioDefinition`s: none. Every scenario is an in-process JUnit test,
  so none carries a `replay`/`portability` value. Classification for all 16
  scenarios is **n/a** (not `flex`, not `portable`, not `dm`, not `server`);
  nothing enters the golden replay set or `PENDING_REPLAY`.
- `REQUIRED_SCENARIOS` entries added or removed: none.
- `PENDING_REPLAY` entries added or removed: none. `docs/archive/deferred.md` records
  the JDBC-shaped metadata residual for `java-power-bi-gaps` and closes the
  open "H2 wire execution does not serve the ODBC escapes" item.
- Per-scenario outcome: after implementation, all 16 run green. Before
  implementation, the six seam scenarios and the nine wire scenarios in the
  recorded run were red; `arbitraryDmlUnderNocountReportsUnavailableCount`
  joined the fixture in the review revision and is green once the arbitrary
  path exists. `H2QueryFixtureCoverageTest` and every unchanged test are
  green.
- Assertions: the Java tests are the oracle; no capture, mock, SQL Server
  baseline, or ODBC reference is involved. `test-data/expected/*` is
  untouched.
- Every existing flex/portable scenario in the repository stays green; this
  task adds none.

## Acceptance commands

Run from the lane worktree root in PowerShell:

```powershell
mvn -B -q -f samples\java-sample\pom.xml test-compile
mvn -B -q -f samples\java-sample\pom.xml test '-Dtest=H2QueryPathTest,H2WireBackendTest,H2QueryFixtureCoverageTest'
mvn -B -q -f samples\java-sample\pom.xml test
```

Before implementation, the first command passes and the focused run fails only
on the scenarios above. After implementation, all three commands pass.

## Conflicts resolved

- **DDL update count (architect decision).** H2 2.3.232 returns `0` for
  `CREATE TABLE` (probed), indistinguishable from a zero-row DML by count
  alone, so the implementation classifies the non-query by the normalized
  text's leading keyword: `INSERT`/`UPDATE`/`DELETE`/`MERGE` report the JDBC
  count (including `0`), every other non-result statement is a plain success
  with no count. The fixture's expected outcomes are unchanged.
- **Escape miss (architect decision).** The escape layer owns escape-shaped
  text. An unrecognised `{call ...}`/`{escape ...}`/`{guid ...}` spelling
  stays `HYC00` and only ordinary SQL executes on H2, so
  `H2ProceduresEscapesTest.unknownCallIsHyc00` and `unknownEscapesAreHyc00`
  stay green as the fixture states.
- **H2 accepts `TOP`.** H2 2.3.232 accepts `select top 1 name ... order by
  ...`, so `execDirectRunsUnnormalizedTextOnH2` pins it as a successful
  arbitrary execution with JDBC metadata (`VARCHAR` 12/64), not as a miss or an
  H2 error.
- **H2 SQLSTATEs.** H2 rejects the raw bracketed identifier with `42000` and
  `{ fn convert(..., SQL_INTEGER) }` with `HY004`; the fixture pins the
  five-character shape and that it is not `HYC00`, and pins `42S02` only for
  the table-not-found case.
- **DATE/TIME residual.** The arbitrary map does not represent `DATE`/`TIME`
  (or other wire types with no ODBC code); those stay out of scope for
  `java-power-bi-gaps`. No wire type is invented.
- **No CSV change and no routing change.** `CsvBackend` is unchanged, and
  `H2Backend` is not wired into `GrpcOptions`; the default flip remains
  `java-h2-default-flip` (ADR 0018 §7).
- No SQL Server capture and no ODBC reference ambiguity are involved; ADR 0015
  §2, ADR 0017 §3, and ADR 0018 §1/§3/§5 are normative. `test-data/expected/*`,
  the SQL Server baseline, the mock, the harness, `sdk/`, and `proto/` are
  untouched.
