# FFI audit

Date: 2026-12-30
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/ffi-audit/SKILL.md`
Tracked ledger (read only): `docs/ffi/agreed-findings.md`

## Scope and method

Stages ran in order: export and unsafe map, evaluator check, reconciliation. No DLL was built. The host is Windows-only and this machine is Linux.

The panic guard and one unaligned-write site were re-read. Other fixed G5 items were not all re-opened.

## Findings

No Critical, High, or Medium finding was re-verified as still open. A3 and A4 are marked fixed in later ledger text after the dialog split; those Win32 paths were only spot-checked.

### Low

#### FF-L1 — diagnostic writes still use aligned references on app pointers

- Severity: Low
- Tracking: ALREADY TRACKED `G5-11`
- Evidence (verified): `sdk/src/odbc/ffi/diagnostics.rs:336-363` still does `diag_info.cast::<SQLINTEGER>().as_mut()` and the same for `SQLRETURN` and `SQLLEN`. The ledger also cites fetch, exec, and descriptor sites. Those other sites were not all re-read.
- Impact: an unaligned application pointer is undefined behavior in the Rust model. ODBC callers usually pass aligned buffers, so this is hardening, not a proven crash.
- Fix: write with `write_unaligned` / `read_unaligned` at the cited sites.
- Effort: M

#### FF-L2 — panic guard still recovers and ignores poison detail

- Severity: Low
- Tracking: ALREADY TRACKED `G5-5`
- Evidence (verified): `sdk/src/odbc/ffi/common.rs:19-23` wraps the body in `catch_unwind(AssertUnwindSafe(...))` and returns `SQL_ERROR`. `sdk/src/odbc/handles/mod.rs:75-77` still recovers a poisoned mutex.
- Impact: a panic becomes `SQL_ERROR`, which is the required firewall. After a panic, the handle may be left in a half-updated state. No concrete broken-handle path was proven in this run.
- Fix: keep the firewall. Add a poisoned-handle check only if a real bad state is shown.
- Effort: M

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 0 | 0 | 0 |
| Low | 0 | 2 | 0 |

Low findings listed: 2. None cut.
