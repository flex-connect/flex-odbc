# Java sample backend routing and H2 default flip (Phase 0, task `java-h2-default-flip`)

`H2Backend` extends `CsvBackend` and serves the unchanged wire
`SidecarBackend` surface the gRPC router dispatches on, so the shipped Java
sidecar runs H2 by default. `CsvBackend` becomes extensible through two
protected hooks: a query-evaluation hook (the CSV model is the default) and the
sample-name hook behind `SQLGetInfo(17)`. The composition root selects the
backend from `FLEX_ODBC_SAMPLE_BACKEND`: unset, blank, or `h2` is H2; `csv` is
CSV; anything else is a usage error and exit 2. JDBC stays confined to
`backend/H2Backend.java`.

This is sample-only. No ODBC reference page is fetched and no SQL Server
capture applies: this is a sample-internal backend behind the sample seam, not
an ODBC entrypoint, and no SQLSTATE surface or wire message changes. ADR 0015
§2/§8 and ADR 0018 §1/§4/§7 are normative, the settled design below pins the
rest, and the CSV seam is the parity oracle. Nothing under `tools/sqlserver-baseline/`,
`test-data/expected/`, `sdk/`, `proto/`, or `test-harness/` changes; no
`ScenarioDefinition`, `REQUIRED_SCENARIOS`, `PENDING_REPLAY`, or
`docs/archive/deferred.md` entry is added.

## Reference

- No ODBC reference page applies: this is a sample-internal backend behind the
  sample seam, not an ODBC entrypoint, and no SQLSTATE surface or wire message
  changes. There is no SQL Server capture for this behavior.
- `docs/adr/0015-sample-implementations-and-conformance-tiers.md` §2 (H2
  conformance profile) and §8 (migration/default flip; the strict tiers stay
  green).
- `docs/adr/0018-connection-factory-seam.md` §1 (JDBC confined to the backend),
  §4 (one factory per data source, created by the composition root), and §7
  (the `java-h2-default-flip` phase row).
- Prior fixtures: `docs/test-specs/phase-0/java-csv-backend-seam.md`,
  `java-h2-query-path.md`, and `java-h2-procedures-escapes.md`.
- Scheduling: `docs/archive/deferred.md`, "2026-12-14 — Java seam does not yet carry
  wire control operations" and "2026-12-13 — Java epic — scheduled".

## Reference digest

Verbatim from ADR 0015 §2, the H2 bootstrap bullet:

```text
- H2 runs as a named in-memory database with lower-cased identifiers and a
  `dbo` schema, seeded at startup from `test-data/customers.csv` and
  `test-data/orders.csv`, the same fixture the CSV samples read. Loading is
  lazy, once per accepted channel, as the CSV samples already do. Quoted
  identifiers remain case-sensitive, so the catalog emits them exactly as
  captured.
```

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

Verbatim from ADR 0015 §2, the metadata-ownership bullet:

```text
- The checked-in `ColumnCatalog`/`ResultSchema` model remains the source of
  result metadata and the catalog functions. The backend does **not** derive
  metadata from JDBC: H2's type names, sizes, and `INFORMATION_SCHEMA` rows do
  not reproduce the captured SQL Server-shaped baselines.
```

Verbatim from ADR 0015 §8, the Java H2 dispatch bullet:

```text
- **Java H2 dispatch.** The H2 backend and the default flip are the follow-on
  Java epic's work, recorded in `docs/archive/deferred.md`. The epic's acceptance run
  covers every replayable function scenario plus the query fixture, its
  parameter cases, and lifecycle step 0 with zero skips, and H2 executes the
  host-normalized ANSI text as §2 describes. Until the epic lands, the Java
  sample stays CSV-catalog-backed and its required job keeps its current
  strict tiers.
```

Verbatim from ADR 0015 §8, the acceptance-bar bullet:

```text
- **Acceptance bar.** The Java epic accepts when every replayable function
  scenario passes, plus the query fixture, its parameter cases, and lifecycle
  step 0 with zero skips. There is no literal scenario count in the bar: the
  harness's coverage tests assert the replayable set, and the acceptance run
  asserts the pass/pending/failed counts.
```

