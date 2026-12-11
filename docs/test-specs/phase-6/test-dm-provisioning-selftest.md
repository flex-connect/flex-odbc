# `scripts/test-dm.ps1` provisioning self-test (Phase 7 tooling)

Task: `7-test-dm-registry-leak` (Phase 7 tooling follow-up to architecture
finding F10).
Branch: `fix/test-dm-registry-leak`.
Test-tooling only: no driver behavior change, no baseline change, no ODBC
entrypoint.

Scope: `scripts/test-dm.ps1` currently has one provision/cleanup path
(`New-DmProvisioning`/`Remove-DmProvisioning`, PR #399 `233b888`) called by both
`Invoke-Lifecycle` and `Invoke-SetupSmoke`. `-SetupSmoke -Provision` now removes
the HKCU `ODBC.INI` root and any parent it created, and `-VerifyCleanup` checks
the lifecycle's tracked resources. What is missing is an automated,
unprivileged self-test of that HKCU path. This spec freezes that self-test; the
coder adds it to the script as the implementation commit.

This spec is test-infrastructure. **There is no ODBC entrypoint under test, no
Microsoft reference call, and no SQL Server capture.** The
Reference/Reference-digest and capture-oracle sections are not applicable and
are recorded as such below. `test-data/expected/*`,
`function-baselines.json`, `query-baselines.json`, and `REQUIRED_SCENARIOS` are
untouched.

## Reference

- None for ODBC semantics. The contract is the existing provisioning helper
  (`scripts/test-dm.ps1` `New-DmProvisioning`/`Remove-DmProvisioning`), finding
  F10 in `docs/architecture/agreed-findings.md` (lines 148-168), and the open
  umbrella entry "2026-12-10 — Architecture audit refresh accepted findings
  need fix PRs — open" in `docs/deferred.md` (line 31).

## Reference digest

Not applicable: no ODBC entrypoint is added or changed and no capture exists.
There is no Returns/SQLSTATE/argument table to freeze.

## Capture oracle

Not applicable: no SQL Server capture, no `test-data/expected/` input, and no
query case. The self-test's oracle is the registry state it snapshots itself.

## Frozen contract

1. **Switch and exit contract.** `scripts/test-dm.ps1` gains
   `[switch]$SelfTest` in its `param()` block. When `-SelfTest` is present it
   takes precedence over every other switch, is handled first in the guarded
   execution block (`$MyInvocation.InvocationName -ne '.'`), calls no
   `Test-StagedSetup`, `Test-Elevated`, or `Start-Process`, runs the self-test,
   and exits `0` when every case passes and `1` otherwise. It prints one line
   per case (`self-test <case>: pass` or
   `self-test <case>: fail - <detail>`) and a final
   `self-test: N passed` (exit 0) or `self-test: M failed` (exit 1) line,
   mirroring `scripts/check-audit-deliverable.ps1 -SelfTest` (lines 40-63).
   It runs in a non-elevated shell, never launches `odbcad32.exe`, never writes
   `HKLM`, and never writes the real `HKCU:\SOFTWARE\ODBC\ODBC.INI` tree.
2. **Path under test.** The self-test exercises the same HKCU
   provisioning/cleanup path that `-SetupSmoke -Provision` uses:
   `New-DmProvisioning -EnsureIniRoot -IniRootPath <throwaway> -ParentKeys
   <explicit>` followed by `Remove-DmProvisioning -State <state>`. The
   throwaway root is unique per run under
   `HKCU:\SOFTWARE\FlexOdbcTests\TestDmSelfTest\<runId>\ODBC.INI`, where
   `$runId = [guid]::NewGuid().ToString("N")`, and the explicit parent set is
   ordered deepest-first:
   `HKCU:\SOFTWARE\FlexOdbcTests\TestDmSelfTest\<runId>`,
   `HKCU:\SOFTWARE\FlexOdbcTests\TestDmSelfTest`,
   `HKCU:\SOFTWARE\FlexOdbcTests`. The real `$IniRoot`,
   `$SourcesKey`, `$DsnKey`, `$DriverKey`, and `$DriverListKey` are never used
   as the self-test root. `HKCU:\SOFTWARE` is not a tracked parent (it always
   exists); case (d) asserts it still exists. The `-DriverRegistration` part of
   the SetupSmoke call writes `HKLM:\SOFTWARE\ODBC\ODBCINST.INI` and calls
   `Test-Elevated`, so the unprivileged self-test deliberately omits it. The
   finding's actual side effect is the leaked HKCU `ODBC.INI` root, so this
   self-test covers exactly that path; the HKLM branch remains covered only by
   the elevated CI DM tier (`-Provision -RequireRun -VerifyCleanup`).
3. **Cases and exact assertions.** Four cases, run in order, each catching its
   own exception and recording a failure so the rest still run:
   - **(a) fresh.** Precondition: `Test-Path` is false for the throwaway root
     and for the first two tracked parents (`...\<runId>` and
     `...\TestDmSelfTest`); `HKCU:\SOFTWARE\FlexOdbcTests` may be present or
     absent and is recorded. Snapshot `Test-Path` for the root and every
     tracked parent. After `New-DmProvisioning`: `Test-Path` is true for the
     root; every tracked key that was absent before is now present;
     `$state.CreatedIniRoot` is `$true`; `CreatedSourcesKey`,
     `CreatedSourcesValue`, `CreatedDsnKey`, `CreatedDriverKey`,
     `CreatedDriverListKey`, and `CreatedDriverListValue` are all `$false`; the
     root has no values and no child keys. After `Remove-DmProvisioning`:
     `Test-Path` for every tracked key equals its pre-run snapshot (the
     pre-run state is restored), in particular the root, `...\<runId>`, and
     `...\TestDmSelfTest` are gone.
   - **(b) pre-existing.** Use a second unique `$runId`. Before provisioning,
     create `...\<runId>` and its `ODBC.INI` root, and set
     `ODBC.INI\Sentinel = "keep"` (`REG_SZ`). Provision with the same explicit
     parent set. Assert after provisioning and after cleanup: `Test-Path` is
     true for the root and `...\<runId>`; the `Sentinel` value is still
     `"keep"`; `$state.CreatedIniRoot`, `CreatedSourcesKey`, `CreatedDsnKey`,
     and every driver flag are `$false` (a pre-existing key and value are never
     removed or modified). The case's own finally removes `...\<runId>`
     recursively so it cannot leak.
   - **(c) idempotent.** After case (a)'s cleanup, call
     `Remove-DmProvisioning -State $state` a second time inside `try`/`catch`.
     Assert no exception is thrown and every tracked key's `Test-Path` still
     equals the case (a) pre-run snapshot. A second cleanup is a no-op.
   - **(d) no collateral.** Before any case, snapshot the real
     `HKCU:\SOFTWARE\ODBC\ODBC.INI` tree, the `HKLM` keys `$DriverKey`
     (`HKLM:\SOFTWARE\ODBC\ODBCINST.INI\<DriverName>`) and `$DriverListKey`
     (`HKLM:\SOFTWARE\ODBC\ODBCINST.INI\ODBC Drivers`), and the existence of
     `HKCU:\SOFTWARE` and `HKCU:\SOFTWARE\ODBC`. After all cases and the outer
     `finally`, recompute and assert exact equality: the real HKCU ODBC.INI
     tree and the two HKLM driver keys are state-for-state unchanged (absent
     stays absent, present keeps the same value names, kinds, and data), and
     `HKCU:\SOFTWARE` still exists. The snapshot is scoped to exactly these
     roots (recursively within them) and does not enumerate HKCU or HKLM
     broadly.
4. **Cleanup in `finally`.** `Invoke-DmSelfTest` wraps all four cases in
   `try`/`finally`. The `finally` removes each case's unique
   `...\TestDmSelfTest\<runId>` tree recursively, then removes
   `...\TestDmSelfTest` and `...\FlexOdbcTests` only when they did not exist
   before the self-test (a pre-existing key survives; a non-empty key is left
   alone because a non-recursive `Remove-Item -Force` fails silently). A failed
   case therefore cannot leak the throwaway tree. The self-test also relies on
   `New-DmProvisioning`'s own catch and `Remove-DmProvisioning` for the
   tracked keys, but the outer `finally` is the backstop.
5. **Unchanged surfaces.** The default invocation and both CI invocations
   (`-Provision -RequireRun -VerifyCleanup` and the same with
   `-ClientSimulator`) are unchanged. `New-DmProvisioning` and
   `Remove-DmProvisioning` signatures and semantics are unchanged; the
   `-VerifyCleanup` block's semantics are unchanged. The only new switch is
   `-SelfTest`, and it is ignored unless present.
6. **Documentation.** `DEVELOPMENT.md` gains one line documenting
   `.\scripts\test-dm.ps1 -SelfTest` (the architect places it in the
   `.\scripts\test-dm.ps1` paragraph near lines 439-460, after the
   `-SetupSmoke` sentence). The script's header comment block (lines 22-27)
   gains the matching usage line as part of the coder's script edit.

## Acceptance commands

The coder runs, from the repository root in PowerShell 7:

```powershell
# Syntax parses.
$errors = $null
[System.Management.Automation.Language.Parser]::ParseFile(
    (Resolve-Path .\scripts\test-dm.ps1), [ref]$null, [ref]$errors) | Out-Null
if ($errors) { $errors; exit 1 }

# Passes unprivileged, and leaves no residue across two consecutive runs.
pwsh -NoProfile -File .\scripts\test-dm.ps1 -SelfTest
$LASTEXITCODE            # 0; output ends "self-test: 4 passed"
pwsh -NoProfile -File .\scripts\test-dm.ps1 -SelfTest
$LASTEXITCODE            # 0

# The default invocation still behaves as before (skip path when unprovisioned).
pwsh -NoProfile -File .\scripts\test-dm.ps1
$LASTEXITCODE            # 0; same SKIP message as before
```

After the runs, `Test-Path HKCU:\SOFTWARE\FlexOdbcTests\TestDmSelfTest` is
false when it was false before the runs, and the real
`HKCU:\SOFTWARE\ODBC\ODBC.INI` and the two HKLM driver keys are unchanged.

## What must not change

- `Invoke-Lifecycle` and `Invoke-SetupSmoke` behavior, including the
  `-VerifyCleanup` block and both CI invocations
  (`-Provision -RequireRun -VerifyCleanup [-ClientSimulator]`).
- `New-DmProvisioning` / `Remove-DmProvisioning` signatures and semantics.
- No CI workflow edits. No Pester module, no network, no SQL Server, no
  sidecar, no TLS material, no staged-DLL requirement, and no
  `MSSQL_SA_PASSWORD` dependency.
- No `sdk/`, `proto/`, `samples/`, mock, baseline, `REQUIRED_SCENARIOS`, or
  `test-data/expected/` change.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no capture, no
  `PENDING_REPLAY` change, no `step_matches`. This is not a function-replay
  slice.
- Assertions: the four self-test cases are ordinary script assertions run by
  `.\scripts\test-dm.ps1 -SelfTest`, not the harness.

## Conflicts / pending

- None. No reference/capture conflict: there is no reference call and no
  capture. The HKLM registration branch is out of scope for the unprivileged
  self-test by design (item 2); it stays covered by the elevated CI DM tier.
  Closing the deferred umbrella item is the architect's edit to
  `docs/deferred.md`, not the tester's.
