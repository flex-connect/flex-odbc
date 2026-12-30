# Design-patterns audit

Date: 2026-12-30
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/design-patterns-audit/SKILL.md`
Tracked ledger (read only): `docs/design-patterns/agreed-findings.md`

## Scope and method

Stages ran in order. The map covered module size, cycles, state, and error shape. The evaluator re-read the open and partly fixed DP items. No build was run.

## Findings

No Critical or High finding is still open. DP7 is marked fixed in the ledger and was not re-read.

### Medium

#### DP-M1 — module cycles remain after the DP4 split

- Severity: Medium
- Tracking: ALREADY TRACKED `DP4` (partly fixed)
- Evidence (verified): `sdk/src/sidecar.rs:106` still calls `crate::odbc::functions::id`. `sdk/src/odbc/handles/env.rs:32` still imports `crate::sidecar`. `sdk/src/odbc/connect.rs:44-48` still imports `setup_glue`. The ledger at `docs/design-patterns/agreed-findings.md:198-199` already names both residuals.
- Impact: a change in function ids or connect setup still crosses the old boundary.
- Fix: finish the DP4 follow-up: neutral function ids, and break `connect` / `setup_glue`.
- Effort: M

#### DP-M2 — exec, set-pos, and bulk logic still live in the FFI modules

- Severity: Medium
- Tracking: ALREADY TRACKED `DP8` (partly fixed)
- Evidence (verified): fetch moved to `sdk/src/odbc/stmt/fetch.rs`. `sdk/src/odbc/ffi/statement/exec.rs` is 3369 lines and `bulk.rs` is 1807 lines (line counts). The ledger says exec, set-pos, and bulk remain in the FFI folder.
- Impact: those paths still mix the C ABI with domain work, so they are hard to unit test.
- Fix: move the remaining families the same way fetch moved.
- Effort: L

#### DP-M3 — some domain paths still return `SQLRETURN` and post diagnostics

- Severity: Medium
- Tracking: ALREADY TRACKED `DP9` (partly fixed)
- Evidence (inferred from ledger, not fully recounted): `docs/design-patterns/agreed-findings.md:347-350` says the connect family now returns `OdbcError`, and other families remain. This run did not recount the 35 signatures.
- Impact: callers still cannot see the error without reading the diagnostic sink.
- Fix: continue the DP9 split for fetch, exec, and result-set families.
- Effort: L

### Low

No new Low finding. The ledger marks DP5, DP6, and DP10–DP19 fixed. Those sites were not all re-read.

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 0 | 2 | 1 |
| Low | 0 | 0 | 0 |

DP-M3 is counted as an update because the ledger already says partly fixed, and this run did not re-measure it.

Low findings listed: 0. None cut.
