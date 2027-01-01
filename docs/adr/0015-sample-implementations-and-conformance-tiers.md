# 0015 — Sample implementations and conformance tiers

- **Status:** accepted (2026-12-12, project-owner direction)
- **Implementation:** implemented — `samples/java-sample/`, `scripts/test.ps1`
- **Date:** 2026-12-12
- **Deciders:** project owner (direction), task architect
- **Wire impact:** additive. `HelloResponse` gains
  `unimplemented_functions`; no `PROTOCOL_VERSION` change. The harness CLI,
  the sample layout, and the fixture set change.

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
| Java sample | Strict conformance, showcase, performance target | Strict (full acceptance) |
| C# sample | Minimal starter (CSV, fixture queries) | `--allow-unsupported` |
| Rust sample | Minimal starter (CSV, fixture queries) | `--allow-unsupported` |

The SDK's conformance obligation is: when a sidecar returns correct values,
the host returns correct values. That obligation is tested against the mock,
not against every sample.

Java keeps the strict showcase and performance-target role. The expanded
strict acceptance bar — every replayable function scenario plus the extended
query fixture, its parameter cases, and lifecycle step 0 with zero skips, the
H2 backend and default, and the `JAVA_PENDING` policy — is the Java epic's
definition of done. The required Java job runs that bar through the harness's
`--strict-acceptance` modifier (§8); the earlier "current tiers" job was the
transitional bar before the epic landed.

### 2. Java sample: H2 conformance profile

- H2 runs as a named in-memory database with lower-cased identifiers and a
  `dbo` schema, seeded at startup from `test-data/customers.csv` and
  `test-data/orders.csv`, the same fixture the CSV samples read. Loading is
  lazy, once per accepted channel, as the CSV samples already do. Quoted
  identifiers remain case-sensitive, so the catalog emits them exactly as
  captured.
- H2 executes the host-normalized ANSI text the sidecar receives under ADR
  0017. Normalization is unconditional (ADR 0017 §7 stage 2): the sample no
  longer advertises a capability, and field 12 of `HelloResponse` is reserved.
  There is no `H2_EXECUTABLE`/`MODEL` per-query dispatch and no T-SQL
  dialect branch: one normalized statement shape reaches the backend, and the
  backend never translates T-SQL. A construct the normalizer leaves in T-SQL
  is either accepted by H2 as written or rejected.
- The checked-in `ColumnCatalog`/`ResultSchema` model remains the source of
  result metadata and the catalog functions. The backend does **not** derive
  metadata from JDBC: H2's type names, sizes, and `INFORMATION_SCHEMA` rows do
  not reproduce the captured SQL Server-shaped baselines.
- The catalog supplies the result metadata and the sidecar-owned escape
  results. `{call ...}`, `{escape ...}`, and `{guid '...'}` pass through the
  host normalizer unchanged (ADR 0017 §3); the backend handles them itself and
  returns the catalog's deterministic records rather than translating them to
  H2 syntax or `DatabaseMetaData`/`INFORMATION_SCHEMA` queries.
- Stored procedures are H2 `CREATE ALIAS` routines registered at startup and
  described by the catalog, so `SQLProcedures`, `SQLProcedureColumns`, and
  `{call ...}` have a deterministic model.
- The generic `--jdbc <url>` passthrough is out of scope for this decision.
  The backend seam keeps it possible, but the shipped sample is H2 only.

### 3. Harness CLI consolidation

No tier flag means one harness run, in order:

1. lifecycle checks (step 0);
2. the function-baseline scenarios (794 flex/portable scenarios, of which 97
   are global `PENDING_REPLAY`, leaving 697 runnable; 25 are the interim
   host-rejection entries, see `docs/deferred.md`);
3. the parameterized query cases folded in from the parameter tier;
4. the remaining query cases.

`--replay`, `--queries`, and `--parameters` stay as deprecated hidden aliases
during the transition. CI runs the unified form plus one alias and asserts
identical pass counts. `--case <name>` selects query cases and `--scenario
<name>` selects function scenarios for bisection; a no-match is an error, and
filtered runs are not CI acceptance. The aliases are removed after one release
with no script, doc, or required-CI use.

