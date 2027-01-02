# gRPC cross-language host tiers (Phase 7)

Task: `7-grpc-csharp-java-host-tiers`. Branch: `feat/grpc-cross-language-host-tiers`.
Frozen contract for `task-coder`; the architect owns this file.

There is no ODBC entrypoint and no SQL Server capture. `task-tester` is not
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
  the `flex-odbc-debug-binaries` artifact and runs the harness in DLL mode against its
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

- `docs/archive/deferred.md`, Phase 7 gRPC bullet: replace the stale claim that the C#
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
| lifecycle + golden (C#/Java) | `flex-odbc-test-harness --library --replay --queries --sidecar <sample command>` | `PASS  <command>` (lifecycle), replay summary ending `0 failed` with the checked-in pending set, query summary `3 passed, 0 failed`, `all 1 sidecar(s) passed`, exit 0 |
| DLL starter wave (Rust only) | `flex-odbc-test-harness --dll <release dll> --queries --case customer_types --case longvarchar_20kb --sidecar <rust command>` | `PASS  <command>` (lifecycle), query summary `2 passed, 0 failed`, exit 0 |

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

## Full cross-language matrix (7-grpc-csharp-java-matrix)

Task: `7-grpc-csharp-java-matrix`. Branch: `feat/grpc-csharp-java-matrix`.
Frozen contract for `task-coder`; the architect owns this file. The sections
above are the landed host-tiers contract and stay unchanged.

There is no ODBC entrypoint and no SQL Server capture; `task-tester` is not
applicable. The oracles are the checked-in `function-baselines.json` and
`query-baselines.json` documents and the harness exit code. No
`proto/*.proto`, `PROTOCOL_VERSION`, export-table, or baseline change.

### Status at freeze (origin/main baf78b3, verified 2026-12-11)

The request matrix is already implemented and the golden tiers already run
against both servers; this slice makes the coverage explicit and corrects the
records.

- Both routers dispatch every protocol-v1 body the host sends: `hello`,
  `alloc_env`, `free_env`, `set_env_attr`, `alloc_connect`, `connect`,
  `disconnect`, `free_connect`, `auth_config`, `refresh_auth`, `get_info`, the
  ten catalog requests, `prepare`, `execute`, `exec_direct`, `fetch`,
  `free_stmt`, `describe_param`, and `cancel` (a router-level refusal; the gRPC
  layer intercepts a real cancel before dispatch). An absent body is `08001`
  and closes the session; a non-v1 envelope is `08001` and closes.
- Both gRPC layers implement token and mutual-TLS authentication before
  dispatch, out-of-band cancel with `HY008`, the 64 MiB inbound bound, and the
  bounded idle close (`samples/*/src/Server`, `.../server`).
- `test-harness/src/grpc_conformance.rs::run_cli_sidecars` starts each
  `--sidecar` command once and runs the lifecycle plus the golden replay and
  query waves. `scripts/test.ps1` runs the DLL lifecycle and library golden
  waves for all three commands; the `csharp-sample` and `java-sample` CI jobs
  run the base lifecycle plus both golden waves in DLL mode through
  `.github/actions/sample-conformance`. No CI change is required.
- The stale record is `docs/developer/odbc-support.md:164` ("minimal
  handshake/`alloc_env`/`free_env` path ... full matrix pending"); the roadmap
  and deferred log repeat it.

### Required changes

1. **Router dispatch matrix test, C# and Java.** One test per language walks
   every protocol-v1 body with a minimal valid request and asserts: the reply
   echoes `request_id`, carries `protocol_version = 1`, has the body kind the
   request names (`hello` → `Hello`, `get_info` → `GetInfo`, `describe_param` →
   `DescribeParam`, `auth_config` → `AuthConfig`, `refresh_auth` →
   `RefreshAuth`, `cancel` → `Cancel`, every other body → `Operation`), and is
   not the generic `08001 "request had no body"` reply. `free_env` alone sets
   `close`; `cancel` replies `accepted`/`success` false with `HYC00` because
   the router never sees a real cancel (the gRPC layer intercepts a real cancel
   and answers `HY008` before dispatch, as the Rust sample's
   `ResponseFactory::cancel` does). The test also covers an empty request
   (no body) and a non-v1 envelope: both `08001` with `close` true. The test
   asserts no body panics.
   - C#: `samples/csharp-sample/test/Controller/RequestRouterTests.cs`,
     `DispatchesEveryProtocolV1Body`.
   - Java: `samples/java-sample/src/test/java/dev/flexconnect/odbc/controller/RequestRouterTest.java`,
     `dispatchesEveryProtocolV1Body`.

2. **Bounds and transport parity tests, C# and Java.** Mirror the Rust SDK's
   `oversize_request_is_rejected_before_dispatch`,
   `plaintext_client_cannot_reach_the_listener`, and
   `idle_channel_is_closed_and_cleaned_up`:
   - `OversizeRequestIsRejectedBeforeDispatch` / Java
     `oversizeRequestIsRejectedBeforeDispatch`: a request larger than 64 MiB is
     rejected by the transport (`ResourceExhausted`; accept `OutOfRange` where
     the stack reports it) before the handler runs (`Metrics.Calls == 0`). The
     test client raises its own send bound to deliver it.
   - `PlaintextClientCannotReachTheListener` / Java
     `plaintextClientCannotReachTheListener`: an `http://` (h2c) channel against
     the TLS listener fails; no handler call.
   - `IdleChannelIsClosedAndCleanedUpOnce` / Java
     `idleChannelIsClosedAndCleanedUpOnce`: an idle timeout of a few hundred
     milliseconds closes an idle channel, `LiveConnections`/`liveConnections`
     returns to 0, and the session `Close` runs exactly once. The Java bound is
     3 s because Netty's `maxConnectionIdle` rounds a sub-second timeout up to a
     whole second and adds its graceful-shutdown window; the observable
     contract is the same.
   - C#: `samples/csharp-sample/test/Server/GrpcServerTests.cs`.
   - Java:
     `samples/java-sample/src/test/java/dev/flexconnect/odbc/server/GrpcServerTest.java`.

3. **Records.**
   - `docs/developer/odbc-support.md`: the C# and Java server SDK row becomes Supported
     for the full protocol-v1 matrix, naming the harness tiers and the shared
     oracles; remove "matrix pending".
   - `docs/archive/roadmap.md`: remove the C#/Java full matrix from the remaining gRPC
     work (authorization policy remains) in the prose and the follow-up table.
   - `docs/archive/deferred.md` Phase 7 gRPC bullet: state that the full request matrix
     and the bounds/idle/plaintext parity tests run in both samples; keep
     deployment automation, authorization policy, and C# intermediate-chain
     loading as the remaining gaps.
   - `docs/developer/conformance-matrix.md`: add a "Cross-language server matrix" section
     listing the protocol-v1 request families and the per-language test of
     record; it does not restate the export rows.
   - `docs/developer/sidecar-guide.md`: replace any "minimal C#/Java" wording with the
     full matrix and the commands that run it.

### Required matrix

| Behavior | Rust reference | C# | Java |
|---|---|---|---|
| every request body dispatched | `controller/mod.rs` tests; harness replay | `DispatchesEveryProtocolV1Body` | `dispatchesEveryProtocolV1Body` |
| connect/disconnect, statement lifecycle, fetch, catalog/info, `describe_param` | harness `--sidecar` lifecycle + replay | harness `--sidecar` lifecycle + replay | harness `--sidecar` lifecycle + replay |
| token and mTLS auth before dispatch | `missing_or_wrong_token_is_unauthenticated`, `mutual_tls_is_required_*` | `MissingOrWrongTokenIsUnauthenticated`, `MutualTlsRequiresATrustedClientCertificate` | `missingOrWrongTokenIsUnauthenticated`, `mutualTlsRequiresATrustedClientCertificate` |
| cancel wins with `HY008` | `CancelWinsAndReportsHy008` (SDK) | `CancelWinsAndReportsHy008` | `cancelWinsAndReportsHy008` |
| 64 MiB bound | `oversize_request_is_rejected_before_dispatch` | `OversizeRequestIsRejectedBeforeDispatch` | `oversizeRequestIsRejectedBeforeDispatch` |
| TLS only | `plaintext_client_cannot_reach_the_listener` | `PlaintextClientCannotReachTheListener` | `plaintextClientCannotReachTheListener` |
| idle close and one cleanup | `idle_channel_is_closed_and_cleaned_up` | `IdleChannelIsClosedAndCleanedUpOnce` | `idleChannelIsClosedAndCleanedUpOnce` |

### Acceptance

- `dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --nologo` and
  `mvn -B -f samples\java-sample\pom.xml verify` are green.
- `cargo test -q -p flex-odbc-test-harness -- --test-threads=1` and
  `.\scripts\test.ps1` are green; the C# and Java commands still print
  `PASS  <command>` with replay and query summaries ending `0 failed`.
- No baseline, export-table, proto, or wire change, and no new
  `PENDING_REPLAY` entry.
- `.\scripts\gate.ps1` is green.

### Deliberate language-specific notes

- Java's CSV backend always advertises `supports_static_cursor`; C# advertises
  it from the selected backend (`CsvBackend` true, `OdbcBackend` false). This is
  the existing backend difference, not a protocol deviation.
- The C# server is Kestrel/ASP.NET; the Java server is Netty. Both must expose
  the same observable behavior: TLS-only, auth before dispatch, out-of-band
  cancel, the 64 MiB bound, and a bounded idle close.

### Out of scope

- No new handler: the routers already cover every body.
- No harness or host behavior change; the start-once `--sidecar` tier already
  implements the matrix.
- No deployment automation, authorization policy, C# intermediate-chain
  loading, or mTLS host tier (the three mTLS cases stay in the server-SDK
  suites and the `grpc-mtls-conformance` job).
