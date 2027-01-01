# Java H2 normalized ANSI query path (Phase 0, task `java-h2-query-path`)

> **Superseded for bracket handling by ADR 0043:** the host leaves a bracketed
> identifier unchanged; `H2Backend` translates it to an ANSI double-quoted
> identifier for H2, so the raw bracketed spelling executes instead of
> returning `HYC00`. The bracketed-spelling statements below record the
> original design.

`H2Backend` implements `dev.flexconnect.odbc.backend.seam.ConnectionFactory`
and executes the host-normalized ANSI text exactly as the sidecar receives it.
There is no `H2_EXECUTABLE`/`MODEL` per-query dispatch and no T-SQL dialect
branch. Result metadata and every catalog-function row come from the checked-in
catalog model, never JDBC metadata or `INFORMATION_SCHEMA`. JDBC stays confined
to `backend/H2Backend.java`. This slice does not implement `SidecarBackend` or
`SessionBackend`; routing and the shipped default stay CSV until
`java-h2-default-flip` (ADR 0018 §7).

This is sample-only. No ODBC reference page is fetched and no SQL Server
capture exists: ADR 0015 §2 and ADR 0018 §1/§3/§5/§7 are normative, and the
CSV seam is the parity oracle. Nothing under `tools/sqlserver-baseline/`,
`test-data/expected/`, `sdk/`, `proto/`, or `test-harness/` changes; no
`ScenarioDefinition`, `REQUIRED_SCENARIOS`, `PENDING_REPLAY`, or
`docs/archive/deferred.md` entry is added.

## Reference

- No ODBC reference page applies: this is a sample-internal backend behind the
  sample seam, not an ODBC entrypoint, and no SQLSTATE surface or wire message
  changes. ADR 0015 §2 and ADR 0018 own the behavior.
- `docs/adr/0015-sample-implementations-and-conformance-tiers.md` §2 (H2
  conformance profile; normalized ANSI execution; catalog-owned metadata).
- `docs/adr/0018-connection-factory-seam.md` §1 (JDBC confined to the backend),
  §3 (the seam contract), §5 (catalog and metadata ownership), §7 (the
  `java-h2-*` phase row).
- Prior fixture: `docs/test-specs/phase-0/java-h2-bootstrap.md` (the class,
  database, and seed this slice extends).
- Scheduling: `docs/archive/deferred.md`, the "2026-12-13 — Java epic — scheduled"
  entry (H2 implementing the seam with JDBC confined to the backend).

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

Verbatim from ADR 0018 §5, the catalog rule:

```text
Metadata stays catalog-owned: never `DatabaseMetaData`, never
`INFORMATION_SCHEMA`, and no `java.sql` types.
```

Verbatim from ADR 0018 §7, this slice's phase row:

```text
| `java-h2-*` | H2 bootstrap, normalized ANSI query path, procedures and escapes, all behind the seam with JDBC confined to the backend |
```

The digest is silent on the JDBC mapping and the default schema; the settled
design below pins them, and the CSV seam is the oracle for rows and pages. No
capture or reference ambiguity is involved.

## Scenarios

All scenarios except the last are JUnit 5 tests in
`samples/java-sample/src/test/java/dev/flexconnect/odbc/backend/H2QueryPathTest.java`
(package `dev.flexconnect.odbc.backend`). Each test builds a fresh
`H2Backend.load(TestData.dataDir())` and closes it in `finally`, because DML
mutates the in-memory database. The CSV oracle is `TestData.backend()`.

