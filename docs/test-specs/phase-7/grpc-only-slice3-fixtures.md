# gRPC fixture infrastructure (Phase 7, slice 3)

- **Plan task:** `7-grpc-only-slice3-fixtures` (Phase 7)
- **Branch:** `feat/grpc-only-slice3-fixtures`
- **Status:** test contract for slice 3; the coder implements to this spec
- **Governing contract:** `docs/test-specs/phase-7/grpc-only-transport.md` §3.3
  ("What does not change") and §4 slice 3; ADR 0007 decisions 4, 6, and 7
- **No SQL Server capture. Baselines unchanged.** This slice changes the test
  channel, not ODBC results. `function-baselines.json`, `query-baselines.json`,
  `test-data/expected/*`, `REQUIRED_SCENARIOS`, the golden replay set, and the
  `PENDING_REPLAY` table do not change, and the SQL Server baseline tool is not
  run. `git diff --stat test-data tools/sqlserver-baseline` stays empty.

## Reference

No Microsoft ODBC reference page applies: no entrypoint, argument rule, Returns
table, SQLSTATE, or result set changes in this slice, so there is no Reference
digest to copy. The normative sources are:

- `docs/test-specs/phase-7/grpc-only-transport.md` §3.3 and §4 slice 3.
- `docs/test-specs/phase-7/grpc-only-slice2-deadlines.md` (deadlines landed;
  gRPC expiry cancels the RPC and keeps the session, pipe expiry kills and
  reaps).
- ADR 0007 decision 4 (TLS is mandatory) and decisions 6-7 (deadline sources).
- The shipped sample `--grpc` behavior, which the mock and the external
  fixture mirror:
  - `samples/rust-sample/src/grpc.rs`, `samples/csharp-sample/src/Server/GrpcOptions.cs`,
    `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcOptions.java`:
    `--grpc` must be the **first application argument**; `--tls-cert` and
    `--tls-key` are required; at least one of `--client-ca` (mutual TLS) or
    `--token-file` (bearer token) is required.
  - A successful bind writes exactly one stderr line
    `<sample>-sidecar: grpc listening on <addr>` before serving
    (`rust-sidecar:`, `csharp-sidecar:`, `java-sidecar:`).
  - `--bind 127.0.0.1:0` selects an ephemeral port, so no tier depends on 8443.

## Goal

Make every existing test tier able to run over gRPC while the pipe still
exists, without changing a single ODBC expectation or call site:

- the mock sidecar gains a TLS gRPC mode that reuses its request handlers and
  its `MOCK_SIDECAR_*` switches and writes the same report and pid files;
- the harness and ABI fixtures can select the gRPC fixture with a process-global
  environment variable, leaving `SidecarConfig::new`/`from_command` and
  `DriverConfigFixture::with_sidecar*` signatures and every call site unchanged;
- the cross-implementation tier can start `--sidecar` entries as gRPC servers;
- `scripts/test.ps1` and CI run the gRPC tiers after the pipe tiers.

## Non-goals

- No pipe removal, no registry-grammar flip, no `TransportType`/`SidecarCommand`
  deletion (slice 4).
- No ODBC behavior change: no SQLSTATE, diagnostic, timeout, or result changes.
- No new baseline scenario, query case, `REQUIRED_SCENARIOS` entry, replay
  classification, or `PENDING_REPLAY` entry.
- No second wire schema and no new transport field.
- No gRPC-only sample mode: the samples already have `--grpc`; this slice drives
  it from the harness.
- No plaintext gRPC mode and no in-process server replacing the mock.

## Fixture architecture as observable contract

These are the behaviors the tests assert. Internal module and type names are the
coder's choice except where a test must name a path.

### 1. Mock `--grpc` mode

- Behind the harness's existing `grpc` Cargo feature (`#[cfg(feature = "grpc")]`).
  In a build without the feature, passing `--grpc` is a usage error: non-zero
  exit, and stderr names the `grpc` feature. It never falls back to the pipe
  loop.
