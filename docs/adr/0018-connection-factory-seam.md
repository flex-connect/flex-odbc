# 0018 — Sample connection seam (`ConnectionFactory` → `Connection` → `Statement`)

- **Status:** accepted (2026-12-13, task architect; project-owner direction
  recorded in `docs/deferred.md` as the Java epic's first slice). **Current
  state (2026-12-14):** the Java sample ships H2 only; `H2Backend` implements
  the seam and the package-private `WireBackend` carries its wire layer, with
  JDBC confined to `H2Backend`.
- **Implementation:** implemented — `samples/java-sample/src/main/java/dev/flexconnect/odbc/backend/H2Backend.java`
- **Date:** 2026-12-13
- **Deciders:** project owner (direction), task architect
- **Wire impact:** none. The seam is sample-owned code: it changes neither
  `SidecarBackend` nor the protocol, and no host code changes.

## Context

ADR 0015 §7 removed the sample-level `ConnectionFactory` → `Connection` →
`Statement` seam from that decision and deferred it to its own ADR.
`docs/deferred.md` schedules that ADR first in the Java epic: the seam
contract, then the sample interfaces including catalog and metadata
operations, then `CsvBackend` behind them, then H2 implementing the seam with
JDBC confined to the backend, then routing and the H2 default flip.

When this decision was taken, the Java sidecar had one implementer surface,
`SidecarBackend`. It is
wire-shaped: every method is keyed by the raw `(connectionId, statementId)`
pair and returns protobuf messages (`OperationResponse`, `GetInfoResponse`,
`AttributeResponse`). `CsvBackend` implemented it and `RequestRouter` called it.
That surface is the right one for the gRPC server, but it is the wrong one for
the sample's own code: it exposes protocol ids and wire messages, and it gives
the H2 backend no database-neutral contract to implement.

The epic needed two backends, CSV and H2, behind one sample-level API, with
`java.sql` confined to the H2 backend. The seam is that API. It organizes
sample code only; it is not a protocol change, and the wire envelope is
untouched.

## Decision

### 1. The seam is the sample's backend contract, not the wire contract

Add the seam interfaces under
`samples/java-sample/src/main/java/dev/flexconnect/odbc/backend/seam/`:

- `ConnectionFactory`, `Connection`, and `Statement`;
- `QueryResult`, the result pair the seam returns;
- `BackendException`, the seam's failure channel.

The gRPC router constructs sessions through `SessionBackend`, which combines
`SidecarBackend` with `ConnectionFactory`; `H2Backend` implements the seam and
the package-private `WireBackend` implements the wire surface it shares.
JDBC stays inside `H2Backend` and never appears in a seam signature or in
`SidecarBackend`.

### 2. Type rules

Seam signatures use only sample-owned types:

- results are `dev.flexconnect.odbc.model` values: `ResultSchema`,
  `ColumnSpec`, `DataPage`, `DataRow`, and `DataCell`;
- SQL NULL is `DataCell.NULL`, never a Java `null` cell;
- seam-local `QueryResult` and `BackendException` carry the rest.

`java.sql` types (`Connection`, `Statement`, `ResultSet`, `SQLException`,
`DatabaseMetaData`) and protobuf types never appear in a seam signature, and
neither does `SidecarBackend`. An implementation converts at its own boundary.

### 3. The contract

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
    public BackendException(String sqlState, String message);

    public String sqlState();
}
```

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

This slice lands the result-set path. Non-query outcomes (affected rows,
row-count results, batches) and prepared execution are added with the sample
interfaces in the follow-on slice; `QueryResult` grows then, and the golden
test stays valid because it exercises a result set.

### 4. Ownership and concurrency

- A `ConnectionFactory` is created once per data source by the composition
  root, as `H2Backend.load` is today.
- A `Connection` owns its statements. Connection and statement ids are
  backend-internal and never appear in the seam.
- The seam is not thread-safe: one call runs at a time per connection,
  mirroring the host's ordered data dispatch. Callers serialize.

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

### 6. Golden test

One shared golden test runs the same scenario (one `SELECT` from the CSV
fixture) through the seam and directly through `SidecarBackend`, and asserts
the result descriptors and every row are identical. The scenario definition
and comparison are shared by both paths.

In the current state the seam path uses the production factory on `H2Backend`
and the direct path uses the same `H2Backend` as a `SidecarBackend`; the
scenario and comparison stay shared, so the test remains the parity guard for
the implementation.

### 7. Phasing

| Slice | Delivers |
|---|---|
| This task | ADR 0018, seam type skeletons for the result-set path, golden test |
| `java-sample-interfaces` | Catalog and metadata operations, prepared execution, and the full sample interfaces |
| `java-csv-backend-seam` | `CsvBackend` implements the seam; controller construction routes through `ConnectionFactory` |
| `java-h2-*` | H2 bootstrap, normalized ANSI query path, procedures and escapes, all behind the seam with JDBC confined to the backend |
| `java-h2-default-flip`, `java-strict-acceptance` | Routing and the shipped default flip; the strict acceptance bar |
| `java-backend-rename` | H2 is the only backend: the package-private `WireBackend` carries the wire layer and the CSV execution path and selector are removed |

No conformance tier changes in this task; the current Java strict tiers stay
green.

## Consequences

- The Java sample has a database-neutral surface. H2 is the shipped
  implementation behind it, and the H2 performance target is reachable without
  exposing JDBC to sample code.
- The sample has a proto↔model conversion boundary at the seam adapter's edge.
  Keeping that conversion out of the seam signatures is the point of the type
  rule.
- `SidecarBackend` and the gRPC router share the seam through `SessionBackend`;
  no wire behavior changes.
- The golden test is the parity guard: the same scenario must produce the same
  descriptor and rows through the seam and through `SidecarBackend`.

## Alternatives considered

- **Make `SidecarBackend` the seam.** Rejected: it is wire-shaped (raw ids,
  protobuf messages), so sample code would depend on the protocol and the
  seam would not be database-neutral.
- **Expose `java.sql.Connection`/`Statement` as the seam.** Rejected: it
  puts `java.sql` types in the seam, invites metadata drift from the catalog,
  and cannot represent the CSV backend.
- **No seam.** Rejected: ADR 0015 §7 and the Java epic require one before
  any sample adopts it.

## Follow-ups

- `docs/deferred.md` (2026-12-13 Java epic) sequences the slices in §7.
- The golden test is the parity contract for `java-csv-backend-seam` and the
  H2 slices.
- The generic `--jdbc <url>` passthrough stays out of scope (ADR 0015 §2);
  the seam keeps it possible without shipping it.