| # | Scenario | What it proves |
|---|---|---|
| 1 | `executeMatchesTheCsvSeamAcrossAcceptedQueries` | every normalized ANSI SELECT in the parity list returns the same schema, every row across pages, and the same page fields through the H2 and CSV seam factories |
| 2 | `executePagesLikeTheCsvSeam` | `maxRows = 2` on the 6-row customer select is 3 pages of 2 with `hasMore` `true,true,false`; a fetch after exhaustion is `DataPage.EMPTY` and stays empty |
| 3 | `resultMetadataComesFromTheCatalog` | `select name from customers order by customer_id` reports `ColumnSpec("name", -9, 64, 0, false)` from `QueryCatalog`, not H2's JDBC `VARCHAR` metadata |
| 4 | `allTypesMetadataComesFromTheCatalog` | the all-types customer select reports the catalog's `(4, -9, 12, 93, 3, -7, 6)` type codes and sizes, equal to `QueryCatalog.lookup(sql).schema()` |
| 5 | `catalogFunctionsComeFromTheCatalog` | all ten catalog methods return the same schema, rows, and page fields as the CSV seam for the same filters (counts 2/7/1/1/2/1/2/2/10/28), proving no `INFORMATION_SCHEMA` |
| 6 | `normalizedTextRunsAsReceived` | `select name as "café😀" from customers where 1 = 0` returns the catalog alias schema and zero rows; the raw bracketed spelling is `HYC00`, so there is no rewrite or fallback |
| 7 | `tsqlOnlyCatalogTextIsRejectedByH2` | the catalog keys `set nocount on` and the `uniqueidentifier` cast reach H2 and throw `BackendException` with a five-character SQLSTATE that is not `HYC00`, never catalog rows |
| 8 | `plainAnsiDmlExecutesOnH2` | `update customers set name = name where customer_id <= 2` executes on H2 and returns `ResultSchema.empty()` with `DataPage.EMPTY`; the statement still selects afterwards |
| 9 | `emptyCatalogSchemaReturnsAnEmptyResult` | `select 1` (catalog `EMPTY`) still executes but returns `ResultSchema.empty()` and `DataPage.EMPTY` without reading the H2 row; fetch is empty and the next execute works |
| 10 | `unknownQueryIsHyc00` | `select * from nowhere` is `HYC00` with a non-empty message |
| 11 | `infoReturnsSampleOwnedValues` | `info(17)` is `"flex-odbc H2 sample"`, `info(18)` is `"0.1.0"`, any other id is `HYC00` |
| 12 | `connectionStringIsAcceptedAndIgnored` | `connect("DSN=mock")` and `connect("")` both succeed and execute; the data source is the loaded CSV fixture |
| 13 | `closeIsIdempotentAndKeepsTheDatabaseQueryable` | statement and connection close are idempotent; a connection close keeps the database queryable; `H2Backend.close()` drops it and a later `connect` throws `BackendException` |
| 14 | `jdbcStaysConfinedToTheH2Backend` (existing, `H2BackendTest`) | `java.sql`/`DriverManager` still appear only in `backend/H2Backend.java`; unchanged because no new production file is added |

### Parity query list (scenario 1)

The normalized ANSI text both seams answer identically. `maxRows = 2`.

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

Excluded from parity, pinned separately: `select 1` (catalog `EMPTY` returns an
empty result while H2 returns a row; scenario 9), the interval-literal and
interval-text probes (the CSV model uppercases the string content while H2
returns the literal as written), the `uniqueidentifier` cast and
`set nocount on` (scenario 7; the `varbinary` probe is not needed), the
`where 1 = 0` metadata probes (the alias one is scenario 6; the others are
zero-row pages already covered by the parity and empty-result paths), and the
wide descriptor-field aliases (scenario 6).

### Catalog filters and expected counts (scenario 5)

| Method | Filters | Rows |
|---|---|---|
| `tables` | `TableFilters.NONE` | 2 |
| `columns` | `(null, null, "customers", null)` | 7 |
| `primaryKeys` | `(null, null, "customers")` | 1 |
| `foreignKeys` | `(null, null, "customers", null, null, "orders")` | 1 |
| `statistics` | `(null, null, "customers", 1, 0)` | 2 |
| `specialColumns` | `(null, null, "customers", 1, 0, 0)` | 1 |
| `procedures` | `ProceduresFilters.NONE` | 2 |
| `procedureColumns` | `ProcedureColumnsFilters.NONE` | 2 |
| `tablePrivileges` | `TablePrivilegeFilters.NONE` | 10 |
| `columnPrivileges` | `(null, null, "customers", null)` | 28 |

