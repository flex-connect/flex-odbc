# Release workflow (Phase 12, tooling)

Plan task: `release-workflow`. Branch: `feat/release-workflow`. Design:
ADR 0025 decisions 1, 6, and 8 (`docs/adr/0025-windows-installer.md`),
amended by this task.

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: the release workflow is
packaging and distribution only. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no new ODBC deviation entry in `docs/archive/deferred.md`.
Nothing under `tools/sqlserver-baseline/`, `test-data/`, `sdk/`, `proto/`,
`samples/`, or `scripts/` changes. The tester changes only this spec; the coder
implements `.github/workflows/release.yml`, the ADR amendment, and the docs
named below. The fixture commit is the spec only; the red state is that
`.github/workflows/release.yml` and the docs do not exist yet, and the coder
makes the acceptance checks green.

## Scope

| Area | Files |
|---|---|
| Release workflow | `.github/workflows/release.yml` (new) |
| ADR amendment | `docs/adr/0025-windows-installer.md` (decision 6 and decision 8 in-place `**Amendment (2026-12-20).**` notes; header `Grill:` line unchanged) |
| Docs | `BUILD.md` (new `### Release` section after `### Developer bundle`), `docs/developer/grpc-deployment.md` (new `## Release` section after `## Operations and verification`) |
| Spec | `docs/test-specs/phase-12/release-workflow.md` (this file) |

Out of scope:

- No host, mock, sample, proto, or wire change. No change to `sdk/`, `proto/`,
  `samples/`, `test-data/`, or any baseline JSON/CSV.
- No change to `scripts/build-installer.ps1`, `scripts/build-dev-bundle.ps1`,
  `scripts/test-dev-bundle.ps1`, `scripts/test-installer.ps1`, or any other
  script. No new script is added.
- No change to `.github/workflows/ci.yml` or any other existing workflow.
- No signing material committed: no PFX, certificate, private key, password, or
  base64 signing blob in the repository. Release signing stays operator-owned.
- No new third-party action. Use only the pinned actions already in `ci.yml`
  and the preinstalled `gh` CLI.
- `docs/grpc-deployment.md` was a redirect stub to
  `docs/developer/grpc-deployment.md`; it has since been removed.
- `docs/developer/queue-lanes.md` is unchanged (no new script or self-test).
- `docs/archive/deferred.md`, `docs/archive/deferred/open.md`, and
  `docs/archive/deferred/archive/2026-12.md` are unchanged (no new deferred entry).
- `docs/archive/roadmap.md` is unchanged by this task; the architect updates the
  Phase 12 ledger row when the phase completes.
- `docs/developer/sidecar-guide.md`, `docs/developer/odbc-support.md`, and
  `docs/developer/sidecar-guide.md` are unchanged.

## Workflow contract: `.github/workflows/release.yml`

### Header, triggers, permissions, concurrency

- `name: Release`.
- `run-name: "Release · ${{ github.ref_name }}"` (matching the other workflows'
  convention).
- Triggers:
  - `push: tags: ['v*']` (tag push only; no branch trigger);
  - `workflow_dispatch:` with no inputs (dry run; version derived from
    `Cargo.toml`).
- Workflow-level `permissions: contents: read`.
- `concurrency`:
  - `group: ${{ github.workflow }}-${{ github.ref }}`;
  - `cancel-in-progress: false` (never cancel a release).
- Workflow-level `env`:
  - `CARGO_TERM_COLOR: always`;
  - `CARGO_INCREMENTAL: "0"`.
- No `actions/cache` step (release builds are infrequent; keeps the action set
  to the pinned list below).

### Pinned actions

Use these exact SHAs, matching `ci.yml`:

