# Java H2 stored procedures and sidecar-owned escapes (Phase 0, task `java-h2-procedures-escapes`)

`H2Backend` registers the two sample stored procedures as H2 `CREATE ALIAS`
routines at startup and describes them from the checked-in catalog, so
`SQLProcedures`, `SQLProcedureColumns`, and `{call ...}` have a deterministic
model. The backend answers `{call ...}`, `{escape ...}`, and `{guid '...'}`
from catalog-owned deterministic records: it never translates them to H2
syntax, never sends them to H2, and never queries `DatabaseMetaData` or
`INFORMATION_SCHEMA`. The host normalizer passes these escapes through
unchanged (ADR 0017 §3), so no host, wire, SDK, harness, or baseline behavior
changes.

This is sample-only. No ODBC reference page is fetched and no SQL Server
capture exists: ADR 0015 §2, ADR 0017 §3, and ADR 0018 §5 are normative.
Nothing under `tools/sqlserver-baseline/`, `test-data/expected/`, `sdk/`,
`proto/`, or `test-harness/` changes; no `ScenarioDefinition`,
`REQUIRED_SCENARIOS`, `PENDING_REPLAY`, or `docs/archive/deferred.md` entry is added.

## Reference

- No ODBC reference page applies: this is a sample-internal backend behind the
  sample seam, not an ODBC entrypoint, and no SQLSTATE surface or wire message
  changes. There is no SQL Server capture for this behavior. ADR 0015 §2,
  ADR 0017 §3, and ADR 0018 §5 own it.
- `docs/adr/0015-sample-implementations-and-conformance-tiers.md` §2 (the
  catalog-owned escape results and the `CREATE ALIAS` procedure model).
- `docs/adr/0017-host-sql-normalization.md` §3 (the `{call}`/`{escape}`/
  `{guid}` pass-through).
- `docs/adr/0018-connection-factory-seam.md` §5 (catalog-owned metadata; the
  backend handles the escapes itself) and §7 (the `java-h2-*` phase row).
- Prior fixtures: `docs/test-specs/phase-0/java-h2-query-path.md` (the
  normalized ANSI path and seam page shape this slice extends) and
  `docs/test-specs/phase-0/java-h2-bootstrap.md` (the database and seed).
- Scheduling: `docs/archive/deferred.md`, the "2026-12-13 — Java epic — scheduled"
  entry (procedures and the sidecar-owned escapes).

## Reference digest

Verbatim from ADR 0015 §2, the escape-results bullet:

```text
- The catalog supplies the result metadata and the sidecar-owned escape
  results. `{call ...}`, `{escape ...}`, and `{guid '...'}` pass through the
  host normalizer unchanged (ADR 0017 §3); the backend handles them itself and
  returns the catalog's deterministic records rather than translating them to
  H2 syntax or `DatabaseMetaData`/`INFORMATION_SCHEMA` queries.
```

Verbatim from ADR 0015 §2, the stored-procedure bullet:

```text
- Stored procedures are H2 `CREATE ALIAS` routines registered at startup and
  described by the catalog, so `SQLProcedures`, `SQLProcedureColumns`, and
  `{call ...}` have a deterministic model.
```

Verbatim from ADR 0017 §3, the pass-through sentence:

```text
`{call ...}`, `{escape 'c'}`, and `{guid '...'}` are passed through unchanged
and are sidecar-owned. Translating `{call}` needs the database's
procedure-call syntax, and translating `{escape}` means rewriting the
associated `LIKE` predicate into an `ESCAPE` clause; the conservative
normalizer does neither. `{guid '...'}` is supported only when the data source
supports the GUID type, per the reference.
```

Verbatim from ADR 0018 §5, the catalog rule:

```text
Metadata stays catalog-owned: never `DatabaseMetaData`, never
`INFORMATION_SCHEMA`, and no `java.sql` types.
```

The digest is silent on the concrete alias DDL, the exact escape texts, and
the row values; the settled design below pins them from the fixture. No
capture or reference ambiguity is involved.

## Scenarios

All new scenarios are JUnit 5 tests in
`samples/java-sample/src/test/java/dev/flexconnect/odbc/backend/H2ProceduresEscapesTest.java`
(package `dev.flexconnect.odbc.backend`). Each test builds a fresh
`H2Backend.load(TestData.dataDir())` and closes it in `finally`. Assertions go
through the seam (`ConnectionFactory`/`Connection`/`Statement`); the new
`model/` class is not referenced, so the fixture compiles before it exists.
The second-JDBC-connection tests use `java.sql` in the test tree only.

