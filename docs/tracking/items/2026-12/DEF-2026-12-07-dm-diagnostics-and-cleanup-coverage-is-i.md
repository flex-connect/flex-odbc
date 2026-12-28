---
id: DEF-2026-12-07-dm-diagnostics-and-cleanup-coverage-is-i
kind: def
state: resolved
status_text: resolved (2026-12-20, 7-dm-wide-diagnostics-provisioned-run / PR #459 run)
title: DM diagnostics and cleanup coverage is implemented; the provisioned run is pending
date: 2026-12-07
track: cross-cutting
order: 256
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, while implementing `6-dm-harness-diagnostics`
- Reference-derived, not yet observed locally: the reference marks the
  connected-state rules `(DM)`. `SQLFreeHandle(SQL_HANDLE_DBC, dbc)` while the
  connection is connected is expected to return `SQL_ERROR`/`HY010` with the
  DBC still valid, and a second `SQLDisconnect` is expected to return
  `SQL_ERROR`/`08003`. The tier pins both; local validation reached the skip
  path only (the permission layer blocked `test-dm.ps1 -Provision`), so the
  provisioned runtime run is left to the required `dm-tier` CI job above.
- Reference-derived, not yet observed locally: the wide diagnostics entrypoints
  now run through the DM. `SQLGetDiagRecW` is expected to return the UTF-16
  `HY000` record with its unit-count `TextLengthPtr`; `SQLGetDiagFieldW` is
  expected to return `SQL_DIAG_SQLSTATE` with a 10-byte `StringLengthPtr` and
  truncate `SQL_DIAG_MESSAGE_TEXT` pair-safely. This is the wide-entrypoint
  coverage for diagnostics; confirm it with the provisioned run.
- Isolation gap resolved by `6-dm-cleanup-childless-dbc`: the connected-DBC
  free check allocated a live statement first, so the direct host would also
  return `HY010` for the live child, and the check could not isolate the DM's
  connected-state screen from the host's live-child rule. The tier now frees a
  childless connected DBC first (expecting `HY010` and a still-valid DBC, with
  a `NOTE` because the direct host frees it), then repeats the check with a
  live statement. The direct host still frees a childless connected DBC, while
  the reference marks the DM's before-disconnect `HY010` as `(DM)`; the host
  behavior stays as is.
- Open: the config-failure diagnostic path stays open. The standard provisioned
  run points at a healthy registry driver key, so it cannot exercise a driver
  whose configuration is missing; the `IM004`-through-DM item above remains
  open.
- Expected: the reference's `(DM)` `HY010`/`08003` rules and the direct-ABI
  host rules for the wide diagnostics fields. The tier prints a `NOTE` beside
  the childless connected-DBC free and takes the failure path if the DM stops
  returning `HY010`.
- Local validation (task `6-dm-ci`): the permission layer blocked invoking
  `test-dm.ps1` entirely, including the unprovisioned skip path, so the skip and
  `-RequireRun` behavior and the provisioning/cleanup contract were reviewed by
  inspection only. The pull request's own `dm-tier` check is the first
  provisioned run.
- Needed: the required `dm-tier` CI job is the confirming run; its first result
  is the pull request's own `dm-tier` check. Do not treat the reference-derived
  expectations as confirmed until that run passes; no host change.
- Updated (2026-12-11, task `7-dm-wide-diagnostics-provisioned-run`): the
  provisioned run is still unavailable to the queue architect session. It is
  medium-integrity with no HKLM driver registration, and script execution and
  registry access are approval-blocked, so
  `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup` cannot be
  executed here. This task's change is documentation-only, so the `changes`
  job reports `docs_only=true` and the `ABI tests` job and the `dm-tier` gate
  are skipped on its own pull request; nothing in that run prints the checks.
  The authoritative provisioned run is therefore the most recent code-bearing
  run of the default DM tier: PR #459's `ABI tests` job,
  https://github.com/flex-connect/flex-odbc/actions/runs/48890256568/job/150356942006,
  which ran the exact command on `windows-latest` and prints each diagnostics
  and cleanup check's `PASS` line (the childless connected-DBC step also
  prints a `NOTE` with its observed SQLSTATE); its `dm-tier` gate passed. The
  entry stays open with that run's link, as the fallback requires, because
  those lines are readable only in the job log. Close it once the three
  `HY010` cleanup steps (free the ENV with a live DBC, free the childless
  connected DBC, free the DBC with a live statement), the second-disconnect
  `08003`, and the ANSI/wide diagnostics `PASS` lines are copied here and the
  observations are confirmed consistent. The direct-FFI host rules, the wide
  diagnostics contract, and every host state are unchanged.
- Resolved: the provisioned run in PR #459's `ABI tests` job
  (https://github.com/flex-connect/flex-odbc/actions/runs/48890256568/job/150356942006)
  printed `PASS diagnostics (record walk)`, `PASS diagnostics (record fields)`,
  `PASS diagnostics (wide record and fields)`, `PASS diagnostics (ANSI and wide
  truncation)`, `PASS diagnostics (cleared by success)`, `PASS diagnostics
  (SQL_NULL_HANDLE)`; `PASS cleanup (SQLFreeHandle(ENV) with a live DBC)`;
  `NOTE SQLFreeHandle(DBC) while connected with no statements: observed
  SQLSTATE HY010; the direct-ABI host frees a connected DBC that has no live
  children` followed by `PASS cleanup (SQLFreeHandle(DBC) while connected with
  no statements)`; `PASS cleanup (SQLFreeHandle(DBC) while connected)`; `PASS
  SQLDisconnect`; `PASS cleanup (second SQLDisconnect)`; `PASS
  SQLFreeHandle(DBC)`; `PASS SQLFreeHandle(ENV)`. The observations match the
  reference-derived expectations; the direct-FFI host rules are unchanged. The
  config-failure half is closed separately in
  DEF-2026-12-06-the-dm-path-for-a-config-failure-diagnos.