| Action | Pin |
|---|---|
| `actions/checkout` | `3d3c42e5aac5ba805825da76410c181273ba90b1 # v7` |
| `dtolnay/rust-toolchain` | `d915a31d3cb64096b97269d1c7dd6373c82e7d31 # v1` |
| `actions/setup-dotnet` | `0f4a354dd5547a28c70b7853dbd95d5b67886e73 # v6` |
| `actions/upload-artifact` | `cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7` |
| `actions/download-artifact` | `9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8` |

- `dtolnay/rust-toolchain` uses `toolchain: 1.100.1`.
- `actions/setup-dotnet` uses `dotnet-version: 10.0.x`.
- `actions/checkout` uses `persist-credentials: false` and the default
  `fetch-depth` (no git history is needed).
- Release creation uses the preinstalled `gh` CLI on `windows-latest`; do not
  add a third-party release action.

### Jobs

Two jobs, so `contents: write` exists only where the release is created:

| Job id | Name | `needs` | `if` | `runs-on` | `timeout-minutes` | `permissions` |
|---|---|---|---|---|---|---|
| `build` | `Release build` | none | none (runs on both triggers) | `windows-latest` | `60` | inherits `contents: read` |
| `publish` | `Release publish` | `build` | `github.event_name == 'push'` | `windows-latest` | `10` | `contents: write` |

- `build` declares `outputs: version: ${{ steps.version.outputs.version }}`.
- `publish` is skipped on `workflow_dispatch`; the `build` job's artifact
  upload is the dry-run output.
- `publish` does not check out the repository; it only downloads the artifact
  and runs `gh release create`.

### Version derivation (`build` job, step id `version`)

- Read the `version` value under `[workspace.package]` in the repository-root
  `Cargo.toml` (same parsing as `Get-WorkspaceVersion` in
  `scripts/build-installer.ps1`). Fail if `Cargo.toml`, `[workspace.package]`,
  or `version` is missing.
- Validate the Cargo.toml version as numeric `x.y.z` or `x.y.z.w`
  (`^\d+\.\d+\.\d+(\.\d+)?$`); fail naming the bad value otherwise.
- On `push` (tag): `github.ref_name` must match
  `^v(\d+\.\d+\.\d+(?:\.\d+)?)$`; the captured version must equal the
  Cargo.toml version. Fail on a non-matching tag (for example `v1.2`,
  `v1.2.3-beta`, `release-1.2.3`) or a mismatch, naming both values.
- On `workflow_dispatch`: use the Cargo.toml version; ignore `github.ref_name`.
- Write `version=<version>` to `$GITHUB_OUTPUT`; expose it as the `build` job
  output `version`.
- Pass `-Version <version>` to both `scripts/build-installer.ps1` and
  `scripts/build-dev-bundle.ps1` so the MSI and the developer bundle come from
  the same tag.

### `build` job steps (in order)

1. **Checkout** — `actions/checkout` (pinned above), `persist-credentials:
   false`.
2. **Install Rust** — `dtolnay/rust-toolchain` (pinned above), `toolchain:
   1.100.1`.
3. **Install .NET** — `actions/setup-dotnet` (pinned above), `dotnet-version:
   10.0.x`.
4. **Derive version** — `id: version`, `shell: pwsh`, per the rules above.
5. **Build release DLLs** — `shell: pwsh`:
   `cargo build --release -p flex-odbc -p flex-odbc-setup`.
   This produces `target\release\flex_odbc.dll` and
   `target\release\flex_odbc_setup.dll` for the MSI.
6. **Build installer** — `shell: pwsh`, with the signing secrets in `env`
   (see Signing below):
   - Run `.\scripts\build-installer.ps1 -SkipBuild -Version <version>` with
     `-SignThumbprint <thumbprint>` when signing is configured, or with no
     signing flag when it is not.
   - Check `$LASTEXITCODE` and throw on non-zero.
   - The MSI is built before the developer bundle so the release MSI is
     unaffected by any later Cargo feature unification.
