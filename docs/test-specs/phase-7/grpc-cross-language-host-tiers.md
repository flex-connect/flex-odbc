# gRPC cross-language host tiers (Phase 7)

Task: `7-grpc-csharp-java-host-tiers`. Branch: `feat/grpc-cross-language-host-tiers`.
Frozen contract for `odbc-coder`; the architect owns this file.

There is no ODBC entrypoint and no SQL Server capture. `odbc-tester` is not
applicable in its capture role: no baseline scenario, no `REQUIRED_SCENARIOS`
change, and no `test-data/expected/*` change. The oracle is the checked-in
`test-data/expected/function-baselines.json` and `query-baselines.json` plus the
harness process exit code. No `proto/*.proto`, `PROTOCOL_VERSION`, pipe-frame,
export-table, or sample-dispatcher change.

## Normative sources

- ADR 0007 §2: one `Request` maps to one unary `Call`; the envelope, not the
  frame, is the contract.
- ADR 0007 §5: one environment, one session, one channel; connections share it
  and `free_env` closes it.
- ADR 0002 §1: one data request in flight per environment.
- `docs/test-specs/phase-7/grpc-only-slice4-flip.md`, "CLI output contract": a
  `--sidecar` invocation starts each command once, prints `PASS  <command>` for
  the lifecycle wave, then the requested replay/query summaries and
  `all <N> sidecar(s) passed`.
- `docs/test-specs/phase-7/grpc-conformance.md`: the in-process Rust contract;
  this file extends the same oracles and the same v1 envelope to the C# and
  Java sample servers.

## Status at freeze (origin/main 68dadf1, verified 2026-12-09)

The tiers already exist; this slice makes them explicit, closes the one local
gap, and corrects the records.

- `test-harness/src/grpc_conformance.rs::run_cli_sidecars` starts each
  `--sidecar` command once as a gRPC server through
  `flex_odbc_test_support::GrpcCommandServer`. The fixture appends the minted
  `--tls-cert`, `--tls-key`, `--bind 127.0.0.1:0`, and `--token-file` flags and
  reads the child's `grpc listening on <addr>` stderr line, so TLS stays
  end-to-end and the sample's own listener serves the host. When `--replay` or
  `--queries` is present the invocation still runs the lifecycle body first,
  then `function_baseline_replay::replay_document` and
  `query_baseline_replay::run_query_cases` against that same server.
- `scripts/test.ps1` runs
  `--library --replay --queries --sidecar <command>` for the Rust, C#, and Java
  commands, so the library lifecycle wave is already covered for all three.
  Only the release-DLL lifecycle wave is Rust-only today.
- CI's `csharp-sample` and `java-sample` jobs are the CI legs: each downloads
  the `flex-odbc-binaries` artifact and runs the harness in DLL mode against its
  own server, once for the base lifecycle and once with `--replay --queries`.
- Local run against the origin/main binaries: C# and Java each print
  `PASS  <command>`, replay `627 passed, 55 pending, 0 failed`, and queries
  `3 passed, 0 failed`.

## Required changes

### 1. `scripts/test.ps1`: DLL lifecycle for every sample

The local gate runs the sample lifecycle only through the linked library while
CI runs it through the release DLL. Run the base lifecycle wave once per sample
command in DLL mode and keep the existing library golden waves:

```powershell
foreach ($Sample in $SampleCommands) {
    cargo run -q -p flex-odbc-test-harness -- --dll $Dll --sidecar $Sample
    if ($LASTEXITCODE -ne 0) {
        throw "Harness DLL lifecycle failed for $Sample"
    }
}

foreach ($Sample in $SampleCommands) {
    cargo run -q -p flex-odbc-test-harness -- --library --replay --queries --sidecar $Sample
    if ($LASTEXITCODE -ne 0) {
        throw "Harness replay/query tier failed for $Sample"
    }
}
```

The Rust-only `--dll $Dll --sidecar` base invocation and the Rust-only
`--library --sidecar` base invocation collapse into this loop; keep one Rust
`--library` base invocation before the samples are built and keep the Rust-only
`--dll --replay --queries` wave. The message for the first loop names the
cross-language host lifecycle.

### 2. `.github/workflows/ci.yml`: name the legs, do not duplicate them

The `rust-sample`, `csharp-sample`, and `java-sample` jobs already run the base
lifecycle plus `--replay --queries` in DLL mode against each server. Rename
their cross-implementation step to `Cross-implementation host tiers over gRPC`
and keep the commands, artifacts, toolchains, and job dependencies unchanged.
Do not add a second job that repeats the same server builds and harness runs.

### 3. Records

- `docs/deferred.md`, Phase 7 gRPC bullet: replace the stale claim that the C#
  and Java runs cover only the server-SDK surface and that no host-to-C#/Java
  run exists. State that the host lifecycle, function-replay, and query tiers
  run against both sample gRPC servers in `scripts/test.ps1` and in the
  `csharp-sample`/`java-sample` CI jobs with the same `function-baselines` /
  `query-baselines` oracles, and list what actually remains (deployment
  automation, intermediate-chain loading, authorization policy).
- `docs/test-specs/phase-7/grpc-conformance.md`: append a "Cross-language host
  tiers" section that points at this file and records the landed tier and the
  commands. Do not rewrite the landed sections above it.

## Required matrix

Every host wait is bounded by the harness's own startup bound (60 s) and the
`ipc.timeout.ms` default. Each sample command runs in one invocation per wave.

| Tier | Command | Observable |
|---|---|---|
| base lifecycle | `flex-odbc-test-harness --dll <release dll> --sidecar <sample command>` | `PASS  <command>`; `all 1 sidecar(s) passed`; exit 0 |
| lifecycle + golden | `flex-odbc-test-harness --library --replay --queries --sidecar <sample command>` | `PASS  <command>` (lifecycle), replay summary ending `0 failed` with the checked-in pending set, query summary `3 passed, 0 failed`, `all 1 sidecar(s) passed`, exit 0 |
| DLL golden (Rust only) | `flex-odbc-test-harness --dll <release dll> --replay --queries --sidecar <rust command>` | replay and query summaries `0 failed`, exit 0 |

Passing counts may grow with the checked-in baselines; the assertion is
`0 failed` and no new pending entry, never a frozen count.

## Acceptance

- `.\scripts\test.ps1` is green and prints the DLL and library lifecycle waves
  for the Rust, C# and Java commands.
- C# and Java each reach the golden replay and query summaries with `0 failed`
  through the start-once gRPC fixture.
- No `function-baselines.json` / `query-baselines.json` edit, no new
  `PENDING_REPLAY` entry, no export-table change, and no wire change.
- CI behavior is unchanged except step names.

## Out of scope

- No new CI job and no duplicated server builds.
- No mTLS host tier; the three mutual-TLS cases stay in the server-SDK suites
  and the dedicated `grpc-mtls-conformance` job.
- No deployment automation, remote endpoint provisioning, authorization policy,
  or C# intermediate-chain loading.
- No sample or harness behavior change; the start-once `--sidecar` path already
  implements the contract.
