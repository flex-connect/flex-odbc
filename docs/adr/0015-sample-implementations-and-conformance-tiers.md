# 0015 — Sample implementations and conformance tiers

- **Status:** accepted (2026-12-12, project-owner direction)
- **Date:** 2026-12-12
- **Deciders:** project owner (direction), task architect
- **Wire impact:** none. The harness CLI, the sample layout, and the fixture
  set change; no proto field, capability bit, or `PROTOCOL_VERSION` change.

## Context

The SDK is the deliverable. `test-harness` is the test tool for the SDK and
for sidecar implementers; the mock sidecar is the full conformance double.
The three samples (Rust, C#, Java) implement protocol v1 and today all answer
the same CSV fixture. `scripts/test.ps1` runs the full
`--replay --queries --parameters` tiers against all three, so every sample is
required to reproduce the captured SQL Server behavior.

The project owner directed on 2026-12-12 that:

- the Java sample must pass conformance and, on top of that, serve as the
  performance target and the showcase implementation;
- the C# and Rust samples may be minimal starters whose unimplemented
  functions return `HYC00`;
- the mock and Java samples run strict; only C#/Rust may skip unsupported
  functions;
- the tier switches are removed and every harness run executes all tiers;
- parameter coverage is folded into the query tier;
- conformance focuses on the SDK, not on datasets. A TDVT-scale query corpus
  (the Tableau connector test tool) is out of scope.

The Java sample currently uses the CSV backend. H2 is chosen over SQLite for
the real-database showcase because it is pure-Java embedded, supports standard
SQL (`FETCH FIRST`, schemas, `INFORMATION_SCHEMA`), has richer types, and
exposes routines through `CREATE ALIAS`. SQLite has no stored procedures and
weaker standard-SQL coverage.

The Power BI DirectQuery work (#492) demonstrated that a per-workload data
model is small (191 lines in the mock plus a checked-in case file generated
from the capture). The dataset is not the conformance oracle; the captured
call sequences are.

## Decision

### 1. Roles

| Component | Role | Mode |
|---|---|---|
| Mock sidecar | Full conformance double for host behavior | Strict |
| Java sample | Strict conformance, showcase, performance target | Strict |
| C# sample | Minimal starter (CSV, one all-types query) | `--allow-unsupported` |
| Rust sample | Minimal starter (CSV, one all-types query) | `--allow-unsupported` |

The SDK's conformance obligation is: when a sidecar returns correct values,
the host returns correct values. That obligation is tested against the mock,
not against every sample.

### 2. Java sample: H2 conformance profile

- H2 is embedded and seeded at startup from
  `test-data/customers.csv` and `test-data/orders.csv`, the same fixture the
  CSV samples read. Loading is lazy, once per accepted channel, as the CSV
  samples already do.
- The checked-in `ColumnCatalog`/`ResultSchema` model remains the source of
  result metadata and the catalog functions. The backend does **not** derive
  metadata from JDBC: H2's type names, sizes, and `INFORMATION_SCHEMA` rows do
  not reproduce the captured SQL Server-shaped baselines.
- H2 executes statements and produces rows; the backend converts JDBC values
  to the protocol's typed cells.
- Stored procedures are H2 `CREATE ALIAS` routines registered at startup and
  described by the catalog, so `SQLProcedures`, `SQLProcedureColumns`, and
  `{call ...}` have a deterministic model.
- The generic `--jdbc <url>` passthrough is out of scope for this decision.
  The backend seam keeps it possible, but the shipped sample is H2 only.

### 3. Harness CLI consolidation

Remove the `--replay`, `--queries`, and `--parameters` switches. One harness
run executes, in order:

1. the function-baseline scenarios (794 flex/portable scenarios, minus
   `PENDING_REPLAY`);
2. the parameterized query cases folded in from the parameter tier;
3. the remaining query cases.

The CLI becomes:

```text
flex-odbc-test-harness [--library | --dll <path> | --dm --dsn <name>]
    [--sidecar <command>]... [--allow-unsupported] [--case <name>]...
```

The internal modules (`function_baseline_replay`, `query_baseline_replay`)
stay; only the CLI switches go. Direct calls from unit tests keep their
granularity. `--dm` remains a separate opt-in Driver Manager flow, not a
baseline-tier selection.

### 4. `--allow-unsupported`

- It is legal only for a starter sample. Mock and Java runs reject it.
- It skips a scenario only when a call the baseline expects to succeed returns
  `HYC00` or `IM001`. It never turns a wrong value, SQLSTATE, return code, or
  message into a skip.
- It prints a coverage table (function → implemented / not implemented), which
  is the implementer's to-do list.
- For the query tier, whole cases are selected with `--case <name>` rather
  than skipped by SQLSTATE: a starter that implements one query would
  otherwise fail the other cases with an unknown-query error.

### 5. Query fixture

The query tier is a host data-path test, not a connector test. Replace the
business dataset with an edge-case fixture:

- one type-matrix query covering every host basic type (`SQL_WVARCHAR`,
  `SQL_VARCHAR`, `SQL_BIT`, `SQL_DECIMAL`, `SQL_INTEGER`, `SQL_DOUBLE`,
  `SQL_TYPE_TIMESTAMP`) with one row for each of NULL, minimum, maximum, zero,
  empty string, fractional value, and wide characters;
- one paging case above `PAGE_SIZE` (100) rows to exercise `has_more` and a
  second fetch;
- one empty-result case to exercise the empty-page row-count rule;
- the parameterized cases moved from `parameter-baselines.json`.

The fixture is captured from SQL Server and never hand-edited. The current
`country_revenue` join case can be removed: joins are backend SQL semantics,
not host conformance. The Power BI traces remain the translation corpus for
the host normalizer, not a conformance tier.

### 6. C# and Rust starters

- One all-types query over the CSV fixture; every other statement or catalog
  call returns `HYC00` with a diagnostic.
- Unimplemented functions return `HYC00` (optional feature not implemented),
  never `IM001` (the Driver Manager's "function not supported" classification).
- A sample-level `ConnectionFactory` seam (`ConnectionFactory` → `Connection`
  → `Statement`) is the implementer surface. The protocol adapter and the
  controller stay as they are; implementers replace the factory classes.

### 7. ConnectionFactory seam is sample-level, not wire

The seam organizes the sample's own code. It does not change
`SidecarBackend` or the wire protocol. Java's JDBC model maps onto it almost
one-to-one; C#/Rust implement only the CSV subset behind it. The sidecar guide
documents the seam as "implement these classes" rather than "read the whole
model tree."

## Consequences

- `scripts/test.ps1` and CI run the mock and Java strictly, and the C#/Rust
  starters with `--allow-unsupported` plus their `--case` selection. Workflow
  job names stay stable so required checks are not renamed.
- `CLAUDE.md`, `DEVELOPMENT.md`, `docs/sidecar-guide.md`, and the test specs
  stop describing per-sample full conformance and the tier switches.
- The Java sample gains an H2 dependency, pinned and built by Maven. The CSV
  samples stay dependency-free.
- The CSV fixture remains the single source of truth for data; H2 loads it.
- The function baselines and the shrinking query fixture stay tester-owned
  and re-captured.
- The cross-implementation tier still exists for implementers, but it no
  longer implies that every sample implements every function.

## Alternatives considered

- **Keep the per-tier CLI switches.** Rejected: one run is the contract, and
  selective execution is an internal concern, not a user-facing tier.
- **Java as a pure JDBC passthrough.** Rejected: it cannot pass the function
  baselines, whose catalog rows and 72 compared `SQLGetData` results are
  SQL Server-shaped.
- **Keep the business dataset and grow toward TDVT.** Rejected: that tests
  backend SQL semantics, not the SDK. The host is the deliverable.
- **SQLite instead of H2.** Rejected: no stored procedures and weaker
  standard-SQL support.

## Follow-ups

- Implementation tasks are intentionally not queued yet; the owner wants a
  `grill-me` review first.
- The Java sample's demo profile (generic JDBC URL) is a possible later
  addition, not part of this decision.
