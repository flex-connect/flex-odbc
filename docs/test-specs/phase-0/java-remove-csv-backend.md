# Java sample CSV backend removal (Phase 0, task `java-backend-rename`)

Decision 2026-12-14: the Java sample (`samples/java-sample`) ships and tests H2
only. `CsvBackend` is removed as if it never existed, not renamed or aliased.
`H2Backend` is the only production backend. The wire `SidecarBackend`
dispatch/state/attribute/cursor/`setPos`/`getInfo`/batch policy that H2 inherits
is preserved byte-for-byte; the `QueryCatalog` allowlist (an unknown query is
still `HYC00`), the escapes, the catalog model, and the seeded CSV fixture stay.
`FLEX_ODBC_SAMPLE_BACKEND` keeps unset/blank/`h2` as H2; the retired `csv`
spelling is now an unknown value and exit 2.

This is sample-only. No ODBC reference page is fetched and no SQL Server capture
applies: this is a sample-internal backend behind the sample seam, not an ODBC
entrypoint, and no SQLSTATE surface or wire message changes. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, `test-data/` baselines,
`sdk/`, `proto/`, or `test-harness/` changes; no `ScenarioDefinition`,
`REQUIRED_SCENARIOS`, or `PENDING_REPLAY` entry is added or removed. The
architecture step records the removed evaluator in `docs/archive/deferred.md`; that is a
documentation update, not a replay change.

## Reference

- No ODBC reference page applies: the change is a sample-internal backend
  removal behind the sample seam, with no SQLSTATE or wire-message change.
  There is no SQL Server capture for this behavior.
- `docs/adr/0015-sample-implementations-and-conformance-tiers.md` §2 (H2
  conformance profile: the catalog model owns metadata and catalog rows; H2
  executes the host-normalized ANSI text) and §8 (migration/default flip; the
  strict tiers stay green).
- `docs/adr/0018-connection-factory-seam.md` §1 (the seam is the sample
  contract, not the wire contract; JDBC stays inside the H2 backend), §2 (seam
  types are sample-owned), §4 (one factory per data source, created by the
  composition root), §5 (catalog and metadata behind the seam), §6 (the golden
  test remains the parity guard), and §7 (the phasing rows).
- Prior fixtures: `docs/test-specs/phase-0/java-h2-default-flip.md`,
  `java-h2-query-path.md`, `java-h2-procedures-escapes.md`, and
  `java-csv-backend-seam.md`.

## Reference digest

Verbatim from ADR 0018 §1:

```text
The gRPC router keeps using `SidecarBackend` until the routing slice moves
controller construction through `ConnectionFactory`; the two surfaces coexist
during the migration. `CsvBackend` and the future H2 backend implement the
seam. JDBC, if used, stays inside the H2 backend implementation and never
appears in a seam signature or in `SidecarBackend`.
```

Verbatim from ADR 0018 §6:

```text
The adapter is contract scaffolding, not production behavior: it proves the
seam can carry a real scenario and gives the parity oracle.
`java-csv-backend-seam` and the H2 slices replace the adapter with the real
factories while keeping the scenario and comparison, so the test remains the
parity guard when the implementations land.
```

Verbatim from ADR 0015 §2, the metadata-ownership bullet:

```text
- The checked-in `ColumnCatalog`/`ResultSchema` model remains the source of
  result metadata and the catalog functions. The backend does **not** derive
  metadata from JDBC: H2's type names, sizes, and `INFORMATION_SCHEMA` rows do
  not reproduce the captured SQL Server-shaped baselines.
```

The digest is silent on the extracted base class, the selector's retired
spelling, and the guard's shape; the settled design below pins them. No capture
or reference ambiguity is involved.

## Settled design (normative)