The CLI becomes:

```text
flex-odbc-test-harness [--library | --dll <path> | --dm --dsn <name>]
    [--sidecar <command>]... [--allow-unsupported]
    [--case <name>]... [--scenario <name>]...
```

The internal modules (`function_baseline_replay`, `query_baseline_replay`)
stay; only the user-facing tier switches go. Direct calls from unit tests keep
their granularity. `--dm` remains a separate opt-in Driver Manager flow, not a
baseline-tier selection.

### 4. `--allow-unsupported`

- It is legal only for a starter sample. Mock and Java runs reject it, and the
  mock and Java advertise no unimplemented functions.
- A starter advertises its gaps through the additive
  `HelloResponse.unimplemented_functions` list. The harness skips a scenario
  only when the function is on that list and the call the baseline expects to
  succeed returns `HYC00` or `IM001`. It never turns a wrong value, SQLSTATE,
  return code, or message into a skip, and it never attributes a
  host-generated `HYC00` to a backend: an unlisted function's `HYC00` fails
  even with the flag.
- A stale declaration must be exercised and must actually fail once, so a
  function that starts working cannot silently stay on the skip list.
- It prints a coverage table (function → implemented / not implemented), which
  is the implementer's to-do list.
- For the query tier, whole cases are selected with `--case <name>` rather
  than skipped by SQLSTATE: a starter that implements one query would
  otherwise fail the other cases with an unknown-query error.
- `SQLGetFunctions` stays host-owned and reports driver support, per the
  reference; a backend's `HYC00` is a data-source limitation and requires no
  host change.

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

The query fixture format gains what the edge cases need:

- per-column `typeCode`, `columnSize`, `decimalDigits`, and `nullable`;
- a JSON `null` cell that reads as `SQL_NULL_DATA`, not an error;
- a `readAs` choice of `char` or `wchar` (`SQL_C_WCHAR` through
  `get_data_bytes`);
- an optional `parameters` array bound with `SQLBindParameter`;
- `SQLNumResultCols` / `SQLDescribeCol` assertions before any row is read;
- the existing 256-byte part-read and `01004` assertion, which the query tier
  already performs.

The old three cases stay runnable alongside the new fixture until the new
assertions are green.

The fixture is captured from SQL Server and never hand-edited. The current
`country_revenue` join case can be removed: joins are backend SQL semantics,
not host conformance. The Power BI traces remain the translation corpus for
the host normalizer, not a conformance tier.

### 6. C# and Rust starters

- The all-types query and the 20 KB `LONGVARCHAR` query over the CSV fixture;
  every other statement or catalog call returns `HYC00` with a diagnostic.