## Expected outcomes

| # | Expected |
|---|---|
| 1 | for every parity query: identical `ResultSchema`, identical `List<DataRow>`, identical `hasMore`, `firstRow`, and `rowCount` sequences |
| 2 | pages `[2,2,2]`; `hasMore` `[true,true,false]`; `fetch` after the last page equals `DataPage.EMPTY` twice; collected rows 6 |
| 3 | schema equals `new ResultSchema(List.of(new ColumnSpec("name", -9, 64, 0, false)))` and `QueryCatalog.lookup(sql).schema()`; `statement.schema()` equals it |
| 4 | schema equals the seven explicit `ColumnSpec`s and `QueryCatalog.lookup(sql).schema()`; `name` is `-9/64`, not JDBC `VARCHAR` |
| 5 | each method's schema, rows, `hasMore`, `firstRow`, and `rowCount` equal the CSV seam's; row counts match the table above |
| 6 | schema is `ColumnSpec(alias, -9, 64, 0, false)`; zero rows; the bracketed spelling is `HYC00` |
| 7 | both texts throw `BackendException`; `sqlState().length() == 5`; `sqlState() != "HYC00"`; message non-empty |
| 8 | `result.schema()` is `ResultSchema.empty()`; `result.page()` equals `DataPage.EMPTY`; the following select's first page is 2 rows with `hasMore` |
| 9 | `select 1` returns empty schema and `DataPage.EMPTY`; `fetch` is `DataPage.EMPTY`; `select 1 + 1` returns `IntegerCell(2)` |
| 10 | `HYC00`; message non-empty |
| 11 | `InfoValue.Text("flex-odbc H2 sample")`, `InfoValue.Text("0.1.0")`, `HYC00` with a non-empty message |
| 12 | both connection strings return a usable seam connection; the customer select's first page is 2 rows |
| 13 | no throw from either repeated close; a new connection still selects; `connect` after `H2Backend.close()` throws `BackendException`; the second `H2Backend.close()` is a no-op |
| 14 | the only file containing `java.sql`/`DriverManager` is `backend/H2Backend.java`; unchanged |

## Test pin (normative)

1. **Class and seam.** `H2Backend` implements
   `dev.flexconnect.odbc.backend.seam.ConnectionFactory` and does **not**
   implement `SidecarBackend` or `SessionBackend`. No new production file is
   added: the seam `Connection` and `Statement` implementations are private
   static nested classes in `backend/H2Backend.java`, mirroring
   `CsvBackend.SeamConnection`/`SeamStatement`. `java.sql` and `DriverManager`
   stay in that file only; no `java.sql` type appears in a seam signature,
   `model/`, `controller/`, `server/`, `view/`, or `data/`.
2. **Default schema.** The held JDBC connection's default schema is `dbo`
   (`SET SCHEMA dbo` after the schema and seed are created), so the catalog's
   unqualified `customers`/`orders` text resolves. The URL stays
   `jdbc:h2:mem:flex_odbc_<unique>;DATABASE_TO_LOWER=TRUE`; no `DB_CLOSE_DELAY`.
3. **`connect(String)`.** Returns a fresh seam `Connection` over the instance's
   held JDBC connection; it opens no second JDBC connection and calls no
   `DriverManager`. The connection string is accepted and ignored (including
   the empty string). After `H2Backend.close()` it throws `BackendException`.
4. **`Connection`.** `createStatement()` returns a fresh seam `Statement` with
   its own JDBC `Statement`. `close()` closes the connection's live statements
   but does **not** close the held JDBC connection or drop the database; it is
   idempotent. `info(17)` is `new InfoValue.Text("flex-odbc H2 sample")`,
   `info(18)` is `new InfoValue.Text("0.1.0")`, and any other id is
   `BackendException("HYC00", <non-empty>)`.