7. **Clean up signing material** — `if: always()`, `shell: pwsh`:
   - Remove `$env:RUNNER_TEMP\flex-odbc-signing.pfx` if present.
   - If `$env:RUNNER_TEMP\flex-odbc-signing-thumbprint.txt` exists, read the
     thumbprint, remove `Cert:\CurrentUser\My\<thumbprint>` if present, and
     remove the thumbprint file.
   - This step runs even when `Build installer` fails.
8. **Build developer bundle** — `shell: pwsh`:
   `.\scripts\build-dev-bundle.ps1 -Version <version>` (no `-SkipBuild`; it
   builds the debug harness/mock and the `test-trust-roots` test DLL).
9. **Test developer bundle** — `shell: pwsh`:
   `.\scripts\test-dev-bundle.ps1 -RequireRun`.
10. **Build debug harness and mock sidecar** — `shell: pwsh`:
    `cargo build -p flex-odbc-test-harness`.
    This produces `target\debug\flex-odbc-test-harness.exe` and
    `target\debug\flex-odbc-mock-sidecar.exe`, the prerequisites for the
    installer test's Driver Manager smoke.
11. **Test installer** — `shell: pwsh`:
    `.\scripts\test-installer.ps1 -Msi "target\installer\flex-odbc-<version>-x64.msi" -RequireRun`.
    `windows-latest` is elevated; `-RequireRun` turns a non-elevated skip into
    a failure. The script runs the full matrix including the Driver Manager
    smoke (it uses `target\test-dll\debug\flex_odbc.dll` from step 8 and the
    debug harness/mock from step 10). It also builds an upgrade MSI with
    `build-installer.ps1 -SkipBuild -Version <next>`; that upgrade MSI is not
    a release asset.
