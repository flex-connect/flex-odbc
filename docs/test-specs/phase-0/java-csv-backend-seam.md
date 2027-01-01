# Java CSV backend seam (Phase 0, task `java-csv-backend-seam`)

The Java sample's `CsvBackend` becomes a real production
`dev.flexconnect.odbc.backend.seam.ConnectionFactory`, and controller
construction gains the transitional `dev.flexconnect.odbc.controller.SessionBackend`
type so one constructed backend serves both the seam and the unchanged
`SidecarBackend` wire surface. The test-local seam adapter is reduced to its
shared mapping helpers because production now provides the implementation.

No capture and no host, wire, SDK, scenario, baseline, mock, or proto behavior
changes. Nothing under `tools/sqlserver-baseline/`, `test-data/expected/`,
`sdk/`, `proto/`, or `test-harness/` changes, and no `src/main` file is edited
by this fixture.

## Reference

- No ODBC reference page applies. This is sample-internal Java code
  organization inside the Java sidecar: the seam is a backend contract, not an
  ODBC entrypoint, and no SQLSTATE surface or wire message changes. The
  Microsoft ODBC Programmer's Reference is not fetched because ADR 0018 owns
  the behavior; the reference has no rule about a sample's internal Java API.
- Governing contract: ADR 0018 `docs/adr/0018-connection-factory-seam.md`,
  §1 (the two surfaces coexist during migration), §2 (type rules), §3
  (lifecycle and close), §4 (ownership), §6 (golden test), and §7 (phasing).
- Prior fixture: `docs/test-specs/phase-0/java-sample-interfaces.md` (catalog
  and metadata operations, `InfoValue`).
- Supporting decision: ADR 0015 §2 (metadata stays catalog-owned, no
  `java.sql` types), `docs/adr/0015-sample-implementations-and-conformance-tiers.md`.

## Reference digest

Verbatim from ADR 0018 §1, the coexistence rule this slice pins:

```text
The gRPC router keeps using `SidecarBackend` until the routing slice moves
controller construction through `ConnectionFactory`; the two surfaces coexist
during the migration. `CsvBackend` and the future H2 backend implement the
seam. JDBC, if used, stays inside the H2 backend implementation and never
appears in a seam signature or in `SidecarBackend`.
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

Verbatim from ADR 0018 §3, the lifecycle and close semantics:

```text
- `connect` opens one sample connection. The connection string is the ODBC
  connection string as the sidecar received it; the implementation decides
  which keys it honors.
- `createStatement` allocates a statement owned by the connection.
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

Verbatim from ADR 0018 §4, ownership:

```text
### 4. Ownership and concurrency

- A `ConnectionFactory` is created once per data source by the composition
  root, as `CsvBackend.load` is today.
- A `Connection` owns its statements. Connection and statement ids are
  backend-internal and never appear in the seam.
- The seam is not thread-safe: one call runs at a time per connection,
  mirroring the host's ordered data dispatch. Callers serialize.
```

Verbatim from ADR 0018 §6, the golden test:

```text
### 6. Golden test

One shared golden test runs the same scenario (one `SELECT` from the CSV
fixture) through the seam and directly through `SidecarBackend`, and asserts
the result descriptors and every row are identical. The scenario definition
and comparison are shared by both paths.

In this slice the seam path uses a test-local adapter that implements the
three interfaces over a `SidecarBackend`. The adapter is contract scaffolding,
not production behavior: it proves the seam can carry a real scenario and
gives the parity oracle. `java-csv-backend-seam` and the H2 slices replace the
adapter with the real factories while keeping the scenario and comparison, so
the test remains the parity guard when the implementations land.
```

Verbatim from ADR 0018 §7, this slice's phase row:

```text
| `java-csv-backend-seam` | `CsvBackend` implements the seam; controller construction routes through `ConnectionFactory` |
```

## Scenario

Scenario 1 is the shared golden test (ADR 0018 §6) with Route A now built from
the production factory. Scenarios 3-15 are the catalog and metadata parity
scenarios from the prior fixture, with Route A now built from the production
factory. Scenario 2 proves the transitional controller construction: the same
object serves the seam factory and the wire surface.

Every route uses a fresh `TestData.backend()` (`CsvBackend.load` over the same
CSV fixture), so the backend's one-active-statement slot is free per route.
Constants shared by the routes: connection string `DSN=mock`; `maxRows` `2`;
golden SQL `select customer_id from customers order by customer_id`; direct
statement id `1`.