Verbatim from ADR 0018 §1:

```text
The gRPC router keeps using `SidecarBackend` until the routing slice moves
controller construction through `ConnectionFactory`; the two surfaces coexist
during the migration.
```

Verbatim from ADR 0018 §4, the composition rule:

```text
- A `ConnectionFactory` is created once per data source by the composition
  root, as `CsvBackend.load` is today.
```

Verbatim from ADR 0018 §7, this slice's phase row:

```text
| `java-h2-default-flip`, `java-strict-acceptance` | Routing and the shipped default flip; the strict acceptance bar |
```

The digest is silent on the selector shape, the hook signatures, and the
sample-name text; the settled design below pins them. No capture or reference
ambiguity is involved.

## Settled design (normative)

1. **`CsvBackend` becomes extensible and keeps its CSV wire behavior.** Drop
   `final`; add a protected constructor taking `SampleData`; add a protected
   hook `QuerySelection evaluate(QueryCatalog.Spec spec, String sql,
   CancelToken cancel) throws BackendException` whose default delegates to the
   existing `QueryEvaluator` (CSV ignores `sql`). Route the four
   `evaluator.evaluate(...)` call sites through the hook: the substituted SQL
   for the direct and prepared execute paths, the batch item's query in
   `moreResults`, and the first statement in `executeBatch`. Add a protected
   `sampleName()` used by wire `getInfo` 17; the CSV default is
   `"flex-odbc CSV sample"` and version 18 stays `"0.1.0"`.
2. **`H2Backend extends CsvBackend` and implements `ConnectionFactory`**, so it
   is also a `SessionBackend` through the inherited `SidecarBackend`. It
   overrides the `evaluate` hook to execute the SQL through its existing seam:
   one seam `Connection`/`Statement` per evaluation, drain pages with `fetch`
   until `hasMore` is false, check `cancel.isCancelled()` between pages and
   return null when cancelled, and return `QuerySelection(schema, allRows)`;
   let `BackendException` propagate so the wire call site maps its SQLSTATE. It
   overrides `sampleName()` to `"flex-odbc H2 sample"` and `freeEnv()` to also
   drop the H2 database. Its existing seam methods and the JDBC-confinement
   rule (`jdbcStaysConfinedToTheH2Backend`) stay.
3. **Composition root.** `Main` reads `FLEX_ODBC_SAMPLE_BACKEND` and passes a
   `SessionFactory` to `GrpcOptions.run(args, factory)`. Selection:
   unset/blank/`h2` -> H2 (the shipped default); `csv` (case-insensitive,
   trimmed) -> CSV; any other value -> stderr message and exit 2. `GrpcOptions`
   exposes public `sessionFactory(String)` (callable from `Main`, which is in a
   different package) plus a package-private data-injected
   `sessionFactory(String, Path)` used by the tests; the one-argument form
   delegates with the environment. A bad value throws the existing
   `GrpcOptions.GrpcUsageException`. No new CLI flag.
4. **README/DEVELOPMENT.md updates are implementation**, not this fixture.

## Scenarios

Scenario 1-9 are JUnit 5 tests in
`samples/java-sample/src/test/java/dev/flexconnect/odbc/backend/WireBackendParityTest.java`
(package `dev.flexconnect.odbc.backend`). Each builds a fresh
`CsvBackend.load(TestData.dataDir())` and `H2Backend.load(TestData.dataDir())`,
casts the H2 backend to `SessionBackend` (the compile-time assertion this slice
makes true), runs the same wire request sequence, and compares the full
protobuf replies. Scenarios 10-14 are JUnit 5 tests in
`samples/java-sample/src/test/java/dev/flexconnect/odbc/server/BackendSelectionTest.java`
(package `dev.flexconnect.odbc.server`).