- Argument grammar, `--grpc` first among the mock's own arguments:

  ```text
  flex-odbc-mock-sidecar --grpc --tls-cert <PEM> --tls-key <PEM>
      [--bind <ADDR>] (--token-file <PATH> | --client-ca <PEM>)
      [--idle-timeout-ms <N>]
  ```

  Every fixture and test passes `--bind 127.0.0.1:0` explicitly and reads the
  chosen port from the printed line, so no tier depends on the default port or
  on 8443. A missing
  `--tls-cert`/`--tls-key`, or neither credential flag, is a usage error with a
  non-zero exit. Both credential flags together are accepted (token plus mTLS)
  only if the server SDK accepts it; the fixture uses the token alone.
- After a successful bind and before the first request is served, the mock
  writes exactly one stderr line containing `grpc listening on <addr>`. Tests
  count lines containing that substring and require exactly one, and the
  forwarder and external fixture parse the address from it.
- It reuses the same per-request handlers and the same `MOCK_SIDECAR_MODE`,
  `MOCK_SIDECAR_SQLSTATE`, `MOCK_SIDECAR_MESSAGE`, and `MOCK_SIDECAR_AUTH_*`
  switches. The modes that are request-level (`ok`, `fail`, `exec-*`,
  `*-fail`, `hang`, `hang-<operation>`, `slow`, `cancel-hang`, `die-after-*`,
  `close`, the wrong-body and malformed-payload modes, and the auth modes)
  behave as they do over the pipe. The six pipe framing modes do not exist over
  gRPC (see "Pipe-only exclusions").
- Report parity: with `MOCK_SIDECAR_REPORT` set, every request appends the same
  `request <name>` line the pipe writes, plus the connection-string, `prepare`,
  and `free_stmt` lines. The connection string is still redacted
  (`PWD=***`).
- Pid parity: with `MOCK_SIDECAR_PIDFILE` set, the mock writes its process id at
  startup, before serving, exactly as the pipe loop does.
- Session scope: one mock session per gRPC channel. One environment is one
  channel, so one environment observes one session, matching one pipe process
  per environment.
- The child exits on `free_env` as the pipe loop does (`mode != "hang"`); the
  forwarder kills any child still alive when its channel ends. No zombie is
  left after the fixture drops.
- Observable difference, not a failure: the server SDK sets
  `HelloResponse.supports_cancel = true` for every gRPC session, so over gRPC
  the mock always advertises cancel support. The pipe mock advertises it only in
  `cancel-hang`. No existing harness or ABI test asserts the no-support `HYC00`
  path through the mock (it is unit-tested in `sdk/src/odbc/ffi/cancel.rs`).

### 2. Transport selection: `FLEX_ODBC_TEST_TRANSPORT`

- Process-global, read when a fixture is constructed:
  - unset or `pipe` → today's pipe fixture, byte-for-byte;
  - `grpc` → the gRPC fixture;
  - any other value → a fixture error that names the accepted values. It never
    falls back to the pipe, so a typo cannot make a gRPC tier silently test the
    pipe.
- `SidecarConfig::new(executable)`, `SidecarConfig::from_command(command)`, and
  `DriverConfigFixture::with_sidecar*` keep their signatures. Every existing
  call site (the slice contract counts 40 test files) is textually unchanged;
  only the environment variable selects the channel.
- `SidecarConfig` keeps its public surface and meaning in both modes: `report`,
  `pidfile`, `read_pid()`, `reported()`, `set_env`, `set_mode`, `clear_mode`,
  `dir()`, `set_setup`. `read_pid()` reads the mock's pid file;
  `reported()` reads the report file.

### 3. The gRPC fixture (harness and ABI)

`DriverConfigFixture::with_sidecar*` in `grpc` mode:

- mints a fresh self-signed leaf (rcgen) with SANs `localhost` and `127.0.0.1`,
  a matching key, and a minted bearer token, all under the fixture's temporary
  directory; nothing is checked in;
- starts a loopback TCP forwarder on `127.0.0.1:0`; the forwarder is a byte
  proxy, so TLS is end-to-end between the host and the mock child and the host
  verifies the minted leaf;
- spawns the sidecar command **once per accepted connection**, with the gRPC
  flags appended to the command line and the **current** process environment
  inherited. A `MOCK_SIDECAR_MODE` (or any other `MOCK_SIDECAR_*` value) set
  after the fixture is constructed therefore still reaches the child, exactly
  as the pipe reads the environment at `SQLAllocHandle(ENV)`. Commands used with
  the gRPC fixture are the bare executable or runtime + executable with no
  application arguments, because the flags are appended;
