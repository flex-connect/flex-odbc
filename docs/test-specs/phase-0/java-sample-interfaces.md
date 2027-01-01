# Java sample interfaces (Phase 0, task `java-sample-interfaces`)

The Java sample's seam gains its catalog operations and the sample-owned
`SQLGetInfo` result type. The change is interface-first: the only production
code is seam types (`Statement` methods, `Connection.info`, `InfoValue`), so
this fixture is test-first and red until `task-coder` declares them. The
test-local adapter that carries the seam over `SidecarBackend` is scaffolding;
it now implements the full extended seam so every catalog operation can be
compared against the direct backend route.

No capture and no host, wire, SDK, scenario, baseline, mock, or proto behavior
changes. Nothing under `tools/sqlserver-baseline/`, `test-data/expected/`,
`sdk/`, or `proto/` changes.

## Reference

- No ODBC reference page applies. This is sample-only code organization inside
  the Java sidecar: the seam is a backend contract, not an ODBC entrypoint, and
  no SQLSTATE surface or wire message changes. The governing contract is
  ADR 0018 §5 (catalog and metadata operations),
  `docs/adr/0018-connection-factory-seam.md`, together with ADR 0015 §2 (H2
  profile: metadata stays catalog-owned, no `java.sql` types),
  `docs/adr/0015-sample-implementations-and-conformance-tiers.md`.
- Supporting decision: ADR 0018 §2 (type rules) and §7 (phasing), and
  `docs/archive/deferred.md` "2026-12-13 — Java epic" (the interface slice follows the
  seam slice).
- The Microsoft ODBC reference is not fetched for this task because ADR 0018
  owns the behavior; the reference has no rule about a sample's internal Java
  API. The ODBC behavior the seam mirrors is already implemented by
  `SidecarBackend` and is covered by the existing harness tiers; this task
  compares the seam against that implementation.

## Reference digest

Verbatim from ADR 0018 §5, catalog and metadata operations:

```text
### 5. Catalog and metadata operations (follow-on slice)

Catalog and metadata operations are methods on `Connection` (and on the
statement where the ODBC function needs one), added by the
`java-sample-interfaces` slice. They use the existing sample-owned filter
records (`TableFilters`, `ColumnFilters`, `PrimaryKeyFilters`,
`ForeignKeyFilters`, `StatisticsFilters`, `SpecialColumnFilters`,
`ProceduresFilters`, `ProcedureColumnsFilters`, `TablePrivilegeFilters`,
`ColumnPrivilegeFilters`) and return the same `ResultSchema` + `DataPage`
pair. Metadata stays catalog-owned: never `DatabaseMetaData`, never
`INFORMATION_SCHEMA`, and no `java.sql` types. The backend handles `{call}`,
`{escape}`, and `{guid}` itself from catalog-owned deterministic records, as
ADR 0015 §2 requires. The sample-owned type for `GetInfo` results is settled
in that slice; it is not the proto `GetInfoResponse`.
```

Verbatim from ADR 0018 §2, the type rule:

```text
### 2. Type rules

Seam signatures use only sample-owned types:

- results are `dev.flexconnect.odbc.model` values: `ResultSchema`,
  `ColumnSpec`, `DataPage`, `DataRow`, and `DataCell`;
- SQL NULL is `DataCell.NULL`, never a Java `null` cell;
- seam-local `QueryResult` and `BackendException` carry the rest.

`java.sql` types (`Connection`, `Statement`, `ResultSet`, `SQLException`,
`DatabaseMetaData`) and protobuf types never appear in a seam signature, and
neither does `SidecarBackend`. An implementation converts at its own boundary.
```

Verbatim from ADR 0015 §2, the metadata rule this slice must honor:

```text
- The checked-in `ColumnCatalog`/`ResultSchema` model remains the source of
  result metadata and the catalog functions. The backend does **not** derive
  metadata from JDBC: H2's type names, sizes, and `INFORMATION_SCHEMA` rows do
  not reproduce the captured SQL Server-shaped baselines.
- The catalog supplies the result metadata and the sidecar-owned escape
  results. `{call ...}`, `{escape ...}`, and `{guid '...'}` pass through the
  host normalizer unchanged (ADR 0017 §3); the backend handles them itself and
  returns the catalog's deterministic records rather than translating them to
  H2 syntax or `DatabaseMetaData`/`INFORMATION_SCHEMA` queries.
```

The exact API shape to pin (normative for this fixture; `task-coder` implements
it exactly). In `dev.flexconnect.odbc.backend.seam`:

```java
// Statement gains ten catalog methods, each returning the catalog descriptor
// and the first bounded page. A later fetch(maxRows) continues the catalog
// cursor; schema() reports the catalog descriptor; the call replaces the
// statement's current result/cursor state (it mirrors the backend call).
QueryResult tables(TableFilters filters, int maxRows) throws BackendException;
QueryResult columns(ColumnFilters filters, int maxRows) throws BackendException;
QueryResult primaryKeys(PrimaryKeyFilters filters, int maxRows) throws BackendException;
QueryResult foreignKeys(ForeignKeyFilters filters, int maxRows) throws BackendException;
QueryResult statistics(StatisticsFilters filters, int maxRows) throws BackendException;
QueryResult specialColumns(SpecialColumnFilters filters, int maxRows) throws BackendException;
QueryResult procedures(ProceduresFilters filters, int maxRows) throws BackendException;
QueryResult procedureColumns(ProcedureColumnsFilters filters, int maxRows) throws BackendException;
QueryResult tablePrivileges(TablePrivilegeFilters filters, int maxRows) throws BackendException;
QueryResult columnPrivileges(ColumnPrivilegeFilters filters, int maxRows) throws BackendException;

// Connection gains the connection-scoped information call.
InfoValue info(int infoType) throws BackendException;

// InfoValue is the sample-owned SQLGetInfo result type; it is not the proto
// GetInfoResponse and no protobuf type appears in a seam signature.
public sealed interface InfoValue permits InfoValue.Text, InfoValue.Numeric {
    record Text(String value) implements InfoValue {
    }

    record Numeric(long value) implements InfoValue {
    }
}
```

The filters are exactly the existing `dev.flexconnect.odbc.model` filter
records. Nothing in a seam signature names `java.sql`, a protobuf type, or
`SidecarBackend`. The backend maps a failed catalog reply or a failed `getInfo`
reply to `new BackendException(sqlState, message)`.

## Scenario

Every catalog operation runs the same call through two routes over the same
CSV fixture backend (`dev.flexconnect.odbc.support.TestData.backend()`) and
asserts identical `ResultSchema` (record equality over `ColumnSpec`), identical
full `DataRow` lists collected across the first page plus fetch-while-`hasMore`
pages, and identical page field sequences (`hasMore`, `firstRow`, `rowCount`).
The backend route is the oracle; no catalog cell value is hand-written beyond
the explicit shape pins. Each route opens a fresh connection so the backend's
one-active-statement slot is free.

Constants shared by both routes: connection string `DSN=mock`; `maxRows` `2`
(`PagePolicy.PAGE_ROWS`); direct statement id `1`.