1. **`WireBackend` keeps the former `CsvBackend` wire layer.** Extract the
   dispatch/state/attribute/cursor/`setPos`/`getInfo`/batch implementation into
   package-private abstract `dev.flexconnect.odbc.backend.WireBackend`
   implementing `SessionBackend`, behavior byte-for-byte identical. It declares
   `protected abstract QuerySelection evaluate(QueryCatalog.Spec spec, String
   sql, CancelToken cancel) throws BackendException;`, `protected abstract
   String sampleName();`, and an abstract `Connection connect(String)`.
2. **`H2Backend extends WireBackend`.** It keeps its JDBC seam, its `evaluate`
   override, `sampleName()` (`"flex-odbc H2 sample"`), `url()`, and idempotent
   `close()`; `freeEnv()` keeps dropping the database. JDBC stays confined to
   `H2Backend.java`; `WireBackend` never imports `java.sql`.
3. **The CSV-only pieces are deleted.** `backend/CsvBackend.java`,
   `model/QueryEvaluator.java`, and the `csv` selector branch are removed; the
   CSV seed fixture (`test-data/customers.csv`, `test-data/orders.csv`) is the
   H2 seed and stays. `QueryEvaluator.GUID_BYTES` moves into `EscapeCatalog`,
   its only user. No deprecated alias, no compatibility mode, no
   `ForwardOnlyBackend` rename, no "formerly"/"legacy" comments.
4. **Selector.** `GrpcOptions.sessionFactory`: unset/blank/`h2` (trimmed,
   case-insensitive) selects H2; anything else, including `csv`, `CSV`, and
   ` Csv `, throws `GrpcOptions.GrpcUsageException`; `Main` exits 2. The
   package-private data-injected `sessionFactory(String, Path)` overload stays
   for the tests, and the factory still reads the fixture lazily in `create()`.
5. **`QueryCatalog` is retained.** An unknown query is still `HYC00`; escapes,
   catalog calls, and seeds are unchanged. The wire text and bytes do not
   change.
6. **Test access.** Tests use only public `H2Backend` (`load(Path)`,
   `loadFromEnvironment()`, `url()`, `close()`, `connect(String)`), the
   interfaces `dev.flexconnect.odbc.controller.SessionBackend`,
   `dev.flexconnect.odbc.backend.SidecarBackend`, and
   `dev.flexconnect.odbc.backend.seam.ConnectionFactory`, and the inherited
   `SidecarBackend` methods. No test names `WireBackend`.

## Scenarios

All scenarios are JUnit 5 tests in `samples/java-sample/src/test/java`. There is
no harness scenario, no SQL Server capture, and no `replay`/`portability`
classification: every entry is **n/a**, so nothing enters the golden replay set
or `PENDING_REPLAY`.

### Changed acceptance tests

| # | Test | What it proves |
|---|---|---|
| 1 | `backend/JavaBackendLayoutTest#csvBackendSourceAndQueryEvaluatorAreGone` | `backend/CsvBackend.java` and `model/QueryEvaluator.java` do not exist under `src/main/java` |
| 2 | `backend/JavaBackendLayoutTest#noMainSourceNamesTheRemovedBackend` | no `.java` file under `src/main/java` contains the `CsvBackend` token (the guard assembles the token from two fragments, so the guard file itself never contains it) |
| 3 | `server/BackendSelectionTest#unsetBlankAndH2SelectTheH2Factory` | null/empty/blank/`h2`/`H2`/` h2 ` select a session whose `getInfo(17)` is `"flex-odbc H2 sample"` |
| 4 | `server/BackendSelectionTest#csvIsAUsageError` | `csv`, `CSV`, ` Csv ` throw `GrpcUsageException` naming the value, for both selector arities |
| 5 | `server/BackendSelectionTest#anyOtherValueIsAUsageError` | `bogus` throws `GrpcUsageException` naming the value, for both selector arities |
| 6 | `server/BackendSelectionTest#theEnvironmentSelectorMapsWithoutReadingData` | the one-argument selector returns a factory for null/blank/`h2` and throws for `bogus`, without reading `FLEX_ODBC_SAMPLE_DATA` |
| 7 | `server/BackendSelectionTest#h2FactoryCreatesASessionOverH2Data` | the H2 factory's `create()` reports the H2 name and pages the seeded customer select (2 rows, `hasMore`) |
| 8 | `support/TestData#backend()` (helper) | returns a fresh seeded `H2Backend` per call; callers compile unchanged |