- learns the child's port from its `grpc listening on` line, with a bounded
  wait; a child that exits first fails the accepted connection;
- kills the child when the connection ends and stops the forwarder and reaps
  every child when the fixture drops;
- writes into the same temporary driver key, instead of `SidecarCommand`:

  ```text
  TransportType        = grpc
  ProtocolType         = protobuf
  TransportEndpoint    = https://127.0.0.1:<forwarder port>
  TransportTlsCa       = <server leaf PEM path>
  TransportTlsServerName = localhost
  TransportTokenFile   = <token path>
  ```

  `SidecarCommand` and `IpcTimeoutMs` are not written. A stale `SidecarCommand`
  would make a `grpc` key unusable, so it must be absent, not merely ignored.

One child per environment: the host opens one channel per environment and
serializes requests, so one environment yields one accepted connection and one
child. `run_ok_path`'s "a second connection must not spawn another sidecar"
pid assertion is the test for this invariant. If the host ever opened a second
connection for the same environment, the pid file would be overwritten and that
test fails; the first green run confirms the invariant.

### 4. Cross-implementation `--grpc`

- `--grpc` with no `--sidecar` and no `FLEX_ODBC_CONFORMANCE_SIDECARS` keeps the
  current in-process Rust CSV server and runs the lifecycle or the requested
  golden tiers, unchanged.