| # | Scenario | Filters / call |
|---|---|---|
| 1 | `tablesMatchBackend` | `TableFilters.NONE` -> 2 rows |
| 2 | `columnsMatchBackend` | `(null, null, "customers", null)` -> 7 rows |
| 3 | `primaryKeysMatchBackend` | `(null, null, "customers")` -> 1 row |
| 4 | `foreignKeysMatchBackend` | `(null, null, "customers", null, null, "orders")` -> 1 row |
| 5 | `statisticsMatchBackend` | `(null, null, "customers", 1, 0)` -> 2 rows |
| 6 | `specialColumnsMatchBackend` | `(null, null, "customers", 1, 0, 0)` -> 1 row |
| 7 | `proceduresMatchBackend` | `ProceduresFilters.NONE` -> 2 rows |
| 8 | `procedureColumnsMatchBackend` | `ProcedureColumnsFilters.NONE` -> 2 rows |
| 9 | `tablePrivilegesMatchBackend` | `TablePrivilegeFilters.NONE` -> 10 rows |
| 10 | `columnPrivilegesMatchBackend` | `(null, null, "customers", null)` -> 28 rows |
| 11 | `tablesNoMatchReturnsNoRowsOnBothRoutes` | `("missing_catalog", null, null, null)` -> 0 rows |
| 12 | `tablesSpanPagesAcrossFetch` | `TableFilters.NONE`, `maxRows` `1`, then `fetch(1)` |
| 13 | `infoReturnsSampleOwnedValues` | `connection.info(17)`, `info(18)`, `info(9999)` |

## Expected outcomes

| Scenario | Route A (seam adapter) | Route B (`SidecarBackend`) | Match |
|---|---|---|---|
| 1 | `QueryResult` for `getTables` | `getTables(...)` reply | schema, 2 rows, page fields |
| 2 | `columns` | `getColumns(...)` | schema, 7 rows, page fields |
| 3 | `primaryKeys` | `getPrimaryKeys(...)` | schema, 1 row, page fields |
| 4 | `foreignKeys` | `getForeignKeys(...)` | schema, 1 row, page fields |
| 5 | `statistics` | `getStatistics(...)` | schema, 2 rows, page fields |
| 6 | `specialColumns` | `getSpecialColumns(...)` | schema, 1 row, page fields |
| 7 | `procedures` | `getProcedures(...)` | schema, 2 rows, page fields |
| 8 | `procedureColumns` | `getProcedureColumns(...)` | schema, 2 rows, page fields |
| 9 | `tablePrivileges` | `getTablePrivileges(...)` | schema, 10 rows, page fields |
| 10 | `columnPrivileges` | `getColumnPrivileges(...)` | schema, 28 rows, page fields |
| 11 | `tables` no match | `getTables(...)` no match | schema, 0 rows, page fields |
| 12 | first page 1 row, `hasMore` true; `fetch(1)` returns the second table (`orders`), `hasMore` false; `schema()` equals the `QueryResult` schema while open | n/a (explicit seam pin) | `TABLE_NAME` is `customers` then `orders` |
| 13 | `info(17)` is `InfoValue.Text("flex-odbc CSV sample")`; `info(18)` is `InfoValue.Text("0.1.0")`; `info(9999)` throws `BackendException` with `sqlState` `HYC00` and a non-empty message | n/a (explicit seam pin) | sample-owned type, not the proto reply |

A failed catalog or info reply becomes `BackendException(response.getSqlState(),
response.getErrorMessage())`; scenario 13 is the asserted SQLSTATE-channel pin.

## Test pin (normative)

1. **Shared adapter.**
   `samples/java-sample/src/test/java/dev/flexconnect/odbc/backend/SeamAdapter.java`
   (package-private, package `dev.flexconnect.odbc.backend`). It holds the
   `Factory`/`Connection`/`Statement` scaffolding extracted from
   `ConnectionFactoryGoldenTest`, the shared `requireSuccess`/`schemaOf`/
   `pageOf` mapping, the ten catalog methods, and `Connection.info`. Each
   catalog method calls the matching `SidecarBackend` catalog method with the
   same connection and statement ids and maps the reply with `schemaOf`/
   `pageOf`, storing the descriptor so `schema()` reports it. `info` maps a
   `GetInfoResponse` with `value` text to `InfoValue.Text`, `value` number to
   `InfoValue.Numeric`, and a failed reply to `BackendException`. The adapter
   implements the full extended seam and is test scaffolding only.
2. **`ConnectionFactoryGoldenTest`** is updated to use `SeamAdapter.factory`,
   `SeamAdapter.requireSuccess`, `SeamAdapter.schemaOf`, and
   `SeamAdapter.pageOf`; its scenario constants, three-route assertions, page
   and row counts, and close order are unchanged.
