# Developer bundle build (Phase 12, tooling)

Plan task: `dev-bundle-build`, revised by `dev-bundle-crates`, by the
2026-12-22 runtime-environment revision, by `dev-bundle-test-script-selftest`,
and by `dev-bundle-debug-dlls-no-crates` (branch
`feat/dev-bundle-debug-dlls-no-crates`, the latest revision). Branch:
`feat/dev-bundle-runtime-env` for the runtime-environment revision (the original
task branch was `feat/dev-bundle-build`). Design: ADR 0025 decision 8
(`docs/adr/0025-windows-installer.md`), amended by the first four revisions.

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: the bundle is packaging and
distribution only. There is no SQL Server scenario, no `ScenarioDefinition`,
no `REQUIRED_SCENARIOS` change, no baseline JSON, no `PENDING_REPLAY` work,
and no new ODBC deviation entry in `docs/archive/deferred.md`. Nothing under
`tools/sqlserver-baseline/`, `test-data/`, `sdk/`, or `proto/` changes.

## Facts at the branch base

The task goal text predates PR #915 (7f4f4977). At the branch base:

- PR #915 already removed `crates/` and the bundle-root `Cargo.toml` from the
  bundle and removed `Get-BundleWorkspaceManifest` / the manifest rewrite from
  `scripts/build-dev-bundle.ps1`. `crates/` and a bundle-root `Cargo.toml`
  are already absent and **must stay absent** (no crates, no workspace
  manifest, no manifest rewrite).
- PR #915 added `config/setup-schema.json`, the Driver Manager call tracer
  release build as `flex_odbc_dm_proxy.dll` (the intake's `dmproxy.dll` is
  this DLL; keep the existing name `flex_odbc_dm_proxy.dll`), the release
  `flex_odbc.dll` and `flex_odbc_setup.dll`, and `register.ps1` /
  `unregister.ps1`.
- PR #925 (889300e2) added `scripts/test-dev-bundle.ps1 -SelfTest` with 3
  cases (`summary-assert`, `missing-zip`, `no-collateral`).

This revision changes the bundle layout per the task:

- Drop the release `flex_odbc.dll`, the release `flex_odbc_setup.dll`, and a
  root `setup-schema.json` from the bundle (forbid them; distinguish them from
  the allowed `flex_odbc_debug.dll`, `flex_odbc_setup_debug.dll`, and
  `config/setup-schema.json`).
- Drop `flex_odbc_test.dll`; rename the test-trust-roots build output to
  `flex_odbc_debug.dll`.
- Drop `register.ps1` / `unregister.ps1` from the bundle (they require the
  release DLLs, which are no longer bundled). The no-install test path is
  `FLEX_ODBC_ODBCINST_ROOT` + host-launched mode.
- Keep the repository files `scripts/dev-bundle/register.ps1` and
  `scripts/dev-bundle/unregister.ps1` untouched (out of scope), but remove
  them from bundle inputs, staging, required entries, allowed top-level
  entries, and the test script.
- `register-scripts` self-test case decision: **keep the case**, unchanged in
  intent. It continues to check the repository `scripts/dev-bundle/register.ps1`
  and `scripts/dev-bundle/unregister.ps1` exist and contain the registry
  markers, so the untouched repository scripts are not silently deleted. It
  does **not** check any bundle entry. The self-test matrix stays at 9 cases.

## Scope

| Area | Files |
|---|---|
| Bundle build script | `scripts/build-dev-bundle.ps1` |
| Bundle test script | `scripts/test-dev-bundle.ps1` |
| CI | `.github/workflows/ci.yml` (`build_debug` job adds the debug setup DLL and dm-proxy artifacts; `dev_bundle` job stages the debug host/setup DLLs, harness/mock, and dm-proxy) |
| ADR amendment | `docs/adr/0025-windows-installer.md` (decision 8 `**Amendment (2026-12-23).**`) |
| Docs | `BUILD.md`, `README.md`, `docs/developer/sidecar-guide.md` §11, `docs/developer/grpc-deployment.md`, `samples/rust-sample/README.md`, `CHANGELOG.md`, `tools/dm-proxy/README.md` (copied into the bundle as `docs/developer/dm-proxy.md`) |
| Spec | `docs/test-specs/phase-12/dev-bundle-build.md` (this file) |

Out of scope (must not change):

- No host, proto, mock, sidecar, sample source, or wire change. No change to
  `sdk/`, `proto/`, `test-data/`, or any baseline JSON/CSV. Never hand-edit
  `test-data/expected/*`.
- No MSI/installer change, no new dependency, no change to
  `scripts/build-installer.ps1`, `scripts/test-installer.ps1`,
  `scripts/build-sdk.ps1`, or `.github/workflows/release.yml` (it invokes
  `build-dev-bundle.ps1` without `-SkipBuild`, so the non-`-SkipBuild` path
  builds the four commands below).
- `scripts/dev-bundle/register.ps1` and `scripts/dev-bundle/unregister.ps1`
  are left untouched; they are not bundle inputs and not bundled.
- `tools/dm-proxy/` source and manifest stay as-is; the existing
  `flex_odbc_dm_proxy.dll` name is kept. `tools/dm-proxy/README.md` is docs
  (copied into the bundle as `docs/developer/dm-proxy.md`) and **is** updated
  by this task (see Docs contract).
