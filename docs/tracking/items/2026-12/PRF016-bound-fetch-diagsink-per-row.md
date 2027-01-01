---
id: PRF016-bound-fetch-diagsink-per-row
kind: issue
state: resolved
status_text: resolved (2026-12-29, task P16, PR #1104)
title: A bound fetch allocates a `DiagSink` per row.
date: 2026-12-27
track: performance
priority: medium
effort: M
rationale: A bound fetch allocates a `DiagSink` per row.
evidence: `sdk/src/odbc/ffi/statement` (fetch/bulk), `sdk/src/odbc/diag.rs`
action: reuse one scratch `DiagSink` per fetch call (clear per row), or add it to `FetchScratch`; keep the per-row `01S01` ordering and `MAX_RECORDS` cap.
source: docs/performance/agreed-findings.md
plan: PT-15
updated: 2026-12-31
---

- **Category:** fetch and conversion allocations. **Owning area:**
  `sdk/src/odbc/ffi/statement` (fetch/bulk) and `sdk/src/odbc/diag.rs`.
- **Measurement:** the six commands in the 2026-12-26 run header; reports
  `.local/perf/audit-mock-{1,2,3}.json` and
  `.local/perf/audit-local-{1,2,3}.json`; tag above; commit `27cb6b59`;
  profile `debug`; phase `mock.scan.bindcol.call` (mock, library) and
  `local.bindcol.fetch` (local, in-process).
  - `mock.scan.bindcol.call` p50 11,300 / 11,300 / 11,400 ns → median
    **11,300 ns**; p95 28,000 / 28,100 / 28,200 ns → median **28,100 ns**,
    spread **1.01×**.
  - `local.bindcol.fetch` p50 13,200 / 12,500 / 12,600 ns → median
    **12,600 ns**; p95 13,300 / 12,700 / 12,900 ns → median **12,900 ns**,
    spread **1.05×**.
- **Code evidence:** `write_row` creates `DiagSink::new()` per row
  (`sdk/src/odbc/ffi/statement/fetch.rs:142`); `write_fetched_row` does the
  same (`sdk/src/odbc/ffi/statement/bulk.rs:847`); `DiagSink::new()` allocates
  `Arc<Mutex<DiagState>>` (`sdk/src/odbc/diag.rs:522-529`); `set_record_cap`
  locks (`:544`); `records()` locks per record (`:768-772`). Grep for
  `DiagSink::new()` found only these two per-row sites; the rest are
  per-handle or tests. On the `write_row` fetch path the success path takes two
  locks (`set_record_cap` at `fetch.rs:144` and `records()` at `:155`); the
  bulk path takes one (`records()` at `bulk.rs:875`).
- **Problem:** every bound row pays one heap allocation, one deallocation, and
  two mutex locks for a diagnostic sink that is empty on the success path. The
  ledger P13 after-change release measurement (release, library, `scan_rows`
  1,000,000, commit `a68fcc37`) records `mock.scan.bindcol.call` p50 1,700 ns,
  so the allocation is a visible share; in debug it is below the 1.01× noise.
  The checked-in `tools/perf/baselines/mock-release.json` is a different
  machine/tag (Intel, 4 cores, os_build 26100, `scan_rows` 100,000, DLL
  transport, commit `cb7e6615`) and records p50 14,100 ns, p95 22,900 ns; it is
  not comparable to these runs.
- **Smallest fix:** reuse one scratch `DiagSink` per fetch call (clear per row),
  or add it to `FetchScratch`; keep the per-row `01S01` ordering and
  `MAX_RECORDS` cap.
- **Expected effect:** remove one heap allocation and two mutex locks per bound
  row; a small share of the release per-row p50, below debug noise.
- **Acceptance metric:** a unit allocation-count test (like
  `sdk/src/odbc/convert/text.rs:572-581`) proving no `DiagSink` allocation per
  row, or a same-tag release A/B `mock.scan.bindcol.call` p50 ≤ 95% of the
  release baseline (the ledger P13 after-change p50 1,700 ns → ≤ 1,615 ns)
  with spread ≤ 1.1×. After command (three consecutive runs on the same tag and
  profile):
  `cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out .local/perf/audit-mock-after.json`
- **One-PR scope:** `sdk/src/odbc/ffi/statement/fetch.rs`,
  `sdk/src/odbc/ffi/statement/bulk.rs`, `sdk/src/odbc/diag.rs`.
- **Constraint:** ODBC diagnostics contract (`.claude/rules/odbc-diagnostics.md`,
  `.claude/rules/odbc-fetch.md`): per-row `01S01` ordering, `MAX_RECORDS` cap,
  `SQL_ROW_SUCCESS_WITH_INFO`; ADR 0010 decision 9 (only the rowset's first
  row is retained for `SQLGetData`). No wire change.
- PR: #1104
- Resolved (2026-12-29, task P16): reuse one scratch `DiagSink` per fetch call (reset per row) in the forward-only, static, set-pos refresh, and bulk fetch paths, removing the per-row `DiagSink` allocation; per-row `01S01` ordering and the `MAX_RECORDS` cap are unchanged.