| # | Scenario | What it proves |
|---|---|---|
| 1 | `aliasesAreRegisteredAtStartup` | a second JDBC connection to `url()` with `SET SCHEMA dbo` calls `usp_customers()` and `usp_orders()` and gets the fixture counts 6 and 7, so the aliases exist |
| 2 | `catalogDescribesTheTwoProcedures` | `procedures(NONE)` is the two-row `dbo.usp_customers`/`dbo.usp_orders` type-2 catalog result and `procedureColumns(NONE)` is one `@RETURN_VALUE` int row each, with the catalog page shape |
| 3 | `callCustomersServesTheCatalogRecords` | `{call usp_customers}` returns the `CUSTOMER_ID_AND_NAME` schema and the 6 customers in `customer_id` order, paged 2/2/2 with `hasMore` `true,true,false`, and an exhausted fetch is `DataPage.EMPTY` |
| 4 | `callOrdersServesTheCatalogRecords` | `{call usp_orders}` returns the `ORDER_IDS_CUSTOMERS_REVENUE` schema and the 7 orders in `order_id` order, paged 2/2/2/1 with `hasMore` `true,true,true,false` |
| 5 | `unknownCallIsHyc00` | `{call usp_unknown}` is `HYC00` with a non-empty message |
| 6 | `guidEscapeServesTheCatalogRecord` | `{guid '6f9619ff-8b86-d011-b42d-00c04fc964ff'}` returns the `guid_value VARBINARY(36)` schema and one row of the 16 `GUID_VALUE` bytes; the next fetch is `DataPage.EMPTY` |
| 7 | `escapeEscapeServesTheLikeResult` | the `LIKE 'A%' {escape '\'}` text returns the `name WVARCHAR(64)` schema and one `Alice` row; the `'Z%'` variant returns the same schema and zero rows |
| 8 | `unknownEscapesAreHyc00` | an unknown `{call}`, an unknown `{guid}`, and an unknown `{escape}` spelling are each `HYC00`, so none falls through to H2 |
| 9 | `escapeTextIsNotH2Syntax` | H2 itself rejects the `{guid '...'}` text and the bare `{call usp_customers}` text; the seam serves the catalog schema and rows for those texts and for the `{escape}` text |
| 10 | `aLaterExecuteReplacesTheEscapeCursor` | an escape result with `hasMore` is replaced by a later `execute`; the following fetch continues the new query cursor, not the escape cursor |
| 11 | `jdbcStaysConfinedToTheH2Backend` (existing, `H2BackendTest`) | `java.sql`/`DriverManager` still appear only in `backend/H2Backend.java`; the new escape model in `model/` adds no JDBC |

## Expected outcomes

| # | Expected |
|---|---|
| 1 | `call usp_customers()` is 6 and `call usp_orders()` is 7; H2 needs the call parentheses, and the test sets `SET SCHEMA dbo` on the second connection first |
| 2 | `procedures` schema equals `ProceduresCatalog.schema()`, 2 rows with `PROCEDURE_CAT` NULL, `PROCEDURE_SCHEM` `dbo`, names `usp_customers`/`usp_orders`, `PROCEDURE_TYPE` 2, `firstRow` 1, `rowCount` 2, no `hasMore`; `procedureColumns` schema equals `ProcedureColumnsCatalog.schema()`, 2 rows with `@RETURN_VALUE`, `COLUMN_TYPE` 5, `DATA_TYPE` 4 |
| 3 | schema `(customer_id 4/10/0/false, name -9/64/0/false)`; pages `[2,2,2]`, `hasMore` `[true,true,false]`, `firstRow` 0 and `rowCount` 0 on every page; collected rows are `(1,Alice)..(6,Frank)`; two exhausted fetches are `DataPage.EMPTY` |
| 4 | schema `(order_id 4/10/0/false, customer_id 4/10/0/false, revenue 3/10/2/false)`; pages `[2,2,2,1]`, `hasMore` `[true,true,true,false]`; the 7 rows carry `DecimalValue` scale 2 (12050, 7950, 20000, 5025, 30000, 9999, 1); exhausted fetch is `DataPage.EMPTY` |
| 5 | `HYC00`; message non-empty |
| 6 | schema `(guid_value -11/36/0/false)`; exactly one row whose first cell is a `BinaryCell` equal to the 16 bytes `6f 96 19 ff 8b 86 d0 11 b4 2d 00 c0 4f c9 64 ff`; `hasMore` false; fetch `DataPage.EMPTY` |
| 7 | match: schema `(name -9/64/0/false)`, one row `Alice`, `hasMore` false, fetch `DataPage.EMPTY`; zero-row: same schema, empty page, `hasMore` false, fetch `DataPage.EMPTY` |
| 8 | each is `HYC00` with a non-empty message |
| 9 | the JDBC connection throws `SQLException` for the `{guid}` and bare `{call}` texts; the seam returns the two-column 6-row customer call, the one-row 16-byte GUID, and the `Alice` escape row |
| 10 | the escape first page is `(1,Alice),(2,Bob)` with `hasMore`; the replaced query returns `customer_id` 1,2, then fetch returns 3,4 with `hasMore` |
| 11 | the only file containing `java.sql`/`DriverManager` is `backend/H2Backend.java`; unchanged |

