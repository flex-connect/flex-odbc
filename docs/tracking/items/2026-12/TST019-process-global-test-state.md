---
id: TST019-process-global-test-state
kind: grooming
state: deferred
status_text: open
title: process-global test state forces single-threaded, flaky tests
date: 2026-12-27
track: testing
priority: medium
effort: M
rationale: process-global test state forces single-threaded, flaky tests
evidence: Defect: `CLAUDE.md:38` requires `--test-threads=1`; recent flake and hang fixes #734, #736, #742, #743, #731.
action: deferred; reopen if `--test-threads=1` flakes recur or a `cargo-nextest` migration is scheduled; the timeout rule is folded into the operator draft for `.claude/skills/odbc-test-author/SKILL.md`
source: docs/workflow/agreed-findings.md
plan: PT-30
updated: 2026-12-31
---

- Defect: `CLAUDE.md:38` requires `--test-threads=1`; recent flake and hang
  fixes #734, #736, #742, #743, #731.
- Correction: adopting `cargo-nextest` is a large change; deferred and
  recorded in `docs/deferred.md`. The timeout rule ("a fix that only raises a
  timeout must name the race it closes") is folded into the operator draft
  for `.claude/skills/odbc-test-author/SKILL.md`.
- Disposition: accepted (partial, low–medium), deferred.
- Grok 2026-12-24: M12 (matched; `--test-threads=1` and deferred nextest
  remain).
- Progress (2026-12-31): re-evaluated and kept deferred. `--test-threads=1`
  is required by process-global state, not timing flakiness: tests mutate
  `FLEX_ODBC_ODBCINST_ROOT`, `MOCK_SIDECAR_*`, and `FLEX_ODBC_SAMPLE_DATA`;
  `EnvGuard` relies on serial execution (`crates/flex-odbc-test-support/src/lib.rs:60-61`),
  and `DriverConfigFixture`'s process-wide lock
  (`crates/flex-odbc-test-support/src/driver_config.rs:39-42`) is not taken by
  direct `EnvGuard` users. Estimated gain from within-binary concurrency:
  local gate ~0.5-1 min (two gates on 16 logical cores; suite 329s ->
  ~270-300s); CI ~1.5-2 min (4 vCPU; critical path `build_debug` 190s +
  `Rust tests` 535s, floor `build_release` 393s + perf 179s = 572s). Reopen
  trigger unchanged.