| # | Scenario | What it proves |
|---|---|---|
| 1 | `execDirectMatchesTheCsvWireAcrossAcceptedQueries` | the 19-query normalized-ANSI parity list returns identical result/page replies and page fields through the H2 and CSV wire backends |
| 2 | `catalogCallsMatchTheCsvWire` | all ten catalog wire calls with the `java-h2-query-path` filters return identical replies (row counts 2/7/1/1/2/1/2/2/10/28) |
| 3 | `prepareExecuteAndDescribeParamMatchTheCsvWire` | prepare/execute/fetch for a query with and without `?`, and `describeParam` for marker 1, past-the-end, and not-prepared, are identical |
| 4 | `statementAndConnectionAttributesMatchTheCsvWire` | `SQL_ATTR_NOSCAN`, `SQL_ATTR_MAX_ROWS`, an out-of-set value, an unknown id, `SQL_ATTR_ACCESS_MODE`, and a null/non-integer value return identical `AttributeResponse`s |
| 5 | `moreResultsMatchesTheCsvWireForDirectAndPreparedBatches` | direct and prepared two-result-set batches, and a row-count-only intermediate, advance identically |
| 6 | `staticCursorAndStartRowMatchTheCsvWire` | `execDirect` with `staticCursor=true` and a `rowLimit`, then `fetch` with a nonzero `startRow`, return identical replies |
| 7 | `searchedDmlAndNonQueryMatchTheCsvWire` | a searched DML `update` reports the same `affected_rows` and a `set nocount on` non-query returns the same reply |
| 8 | `connectAndAuthValidationMatchTheCsvWire` | empty and `FAIL` connection strings, anonymous/basic/integrated material, and malformed material return identical `OperationResponse`s |
| 9 | `getInfoMatchesExceptTheSampleName` | `getInfo(17)`/`getInfo(18)`/an unsupported id have equal success/SQLSTATE; the DBMS name is the one intentional difference |
| 10 | `unsetBlankAndH2SelectTheH2Factory` | null, empty, blank, `h2`, `H2`, and ` h2 ` select a session whose `getInfo(17)` is `"flex-odbc H2 sample"` |
| 11 | `csvSelectsTheCsvFactory` | `csv`, `CSV`, and ` Csv ` select a session whose `getInfo(17)` is `"flex-odbc CSV sample"` |
| 12 | `anyOtherValueIsAUsageError` | `bogus` throws `GrpcUsageException` naming the value, for both selector arities |
| 13 | `theEnvironmentSelectorMapsWithoutReadingData` | the one-argument selector returns a factory for null/blank/`h2`/`csv` and throws for `bogus`, without reading the fixture |
| 14 | `h2FactoryCreatesASessionOverH2Data` | the H2 factory's `create()` builds a session whose `getInfo(17)` is the H2 name and whose select over the seeded fixture returns two rows with `hasMore` |

### Parity query list (scenario 1)

`maxRows = 2`; every page is fetched until `hasMore` is false.

```text
select customer_id from customers order by customer_id
select name from customers order by customer_id
select customer_id, name from customers order by customer_id
select customer_id from customers where customer_id <= 2 order by customer_id
select customer_id, name from customers where customer_id <= 2 order by customer_id
select order_id from orders where order_id <= 1003 order by order_id
select order_id, customer_id, revenue from orders where order_id <= 1003 order by order_id
select order_id, customer_id, revenue, order_ts, discount_rate, quantity, paid from orders order by order_id
select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id
select c.country, sum(o.revenue) as revenue from customers c join orders o on c.customer_id = o.customer_id group by c.country order by c.country
select cast(null as int) as nullable_value
select cast(null as int) as nullable_value from customers order by customer_id
select cast('1234.56' as varchar(20)) as num_text
select cast('12x' as varchar(20)) as num_text
select cast('2023-01-15' as varchar(20)) as date_text
select cast('10:30:00' as varchar(20)) as time_text
select cast('2023-01-15 10:30:00' as varchar(30)) as ts_text
select cast('2023-13-45' as varchar(20)) as bad_text
select 1 + 1
```

