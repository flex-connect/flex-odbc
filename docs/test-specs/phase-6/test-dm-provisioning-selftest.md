# `scripts/test-dm.ps1` DM provisioning self-test (test-infrastructure)

Task: `arch-f24-dm-provision-selftest` (Phase 7 tooling; F24).
Branch: `fix/dm-provisioning-selftest`. Test-tooling only: no driver behavior,
no baseline, no ODBC entrypoint, no capture.

Scope: F24 — the shared provisioning helper in `scripts/dm-provisioning.ps1`
(`New`/`Remove-DmRegistryProvisioning`, `Test-DmRegistryProvisioningClean`)
lacks an unprivileged self-test of its mutating branches. This supersedes the
earlier four-case contract: the current nine `test-dm.ps1` cases plus a new
six-case shared helper.

This spec is test-infrastructure: no ODBC entrypoint, no Microsoft reference
call, no SQL Server capture; the Reference-digest and capture-oracle sections are
N/A. `test-data/expected/*` and `REQUIRED_SCENARIOS` are untouched.

## Reference

No ODBC reference. The contract is F24 (`docs/audits/architecture/agreed-findings.md`
lines 143-162) plus the current helpers in `scripts/dm-provisioning.ps1`.

## Reference digest

Not applicable: no ODBC entrypoint is added or changed, so there is no Returns/SQLSTATE/argument table to freeze.

## Capture oracle

Not applicable: no SQL Server capture, no `test-data/expected/` input, and no query case; the oracle is the registry state the self-test snapshots itself.

## Frozen contract

### 1. Shared helper in `scripts/dm-provisioning.ps1`

- `Invoke-DmRegistryProvisioningSelfTest`, parameters `-BasePath` (default
  `HKCU:\SOFTWARE\FlexOdbcTests\TestDmProvisioningSelfTest`), `-DriverName`
  (default `flex-odbc`), `-DsnName` (default `flex-odbc SelfTest`).
- Returns an array of `[pscustomobject]@{ Name; Status; Detail }` (Status
  `pass` or `fail`; Detail the failure message or `$null`).
- Exercises `New-DmRegistryProvisioning` / `Remove-DmRegistryProvisioning` /
  `Test-DmRegistryProvisioningClean` directly, not the `test-dm` wrappers;
  never calls `Test-Elevated`, never writes `HKLM`, and never writes the real
  `HKCU:\SOFTWARE\ODBC\ODBC.INI`. It is unprivileged and HKCU-only.

### 2. Per-run tree

- `$runId = [guid]::NewGuid().ToString("N")`; `$runKey = Join-Path $BasePath
  $runId`; `$root = Join-Path $runKey "ODBC.INI"`; throwaway
  `$driverKey = Join-Path $runKey "ODBCINST.INI\$DriverName"` and
  `$driverListKey = Join-Path $runKey "ODBCINST.INI\ODBC Drivers"`;
  `$parents = @($runKey, $BasePath, "HKCU:\SOFTWARE\FlexOdbcTests")`
  (deepest-first).
- `-DriverRegistration` stays out of the unprivileged self-test by design: the
  driver paths are passed only so the refuse check can look at them and are
  never created. The HKLM registration and the exception-cleanup branches remain
  covered only by the elevated DM tier, not here.

### 3. Helper cases (six, in this order)

Each case catches its own exception and records `fail` with the message; when
create fails, the dependent cases record `fail` with a detail such as
"requires a successful provisioning-create".

