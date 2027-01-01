# Java sample connection seam (Phase 0, task `java-connection-factory-seam`)

The Java sample gets a database-neutral backend contract under
`samples/java-sample/src/main/java/dev/flexconnect/odbc/backend/seam/` and one
golden parity test that runs a single scenario through the seam and directly
through `SidecarBackend`. This fixture adds no capture and no host or wire
behavior: no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no
`PENDING_REPLAY` entry, and nothing under `tools/sqlserver-baseline/`,
`test-data/expected/`, `sdk/`, or `proto/` changes.

## Reference

- No ODBC reference page applies. This is sample-only code organization inside
  the Java sidecar; no ODBC entrypoint, SQLSTATE surface, or wire message
  changes. The governing contract is ADR 0018,
  `docs/adr/0018-connection-factory-seam.md`.
- Supporting decisions: ADR 0015 §2 (H2 profile, catalog-owned metadata,
  `java.sql` confined to the backend) and §7 (the seam was deferred to its own
  ADR), and `docs/archive/deferred.md` "2026-12-13 — Java epic" (seam first,
  interface-first, contract plus golden test).
- The ODBC reference is not fetched for this task because ADR 0018 owns the
  behavior; the reference has no rule about a sample's internal Java API.

## Reference digest

Verbatim from ADR 0018 §3 (the seam package and signatures):

```java
package dev.flexconnect.odbc.backend.seam;

public interface ConnectionFactory {
    Connection connect(String connectionString) throws BackendException;
}

public interface Connection extends AutoCloseable {
    Statement createStatement();

    @Override
    void close();
}

public interface Statement extends AutoCloseable {
    QueryResult execute(String sql, int maxRows) throws BackendException;

    DataPage fetch(int maxRows) throws BackendException;

    ResultSchema schema();

    @Override
    void close();
}

public record QueryResult(ResultSchema schema, DataPage page) {
}

public class BackendException extends Exception {
    public String sqlState();
}
```

Verbatim from ADR 0018 §3, lifecycle and close semantics:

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

Verbatim from ADR 0018 §2, the type rule:

- Seam signatures use only sample-owned types:
  - results are `dev.flexconnect.odbc.model` values: `ResultSchema`,
    `ColumnSpec`, `DataPage`, `DataRow`, and `DataCell`;
  - SQL NULL is `DataCell.NULL`, never a Java `null` cell;
  - seam-local `QueryResult` and `BackendException` carry the rest.
- `java.sql` types (`Connection`, `Statement`, `ResultSet`, `SQLException`,
  `DatabaseMetaData`) and protobuf types never appear in a seam signature, and
  neither does `SidecarBackend`. An implementation converts at its own
  boundary.

The test also pins two implementation details implied by the signatures:
`BackendException` is constructed as `new BackendException(sqlState, message)`
and exposes `sqlState()` and `getMessage()`; `QueryResult` and `BackendException`
live in `dev.flexconnect.odbc.backend.seam`.

## Scenario

- `seam_and_sidecar_backend_return_the_same_result` — one `SELECT` that spans
  three two-row pages, run through both routes, proves the seam carries a real
  result and is the parity oracle for later backend implementations.

Constants shared by both routes:

| Name | Value |
|---|---|
| SQL | `select customer_id from customers order by customer_id` |
| connection string | `DSN=mock` |
| `maxRows` | `2` |
| fixture | `test-data/customers.csv` (6 rows) |
| expected pages | `3` (has_more sequence true, true, false) |
| expected rows | `6` |

## Expected outcomes

| Call | Return | SQLSTATE | Match |
|---|---|---|---|
| Route A: `connect(DSN=mock)` | non-null `Connection` | n/a | backend returns a connection id |
| Route A: `createStatement()` | non-null `Statement` | n/a | statement owned by the connection |
| Route A: `execute(SQL, 2)` | `QueryResult` with 1-column schema and first page | n/a | 2 rows, `hasMore` true |
| Route A: `fetch(2)` twice | two more pages | n/a | 2 rows each; last `hasMore` false |
| Route A: close statement, then connection | no checked exception | n/a | best-effort `freeStmt`, then `disconnect` + `freeConnect` |
| Route B: `allocConnect` / `connect` / `execDirect` / `fetch` | same values as route A | n/a | no seam |
| Route B: close | no checked exception | n/a | `freeStmt`, then `disconnect` + `freeConnect` |
| Comparison | — | — | schemas, row lists, `hasMore`, `firstRow`, `rowCount` sequences equal |

