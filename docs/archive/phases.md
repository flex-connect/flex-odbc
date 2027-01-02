# Delivery phases

Archived from `docs/developer/phases.md`.

Phases are historical delivery labels. They are still used by the frozen test
specs under `docs/test-specs/phase-<n>/` and by the queue task `phase` field;
they are not a current work plan. The full phase history and ledger are in
`docs/archive/roadmap.md`; development decisions D1–D21 are in
`docs/adr/0045-development-decisions.md`.

Phase 0a has no spec directory. Phases 0–5 use the roadmap scope below, while
`docs/test-specs/phase-0/` also holds later specs (Java, harness, CI).

The archived roadmap's "Explicitly out of scope / future" and "Driver Manager
end-to-end testing" sections are in `docs/archive/roadmap.md`. The still-open
unixODBC Driver Manager extension requirement is in
[DEVELOPMENT.md](../../DEVELOPMENT.md#test-strategy).

## Phases 0a–5

| Phase | Scope | Depends on | Main risk |
|---|---|---|---|
| 0a | Baseline capture: `tools/sqlserver-baseline` (load/queries/functions/all), checked-in CSVs and JSON, Rust schema/matcher validation | — | scenario catalog completeness |
| 0 | Statement spine: statement identity in the envelope, the `SQLAllocHandle(STMT)` connected-connection gate, `SQLFreeStmt`, `SQLPrepare`, `SQLExecDirect`, `SQLExecute` happy path | 0a | protocol shape |
| 1 | Result metadata: `SQLNumResultCols`, `SQLDescribeCol`, `SQLRowCount`, `SQLColAttribute` | 0 | descriptor semantics |
| 2 | Fetch path: `SQLFetch`, `SQLGetData`, `SQLBindCol`, `SQLCloseCursor`, `SQLMoreResults`, `SQLFreeStmt` close/reset | 0, 1 | buffer/indicator handling |
| 3 | Parameters: `SQLBindParameter`, `SQLDescribeParam`, `SQLNumParams`, `SQLParamData`, `SQLPutData` | 2 | type conversions |
| 4 | Catalog/info: `SQLTables`, `SQLColumns`, `SQLPrimaryKeys`, `SQLGetInfo`, `SQLGetFunctions`, `SQLGetTypeInfo` | 0, 2 | repetitive, good Workflow candidate |
| 5 | Attributes and wide entrypoints: connect/stmt attrs, `SQL...W` | 1–4 | `SQLWCHAR` encoding |

The existing phases are delivery boundaries, not a slice-then-widen split. The
D19 slice is a subset of Phases 0 and 2 (connect, `SQLExecDirect`, `SQLFetch`,
`SQLGetData`, `SQLFreeHandle(SQL_HANDLE_STMT)`, and the minimum lifecycle and
diagnostics), while widening steps also live inside those phases —
`SQLPrepare`/`SQLExecute` in Phase 0, result metadata in Phase 1, and
`SQLBindCol` in Phase 2 (with `SQLCloseCursor` now landed). Phases 3–5 remain
the larger horizontal additions.

Phase 4 is the one place a deterministic `Workflow` pipeline (implement →
review per function) is likely cheaper than sequential driver work, because the
functions share an identical shape.

Phase 9 is the scrollable-cursor design (ADR 0010): forward-only stays the
default; static/insensitive scrollable cursors, `SQLExtendedFetch`,
static-cursor bookmarks (decision 12), and positioned
`SQL_POSITION`/`SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` through `SQLSetPos`
(decision 13) are implemented. Phase 10 (ADR 0040) adds `SQLBulkOperations`,
the multirow `SQLSetPos` row-operation array, and the `SQLSetPos(SQL_ADD)`
alias; column data-at-execution is implemented and optimistic concurrency
stays deferred.

## Phases 6–12

Phases 6–12 are recorded by their test-spec directories; the labels below are
derived from the spec names in each directory.

| Phase | Test specs | Spec names cover |
|---|---|---|
| 6 | `docs/test-specs/phase-6/` | setup engine, DSN/config, Driver Manager harness, browse connect, prompt modes, schema enumeration, test isolation |
| 7 | `docs/test-specs/phase-7/` | gRPC transport and server SDKs, launch/idle, cancel, deadlines, authorization, transport config, sample conformance quoting |
| 8 | `docs/test-specs/phase-8/` | authentication: auth wire and refresh, OAuth flows/device code/token cache, certificate and integrated auth, cancel connect |
| 9 | `docs/test-specs/phase-9/` | scrollable cursors: `SQLFetchScroll`, `SQLExtendedFetch`, `SQLSetPos`, static-cursor self-update detection |
| 10 | `docs/test-specs/phase-10/` | `SQLBulkOperations`, diagnostics, wire evolution, type-binding conformance, server resource bounds, Java/type fixes, transport runtime |
| 11 | `docs/test-specs/phase-11/` | ADRs and refactors: crate surface, module boundaries, handle encapsulation, queue-runner hardening/split, SQL normalization, repo hygiene |
| 12 | `docs/test-specs/phase-12/` | release workflow, Windows installer, dev-bundle build, CodeQL/Scorecard hygiene, harness fixture path resolution |