5. **`Statement.execute(String sql, int maxRows)`.**
   - `normalized = QueryNormalizer.normalize(sql)`; `spec =
     QueryCatalog.lookup(normalized)`. A miss is
     `BackendException("HYC00", <non-empty>)`.
   - The `ResultSchema` is `spec.schema()` verbatim; never
     `java.sql.ResultSetMetaData` or `DatabaseMetaData`.
   - The text is executed **as received** on H2 through JDBC. No rewrite,
     translation, per-query model selection, or T-SQL branch. A JDBC
     `SQLException` becomes `BackendException` with the exception's SQLSTATE
     when it is exactly five characters, otherwise `"HY000"`, and its message.
   - When `spec.schema().columns()` is non-empty, read at most
     `PagePolicy.pageSize(maxRows)` rows and map each JDBC value by the catalog
     column `typeCode`, checking `ResultSet.getObject` for SQL NULL first:
     `4/5 -> IntegerCell`, `3 -> DecimalCell` (`BigDecimal` ->
     `DecimalValue(unscaled, scale)`), `6/8 -> DoubleCell`, `-7 -> BitCell`,
     `-9/12 -> TextCell`, `93 -> TimestampCell` (`LocalDateTime`),
     `-2/-11 -> BinaryCell`, SQL NULL -> `DataCell.NULL`, any other type ->
     `BackendException("HY000", <non-empty>)`.
   - When `spec.schema()` is empty (`EMPTY`, `NON_QUERY`, `AFFECTED_ROWS`,
     `NO_ROWS_AFFECTED`), still execute the text on H2 and return
     `QueryResult(ResultSchema.empty(), DataPage.EMPTY)` without reading rows;
     any JDBC result set is closed best-effort. There is no row-count field.
   - Return `QueryResult(schema, firstPage)`; `firstPage` is forward-only
     `DataPage(rows, hasMore)` (`firstRow` 0, `rowCount` 0) and `hasMore` is
     true exactly when rows remain. A later `execute` replaces the cursor and
     the last schema.
6. **`Statement.fetch(int maxRows)`.** Continues the cursor with the same
   forward-only page shape and `PagePolicy.pageSize`. An exhausted cursor and
   every later fetch return `DataPage.EMPTY`; a fetch with no cursor (before an
   execute, or after an empty-schema execute) also returns `DataPage.EMPTY`.
   `schema()` reports the last result schema (`ResultSchema.empty()` before the
   first result).
7. **`Statement.close()`.** Idempotent and best-effort: close any open JDBC
   `ResultSet` and the JDBC `Statement`, swallowing `SQLException`.
8. **Catalog methods.** The ten seam catalog methods call the same catalog
   model classes `CsvBackend` uses (`TableCatalog`, `ColumnCatalog`,
   `PrimaryKeyCatalog`, `ForeignKeyCatalog`, `StatisticsCatalog`,
   `SpecialColumnsCatalog`, `ProceduresCatalog`, `ProcedureColumnsCatalog`,
   `TablePrivilegesCatalog`, `ColumnPrivilegesCatalog`) and return their
   `schema()` and `rows(filters)`. They never query `INFORMATION_SCHEMA` or
   `DatabaseMetaData` and open no JDBC statement. Paging matches the CSV seam
   exactly: the initial page comes from `RowCursor.tryTakeCatalogPage(maxRows)`
   (`firstRow` 1, `rowCount` total) and later `fetch` pages come from
   `RowCursor.tryTakePage(maxRows)` (forward-only `0/0`). A later `execute`
   replaces the catalog cursor and a later catalog call replaces the query
   cursor.
9. **No dialect dispatch.** There is no `H2_EXECUTABLE`/`MODEL` selection flag,
   no mode field, and no per-query fallback. A catalog key H2 cannot parse
   throws `BackendException`; it never returns the catalog's rows.
