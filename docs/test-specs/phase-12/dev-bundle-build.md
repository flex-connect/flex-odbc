# Developer bundle build (Phase 12, tooling)

Plan task: `dev-bundle-build`, revised by `dev-bundle-crates`. Branch:
`feat/dev-bundle-crates` for the revision (the original task branch was
`feat/dev-bundle-build`). Design: ADR 0025 decision 8
(`docs/adr/0025-windows-installer.md`, lines 183-211), amended by both tasks.

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: the bundle is packaging and
distribution only. There is no SQL Server scenario, no `ScenarioDefinition`,
no `REQUIRED_SCENARIOS` change, no baseline JSON, no `PENDING_REPLAY` work,
and no new ODBC deviation entry in `docs/deferred.md`. Nothing under
`tools/sqlserver-baseline/`, `test-data/`, `sdk/`, or `proto/` changes. The
only file under `samples/` that changes is the doc
`samples/rust-sample/README.md`; no sample `Cargo.toml` or `src/` changes.
The existing tooling deferred entry
`DEF-2026-12-20-dev-bundle-test-script-no-selftest` (added in commit
4a9f860c) stays, and the `docs/deferred.md` counts update from 368/86 to
369/87 is allowed; only the quoted CI job name in `docs/deferred/open.md`
and `docs/deferred/archive/2026-12.md` changes. The `dev-bundle-crates`
revision adds no deferred entry and does not change `docs/deferred/open.md`,
`docs/deferred/archive/2026-12.md`, or `docs/deferred.md`. The tester changes
only this spec; the coder implements the script, ADR amendment, and docs
named below.

## Scope

| Area | Files |
|---|---|
| Bundle build script | `scripts/build-dev-bundle.ps1` (new; revised by `dev-bundle-crates`: generated workspace manifest, `crates/` staging, new required entries, layout helper) |
| Bundle test script | `scripts/test-dev-bundle.ps1` (new; revised by `dev-bundle-crates`: extracted Rust-sample layout assertion without cargo) |
| CI | `.github/workflows/ci.yml` (new `Developer bundle build` job, id `dev_bundle`; `build` job stages the release harness/mock into `flex-odbc-binaries`; `scripts_selftest` runs `build-dev-bundle.ps1 -SelfTest`) — **unchanged by `dev-bundle-crates`** |
| ADR amendment | `docs/adr/0025-windows-installer.md` (decision 8 amendment, `**Amendment (2026-12-20).**`; plus the `dev-bundle-crates` `**Amendment (2026-12-21).**` note; quoted CI job name `Developer bundle build`) |
| Docs | `BUILD.md` (`### Developer bundle` section; quoted CI job name `Developer bundle build`; contents list adds `Cargo.toml` and the two crates), `samples/rust-sample/README.md` (developer-bundle layout note, doc only), `docs/developer/grpc-deployment.md` (`Operations and verification`), `docs/developer/sidecar-guide.md` §11, `docs/queue-lanes.md` (`Script self-tests` list) |
| Deferred log | `docs/deferred/open.md` and `docs/deferred/archive/2026-12.md` (the existing `DEF-2026-12-20-dev-bundle-test-script-no-selftest` entry stays; only the quoted CI job name changes to `Developer bundle build`), `docs/deferred.md` (counts 369/87, from 368/86, for that entry) — **unchanged by `dev-bundle-crates`** |
| Spec | `docs/test-specs/phase-12/dev-bundle-build.md` (this file) |

Out of scope:

- No host, mock, proto, or wire change. No change to `sdk/`, `proto/`,
  `test-data/`, or any baseline JSON/CSV. No sample `Cargo.toml` or `src/`
  change; the only `samples/` edit is the `samples/rust-sample/README.md`
  doc note.
- No `REQUIRED_SCENARIOS` change, no `PENDING_REPLAY` entry, and no new ODBC
  deviation entry in `docs/deferred.md`. No new deferred entry is added by
  this task: the existing `DEF-2026-12-20-dev-bundle-test-script-no-selftest`
  entry (added in 4a9f860c) stays, and the `docs/deferred.md` counts 369/87
  (from 368/86) are allowed. Only the quoted CI job name in
  `docs/deferred/open.md` and `docs/deferred/archive/2026-12.md` changes to
  `Developer bundle build`. The `dev-bundle-crates` revision changes no
  deferred entry and no deferred count.
- `scripts/build-sdk.ps1` stays as-is (the host build + local `-Register`
  script); it is not renamed, replaced, or edited.
- No release `flex_odbc.dll`, `flex_odbc_setup.dll`, or `setup-schema.json` in
  the bundle (the MSI installs those).
- No MSI/installer change, no new dependency (no dependency is added to the
  repository; the bundle manifest preserves the existing workspace
  dependencies), no change to `scripts/build-installer.ps1` or
  `scripts/test-installer.ps1`.
- No `.github/workflows/ci.yml`, release-workflow, or release-script change
  in the `dev-bundle-crates` revision: the `dev_bundle` job already runs
  without a Rust toolchain and the spec keeps the no-cargo test path. No
  cargo build is added to `scripts/test-dev-bundle.ps1` or the CI job.
- `docs/grpc-deployment.md` and `docs/sidecar-guide.md` stay redirect stubs;
  they are not expanded.

## Bundle layout

The zip is `target\dev-bundle\flex-odbc-<version>-dev-x64.zip`. Every entry
is at the **zip root** (no wrapper directory such as
`flex-odbc-<version>-dev-x64/`), with forward-slash separators.

Required zip-root entries:

| Entry | Source | Notes |
|---|---|---|
| `flex-odbc-test-harness.exe` | `target\release\flex-odbc-test-harness.exe` | release build |
| `flex-odbc-mock-sidecar.exe` | `target\release\flex-odbc-mock-sidecar.exe` | release build |
| `flex_odbc_test.dll` | `target\test-dll\debug\flex_odbc.dll` | `--features test-trust-roots` build, renamed |
| `README.md` | generated by the build script | content below |
| `test-data/` | the whole `test-data/` directory | `customers.csv`, `orders.csv`, `expected/` (`function-baselines.json`, `query-baselines.json`, `parameter-baselines.json`, `sql-normalization.json`, and the `*.csv` views), `power-bi/` (`scenarios.json`, `direct-query/`, `import/`) |
| `samples/` | `samples/` source | Rust, C#, Java source; exclude build outputs (`target/`, `bin/`, `obj/`) |
| `proto/` | `proto/*.proto` | all 10 proto files |
| `docs/developer/sidecar-guide.md` | `docs/developer/sidecar-guide.md` | the real guide, not the redirect stub |
| `Cargo.toml` | generated by the build script from the repo-root `Cargo.toml` | bundle-root workspace manifest; not the repo-root file verbatim (contract below) |
| `crates/flex-odbc-proto/` | `crates/flex-odbc-proto/` whole crate source | `Cargo.toml`, `build.rs`, `src/`, `tests/`; exclude `target/` |
| `crates/flex-odbc-server/` | `crates/flex-odbc-server/` whole crate source | `Cargo.toml`, `src/`, `tests/`; exclude `target/` |

Only `crates/flex-odbc-proto/` and `crates/flex-odbc-server/` ship;
`crates/flex-odbc-test-support/` and every other crate are absent (bounded
size).

Required file list (asserted by the test script and the self-test manifest):

- `flex-odbc-test-harness.exe`, `flex-odbc-mock-sidecar.exe`,
  `flex_odbc_test.dll`, `README.md`;
- `Cargo.toml`;
- `crates/flex-odbc-proto/Cargo.toml`, `crates/flex-odbc-proto/build.rs`,
  `crates/flex-odbc-server/Cargo.toml`;
- `test-data/customers.csv`, `test-data/orders.csv`,
  `test-data/expected/function-baselines.json`,
  `test-data/expected/query-baselines.json`,
  `test-data/expected/parameter-baselines.json`,
  `test-data/expected/sql-normalization.json`,
  `test-data/power-bi/scenarios.json`;
- `samples/rust-sample/Cargo.toml`, `samples/rust-sample/src/main.rs`,
  `samples/rust-sample/src/lib.rs`, `samples/csharp-sample/src/Sidecar.csproj`,
  `samples/java-sample/pom.xml`;
- `proto/driver.proto` (and the rest of `proto/*.proto`);
- `docs/developer/sidecar-guide.md`.

Forbidden entries (must be absent from the zip):

- `flex_odbc.dll` (the release driver; the MSI installs it);
- `flex_odbc_setup.dll`;
- `setup-schema.json` (any path, including `config/setup-schema.json`);
- build outputs under `samples/` (`target/`, `bin/`, `obj/`);
- any `crates/` subdirectory other than `crates/flex-odbc-proto` and
  `crates/flex-odbc-server` (for example `crates/flex-odbc-test-support`), and
  any file directly under `crates/`;
- any `target/` under `crates/` (for example
  `crates/flex-odbc-proto/target/`);
- any nested wrapper directory at the zip root.

Layout invariants:

- `proto/`, `samples/`, and `test-data/` stay at the zip root so
  `samples/java-sample/pom.xml`'s `${project.basedir}/../../proto` resolves to
  `<extracted>/proto` and the Java tests' upward `test-data/customers.csv`
  lookup (`TestData.java`) resolves to `<extracted>/test-data/customers.csv`.
- `samples/rust-sample/Cargo.toml`'s `../../crates/flex-odbc-proto` and
  `../../crates/flex-odbc-server` path dependencies resolve to
  `<extracted>/crates/flex-odbc-proto` and
  `<extracted>/crates/flex-odbc-server`.
- `crates/flex-odbc-proto/build.rs`'s `../../proto` resolves to
  `<extracted>/proto`.
- The Rust sample's `../../test-data` test paths (`src/grpc.rs`,
  `src/test_support.rs`, `tests/launch_material_channel.rs`) resolve to
  `<extracted>/test-data`.
- `test-data/` is the whole directory, not a subset: the harness resolves the
  oracles and the CSV-backed samples read the source CSVs from the same
  directory.
- The Java and C# samples ship **source** and still need JDK 21 + Maven and
  .NET 10 respectively; the Rust sample needs a Rust toolchain. The bundle
  ships no built sample jars or DLLs.

### Bundle workspace `Cargo.toml` contract

The bundle ships a generated `Cargo.toml` at the zip root; it is **not** the
repository-root `Cargo.toml` verbatim. The repo-root file lists workspace
members that are not shipped (`sdk`, `test-harness`, `setup`,
`tools/client-simulator`, `tools/perf`, `sdk/abi-tests`,
`crates/flex-odbc-test-support`) and `exclude = ["fuzz"]`; copying it verbatim
would fail to load the workspace.

The bundle manifest is derived from the repository-root `Cargo.toml` so
dependency versions and workspace fields stay in sync:

- `[workspace]` has `resolver = "3"` and
  `members = ["crates/flex-odbc-proto", "crates/flex-odbc-server", "samples/rust-sample"]`;
  no repo-only members and no `exclude` key.
- `[workspace.package]`, `[workspace.lints.rust]`, `[workspace.lints.clippy]`,
  `[workspace.dependencies]`, and any `[profile.*]` sections from the root are
  preserved verbatim. The sample and both crates inherit
  `version`/`edition`/`rust-version`/`license`, the lints, and the workspace
  dependencies (`prost`, `zeroize`, `serde_json`, `tokio`, `tonic`,
  `tonic-prost`, `prost-build`, `tonic-prost-build`, `rustls`,
  `rustls-pki-types`, `thiserror`, `tempfile`, and the rest).
- The derivation is a pure helper, `Get-BundleWorkspaceManifest`, that takes
  the repository-root manifest text and returns the bundle manifest text
  (text in, text out), so `-SelfTest` covers it without cargo, the filesystem,
  or the network.
- The standalone Rust sample build needs a Rust toolchain and fetches its
  crates from crates.io: there is no vendored registry and no `Cargo.lock`
  requirement. The crates' non-workspace dependencies (`socket2`, `rand`,
  `rcgen`, `rsa`, `protoc-bin-vendored`, `prost-types`) resolve from
  crates.io.

