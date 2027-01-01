# gRPC-only flip (Phase 7, slice 4)

- **Plan task:** `7-grpc-only-slice4-flip` (Phase 7)
- **Branch:** `feat/grpc-only-slice4-flip`
- **Status:** test contract for slice 4; the coder implements to this spec
- **Governing contract:** `docs/test-specs/phase-7/grpc-only-transport.md` §3.1
  (registry grammar), §3.3 (what does not change), and §4 slice 4; ADR 0007
  decisions 4, 6, and 7; ADR 0008 §5
- **No SQL Server capture. Baselines unchanged.** This slice changes the
  transport, its fixtures, and its scripts; it changes no ODBC result. The SQL
  Server baseline tool is not run. `function-baselines.json`,
  `query-baselines.json`, `test-data/expected/*`, `REQUIRED_SCENARIOS`, the
  golden replay set, and the `PENDING_REPLAY` table do not change. The only
  `test-data` change is the deletion of `test-data/frame-conformance-vector.json`
  (a transport fixture, not an ODBC baseline); see "Baseline and frame-vector
  accounting".

## Reference and scope

No Microsoft ODBC reference page applies: no entrypoint, argument rule, Returns
table, SQLSTATE, or result set changes in this slice, so there is no Reference
digest to copy from the ODBC reference. The normative source is the frozen
umbrella and the ADRs named above. There is no `ScenarioDefinition`, no query
case, no `REQUIRED_SCENARIOS` entry, and no replay classification. Every case
in this spec is a host test.

### Reference digest (verbatim from `grpc-only-transport.md` §3.1)

> Every driver key that loads must name an endpoint and a protocol:
>
> ```text
> TransportEndpoint  = https://host:port   # required
> ProtocolType       = protobuf            # required, case-insensitive
> TransportTlsCa / TransportTlsCert / TransportTlsKey / TransportTlsServerName
> TransportTokenFile                       # optional authentication material
> ```
>
> - `TransportType`, `SidecarCommand`, and `IpcTimeoutMs` are not configuration
>   keys. An unknown registry value, including a stale `TransportType` or
>   `SidecarCommand`, is ignored, as unknown keys already are.
> - A missing `TransportEndpoint`, a missing or non-`protobuf` `ProtocolType`, or
>   a `TransportEndpoint` that does not parse is a present-but-unusable
>   configuration: the environment is host-only and the connect entrypoints
>   report `IM001`, as they do for the current gRPC validation failures.
> - TLS is mandatory (ADR 0007 decision 4 and ADR 0008). There is no plaintext
>   production mode and no local-process spawn.
> - The `grpc` Cargo feature is deleted. `flex-odbc`, `flex-odbc-proto`, and
>   `flex-odbc-server` build their gRPC surfaces unconditionally.

§3.3 fixes the unchanged behavior this slice must not disturb: the v1
`Request`/`Response` envelope, `PROTOCOL_VERSION = 1`, unary `Sidecar.Call`, the
64 MiB message bound, one environment/session/channel, per-environment
serialization, `SQLDisconnect` leaving the session up, `SQLFreeHandle(ENV)`
sending `free_env` then closing the channel, capability-negotiated cancel, and
every ODBC result and diagnostic.

## Frozen decisions

The umbrella and the slice-3 spec leave these open; this spec freezes the
simplest option consistent with §3.1/§3.3.

- **D1 — grammar validation moves into config load.** `DriverConfig::resolve`
  rejects a missing/non-`protobuf` `ProtocolType`, a missing/unparseable
  `TransportEndpoint`, and mandatory-TLS defects with a `ConfigError` whose
  `sql_state()` is `IM001`. The `env.rs` post-load protocol check is deleted.
- **D2 — stale-only keys are `IM002`, not `IM001`.** An unknown key is ignored
  and does not make a driver key "present". A key containing only
  `TransportType`, `SidecarCommand`, `IpcTimeoutMs`, or other unknown values has
  no connection value and is `NotFound` (`IM002`). Any real connection value
  (endpoint, protocol, TLS material, token) makes the key present, so a missing
  required value is `IM001`.
