# Memory audit

Date: 2026-12-31
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/memory-audit/SKILL.md`
Tracked ledger (read only): `docs/memory/agreed-findings.md`

## Method

Deep re-run. The cartographer mapped handle lifetime, result pages, diagnostic caps, the deferred teardown queue, OAuth cache caps, and the async worker. The evaluator read `registry.rs` alloc paths, `result_set.rs` page release, `diag.rs` caps, `sidecar.rs` deferred queue, `async_exec.rs`, and `oauth/cache.rs` cap checks.

The memory skill says the audit never builds or profiles. This deep re-run still ran the Linux crate checks listed in the other files. No heap profile ran. `flex-odbc` did not compile on Linux, so host unit tests did not run.

## Findings

No Critical, High, or Medium leak was proven.

Verified bounds:
- Deferred teardown queue cap is 64 (`sdk/src/sidecar.rs:263`, `:671-678`). This matches the M7 fix.
- Fetch record cap is clamped to 16..=1024 (`sdk/src/odbc/diag.rs:22-29`). Fetch raises the cap (`sdk/src/odbc/stmt/fetch.rs:884-888`). `DiagSink::clear` resets it to 16 (`sdk/src/odbc/diag.rs:559-563`).
- Cursor finish clears page rows (`sdk/src/odbc/result_set.rs:703-709`).
- OAuth cache tests still assert `MAX_ENTRIES` (`sdk/src/oauth/cache.rs:341`).

### Low

#### ME-L1 — the async worker is pinned, but its thread is still detached

- Severity: Low
- Tracking: ALREADY TRACKED `M8`, update. The pin is present. The join is still missing.
- Evidence (verified): `sdk/src/odbc/async_exec.rs:98` calls `pin_module(PinSite::AsyncWorker)`. `:108-124` spawns the worker and drops the `JoinHandle`. The worker holds `Arc<Statement>` (`:107`).
- Impact: the statement stays alive until the worker returns. The pin stops a DLL unload while the thread runs. Memory is released when the worker ends, not when the handle is freed. Free during async is blocked by the async gate.
- Fix: store the join handle and join it when the operation is collected or the environment is freed.
- Effort: M

`G3-4` was not re-read in the proto or the sidecar guide. It is not counted as a finding in this run.

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 0 | 0 | 0 |
| Low | 0 | 0 | 1 |

First run: 0 Critical, 0 High, 0 Medium, 1 Low.
This run: 0 Critical, 0 High, 0 Medium, 1 Low.

Low findings listed: 1. None cut.
