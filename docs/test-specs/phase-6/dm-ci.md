# CI: required Driver Manager job on a provisioned Windows runner (Phase 6)

Task: `6-dm-ci`. Branch: `feat/dm-ci`.

Scope: the roadmap's required Driver Manager tier (`docs/archive/roadmap.md`, "Driver
Manager end-to-end testing (required)"). The opt-in `.\scripts\test-dm.ps1
-Provision` run now executes on every push to `main` and every pull request as
a named CI job on a GitHub-hosted Windows runner. The local D3 gate
(`scripts/test.ps1`) stays hermetic and DM-free.

This fixture is host-internal: there is no SQL Server capture and no driver
behavior change. No scenario, `REQUIRED_SCENARIOS`, baseline,
`PENDING_REPLAY`, mock-sidecar, or `tools/sqlserver-baseline` change; no
task-tester. The oracle is the roadmap's DM section, the deferred item's
acceptance (`docs/archive/deferred.md`), the existing `scripts/test-dm.ps1`
provisioning/cleanup contract, and the frozen decisions below.

## Decision: hosted runner, system-scope driver and user-scope DSN

Use a GitHub-hosted `windows-latest` runner with `.\scripts\test-dm.ps1
-Provision`. The runner is elevated, so `-Provision` writes the driver key and
`ODBC Drivers` value under `HKLM:\SOFTWARE\ODBC\ODBCINST.INI` (the Driver
Manager resolves driver names from HKLM, not HKCU) and the test DSN as a user
DSN under `HKCU:\SOFTWARE\ODBC\ODBC.INI`. It removes exactly what it created,
and an ephemeral runner makes the run reproducible. Do not add a self-hosted
runner or a pre-provisioned DSN. Record this choice in the task notes.

## Frozen decisions

### Job identity and trigger

- Job id `dm-tier`; `name: Driver Manager tier (provisioned)`. That job name is
  the status check (`CI / Driver Manager tier (provisioned)` in the GitHub UI);
  `DEVELOPMENT.md` documents it as the required check.
- The job lives in the existing `.github/workflows/ci.yml`, so it uses the
  existing triggers: `push` to `main` and every `pull_request`. No new trigger,
  no path filter, no `if:` guard: the job must run on every pull request.
- `needs: build-test`, matching the sample jobs, so a broken build blocks the
  expensive DM job. `timeout-minutes: 30`.
- `runs-on: windows-latest`; build and provisioning steps use `shell: pwsh`.

### Job steps

1. `actions/checkout@v4`.
2. Install Rust 1.100.1 (`dtolnay/rust-toolchain@v1`), matching the other jobs.
3. Cache Cargo with the existing
   `${{ runner.os }}-cargo-${{ hashFiles('**/Cargo.lock', '**/Cargo.toml', 'rust-toolchain.toml') }}`
   key and restore prefix.
4. Precondition: assert the runner is elevated, then fail when an ODBC
   registration already exists (HKLM driver key and `ODBC Drivers` value; HKCU
   `ODBC Data Sources` value and DSN key). The run must exercise `-Provision`
   against the staged DLL, not a pre-existing registration.
5. `.\scripts\build-sdk.ps1`: release driver DLL, setup DLL, debug Rust sample
   sidecar, and the staged `target\release\config\driver.properties`.
6. `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup`.

### `scripts/test-dm.ps1` switches

- `-RequireRun`: a skip is a failure. Every `Skip()` precondition becomes
  `FAIL: <reason>` and exits 1. After the harness invocation, a captured output
  line beginning `SKIP:` or the absence of any line beginning `PASS` is a
  `FAIL:` and exits 1 (cleanup still runs). Without the switch the behavior is
  unchanged: a skip prints `SKIP:` and exits 0.
- `-VerifyCleanup`: after the `finally` cleanup, assert every registry resource
  this invocation created is gone: the driver key (when created), the
  `ODBC Drivers` value (when created), the `ODBC Data Sources` value (when
  created), and the DSN key (when created). A leftover is
  `FAIL: cleanup left <resource>` and exits 1. Never remove a pre-existing key
  or value; a parent key another process populated may remain, and the check
  covers only what this invocation created.
- Capture the harness output so `-RequireRun` can inspect it: run `cargo run -q
  -p flex-odbc-test-harness -- --dm --dsn $DsnName`, capture stdout and stderr,
  echo it, and keep `$LASTEXITCODE`.
- The script header comment stops saying the tier is not run in CI.

### Documentation

- `DEVELOPMENT.md`: the harness section and the Running block describe the
  required `dm-tier` job and its check name, the `build-sdk.ps1` →
  `test-dm.ps1 -Provision -RequireRun -VerifyCleanup` sequence, elevated
  system-scope driver registration (HKLM) with a user-scope DSN (HKCU), the
  hosted `windows-latest` runner, and that `scripts/test.ps1` remains the
  hermetic local gate.
- `docs/archive/deferred.md`: the "No CI job runs the DM lifecycle" item is resolved by
  this task; the diagnostics/cleanup "provisioned run is pending" item records
  that the required CI job is the confirming run, whose first result is the
  pull request's own `dm-tier` check. Do not claim the runtime expectations are
  confirmed before that run.

## Acceptance

- `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, and
  `.\scripts\test.ps1` are green. `scripts/test.ps1` does not invoke the DM
  tier. CI028 keeps the `Driver Manager tier` step after the ABI test binaries,
  which now run through `scripts/run-test-binaries.ps1`.
- `.github/workflows/ci.yml` parses and contains the `dm-tier` job with the
  frozen name and steps.
- `.\scripts\test-dm.ps1` still prints `SKIP:` and exits 0 when unprovisioned;
  `.\scripts\test-dm.ps1 -RequireRun` turns that skip into exit 1.
- `-VerifyCleanup` fails on a deliberately left-behind created key and passes
  after the normal cleanup (verified by inspection, or by a local provisioned
  run where the permission layer allows one).
- If the local permission layer blocks `-Provision`, verify the skip and
  `-RequireRun` paths, statically review the provisioning/cleanup contract, and
  record the blocked local run in `docs/archive/deferred.md` (the precedent from the
  earlier DM tier tasks). The pull request's own `dm-tier` check is the
  provisioned run.

## Out of scope

- Self-hosted runner images, branch-protection settings, and GitHub
  organization configuration beyond naming the check.
- unixODBC (issue #4).
- The config-failure diagnostic path and any driver or host behavior change.
  The DM 3.x classification path is covered separately by
  `docs/test-specs/phase-6/dm-3x-classification.md`.
- `-SetupSmoke`; it stays interactive and out of CI.