- **D3 — harness CLI: `--grpc` is removed, not deprecated.** It is an unknown
  argument and fails with the existing unknown-argument usage error. The
  replacement shapes are:
  - no `--sidecar` and no `FLEX_ODBC_CONFORMANCE_SIDECARS` → the in-process
    Rust CSV server (today's `--library --grpc` path);
  - `--sidecar <command>` (repeatable) or the environment list → each command is
    started once as a gRPC server (today's `--grpc --sidecar` path);
  - `--dm --dsn` is unchanged; `--dm` with `--sidecar` stays an error.
- **D4 — mock and samples: `--grpc` is removed and rejected.** The TLS flags are
  first-class arguments. A leading or trailing `--grpc` is an unknown-argument
  usage error (non-zero exit), never a no-op and never a pipe fallback.
- **D5 — the gRPC fixture writes exactly five values**:
  `ProtocolType`, `TransportEndpoint`, `TransportTlsCa`,
  `TransportTlsServerName`, `TransportTokenFile`. It writes no
  `TransportType`, `SidecarCommand`, or `IpcTimeoutMs`.
- **D6 — `FLEX_ODBC_TEST_TRANSPORT` is retired, not defaulted.** The variable is
  no longer read; any value, including `pipe`, is inert. The fixture is always
  gRPC.
- **D7 — the cancel report line is retired with the pipe.** The ABI test
  `cancel_handle_interrupts_a_hung_connect_through_the_dll` cannot assert
  `request cancel` over gRPC and is deleted. No `flex-odbc-server` cancel
  observer is added in this slice; the host behavior stays covered by
  `grpc_conformance::connection_cancel_reports_hy008_and_the_session_survives`
  and the `sdk/src/odbc/ffi/cancel.rs` unit tests.
- **D8 — baseline accounting.** "Zero baseline diff" means
  `git diff --stat test-data/expected tools/sqlserver-baseline` is empty. The
  frame-vector deletion is the only `test-data` change and is expected.
- **D9 — command strings are tokenized, not shell-quoted.** Quote only a single
  path token; never wrap the whole command in outer quotes.
- **D10 — DM tier owns its server.** `test-dm.ps1 -Provision` mints the
  certificate/key/token, starts one TLS Rust sample for the tier, registers the
  five gRPC values, and stops and reaps that server in `finally`.
- **D11 — sample gRPC is the only mode.** Rust, C#, and Java run the gRPC server
  by default; `--odbc` remains the C# backend selector. The pipe loop, the frame
  codec, and their tests are deleted.

## Test matrix

Every row is a host test, not a `ScenarioDefinition`. Every row's replay class
is `replay: n/a`, `portability: n/a`.

| Case | Tier | File / test | Change | Expected outcome |
| --- | --- | --- | --- | --- |
| `grammar_protocol_is_case_insensitive` | unit | `sdk/src/config.rs::tests::registry_grpc_parses_endpoint_and_protocol` | accept `protobuf`, `PROTOBUF`, `Protobuf` with a valid endpoint | config loads; no `IM001` |
| `grammar_missing_endpoint` | unit + ABI | `sdk/src/config.rs` missing-endpoint test; `sdk/abi-tests/tests/connect.rs::config_grammar_failures_surface_im001_on_connect` | key has `ProtocolType=protobuf` only; the ABI test writes this shape | config error `IM001`; host-only env; connect `IM001` |
| `grammar_missing_protocol` | unit + ABI | same files | key has a valid `TransportEndpoint` only; the ABI test writes this shape | `IM001`; message names `protocol.type` |
| `grammar_non_protobuf_protocol` | unit + ABI | `sdk/src/config.rs::registry_non_protobuf_protocol_im001`; ABI matrix | `ProtocolType=carrier-pigeon` | `IM001`; message names `protocol.type` |
| `grammar_unparseable_endpoint` | unit + ABI | `sdk/src/config.rs::tests::registry_unparseable_endpoint_im001`; ABI `config_grammar_failures_surface_im001_on_connect` adds a `not-a-url` shape | `TransportEndpoint=not-a-url` | `IM001`; message contains `transport.endpoint` |
| `grammar_plaintext_endpoint` | unit | `sdk/src/config.rs` | `TransportEndpoint=http://127.0.0.1:1` | `IM001`; only `https` accepted |
| `grammar_missing_credential` | unit | `sdk/src/config.rs`; `sdk/src/transport.rs` tests | loopback with no token/client identity; remote with no client cert | `IM001` (`LoopbackCredentialRequired` / `RemoteMutualTlsRequired`) |
| `grammar_stale_keys_ignored` | unit + ABI | config test; ABI `config_stale_keys_are_ignored_on_connect` | valid fixture key plus `TransportType=pipe`, `SidecarCommand=C:\nope.exe`, `IpcTimeoutMs=1` | loads and connects over gRPC; no process is spawned; report has no `request hello` from a second child |
| `grammar_stale_keys_only_im002` | unit | `sdk/src/config.rs::registry_stale_keys_only_is_not_found_im002` | key contains only stale/unknown values | `IM002` (NotFound) |
| `grammar_transport_env_inert` | harness | `test-harness/tests/grpc_fixture.rs::fixture_ignores_the_retired_transport_variable` | set `FLEX_ODBC_TEST_TRANSPORT=pipe` around `SidecarConfig::new(mock)` | lifecycle green over gRPC; the mock's listening line proves no pipe |
| `fixture_grpc_only` | harness | `grpc_fixture.rs`; `test-harness/tests/process_lifecycle.rs::process_lifecycle` | no feature, no env var; `SidecarConfig` always gRPC | `run_ok_path` green with report+pid; `fail` mode and 2.x wrappers green |
| `fixture_registry_key` | harness | `grpc_fixture.rs::fixture_writes_the_grpc_registry_key` | stop writing `TransportType`; keep the five values | five keys present; `TransportType`, `SidecarCommand`, `IpcTimeoutMs` absent |
| `fixture_one_child_per_environment` | harness | `process_lifecycle.rs` pid assertions | the mock forwarder is built with `exit_on_free_env = true`, so `GrpcForwarder` appends `--exit-on-free-env` to each child it spawns | one child for an environment; the child exits after `SQLFreeHandle(ENV)` so `run_ok_path`'s pid assertion stays green; the pid file names the live child; no zombie after drop |
| `mock_grpc_only` | harness | `grpc_fixture.rs::mock_serves_the_lifecycle_with_report_and_pid`, `..._prints_one_listening_line_before_serving`, `..._honors_the_sqlstate_switches` | drop `--grpc`; flags start at argv index 0; `--exit-on-free-env` is a value-less mock-only flag; reuse handlers and `MOCK_SIDECAR_*` | lifecycle green; exactly one `grpc listening on ` line; `28000` switch honored; the direct `MockGrpc` fixture passes the flag, and the forwarder gets it only for the mock constructors (`with_sidecar`, `with_mock_sidecar_command`, `SidecarConfig::new`), never for a real sample command |
| `mock_requires_a_credential` | harness | `grpc_fixture.rs::mock_requires_a_token_or_client_ca` | drop the "`--grpc` first" case | cert/key with neither credential exits non-zero naming `--token-file`/`--client-ca` |
| `mock_framing_modes_retired` | harness | `grpc_fixture.rs::retired_framing_mode_names_are_ignored` | set `MOCK_SIDECAR_MODE=garbage` (one retired name) | serves the normal lifecycle; no framing fault and no pipe loop |
| `harness_cli_grpc_flag_removed` | harness | `test-harness/tests/cli_usage.rs`; `grpc_conformance.rs::cli_rejects_the_retired_grpc_flag` | replace the feature-error test | `--grpc` fails with the unknown-argument usage text |
| `harness_cli_in_process_default` | harness | `grpc_conformance.rs::cli_lifecycle_and_query_waves_pass` | no `--grpc`; no commands; invoke the CLI twice | first `--library` prints `PASS  grpc lifecycle`; second `--library --replay --queries` prints the replay and query summaries ending `0 failed`; both exit 0; the wave invocation does not run the lifecycle |
| `harness_cli_sidecars` | harness | `grpc_conformance.rs::cli_starts_each_sidecar_once_over_grpc` | no `--grpc`; one `--sidecar` starts once and serves the lifecycle, replay, and query waves; `GrpcCommandServer` omits `--exit-on-free-env` | per command `PASS  <command>`, then `all 1 sidecar(s) passed`; replay summary and query summary each end `0 failed`; exit 0 |
| `transport_failures_host_only` | harness | `test-harness/tests/transport_failures.rs::transport_failures` | delete the `uses_pipe` branch | `close`, `bad-version`, `wrong-request-id`, `no-response-body` leave a host-only env with `08001`; `alloc-env-fail` fails allocation; request-level faults unchanged |
| `ipc_deadline_grpc_fate` | harness | `test-harness/tests/ipc_deadline.rs` `slow_reply...`, `query_timeout...`, `login_timeout...`, `connection_timeout_*` | delete the `uses_pipe` guards and the `process_exited` assertions | `HYT00`/`HYT01` on the documented handle, bounded elapsed time, session usable after expiry |
| `ipc_pipe_fate_tests_deleted` | harness | `ipc_deadline.rs::hung_sidecar_times_out_and_later_calls_fail_fast`, `blocked_frame_write_is_bounded_by_the_deadline`, `freeing_the_environment_reaps_a_wrapper_tree` | delete the tests | the pipe kill/reap and wrapper-tree assertions no longer exist |
| `pipe_framing_tests_deleted` | harness | `transport_failures.rs::pipe_framing_failures` | delete the test | the six framing modes are not exercised anywhere |
| `abi_grpc_only` | ABI | `sdk/abi-tests/Cargo.toml`; the ABI domain test files (`connect.rs`, `statement.rs`, `catalog.rs`, `diagnostics.rs`, `timeouts.rs`), `auth_abi.rs`, `oauth_abi.rs` | delete the `grpc` feature; delete the pipe-only cancel test | the suite is green with no feature and no `FLEX_ODBC_TEST_TRANSPORT`; same SQLSTATEs as slice 3 |
| `cross_impl_grpc_only` | cross-implementation | `test-harness/src/main.rs`; `grpc_conformance.rs` | no `--grpc` gate; `--sidecar` starts each gRPC server once and runs the lifecycle plus the requested waves | Rust, C#, Java base/replay/queries green; per command `PASS  <command>` and `all N sidecar(s) passed`; replay and queries `0 failed`; exit 0 |
| `rust_sample_grpc_default` | sample | `samples/rust-sample/src/lib.rs`, `grpc.rs`; `src/transport/`, `src/server.rs` | always `grpc::run`; delete the pipe loop/frame codec; `--grpc` is unknown | `cargo test -p flex-odbc-rust-sample` green; TLS flags parse; `--grpc` rejected |
| `csharp_sample_grpc_default` | sample | `Program.cs`, `Server/GrpcOptions.cs`, `Server/SidecarServer.cs`, `Transport/FrameCodec.cs` | always `GrpcMode.Run`; delete the pipe loop/frame codec; `--odbc` stays a backend flag | `dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj` green; `--grpc` rejected |
| `java_sample_grpc_default` | sample | `Main.java`, `server/GrpcOptions.java`, `server/SidecarServer.java`, `transport/FrameCodec.java` | always `GrpcOptions.run`; delete the pipe loop/frame codec | `mvn -B -f samples\java-sample\pom.xml verify` green; `--grpc` rejected |
| `sample_frame_codecs_deleted` | sample | the six sample frame-codec source/test files listed under "Frame conformance vector retirement" | delete them | no `FrameCodec` or `FrameCodecTests` remains |
| `sample_command_quoting` | repository | `scripts/test.ps1`; `.github/workflows/ci.yml` | use the exact commands below; add the quoting assertion | no outer-quoted command; all three samples start |
| `scripts_test_gate` | repository | `scripts/test.ps1` | remove every pipe tier, `--features grpc`, `--grpc`, and `FLEX_ODBC_TEST_TRANSPORT`; keep build, workspace tests, export check, sample waves, in-process waves | green; no ordering exception between pipe and feature builds |
| `test_ps1_tonic_assertion` | repository | `scripts/test.ps1` | assert `cargo tree -p flex-odbc --edges normal` contains `tonic`; assert no named manifest has a `grpc` feature | both assertions pass |
| `ci_gate` | repository | `.github/workflows/ci.yml` | fold `grpc-fixtures` into `build-test`; strip features/`--grpc`/env from every job; drop the pipe waves | `build-test`, ABI, harness, samples, `grpc-conformance`, `grpc-mtls-conformance`, and DM all green |
| `dm_tier_grpc` | repository | `scripts/test-dm.ps1` | mint PKI/token; start one TLS Rust sample; register the five gRPC values for `-Provision`; stop/reap in `finally` | `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup` exits 0; no `SidecarCommand`; cleanup verified |
| `build_sdk_register_grpc` | repository | `scripts/build-sdk.ps1` | `-Register` takes the endpoint/material and writes the five values; never `SidecarCommand`/`TransportType`/`IpcTimeoutMs` | default build stages as today; `-Register` writes the gRPC grammar or fails fast without an endpoint |
| `frame_vector_retired` | repository | files listed under "Frame conformance vector retirement" | delete the vector, spec, codecs, and tests; record the removal in `docs/archive/deferred.md` | no frame-vector consumer or file remains |
| `no_pipe_reference_audit` | repository | grep audit below | strip production and test-facility references | only the intended exceptions remain |
| `no_baseline_change` | repository | `test-data/expected`, `tools/sqlserver-baseline`, replay tables | none | `git diff --stat test-data/expected tools/sqlserver-baseline` empty; `REQUIRED_SCENARIOS`, golden set, `PENDING_REPLAY` unchanged |

`config_grammar_failures_surface_im001_on_connect` covers three shapes in the
ABI tier: a key with `ProtocolType=protobuf` and no `TransportEndpoint`; a key
with a valid `TransportEndpoint` and no `ProtocolType`; and a key with
`TransportEndpoint=not-a-url`. Each allocates a host-only environment and
returns `IM001` from `SQLDriverConnect` and `SQLConnect`, with no sidecar
process spawned; the message names `transport.endpoint` for the first and third
shapes and `protocol.type` for the second.

## Fixture and harness flip in detail

### Mock

- `test-harness/src/bin/mock_sidecar.rs` loses the stdin/stdout loop and becomes
  gRPC-only. It accepts
  `--tls-cert <PEM> --tls-key <PEM> [--bind <ADDR>] (--token-file <PATH> | --client-ca <PEM>) [--idle-timeout-ms <N>] [--exit-on-free-env]`
  starting at argv index 0. The six pipe framing modes (`garbage`,
  `garbage-after-connect`, `truncated-frame`, `zero-length-frame`,
  `oversized-frame`, `stall-after-alloc-connect`) are removed from the mode list
  and the parser; an unknown value behaves as `ok`.
- Report and pid parity stay: `MOCK_SIDECAR_REPORT` appends the same
  `request <name>` lines (connection string redacted), and `MOCK_SIDECAR_PIDFILE`
  writes the process id before serving. The listening line remains
  `mock-sidecar: grpc listening on <addr>`.
- `--exit-on-free-env` is a value-less, mock-only flag: with it, the session
  exits as soon as it serves `free_env` (except in `hang` mode); without it the
  process keeps serving later environments on the same listener. `GRPC_USAGE`
  lists it. It is never a product or sample argument.
- `GrpcForwarder::start(command, dir, exit_on_free_env: bool)` appends
  `--exit-on-free-env` to each per-connection child only when
  `exit_on_free_env` is `true`. The mock constructors pass `true`:
  `DriverConfigFixture::with_sidecar` (the quoted path form the ABI tests use),
  `DriverConfigFixture::with_mock_sidecar_command` (the command-line mock form),
  and `SidecarConfig::new` (the harness mock path). `with_sidecar_command` and
  `SidecarConfig::from_command` pass `false`, so a real sample or
  client-simulator command never receives the flag. The direct `MockGrpc`
  fixture in `test-harness/tests/grpc_fixture.rs` passes it explicitly, so
  `run_ok_path`'s `process_exited` assertion holds after `SQLFreeHandle(ENV)`.
  This is the flag the forwarder-shaped harness/ABI process-lifecycle assertions
  rely on.
- `GrpcCommandServer` never appends the flag, so the start-once mock behind the
  harness `--sidecar` and cross-implementation tiers stays alive across
  environments, including the lifecycle wave's `free_env`. The forwarder still
  kills a child that is alive when its channel ends, and no zombie remains after
  the fixture drops.

### `flex-odbc-test-support`

- Delete `TEST_TRANSPORT_ENV`, `TestTransport`, `test_transport()`, and
  `uses_pipe_transport()`. Delete the pipe branch from
  `DriverConfigFixture::with_sidecar_command`; the gRPC path is the only path
  and no longer writes `TransportType`.
- Keep `GrpcForwarder` (one child per accepted connection, for the mock) and
  `GrpcCommandServer` (start-once, for the CLI `--sidecar` and
  cross-implementation tiers). Both are unconditional; `rcgen` is a normal
  dependency. `GrpcForwarder::start(command, dir, exit_on_free_env: bool)` adds
  `--exit-on-free-env` after the shared gRPC flags only when the argument is
  `true`. `DriverConfigFixture::with_sidecar` and the new
  `DriverConfigFixture::with_mock_sidecar_command` pass `true`;
  `DriverConfigFixture::with_sidecar_command` passes `false`. `SidecarConfig::new`
  builds its path through `with_sidecar`, so the harness mock gets `true`;
  `SidecarConfig::from_command` keeps `false` for real samples and the
  client-simulator. `GrpcCommandServer` uses only the shared flags and never
  appends it. The direct `MockGrpc` fixture in
  `test-harness/tests/grpc_fixture.rs` passes it explicitly; no real sample
  command is ever given the flag.
- `DriverConfigFixture::unusable()` becomes a present-but-unusable gRPC key:
  `TransportEndpoint=http://127.0.0.1:1` plus `ProtocolType=protobuf` (`IM001`).
  The `registry_value_name` map may keep the former `implementation.cmd` and
  `transport.type` names so stale-key tests can write those values.

### Harness CLI and ABI

- `test-harness/src/main.rs`: remove the `do_grpc` flag and the `--grpc` usage
  branch. With no commands, call the in-process path; otherwise start each
  command once as a gRPC server. Update `usage()`.
- `test-harness/src/lib.rs`: `SidecarConfig` keeps `report`, `pidfile`,
  `read_pid()`, `reported()`, `set_env`, `set_mode`, `clear_mode`, `dir()`, and
  `set_setup()`; `uses_pipe()` is deleted. The `grpc` feature gate on
  `grpc_conformance` is removed.
- `sdk/abi-tests`: remove the `grpc` feature; the suite always uses the gRPC
  fixture. Delete `cancel_handle_interrupts_a_hung_connect_through_the_dll`.
  Keep the three timeout tests; they assert SQLSTATE and elapsed time only.

#### CLI output contract

The in-process path (`run_cli`) runs the lifecycle only when neither `--replay`
nor `--queries` is given; the wave invocation does not run the lifecycle. The
test invokes the CLI twice:

```text
flex-odbc-test-harness --library
    PASS  grpc lifecycle

flex-odbc-test-harness --library --replay --queries
    <replay PEND/FAIL lines>
          <passed> passed, <pending> pending, 0 failed
    <query PASS/FAIL lines>
          <passed> passed, 0 failed
```

The sidecar path (`run_cli_sidecars`) starts each command once and runs the
lifecycle and the requested replay and query waves against that one server. A
single `--sidecar <command> --replay --queries` invocation prints, for each
command:

```text
PASS  <command>                                  # lifecycle wave; FAIL + reason on failure
replay against: <command>                        # only with --replay
      <passed> passed, <pending> pending, 0 failed
queries against: <command>                       # only with --queries
      <passed> passed, 0 failed
```

After every command it prints `all <N> sidecar(s) passed` and exits 0 when no
lifecycle, replay, or query failure was recorded; otherwise it prints
`<failed> of <N> sidecar(s) failed` and exits 1. The tests assert these lines
with `contains` and do not require a relative order; `PASS  <command>` is the
lifecycle result, not a wave summary. Because `GrpcCommandServer` omits
`--exit-on-free-env`, the lifecycle wave's `free_env` leaves the server alive
for the replay and query waves.

### Samples

- Rust: `run()` always dispatches to the gRPC server; `--grpc` is unknown.
  Delete `src/server.rs`, `src/transport/` (frame codec), and their tests.
  `flex-odbc-server` becomes a normal dependency; the `grpc` feature is removed.
- C#: `Program.Main` always calls `GrpcMode.Run(args)`; `--odbc` remains the
  backend selector. Delete `Server/SidecarServer.cs`, `Transport/FrameCodec.cs`,
  and `test/Transport/FrameCodecTests.cs`. `GrpcOptions.IsGrpcRequested` and the
  first-argument rule are removed; `--grpc` is unknown.
- Java: `Main.main` always calls `GrpcOptions.run(args)`. Delete
  `server/SidecarServer.java`, `transport/FrameCodec.java`, and
  `test/.../transport/FrameCodecTest.java`. The first-argument rule is removed;
  `--grpc` is unknown.
- The listening line stays `<sample>-sidecar: grpc listening on <addr>` and
  `--bind 127.0.0.1:0` selects an ephemeral port.

## Scripts, CI, and DM tier

### Command strings and quoting

The harness fixture splits a command with `CommandLineToArgvW`, removes the
program token, and appends `--tls-cert <PEM> --tls-key <PEM> --bind
127.0.0.1:0 --token-file <PATH>` (no `--grpc`). The exact accepted forms are:

```text
"<repo>\target\debug\rust-sidecar.exe"
dotnet "<repo>\samples\csharp-sample\src\bin\Release\net10.0\CSharpSidecar.dll"
java -XX:TieredStopAtLevel=1 -XX:+UseSerialGC -jar "<repo>\samples\java-sample\target\java-sidecar.jar"
```

Quote only the single path token. The regression forms
`"dotnet "<dll>""` and `"java ... -jar "<jar>""` wrap the whole command in outer
quotes; `CommandLineToArgvW` collapses them to one token and the spawn fails.
`scripts/test.ps1` must fail on that regression before running any sample:

```powershell
foreach ($Sample in $SampleCommands) {
    if ($Sample -match '^"[^"]*"\s*\S') {
        throw "sidecar command must not be wrapped in outer quotes: $Sample"
    }
}
```

The regex passes the Rust single quoted path and the unquoted `dotnet ...` /
`java ...` forms, and fails the outer-quoted regression.

### `scripts/test.ps1`

- Build the release DLL, setup DLL, harness/mock, and the Rust sample with no
  `--features` flag; build the C# and Java samples as today.
- Run `cargo test -q --workspace -- --test-threads=1` (now the gRPC-only suite),
  pin `FLEX_ODBC_DLL`, and run the export-table check unchanged.
- Run the cross-implementation waves (`--library` and `--dll`) without
  `--grpc`; commands are the three forms above.
- Run the in-process waves as `--library` and `--library --replay --queries`.
- Remove `FLEX_ODBC_TEST_TRANSPORT` from the saved/restored environment and the
  pipe-before-feature ordering comment.
- Add the quoting assertion above and the two feature assertions: `cargo tree -p
  flex-odbc --edges normal` contains `tonic`; no manifest named in D11 contains
  a `grpc` feature (D11 crates plus `flex-odbc-test-support` and
  `flex-odbc-abi-tests`).

### `.github/workflows/ci.yml`

- `build-test` is the single gate: fmt, workspace clippy, release build,
  harness build, workspace tests, ABI tests, harness tests, exports, then
  `build-sdk.ps1`, then the DM tier. No pipe tier and no feature build.
- Delete the `grpc-fixtures` job; its SDK-harness and ABI gRPC steps are now the
  default `build-test` steps.
- `grpc-conformance` keeps its check name but drops `--features grpc`, the
  feature lints, the feature caches, and `--grpc`; keep the in-process
  `--queries` DLL wave.
- `grpc-mtls-conformance` drops `--features grpc` and `--grpc`.
- `rust-sample`, `csharp-sample`, and `java-sample` delete the pipe
  cross-implementation step and the feature-build step; each keeps one
  cross-implementation step using the command form above, without `--grpc`.
- The DM runner remains at the end of `build-test`.

### `scripts/test-dm.ps1`

- `-Provision` mints a self-signed leaf with SANs `localhost` and `127.0.0.1`, a
  key, and a random token; starts `target\debug\rust-sidecar.exe` with
  `--tls-cert`, `--tls-key`, `--bind 127.0.0.1:0`, `--token-file`; waits
  (bounded) for `rust-sidecar: grpc listening on <addr>`; and writes
  `TransportEndpoint=https://<addr>`, `ProtocolType=protobuf`,
  `TransportTlsCa`, `TransportTlsServerName=localhost`, `TransportTokenFile`,
  and `SetupSchema` into the HKLM driver key.
- The server is started once for the tier and stopped and reaped in `finally`;
  `-VerifyCleanup` also asserts the process exited and the minted files are
  gone. A pre-existing key without `-Provision` is not modified and no server is
  started for it.
- The unusable scratch shape writes `TransportEndpoint=http://127.0.0.1:1` plus
  `ProtocolType=protobuf` (or non-`protobuf`) so it reports `IM001`; the missing
  shape keeps an empty base (`IM002`).
- Remove `$QuotedSidecar`, `SidecarCommand`, and every `TransportType`/
  `IpcTimeoutMs` write.

### `scripts/build-sdk.ps1`

- The default (no `-Register`) still builds the DLL, setup DLL, sample, and
  stages the schema; it no longer needs a sidecar command.
- `-Register` gains `-TransportEndpoint`, `-TlsCa`, `-TlsServerName` (default
  `localhost`), and `-TokenFile`, and writes `TransportEndpoint`,
  `ProtocolType=protobuf`, `TransportTlsCa`, `TransportTlsServerName`, and
  `TransportTokenFile`. With `-Register` and no `-TransportEndpoint` it fails
  fast with a message; it never writes `SidecarCommand`, `TransportType`, or
  `IpcTimeoutMs`. `-RegisterOnly` receives the same values.
- Remove the `-Sidecar` parameter and the staged-`rust-sidecar.exe` default that
  existed only to write `SidecarCommand`.

## Frame conformance vector retirement

Delete these files and tests:

- `test-data/frame-conformance-vector.json` (the vector).
- `docs/test-specs/phase-7/frame-conformance-vector.md` (its frozen spec).
- `sdk/src/ipc/frame.rs` (host codec and its `include_str!` vector test).
- `samples/rust-sample/src/transport/frame.rs`,
  `samples/rust-sample/src/transport/mod.rs`, and `samples/rust-sample/src/server.rs`
  (pipe loop plus its handshake tests).
- `samples/csharp-sample/src/Transport/FrameCodec.cs` and
  `samples/csharp-sample/test/Transport/FrameCodecTests.cs`.
- `samples/java-sample/src/main/java/dev/flexconnect/odbc/transport/FrameCodec.java`
  and `samples/java-sample/src/test/java/dev/flexconnect/odbc/transport/FrameCodecTest.java`.

Record the retirement in `docs/archive/deferred.md`: the vector described only the pipe
codec and is removed with it; ADR 0007 remains the historical record and is not
edited. Current-facing references in `DEVELOPMENT.md`, `docs/archive/roadmap.md`, and the
sample READMEs are slice 5.

## Removal audit

Grep-level acceptance from the repository root (PowerShell `Select-String` or
`rg`):

```text
pattern: uses_pipe|FLEX_ODBC_TEST_TRANSPORT|ProcessSupervisor|SessionSupervisor|PipeAbort|FrameCodec|FrameError|SidecarCommand|TransportType|IpcTimeoutMs|--features grpc|--grpc
scope:   sdk/ test-harness/ crates/ samples/ scripts/ .github/ (exclude target/, bin/, obj/)
```

The only intended remaining hits are:

- tests that prove a retired input is rejected or ignored:
  `test-harness/tests/cli_usage.rs`, `grpc_conformance.rs` (`--grpc` unknown),
  `grpc_fixture.rs` (registry key absence, stale env, retired mode),
  `sdk/src/config.rs` and `sdk/abi-tests/tests/connect.rs` (stale-key shapes),
  `crates/flex-odbc-test-support/tests/driver_config.rs` (former property-name
  map), and the `scripts/test.ps1` audit/assertion text itself;
- `--grpc` in the sample tests that assert it is rejected;
- `docs/` (frozen historical specs/ADRs) and `samples/*/README.md`,
  `BUILD.md`, `DEVELOPMENT.md`, `README.md`, `docs/archive/roadmap.md`,
  `docs/developer/odbc-support.md`, and `docs/developer/grpc-deployment.md` (slice 5).

All other production, fixture, sample, script, and CI references are removed.

## Exact commands

PowerShell, from the repository root. `-q` is the repository convention.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-proto -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo test -q -p flex-odbc-abi-tests -- --test-threads=1
cargo test -q -p flex-odbc-rust-sample -- --test-threads=1
dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --nologo
mvn -B -f samples\java-sample\pom.xml verify
.\scripts\test.ps1
```

Cross-implementation and in-process waves:

```powershell
$Rust = '"' + "$PWD\target\debug\rust-sidecar.exe" + '"'
$CSharp = 'dotnet "' + "$PWD\samples\csharp-sample\src\bin\Release\net10.0\CSharpSidecar.dll" + '"'
$Java = 'java -XX:TieredStopAtLevel=1 -XX:+UseSerialGC -jar "' + "$PWD\samples\java-sample\target\java-sidecar.jar" + '"'
$Dll = "$PWD\target\release\flex_odbc.dll"
foreach ($Sample in @($Rust, $CSharp, $Java)) {
    cargo run -q -p flex-odbc-test-harness -- --dll $Dll --sidecar $Sample
    cargo run -q -p flex-odbc-test-harness -- --dll $Dll --replay --queries --sidecar $Sample
}
cargo run -q -p flex-odbc-test-harness -- --library
cargo run -q -p flex-odbc-test-harness -- --library --replay --queries
```

`--library` alone prints `PASS  grpc lifecycle`; `--library --replay --queries`
prints the wave summaries and does not run the lifecycle. A
`--sidecar <command> --replay --queries` wave also runs the lifecycle and
prints `PASS  <command>` and `all N sidecar(s) passed` (see the CLI output
contract).

DM (requires an elevated shell and staged artifacts):

```powershell
.\scripts\build-sdk.ps1
.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup
```

Feature and grammar assertions:

```powershell
cargo tree -p flex-odbc --edges normal | Select-String -SimpleMatch tonic
Select-String -Path sdk\Cargo.toml,crates\flex-odbc-proto\Cargo.toml,crates\flex-odbc-server\Cargo.toml,test-harness\Cargo.toml,samples\rust-sample\Cargo.toml,crates\flex-odbc-test-support\Cargo.toml,sdk\abi-tests\Cargo.toml -Pattern '^grpc\s*='
```

## Expected outcomes

These are tier outcomes, not captured scenarios.

| Tier | Command | Expected |
| --- | --- | --- |
| Config unit | `cargo test -p flex-odbc --lib -- --test-threads=1` | every grammar shape maps to `IM001`; stale keys ignored; stale-only `IM002`; protocol is case-insensitive |
| Harness | `cargo test -p flex-odbc-test-harness -- --test-threads=1` | every former pipe body green over gRPC with no env var; deleted exclusions gone; mock is gRPC-only and exits on `free_env` only with `--exit-on-free-env` |
| ABI | `cargo test -p flex-odbc-abi-tests -- --test-threads=1` | green over gRPC; `IM001`/`IM002` config matrix green; cancel report test deleted |
| Cross-implementation | `--library [--replay --queries]` and `--dll <path> --sidecar <sample> [--replay --queries]` | per command `PASS  <command>` and `all N sidecar(s) passed`; replay `0 failed`, queries `0 failed`, exit 0 |
| Samples | unit commands above | all three samples green; gRPC is the default; frame tests gone |
| DM | `test-dm.ps1 -Provision -RequireRun -VerifyCleanup` | exit 0; gRPC-keyed registration; server started and reaped |
| Gate | `.\scripts\test.ps1` | green; tonic present in the default build; no `grpc` feature; export table unchanged |

## Baseline and frame-vector accounting

- `git diff --stat test-data/expected tools/sqlserver-baseline` is empty.
- `REQUIRED_SCENARIOS`, `replayable_scenarios_are_the_expected_set`, and
  `PENDING_REPLAY` are unchanged.
- The only `test-data` change is the deletion of
  `test-data/frame-conformance-vector.json` (D8). Do not run the SQL Server
  baseline tool.

## Acceptance

- The D3 gate is green: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, and
  `.\scripts\test.ps1`.
- A default `cargo build` compiles tonic for `flex-odbc`, `flex-odbc-proto`, and
  `flex-odbc-server`; no `grpc` Cargo feature remains in the seven named
  manifests.
- The ABI suite, the DM tier, and the cross-implementation tier pass over gRPC
  only, with no `FLEX_ODBC_TEST_TRANSPORT`, no `--grpc`, and no `--features`.
- The registry grammar is §3.1: two required keys, case-insensitive protocol,
  mandatory TLS, stale keys ignored, and the `IM001`/`IM002` split of D1/D2.
- The removal audit leaves only the intended exceptions.
- There is no ODBC behavior change: zero baseline diff as defined in D8, and
  every golden replay/query result is identical to slice 3.

## Replay plan

- `DriverApi` methods needed: none. This slice adds no SQL Server baseline
  scenario, so no P/Invoke wrapper or `ScenarioContext` change is needed.
- Replay test location and scenario filter: not applicable. No
  `ScenarioDefinition`, `REQUIRED_SCENARIOS` name, query case, golden-set entry,
  or `PENDING_REPLAY` entry is added or removed. The SQL Server baseline tool is
  not run.
- `PENDING_REPLAY` entries this spec adds or removes: none. There is no new
  flex/portable scenario, so the "replayed green or pending with a reason" rule
  is satisfied vacuously.
- Assertions: `step_matches` is not used. Tests assert return codes, SQLSTATEs
  and their handle type, elapsed-time bounds, process liveness, registry
  load/values, report lines, CLI output/exit codes, and script exit status.
- Outcome for every case: red before the coder implements the slice, green
  after. Every case is a host test, so its replay class is `replay: n/a`,
  `portability: n/a`.

## Deferred / pending updates

The coder updates `docs/archive/deferred.md` (the architect owns the wording) for:

- **Resolved: gRPC `cancel-hang` report line.** Slice 4 retires the pipe mock
  and deletes the ABI report-line test; no remaining test needs a cancel report
  line. Record that no `flex-odbc-server` observer is added and that the host
  behavior is covered by the cancel unit tests and
  `grpc_conformance::connection_cancel_reports_hy008_and_the_session_survives`.
- **Resolved: slice-3 host-only establish-failure branch.** The
  `transport_failures_host_only` row names the gRPC branch; the `uses_pipe`
  split is gone.
- **Still open: the ordered-slice entry and the four-vs-five count.** Slice 4
  lands the flip; slice 5 documentation remains, so the umbrella note stays
  open until slice 5.
- **Still open: `.claude/rules/wire-protocol.md`.** After this slice the rule's
  pipe framing, one-process-per-environment, and `ipc.timeout.ms` text is fully
  stale; a queue run cannot write under `.claude/`. Record the required
  gRPC-only rewrite. Also record that `.claude/rules/odbc-behavior.md`'s
  "spawns the sidecar" connection wording is stale.
- **Still open: the `CLAUDE.md` replay command.** Its `--sidecar` path is
  relative; after this slice the mock is gRPC-only, so the documented command
  needs an absolute path (the harness appends TLS flags). Current-facing docs
  are slice 5.
- **New: frame conformance vector retired.** Record the deletion and that ADR
  0007 remains historical.

## Conflicts / pending

- No reference or capture conflict: this slice adds no ODBC behavior and no
  baseline scenario.
- Resolved in this spec: the mock's `free_env` exit is gated on the fixture-only
  `--exit-on-free-env` flag. `GrpcForwarder` is constructed with the flag only
  for the mock (`DriverConfigFixture::with_sidecar`,
  `DriverConfigFixture::with_mock_sidecar_command`, `SidecarConfig::new`) and the
  direct mock fixture, so the forwarder-shaped process-exit assertions stay
  valid; `GrpcCommandServer` and every real sample or client-simulator command
  (`with_sidecar_command`, `SidecarConfig::from_command`) omit it, so the
  start-once mock and real samples stay alive across environments. The
  umbrella's historical wording is not edited.
- Implementation dependencies the coder must supply before these tests go
  green: gRPC-only config validation and the D1/D2 `IM001`/`IM002` split; the
  unconditional tonic build; the mock/harness/ABI/cross-implementation fixture
  flip; the sample flips; the frame-vector deletion; the script/CI/DM changes;
  and the feature-gate removal.
- The frozen umbrella and slice-3 spec are not edited. Their historical
  statements remain; this spec supersedes only the slice-4 behavior.