3. **Parity test.**
   `samples/java-sample/src/test/java/dev/flexconnect/odbc/backend/CatalogSeamParityTest.java`
   (JUnit 5, package `dev.flexconnect.odbc.backend`). One test per scenario in
   the table above. Route A uses `SeamAdapter.factory(TestData.backend())` with
   try-with-resources over `Connection` and `Statement`; Route B uses
   `TestData.backend()` directly with `allocConnect`/`connect`, the same close
   order as the golden test (`freeStmt`, then `disconnect` + `freeConnect`).
   Both routes collect the first page and every `hasMore` page and compare
   schema, rows, `hasMore`, `firstRow`, and `rowCount`. Scenario 12 asserts
   `first.schema()` equals `statement.schema()` while the statement is open.
   Scenario 13 uses `assertThrows(BackendException.class, ...)` and checks
   `sqlState()` and a non-empty `getMessage()`.
4. **No hand-written cell tables.** The only cell assertions are the table-name
   pins in scenario 12 (`customers`, then `orders`). Row counts come from the
   catalog model; parity with the backend route is the oracle.
5. **Ownership.** Every connection and statement is closed (try-with-resources)
   and each route uses a fresh backend connection, so the one-active-statement
   slot is free. `DataCell.NULL` semantics are untouched: SQL NULL stays
   `DataCell.NULL`, never a Java `null` cell.

No production class is added by this fixture. The test does not compile until
`task-coder` declares `InfoValue`, the ten `Statement` methods, and
`Connection.info`; the missing-symbol red compile is the required test-first
state and must not include any other error.

## Replay plan

- `DriverApi` methods needed: none new; this task does not touch the harness.
- New `ScenarioDefinition`s: none, so `replay` / `portability` are `n/a` for
  this task. Nothing is `flex`/`portable`, so nothing enters the golden replay
  set or `PENDING_REPLAY`.
- `REQUIRED_SCENARIOS` entries added or removed: none.
- `PENDING_REPLAY` entries added or removed: none.
- Assertions: the Java in-process tests (`CatalogSeamParityTest` and the
  unchanged `ConnectionFactoryGoldenTest`) are the oracle; both routes use the
  same `CsvBackend` fixture, so no capture, mock, or SQL Server baseline is
  involved. `test-data/expected/*` is untouched.
- Every flex/portable scenario in the repository stays green; this task has no
  such scenario.

## Acceptance commands

Run from the lane worktree root in PowerShell:

```powershell
mvn -B -q -f samples\java-sample\pom.xml test-compile
mvn -B -q -f samples\java-sample\pom.xml test
```

Before `task-coder` lands the seam types, only the first command runs, and it
must fail solely on the missing `dev.flexconnect.odbc.backend.seam` symbols
(`InfoValue`, the ten `Statement` catalog methods, `Connection.info`); existing
`src/main` still compiles and checkstyle passes. After implementation, both
commands pass.

## Conflicts / pending

- **Prepared execution and non-query outcomes are deferred.** ADR 0018 §7 lists
  prepared execution and the full sample interfaces for the
  `java-sample-interfaces` slice, but the queue task scopes this slice to
  catalog and metadata operations only. Prepared execution and non-query
  outcomes (`QueryResult` growth, affected rows, row-count results, batches)
  move to the `java-csv-backend-seam` slice. No seam type here anticipates
  them.
- `InfoValue` settles the sample-owned `SQLGetInfo` result type ADR 0018 §5
  leaves to this slice; the seam never exposes the proto `GetInfoResponse`.
- No SQL Server capture and no ODBC reference ambiguity are involved; ADR 0018
  and ADR 0015 §2 are the normative sources. No `docs/archive/deferred.md` entry is
  added.
- `java.sql` stays out of the seam and `SidecarBackend`; JDBC remains confined
  to the later H2 backend.