- `docs/test-specs/phase-12/release-workflow.md` (historical spec that still
  mentions `flex_odbc_test.dll`) is not edited by this task.
- `docs/developer/queue-lanes.md` already lists both `-SelfTest` commands; no change.
- `docs/archive/deferred.md` changes only if a deferred entry changes (none known).
- No project or build files in the bundle: no `Cargo.toml`, `crates/`,
  `build.rs`, `pom.xml`, `*.csproj`, `checkstyle.xml`, `.editorconfig`,
  `*.sln`, `*.props`, `*.targets`, or build outputs. Sample sources under
  `samples/` are included as reference source.

## Bundle layout

The zip is `target\dev-bundle\flex-odbc-<version>-dev-x64.zip`. Every entry
is at the **zip root** (no wrapper directory such as
`flex-odbc-<version>-dev-x64/`), with forward-slash separators.

Required zip-root entries:

| Entry | Source | Notes |
|---|---|---|
| `flex-odbc-test-harness.exe` | `target\debug\flex-odbc-test-harness.exe` | debug harness build |
| `flex-odbc-mock-sidecar.exe` | `target\debug\flex-odbc-mock-sidecar.exe` | debug harness build |
| `flex_odbc_debug.dll` | `target\test-dll\debug\flex_odbc.dll` | `cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll`, renamed |
| `flex_odbc_setup_debug.dll` | `target\debug\flex_odbc_setup.dll` | debug `cargo build -p flex-odbc-setup`, renamed |
| `flex_odbc_dm_proxy.dll` | `tools\dm-proxy\target\release\flex_odbc_dm_proxy.dll` | release Driver Manager call tracer (`tools/dm-proxy` is a standalone workspace) |
| `config/setup-schema.json` | `config/setup-schema.json` | setup schema for `flex_odbc_setup_debug.dll` |
| `README.md` | generated by the build script | content below |
| `test-data/` | the whole `test-data/` directory | `customers.csv`, `orders.csv`, `expected/` (`function-baselines.json`, `query-baselines.json`, `parameter-baselines.json`, `sql-normalization.json`, and the `*.csv` views) |
| `proto/` | `proto/*.proto` | all 10 proto files |
| `docs/developer/sidecar-guide.md` | `docs/developer/sidecar-guide.md` | the real guide, not the redirect stub |
| `docs/developer/dm-proxy.md` | `tools/dm-proxy/README.md` | tracer usage |
| `samples/` | `samples/` source files and READMEs | reference source; project/build files and `target/`, `bin/`, `obj/` are excluded |

Required file list (asserted by the test script and the self-test manifest):

- `flex-odbc-test-harness.exe`, `flex-odbc-mock-sidecar.exe`,
  `flex_odbc_debug.dll`, `flex_odbc_setup_debug.dll`,
  `flex_odbc_dm_proxy.dll`, `config/setup-schema.json`, `README.md`;
- `test-data/customers.csv`, `test-data/orders.csv`,
  `test-data/expected/function-baselines.json`,
  `test-data/expected/query-baselines.json`,
  `test-data/expected/parameter-baselines.json`,
  `test-data/expected/sql-normalization.json`;