10. **Unchanged and green.** `H2BackendTest` (including
    `jdbcStaysConfinedToTheH2Backend`), `CsvBackendTest`,
    `CatalogSeamParityTest`, `ConnectionFactoryGoldenTest`, `RequestRouterTest`,
    `ConnectionPolicyTest`, `AttributePolicyTest`, and the server tests stay
    unchanged and green.

This fixture is **test-first**. Until `task-coder` makes `H2Backend`
implement `ConnectionFactory` and adds the query path, `test-compile` fails
only at the seam helper; every other test symbol resolves. Captured on this
branch with the fixture in place:

```text
[ERROR] .../H2QueryPathTest.java:[99,16] incompatible types:
dev.flexconnect.odbc.backend.H2Backend cannot be converted to
dev.flexconnect.odbc.backend.seam.ConnectionFactory
```

`src/main` compiles and checkstyle passes in that state (the failure is in
`testCompile`, after `validate` and `compile`). After implementation, both
acceptance commands pass.

## Replay plan

- `DriverApi` methods needed: none; this task does not touch the harness.
- New `ScenarioDefinition`s: none. Every scenario is an in-process JUnit test,
  so none carries a `replay`/`portability` value. Classification for all 14
  scenarios is **n/a** (not `flex`, not `portable`, not `dm`, not `server`);
  nothing enters the golden replay set or `PENDING_REPLAY`.
- `REQUIRED_SCENARIOS` entries added or removed: none.
- `PENDING_REPLAY` entries added or removed: none; no `docs/archive/deferred.md` entry
  is written by this fixture.
- Per-scenario outcome: scenarios 1-14 run green in process after
  implementation. Before implementation, `test-compile` fails only at the seam
  helper as recorded above.
- Assertions: the Java tests are the oracle; no capture, mock, SQL Server
  baseline, or ODBC reference is involved. `test-data/expected/*` is untouched.
- Every existing flex/portable scenario in the repository stays green; this
  task adds none.

## Acceptance commands

Run from the lane worktree root in PowerShell:

```powershell
mvn -B -q -f samples\java-sample\pom.xml test-compile
mvn -B -q -f samples\java-sample\pom.xml test
```

Before implementation, only the first command runs, and it must fail solely on
the missing seam relationship shown above. After implementation, both commands
pass. The H2 dependency (`com.h2database:h2` `2.3.232`, runtime scope) is
already in `pom.xml`.

## Conflicts / pending

- **Routing and default flip are later.** This slice adds `ConnectionFactory`
  to `H2Backend` only. `H2Backend` is not a `SidecarBackend`/`SessionBackend`,
  `GrpcOptions` does not construct it, the shipped default stays CSV, and no
  CLI flag is added; that is `java-h2-default-flip` (ADR 0018 §7).
- **Procedures and escapes are later.** `{call ...}`, `{escape ...}`, and
  `{guid '...'}` handling, `CREATE ALIAS` procedures, and the sidecar-owned
  escape results are a later `java-h2-*` slice (ADR 0015 §2).
- **Bootstrap default-schema change.** The held connection now runs
  `SET SCHEMA dbo` so the catalog's unqualified table names resolve. The
  existing bootstrap URL assertions still hold; no other bootstrap behavior
  changes.
- **H2-owned SQLSTATEs.** A catalog key H2 cannot parse carries H2's own
  five-character SQLSTATE (or `HY000` when absent). The fixture pins only the
  five-character shape and that it is not `HYC00`; the exact H2 code is
  driver-defined and is not part of the contract.
- **Parity exclusions.** `select 1` (catalog `EMPTY` vs an H2 row), the
  interval-literal/text probes (the CSV model uppercases the string content),
  and the T-SQL-only probes are pinned separately for the reasons above.
- No SQL Server capture and no ODBC reference ambiguity are involved; ADR 0015
  §2 and ADR 0018 are normative. `test-data/expected/*`, the SQL Server
  baseline, the mock, the harness, `sdk/`, and `proto/` are untouched.