| # | Scenario | What it proves |
|---|---|---|
| 1 | `goldenSeamAndSidecarBackendReturnTheSameResult` | production `ConnectionFactory` route vs direct `SidecarBackend`: identical descriptor, every row, and every page field; 3 pages, 2 rows per page, 6 rows |
| 2 | `oneConstructedBackendServesTheSeamAndTheWire` | one `SessionBackend` from `TestData.backend()` serves `ConnectionFactory` (3 pages, 6 rows) and `SidecarBackend` (allocConnect/connect/getInfo/disconnect/freeConnect) |
| 3 | `tablesMatchBackend` | `TableFilters.NONE` -> 2 rows |
| 4 | `columnsMatchBackend` | `(null, null, "customers", null)` -> 7 rows |
| 5 | `primaryKeysMatchBackend` | `(null, null, "customers")` -> 1 row |
| 6 | `foreignKeysMatchBackend` | `(null, null, "customers", null, null, "orders")` -> 1 row |
| 7 | `statisticsMatchBackend` | `(null, null, "customers", 1, 0)` -> 2 rows |
| 8 | `specialColumnsMatchBackend` | `(null, null, "customers", 1, 0, 0)` -> 1 row |
| 9 | `proceduresMatchBackend` | `ProceduresFilters.NONE` -> 2 rows |
| 10 | `procedureColumnsMatchBackend` | `ProcedureColumnsFilters.NONE` -> 2 rows |
| 11 | `tablePrivilegesMatchBackend` | `TablePrivilegeFilters.NONE` -> 10 rows |
| 12 | `columnPrivilegesMatchBackend` | `(null, null, "customers", null)` -> 28 rows |
| 13 | `tablesNoMatchReturnsNoRowsOnBothRoutes` | `("missing_catalog", null, null, null)` -> 0 rows |
| 14 | `tablesSpanPagesAcrossFetch` | `TableFilters.NONE`, `maxRows` `1`, then `fetch(1)`; `schema()` stays the first descriptor while open |
| 15 | `infoReturnsSampleOwnedValues` | `connection.info(17)`, `info(18)`, `info(9999)` |

## Expected outcomes

| Scenario | Route A (production `ConnectionFactory` on `CsvBackend`) | Route B (direct `SidecarBackend`) | Match |
|---|---|---|---|
| 1 | seam `Connection`/`Statement` over `execDirect`/`fetch` | `execDirect`/`fetch` with statement id `1` | schema, 6 rows, `hasMore`/`firstRow`/`rowCount` sequences, `schema()` equals first descriptor |
| 2 | seam `Statement.execute`/`fetch` | same object's `allocConnect`/`connect`/`getInfo`/`disconnect`/`freeConnect` | `assertSame(factory, wire)`; 3 pages, 6 rows; every wire reply `success` |
| 3 | `statement.tables` | `getTables(...)` reply | schema, 2 rows, page fields |
| 4 | `statement.columns` | `getColumns(...)` | schema, 7 rows, page fields |
| 5 | `statement.primaryKeys` | `getPrimaryKeys(...)` | schema, 1 row, page fields |
| 6 | `statement.foreignKeys` | `getForeignKeys(...)` | schema, 1 row, page fields |
| 7 | `statement.statistics` | `getStatistics(...)` | schema, 2 rows, page fields |
| 8 | `statement.specialColumns` | `getSpecialColumns(...)` | schema, 1 row, page fields |
| 9 | `statement.procedures` | `getProcedures(...)` | schema, 2 rows, page fields |
| 10 | `statement.procedureColumns` | `getProcedureColumns(...)` | schema, 2 rows, page fields |
| 11 | `statement.tablePrivileges` | `getTablePrivileges(...)` | schema, 10 rows, page fields |
| 12 | `statement.columnPrivileges` | `getColumnPrivileges(...)` | schema, 28 rows, page fields |
| 13 | `statement.tables` no match | `getTables(...)` no match | schema, 0 rows, page fields |
| 14 | first page 1 row, `hasMore` true; `fetch(1)` returns the second table (`orders`), `hasMore` false; `schema()` equals the `QueryResult` schema while open | n/a (explicit seam pin) | `TABLE_NAME` is `customers` then `orders` |
| 15 | `info(17)` is `InfoValue.Text("flex-odbc CSV sample")`; `info(18)` is `InfoValue.Text("0.1.0")`; `info(9999)` throws `BackendException` with `sqlState` `HYC00` and a non-empty message | n/a (explicit seam pin) | sample-owned type, not the proto reply |