- `proto/driver.proto` (and the rest of `proto/*.proto`);
- `docs/developer/sidecar-guide.md`, `docs/developer/dm-proxy.md`;
- `samples/rust-sample/README.md`, `samples/rust-sample/src/main.rs`,
  `samples/java-sample/README.md`,
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/Main.java`,
  `samples/csharp-sample/README.md`, `samples/csharp-sample/src/Program.cs`.

Forbidden entries (must be absent from the zip):

- `Cargo.toml`, any `*.toml`, `build.rs`, `pom.xml`, any `*.csproj`,
  `checkstyle.xml`, `.editorconfig`, any `*.sln`, `*.props`, `*.targets`;
- `crates/` (any path);
- `target/`, `bin/`, `obj/` (any path);
- release `flex_odbc.dll`, release `flex_odbc_setup.dll`,
  `flex_odbc_test.dll`;
- a root-level `setup-schema.json` (the schema is only at
  `config/setup-schema.json`);
- `register.ps1`, `unregister.ps1` (not bundled);
- any nested wrapper directory at the zip root.

Layout invariants:

- `proto/` and `test-data/` stay at the zip root so the harness resolves
  fixtures beside the executable and sidecar implementers can generate
  bindings from `proto/`.
- `samples/` ships source files and READMEs as reference source; project/build
  files are excluded so the bundle does not ship a compilable project or
  crates/workspace manifest.
- The bundle is language-neutral: it ships prebuilt binaries, proto files,
  fixtures, docs, and sample reference source only. No compiler or Rust
  toolchain is needed to use it.
- The no-install test path uses `FLEX_ODBC_ODBCINST_ROOT` (a registry path
  relative to HKCU) with host-launched mode (`SidecarLaunchExecutable` /
  `SidecarLaunchArgs`); it needs no MSI install or HKLM write.

## `scripts/build-dev-bundle.ps1` contract

Parameters (unchanged):

| Parameter | Type | Meaning |
|---|---|---|
| `-SkipBuild` | switch | Reuse existing build outputs; do not run cargo. |
| `-Version` | string, default `''` | Override the workspace `Cargo.toml` version. |
| `-SelfTest` | switch | Run the pure-helper self-test and exit before any build or staging. |

Version parsing (unchanged; the repository-root `Cargo.toml` is still the
version source and is **not** a bundle input):

- Read the `version` value under `[workspace.package]` in the repository-root
  `Cargo.toml`; throw when `Cargo.toml` or the value is missing.
- Validate the version as numeric `x.y.z` or `x.y.z.w`
  (`^\d+\.\d+\.\d+(\.\d+)?$`), mirroring `Assert-MsiVersion`; throw naming the
  bad value otherwise.

Output paths (unchanged):

- `target\dev-bundle\flex-odbc-<version>-dev-x64.zip`
- `target\dev-bundle\flex-odbc-<version>-dev-x64.zip.sha256`

The `.sha256` file is one ASCII line in the `build-installer.ps1` format:
`<lowercase sha256>  <filename>` (two spaces, the zip's leaf filename, not a
full path), matching `Set-Content -Encoding ascii` (trailing newline allowed).
An existing zip is removed before writing the new one.

Builds (unless `-SkipBuild`), run from the repository root. Four commands
produce the five build outputs:

1. `cargo build -p flex-odbc-test-harness` — produces
   `target\debug\flex-odbc-test-harness.exe` and
   `target\debug\flex-odbc-mock-sidecar.exe`.
2. `cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll`
   — produces `target\test-dll\debug\flex_odbc.dll`, staged as
   `flex_odbc_debug.dll`.
3. `cargo build -p flex-odbc-setup` — produces
   `target\debug\flex_odbc_setup.dll`, staged as `flex_odbc_setup_debug.dll`.
4. `cargo build --release --manifest-path tools\dm-proxy\Cargo.toml` —
   produces `tools\dm-proxy\target\release\flex_odbc_dm_proxy.dll`.

There is no release `flex-odbc` build in the bundle script (release DLLs are
built for the MSI by the installer/CI jobs, not bundled). A non-zero cargo
exit throws naming the command and exit code.

Staging:

- Stage under `target\dev-bundle\staging\`, cleared before staging, and zip
  the staged contents so entries land at the zip root with no wrapper
  directory.
- Copy the five binaries, the generated `README.md`,
  `config/setup-schema.json`, `test-data/` (recursive, whole directory),
  `proto/` (recursive), `samples/` source files and READMEs (recursive,
  filtered), `docs/developer/sidecar-guide.md`, and
  `docs/developer/dm-proxy.md` (from `tools/dm-proxy/README.md`).
- Do not copy `Cargo.toml`, `crates/`, project/build files, registration
  scripts, release DLLs, or build outputs.

Helper contracts:

- `Get-BundleRequiredEntries` lists the required entries above (five binaries,
  `config/setup-schema.json`, `README.md`, the `test-data/` files, the 10
  `proto/` entries, `docs/developer/sidecar-guide.md`,
  `docs/developer/dm-proxy.md`, and the sample source entries). It contains no
  `flex_odbc.dll`, `flex_odbc_setup.dll`, `flex_odbc_test.dll`, root
  `setup-schema.json`, `register.ps1`, or `unregister.ps1`.
- `Get-BundleForbiddenEntries` lists `Cargo.toml`, `build.rs`, `pom.xml`,
  `Sidecar.csproj`, `checkstyle.xml`, `.editorconfig`, `flex_odbc.dll`,
  `flex_odbc_setup.dll`, and `flex_odbc_test.dll`.
- `Test-BundleForbiddenPath` also rejects any leaf matching
  `*.toml`, `*.csproj`, `*.sln`, `*.props`, `*.targets`; `crates/`,
  `target/`, `bin/`, `obj/` anywhere; and the exact root-level path
  `setup-schema.json` (normalized path equal to `setup-schema.json`).
  `config/setup-schema.json`, `flex_odbc_debug.dll`, and
  `flex_odbc_setup_debug.dll` are allowed.
- `Copy-BundleSamples` copies `samples/` files that pass
  `Test-BundleForbiddenPath`, so source files and READMEs ship while project
  files and build outputs do not.
- `Assert-BundleInputs` requires `config/setup-schema.json`, `test-data/`,
  `proto/`, `samples/`, `docs/developer/sidecar-guide.md`, and
  `tools/dm-proxy/README.md`; a missing input throws naming the path. It does
  **not** require a repository-root `Cargo.toml` (version reading is separate)
  and does not require `scripts/dev-bundle/register.ps1` or `unregister.ps1`.
- `Get-MissingBuildOutputs` reports the five build outputs by path:
  `target\debug\flex-odbc-test-harness.exe`,
  `target\debug\flex-odbc-mock-sidecar.exe`,
  `target\test-dll\debug\flex_odbc.dll`,
  `target\debug\flex_odbc_setup.dll`, and
  `tools\dm-proxy\target\release\flex_odbc_dm_proxy.dll`. It does not report
  `target\release\flex_odbc.dll` or `target\release\flex_odbc_setup.dll`.
- `Copy-BundleInputs` stages those five outputs to their bundle names
  (`flex_odbc_debug.dll`, `flex_odbc_setup_debug.dll`), and copies the
  generated README, `config/setup-schema.json`, `test-data/`, `proto/`,
  filtered `samples/`, the sidecar guide, and the dm-proxy README. It copies
  no release DLL and no registration script.
- `Test-BundleManifest` checks required entries, the allowed top-level list
  (`flex-odbc-test-harness.exe`, `flex-odbc-mock-sidecar.exe`,
  `flex_odbc_debug.dll`, `flex_odbc_setup_debug.dll`,
  `flex_odbc_dm_proxy.dll`, `config`, `README.md`, `test-data`, `proto`,
  `docs`, `samples`), and rejects forbidden paths.

### Generated bundle README (`Get-BundleReadme`)

`README.md` at the zip root must contain:

- A contents list matching the zip: `flex-odbc-test-harness.exe`,
  `flex-odbc-mock-sidecar.exe`, `flex_odbc_debug.dll`,
  `flex_odbc_setup_debug.dll`, `config/setup-schema.json`,
  `flex_odbc_dm_proxy.dll`, `test-data/`, `proto/`,
  `docs/developer/sidecar-guide.md`, `docs/developer/dm-proxy.md`,
  `samples/`.
- Harness command and example:
  `flex-odbc-test-harness.exe --dll flex_odbc_debug.dll --sidecar '<command>'`
  and `flex-odbc-test-harness.exe --dll flex_odbc_debug.dll --sidecar 'flex-odbc-mock-sidecar.exe'`.
- Why the harness needs the test-trust-roots build: the release
  `flex_odbc.dll` fails on the `--dll` + `--sidecar` path with
  `test trust seam absent`.
- A DLL roles table or list:
  - `flex_odbc_debug.dll` — harness runs and direct ODBC tests with no MSI
    install;
  - `flex_odbc_setup_debug.dll` + `config/setup-schema.json` — setup/DSN
    testing;
  - `flex_odbc_dm_proxy.dll` — Driver Manager tracing;
  - release MSI `flex_odbc.dll` — not bundled.
- The no-install test path: `FLEX_ODBC_ODBCINST_ROOT` (a registry path
  relative to HKCU) and host-launched mode (`SidecarLaunchExecutable` /
  `SidecarLaunchArgs`); no MSI install or HKLM write is needed.
- Driver Manager call tracer env vars: `FLEX_ODBC_DM_PROXY_TARGET_DLL`,
  `FLEX_ODBC_DM_PROXY_LOG`, `FLEX_ODBC_DM_PROXY_SHIM_DIAG_FIELDS`, and a
  pointer to `docs/developer/dm-proxy.md`.
- Fixtures note: `test-data` beside the executable or `FLEX_ODBC_TEST_DATA`;
  the harness sets `FLEX_ODBC_SAMPLE_DATA`.
- Samples note: Java/C#/Rust reference source; building the Rust sample needs
  the flex-odbc repository; no crates or workspace manifest are in the bundle.
- Pointers to `docs/developer/sidecar-guide.md` and the flex-odbc repository
  docs (`odbc-support.md`, `conversion-matrix.md`, `grpc-deployment.md`,
  ADRs). Do not duplicate the sidecar guide.
- No compiler or Rust toolchain is needed; unsigned binaries may trigger
  SmartScreen/Defender warnings.
- Must not mention bundled `register.ps1` / `unregister.ps1`, bundled release
  `flex_odbc.dll` / `flex_odbc_setup.dll`, `flex_odbc_test.dll`, bundled
  `crates/` or a workspace manifest, or a standalone Rust-sample build
  command (`cargo build -p flex-odbc-rust-sample`).

Failure behavior:

- With `-SkipBuild`, if any of the five build outputs is missing, throw a
  clear error naming the missing path and telling the user to run without
  `-SkipBuild`.
- If a required source input is missing, throw naming the path.
- `-SelfTest` runs no cargo, creates no `target\dev-bundle\` output, and exits
  before the build/staging flow.

## Self-test matrix (`scripts/build-dev-bundle.ps1 -SelfTest`)

Pure helpers only: no cargo, no build, no network. Hermetic under a temporary
directory created with `[IO.Path]::GetTempPath()` and removed in `finally`.
Output format mirrors `build-sdk.ps1`: one `self-test <name>: pass` line per
case, `self-test: <n> passed` and exit 0 on success; `self-test <name>: fail -
<detail>` and exit 1 on failure.

| Case | Assertion |
|---|---|
| `version-parse` | Unchanged: `Get-WorkspaceVersion` reads `[workspace.package] version`; missing `Cargo.toml`, `[workspace.package]`, or `version` throws; `Assert-BundleVersion` accepts `0.1.0` and `1.2.3.4` and rejects `''`, `1.2`, `1.2.3.4.5`, `v1.2.3`, `1.2.3-beta` |
| `bundle-manifest` | the required-entry list contains `flex-odbc-test-harness.exe`, `flex-odbc-mock-sidecar.exe`, `flex_odbc_debug.dll`, `flex_odbc_setup_debug.dll`, `flex_odbc_dm_proxy.dll`, `config/setup-schema.json`, `README.md`, the `test-data/` files, the `proto/` entries, `docs/developer/sidecar-guide.md`, `docs/developer/dm-proxy.md`, and the sample source entries, and does **not** contain `flex_odbc.dll`, `flex_odbc_setup.dll`, `flex_odbc_test.dll`, root `setup-schema.json`, `register.ps1`, or `unregister.ps1`; the forbidden-entry list contains `Cargo.toml`, `build.rs`, `pom.xml`, `Sidecar.csproj`, `checkstyle.xml`, `.editorconfig`, `flex_odbc.dll`, `flex_odbc_setup.dll`, and `flex_odbc_test.dll`; the manifest check rejects a tree missing a required entry, a tree containing `Cargo.toml`, `crates/`, `samples/rust-sample/Cargo.toml`, release `flex_odbc.dll`, release `flex_odbc_setup.dll`, root `setup-schema.json`, or `flex_odbc_test.dll`, and a wrapper directory; it accepts a tree with sample source, `flex_odbc_debug.dll`, `flex_odbc_setup_debug.dll`, and `config/setup-schema.json` (and rejects `flex_odbc_test.dll`); `Assert-BundleInputs` accepts a root without `Cargo.toml` or register scripts, and rejects a root lacking `config/setup-schema.json`, `samples/`, `proto/`, `docs/developer/sidecar-guide.md`, or `tools/dm-proxy/README.md` |
| `zip-staging` | with fake files in a temp staging tree, the staging/zip helper produces a zip whose entries are at the root (no wrapper directory), use forward slashes, include the required entries (including sample source, the debug DLLs, and `config/setup-schema.json`), and exclude `Cargo.toml`, `build.rs`, `pom.xml`, `Sidecar.csproj`, `checkstyle.xml`, `.editorconfig`, `crates/`, sample project files, `target/`, release `flex_odbc.dll`, release `flex_odbc_setup.dll`, root `setup-schema.json`, and `flex_odbc_test.dll` |
| `readme-content` | the generated README contains `--dll flex_odbc_debug.dll`, `--sidecar`, `test trust seam absent`, `flex_odbc_debug.dll`, `flex_odbc_setup_debug.dll`, `config/setup-schema.json`, `flex_odbc_dm_proxy.dll`, `FLEX_ODBC_TEST_DATA`, `beside the executable`, `FLEX_ODBC_ODBCINST_ROOT`, `SidecarLaunchExecutable`, `SidecarLaunchArgs`, `FLEX_ODBC_DM_PROXY_TARGET_DLL`, `FLEX_ODBC_DM_PROXY_LOG`, `No compiler or Rust toolchain`, `samples/`, `reference source`, `no crates or workspace`, `docs/developer/sidecar-guide.md`, `odbc-support.md`, `conversion-matrix.md`, `grpc-deployment.md`, `ADR`, `release MSI`, `not bundled`, and `unsigned`; it does **not** contain `register.ps1`, `unregister.ps1`, `flex_odbc_test.dll`, `--dll "C:\Program Files\flex-odbc\flex_odbc.dll"`, or `cargo build -p flex-odbc-rust-sample` |
| `sha256-format` | Unchanged: the `.sha256` helper writes one ASCII line `<64 lowercase hex>  <leaf filename>` (two spaces), matching `Get-FileHash -Algorithm SHA256` lowercased, with the leaf name and not a full path |
| `skipbuild-inputs` | the pure missing-input helper reports each of the five missing build outputs by path (`target\debug\flex-odbc-test-harness.exe`, `target\debug\flex-odbc-mock-sidecar.exe`, `target\test-dll\debug\flex_odbc.dll`, `target\debug\flex_odbc_setup.dll`, `tools\dm-proxy\target\release\flex_odbc_dm_proxy.dll`) and reports none when all five exist; it does not report release `target\release\flex_odbc.dll` or `target\release\flex_odbc_setup.dll` when those are absent |
| `register-scripts` | Kept unchanged as a repository check: `scripts/dev-bundle/register.ps1` and `unregister.ps1` exist and contain the HKLM/HKCU ODBC registry paths, `SidecarLaunchExecutable`, `flex-odbc-dev`, `WhatIf`, and `Test-Administrator` (and `Remove-Item` in `unregister.ps1`). It does not check bundle entries |
| `selftest-residue` | Unchanged: the temporary directory is removed after the self-test |
| `no-collateral` | Unchanged: `-SelfTest` creates or modifies nothing under `target\dev-bundle\` |

Green state: the script parses cleanly, every case passes, exit 0, and the
script prints `self-test: 9 passed`.

## `scripts/test-dev-bundle.ps1` contract

Parameters (unchanged):

| Parameter | Type | Meaning |
|---|---|---|
| `-Zip` | string, default `''` | Path to the bundle zip. When omitted, select the newest `target\dev-bundle\flex-odbc-*-dev-x64.zip` by `LastWriteTime`. |
| `-RequireRun` | switch | Turn a missing zip (or missing prerequisite) into a failure; without it, print `SKIP:` and exit 0. CI uses `-RequireRun`. |
| `-SelfTest` | switch | Run the pure-output self-test and exit before resolving any zip or creating any scratch directory. |

Behavior:

- `-SelfTest` runs the self-test (section below) and exits; it needs no built
  zip, runs no cargo, and creates no scratch directory.
- Resolve the zip; if none exists, skip (or fail with `-RequireRun`).
- Unpack the zip into a scratch directory under `target\dev-bundle\`
  (`test-scratch-<guid>`), removed in `finally` even on failure.
- Assert the extracted layout with `Test-BundleManifest` (required entries
  present, forbidden entries absent, including release `flex_odbc.dll`,
  release `flex_odbc_setup.dll`, root `setup-schema.json`, `flex_odbc_test.dll`,
  `register.ps1`, `unregister.ps1`, `Cargo.toml`, `crates/`, and a wrapper
  directory).
- Do **not** run or check `register.ps1` / `unregister.ps1` (they are not in
  the bundle).
- Run the extracted `flex-odbc-test-harness.exe` with
  `--dll <extracted>\flex_odbc_debug.dll --sidecar "<extracted>\flex-odbc-mock-sidecar.exe"`.
  This is the unified run (no tier flag): lifecycle, replay, queries, and
  parameters. The `--sidecar` value is one argv element with CRT-safe quoting
  (use `scripts/harness-invocation.ps1`, e.g. `Invoke-SampleHarness -Mode dll`
  with `New-SidecarCommandLine -Path <extracted>\flex-odbc-mock-sidecar.exe`),
  so an extracted path with spaces survives.
- No cargo or Rust toolchain on the test path.
- Clear `FLEX_ODBC_TEST_DATA` (and `FLEX_ODBC_CONFORMANCE_SIDECARS`) in the
  child environment so `test-data/` resolves beside the executable
  (`exe_dir/test-data`); run with the working directory set to the extracted
  root.
- Assert exit 0 and the four SUMMARY lines with zero failures:
  `SUMMARY tier=lifecycle passed=<n> failed=0`,
  `SUMMARY tier=replay passed=<n> failed=0 pending=<n> skipped=0`,
  `SUMMARY tier=queries passed=<n> failed=0`,
  `SUMMARY tier=parameters passed=<n> failed=0`.
- Clean up the scratch directory in `finally`.

## Self-test matrix (`scripts/test-dev-bundle.ps1 -SelfTest`)

Unchanged from PR #925 (3 cases):

| Case | Assertion |
|---|---|
| `summary-assert` | `Assert-BundleSummary` accepts output containing the four SUMMARY lines (`lifecycle`, `replay`, `queries`, `parameters` with `failed=0`; replay also `pending=<n> skipped=0`) even with other harness lines around them, CRLF and LF line endings, and leading/trailing whitespace; it rejects output missing each tier line in turn and rejects a non-zero `failed=` or a wrong `skipped=`. Pure function call, no zip. |
| `missing-zip` | The missing-zip path with `-RequireRun` prints `FAIL: ...` and exits 1; without `-RequireRun` it prints `SKIP: ...` and exits 0, via a child process invoking `scripts/test-dev-bundle.ps1`, bounded wait. |
| `no-collateral` | `-SelfTest` creates or modifies nothing under `target\dev-bundle\`. |

Green state: every case passes, exit 0, and the script prints
`self-test: 3 passed`.

## CI contract

Build jobs (`.github/workflows/ci.yml`):

- `lint` (`Lint`) runs workspace and custom-action formatting and lint.
- `build_debug` (`Build (debug)`) builds the test DLL
  (`cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll`),
  the debug setup DLL, the debug harness/mock/rust-sidecar/client-simulator and
  debug perf tool (one cargo invocation), and the dm-proxy, and uploads
  `flex-odbc-debug-binaries`.
- `build_release` (`Build (release)`) runs `build-sdk.ps1 -SkipSample` for the
  release DLLs/setup DLL/schema, builds the release perf benchmark tool
  (`cargo build --release --locked -p flex-odbc-perf`), and builds the
  installer custom action once
  (`cargo build --release --locked --manifest-path installer\custom-action\Cargo.toml --target-dir target\installer-custom-action`),
  uploading `flex-odbc-release-binaries` (including
  `flex_odbc_installer_ca.dll`) and `flex-odbc-perf-release` (CI speedup step
  1: the `perf` job downloads the release tool artifact instead of restoring a
  release target cache).
- CI032: `installer_build` installs no Rust and runs no cargo; it stages
  `artifacts\flex_odbc_installer_ca.dll` and calls `build-installer.ps1` with
  `-SkipBuild -SkipCustomAction` (and `-SkipToolRestore` for the upgrade MSI).
  The `client-simulator` (`E2E tests`) job installs no Rust and runs no cargo;
  it stages the debug artifact and calls `replay-scenarios.ps1 -Parallel -SkipBuild`
  and `test-dm.ps1 -Provision -RequireRun -VerifyCleanup -ClientSimulator -SkipBuild`.
- The debug setup DLL and the Driver Manager call tracer are built only for
  `dev_bundle`; no other job consumes them.

`dev_bundle` job (`Build developer bundle`, job id `dev_bundle`):

- Needs `build_debug`; it compiles nothing itself.
- Downloads `flex-odbc-debug-binaries` and stages the debug harness/mock, test
  DLL, debug setup DLL, and dm-proxy into their target paths.
- Runs `.\scripts\build-dev-bundle.ps1 -SkipBuild`.
- Does **not** stage `artifacts\flex_odbc.dll` or `artifacts\flex_odbc_setup.dll`
  into `target\release\` for the bundle.
- Runs `.\scripts\test-dev-bundle.ps1 -RequireRun`.
- Uploads `flex-odbc-dev-bundle` with the zip and `.sha256`.

`scripts_selftest` continues to run both
`.\scripts\build-dev-bundle.ps1 -SelfTest` and
`.\scripts\test-dev-bundle.ps1 -SelfTest` through the shared runner
`scripts/run-script-selftests.ps1` command list.

## ADR 0025 decision 8 amendment

Add an `**Amendment (2026-12-23).**` note in decision 8 recording the revised
bundle layout:

- Contents: `flex-odbc-test-harness.exe`, `flex-odbc-mock-sidecar.exe`,
  `flex_odbc_debug.dll` (the test-trust-roots build, renamed from
  `flex_odbc_test.dll`), `flex_odbc_setup_debug.dll` (the debug setup build),
  `config/setup-schema.json`, `flex_odbc_dm_proxy.dll`, `README.md`,
  `test-data/`, `proto/`, `docs/developer/sidecar-guide.md`,
  `docs/developer/dm-proxy.md`, and `samples/` reference source.
- Drops from the bundle: release `flex_odbc.dll`, release
  `flex_odbc_setup.dll`, root `setup-schema.json`, `flex_odbc_test.dll`, and
  `register.ps1` / `unregister.ps1` (the repository scripts remain but are not
  bundled). No `crates/` and no bundle-root/workspace `Cargo.toml` (the
  2026-12-21 amendment is superseded on those points); no project/build files
  or build outputs.
- No-install test path: `FLEX_ODBC_ODBCINST_ROOT` (a registry path relative to
  HKCU) with host-launched mode (`SidecarLaunchExecutable` /
  `SidecarLaunchArgs`); no MSI install or HKLM write.
- The release MSI still installs `flex_odbc.dll` and `flex_odbc_setup.dll`.
  The decision to keep the developer bundle separate from the MSI is
  unchanged.

Keep the existing `Grill: not required — ...` line unchanged; create no
grill-notes file; `.\scripts\check-adr-grill.ps1 -BaselineRef origin/main`
stays green. Earlier amendments stay in place as history.

## Docs contract

- `README.md`:
  - "Testing a sidecar": update for the revised developer bundle (debug host
    `flex_odbc_debug.dll` and `flex_odbc_setup_debug.dll` for no-install ODBC
    testing with `FLEX_ODBC_ODBCINST_ROOT` + host-launched mode, samples as
    reference source, no Rust crates or workspace manifest), harness example
    `flex-odbc-test-harness.exe --dll flex_odbc_debug.dll --sidecar '<command>'`,
    and a pointer to sidecar guide §11. Remove the release-DLL/register-script
    bundle claims if added.
  - "Getting Started as an External SDK" does not describe the bundle at the
    base; no change required unless it gains bundle claims.
- `BUILD.md` (`### Developer bundle`): new contents and names
  (`flex_odbc_debug.dll`, `flex_odbc_setup_debug.dll`,
  `flex_odbc_dm_proxy.dll`, `config/setup-schema.json`, no release DLLs, no
  registration scripts, no crates/workspace), the four build commands (debug
  setup, test-trust-roots host, debug harness/mock, dm-proxy release), the
  five build outputs / `-SkipBuild`, `-SelfTest` (9 cases), the test script
  (extract, manifest, harness with `--dll flex_odbc_debug.dll`, no register
  checks, four SUMMARY lines, `-SelfTest` 3 cases), the CI `build` and
  `Developer bundle build` jobs, and the dm-proxy tracer. Drop claims that the
  bundle ships release DLLs or registration scripts.