12. **Stage release assets** — `shell: pwsh`:
    - Clear and recreate `target\release-assets\`.
    - Copy exactly these four files into `target\release-assets\` (fail naming
      a missing file):
      - `target\installer\flex-odbc-<version>-x64.msi`
      - `target\installer\flex-odbc-<version>-x64.msi.sha256`
      - `target\dev-bundle\flex-odbc-<version>-dev-x64.zip`
      - `target\dev-bundle\flex-odbc-<version>-dev-x64.zip.sha256`
    - Do not glob `flex-odbc-*-x64.msi`: the installer test's upgrade MSI must
      not be staged.
13. **Upload release assets** — `actions/upload-artifact` (pinned above):
    - `name: flex-odbc-release`
    - `path: target/release-assets/*`
    - `if-no-files-found: error`
    - Runs on both tag push and `workflow_dispatch` (the dry-run artifact
      upload).

### Signing

- Exact secret names:
  - `SIGNING_PFX_BASE64`: base64-encoded PFX. Signing is enabled iff this
    secret is non-empty after trimming whitespace.
  - `SIGNING_PFX_PASSWORD`: optional password for a password-protected PFX.
    Used only when `SIGNING_PFX_BASE64` is non-empty; ignored when the PFX
    secret is absent.
- Absent/empty `SIGNING_PFX_BASE64` -> unsigned MSI build with no failure:
  run `.\scripts\build-installer.ps1 -SkipBuild -Version <version>` with no
  signing flag.
- When `SIGNING_PFX_BASE64` is non-empty:
  - Decode the base64 to `$env:RUNNER_TEMP\flex-odbc-signing.pfx` with
    `[IO.File]::WriteAllBytes`.
  - Import the PFX into `Cert:\CurrentUser\My` with `Import-PfxCertificate`:
    pass `-Password` (a `SecureString` built with
    `ConvertTo-SecureString -AsPlainText -Force`) only when
    `SIGNING_PFX_PASSWORD` is non-empty; otherwise import without `-Password`.
  - Select the imported certificate with `HasPrivateKey`; fail with a clear
    message if none.
  - Record its thumbprint in
    `$env:RUNNER_TEMP\flex-odbc-signing-thumbprint.txt`.
  - Run `.\scripts\build-installer.ps1 -SkipBuild -Version <version>
    -SignThumbprint <thumbprint>`.
  - Remove the temporary PFX in a `finally` block (and the `if: always()`
    cleanup step removes it again if present).
  - The workflow uses `-SignThumbprint` after importing the PFX, not
    `-SignPfx`, so a password-protected PFX is supported and `signtool` never
    prompts for a password.
- Never echo `SIGNING_PFX_BASE64`, `SIGNING_PFX_PASSWORD`, or the decoded PFX
  bytes. Do not pass the password on a command line. GitHub masks secrets in
  logs, but the workflow must not print them.
- No signing material is committed. The temporary PFX and the imported
  certificate are removed in the `finally` block and the `if: always()` cleanup
  step.
- The developer bundle is not signed; only the MSI is signed when secrets are
  configured. The default timestamp URL from `build-installer.ps1`
  (`http://timestamp.digicert.com`) applies; no timestamp secret is added.

### `publish` job steps (tag push only)

1. **Download release assets** — `actions/download-artifact` (pinned above):
   - `name: flex-odbc-release`
   - `path: release-assets`
   - The four files land flat at `release-assets\flex-odbc-<version>-...`.
2. **Create GitHub release** — `shell: pwsh`, `env: GH_TOKEN:
   ${{ github.token }}`:
   - Read `$version = '${{ needs.build.outputs.version }}'` and
     `$tag = "v$version"`.
   - Verify all four assets exist under `release-assets\`; fail naming a
     missing file.
   - Run:
     ```powershell
     gh release create $tag `
       --repo '${{ github.repository }}' `
       --title "flex-odbc $version" `
       --notes "flex-odbc ${version}: Windows installer (MSI) and developer bundle." `
       --verify-tag `
       "release-assets/flex-odbc-$version-x64.msi" `
       "release-assets/flex-odbc-$version-x64.msi.sha256" `
       "release-assets/flex-odbc-$version-dev-x64.zip" `
       "release-assets/flex-odbc-$version-dev-x64.zip.sha256"
     ```
   - Check `$LASTEXITCODE` and throw on non-zero.
   - The release is not a draft and not a prerelease. `--verify-tag` ensures
     the tag exists; a re-run for an existing release fails at
     `gh release create` (the operator deletes the existing release first or
     uses a new tag).
- `workflow_dispatch` skips this job; no release is created.

## Docs contract

### `BUILD.md` — new `### Release` section

Place after `### Developer bundle` and before `### SQLGetInfo overrides`.
Pin these facts:

- Procedure: bump the workspace version in `Cargo.toml`
  (`[workspace.package] version`), commit, tag `v<version>`, push the tag
  (`git push origin v<version>`).
- Tag/version rule: `v<version>` -> `<version>`, numeric `x.y.z` or
  `x.y.z.w`, must equal the `Cargo.toml` version; a mismatch or non-matching
  tag fails the workflow.
- Workflow: `.github/workflows/release.yml` (`Release`) builds the release
  DLLs, the MSI via `scripts/build-installer.ps1`, and the developer bundle
  via `scripts/build-dev-bundle.ps1` from the same tag, runs
  `scripts/test-dev-bundle.ps1 -RequireRun` and
  `scripts/test-installer.ps1 -RequireRun`, and creates a GitHub release with
  the four assets:
  - `flex-odbc-<version>-x64.msi`
  - `flex-odbc-<version>-x64.msi.sha256`
  - `flex-odbc-<version>-dev-x64.zip`
  - `flex-odbc-<version>-dev-x64.zip.sha256`
- Dry run: run the `Release` workflow manually (`workflow_dispatch`); it
  derives the version from `Cargo.toml`, builds and tests the same artifacts,
  uploads the `flex-odbc-release` artifact, and skips GitHub release creation.
- Verification: each `.sha256` file is one ASCII line
  `<lowercase sha256>  <filename>`; verify with
  `Get-FileHash -Algorithm SHA256` (or `certutil -hashfile`) against the
  downloaded asset.
- Signing: optional. The workflow signs the MSI when the repository secret
  `SIGNING_PFX_BASE64` (base64-encoded PFX) is configured, with optional
  `SIGNING_PFX_PASSWORD` for a password-protected PFX; when the PFX secret is
  absent the MSI is unsigned and the workflow succeeds. Signing material is
  operator-owned and never committed; the workflow removes temporary signing
  material. The developer bundle is not signed. The default timestamp URL is
  `http://timestamp.digicert.com`.

### `docs/developer/grpc-deployment.md` — new `## Release` section

Place after `## Operations and verification` and before
`## Documentation follow-ups`. Pin these facts:

- The release workflow `.github/workflows/release.yml` publishes the Windows
  installer (MSI) and the developer bundle from a `v<version>` tag, with the
  four assets and their `.sha256` files (same list as `BUILD.md`).
- Verify the downloaded assets against the `.sha256` files
  (`<lowercase sha256>  <filename>`; `Get-FileHash -Algorithm SHA256` or
  `certutil -hashfile`).
- The MSI installs the release driver (`flex_odbc.dll`,
  `flex_odbc_setup.dll`); the developer bundle ships `flex_odbc_test.dll` for
  `--dll` + `--sidecar` runs; the MSI-installed release driver is for `--dm`
  runs (cross-reference `## Operations and verification`).
- Signing is optional and operator-owned: the workflow signs the MSI when
  `SIGNING_PFX_BASE64` (and optionally `SIGNING_PFX_PASSWORD`) is configured;
  unsigned builds are allowed; signing material is never committed; the
  developer bundle is not signed.
- Dry run: `workflow_dispatch` derives the version from `Cargo.toml`, builds
  and tests the artifacts, uploads the `flex-odbc-release` artifact, and skips
  release creation.
- Procedure summary: bump `Cargo.toml`, commit, tag `v<version>`, push the
  tag; link to `BUILD.md` `### Release` for the full procedure.

### ADR 0025 amendment

Amend `docs/adr/0025-windows-installer.md` in place (an amendment that does
not change the decision; record it as an `**Amendment (2026-12-20).**` note,
matching the existing decision 8 amendment style):

- Decision 6: name `.github/workflows/release.yml` as the release workflow;
  name the optional signing secrets `SIGNING_PFX_BASE64` and
  `SIGNING_PFX_PASSWORD`; state that an absent PFX secret produces an unsigned
  MSI with no failure; state that the workflow imports the PFX into the
  runner's `Cert:\CurrentUser\My` store and signs with `-SignThumbprint`,
  removes the temporary PFX and imported certificate in cleanup steps, and
  never commits or echoes signing material. The decision is unchanged.
- Decision 8: name `.github/workflows/release.yml` as the workflow that builds
  the MSI and the developer bundle from the same `v<version>` tag and attaches
  both artifacts and their `.sha256` files to the GitHub release; a
  `workflow_dispatch` dry run uploads the `flex-odbc-release` artifact and
  skips release creation. The decision is unchanged.
- Keep the header `Grill: not required — <reason>` line unchanged. No
  grill-notes file is created. `.\scripts\check-adr-grill.ps1 -BaselineRef
  origin/main` must stay green.

### Redirect stub and unchanged docs

- `docs/grpc-deployment.md` was a redirect stub to
  `docs/developer/grpc-deployment.md`; it has since been removed. The task record's
  "docs/grpc-deployment.md" wording is resolved by updating the real guide
  `docs/developer/grpc-deployment.md` (see Conflicts).
- `docs/developer/queue-lanes.md` is unchanged: no new script or self-test is added.
- `docs/archive/deferred.md`, `docs/archive/deferred/open.md`, and
  `docs/archive/deferred/archive/2026-12.md` are unchanged: no new deferred entry is
  needed.
- `docs/archive/roadmap.md` is unchanged by this task; the architect updates the
  Phase 12 ledger row when the phase completes.

## Acceptance

From the repository root in PowerShell 7:

```powershell
.\scripts\gate.ps1
.\scripts\check-agent-docs.ps1
.\scripts\check-adr-grill.ps1 -BaselineRef origin/main
.\scripts\check-secrets.ps1
python -c "import yaml, sys; yaml.safe_load(open(sys.argv[1], encoding='utf-8'))" .github/workflows/release.yml
```

- `.\scripts\gate.ps1` must pass. The change touches `.github/*`, which
  `gate.ps1` treats as code (not docs-only), so the full gate runs: audit
  deliverables, ADR grill, agent docs, docs export surface, secret scan, Rust
  line budget, `cargo fmt --all -- --check`, `cargo clippy --workspace
  --all-targets --exclude flex-odbc-perf -- -D warnings`, and
  `.\scripts\test.ps1 -Parallel`. If the local `main` ref is stale, pass
  `-Base origin/main`.
- `.\scripts\check-agent-docs.ps1` must pass (quoted CI job names and script
  flags in agent-facing docs must exist).
- `.\scripts\check-adr-grill.ps1 -BaselineRef origin/main` must pass after the
  ADR amendment; the header `Grill:` line is unchanged.
- `.\scripts\check-secrets.ps1` must pass; no signing material is committed.
- The YAML parse check must parse `.github/workflows/release.yml` without
  error. If PyYAML is unavailable, use any available YAML parser; the check is
  that the file parses as YAML.
- No new script is added, so no PSScriptAnalyzer run is required beyond the
  existing CI `Script self-tests` job (running the shared
  `scripts/run-script-selftests.ps1` wave). No hermetic check script is pinned.
- The coder must also verify the workflow against this spec's structural
  contract (triggers, permissions, concurrency, pinned SHAs, version
  derivation, signing secrets and cleanup, build/test steps, asset names,
  release creation, dry-run artifact upload); the reviewer checks the same.

Red state (fixture commit): only this spec exists; `.github/workflows/release.yml`,
the ADR amendment, and the docs do not exist yet. The YAML parse check fails
because the file is absent; `gate.ps1` passes as a docs-only change. Green
state (after implementation): all acceptance checks pass, and the workflow
matches this spec.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every check is a host-only
  tooling fixture (`replay: none`, `portability: host`). No SQL Server capture,
  no baseline JSON, and no new ODBC deviation entry in `docs/archive/deferred.md`.
- Behavior regression is frozen by the existing suites in `gate.ps1`, which
  must stay green.

Per-check outcome:

| Check | Classification | Fixture commit (red) | After implementation |
|---|---|---|---|
| `gate.ps1` | host-only tooling | green (docs-only spec) | **green** (full gate) |
| `check-agent-docs.ps1` | host-only tooling | green | **green** |
| `check-adr-grill.ps1 -BaselineRef origin/main` | host-only tooling | green | **green** (ADR amendment keeps the grill line) |
| `check-secrets.ps1` | host-only tooling | green | **green** (no signing material) |
| YAML parse of `.github/workflows/release.yml` | host-only tooling | red (file absent) | **green** |
| Workflow structural contract (triggers, permissions, SHAs, version, signing, assets, release) | host-only tooling | red (file absent) | **green** (reviewer verifies) |
| `Release` workflow dry run (`workflow_dispatch`) | host-only tooling | red (workflow absent) | **green** (operator runs after merge; not run in the fixture commit) |
| `Release` workflow tag push | host-only tooling | red (workflow absent) | **green** (operator runs on a real tag after merge; not run in the fixture commit) |

## Conflicts / pending

- **`docs/grpc-deployment.md` stub vs `docs/developer/grpc-deployment.md`.** The
  task record says "Document the release procedure in BUILD.md and
  docs/grpc-deployment.md", but `docs/grpc-deployment.md` was a redirect stub
  to `docs/developer/grpc-deployment.md` (the dev-bundle-build spec pinned that the
  stub is not expanded; it has since been removed). Pinned: the real update goes in
  `docs/developer/grpc-deployment.md` (`## Release`); `docs/grpc-deployment.md`
  stayed unchanged.
- **Signing secret design.** Pinned: `SIGNING_PFX_BASE64` (base64-encoded PFX)
  and optional `SIGNING_PFX_PASSWORD`; absent PFX -> unsigned build with no
  failure; the workflow imports the PFX into `Cert:\CurrentUser\My` and signs
  with `-SignThumbprint` (supporting password-protected PFX and avoiding a
  `signtool` password prompt); temporary PFX and imported certificate are
  removed in `finally` and `if: always()` cleanup; secrets are never echoed;
  no signing material is committed; signing stays operator-owned. The
  developer bundle is not signed.
- **Installer test on the runner.** Pinned: `test-installer.ps1 -RequireRun`
  runs on `windows-latest` (elevated) with the full matrix including the
  Driver Manager smoke. A `cargo build -p flex-odbc-test-harness` debug step
  provides `target\debug\flex-odbc-test-harness.exe` and
  `target\debug\flex-odbc-mock-sidecar.exe`; `build-dev-bundle.ps1` provides
  `target\test-dll\debug\flex_odbc.dll`. The installer test's upgrade MSI is
  not staged as a release asset.
- **No check script / no `ci.yml` change.** Pinned: no new script, no
  `ci.yml` change, no `docs/developer/queue-lanes.md` change, no PSScriptAnalyzer
  requirement, and no hermetic check script. The acceptance checks are the
  existing gate/checks plus the YAML parse check and the structural review.
- **CODEOWNERS path.** `.github/workflows/` is owned by `@xsgao-github`
  (`.github/CODEOWNERS`); the PR waits for a human merge.
- **ADR amendment and grill line.** Decision 6 and decision 8 are amended in
  place with `**Amendment (2026-12-20).**` notes; the header
  `Grill: not required — <reason>` line stays unchanged; no grill-notes file
  is created; `check-adr-grill.ps1` stays green.
- **Deferred item.** None. `docs/archive/deferred.md`, `docs/archive/deferred/open.md`, and
  `docs/archive/deferred/archive/2026-12.md` are unchanged.
- **Pre-release tags.** Not supported: the version must be numeric `x.y.z` or
  `x.y.z.w`, matching `build-installer.ps1` and `build-dev-bundle.ps1`; tags
  such as `v1.2.3-beta` fail version derivation.
- **Re-running a tag push for an existing release.** `gh release create`
  fails if the release already exists; the operator deletes the existing
  release first or uses a new tag. The workflow does not overwrite a release.
- **Release workflow scope.** The release workflow builds and tests the
  release artifacts (`test-dev-bundle.ps1 -RequireRun` and
  `test-installer.ps1 -RequireRun`); it does not run the full CI suite
  (unit/ABI/conformance/samples). Tags are cut from `main`, which passed CI.
- **MSI before bundle.** The MSI is built before the developer bundle so the
  release MSI is unaffected by any later Cargo feature unification from the
  harness build.
- **No Cargo cache.** The release workflow has no `actions/cache` step;
  release builds are infrequent and the action set stays to the pinned list.
- **`actions/download-artifact`.** The `publish` job uses the first-party
  `actions/download-artifact` pinned to the `ci.yml` SHA; no third-party
  release action is added. `gh` is the preinstalled runner CLI.
- **Ledger.** `docs/archive/roadmap.md` is not changed by this task; the architect
  updates the Phase 12 ledger row when the phase completes.
- No ODBC reference or capture conflict applies; this is a tooling contract.