Failure mapping is pinned by the adapter's code: a failed `OperationResponse`
becomes `BackendException(response.getSqlState(), response.getErrorMessage())`.
The golden scenario takes the success path; the failure path is not separately
asserted in this test.

## Test pin (normative)

File:
`samples/java-sample/src/test/java/dev/flexconnect/odbc/backend/ConnectionFactoryGoldenTest.java`
(package `dev.flexconnect.odbc.backend`, one JUnit 5 test).

1. **Shared scenario and mapping.** One set of scenario constants and one
   proto-to-model mapping serve both routes: `ColumnSpec` from each proto
   `Column` field; `DataCell` through the existing
   `dev.flexconnect.odbc.view.ResultProjection.toDataCell`; `DataPage` carrying
   `hasMore`, `firstRow`, and `rowCount`. Each route collects every row across
   execute plus fetch pages.
2. **Route A (seam).** A test-local private static adapter implements
   `ConnectionFactory`/`Connection`/`Statement` over a
   `SidecarBackend` obtained from `dev.flexconnect.odbc.support.TestData.backend()`
   (the CSV fixture backend). `connect` = `allocConnect()` then `connect(id,
   "DSN=mock")`; `execute` = `execDirect(id, stmtId, sql, List.of(), maxRows,
   false, 0)`; `fetch` = `fetch(id, stmtId, maxRows, 0, 0, 0)`; statement close
   = best-effort `freeStmt`; connection close = close its live statements,
   then `disconnect` + `freeConnect`. A failed `OperationResponse` maps to
   `BackendException(sqlState, message)`. This adapter is contract
   scaffolding in test code only.
3. **Route B (direct).** The same `CsvBackend` calls with no seam, same
   constants, same mapping, same close order.
4. **Assertions.** Route A asserts `statement.schema()` equals the
   `QueryResult.schema()` returned by `execute`, so the `Statement` descriptor
   accessor is exercised (an implementation whose `schema()` always returns
   `ResultSchema.empty()` fails this assertion). Schemas are equal field by
   field (record equality over `ColumnSpec`); the full `DataRow` lists are
   equal (record equality; every `DataCell` here is `IntegerCell`, so
   structural equality applies — this scenario has no `BinaryCell`, the only
   cell that compares by array identity); the `hasMore` sequence is equal; the
   `firstRow` sequence is equal; the `rowCount` sequence is equal. The test
   additionally pins the non-vacuous shape: 3 pages and 6 rows. It compares the
   seam result with `SidecarBackend`; it never compares with a hard-coded
   expected row list.
5. **Ownership.** `Connection` and `Statement` are used with
   try-with-resources; the `statement.schema()` assertion runs while the
   statement is still open, before any close.

No production class is added by this fixture. The test does not compile until
`task-coder` declares the `dev.flexconnect.odbc.backend.seam` types; the
missing-type red compile is the required test-first state.

## Replay plan

- `DriverApi` methods needed: none new; this task does not touch the harness.
- New `ScenarioDefinition`s: none, so `replay` / `portability` are `n/a` for
  this task. Nothing is `flex`/`portable`, so nothing enters the golden replay
  set or `PENDING_REPLAY`.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: the Java in-process golden test is the oracle; both routes use
  the same `CsvBackend` fixture, so a capture or SQL Server baseline is not
  involved. `test-data/expected/*`, `REQUIRED_SCENARIOS`, and the mock are
  unchanged.
- Every flex/portable scenario in the repository stays green; this task has
  no such scenario.

## Acceptance commands

Run from the worktree root in PowerShell:

```powershell
mvn -B -q -f samples\java-sample\pom.xml test-compile
mvn -B -q -f samples\java-sample\pom.xml test
```

Before `task-coder` lands the seam types, only the first command is expected
to run, and it must fail solely on the missing
`dev.flexconnect.odbc.backend.seam` symbols (existing `src/main` still
compiles). After implementation, both commands pass.

## Conflicts / pending

- None. No SQL Server capture and no ODBC reference ambiguity are involved;
  ADR 0018 is the sole normative source. No `docs/archive/deferred.md` entry is added.
- `java.sql` stays out of the seam and `SidecarBackend`; the test keeps it
  that way and leaves JDBC to the later H2 slice.