## `scripts/build-dev-bundle.ps1` contract

Parameters:

| Parameter | Type | Meaning |
|---|---|---|
| `-SkipBuild` | switch | Reuse existing `target\release\flex-odbc-test-harness.exe`, `target\release\flex-odbc-mock-sidecar.exe`, and `target\test-dll\debug\flex_odbc.dll`; do not run cargo. |
| `-Version` | string, default `''` | Override the workspace `Cargo.toml` version. |
| `-SelfTest` | switch | Run the pure-helper self-test and exit before any build or staging. |

Version parsing:

- Mirror `Get-WorkspaceVersion` in `scripts/build-installer.ps1`: read the
  `version` value under `[workspace.package]` in the repository-root
  `Cargo.toml`; throw when `Cargo.toml` or the value is missing.
- Validate the version as numeric `x.y.z` or `x.y.z.w`
  (`^\d+\.\d+\.\d+(\.\d+)?$`), mirroring `Assert-MsiVersion`; throw naming the
  bad value otherwise.

Output paths:

- `target\dev-bundle\flex-odbc-<version>-dev-x64.zip`
- `target\dev-bundle\flex-odbc-<version>-dev-x64.zip.sha256`

The `.sha256` file is one ASCII line in the `build-installer.ps1` format:
`<lowercase sha256>  <filename>` (two spaces, the zip's leaf filename, not a
full path), matching `Set-Content -Encoding ascii` (trailing newline allowed).
An existing zip is removed before writing the new one.

Builds (unless `-SkipBuild`), run from the repository root:

1. `cargo build --release -p flex-odbc-test-harness` — produces
   `target\release\flex-odbc-test-harness.exe` and
   `target\release\flex-odbc-mock-sidecar.exe`.
2. `cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll`
   — produces `target\test-dll\debug\flex_odbc.dll`, staged as
   `flex_odbc_test.dll`.

A non-zero cargo exit throws naming the command and exit code.

Staging:

- Stage under `target\dev-bundle\` (for example `target\dev-bundle\staging\`),
  cleared before staging, and zip the staged contents so entries land at the
  zip root with no wrapper directory.
- Copy the three binaries, the generated `README.md`, `test-data/` (recursive,
  whole directory), `samples/` (recursive, excluding `target/`, `bin/`,
  `obj/`), `proto/` (recursive), and `docs/developer/sidecar-guide.md`.
- Write the generated bundle-root `Cargo.toml` from
  `Get-BundleWorkspaceManifest` applied to the repository-root `Cargo.toml`.
- Copy `crates/flex-odbc-proto/` and `crates/flex-odbc-server/` whole source
  (including `Cargo.toml`, `crates/flex-odbc-proto/build.rs`, `src/`,
  `tests/`), excluding any `target/` directory. Do not copy
  `crates/flex-odbc-test-support/` or any other crate.
- Do not copy `flex_odbc.dll`, `flex_odbc_setup.dll`, or `setup-schema.json`.

Helper contracts:

- `Get-BundleWorkspaceManifest` (pure: root manifest text in, bundle manifest
  text out) implements the workspace manifest contract above.
- `Test-RustSampleLayout` (pure filesystem check over an extracted root)
  returns the layout problems (empty when complete): the root `Cargo.toml` is
  a workspace whose `members` include `crates/flex-odbc-proto`,
  `crates/flex-odbc-server`, and `samples/rust-sample`; every
  `path = "..."` dependency in `samples/rust-sample/Cargo.toml` and
  `crates/flex-odbc-server/Cargo.toml` resolves inside the root to a directory
  containing `Cargo.toml`; the `crates/flex-odbc-proto/build.rs` `../../proto`
  target exists (`<root>/proto` with `driver.proto`); and `<root>/test-data`
  exists for the sample's `../../test-data` test paths. It does not invoke
  cargo.
- `Assert-BundleInputs` requires `Cargo.toml`, `test-data/`, `samples/`,
  `proto/`, `docs/developer/sidecar-guide.md`, `crates/`,
  `crates/flex-odbc-proto/Cargo.toml`, and
  `crates/flex-odbc-server/Cargo.toml`; a missing input throws naming the
  path.
- `Get-BundleRequiredEntries` adds `Cargo.toml`,
  `crates/flex-odbc-proto/Cargo.toml`, `crates/flex-odbc-proto/build.rs`,
  `crates/flex-odbc-server/Cargo.toml`, `samples/rust-sample/src/main.rs`, and
  `samples/rust-sample/src/lib.rs` to the existing list.
- `Test-BundleManifest`'s allowed top-level entries add `Cargo.toml` and
  `crates`; it rejects any `crates/` subdirectory other than
  `crates/flex-odbc-proto` and `crates/flex-odbc-server` (and any file
  directly under `crates/`) and any `target/` under `crates/`.
  `Test-BundleForbiddenPath`/`New-BundleZip` exclude the same paths, and the
  zip check rejects them if present.

README content (`README.md` at the zip root):

- The example command:
  `flex-odbc-test-harness.exe --dll flex_odbc_test.dll --sidecar "<command>"`
  (run from the extracted directory; a concrete mock example such as
  `--sidecar "flex-odbc-mock-sidecar.exe"` is welcome).
- Why `flex_odbc_test.dll`: the release `flex_odbc.dll` installed by the MSI
  fails on the `--dll` + `--sidecar` path with `test trust seam absent`; the
  harness injects the minted CA through the `test-trust-roots` seam, which the
  release DLL does not export. The MSI-installed release driver is for `--dm`
  runs (Driver Manager against a registered driver and DSN).
- Fixture resolution: `test-data/` resolves beside the executable (or via
  `FLEX_ODBC_TEST_DATA`); the harness sets `FLEX_ODBC_SAMPLE_DATA` for every
  sidecar it starts.
- Toolchain note: the harness and mock sidecar are prebuilt (no Rust toolchain
  needed); the Java and C# samples ship source and still need JDK 21 + Maven
  and .NET 10; the Rust sample needs a Rust toolchain.
- Crates/workspace note: the bundle root carries a workspace `Cargo.toml` and
  `crates/flex-odbc-proto/` + `crates/flex-odbc-server/` so the Rust sample
  builds standalone from the extracted root.
- Rust-sample build instruction: from the extracted root,
  `cargo build -p flex-odbc-rust-sample` produces
  `target\debug\rust-sidecar.exe` (needs a Rust toolchain and fetches crates
  from crates.io).
- Every existing README needle stays (`--dll flex_odbc_test.dll`, `--sidecar`,
  the `--dm` note, `test trust seam absent`, `FLEX_ODBC_TEST_DATA` / beside the
  executable, `JDK 21`, `Maven`, `.NET 10`, and no installed-release-DLL
  example).

Failure behavior:

- With `-SkipBuild`, if any of the three build outputs is missing, throw a
  clear error naming the missing path and telling the user to run without
  `-SkipBuild` (mirroring `build-installer.ps1`).
- If a required source input is missing (`Cargo.toml`, `test-data/`,
  `samples/`, `proto/`, `docs/developer/sidecar-guide.md`, `crates/`,
  `crates/flex-odbc-proto/Cargo.toml`, `crates/flex-odbc-server/Cargo.toml`),
  throw naming the path.
- `-SelfTest` runs no cargo, creates no `target\dev-bundle\` output, and exits
  before the build/staging flow.

## Self-test matrix (`scripts/build-dev-bundle.ps1 -SelfTest`)

Pure helpers only: no cargo, no build, no network. Hermetic under a temporary
directory created with `[IO.Path]::GetTempPath()` and removed in `finally`
(mirroring `build-sdk.ps1`). Output format mirrors `build-sdk.ps1`: one
`self-test <name>: pass` line per case, `self-test: <n> passed` and exit 0 on
success; `self-test <name>: fail - <detail>` and exit 1 on failure.

| Case | Assertion |
|---|---|
| `version-parse` | `Get-WorkspaceVersion` reads `[workspace.package] version` from a temp `Cargo.toml`; a missing `Cargo.toml`, missing `[workspace.package]`, or missing `version` throws; `Assert-BundleVersion` accepts `0.1.0` and `1.2.3.4` and rejects `''`, `1.2`, `1.2.3.4.5`, `v1.2.3`, `1.2.3-beta` |
| `bundle-manifest` | the required-entry list contains the three binaries, `README.md`, `Cargo.toml`, the `crates/` entries (`crates/flex-odbc-proto/Cargo.toml`, `crates/flex-odbc-proto/build.rs`, `crates/flex-odbc-server/Cargo.toml`), the `test-data/` files, the `samples/` entries (including `samples/rust-sample/src/main.rs` and `lib.rs`), the `proto/` entries, and `docs/developer/sidecar-guide.md`; the forbidden-entry list contains `flex_odbc.dll`, `flex_odbc_setup.dll`, and `setup-schema.json`; the manifest check rejects a staged tree missing a required entry and one containing a forbidden entry, rejects a `crates/` subdirectory other than the two shipped crates (for example `crates/flex-odbc-test-support`), and rejects a `target/` under `crates/`; `Assert-BundleInputs` rejects a root lacking `crates/` or either crate manifest |
| `zip-staging` | with fake files in a temp staging tree, the staging/zip helper produces a zip whose entries are at the root (no `flex-odbc-<version>-dev-x64/` wrapper), use forward slashes, include the required entries (including `Cargo.toml` and the `crates/` entries), and exclude the forbidden entries (including `crates/flex-odbc-test-support/`, another `crates/` subdirectory, and `crates/flex-odbc-proto/target/`) |
| `readme-content` | the generated README contains `--dll flex_odbc_test.dll`, `--sidecar`, the `--dm` note, `test trust seam absent`, the fixture-resolution note (`FLEX_ODBC_TEST_DATA` / beside the executable), the toolchain note (JDK 21, Maven, .NET 10), the crates/workspace note (`Cargo.toml`, `crates/flex-odbc-proto`, `crates/flex-odbc-server`), and the Rust-sample build instruction (`cargo build -p flex-odbc-rust-sample`, `target\debug\rust-sidecar.exe`); it does not show `--dll "C:\Program Files\flex-odbc\flex_odbc.dll"` as the example |
| `sha256-format` | the `.sha256` helper writes one ASCII line `<64 lowercase hex>  <leaf filename>` (two spaces), matching `Get-FileHash -Algorithm SHA256` lowercased, with the leaf name and not a full path |
| `skipbuild-inputs` | the pure missing-input helper reports each missing build output by path and reports none when all three exist |
| `workspace-manifest` | `Get-BundleWorkspaceManifest` given a synthetic root manifest text returns a manifest whose `[workspace]` has `resolver = "3"` and `members = ["crates/flex-odbc-proto", "crates/flex-odbc-server", "samples/rust-sample"]`, with no repo-only member (`sdk`, `setup`, `test-harness`, `tools/client-simulator`, `tools/perf`, `sdk/abi-tests`, `crates/flex-odbc-test-support`) and no `exclude`, while preserving the root's `[workspace.package]` (`version`, `edition`, `rust-version`, `license`), `[workspace.lints.rust]`, `[workspace.lints.clippy]`, `[workspace.dependencies]` (including `prost`, `zeroize`, `serde_json`, `tokio`), and `[profile.release]`; pure text in/out, no cargo or network |
| `rust-sample-layout` | the pure layout helper `Test-RustSampleLayout` passes on a complete temp extracted layout (root workspace `Cargo.toml` with the three members, `crates/flex-odbc-proto/Cargo.toml` and `build.rs`, `crates/flex-odbc-server/Cargo.toml`, `proto/driver.proto`, `test-data/`, and `samples/rust-sample/Cargo.toml` with its `../../crates/flex-odbc-proto` and `../../crates/flex-odbc-server` path dependencies) and fails when a crate path dependency target is missing, when the root `Cargo.toml` is missing, when a workspace member (`crates/flex-odbc-proto`, `crates/flex-odbc-server`, or `samples/rust-sample`) is omitted, or when the `build.rs` `../../proto` target is missing; no cargo |
| `selftest-residue` | the temporary directory is removed after the self-test |
| `no-collateral` | `-SelfTest` creates or modifies nothing under `target\dev-bundle\` |

Red state (fixture commit): the script exists from the prior implementation
but has no `Get-BundleWorkspaceManifest` or `Test-RustSampleLayout` helper and
no `crates/`/`Cargo.toml` manifest entries or README needles, so
`.\scripts\build-dev-bundle.ps1 -SelfTest` fails (`bundle-manifest`,
`zip-staging`, `readme-content`, `workspace-manifest`, and
`rust-sample-layout` fail). Green state (after implementation): the script
parses cleanly, every case passes, exit 0, and the script prints
`self-test: 10 passed`.

## `scripts/test-dev-bundle.ps1` contract

Parameters:

| Parameter | Type | Meaning |
|---|---|---|
| `-Zip` | string, default `''` | Path to the bundle zip. When omitted, select the newest `target\dev-bundle\flex-odbc-*-dev-x64.zip` by `LastWriteTime`. |
| `-RequireRun` | switch | Turn a missing zip (or missing prerequisite) into a failure; without it, print `SKIP:` and exit 0. CI uses `-RequireRun`. |

Behavior:

- Resolve the zip; if none exists, skip (or fail with `-RequireRun`).
- Unpack the zip into a scratch directory under `target\dev-bundle\`
  (`test-scratch-<guid>`), removed in `finally` even on failure.
- Assert the extracted layout: the required entries are present and the
  forbidden entries are absent (same manifest as the build script, including
  the `crates/` rules), and the extracted root directly contains
  `flex-odbc-test-harness.exe` (no wrapper directory).
- After the manifest check, assert the extracted Rust sample layout without
  invoking cargo, using `Test-RustSampleLayout` (dot-sourced from
  `scripts/build-dev-bundle.ps1`):
  - the root `Cargo.toml` is a workspace whose members include
    `crates/flex-odbc-proto`, `crates/flex-odbc-server`, and
    `samples/rust-sample` (and `resolver = "3"`);
  - every `path = "..."` dependency in `samples/rust-sample/Cargo.toml` and
    `crates/flex-odbc-server/Cargo.toml` resolves inside the extracted root to
    a directory containing `Cargo.toml`;
  - the `crates/flex-odbc-proto/build.rs` `../../proto` target exists
    (`<extracted>/proto` with `driver.proto`);
  - `<extracted>/test-data` exists for the sample's `../../test-data` test
    paths.
  A layout failure throws with the helper's problems, which the existing catch
  reports as `FAIL: <message>`.
- Run the extracted `flex-odbc-test-harness.exe` with
  `--dll <extracted>\flex_odbc_test.dll --sidecar "<extracted>\flex-odbc-mock-sidecar.exe"`.
  This is the unified run (no tier flag): lifecycle, replay, queries, and
  parameters. The `--sidecar` value is one argv element with CRT-safe quoting
  (use `scripts/harness-invocation.ps1`, e.g. `Invoke-SampleHarness -Mode dll`
  with `New-SidecarCommandLine -Path <extracted>\flex-odbc-mock-sidecar.exe`),
  so an extracted path with spaces survives.
- No cargo or Rust toolchain on the test path: the script runs only the
  extracted binaries, reads the extracted manifests as text/files for the
  layout assertion, and does not invoke `cargo`. Do not add a cargo build to
  this script or to the `Developer bundle build` CI job.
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

The task goal's "installed driver" wording is resolved here: the bundle ships
`flex_odbc_test.dll` and the README points `--dll` at it; the MSI-installed
release driver is for `--dm` runs. The bundled test DLL is the pinned `--dll`
target (see Conflicts).

## CI contract

Unchanged by the `dev-bundle-crates` revision: `.github/workflows/ci.yml` is
not edited. The `dev_bundle` job already has no Rust toolchain install and no
Cargo cache, and it runs `build-dev-bundle.ps1 -SkipBuild` and
`test-dev-bundle.ps1 -RequireRun`; the revised test script asserts the Rust
sample layout without invoking cargo, so the job stays toolchain-free.

`build` job (`.github/workflows/ci.yml`):

- Add a step `cargo build --release -p flex-odbc-test-harness` (produces
  `target\release\flex-odbc-test-harness.exe` and
  `target\release\flex-odbc-mock-sidecar.exe`).
- In the `Stage binaries` step, stage those two release binaries into the
  `flex-odbc-binaries` artifact under a distinct `release\` subdirectory:
  `artifacts\release\flex-odbc-test-harness.exe` and
  `artifacts\release\flex-odbc-mock-sidecar.exe`. The existing debug
  harness/mock stay at `artifacts\flex-odbc-test-harness.exe` and
  `artifacts\flex-odbc-mock-sidecar.exe`, and the test DLL stays at
  `artifacts\flex_odbc_test.dll`. The step throws naming a missing path if
  either release binary is absent.

New `dev_bundle` job:

- Name: `Developer bundle build` (job id `dev_bundle`).
- `needs: [changes, build]`.
- Guard, matching the other non-docs-only jobs:
  `if: ${{ !cancelled() && github.event_name != 'schedule' && needs.changes.outputs.docs_only != 'true' }}`.
- `runs-on: windows-latest`, bounded `timeout-minutes`.
- No Rust toolchain install and no Cargo cache step: the job reuses the
  artifacts built by `build`.
- Steps:
  1. checkout;
  2. download artifact `flex-odbc-binaries` into `artifacts`;
  3. stage the downloaded binaries:
     `artifacts\release\flex-odbc-test-harness.exe` →
     `target\release\flex-odbc-test-harness.exe`,
     `artifacts\release\flex-odbc-mock-sidecar.exe` →
     `target\release\flex-odbc-mock-sidecar.exe`, and
     `artifacts\flex_odbc_test.dll` →
     `target\test-dll\debug\flex_odbc.dll` (creating the target directories);
  4. run `.\scripts\build-dev-bundle.ps1 -SkipBuild`;
  5. run `.\scripts\test-dev-bundle.ps1 -RequireRun`;
  6. upload artifact `flex-odbc-dev-bundle` with
     `path: target/dev-bundle/flex-odbc-*-dev-x64.zip` and
     `target/dev-bundle/flex-odbc-*-dev-x64.zip.sha256`, and
     `if-no-files-found: error`.

`flex-odbc-binaries` is the CI-internal artifact from the `build` job consumed
by `installer_build`/`installer_test` and now also by `dev_bundle`: it carries
the debug harness/mock (`artifacts\flex-odbc-test-harness.exe`,
`artifacts\flex-odbc-mock-sidecar.exe`), the release driver/setup
(`artifacts\flex_odbc.dll`, `artifacts\flex_odbc_setup.dll`,
`artifacts\config\setup-schema.json`), the test DLL
(`artifacts\flex_odbc_test.dll`), and the release harness/mock
(`artifacts\release\flex-odbc-test-harness.exe`,
`artifacts\release\flex-odbc-mock-sidecar.exe`). The `Developer bundle build`
job does not rebuild the harness, mock sidecar, or test DLL; it uploads the
user-facing zip.

`scripts_selftest` should run `.\scripts\build-dev-bundle.ps1 -SelfTest`:
`scripts/*` changes trigger that job, and the new script has a `-SelfTest`.
Add it to the self-test list in the `scripts_selftest` job and to the
`Script self-tests` list in `docs/queue-lanes.md`. `test-dev-bundle.ps1` has
no `-SelfTest` (it needs a built zip); it is exercised by the `Developer
bundle build` job and the acceptance commands.

`scripts/build-dev-bundle.ps1` must parse cleanly under the PowerShell parser
(no parse errors) and its `-SelfTest` must pass; the prior push failed both
`Script self-tests` and the dev bundle job because of a parse error in the
script. The `dev-bundle-crates` revision keeps the parser clean and extends the
self-test to 10 cases, so `-SelfTest` exits 0 with `self-test: 10 passed`.

## ADR 0025 decision 8 amendment

Amend `docs/adr/0025-windows-installer.md` decision 8 in place (an amendment
that does not change the decision; record it as an `**Amendment (2026-12-20).**`
note in decision 8, matching the style of ADR 0007/0003):

- Replace the README example
  `flex-odbc-test-harness.exe --dll "C:\Program Files\flex-odbc\flex_odbc.dll" --sidecar "<command>"`
  with `flex-odbc-test-harness.exe --dll flex_odbc_test.dll --sidecar "<command>"`.
- Explain that the release `flex_odbc.dll` fails on the `--dll` + `--sidecar`
  path with `test trust seam absent` (the harness injects the minted CA
  through the `test-trust-roots` seam, which the release DLL does not export),
  so the bundle ships `flex_odbc_test.dll` and the README points `--dll` at
  it.
- Update the contents list: `flex-odbc-mock-sidecar.exe` (not
  `mock_sidecar.exe`), `flex_odbc_test.dll`, `docs/developer/sidecar-guide.md`
  (not `docs/sidecar-guide.md`), `test-data/` (the whole directory),
  `samples/` source, `proto/`, and the README.
- Note that the MSI-installed release driver is for `--dm` runs.
- Update the quoted CI job name from `Developer bundle` to `Developer bundle
  build` (job id `dev_bundle`); keep `Installer build` unchanged.
- Keep the header `Grill: not required — <reason>` line unchanged (the reason
  still holds: packaging and distribution only; no wire, ABI, or
  security-model change). No grill-notes file is created. The ADR must stay
  green under `.\scripts\check-adr-grill.ps1 -BaselineRef origin/main`.

`dev-bundle-crates` amendment (2026-12-21): add a new
`**Amendment (2026-12-21).**` note in decision 8 recording that the bundle
also ships the bundle-root workspace `Cargo.toml` (generated from the root
manifest with only the shipped members) and the two crates
`crates/flex-odbc-proto/` and `crates/flex-odbc-server/` so the Rust sample
builds standalone from the extracted root. The decision is unchanged, the
header `Grill: not required — <reason>` line stays unchanged, no grill-notes
file is created, and `.\scripts\check-adr-grill.ps1 -BaselineRef origin/main`
stays green.

## Docs

- `BUILD.md`: add a `### Developer bundle` section (after `### Windows
  installer`): build command `.\scripts\build-dev-bundle.ps1` →
  `target\dev-bundle\flex-odbc-<version>-dev-x64.zip` and `.sha256`;
  `-SkipBuild` and `-Version`; contents and zip-root layout — the contents
  list adds the generated root `Cargo.toml` and the two crates
  `crates/flex-odbc-proto/` and `crates/flex-odbc-server/`, and notes that
  `cargo build -p flex-odbc-rust-sample` builds `target\debug\rust-sidecar.exe`
  from the extracted root; the README
  example `flex-odbc-test-harness.exe --dll flex_odbc_test.dll --sidecar "<command>"`;
  why `flex_odbc_test.dll` (release DLL fails with `test trust seam absent`;
  MSI-installed release driver is for `--dm` runs); the test script
  `.\scripts\test-dev-bundle.ps1` (includes the cargo-free Rust-sample layout
  assertion); the CI job `Developer bundle build` and artifact
  `flex-odbc-dev-bundle`; the Java/C# toolchains.
- `samples/rust-sample/README.md`: add a note in the Build section that in
  the developer bundle the `crates/` directory and the workspace `Cargo.toml`
  sit at the extracted root, so `cargo build -p flex-odbc-rust-sample` works
  from the extracted root. Doc-only change; no `Cargo.toml` or `src/` edit.
- The generated bundle `README.md` lives in `scripts/build-dev-bundle.ps1`
  (`Get-BundleReadme`): add the crates/workspace note and the Rust-sample
  build-from-extracted-root instruction while keeping every existing needle
  (see the build script contract).
- Update the quoted CI job name from `Developer bundle` to `Developer bundle
  build` wherever it appears (`BUILD.md`, `docs/adr/0025-windows-installer.md`,
  `docs/deferred/open.md`, `docs/deferred/archive/2026-12.md`,
  `docs/queue-lanes.md`, `docs/developer/grpc-deployment.md`,
  `docs/developer/sidecar-guide.md` as applicable); keep `Installer build`
  unchanged.
- Deferred log: the existing `DEF-2026-12-20-dev-bundle-test-script-no-selftest`
  entry in `docs/deferred/open.md` and `docs/deferred/archive/2026-12.md`
  stays (it records that `scripts/test-dev-bundle.ps1` has no self-test for
  its summary and missing-zip failure paths); only its quoted CI job name
  changes to `Developer bundle build`. `docs/deferred.md` keeps the 369/87
  counts from 4a9f860c; no new deferred entry is added. The `dev-bundle-crates`
  revision leaves the deferred log and counts unchanged.
- `docs/developer/grpc-deployment.md` (`Operations and verification`): add the
  developer bundle path — download/extract the zip, run the harness with
  `--dll flex_odbc_test.dll --sidecar "<command>"`, fixtures resolve beside
  the executable, and the MSI-installed release driver is for `--dm` runs.
- `docs/developer/sidecar-guide.md` §11 (`Testing a sidecar`): mention the
  developer bundle as the no-Rust-toolchain path, the README example, the
  bundled `flex_odbc_test.dll`, and `test-data/` beside the executable.
- `docs/grpc-deployment.md` is a redirect stub to
  `docs/developer/grpc-deployment.md`; it is not expanded. `docs/sidecar-guide.md`
  is a redirect stub to `docs/developer/sidecar-guide.md`; it is not expanded
  and is not shipped in the bundle.
- `docs/queue-lanes.md` (`Script self-tests`): add
  `scripts/build-dev-bundle.ps1 -SelfTest` to the list.
- `.\scripts\check-agent-docs.ps1` must stay green (quoted CI job names and
  script flags in agent-facing docs must exist).

## Acceptance

From the repository root in PowerShell 7:

```powershell
.\scripts\build-dev-bundle.ps1 -SelfTest
.\scripts\build-dev-bundle.ps1 -SkipBuild   # or .\scripts\build-dev-bundle.ps1
.\scripts\test-dev-bundle.ps1 -RequireRun
.\scripts\gate.ps1
Invoke-ScriptAnalyzer -Path scripts -Recurse -Severity Error,Warning `
  -Settings scripts/PSScriptAnalyzerSettings.psd1
```

Local standalone check (not part of the CI job or `test-dev-bundle.ps1`;
needs a Rust toolchain and crates.io access):

```powershell
Expand-Archive -LiteralPath target\dev-bundle\flex-odbc-<version>-dev-x64.zip `
  -DestinationPath <scratch>
Push-Location <scratch>
cargo build -p flex-odbc-rust-sample
# -> <scratch>\target\debug\rust-sidecar.exe
Pop-Location
```

`.\scripts\build-dev-bundle.ps1` must parse cleanly (no PowerShell parser
errors) and `-SelfTest` must pass with `self-test: 10 passed`; without
`-SkipBuild` it builds the release harness and test DLL, stages, and writes
the zip and `.sha256`; the zip root contains the generated `Cargo.toml`, the
two shipped crates, and no other crate or `crates/**/target/`.
`.\scripts\test-dev-bundle.ps1` defaults to the newest zip under
`target\dev-bundle\`, asserts the extracted layout (including
`Test-RustSampleLayout`) without invoking cargo, and runs the harness. The
`Developer bundle build` CI job downloads `flex-odbc-binaries` from the
`build` job, stages the release harness/mock into `target\release\` and the
test DLL into `target\test-dll\debug\flex_odbc.dll`, and runs
`build-dev-bundle.ps1 -SkipBuild` and `test-dev-bundle.ps1 -RequireRun`
without installing Rust or restoring the Cargo cache; the `build` job stages
the release harness/mock into `artifacts\release\`. The change touches
`scripts/*`, so `gate.ps1` runs the full gate (not the docs-only skip),
including `check-adr-grill.ps1` and `check-agent-docs.ps1`. PSScriptAnalyzer
(`Invoke-ScriptAnalyzer -Path scripts -Recurse -Severity Error,Warning
-Settings scripts/PSScriptAnalyzerSettings.psd1`) must report no findings.

Red state before implementation: the new helpers are absent and the manifest,
self-test, and layout checks fail (`bundle-manifest`, `zip-staging`,
`readme-content`, `workspace-manifest`, and `rust-sample-layout` fail; the
extracted bundle has no root `Cargo.toml` or `crates/`, so
`test-dev-bundle.ps1 -RequireRun` fails its layout check). Green state after
implementation: all acceptance commands pass, `-SelfTest` prints
`self-test: 10 passed`, `test-dev-bundle.ps1 -RequireRun` prints `PASS:`, and
the local `cargo build -p flex-odbc-rust-sample` from the extracted root
produces `target\debug\rust-sidecar.exe`.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every check is a host-only
  tooling fixture (`replay: none`, `portability: host`). The self-test runs
  green after implementation; the bundle test runs green against the built
  zip and asserts the extracted Rust sample layout without cargo. No SQL
  Server capture, no baseline JSON, and no new ODBC deviation entry in
  `docs/deferred.md` (the existing tooling deferred entry and its 369/87 count
  update are not an ODBC deviation).
- Behavior regression is frozen by the existing suites in `gate.ps1`, which
  must stay green.

Per-check outcome:

| Check | Classification | Fixture commit (red) | After implementation |
|---|---|---|---|
| `build-dev-bundle.ps1 -SelfTest` (10 cases) | host-only tooling | red: new required entries, `crates/` manifest/zip checks, README needles, and the two new helper cases fail | **green** |
| `build-dev-bundle.ps1 -SelfTest` `workspace-manifest` | host-only tooling | red: `Get-BundleWorkspaceManifest` absent / manifest not derived | **green** |
| `build-dev-bundle.ps1 -SelfTest` `rust-sample-layout` | host-only tooling | red: `Test-RustSampleLayout` absent / layout incomplete | **green** |
| `build-dev-bundle.ps1` (build + zip + `.sha256`) | host-only tooling | red: zip lacks root `Cargo.toml` and `crates/` | **green** |
| `test-dev-bundle.ps1` (extract + layout + unified harness run) | host-only tooling | red: extracted layout check fails (no `Cargo.toml`/`crates/`) | **green** |
| standalone `cargo build -p flex-odbc-rust-sample` from extracted root | host-only tooling | red: extracted bundle has no workspace manifest or crates | **green** (local acceptance check only) |
| `Developer bundle build` CI job (artifact reuse, no Rust/cache) | host-only tooling | unchanged: job already installs no Rust toolchain and runs no cargo | **green** |

## Conflicts / pending

- **"Installed driver" wording.** The task goal says the test script runs the
  harness "against the installed driver with fixtures beside the exe", but the
  bundle ships `flex_odbc_test.dll` and the README points `--dll` at it; the
  MSI-installed release driver is for `--dm` runs. Pinned: the bundled
  `flex_odbc_test.dll` is the `--dll` target; the test script does not install
  or require the MSI.
- **Redirect stubs.** `docs/grpc-deployment.md` and `docs/sidecar-guide.md`
  are redirect stubs; the real updates go in `docs/developer/grpc-deployment.md`
  and `docs/developer/sidecar-guide.md` §11. The stubs are not expanded, and
  the bundle ships `docs/developer/sidecar-guide.md`, not the stub.
- **ADR amendment and grill line.** Decision 8 is amended in place (an
  amendment that does not change the decision); the amendment is recorded as
  an `**Amendment (2026-12-20).**` note in decision 8. The header
  `Grill: not required — <reason>` line stays unchanged and no grill-notes
  file is created; `check-adr-grill.ps1` must stay green.
- **CI job name and artifact reuse.** A new job `Developer bundle build` (id
  `dev_bundle`) is pinned rather than a step in `installer_build`, so the
  bundle builds independently of the MSI and uploads its own
  `flex-odbc-dev-bundle` artifact. It `needs: [changes, build]` and reuses the
  `flex-odbc-binaries` artifact: the `build` job builds the release harness
  and mock sidecar and stages them at
  `artifacts\release\flex-odbc-test-harness.exe` and
  `artifacts\release\flex-odbc-mock-sidecar.exe` alongside the existing
  `artifacts\flex_odbc_test.dll`; `dev_bundle` downloads the artifact, stages
  the release harness/mock into `target\release\` and the test DLL into
  `target\test-dll\debug\flex_odbc.dll`, and runs `build-dev-bundle.ps1
  -SkipBuild` with no Rust toolchain install and no Cargo cache. The job name
  is quoted in docs and validated by `check-agent-docs.ps1`; `Installer build`
  is unchanged.
- **Self-test scope.** `build-dev-bundle.ps1 -SelfTest` covers pure helpers
  only (no cargo/build/network): the 8 existing cases plus
  `workspace-manifest` (`Get-BundleWorkspaceManifest`, text in/out) and
  `rust-sample-layout` (`Test-RustSampleLayout`, temp-directory filesystem
  check), for 10 cases. The full build/zip/test path is exercised by the
  `Developer bundle build` CI job and the acceptance commands.
  `test-dev-bundle.ps1` has no `-SelfTest` because it needs a built zip; that
  gap is recorded in `DEF-2026-12-20-dev-bundle-test-script-no-selftest`.
  `build-dev-bundle.ps1` must parse cleanly and `-SelfTest` must pass with
  `self-test: 10 passed`.
- **Deferred entry and counts.** The existing
  `DEF-2026-12-20-dev-bundle-test-script-no-selftest` entry (added in
  4a9f860c, per the operator's note that finding 3 was deferred to
  `docs/deferred/open.md`) stays; the `docs/deferred.md` counts 369/87 (from
  368/86) are allowed. The spec does not require removing the entry or
  reverting the counts. Only the quoted CI job name in
  `docs/deferred/open.md` and `docs/deferred/archive/2026-12.md` changes to
  `Developer bundle build`.
- **Java/C# toolchains.** The samples ship source and still need JDK 21 +
  Maven and .NET 10; the Rust sample needs a Rust toolchain. The bundle ships
  no built sample jars or DLLs.
- **Test DLL build profile.** `flex_odbc_test.dll` is the debug
  `target\test-dll\debug\flex_odbc.dll` from the `test-trust-roots` build
  (matching the CI `build` job), staged under the `flex_odbc_test.dll` name;
  the harness and mock sidecar are release builds.
- **Samples build outputs.** `samples/` is copied as source only; `target/`,
  `bin/`, and `obj/` are excluded so the zip does not carry local build
  output. The two shipped crates are likewise copied as source only, with any
  `target/` under `crates/` excluded and rejected.
- **Generated bundle workspace manifest.** The root `Cargo.toml` cannot be
  copied verbatim (it lists unshipped members and `exclude = ["fuzz"]`), so
  the bundle root gets a generated workspace manifest derived from the root
  by the pure helper `Get-BundleWorkspaceManifest`: `resolver = "3"`,
  `members = ["crates/flex-odbc-proto", "crates/flex-odbc-server",
  "samples/rust-sample"]`, no `exclude`, with the root's
  `[workspace.package]`, `[workspace.lints.*]`, `[workspace.dependencies]`,
  and profile sections preserved. Only the two crates ship;
  `crates/flex-odbc-test-support` and other crates stay out for bounded size.
- **Rust sample standalone build.** The extracted bundle is a Cargo workspace
  so `cargo build -p flex-odbc-rust-sample` works from the extracted root and
  produces `target\debug\rust-sidecar.exe`. It needs a Rust toolchain and
  fetches crates from crates.io (no vendored registry, no `Cargo.lock`
  requirement). It is a local acceptance check only: `test-dev-bundle.ps1`
  and the `Developer bundle build` CI job assert the layout without invoking
  cargo and keep the no-Rust-toolchain path.
- **Deferred log unchanged by `dev-bundle-crates`.** No new deferred entry,
  no change to `docs/deferred/open.md`, `docs/deferred/archive/2026-12.md`,
  or `docs/deferred.md` counts; `DEF-2026-12-20-dev-bundle-test-script-no-selftest`
  stays.
- No ODBC reference or capture conflict applies; this is a tooling contract.