- `docs/developer/sidecar-guide.md` §11: the bundle ships the harness, mock
  sidecar, `flex_odbc_debug.dll` (test-trust-roots), `flex_odbc_setup_debug.dll`
  + `config/setup-schema.json`, `flex_odbc_dm_proxy.dll`, `proto/`,
  `test-data/`, the guide, and Java/C#/Rust sample sources; no Rust crates or
  workspace manifest. Harness runs use the bundled debug host DLL and the
  release fails with `test trust seam absent`. Direct ODBC tests without an
  MSI install load the bundled debug host DLL and use host-launched mode
  (`SidecarLaunchExecutable` / `SidecarLaunchArgs`) with an isolated HKCU
  driver key via `FLEX_ODBC_ODBCINST_ROOT`. Note that sidecar-specific
  `SQLGetTypeInfo` rows can differ from the host's 18-row fallback (19
  columns; capability-gated by `supports_type_info`, ADR 0026), so implementers
  should capture `SQLGetTypeInfo`, `SQLDescribeCol`, `SQLColAttribute`, and
  `SQLGetData` with an ODBC-level test rather than assuming the harness's
  type-info expectations. Remove `register.ps1` / `unregister.ps1` and release
  DLL instructions and any bundled crates/workspace-manifest reference.
- `docs/developer/grpc-deployment.md`:
  - Configuration: document the no-install test path:
    `FLEX_ODBC_ODBCINST_ROOT` names a registry path relative to HKCU; the host
    resolves the driver key under it instead of
    `HKLM\SOFTWARE\ODBC\ODBCINST.INI`. Host-launched mode with
    `SidecarLaunchExecutable = java.exe`, `SidecarLaunchArgs = -jar '<jar>'`,
    `ProtocolType=protobuf`, and `SqlDialect=ansi` needs no MSI install or
    HKLM write. Describe per-driver key resolution (`DRIVER={name}` / DSN
    `Driver=`) as current behavior (ADR 0034, landed in #904); do not say it
    is pending.
  - Operations and verification and Release: update the bundle description to
    the new layout (debug host/setup DLLs, `config/setup-schema.json`,
    `flex_odbc_dm_proxy.dll`, no release DLLs, no register scripts, samples as
    reference source, no crates/workspace) and replace every
    `flex_odbc_test.dll` harness example with `flex_odbc_debug.dll`.
- `samples/rust-sample/README.md`: remove the claim that the bundle ships
  `crates/` and the workspace `Cargo.toml`; say the sample in the bundle is
  reference source and building it needs the flex-odbc repository.
- `CHANGELOG.md`: update the 0.1.1 developer-bundle bullet to the revised
  layout (debug host/setup DLLs, no release DLLs, no register scripts, no
  crates/workspace manifest).
- `tools/dm-proxy/README.md` (copied to `docs/developer/dm-proxy.md`, same
  file name and copy mapping): update its "Use" / bundle usage so it matches
  the new layout. `flex_odbc_dm_proxy.dll` is at the extracted root;
  `FLEX_ODBC_DM_PROXY_TARGET_DLL` points at the bundle's `flex_odbc_debug.dll`
  (or a locally built/installed release `flex_odbc.dll`) for no-install
  tracing; the scratch registration example uses an isolated HKCU driver root
  (`FLEX_ODBC_ODBCINST_ROOT` or an equivalent isolated key) and does not
  depend on `register.ps1` or a `flex-odbc-dev` DSN. The proxy environment
  variables and log path stay as they are.
- Bundle README, sidecar-guide §11, and the bundled `docs/developer/dm-proxy.md`
  must agree with the zip and contain no reference to bundled crates or a
  workspace manifest.

## Acceptance

From the repository root in PowerShell 7:

```powershell
.\scripts\build-dev-bundle.ps1 -SelfTest
.\scripts\test-dev-bundle.ps1 -SelfTest
.\scripts\build-dev-bundle.ps1            # builds the four commands
.\scripts\test-dev-bundle.ps1 -RequireRun
.\scripts\gate.ps1
Invoke-ScriptAnalyzer -Path scripts -Recurse -Severity Error,Warning `
  -Settings scripts/PSScriptAnalyzerSettings.psd1
```

- `.\scripts\build-dev-bundle.ps1 -SelfTest` prints `self-test: 9 passed`.
- `.\scripts\test-dev-bundle.ps1 -SelfTest` prints `self-test: 3 passed`.
- The zip root contains `flex-odbc-test-harness.exe`,
  `flex-odbc-mock-sidecar.exe`, `flex_odbc_debug.dll`,
  `flex_odbc_setup_debug.dll`, `flex_odbc_dm_proxy.dll`,
  `config/setup-schema.json`, `README.md`, `test-data/`, `proto/`,
  `samples/java-sample/`, `samples/csharp-sample/`, `samples/rust-sample/`,
  and `docs/developer/{sidecar-guide,dm-proxy}.md`; it has no `crates/`, no
  bundle-root `Cargo.toml`, no `*.toml`, no project/build files, no release
  `flex_odbc.dll` / `flex_odbc_setup.dll`, no root `setup-schema.json`, no
  `flex_odbc_test.dll`, and no `register.ps1` / `unregister.ps1`.
- From the extracted bundle,
  `flex-odbc-test-harness.exe --dll flex_odbc_debug.dll --sidecar 'flex-odbc-mock-sidecar.exe'`
  runs and exits 0.
- `.\scripts\test-dev-bundle.ps1 -RequireRun` prints `PASS:`.
- Bundle README, sidecar-guide §11, and the bundled
  `docs/developer/dm-proxy.md` agree with the zip and have no references to
  bundled crates or the workspace manifest; the dm-proxy usage targets
  `flex_odbc_debug.dll` (or a local/installed release `flex_odbc.dll`), uses
  an isolated HKCU root, and does not depend on `register.ps1` or
  `flex-odbc-dev`.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every check is a host-only
  tooling fixture (`replay: none`, `portability: host`). Behavior regression
  is frozen by the existing suites in `gate.ps1`, which must stay green.

## Conflicts / pending

- **Naming.** The intake's `dmproxy.dll` is the existing
  `flex_odbc_dm_proxy.dll` (PR #915); keep that name. Its README's current
  bundle note (release `flex_odbc.dll` target, `flex-odbc-dev` DSN) would
  contradict the new zip; `tools/dm-proxy/README.md` is updated as above.
- **Goal text predates #915.** `crates/` and the bundle-root `Cargo.toml` are
  already removed; they must stay absent. PR #915's release DLLs and
  registration scripts are removed from the bundle by this revision; the
  repository registration scripts stay untouched.
- **Registration scripts.** `scripts/dev-bundle/register.ps1` and
  `unregister.ps1` require the release DLLs, which are no longer bundled. They
  stay in the repository (out of scope) and are not bundle inputs, staged
  files, required entries, allowed top-level entries, or test-script checks.
  The no-install test path is `FLEX_ODBC_ODBCINST_ROOT` + host-launched mode.
- **Multi-driver key.** ADR 0034 per-driver key resolution (`DRIVER={name}` /
  DSN `Driver=`) landed in #904; docs describe it as current behavior.
- **Type info.** The host's fallback `SQLGetTypeInfo` has 19 columns and 18
  rows; sidecar-specific rows can differ when the sidecar advertises
  `supports_type_info` (ADR 0026). Documented in sidecar guide §11; no
  behavior change.
- **Unsigned binaries.** The bundle binaries are unsigned; SmartScreen or
  Defender may warn on first use.
- **No deferred change.** No deferred entry is known to change; no ODBC
  reference or capture conflict applies to this tooling revision.
