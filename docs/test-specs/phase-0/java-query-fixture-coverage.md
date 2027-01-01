# Java query-fixture coverage (Phase 0, task `java-query-fixture-coverage`)

The Java sample's catalog owns the descriptor of every checked-in query case,
and its H2 backend executes the host-normalized text verbatim. This slice adds
the five extended `test-data/expected/query-baselines.json` cases to the
catalog and pins them with an in-process JUnit class (a sixth extended case,
`longvarchar_20kb`, was added later by `longvarchar-200kb-fixture`):
`empty_result`, `many_rows`, `scalar_edge_values`, `unicode_wchar`, and
`wide_text`. Today `QueryCatalog.lookup` answers only the three legacy cases
(`country_revenue`, `customer_types`, `order_types`); the five new keys fall
through to the `HYC00` catalog miss, so the fixture is red exactly there.

This is sample-internal, behind the sample seam. No ODBC entrypoint, wire
message, or SQLSTATE surface changes. Nothing under `tools/sqlserver-baseline/`,
`test-data/expected/`, `sdk/`, `proto/`, or `test-harness/` changes; no
`ScenarioDefinition`, `REQUIRED_SCENARIOS`, or `PENDING_REPLAY` entry is added.
The `docs/archive/deferred.md` entries record the pinned CI bar (see "Acceptance
commands") and the H2-only CSV gap.

## Reference

- **No ODBC reference page applies.** This is a sample-internal catalog and
  backend behind the sample seam, not an ODBC entrypoint, so there is no
  Returns table, SQLSTATE table, or argument rule to copy. The fixture is the
  checked-in capture; ADR 0015 §2 and ADR 0018 §1/§3/§5 own the behavior.
- `docs/adr/0015-sample-implementations-and-conformance-tiers.md` §2 (H2
  conformance profile; normalized ANSI execution; catalog-owned metadata).
- `docs/adr/0018-connection-factory-seam.md` §1 (JDBC confined to the backend),
  §3 (the execute/fetch/schema contract), §5 (catalog and metadata ownership).
- Fixture sources: `docs/test-specs/phase-0/query-fixture-cases.md` (the
  ten-case matrix and captured metadata) and
  `docs/test-specs/phase-0/query-fixture-portable-sql.md` (the ANSI/H2-common
  SQL: `N'...'` literals, `{ts '...'}` → `TIMESTAMP '...'`, 300-char literal).
- Prior fixture: `docs/test-specs/phase-0/java-h2-query-path.md` (the seam and
  the `PagePolicy` paging this class relies on).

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

Verbatim from ADR 0015 §2, the metadata-ownership bullet:

```text
- The checked-in `ColumnCatalog`/`ResultSchema` model remains the source of
  result metadata and the catalog functions. The backend does **not** derive
  metadata from JDBC: H2's type names, sizes, and `INFORMATION_SCHEMA` rows do
  not reproduce the captured SQL Server-shaped baselines.
```

Verbatim from ADR 0018 §1:

```text
JDBC, if used, stays inside the H2 backend implementation and never
appears in a seam signature or in `SidecarBackend`.
```

Verbatim from ADR 0018 §3, the execute/fetch/schema rules:

```text
- `execute` is direct execution: it returns the result descriptor and the
  first bounded page. A later `execute` replaces the statement's cursor.
- `fetch` advances the cursor and returns the next bounded page. An exhausted
  cursor returns `DataPage.EMPTY`.
- `schema` reports the descriptor of the current or last result;
  `ResultSchema.empty()` means there is no result set.
```

Verbatim from ADR 0018 §5, the catalog rule:

```text
Metadata stays catalog-owned: never `DatabaseMetaData`, never
`INFORMATION_SCHEMA`, and no `java.sql` types.
```

The digest is silent on the concrete keys, the page size, and the cell
encoding; the settled design below pins them from the checked-in capture and
the existing `java-h2-query-path.md` seam. No capture or reference ambiguity is
involved.

## Scenarios

All three scenarios are JUnit 5 tests in
`samples/java-sample/src/test/java/dev/flexconnect/odbc/backend/H2QueryFixtureCoverageTest.java`
(package `dev.flexconnect.odbc.backend`). They reference only existing
production symbols, so `mvn test-compile` passes before implementation.

| # | Scenario | Test | What it proves |
|---|---|---|---|
| 1 | `catalogLookupCoversTheExtendedFixtures` | `catalogLookupCoversTheExtendedFixtures` | `QueryCatalog.lookup(QueryNormalizer.normalize(key))` is non-null and its `schema()` equals the captured `ColumnSpec` list for each of the five new keys; the three legacy keys still resolve |
| 2 | `resultMetadataComesFromTheCatalogForTheExtendedFixtures` | `resultMetadataComesFromTheCatalogForTheExtendedFixtures` | through `H2Backend.load(TestData.dataDir())`, `statement.execute(key, 2)` returns a `QueryResult` whose `schema()` (and `statement.schema()`) equals the captured list, not JDBC metadata |
| 3 | `executedRowsMatchTheCapturedExtendedFixtures` | `executedRowsMatchTheCapturedExtendedFixtures` | draining every page with `Statement.fetch` yields the exact typed `DataCell` rows, and `fetch` after exhaustion is `DataPage.EMPTY` |

### Exact catalog keys (already lowercased)

The host normalizer maps `{ts '...'}` to `TIMESTAMP '...'` and preserves
`N'...'`; `QueryNormalizer.normalize` then lowercases and collapses
whitespace, so these are the `QueryCatalog` keys.

```text
empty_result:
select customer_id, name, country from customers where 1 = 0

many_rows:
select c.customer_id as customer_ref, o1.order_id as order_ref, o2.order_id as pair_ref from customers c cross join orders o1 cross join orders o2 where c.customer_id <= 3 order by customer_ref, order_ref, pair_ref

scalar_edge_values:
select cast(-2147483648 as int) as int_min, cast(2147483647 as int) as int_max, cast(0 as int) as int_zero, cast(null as int) as int_null, cast('' as varchar(10)) as text_empty, cast(null as varchar(10)) as text_null, cast(12345.67 as decimal(10,2)) as decimal_value, cast(null as decimal(10,2)) as decimal_null, cast(0.0 as double precision) as double_zero, cast(null as double precision) as double_null, cast(1 as bit) as bit_true, cast(null as bit) as bit_null, timestamp '2024-01-02 03:04:05.123' as ts_value, case when 1 = 0 then timestamp '2024-01-02 03:04:05.123' end as ts_null

unicode_wchar:
select n'café' as accented_text, n'😀' as emoji_text

wide_text:
select '<literal of exactly 300 lowercase chars = "abcdefghij" repeated 30 times>' as long_text, n'café' as accented_text
```

## Expected outcomes

| # | Expected |
|---|---|
| 1 | for each of the five keys: `lookup` is non-null and `spec.schema()` equals the captured list below; `country_revenue`, `customer_types`, `order_types` remain non-null |
| 2 | for each key: `result.schema()` and `statement.schema()` equal the captured list below |
| 3 | `empty_result` 0 rows; `many_rows` 147 rows, first `(1,1001,1001)`, last `(3,1007,1007)`, 49 rows per `customer_ref` 1/2/3, fully ordered; `scalar_edge_values` the single typed row below; `unicode_wchar` one row `("café", "😀")`; `wide_text` one row `(300-char text, "café")`; `fetch` after each cursor is `DataPage.EMPTY` |

### Captured metadata `(name, typeCode, columnSize, decimalDigits, nullable)`

- `empty_result`: customer_id (4,10,0,false); name (-9,64,0,false); country (12,2,0,false); 0 rows.
- `many_rows`: customer_ref (4,10,0,false); order_ref (4,10,0,false); pair_ref (4,10,0,false); 147 rows.
- `scalar_edge_values`: int_min (4,10,0,true); int_max (4,10,0,true); int_zero (4,10,0,true); int_null (4,10,0,true); text_empty (12,10,0,true); text_null (12,10,0,true); decimal_value (3,10,2,true); decimal_null (3,10,2,true); double_zero (6,53,0,true); double_null (6,53,0,true); bit_true (-7,1,0,true); bit_null (-7,1,0,true); ts_value (93,23,3,false); ts_null (93,23,3,true); one row.
- `unicode_wchar`: accented_text (-9,4,0,false); emoji_text (-9,2,0,false); one row.
- `wide_text`: long_text (12,300,0,false); accented_text (-9,4,0,false); one row.

### Captured `scalar_edge_values` row (typed cells)

`IntegerCell(-2147483648)`, `IntegerCell(2147483647)`, `IntegerCell(0)`,
`DataCell.NULL`, `TextCell("")`, `DataCell.NULL`,
`DecimalCell(DecimalValue(1234567, 2))`, `DataCell.NULL`, `DoubleCell(0.0)`,
`DataCell.NULL`, `BitCell(true)`, `DataCell.NULL`,
`TimestampCell(TimestampValue(2024,1,2,3,4,5,123000000))`, `DataCell.NULL`.

## Test pin (normative)

1. **No new production symbol in the test.** The class uses only
   `QueryCatalog.lookup`, `Spec.schema()`, `QueryNormalizer.normalize`,
   `H2Backend.load`/`connect`/`close`, and the seam/model records. It does
   **not** name any new `QueryCatalog.Kind` constant, so it cannot decide the
   implementation's enum shape. It compiles today and fails at runtime only on
   the five new keys (`lookup` → null; `execute` → `BackendException("HYC00",
   "unknown query")`).
2. **Catalog ownership.** `H2Backend.execute` reports `spec.schema()` verbatim;
   the test's expected schema equals the checked-in capture. A JDBC-derived
   schema (H2's `VARCHAR`/`INTEGER`/`BOOLEAN` names and sizes) would not match,
   so scenario 2 proves catalog ownership.
3. **Rows.** `H2Backend.evaluate` and the seam map each JDBC value by the
   catalog column `typeCode` (4 → integer, 3 → decimal, 6 → double, -7 → bit,
   -9/12 → text, 93 → timestamp, SQL NULL → `DataCell.NULL`). The test asserts
   typed `DataCell` equality, not string spelling.
4. **Paging.** The seam's `PagePolicy.pageSize` pages two rows: `maxRows = 2`
   is honored, a larger ask is clamped to 2, and a smaller non-zero ask is
   honored. `many_rows` therefore drains 74 seam pages (73 x 2 + 1) before the
   wire layer pages at `PAGE_SIZE = 500` (all 147 rows fit one wire page). The
   test asserts the full 147-row collection and the ordered sequence, never a
   wire split; the harness query tier owns the wire paging.
5. **Unicode source is ASCII-safe.** `café` and `😀` are built from `char`
   constants (`"caf" + (char) 0x00E9`, and the `0xD83D`/`0xDE00` surrogate
   pair), so the source file stays pure ASCII and compiles under any platform
   encoding; the 300-char literal is `"abcdefghij".repeat(30)`.
6. **Legacy untouched.** The three legacy keys still resolve; the class adds no
   key, no `Kind`, and no behavior the existing `H2QueryPathTest` covers.

## Replay plan

- `DriverApi` methods needed: none; this task does not touch the harness.
- New `ScenarioDefinition`s: none. Every scenario is an in-process JUnit test,
  so none carries a `replay`/`portability` value. Classification for all three
  is **n/a** (not `flex`, not `portable`, not `dm`, not `server`); nothing
  enters the golden replay set or `PENDING_REPLAY`.
- `REQUIRED_SCENARIOS` entries added or removed: none.
- `PENDING_REPLAY` entries added or removed: none. The architect records the
  pinned CI bar in `docs/archive/deferred.md`; the fixture itself adds no deferral.
- Mock/harness/sdk/proto/test-data changes: none. The mock `GOLDEN_CASES`
  mirror and `golden_queries_against_the_mock` already cover all ten cases
  from `query-fixture-portable-sql`; this slice does not reopen them.
- Per-scenario outcome: scenarios 1-3 are red before implementation (exact
  state below) and green after the coder adds the five `QueryCatalog` entries
  and their row models. Assertions: the Java tests are the oracle; no capture,
  mock, SQL Server baseline, or ODBC reference is involved.
- Every existing flex/portable scenario in the repository stays green; this
  task adds none.

## Acceptance commands

Run from the lane worktree root in PowerShell. Both must pass after
implementation; before implementation only the red state below holds.

```powershell
mvn -B -q -f samples\java-sample\pom.xml test-compile
mvn -B -q -f samples\java-sample\pom.xml test
```

The cross-implementation gate builds the Java sidecar from this branch and runs
the harness query wave with all ten case names plus the usual replay wave
(`scripts\test.ps1` packages the jar; the local wave is the `replay-java`
job). With a built jar:

```powershell
target\debug\flex-odbc-test-harness.exe --library --replay --queries --parameters `
  --case country_revenue --case customer_types --case order_types `
  --case empty_result --case many_rows --case scalar_edge_values `
  --case unicode_wchar --case wide_text --case longvarchar_20kb `
  --sidecar "java -jar samples\java-sample\target\java-sidecar.jar"
```

The coder extends the `$javaCaseArgs` default list in both places in
`scripts\test.ps1` (currently the three legacy `--case` names) to name all
ten. The required CI job `samples_java` stays pinned to
`case: country_revenue,customer_types,order_types` until
`java-strict-acceptance` removes it; this task does not edit
`.github/workflows/ci.yml`.

### Red state captured on this branch (fixture in place)

```text
[ERROR] Tests run: 3, Failures: 1, Errors: 2, Skipped: 0 -- in dev.flexconnect.odbc.backend.H2QueryFixtureCoverageTest
[ERROR] H2QueryFixtureCoverageTest.resultMetadataComesFromTheCatalogForTheExtendedFixtures <<< ERROR!
dev.flexconnect.odbc.backend.seam.BackendException: unknown query
[ERROR] H2QueryFixtureCoverageTest.catalogLookupCoversTheExtendedFixtures <<< FAILURE!
org.opentest4j.AssertionFailedError: select customer_id, name, country from customers where 1 = 0 ==> expected: not <null>
[ERROR] H2QueryFixtureCoverageTest.executedRowsMatchTheCapturedExtendedFixtures <<< ERROR!
dev.flexconnect.odbc.backend.seam.BackendException: unknown query
[ERROR] Tests run: 216, Failures: 1, Errors: 2, Skipped: 1
```

Only the three new tests fail; the other 213 tests (including the legacy
`H2QueryPathTest` cases) stay green. `mvn test-compile` passes.

## Conflicts / pending

- **CSV `QueryEvaluator` path is out of scope (pending exclusion).** The five
  new cases are H2-only here. `CsvBackend`/`QueryEvaluator` keeps answering
  only the three legacy cases; the shipped Java default is H2 (ADR 0015 §8), so
  the required query wave runs H2. Adding CSV row models for the five cases is
  not required by this slice and is not implemented; the `--case` selection is
  what names them, not a CSV fallback.
- **No reference/capture conflict.** The concrete keys, metadata, and rows come
  from the checked-in capture that `query-fixture-cases.md` and
  `query-fixture-portable-sql.md` already record; the SQL is H2-common. ADR
  0015 §2 and ADR 0018 §1/§3/§5 are normative.
- **The `--case` default list is the coder's edit.** The fixtures pin all ten
  names and the wave shape; `scripts\test.ps1` and CI selection stay
  implementation, not this fixture.
