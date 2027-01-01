---
id: PRF026-fetch-getdata-per-call-cost
kind: grooming
state: resolved
status_text: resolved (2026-12-31, task PRF026-fetch-getdata-per-call-cost, PR #1156)
title: Cut the fixed per-call cost of `SQLFetch` / `SQLGetData`
date: 2026-12-27
track: performance
priority: low
effort: M
rationale: Cut the fixed per-call cost of `SQLFetch` / `SQLGetData`
evidence: `sdk/src/odbc/handles/registry.rs:39,63`; `SQLGetData` lookups `sdk/src/odbc/ffi/statement.rs:3788-3791`, fetch `:2896,2899`; `effective_ard` `sdk/src/odbc/handles/statement.rs:701`; `array_size`/`bind_type`/`bind_offset_ptr` `sdk/src/odbc/descriptor.rs:1014, :990, :1002`; `bound_columns` `:1570`; per-fetch `outcomes` Vec `sdk/src/odbc/ffi/statement.rs:2944`; `rowset_statuses` `sdk/src/odbc/result_set.rs:1418`.
action: `RwLock<HashMap<…>>` with a cheap `usize` hasher (or a small sharded map); `get_stmt_and_dbc(id)` taking the lock once and returning both `Arc`s; one `header_snapshot()` reading `array_size`/`bind_type`/ `bind_offset_ptr`; reuse the `outcomes`/`rowset_statuses` buffers. The "registry lock is released before the caller does anything with the object" invariant must stay true.
source: docs/performance/agreed-findings.md
plan: PT-15
updated: 2026-12-31
---

- **Defect.** Each `SQLGetData` takes the one process-wide registry mutex twice
  (with an `Arc` clone each), clears the diagnostic sink, locks
  `app_row_desc`, locks the ARD header for `array_size`, then locks
  `stmt.result`. `fetch_forward_only` adds `bound_columns()` (a fresh `Vec`),
  `bookmark_binding`/`bind_type`/`bind_offset_ptr` header locks, and a second
  `stmt.result` lock. Individually cheap; paid rows × columns times.
- **Verified evidence.** `sdk/src/odbc/handles/registry.rs:39,63`;
  `SQLGetData` lookups `sdk/src/odbc/ffi/statement.rs:3788-3791`, fetch
  `:2896,2899`; `effective_ard` `sdk/src/odbc/handles/statement.rs:701`;
  `array_size`/`bind_type`/`bind_offset_ptr` `sdk/src/odbc/descriptor.rs:1014,
  :990, :1002`; `bound_columns` `:1570`; per-fetch `outcomes` Vec
  `sdk/src/odbc/ffi/statement.rs:2944`; `rowset_statuses`
  `sdk/src/odbc/result_set.rs:1418`.
- **Tracked overlap.** 4.4 (A-4) records that the registry lock is released
  before object work and that the whole guard-and-lookup path is bounded by
  ≤ 600 ns (`local.descriptor.set`). P13 names `bound_columns()` and the row
  clone. The uncovered part is the `RwLock`/sharded registry, a single
  `get_stmt_and_dbc` lookup, one header snapshot, and reuse of the per-fetch
  `Vec`s; the task covers only that and leaves the P13 row clone and
  `bound_columns` cache out.
- **Correction to the review.** Medium overstates a measured ≤ 600 ns
  single-threaded path. The real value is multi-thread scaling, which no phase
  measures today (`mock.env.parallel` varies environments, not connections).
  Severity is low–medium; the gain is report-only.
- **Fix shape.** `RwLock<HashMap<…>>` with a cheap `usize` hasher (or a small
  sharded map); `get_stmt_and_dbc(id)` taking the lock once and returning both
  `Arc`s; one `header_snapshot()` reading `array_size`/`bind_type`/
  `bind_offset_ptr`; reuse the `outcomes`/`rowset_statuses` buffers. The
  "registry lock is released before the caller does anything with the object"
  invariant must stay true.
- **Measurement.** `mock.scan.getdata.call` p50 (single-threaded) and
  `local.bindcol.fetch` p50, report-only against the 50 % tolerance, plus a
  unit test for the one-lookup and one-snapshot paths. Run
  `cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out target/perf/g2-fetch-call-after.json`.
- PR: #1156
- Resolved (2026-12-31, task PRF026-fetch-getdata-per-call-cost, PR #1156): verified the fix shape on the
  current tree — `TokenHasher`/`TokenMap`/`TokenSet` and
  `OnceLock<RwLock<Registry>>` (`registry.rs:49,69,195`), one registry lookup
  via `StmtCtx::resolve` (`ffi/common.rs:105`, `statement.rs:1074`; ADR 0024
  replaced `get_stmt_and_dbc`), `Descriptor::header_snapshot`
  (`descriptor.rs:336`), and `FetchScratch` reuse (`result_set.rs:2305`,
  `statement.rs:1272-1298`, `stmt/fetch.rs:267`). Added the one-lookup
  regression test `stmt_ctx_resolves_statement_and_connection_in_one_lookup`;
  existing snapshot and scratch-reuse tests stay green. Report-only debug
  measurements: `local.bindcol.fetch` p50 24,500 ns (release baseline
  2,500 ns), `mock.scan.getdata.call` p50 4,000 ns (release baseline
  2,800 ns). No production code change.