The catalog filters and expected row counts are the
`java-h2-query-path.md` scenario-5 table. Excluded from wire parity, as before:
`select 1` (both return an empty result), the interval probes (the host
preserves literal case, so the wire matches; the seam-only lowercase probe
stays pinned by `java-h2-query-path.md`), and the T-SQL-only/binary/GUID probes
(pending replay or host rejection, not wire parity).

## Expected outcomes

| # | Expected |
|---|---|
| 1 | for every query: identical `OperationResponse` sequences (result schema, every page, `hasMore`, `firstRow`, `rowCount`, `connectionId`) and identical `freeStmt` reply |
| 2 | each catalog call's full reply sequence is identical; row counts match the table above |
| 3 | prepare replies, execute/fetch replies, and `DescribeParamResponse`s are identical: marker 1 is `12/10/0/1`, marker 2 is `07009`, an unprepared statement is `HY010`; the parameterized execute returns Bob |
| 4 | `AttributeResponse`s are identical: NOSCAN=1 succeeds and reads back 1; MAX_ROWS is `HY092`; NOSCAN=7 is `HY024` and the read-back stays 1; unknown is `HY092`; ACCESS_MODE=1 succeeds and reads back 1; ACCESS_MODE=2 is `HY024`; a null value is `HY024`; unknown connection attribute is `HY092` |
| 5 | direct batch: first result page, `moreResults` second result, drained pages, then `NO_DATA` twice; row-count batch: `affected_rows` 2, then the third result, drained, then `NO_DATA`; prepared batch: execute first result, `moreResults` second result, drained, then `NO_DATA`; all identical |
| 6 | static snapshot of 4 rows: first page startRow 0, `fetch` startRow 2, `fetch` startRow 4; all replies identical |
| 7 | update reply is success with `affected_rows` 2; `set nocount on` is success with no result/page; both identical. `SQLRowCount` is host-local; the wire oracle is `affected_rows` |
| 8 | empty `08001`; `FAIL` `28000`; anonymous/basic/integrated success; malformed Basic and no-kind `HY000`; disconnect/freeConnect success; all `OperationResponse`s identical |
| 9 | equal success/SQLSTATE for 17/18/9999; 17 text is `"flex-odbc CSV sample"` for CSV and `"flex-odbc H2 sample"` for H2; 18 is `"0.1.0"` for both; 9999 is `HYC00` for both |
| 10 | each value selects a session whose `getInfo(17)` is `"flex-odbc H2 sample"` |
| 11 | each value selects a session whose `getInfo(17)` is `"flex-odbc CSV sample"` |
| 12 | `GrpcUsageException` whose message contains `bogus`; no factory is created |
| 13 | null/empty/blank/`h2`/`csv` return non-null factories without reading `FLEX_ODBC_SAMPLE_DATA`; `bogus` throws |
| 14 | `getInfo(17)` is `"flex-odbc H2 sample"`; the customer select returns 2 rows with `hasMore` |

## Test pin (normative)

1. **`CsvBackend` hook.** `final` is removed; the protected constructor takes
   `SampleData`. The protected `evaluate` hook's default calls the existing
   `QueryEvaluator.evaluate(spec, cancel)`. The four call sites pass the
   substituted SQL (direct and prepared execute), the batch item's query
   (`moreResults`), and the first statement (`executeBatch`). A thrown
   `BackendException` is mapped by the wire call site to a failure reply
   carrying its SQLSTATE; the CSV default never throws. The protected
   `sampleName()` returns `"flex-odbc CSV sample"` and wire `getInfo(17)` uses
   it; `getInfo(18)` stays `"0.1.0"`.
2. **`H2Backend` shape.** `H2Backend extends CsvBackend` and implements
   `ConnectionFactory`. It keeps its seam `connect(String)`, `close()`, the
   private `SeamConnection`/`SeamStatement`, and the JDBC confinement. The
   `evaluate` override opens one seam connection and statement per evaluation,
   drains with `fetch` until `hasMore` is false, observes
   `cancel.isCancelled()` between pages (null when cancelled), and returns the
   seam schema plus every row. `sampleName()` is `"flex-odbc H2 sample"`.
   `freeEnv()` calls the inherited `freeEnv()` and then drops the database;
   `close()` stays idempotent.
