# FFI audit

Date: 2026-12-31
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/ffi-audit/SKILL.md`
Tracked ledger (read only): `docs/ffi/agreed-findings.md`

## Method

Deep re-run. The cartographer mapped exports, guards, string readers, wide writers, handle tokens, and the async gate. The evaluator read `sdk/src/odbc/ffi/common.rs`, `strings.rs`, `diagnostics.rs`, `allocation.rs`, `complete_async.rs`, `test_trust.rs`, and `async_exec.rs`. Handle tokens are integers, not pointers (`sdk/src/odbc/handles/registry.rs:272-280`). No `Box::into_raw` was found in the host ODBC path. The dialog `Box::into_raw` is in `sdk/src/setup_engine/dialog/win32.rs:507-541` and was not re-read in full.

Ran on Linux: proto, server, and Rust sample check, clippy, and tests passed. `cargo check -p flex-odbc` failed on Linux. ABI tests and the Windows DLL did not run. Miri did not run.

## Findings

No Critical, High, or Medium finding was proven. The exports that were opened use `guard` or `guard_with_handle` (`sdk/src/odbc/ffi/common.rs:19-23`, `:45-57`; `sdk/src/odbc/ffi/complete_async.rs:33-37`).

String reads bound `SQL_NTS` scans and reject other negative lengths (`sdk/src/odbc/ffi/strings.rs:45-75`, `:121-151`). Wide byte-counted output rejects an odd `BufferLength` (`sdk/src/odbc/ffi/strings.rs:553-555`) and does not split a surrogate pair (`:577-580`).

### Low

#### FF-L1 — diagnostic and string outputs still write through aligned references

- Severity: Low
- Tracking: ALREADY TRACKED `G5-11`
- Evidence (verified): `sdk/src/odbc/ffi/diagnostics.rs:336-339` does `diag_info.cast::<SQLINTEGER>().as_mut()` and then `*count = ...`. `sdk/src/odbc/ffi/strings.rs:191-193` writes `*length_pointer = full_length`. `sdk/src/odbc/ffi/strings.rs:563-565` does the same for a wide length pointer. Other fetch and exec sites named by the ledger were not all re-read.
- Impact: an unaligned application pointer is undefined behavior in the Rust model. Normal ODBC callers pass aligned buffers. No crash was reproduced.
- Fix: use `write_unaligned` at the cited sites.
- Effort: M

#### FF-L2 — the panic guard still recovers a poisoned lock

- Severity: Low
- Tracking: ALREADY TRACKED `G5-5`
- Evidence (verified): `sdk/src/odbc/ffi/common.rs:19-23` turns a panic into `SQL_ERROR`. `sdk/src/sync.rs:19-22` recovers a poisoned mutex instead of failing the call.
- Impact: the panic does not unwind into the host. After a panic, a later call can see half-updated state. No concrete broken-handle path was proven.
- Fix: keep the firewall. Fail the handle only if a bad state is shown.
- Effort: M

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 0 | 0 | 0 |
| Low | 0 | 2 | 0 |

First run: 0 Critical, 0 High, 0 Medium, 2 Low.
This run: 0 Critical, 0 High, 0 Medium, 2 Low.

Low findings listed: 2. None cut.