- `--grpc --sidecar <command>` (repeatable) or `--grpc` with
  `FLEX_ODBC_CONFORMANCE_SIDECARS` present: for each command, start it **once**
  as a gRPC server (not per connection, so JVM/.NET startup cannot race the
  host's 1 s `CONNECT_TIMEOUT`), by appending
  `--grpc --tls-cert <PEM> --tls-key <PEM> --bind 127.0.0.1:0 --token-file <PATH>`
  with freshly minted material; wait, bounded, for the command's
  `grpc listening on <addr>` stderr line; install the gRPC registry key from
  section 3; and run the base lifecycle, replay, and queries waves against that
  one server. The process is stopped and reaped at the end of the tier.
- `--grpc` still requires `--library` or `--dll <path>`, and `--grpc` with
  `--dm` or `--dsn` stays an error. The `--grpc cannot be combined with
  --sidecar` error and its usage text are removed.
- Expected output, exit code 0:
  - base: `PASS  <command>` for the entry and `all 1 sidecar(s) passed`;
  - replay: `replay against: <command>`, then the pending lines, then
    `      <n> passed, <p> pending, 0 failed`;
  - queries: one `PASS  <case>` per query case, then
    `      <n> passed, 0 failed`.
- `FLEX_ODBC_SAMPLE_DATA` is set on every spawned sample, as today.

### 5. What is not carried over

The six pipe framing modes — `garbage`, `garbage-after-connect`,
`truncated-frame`, `zero-length-frame`, `oversized-frame`,
`stall-after-alloc-connect` — are not gRPC behaviors. The mock's gRPC mode does
not implement them, and the gRPC tiers exclude the tests that use them. See the
exclusion table.

## Test matrix

Every row is a host test, not a `ScenarioDefinition`. Each row's replay class is
`replay: n/a`, `portability: n/a`.

| Case | Tier | File / test | Change | Expected outcome |
| --- | --- | --- | --- | --- |
| `mock_grpc_lifecycle` | SDK harness (grpc feature) | new `test-harness/tests/grpc_fixture.rs::mock_grpc_mode_serves_the_lifecycle_with_report_and_pid` | spawn the mock directly with `--grpc`, minted PKI, and a token; run `run_ok_path` with `Expectations { report: true, pidfile: true }` through a gRPC config that exposes the report/pid paths | lifecycle green; the report shows both redacted connection strings; the pid file names the live child; one child for the environment |
| `mock_grpc_listening_line` | SDK harness (grpc feature) | `grpc_fixture.rs::mock_grpc_mode_prints_one_listening_line_before_serving` | capture the mock's stderr | exactly one line contains `grpc listening on `; it precedes the first served request |
| `mock_grpc_requires_credential` | SDK harness (grpc feature) | `grpc_fixture.rs::mock_grpc_mode_requires_a_token_or_client_ca` | launch with cert/key but neither credential; and with `--grpc` not first | non-zero exit; stderr names `--token-file` and `--client-ca` (and the first-argument rule) |
| `mock_grpc_sqlstate_switch` | SDK harness (grpc feature) | `grpc_fixture.rs::mock_grpc_mode_honors_the_sqlstate_switches` | `MOCK_SIDECAR_MODE=fail` with `MOCK_SIDECAR_SQLSTATE=28000` and a message | `SQLDriverConnect` is `SQL_ERROR`, diagnostic `28000`, message text through the gRPC mock |
| `grpc_mode_after_construction` | SDK harness (grpc feature, `FLEX_ODBC_TEST_TRANSPORT=grpc`) | `grpc_fixture.rs::grpc_fixture_reads_a_mode_set_after_construction` | construct `SidecarConfig::new(mock)`, then `set_mode("fail")`, then alloc/connect | `HY000` with the mock message; the forwarder spawned the child after the mode was set |
| `grpc_registry_key` | SDK harness (grpc feature, `FLEX_ODBC_TEST_TRANSPORT=grpc`) | `grpc_fixture.rs::grpc_fixture_writes_the_grpc_registry_key` | construct the fixture and read its key | the six keys of section 3 are present; `SidecarCommand` and `IpcTimeoutMs` are absent |
| `grpc_transport_value` | SDK harness (grpc feature) | `grpc_fixture.rs::grpc_fixture_rejects_an_unknown_transport` | set `FLEX_ODBC_TEST_TRANSPORT=grpcx` | fixture construction fails naming `pipe` and `grpc`; no fallback |
| `shared_lifecycle_grpc` | SDK harness (grpc feature, env `grpc`) | `test-harness/tests/process_lifecycle.rs::process_lifecycle` | none; same body | `run_ok_path` with report+pid green; `fail` mode and the 2.x wrappers green |
| `function_replay_grpc` | SDK harness (grpc feature, env `grpc`) | `test-harness/tests/function_baseline_replay.rs::function_baselines_replay_against_the_mock` and `explicit_pending_entries_still_fail_replay` | none | every flex/portable scenario green or pending exactly as over the pipe; the golden set and `PENDING_REPLAY` unchanged |
| `query_tier_grpc` | SDK harness (grpc feature, env `grpc`) | `test-harness/tests/query_baseline_replay.rs::golden_queries_against_the_mock` | none | every golden query case matches `query-baselines.json` |
| `harness_bodies_grpc` | SDK harness (grpc feature, env `grpc`) | the remaining `test-harness/tests/*.rs` bodies | none, except the pipe-only exclusions | every test green; no test file needs a transport branch except the exclusions |
| `abi_grpc_tier` | ABI | `sdk/abi-tests/Cargo.toml` new `[features] grpc = ["flex-odbc-test-support/grpc"]`; the existing ABI test files (`connect.rs`, `statement.rs`, `catalog.rs`, `diagnostics.rs`, `timeouts.rs`, `auth_abi.rs`, `oauth_abi.rs`) | none to the bodies except the pipe-only exclusion | the existing DLL suite green over gRPC with `FLEX_ODBC_TEST_TRANSPORT=grpc` |
| `cross_impl_grpc` | cross-implementation | `test-harness/src/main.rs` `--grpc` branch; `test-harness/src/grpc_conformance.rs::grpc_cli_usage_requires_the_feature_and_rejects_pipe_flags` | accept `--sidecar` under `--grpc`; drop the `--sidecar` rejection case and add a positive one | base/replay/queries green for the Rust, C#, and Java samples with the output of section 4 |
| `in_process_grpc_unchanged` | cross-implementation | `grpc_conformance.rs::grpc_cli_lifecycle_and_query_waves_pass` and the `grpc_conformance` tests | none | `--library --grpc` lifecycle and `--replay --queries` still green |
| `scripts_pipe_then_grpc` | repository | `scripts/test.ps1` | add the gRPC tiers after every pipe tier | pipe tiers green, then the feature build, then the gRPC tiers; no pipe tier runs after the feature build |
| `ci_grpc_tiers` | repository | `.github/workflows/ci.yml` | add the gRPC fixture tiers without removing a pipe tier | every existing pipe job green; the new gRPC tiers green |
| `no_baseline_change` | repository | `test-data/expected/*`, `test-harness/src/function_baselines.rs`, `test-harness/src/function_baseline_replay.rs`, `tools/sqlserver-baseline/` | none | `git diff --stat test-data tools/sqlserver-baseline` empty; `REQUIRED_SCENARIOS`, the golden set, and `PENDING_REPLAY` unchanged |

## Exact commands

PowerShell, from the repository root. `-q` is the repository convention.

### a. Mock gRPC mode and fixture selection

```powershell
cargo test -p flex-odbc-test-harness --features grpc --test grpc_fixture -- --test-threads=1
```

The fixture-selection cases need the gRPC fixture:

```powershell
$env:FLEX_ODBC_TEST_TRANSPORT = "grpc"
cargo test -p flex-odbc-test-harness --features grpc --test grpc_fixture -- --test-threads=1
Remove-Item Env:FLEX_ODBC_TEST_TRANSPORT
```

### b. `SidecarConfig` gRPC mode: the existing bodies

```powershell
cargo build -p flex-odbc-test-harness --features grpc
$env:FLEX_ODBC_TEST_TRANSPORT = "grpc"
cargo test -p flex-odbc-test-harness --features grpc -- --test-threads=1
Remove-Item Env:FLEX_ODBC_TEST_TRANSPORT
```

The named bodies are `process_lifecycle`, the two
`function_baseline_replay` tests, and `golden_queries_against_the_mock`; the
rest of the tier is the same 40 files with no edit. The pipe control is the
same command without `--features grpc` and without the variable.

### c. ABI gRPC tier

Build the feature DLL first so `dll_path()` loads the gRPC-capable binary, and
pin it so the newest-wins search cannot select a stale pipe DLL:

```powershell
cargo build -q --release -p flex-odbc --features grpc
cargo build -q -p flex-odbc-test-harness --features grpc
$env:FLEX_ODBC_TEST_TRANSPORT = "grpc"
$env:FLEX_ODBC_DLL = "$PWD\target\release\flex_odbc.dll"
cargo test -p flex-odbc-abi-tests --features grpc -- --test-threads=1
Remove-Item Env:FLEX_ODBC_TEST_TRANSPORT, Env:FLEX_ODBC_DLL
```

The only ABI test gated off is
`cancel_handle_interrupts_a_hung_connect_through_the_dll` (reason in the
exclusion table). The three timeout tests and `auth_config_expiry` keep their
assertions: they assert `HYT00`/`HYT01` and elapsed time, never process death,
and gRPC keeps the session after an expiry.

### d. Cross-implementation gRPC

```powershell
$Harness = "cargo run -q -p flex-odbc-test-harness --features grpc --"
$Dll = "$PWD\target\release\flex_odbc.dll"
# one command per sample: base, then replay+queries
& cargo run -q -p flex-odbc-test-harness --features grpc -- --dll $Dll --grpc --sidecar "`"$Sidecar`""
& cargo run -q -p flex-odbc-test-harness --features grpc -- --dll $Dll --grpc --replay --queries --sidecar "`"$Sidecar`""
```

with `$Sidecar` the Rust executable, `dotnet <CSharpSidecar.dll>`, and
`java -jar <java-sidecar.jar>`. The in-process path stays green:

```powershell
cargo run -q -p flex-odbc-test-harness --features grpc -- --library --grpc
cargo run -q -p flex-odbc-test-harness --features grpc -- --library --grpc --replay --queries
```

### e. `scripts/test.ps1` and CI

`scripts/test.ps1` keeps every pipe step in its current order, then appends:

1. `cargo build -q --release -p flex-odbc --features grpc` (replaces the release
   DLL);
2. `cargo build -q -p flex-odbc-test-harness --features grpc` (rebuilds the
   debug harness and mock with the feature);
3. `$env:FLEX_ODBC_TEST_TRANSPORT = "grpc"`;
   `cargo test -q -p flex-odbc-test-harness --features grpc -- --test-threads=1`;
4. `$env:FLEX_ODBC_DLL = <feature DLL>`;
   `cargo test -q -p flex-odbc-abi-tests --features grpc -- --test-threads=1`;
5. the three samples' `--grpc --sidecar` base and replay/query waves, then the
   in-process `--library --grpc` waves;
6. restore both variables.

No pipe step may run after step 1, because the feature build replaces the
release DLL and the debug mock that the pipe steps used.

CI mirrors that order. `build-test` keeps the pipe ABI and harness tiers
untouched. A `grpc-fixtures` step (in `build-test` or a job that installs Rust)
runs steps 1-4 with the same commands and `FLEX_ODBC_TEST_TRANSPORT=grpc`. Each
sample job (`rust-sample`, `csharp-sample`, `java-sample`) keeps its pipe waves
first and then, after building the feature harness and DLL in the same job,
adds the `--grpc --sidecar` base and replay/query waves. The existing
`grpc-conformance` and `grpc-mtls-conformance` jobs are unchanged. The
`flex-odbc-test-support` and `flex-odbc-abi-tests` crates are linted with
`--features grpc` in addition to the existing `flex-odbc` and
`flex-odbc-test-harness` feature lints.

## Expected outcomes

These are tier outcomes, not captured scenarios.

| Tier | Command | Expected |
| --- | --- | --- |
| Mock gRPC mode | `--test grpc_fixture` | lifecycle green with report+pid; one listening line; credential usage errors; the SQLSTATE switch honored |
| Harness over gRPC | `cargo test -p flex-odbc-test-harness --features grpc` with env `grpc` | every non-excluded test green; replay and query goldens identical to the pipe |
| ABI over gRPC | `cargo test -p flex-odbc-abi-tests --features grpc` with env `grpc` and the pinned feature DLL | every non-excluded test green; same SQLSTATEs as the pipe |
| Cross-implementation | `--dll <feature DLL> --grpc [--replay --queries] --sidecar <sample>` | `PASS` for each sample, replay `0 failed`, queries `0 failed`, exit 0 |
| In-process gRPC | `--library --grpc [--replay --queries]` | unchanged from today |
| Pipe tiers | `.\scripts\test.ps1` prefix | unchanged and green |

## Acceptance

- The D3 gate is green: `cargo fmt --all -- --check`, `cargo clippy
  --workspace --all-targets -- -D warnings`, and `.\scripts\test.ps1`.
- The ABI suite and all three samples pass over gRPC with the commands above.
- Every pipe tier is still green, including the cross-implementation pipe waves
  and the pipe ABI suite.
- No baseline change: `git diff --stat test-data tools/sqlserver-baseline` is
  empty; `REQUIRED_SCENARIOS`, the golden replay set, and `PENDING_REPLAY` are
  unchanged.
- `cargo build` without the feature still compiles no tonic, and the pipe tiers
  run without the feature.

## Pipe-only exclusions

Every existing test that cannot assert under gRPC, and why.

| Test | Pipe-only assertion | Reason |
| --- | --- | --- |
| `test-harness/tests/transport_failures.rs::transport_failures`, modes `garbage`, `garbage-after-connect`, `truncated-frame`, `zero-length-frame`, `oversized-frame` | handshake and mid-session decode failures | Pipe framing. The gRPC mock cannot emit invalid protobuf: the server SDK serializes a `Response`, and gRPC has its own framing. Split these modes into a `pipe_framing_failures` test gated off under the gRPC fixture; the rest of `transport_failures` (`close`, `bad-version`, `wrong-request-id`, `no-response-body`, `alloc-env-fail`, `die-after-*`, the wrong-body modes) runs on both. |
| `test-harness/tests/ipc_deadline.rs::blocked_frame_write_is_bounded_by_the_deadline` | a blocked pipe write is bounded and the child is killed and reaped | Uses `stall-after-alloc-connect`, a pipe framing behavior, and asserts `process_exited`. |
| `test-harness/tests/ipc_deadline.rs::hung_sidecar_times_out_and_later_calls_fail_fast` | kill and reap, then a dead transport fails fast with `08001` | Slice 2 fixes the fates: pipe expiry kills and reaps the session and later calls fail fast; gRPC expiry cancels the RPC and keeps the session, so later calls do not fail fast. |
| `test-harness/tests/ipc_deadline.rs::freeing_the_environment_reaps_a_wrapper_tree` | `cmd /c` grandchild reaped by the Job Object | The per-environment Job Object and wrapper tree are pipe supervisor behavior; gRPC has no local process supervisor. |
| `test-harness/tests/ipc_deadline.rs::query_timeout_expiry_reports_hyt00_on_the_statement` | `process_exited(pid)` | The `HYT00` and elapsed assertions are portable; only the child-death assertion is pipe-only. Gate that assertion on the pipe transport, keep the rest. |
| `test-harness/tests/ipc_deadline.rs::login_timeout_expiry_reports_hyt00_on_the_connection` | `process_exited(pid)` | Same: keep the `HYT00` and elapsed assertions. |
| `test-harness/tests/ipc_deadline.rs::connection_timeout_catalog_reports_hyt01_on_the_statement` | `process_exited(pid)` | Same: keep the `HYT01` assertion. |
| `test-harness/tests/ipc_deadline.rs::connection_timeout_info_reports_hyt01_on_the_connection` | `process_exited(pid)` | Same: keep the `HYT01` assertion. |
| `sdk/abi-tests/tests/auth_abi.rs::cancel_handle_interrupts_a_hung_connect_through_the_dll` | the `request cancel` report line count | The gRPC server SDK intercepts `CancelRequest` before the handler, so the mock never logs `request cancel`. The host-side behavior (one cancel, `HY008`, idle no-op) is covered by `grpc_conformance::per_request_timeout_keeps_the_session_alive` and the server SDK's own cancel tests. |

`slow_reply_within_the_deadline_succeeds`, the three ABI timeout tests, and
`auth_config_expiry_reports_hyt00_via_diag_rec` stay in the gRPC tier: they
assert only the SQLSTATE and elapsed time, both of which the gRPC fixture
preserves.

## Replay plan

- `DriverApi` methods needed: none. No SQL Server baseline scenario is added, so
  no P/Invoke wrapper or `ScenarioContext` change is needed.
- Replay test location and scenario filter: not applicable. No
  `ScenarioDefinition` is added; `REQUIRED_SCENARIOS`, the golden
  `replayable_scenarios_are_the_expected_set`, and the `PENDING_REPLAY` table
  are unchanged. The SQL Server baseline tool is not run.
- `PENDING_REPLAY` entries this spec adds or removes: none. There is no new
  flex/portable scenario, so the "replayed green or pending with a reason" rule
  is satisfied vacuously.
- Assertions: `step_matches` is not used. The tests assert return codes,
  SQLSTATEs and their handle type, elapsed-time bounds, process liveness,
  registry values, report lines, and the CLI's output and exit code.
- Outcome for every case: red before the coder implements the slice, green
  after. No case is classified `replay: flex` or `portability: portable`; every
  case is a host test, so its replay class is `n/a`.

## Deferred / pending

- **Cancel report evidence.** `MOCK_SIDECAR_MODE=cancel-hang` over gRPC cannot
  produce the `request cancel` report line because the server SDK intercepts the
  cancel before the handler. Restoring parity needs a cancel observer on
  `flex-odbc-server`; it is out of scope for this slice. Record it in
  `docs/archive/deferred.md` with the exclusion table as the reason.
- **One child per environment.** The fixture spawns one child per accepted
  connection, so the pid invariant depends on the host using one TCP connection
  per channel. The first green `process_lifecycle` run confirms it; if it fails,
  the fixture must proxy a second accepted connection to the same child rather
  than spawn another.
- **`supports_cancel` is always true over gRPC.** The server SDK sets it in the
  hello reply. This is documented, not gated; the `HYC00` no-support path stays
  covered by the `sdk/src/odbc/ffi/cancel.rs` unit tests.
- **`MOCK_SIDECAR_MODE=close`** relies on the forwarder failing the accepted
  connection when the child exits before printing its listening line. The
  handshake loop in `transport_failures` covers it; the forwarder's bounded
  wait must not hang.
- **No other `MOCK_SIDECAR_*` mode is unexpressible over gRPC.** The
  request-level modes, including the auth modes and the targeted hangs, are
  reused unchanged.

## Conflicts / pending

- No reference or capture conflict: this slice adds no ODBC behavior and no
  baseline scenario.
- Implementation dependencies the coder must supply before these tests go
  green: the mock's `--grpc` mode; the `FLEX_ODBC_TEST_TRANSPORT` fixture with
  its forwarder and PKI; the `flex-odbc-test-support` and `flex-odbc-abi-tests`
  `grpc` features; the `--grpc --sidecar` cross-implementation path; and the
  script/CI tiers.
- The frozen sections of `docs/test-specs/phase-7/grpc-only-transport.md` are
  not edited; only the slice-3 bullet list gains a pointer to this spec.