| Case | Asserts |
|---|---|
| `provisioning-create` | Call `New-DmRegistryProvisioning -CreateUserDsn -IniRootPath $root -ParentKeys $parents -DriverName $DriverName -DsnName $DsnName -DriverKeyPath $driverKey -DriverListKeyPath $driverListKey` (no `-DriverRegistration`); root, `ODBC Data Sources`, and DSN key exist; `CreatedIniRoot`/`CreatedSourcesKey`/`CreatedSourcesValue`/`CreatedDsnKey` true; `CreatedDriverKey`/`CreatedDriverListKey`/`CreatedDriverListValue` false; DSN key `DSN` = `$DsnName` and `Driver` = `$DriverName`; `ODBC Data Sources` value named `$DsnName` = `$DriverName`; the driver key and driver-list key paths remain absent. |
| `provisioning-refuse` | Capture `Get-RegistryStateText (Get-RegistrySnapshot -Path $runKey)` before; call the same provisioning again with `-RefusePreExisting` in try/catch; assert it threw; assert the canonical snapshot is byte-identical afterwards (the refused call mutates nothing). |
| `provisioning-clean` | `Remove-DmRegistryProvisioning -State $state -DriverName $DriverName -DsnName $DsnName`; the runKey, root, sources key, and DSN key are absent and every tracked parent that was absent before the case is absent; `Test-DmRegistryProvisioningClean -State $state -DriverName $DriverName -DsnName $DsnName` does not throw. |
| `provisioning-survivor` | Re-create the DSN key (with a `DSN` value) after the clean case; `Test-DmRegistryProvisioningClean` throws; then remove it recursively. |
| `listening-line` | `Get-GrpcListeningEndpoint` rejects a partial line (`mock-sidecar: grpc listening on 127.0.`), a line without a trailing newline, a newline-terminated line whose address does not parse as an IP endpoint, and an address without a port (`127.0.0.1`); it returns `https://127.0.0.1:54321` for a complete IPv4 line and `https://[::1]:54321` for a complete IPv6 line; while the log is held open for writing with `FileShare.ReadWrite`, a partial write is rejected and the completed line is accepted. |
| `provisioning-residue` | Emitted from the helper's `finally` after cleanup: `pass` when `$BasePath` is absent whenever it was absent before the helper ran (or still present when it pre-existed); `fail` otherwise. A failed case cannot leak the throwaway tree. |

The helper's `finally` removes the per-run `$runKey` tree recursively, then
`$BasePath` and `HKCU:\SOFTWARE\FlexOdbcTests` only when they did not exist
before the helper ran (non-recursive, so a key another process populated
meanwhile survives), then emits `provisioning-residue`.

### 4. Standalone entry: `scripts/dm-provisioning.ps1 -SelfTest`