3. **Selector.** `GrpcOptions.sessionFactory(String)` is public because `Main`
   lives in `dev.flexconnect.odbc` while `GrpcOptions` is in
   `dev.flexconnect.odbc.server`; the data-injected
   `sessionFactory(String, Path)` stays package-private for the tests. The value is trimmed and
   lower-cased; null/blank/`h2` selects the H2 factory, `csv` selects the CSV
   factory, and anything else throws `GrpcUsageException` with the value in the
   message. The returned factory resolves its fixture lazily inside `create()`
   (as `CsvSessionFactory` does today): the one-argument form calls
   `loadFromEnvironment()`, the two-argument form calls `load(path)`, so
   constructing the factory never reads the fixture and never reads
   `FLEX_ODBC_SAMPLE_DATA`. `GrpcOptions.run(String[], SessionFactory)` accepts
   the factory from `Main`; a usage error prints to stderr and exits 2.
4. **No new wire behavior.** The protobuf messages, `SidecarBackend`,
   `RequestRouter`, and the handlers are unchanged. The H2 wire path uses the
   inherited `SidecarBackend` methods and the overridden hook.
5. **Unchanged and green.** `CsvBackendTest`, `H2BackendTest`,
   `H2QueryPathTest`, `H2ProceduresEscapesTest`, `RequestRouterTest`,
   `SessionBackendTest`, `ConnectionFactoryGoldenTest`,
   `CatalogSeamParityTest`, `ConnectionPolicyTest`, `AttributePolicyTest`, and
   the server tests stay unchanged and green.

This fixture is **test-first**. Before implementation, `test-compile` fails
only on the missing symbols this slice adds. Captured on this branch with the
fixture in place:

```text
[ERROR] COMPILATION ERROR :
[ERROR] WireBackendParityTest.java:[108,16] incompatible types:
dev.flexconnect.odbc.backend.H2Backend cannot be converted to
dev.flexconnect.odbc.controller.SessionBackend
[ERROR] BackendSelectionTest.java:[38,37] cannot find symbol
  symbol:   method sessionFactory(java.lang.String,java.nio.file.Path)
  location: class dev.flexconnect.odbc.server.GrpcOptions
[ERROR] BackendSelectionTest.java:[48,37] cannot find symbol
  symbol:   method sessionFactory(java.lang.String,java.nio.file.Path)
  location: class dev.flexconnect.odbc.server.GrpcOptions
[ERROR] BackendSelectionTest.java:[57,30] cannot find symbol
  symbol:   method sessionFactory(java.lang.String,java.nio.file.Path)
  location: class dev.flexconnect.odbc.server.GrpcOptions
[ERROR] BackendSelectionTest.java:[62,30] cannot find symbol
  symbol:   method sessionFactory(java.lang.String)
  location: class dev.flexconnect.odbc.server.GrpcOptions
[ERROR] BackendSelectionTest.java:[67,34] cannot find symbol
  symbol:   method sessionFactory(<nulltype>)
  location: class dev.flexconnect.odbc.server.GrpcOptions
[ERROR] BackendSelectionTest.java:[68,34] cannot find symbol
  symbol:   method sessionFactory(java.lang.String)
  location: class dev.flexconnect.odbc.server.GrpcOptions
[ERROR] BackendSelectionTest.java:[69,34] cannot find symbol
  symbol:   method sessionFactory(java.lang.String)
  location: class dev.flexconnect.odbc.server.GrpcOptions
[ERROR] BackendSelectionTest.java:[70,34] cannot find symbol
  symbol:   method sessionFactory(java.lang.String)
  location: class dev.flexconnect.odbc.server.GrpcOptions
[ERROR] BackendSelectionTest.java:[73,30] cannot find symbol
  symbol:   method sessionFactory(java.lang.String)
  location: class dev.flexconnect.odbc.server.GrpcOptions
[ERROR] BackendSelectionTest.java:[78,45] cannot find symbol
  symbol:   method sessionFactory(java.lang.String,java.nio.file.Path)
  location: class dev.flexconnect.odbc.server.GrpcOptions
[ERROR] Failed to execute goal org.apache.maven.plugins:maven-compiler-plugin:3.15.0:testCompile
(default-testCompile) on project java-sidecar: Compilation failure
```