### Rewritten or ported tests

| # | Test | What it proves |
|---|---|---|
| 9 | `backend/WireBackendParityTest#execDirectMatchesTheSeamAcrossAcceptedQueries` | the 19 normalized-ANSI queries return the same schema (pinned by `QueryCatalog`), rows, and page fields through the H2 seam and the H2 wire |
| 10 | `backend/WireBackendParityTest#catalogCallsMatchTheSeam` | all ten catalog calls return the same schema, rows, and page fields through both H2 surfaces; row counts 2/7/1/1/2/1/2/2/10/28 |
| 11 | `backend/WireBackendParityTest#prepareExecuteAndDescribeParamKeepTheWirePolicy` | prepare/execute/fetch, `describeParam` marker 1 `12/10/0/1`, marker 2 `07009`, unprepared `HY010`, and the parameterized execute returns Bob |
| 12 | `backend/WireBackendParityTest#statementAndConnectionAttributesKeepTheWirePolicy` | NOSCAN=1 succeeds and reads 1; MAX_ROWS is `HY092`; NOSCAN=7 is `HY024` and the read-back stays 1; unknown is `HY092`; ACCESS_MODE=1 succeeds and reads 1; ACCESS_MODE=2 and a null value are `HY024`; unknown connection attribute is `HY092` |
| 13 | `backend/WireBackendParityTest#moreResultsKeepsTheBatchPolicy` | direct and prepared two-result batches and a row-count-only intermediate advance identically: first page, second result, drained pages, then `NO_DATA`; the row-count step reports `affected_rows` 2 |
| 14 | `backend/WireBackendParityTest#staticCursorAndStartRowKeepTheSnapshotPolicy` | `staticCursor` with `rowLimit` 4 reports first page `firstRow` 1/`rowCount` 4, `fetch` startRow 2, then startRow 4 with no more rows |
| 15 | `backend/WireBackendParityTest#searchedDmlAndNonQueryKeepTheWirePolicy` | a searched DML reports `affected_rows` 2; `set nocount on` succeeds with no result/page |
| 16 | `backend/WireBackendParityTest#connectAndAuthValidationKeepTheWirePolicy` | empty `08001`; `FAIL` `28000`; anonymous/basic/integrated succeed; malformed Basic and no-kind are `HY000` |
| 17 | `backend/WireBackendParityTest#getInfoMatchesTheSeam` | `getInfo(17)` is `"flex-odbc H2 sample"` on both surfaces; 18 is `"0.1.0"`; 9999 is `HYC00` |
| 18 | `backend/H2QueryPathTest#executeMatchesTheWireAcrossAcceptedQueries` | every parity query's schema is `QueryCatalog.lookup(sql).schema()` and the H2 seam matches the H2 wire row-for-row and page-for-page |
| 19 | `backend/H2QueryPathTest#executePagesThroughTheSeam` | the customer select pages 2/2/2 with `hasMore` true/true/false, then empty; 6 rows total |
| 20 | `backend/H2QueryPathTest#catalogFunctionsComeFromTheCatalog` | every catalog call matches `TableCatalog`/`ColumnCatalog`/... `schema()` and `rows(filters)`; counts 2/7/1/1/2/1/2/2/10/28 |
| 21 | `backend/H2QueryPathTest#resultMetadataComesFromTheCatalog`, `#allTypesMetadataComesFromTheCatalog` | explicit catalog descriptors and `QueryCatalog` descriptors (unchanged) |
| 22 | `backend/H2QueryPathTest#normalizedTextRunsAsReceived`, `#tsqlOnlyCatalogTextIsRejectedByH2`, `#plainAnsiDmlExecutesOnH2`, `#emptyCatalogSchemaReturnsAnEmptyResult`, `#unknownQueryIsHyc00`, `#infoReturnsSampleOwnedValues`, `#connectionStringIsAcceptedAndIgnored`, `#closeIsIdempotentAndKeepsTheDatabaseQueryable` | the retained H2 seam behavior (unchanged) |
| 23 | `backend/H2WireBackendTest` (85 tests) | the ported former `CsvBackendTest` wire coverage now runs through H2: connection lifecycle and unknown ids, env attributes, exec/static snapshot/`setPos`/bookmarks, parameters/output parameters, marker mismatch `07002`, paging/fetch, catalog reads and filters and pages, prepared execution and re-execution, `describeParam`, cursor slot/`freeCursor`, `freeStmt`, `moreResults`-driven batch state, DDL/DML counts and `set nocount on`, query shapes, `getInfo`, and `refreshAuth` reply state; one already-cancelled token returns `HY008` with no result/page |
| 24 | `backend/CatalogSeamParityTest` (13), `backend/ConnectionFactoryGoldenTest` (1), `controller/SessionBackendTest` (1) | the seam-versus-wire golden and catalog parity now run through H2; `info(17)` is `"flex-odbc H2 sample"` |
| 25 | `controller/AttributePolicyTest` (3), `controller/ConnectionPolicyTest` (3), `controller/RequestRouterTest` (20) | the unchanged forwarded-attribute and router policy now constructs `H2Backend`; the CSV-only `integratedAllowUi` assertion is dropped, keeping the connect-success assertion |
| 26 | `backend/H2BackendTest` (8), `backend/H2ProceduresEscapesTest` (10), `backend/H2QueryFixtureCoverageTest` (3), `server/GrpcServerTest` (24) | unchanged and green: JDBC confinement, seed/metadata, consent-free query fixtures, procedures/escapes, and the gRPC server |
| 27 | `model/ParameterSubstitutionTest` (8), `model/QueryNormalizerTest` (1), `view/ResponseFactoryTest` (1) | untouched by the swap and still green: parameter substitution, text normalization, and reply assembly |