A failed seam catalog or info reply becomes
`BackendException(response.getSqlState(), response.getErrorMessage())`;
scenario 15 is the asserted SQLSTATE-channel pin. The backend route is the
oracle; no catalog cell value is hand-written beyond the explicit shape pins.

## Test pin (normative)

1. **Production seam on `CsvBackend`.** `dev.flexconnect.odbc.backend.CsvBackend`
   gains `implements ... ConnectionFactory` (it is a real
   `dev.flexconnect.odbc.backend.seam.ConnectionFactory`). Its
   `connect(String)` returns a production seam `Connection`/`Statement` that
   delegate to the same `CsvBackend` wire methods the test-only adapter used:
   allocate a connection id via `allocConnect()`, `connect(id,
   connectionString)`, `createStatement()` gets a fresh statement id,
   `execute` = `execDirect(id, stmtId, sql, List.of(), maxRows, false, 0)`,
   `fetch` = `fetch(id, stmtId, maxRows, 0, 0, 0)`, the ten catalog methods
   with the same filter fields the adapter used, `info` maps
   `GetInfoResponse` Text/Number to `InfoValue`, failures map to
   `BackendException(sqlState, message)`, and `schema()` reports the last
   result descriptor. Statement `close()` is a best-effort `freeStmt`;
   Connection `close()` closes its live statements then `disconnect` +
   `freeConnect`. Seam signatures use only sample-owned types: no `java.sql`,
   no protobuf type, and no `SidecarBackend` in a seam signature. All current
   CSV wire behavior is preserved.
2. **Transitional controller type.** Add
   `samples/java-sample/src/main/java/dev/flexconnect/odbc/controller/SessionBackend.java`:
   `public interface SessionBackend extends SidecarBackend, ConnectionFactory {}`
   (ADR 0018 §1: the two surfaces coexist during migration).
   `CsvBackend implements SessionBackend`. `server/GrpcOptions.java`'s
   `RouterSession` holds and accepts a `SessionBackend`; `CsvSessionFactory.create()`
   builds the channel controller from a `ConnectionFactory`-typed constructed
   backend (`CsvBackend.loadFromEnvironment()` assigned to the factory-typed
   object passed to `RouterSession`). Wire dispatch stays on the unchanged
   `SidecarBackend` surface: `RequestRouter`/handlers are not rewritten.
3. **Golden test.** `ConnectionFactoryGoldenTest` Route A uses
   `ConnectionFactory factory = TestData.backend();` instead of
   `SeamAdapter.factory(...)`. Scenario constants, the `EXPECTED_PAGES` 3 /
   `EXPECTED_ROWS` 6 assertions, `first.schema()` equals `statement.schema()`,
   close order, and Route B's direct `SidecarBackend` comparison are
   unchanged.
4. **Catalog parity test.** `CatalogSeamParityTest` Route A uses
   `ConnectionFactory factory = TestData.backend();` in `throughSeam`,
   `tablesSpanPagesAcrossFetch`, and `infoReturnsSampleOwnedValues`; Route B
   stays the direct `TestData.backend()` as a `SidecarBackend`. Every
   scenario, row count, filter value, and page/schema/row comparison is
   unchanged.
5. **Adapter reduction.** `backend/SeamAdapter.java` keeps only the shared
   static mapping helpers `requireSuccess`, `schemaOf`, and `pageOf`; the
   test-only `Factory`/`Connection`/`Statement` seam implementation and its
   scaffolding are deleted. No duplicate seam scaffolding remains.
6. **Controller construction test.** Add
   `samples/java-sample/src/test/java/dev/flexconnect/odbc/controller/SessionBackendTest.java`
   (JUnit 5). It obtains `SessionBackend backend = TestData.backend();`, assigns
   it to `ConnectionFactory factory` and `SidecarBackend wire`, asserts
   `assertSame(factory, wire)`, runs the seam scenario (execute the golden SQL
   with `maxRows` 2, collect pages while `hasMore`, assert 3 pages and 6 rows),
   then makes the `SidecarBackend` smoke calls (`allocConnect`, `connect`,
   `getInfo(17)`, `disconnect`, `freeConnect`) and asserts each reply's
   `success`. No hand-written cell tables beyond row count/shape.
