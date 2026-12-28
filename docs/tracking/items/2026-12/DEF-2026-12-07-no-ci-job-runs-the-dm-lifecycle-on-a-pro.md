---
id: DEF-2026-12-07-no-ci-job-runs-the-dm-lifecycle-on-a-pro
kind: def
state: resolved
status_text: resolved
title: No CI job runs the DM lifecycle on a provisioned runner
date: 2026-12-07
track: cross-cutting
order: 255
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: coder, while implementing `6-dm-harness-mode`
- Observed: `flex-odbc-test-harness --dm --dsn <name>` and
  `.\scripts\test-dm.ps1` are opt-in. `scripts/test.ps1` stays hermetic and
  DM-free, so CI exercises only the CLI argument validation and the skip/fail
  SQLSTATE classification; no CI job stages the DLLs, provisions a user-scope
  driver and DSN, and requires the real `odbc32.dll` lifecycle to pass.
- Expected: `docs/roadmap.md`'s required Driver Manager end-to-end tier.
- Needed: add a Windows CI job that runs `.\scripts\build-sdk.ps1` and then
  `.\scripts\test-dm.ps1 -Provision`, requiring exit 0 and the absence of
  leftover driver/DSN keys. Keep `scripts/test.ps1` unchanged so the default
  gate stays hermetic. The same invocation now covers the query flow
  (`SQLExecDirect`, result metadata, mixed `SQLBindCol`/`SQLFetch`/`SQLGetData`,
  NULL, and truncation) through the Driver Manager on the lifecycle's
  connection; the 2.x DM's bound-column `SQLGetData` `07009` screening is
  expected and is not a gap; the 3.x DM reads the cell (the direct-ABI rule)
  and the tier accepts either with a `NOTE`. That screen, and the mixed-binding reads of unbound columns
  below a higher bound column, rely on the Driver Manager honoring the
  driver's `SQL_GETDATA_EXTENSIONS` of `SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER`
  (no `SQL_GD_BOUND`); a DM build that relaxes the screen takes the harness's
  `NOTE` and failure path instead of passing silently. Local validation of
  `6-dm-harness-query` reached the skip path only (the permission layer
  blocked `test-dm.ps1 -Provision`), so the provisioned runtime run remains
  with this CI item. Follow-up `6-dm-harness-diagnostics` extends the same
  tier.
- Resolved (task `6-dm-ci`; corrected 2026-12-07): `.github/workflows/ci.yml`
  adds the required `dm-tier` job (`CI / Driver Manager tier (provisioned)`).
  On every push to `main` and every pull request it runs
  `.\scripts\build-sdk.ps1` then
  `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup` on a
  GitHub-hosted `windows-latest` runner. The job asserts an elevated runner,
  fails when an ODBC registration already exists, provisions the driver key and
  `ODBC Drivers` value under HKLM `ODBCINST.INI` and the test DSN as a user DSN
  under HKCU, requires the run to pass, and verifies that the cleanup removed
  what it created. The original HKCU-only provisioning made `SQLConnectW`
  return IM002 because the Driver Manager resolves driver names from HKLM; the
  fix PR's own `dm-tier` check is the confirming run. `scripts/test.ps1` stays
  hermetic and DM-free.