Every error names only a symbol this slice adds. `src/main` compiles and
checkstyle passes in that state (the failure is in `testCompile`); `mvn test`
fails at the same test-compilation step. After implementation, both acceptance
commands pass.

## Replay plan

- `DriverApi` methods needed: none; this task does not touch the harness.
- New `ScenarioDefinition`s: none. Every scenario is an in-process JUnit test,
  so none carries a `replay`/`portability` value. Classification for all 14
  scenarios is **n/a** (not `flex`, not `portable`, not `dm`, not `server`);
  nothing enters the golden replay set or `PENDING_REPLAY`.
- `REQUIRED_SCENARIOS` entries added or removed: none.
- `PENDING_REPLAY` entries added or removed: none; no `docs/archive/deferred.md` entry
  is written by this fixture.
- Per-scenario outcome: before implementation, `test-compile` fails only on the
  missing symbols above, so all 14 are red; after implementation, all 14 run
  green. Scenarios 1-8 and 14 also exercise the H2 seam through the wire path;
  scenarios 9-13 pin the one intentional difference and the selector.
- Assertions: the Java tests are the oracle; no capture, mock, SQL Server
  baseline, or ODBC reference is involved. `test-data/expected/*` is untouched.
- Every existing flex/portable scenario in the repository stays green; this
  task adds none. The green replay set's query texts are catalog keys both
  seams answer identically; the T-SQL/binary/GUID/interval probes are pending
  replay or rejected by the host normalizer, and the wire path preserves
  literal case so the interval probes match when they do replay.

## Acceptance commands

Run from the lane worktree root in PowerShell:

```powershell
mvn -B -f samples\java-sample\pom.xml verify
```

`scripts\test.ps1` then packages `samples\java-sample\target\java-sidecar.jar`
and runs the harness wave against it (the `replay-java` job in the script):

```powershell
target\debug\flex-odbc-test-harness.exe --library --replay --queries --parameters `
  --case country_revenue --case customer_types --case order_types `
  --sidecar "java -jar samples\java-sample\target\java-sidecar.jar"
```

The jar is not built in this fixture, so the harness wave is recorded, not run;
`mvn test-compile` and `mvn test` are the commands run here.

## Conflicts / pending

- **Data-injected selector overload.** The one-argument selector reads
  `FLEX_ODBC_SAMPLE_DATA` inside `create()`, so a CI run without that variable
  cannot exercise the mapping behaviorally. The fixture pins a package-private
  `sessionFactory(String, Path)` overload for the tests; it is not a CLI flag
  and does not change production behavior.
- **Wire escape gap (reported, not redesigned).** The `evaluate` hook is
  reached only after `QueryCatalog.lookup` succeeds, so `{call ...}`,
  `{escape ...}`, and `{guid '...'}` texts are a catalog miss on the wire and
  return `HYC00`, while the H2 seam serves them. No replay or query fixture
  contains those texts (they appear only in the host normalization fixture),
  so the required Java job's tiers are unaffected; the seam behavior stays
  pinned by `java-h2-procedures-escapes.md`. The architect should decide
  whether a later slice routes escapes on the wire.
- **`SQLRowCount` is host-local.** The wire oracle for a searched DML is
  `OperationResponse.affected_rows`; the host's cached count is not a wire
  field.
- **H2-owned SQLSTATEs.** A catalog key H2 cannot parse carries H2's own
  five-character SQLSTATE (or `HY000` when absent); those probes are pending
  replay or host-rejected and are not part of wire parity.
- No SQL Server capture and no ODBC reference ambiguity are involved; ADR 0015
  §2/§8 and ADR 0018 §1/§4/§7 plus the settled design are normative.
  `test-data/expected/*`, the SQL Server baseline, the mock, the harness,
  `sdk/`, and `proto/` are untouched.