- Unimplemented functions return `HYC00` (optional feature not implemented),
  never `IM001` (the Driver Manager's "function not supported" classification).
- The sample's `SidecarBackend` is the implementer surface. The protocol
  adapter and the controller stay as they are. A sample-level
  `ConnectionFactory` seam is deferred to its own ADR (§7).

### 7. `ConnectionFactory` seam is deferred

The sample-level `ConnectionFactory` → `Connection` → `Statement` seam is
removed from this decision and deferred to its own ADR. That ADR must state
the seam's contract and add a shared golden test that runs one scenario
through both the seam and `SidecarBackend`. Until it lands, `SidecarBackend`
remains the implementer surface and the sidecar guide documents that surface.
The seam organizes sample code only; it does not change `SidecarBackend` or
the wire protocol.

### 8. Migration and compatibility

The sample and harness changes ship as a dual-path transition, not a one-shot
replacement:

- **Java H2 dispatch.** The H2 backend and the default flip landed 2026-12-14,
  recorded in `docs/deferred.md`. The epic's acceptance run covers every
  replayable function scenario plus the query fixture, its parameter cases, and
  lifecycle step 0 with zero skips, and H2 executes the host-normalized ANSI
  text as §2 describes. Until `java-strict-acceptance` lands, the required Java
  job keeps its current strict tiers.
- **Acceptance bar.** The Java epic accepts when every replayable function
  scenario passes, plus the query fixture, its parameter cases, and lifecycle
  step 0 with zero skips. There is no literal scenario count in the bar: the
  harness's coverage tests assert the replayable set, and the acceptance run
  asserts the pass/pending/failed counts. The harness's `--strict-acceptance`
  modifier is that run: it accepts only the unified form (no tier alias, no
  `--case`/`--scenario`, no `--allow-unsupported`) with an explicit sidecar,
  derives the expected replay coverage with `replay_coverage`, and fails when
  the replay pass/pending/failed/skipped, query, parameter, or lifecycle
  counts differ. `scripts/sample-conformance.ps1 -StrictAcceptance` and the
  required Java job use it.
- **Java-only deviations.** Java may not add a global `PENDING_REPLAY` entry.
  An unavoidable Java-only deviation goes to a separate `JAVA_PENDING` list
  with a coverage test, while the global list stays
  capture-versus-reference only. `JAVA_PENDING` is a visibility list, not a
  skip mechanism: it starts empty, and any entry covering a replayable
  scenario fails the acceptance run, so a deviation is owner-approved rather
  than a silent skip. The list lives in
  `test-harness/src/function_baseline_replay.rs` beside `PENDING_REPLAY`; its
  coverage tests validate every entry and no runtime path reads it.
- **Unsupported-function capability.** A starter advertises its gaps through
  `HelloResponse.unimplemented_functions`; the mock and Java advertise nothing
  and reject `--allow-unsupported`. A stale declaration must be exercised and
  must actually fail once, so a function that starts working cannot stay on a
  skip list.
- **CLI transition.** The unified run is the contract. The deprecated aliases
  run in parallel until their removal criterion in §3 is met, and CI asserts
  the alias and unified pass counts match.
- **Fixture transition.** The extended query fixture and the old three cases
  run together until the new assertions are green. The fixture is
  capture-owned, never hand-edited.
- **Three-part names.** The quoted three-part names
  (`"flex_odbc_test"."dbo"."customers"`) are Power BI DirectQuery translation
  corpus, mock-only. Java does not claim DirectQuery support.

## Consequences

- `scripts/test.ps1` and CI run the mock and Java through the full
  function-replay wave, strictly, and gate the C#/Rust starters on lifecycle
  plus their selected `--queries --case` (default `customer_types` and
  `longvarchar_20kb`). The
  function-replay wave is not a starter gate: a starter answers `HYC00` for
  its unimplemented functions, so the full wave stays its implementer to-do
  list through the coverage table (§4). The unified run starts with lifecycle
  step 0; the deprecated aliases run in parallel until removed. Workflow job
  names stay stable so required checks are not renamed.
- `CLAUDE.md`, `DEVELOPMENT.md`, `docs/sidecar-guide.md`, and the test specs
  stop describing per-sample full conformance and the tier switches.
- The Java sample gains an H2 dependency, pinned and built by Maven. The CSV
  samples stay dependency-free.
- The CSV fixture remains the single source of truth for data; H2 loads it.
- The function baselines and the shrinking query fixture stay tester-owned
  and re-captured.
- The cross-implementation tier still exists for implementers, but it no
  longer implies that every sample implements every function.
- The `ConnectionFactory` seam needs its own ADR before any sample adopts it;
  `SidecarBackend` stays the implementer surface until then.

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

- This ADR incorporates the 2026-12-12 grill review
  (`docs/adr/grill-notes/0015-0017-grill-notes.md`).
- The H2 execution floor, the Java default-flip timing, and the deferred
  `ConnectionFactory` ADR were settled by the owner on 2026-12-13 as one
  scheduled Java epic, recorded in `docs/deferred.md`. The `JAVA_PENDING`
  policy is stated in §8 and applies when that epic lands.
- The Java sample's demo profile (generic JDBC URL) is a possible later
  addition, not part of this decision.
