---
id: DEF-2026-12-06-the-dm-path-for-a-config-failure-diagnos
kind: def
state: resolved
status_text: resolved (2026-12-20, 6-dm-config-failure-provisioned-run / PR #435 run)
title: The DM path for a config-failure diagnostic is untested
date: 2026-12-06
track: tooling
order: 288
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while implementing `6-config-bad-driver-diagnostic`
- Observed: the ABI tests cover only a direct-FFI caller. With the driver entry
  missing or unusable, `SQLAllocHandle(ENV)` now returns a host-only ENV and the
  four connect entrypoints report `IM002`/`IM001` on the DBC; whether
  `odbc32.dll` passes that record through or substitutes its own `IM004` (it
  allocates the ENV itself) is untested because the DM tier is not provisioned
  yet.
- Updated (2026-12-08, task `6-dm-config-failure-diagnostic`): the DM tier
  now observes both shapes through `odbc32.dll` in
  `scripts/test-dm.ps1` (harness `--dm --dsn <name> --dm-config-failure
  missing|unusable`). A unique HKCU scratch tree is pointed at with
  `FLEX_ODBC_ODBCINST_ROOT`: `missing` has no `flex-odbc` driver subkey (host
  `IM002`) and `unusable` has one with `ProtocolType=carrier-pigeon` (host
  `IM001`). The healthy HKLM driver key and HKCU DSN are untouched, and the
  script removes exactly the scratch keys it creates. The harness requires
  `SQLConnectW`/`SQLDriverConnectW` to return `SQL_ERROR` and successful
  teardown; it reads the diagnostic chain from the DBC, falls back to the ENV
  chain when the DBC chain is empty, and prints every record's handle, state,
  native error, and message plus a `SUMMARY ... classification=
  pass-through|dm-substituted|unobserved` line. An empty chain on both handles
  is recorded as `unobserved` and does not fail the run, so a DM substitution
  or a DM-held diagnostic is recorded rather than frozen as a host
  expectation.
- Expected: the opt-in DM tier (`6-dm-harness-*`) records the observed DM
  behavior; the direct-FFI contract is the oracle until then.
- Needed: run `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup` on
  a provisioned runner (the `ABI tests` job runs it on code-bearing
  pull requests, and the `dm-tier` gate depends on that job)
  and copy the four observed chains — shape, entrypoint, each record's
  state/native/message, classification, and teardown — into this entry, then
  close it if the DM either passes the host record through or substitutes a
  state consistently. Do not change the direct-FFI states to match an
  unverified DM substitution. The local session that added the case could not
  run the DM script (script/registry execution requires approval), so the
  first code-bearing `ABI tests` run is the observation.
- Updated (2026-12-11, task `6-dm-config-failure-provisioned-run`): the
  provisioned run is still unavailable to the queue architect session. It is
  medium-integrity with no HKLM driver registration, and script execution and
  registry access are approval-blocked, so
  `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup` cannot be
  executed here. This task's change is documentation-only, so the `changes`
  job reports `docs_only=true` and the `ABI tests` job and the `dm-tier` gate
  are skipped on its own pull request; nothing in that run prints the chains.
  The authoritative provisioned run is therefore the most recent code-bearing
  run of the default DM tier: PR #435's `ABI tests` job,
  https://github.com/flex-connect/flex-odbc/actions/runs/48861140547/job/150255099671,
  which ran the exact command on `windows-latest` and prints the four chains;
  its `dm-tier` gate passed. The entry stays open with that run's link, as the
  fallback requires, because the four records are readable only in the job
  log. Close it once the chains — shape, entrypoint, each record's
  state/native/message, classification, and teardown — are copied here and the
  classification is confirmed consistent. The direct-FFI `IM002`/`IM001`
  contract, the mapping table, and every host state are unchanged; no
  direct-FFI state is aligned to an unverified DM substitution.
- Resolved: the provisioned run in PR #435's `ABI tests` job
  (https://github.com/flex-connect/flex-odbc/actions/runs/48861140547/job/150255099671)
  printed the four chains: `SUMMARY shape=missing entrypoint=SQLConnectW
  expected=IM002 records=0 classification=unobserved`; `SUMMARY shape=missing
  entrypoint=SQLDriverConnectW expected=IM002 records=0
  classification=unobserved`; `SUMMARY shape=unusable entrypoint=SQLConnectW
  expected=IM001 records=0 classification=unobserved`; `SUMMARY shape=unusable
  entrypoint=SQLDriverConnectW expected=IM001 records=0
  classification=unobserved`; all four `PASS` with successful teardown. The DM
  returned `SQL_ERROR` with an empty diagnostic chain on both the DBC and the
  ENV for both shapes and both entrypoints, so the classification is
  consistently `unobserved`; the direct-FFI `IM002`/`IM001` contract, the
  mapping table, and every host state are unchanged.