CSV-only coverage that is intentionally dropped: the `fromData`/200-row
synthetic fixture cancellation tests (their observation counts were a CSV
row-scan property), the `heldToken` zeroize probes, the `integratedAllowUi`
accessor assertion, and the CSV `load` error tests already covered by
`H2BackendTest`. The reachable wire behaviors (`setPos`, static-cursor paging,
`moreResults`, batch, connect/auth) are all retained through H2.

## Expected outcomes

| # | Expected |
|---|---|
| 1-2 | both layout assertions pass: the removed sources are absent and no main source names the removed type |
| 3 | `"flex-odbc H2 sample"` for every unset/blank/`h2` spelling |
| 4-5 | `GrpcUsageException` whose message contains the offending value |
| 6 | non-null factories for null/blank/`h2`; `bogus` throws |
| 7 | H2 name; the customer select returns 2 rows with `hasMore` |
| 9-10 | identical schema/rows/`hasMore`/`firstRow`/`rowCount` across the two H2 surfaces; catalog counts 2/7/1/1/2/1/2/2/10/28 |
| 11-17 | the exact SQLSTATEs, texts, counts, and page fields in the scenario table |
| 18-20 | seam equals wire equals the catalog model; 6 rows and `hasMore` true/true/false for the customer select |
| 21-27 | unchanged green assertions |

## Test-first red state

The fixture compiles before implementation (it names only symbols that already
exist: `H2Backend`, `SessionBackend`, `SidecarBackend`, `ConnectionFactory`), so
the red state is a runtime assertion, not a test-compilation failure. Captured
on this branch with the fixture in place:

```text
mvn -B -f samples\java-sample\pom.xml test-compile
  [INFO] BUILD SUCCESS

mvn -B -f samples\java-sample\pom.xml test "-Dtest=BackendSelectionTest,JavaBackendLayoutTest"
[ERROR] Tests run: 7, Failures: 3, Errors: 0, Skipped: 0

[ERROR] JavaBackendLayoutTest.csvBackendSourceAndQueryEvaluatorAreGone:38
  the removed backend source must not exist:
  ...\src\main\java\dev\flexconnect\odbc\backend\CsvBackend.java
  ==> expected: <false> but was: <true>
[ERROR] JavaBackendLayoutTest.noMainSourceNamesTheRemovedBackend:61
  no main source may name the removed backend, including comments
  ==> expected: <[]> but was: <[dev\flexconnect\odbc\backend\CsvBackend.java,
  dev\flexconnect\odbc\backend\H2Backend.java, dev\flexconnect\odbc\server\GrpcOptions.java]>
[ERROR] BackendSelectionTest.csvIsAUsageError:48 backend value csv
  ==> Expected ...GrpcOptions.GrpcUsageException to be thrown, but nothing was thrown.
```

The remaining 207 tests run green before implementation (`H2Backend` already
exists and inherits the wire layer), so the red set is exactly the removal
signal. The full-suite count after implementation is 210 JUnit tests (the
removed `CsvBackendTest` report is stale; `H2WireBackendTest` replaces it).

## Replay plan

- `DriverApi` methods needed: none; this task does not touch the harness.
- New `ScenarioDefinition`s: none. Every scenario is an in-process JUnit test,
  so none carries a `replay`/`portability` value. Classification for every
  scenario is **n/a**; nothing enters the golden replay set.
- `REQUIRED_SCENARIOS` entries added or removed: none.
- `PENDING_REPLAY` entries added or removed: none; no `docs/archive/deferred.md` entry
  is written by this fixture.
- Per-scenario outcome: before implementation, scenarios 1, 2, and 4 are red
  and the rest are green; after implementation, all 210 JUnit tests run green.
- Assertions: the Java tests are the oracle. No capture, mock, SQL Server
  baseline, or ODBC reference is involved; `test-data/expected/*` is untouched.
- Every existing flex/portable scenario in the repository stays green; this
  task adds none and the wire bytes are unchanged.

## Acceptance commands

Run from the lane worktree root in PowerShell:

```powershell
mvn -B -f samples\java-sample\pom.xml verify
```

`scripts\test.ps1` then packages `samples\java-sample\target\java-sidecar.jar`
and runs the harness wave against it (`replay-java`). The jar is not built in
this fixture, so the harness wave is recorded, not run here; `test-compile` and
the targeted suite are the commands run for the red-state capture.

## Conflicts / pending

- **Cancellation observation counts are not portable.** The removed CSV
  evaluator observed the token per source row; H2 observes it between pages.
  The fixture keeps one reachable assertion (an already-cancelled token returns
  `HY008` with no result/page) and drops the CSV row-count probes rather than
  pinning an H2-internal count. The wire cursor's page-level cancellation is
  unchanged and remains covered by the shared `RowCursor` path.
- **`heldToken` zeroize probes are no longer asserted.** The accessor becomes an
  implementation detail of the extracted base; the wire-level `refreshAuth`
  reply state (accept/reject/`08003`) remains pinned. If the coder keeps a
  package-private accessor, an optional backend-package test may restore the
  probe; this fixture does not require it.
- **No capture oracle.** The wire bytes are preserved by construction (the base
  extraction changes no logic); the seam-versus-wire parity through one H2
  instance plus the absolute SQLSTATE/reply assertions are the regression guard.
- No SQL Server capture and no ODBC reference ambiguity are involved; ADR 0015
  §2/§8 and ADR 0018 §1/§2/§4/§5/§6/§7 plus the settled design are normative.
  `test-data/expected/*`, the SQL Server baseline, the mock, the harness,
  `sdk/`, and `proto/` are untouched.