## Test pin (normative)

1. **Alias registration at startup.** After the schema, seed, and
   `SET SCHEMA dbo`, `build` registers `dbo.usp_customers` and `dbo.usp_orders`
   as H2 `CREATE ALIAS` routines backed by deterministic public static Java
   methods in `H2Backend` that return the fixture row counts (6 and 7). The
   methods contain no JDBC. No `DB_CLOSE_DELAY` is added: the named in-memory
   database stays alive while the held connection is open. H2 2.3.232 requires
   the call parentheses (`CALL usp_customers()`); a bare `CALL usp_customers`
   parses as a column and is `42S22`. The alias test opens a second JDBC
   connection to `url()`, runs `SET SCHEMA dbo`, and calls both routines.
2. **The catalog stays the description source.** `SQLProcedures` and
   `SQLProcedureColumns` remain the existing `ProceduresCatalog`/
   `ProcedureColumnsCatalog` results, with no behavior change: 2 procedure rows
   (`dbo.usp_customers`, `dbo.usp_orders`, type 2) and 2 procedure-column rows
   (one `@RETURN_VALUE` int each). The catalog page keeps `firstRow` 1 and
   `rowCount` 2. The routines prove existence; they do not feed metadata.
3. **Escape handling in `SeamStatement.execute`.** Compute
   `normalized = QueryNormalizer.normalize(sql)`. Before the
   `QueryCatalog.lookup`/H2 path, consult a new catalog-owned escape model in
   `model/` (`EscapeCatalog.lookup(normalized)` returning a schema and rows, or
   null). On a hit, serve the rows as a forward-only query page from
   `RowCursor.tryTakePage` (`firstRow` 0, `rowCount` 0, correct `hasMore`),
   exactly like a query result; a later `fetch` continues it and a later
   `execute` replaces it. The escape text is never sent to H2, never translated
   to H2 syntax, and never answered from `DatabaseMetaData` or
   `INFORMATION_SCHEMA`. On a miss, fall through to the existing
   `QueryCatalog.lookup`; a miss there stays `HYC00`. Scope to parameterless
   calls: the seam has no parameter channel.
4. **Deterministic catalog-owned records.** The normalized keys are lowercase
   with collapsed whitespace:
   - `{call usp_customers}` -> the `CUSTOMER_ID_AND_NAME` schema
     `(customer_id INTEGER, name WVARCHAR(64))` and the 6 customers in
     `customer_id` order.
   - `{call usp_orders}` -> the `ORDER_IDS_CUSTOMERS_REVENUE` schema
     `(order_id INTEGER, customer_id INTEGER, revenue DECIMAL(10,2))` and the 7
     orders in `order_id` order.
   - `{guid '6f9619ff-8b86-d011-b42d-00c04fc964ff'}` -> the `GUID_VALUE` schema
     `(guid_value VARBINARY(36))` and one row of the 16 `GUID_VALUE` bytes.
   - `select name from customers where name like 'a%' {escape '\'}` -> the
     `name WVARCHAR(64)` schema and one `Alice` row.
   - `select name from customers where name like 'z%' {escape '\'}` -> the
     same schema and zero rows.
   - Any other `{call}`/`{escape}`/`{guid}` spelling -> `HYC00`.
   The rows are fixture-derived; the test's raw text may use `'A%'` and is
   normalized before lookup.
5. **No CSV-backend change.** The escape texts have no CSV counterpart, so
   their oracle is the catalog model, not the CSV seam. `CsvBackend` gains no
   escape handling.
