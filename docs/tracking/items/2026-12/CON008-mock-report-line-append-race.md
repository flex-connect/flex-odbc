---
id: CON008-mock-report-line-append-race
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-t8-mock-report-race, PR #1029)
title: Mock `report_line`/`record_connection_string` append race
date: 2026-12-27
track: concurrency
priority: low
effort: M
rationale: Mock `report_line`/`record_connection_string` append race
evidence: `test-harness/src/bin/mock_sidecar`
action: A process-global report mutex (or a single writer thread) around the append; drop the `BENCH_CACHE` lock before `report_line`.
source: docs/concurrency/agreed-findings.md
plan: PT-29
updated: 2026-12-28
---

- **Evidence.** `test-harness/src/bin/mock_sidecar/mod.rs:1908-1932,3881-3895`.
- **Interleaving.** Concurrent mock handlers call
  `report_line`/`record_connection_string` (`:1908-1932`), which open the
  report file with append and `writeln!` without a lock; `writeln!` may issue
  multiple writes, so lines can interleave. `bench_entry` holds `BENCH_CACHE`
  (`:3882-3884`) across build and `report_line` (`:3891-3892`).
- **Consequence.** Flaky report-file assertions in tests; a slow report file
  blocks other `bench_entry` callers.
- **Problem.** No lock around the report-file append; the cache lock is held
  across file I/O.
- **Smallest proposed fix.** A process-global report mutex (or a single writer
  thread) around the append; drop the `BENCH_CACHE` lock before `report_line`.
- **Scope.** One reviewable PR (`test-harness/src/bin/mock_sidecar/mod.rs`).
- **Status.** open.
- Resolved (2026-12-28, task refactor-t8-mock-report-race, PR #1029): serialized mock report-file appends with `REPORT_LOCK`.