7. **Ownership.** Every connection and statement is closed
   (try-with-resources); each route uses a fresh backend connection so the
   one-active-statement slot is free. `DataCell.NULL` semantics are untouched.
8. **Unchanged and green.** `CsvBackendTest`, `RequestRouterTest`,
   `ConnectionPolicyTest`, `AttributePolicyTest`, and all server tests stay
   unchanged and green.

This fixture is test-first. Until `task-coder` implements items 1-2, test
compilation fails only on the missing production seam symbols described under
Acceptance commands; no other source change is required by these tests.

## Replay plan

- `DriverApi` methods needed: none new; this task does not touch the harness.
- New `ScenarioDefinition`s: none. Every scenario here is an in-process JUnit
  test over `TestData.backend()` (the CSV fixture), so none carries a
  `ScenarioDefinition` `replay` / `portability` value. Classification for all
  15 scenarios is `n/a` (not `flex`, not `portable`, not `dm`, not `server`);
  nothing enters the golden replay set or `PENDING_REPLAY`.
- `REQUIRED_SCENARIOS` entries added or removed: none.
- `PENDING_REPLAY` entries added or removed: none; no `docs/archive/deferred.md` entry
  is written by this fixture.
- Per-scenario outcome: scenarios 1-2 are the seam/controller parity guard and
  scenarios 3-15 the catalog parity guard; after implementation all 15 run
  green in process, and each compares the seam route against the direct
  `SidecarBackend` route (scenarios 2 and 14-15 add their explicit shape pins).
- Assertions: the Java tests are the oracle; no capture, mock, SQL Server
  baseline, or ODBC reference is involved. `test-data/expected/*` is
  untouched.
- Every existing flex/portable scenario in the repository stays green; this
  task adds none.

## Acceptance commands

Run from the lane worktree root in PowerShell:

```powershell
mvn -B -q -f samples\java-sample\pom.xml test-compile
mvn -B -q -f samples\java-sample\pom.xml test
```

Before `task-coder` lands the production seam, only the first command runs,
and it must fail solely on the missing production seam symbols. The fixture
was captured in exactly this state (four assignment errors and one missing
class, nothing else):

```text
[ERROR] CatalogSeamParityTest.java:[242,53] incompatible types: CsvBackend cannot be converted to seam.ConnectionFactory
[ERROR] CatalogSeamParityTest.java:[269,53] incompatible types: CsvBackend cannot be converted to seam.ConnectionFactory
[ERROR] CatalogSeamParityTest.java:[301,53] incompatible types: CsvBackend cannot be converted to seam.ConnectionFactory
[ERROR] ConnectionFactoryGoldenTest.java:[53,53] incompatible types: CsvBackend cannot be converted to seam.ConnectionFactory
[ERROR] SessionBackendTest.java:[34,9] cannot find symbol: class SessionBackend
```

`src/main` compiles and checkstyle passes in that state (the failure is in
`testCompile`, after `compile` and `validate`). After implementation, both
commands pass.

## Conflicts / pending

- **Deferred beyond this slice.** The seam still does not carry prepared
  execution, non-query outcomes (`QueryResult` growth, affected rows,
  row-count results, batches), attributes, `freeCursor`, `moreResults`,
  `setPos`, `describeParam`, or environment/authentication. Those remain
  wire-only on `SidecarBackend`; no seam method is added for them. This
  supersedes the prior fixture's note that prepared execution moved into this
  slice. The task architect records this in `docs/archive/deferred.md`; the tester
  does not edit that file.
- **Full seam-based router dispatch is later.** `RequestRouter` and the
  handlers keep dispatching on `SidecarBackend`; only controller construction
  moves through `ConnectionFactory` (ADR 0018 §1 and §7). Moving dispatch
  itself is a later Java slice.
- No SQL Server capture and no ODBC reference ambiguity are involved; ADR 0018
  and ADR 0015 §2 are the normative sources. No capture contradicts anything.
- `java.sql` stays out of the seam and `SidecarBackend`; JDBC remains confined
  to the later H2 backend.