6. **JDBC confinement.** The new escape model contains no `java.sql`/
   `DriverManager`; new JDBC stays in `backend/H2Backend.java`.
   `jdbcStaysConfinedToTheH2Backend` stays green.
7. **Unchanged and green.** `H2BackendTest` (including
   `jdbcStaysConfinedToTheH2Backend`), `CsvBackendTest`,
   `CatalogSeamParityTest`, `ConnectionFactoryGoldenTest`, `RequestRouterTest`,
   `ConnectionPolicyTest`, `AttributePolicyTest`, and the server tests stay
   unchanged and green.

This fixture is **test-first**. With the fixture in place and before the
implementation, `test-compile` passes and the focused run fails only on the new
behavior. Captured on this branch:

```text
[ERROR] Tests run: 10, Failures: 0, Errors: 7, Skipped: 0
[ERROR] ...aliasesAreRegisteredAtStartup:102->callInt:339
  org.h2.jdbc.JdbcSQLSyntaxErrorException:
  Function "usp_customers" not found; SQL statement:
  call usp_customers() [90022-232]
[ERROR] ...callCustomersServesTheCatalogRecords:146
  dev.flexconnect.odbc.backend.seam.BackendException: unknown query
    at dev.flexconnect.odbc.backend.H2Backend$SeamStatement.execute(H2Backend.java:358)
```

The same `unknown query` (`HYC00`) failure covers `callOrdersServes...`,
`guidEscapeServes...`, `escapeEscapeServes...`, `escapeTextIsNotH2Syntax`, and
`aLaterExecuteReplaces...`. The three scenarios that pin unchanged behavior
(`catalogDescribesTheTwoProcedures`, `unknownCallIsHyc00`,
`unknownEscapesAreHyc00`) already pass. After implementation, both acceptance
commands pass.

## Replay plan

- `DriverApi` methods needed: none; this task does not touch the harness.
- New `ScenarioDefinition`s: none. Every scenario is an in-process JUnit test,
  so none carries a `replay`/`portability` value. Classification for all 11
  scenarios is **n/a** (not `flex`, not `portable`, not `dm`, not `server`);
  nothing enters the golden replay set or `PENDING_REPLAY`.
- `REQUIRED_SCENARIOS` entries added or removed: none.
- `PENDING_REPLAY` entries added or removed: none; no `docs/archive/deferred.md` entry
  is written by this fixture.
- Per-scenario outcome: all 11 are in-process JUnit tests with no replay
  classification. Before implementation, scenarios 2, 5, and 8 pass (they pin
  unchanged behavior) and scenarios 1, 3, 4, 6, 7, 9, and 10 fail on the new
  behavior. After implementation, all 11 run green.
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

Before implementation, the first command passes and the second fails only on
the 7 new-behavior scenarios. After implementation, both pass.

## Conflicts / pending

- **H2 call parentheses (deviation from the settled wording).** The design says
  the alias test asserts `CALL usp_customers`; H2 2.3.232 parses a bare
  identifier there as a column and fails with `42S22`, so the test uses
  `CALL usp_customers()` after `SET SCHEMA dbo`. The catalog `{call
  usp_customers}` text is unchanged. Reported to the architect.
- **H2 parses the ODBC LIKE escape.** H2 2.3.232 accepts
  `select name from customers where name like 'A%' {escape '\'}` and returns
  `Alice`, and it accepts the JDBC `{call usp_customers()}` escape. The
  "not served by H2" proof therefore uses the `{guid '...'}` text (H2 `42000`)
  and the bare `{call usp_customers}` text (H2 `42S22`), which H2 rejects; the
  `{escape}` record is still catalog-owned by the pin above and is asserted by
  its catalog descriptor and row. No behavior changes.
- **Routing and default flip are later.** `H2Backend` is not wired into
  `GrpcOptions`, the shipped default stays CSV, and no CLI flag is added; that
  is `java-h2-default-flip` (ADR 0018 §7).
- **No CSV change.** The escape texts have no CSV counterpart; no parity test
  forces `CsvBackend` to gain escape handling.
- No SQL Server capture and no ODBC reference ambiguity are involved; ADR 0015
  §2, ADR 0017 §3, and ADR 0018 §5 are normative. `test-data/expected/*`, the
  SQL Server baseline, the mock, the harness, `sdk/`, and `proto/` are
  untouched.