- No `param()` block is added (both `test-dm.ps1` and `perf.ps1` dot-source the
  file; a `param([switch]$SelfTest)` would rebind the caller's `$SelfTest`).
- At end of file, when the script was executed rather than dot-sourced
  (`$MyInvocation.InvocationName -ne '.'`) and `$args -contains '-SelfTest'`:
  run the helper, print one line per case (`self-test <case>: pass` /
  `self-test <case>: fail - <detail>`), then `self-test: N passed` (exit 0) or
  `self-test: M failed` (exit 1).
- Any other standalone invocation prints a one-line usage/error and exits 1.
  Dot-sourcing (`perf.ps1`, `test-dm.ps1`) executes none of this.

### 5. `scripts/test-dm.ps1` integration

- Move `Get-RegistrySnapshot` and `Get-RegistryStateText` from
  `test-dm.ps1` (currently lines 1487-1542) into `scripts/dm-provisioning.ps1`
  unchanged (same names and semantics), so there is one snapshot
  implementation; both callers reach them through the existing dot-source. The
  `no-collateral` case keeps calling them unchanged.
- In `Invoke-DmSelfTest`, add one guarded step after the `idempotent` case and
  before the outer `finally`: call
  `Invoke-DmRegistryProvisioningSelfTest -BasePath "HKCU:\SOFTWARE\FlexOdbcTests\TestDmProvisioningSelfTest"`
  and append every returned result to `$results`; on an unexpected throw record
  one `provisioning-helper` `fail` result. The helper owns its own cleanup.
- The standalone `test-dm.ps1 -SelfTest` therefore emits the 9 existing case
  lines plus the 6 new ones = 15 case lines on an all-pass run. The mock sidecar
  must be built for `sidecar-rebind` to pass; without it that one line is
  `skip`, and the existing final line still counts it (it prints
  `self-test: <total> passed`, so 15 either way).

### 6. Current nine `test-dm.ps1` cases (one line each, output order)

- `persistent-material`: mint into a temp state dir; validate cert/key/token, `localhost`/`127.0.0.1` SANs, >300-day expiry, 32-byte token; temp dir removed.
- `state-roundtrip`: write every field, read it back, and reject a missing field, corrupt JSON, and an unknown version.
- `endpoint-parse`: a valid endpoint yields its port and round-trips; bad shapes (`http`, no port, `abc`, `70000`, `0`) are rejected.
- `persistent-run-context`: a fake driver key under the throwaway root resolves against a temp state dir; a differing recorded `Driver` and missing cert/key/token are rejected.
- `sidecar-rebind`: start on a fixed loopback port, connect, stop, restart on the same port within the bounded retry; `skip` when the mock sidecar is absent.
- `fresh`: an absent throwaway root is created then fully removed; `CreatedIniRoot` true and every other `Created*` false; the root is empty.
- `pre-existing`: an existing root and `Sentinel` value survive provisioning and cleanup intact; every `Created*` false.
- `idempotent`: a second `Remove-DmProvisioning -State $freshState` throws nothing and changes no tracked key.
- `no-collateral`: the real `HKCU:\SOFTWARE\ODBC\ODBC.INI` tree and the two `HKLM` driver keys are state-for-state unchanged; `HKCU:\SOFTWARE` and `HKCU:\SOFTWARE\ODBC` existence unchanged.

Full output order on an all-pass run: `persistent-material`,
`state-roundtrip`, `endpoint-parse`, `persistent-run-context`,
`sidecar-rebind`, `fresh`, `pre-existing`, `idempotent`,
`provisioning-create`, `provisioning-refuse`, `provisioning-clean`,
`provisioning-survivor`, `listening-line`, `provisioning-residue`,
`no-collateral`.

## Acceptance commands

Run from the repository root in PowerShell 7:

```powershell
# All three scripts parse with no errors.
foreach ($p in @(".\scripts\dm-provisioning.ps1", ".\scripts\test-dm.ps1", ".\scripts\test-installer.ps1")) {
    $errors = $null
    [System.Management.Automation.Language.Parser]::ParseFile((Resolve-Path $p), [ref]$null, [ref]$errors) | Out-Null
    if ($errors) { $errors; exit 1 }
}

# Helper standalone: 6 cases.
pwsh -NoProfile -File .\scripts\dm-provisioning.ps1 -SelfTest
$LASTEXITCODE            # 0; output ends "self-test: 6 passed"

# Extended self-test: 15 case lines, twice, no residue.
pwsh -NoProfile -File .\scripts\test-dm.ps1 -SelfTest
$LASTEXITCODE            # 0; output ends "self-test: 15 passed"
pwsh -NoProfile -File .\scripts\test-dm.ps1 -SelfTest
$LASTEXITCODE            # 0; output ends "self-test: 15 passed"

# Default invocation still takes the same SKIP path.
pwsh -NoProfile -File .\scripts\test-dm.ps1
$LASTEXITCODE            # 0 when unprovisioned
```

After each `test-dm.ps1 -SelfTest` run,
`Test-Path HKCU:\SOFTWARE\FlexOdbcTests\TestDmProvisioningSelfTest` is false
when it was false before; the real `HKCU:\SOFTWARE\ODBC\ODBC.INI` and the two
`HKLM` driver keys are unchanged.

The lane may deny script execution or registry access; if so the operator runs
the commands above before merge and records which assertions could not execute.

## What must not change

- `Invoke-Lifecycle` / `Invoke-SetupSmoke` behavior (including `-VerifyCleanup`)
  and both CI invocations (`-Provision -RequireRun -VerifyCleanup
  [-ClientSimulator]`).
- The provisioning helpers' signatures, semantics, hives, key/value set, and
  cleanup ordering.
- No CI workflow edits, Pester, network, SQL Server, TLS material, staged-DLL
  requirement, or elevation beyond the existing elevated tier.
- No `sdk/`, `proto/`, `samples/`, mock, baseline, `REQUIRED_SCENARIOS`, or
  `test-data/expected/` change.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no capture, no
  `PENDING_REPLAY` change, no `step_matches`. This is not a function-replay
  slice.
- Assertions: the 15 cases are ordinary script assertions run by
  `.\scripts\dm-provisioning.ps1 -SelfTest` (6) and
  `.\scripts\test-dm.ps1 -SelfTest` (15), not the harness. Each is replayed
  green or, for `sidecar-rebind` without a built mock, `skip` with the detail
  "the mock sidecar ... is absent".

## Conflicts / pending

- None in the scripts. No reference call and no capture. The HKLM registration
  and exception-cleanup branches are out of scope for the unprivileged self-test
  by design (§2). Closing the deferred umbrella item is the architect's edit to
  `docs/archive/deferred.md`, not the tester's.

## Historical provenance: F10 (unchanged)

The original spec for this file was the F10 follow-up task
`7-test-dm-registry-leak` on branch `fix/test-dm-registry-leak`. It froze the
then-new `[switch]$SelfTest` in `scripts/test-dm.ps1`, the throwaway HKCU
`...\FlexOdbcTests\TestDmSelfTest\<runId>` root, and a four-case contract
(fresh, pre-existing, idempotent, no-collateral) plus the `finally` backstop.
Those four cases still exist verbatim in the current nine (§6); this revision
extends the contract with the shared F24 helper. F10's text remains in
`docs/audits/architecture/agreed-findings.md`.
