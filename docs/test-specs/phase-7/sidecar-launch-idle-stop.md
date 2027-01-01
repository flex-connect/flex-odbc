# Host-launched sidecar with idle stop ("auto-spin") (Phase 7)

> **Superseded (2026-12-16):** the fixed-endpoint parts of this spec — the
> required loopback `TransportEndpoint`, `LaunchRequiresLoopback`, the
> endpoint-keyed launcher entry, and the fixed-port ABI fixture — are
> superseded by
> [`sidecar-launch-random-port.md`](sidecar-launch-random-port.md) (ADR 0021
> decision 8). The spawn, idle-stop, relaunch, and failure-mapping rules here
> remain in force where the new spec does not restate them.
>
> **Superseded (2026-12-20):** the inherited-stderr statements — the
> `docs/developer/grpc-deployment.md` quote below, the **Spawn** rule ("stdout and stderr
> are inherited"), the `sdk/src/platform.rs` API contract for `spawn_child`,
> the `spawn_child_inherits_the_standard_handles` platform-test line, and the
> "Spawn contract" expected-outcome row — are superseded by
> [`launch-failure-diagnostics.md`](launch-failure-diagnostics.md) (ADR 0032):
> stdout stays inherited; stderr is a drained, redacted, mirrored pipe.

## Reference

This is not an ODBC entrypoint, so there is no Microsoft ODBC reference page,
no SQL Server scenario, no baseline capture, no `REQUIRED_SCENARIOS` change, and
no replay. The normative sources are:

- ADR 0021 decisions 1–7 (`docs/adr/0021-sidecar-launch.md`).
- `docs/developer/grpc-deployment.md`, "Values", "Server side" (the server idle policy),
  and "Failure SQLSTATEs".
- ADR 0007 decisions 5–7 (idle close, transparent reopen, deadlines) and ADR
  0008 decisions 5 and 10 (establish-time `08001`, no inherited-handle
  bootstrap).

Verbatim from ADR 0021 decision 1 (the configuration contract):

| Value | Meaning |
|---|---|
| `SidecarLaunchExecutable` | Absolute path to the sidecar executable. Present and non-empty enables launch mode. |
| `SidecarLaunchArgs` | Optional argument text appended after the executable. Passed to the child verbatim; no shell, no expansion, no split by the host. |
| `SidecarLaunchTimeoutMs` | Optional readiness deadline in milliseconds. Absent or empty is `10000`; `0` disables the deadline; a negative or non-numeric value is unusable. |
| `SidecarIdleTimeoutMs` | Optional idle-stop grace in milliseconds. Absent or empty is `300000`; `0` disables the idle stop; a negative or non-numeric value is unusable. It does not enable launch mode by itself. |

Verbatim from ADR 0021 decision 1 (present-but-unusable, `IM001` on the connect
entrypoints, host-only environment):

- `SidecarLaunchExecutable` is absolute, exists, and is a file;
- `TransportEndpoint` is loopback (`localhost`, `127.0.0.1`, or `::1`);
- `SidecarLaunchTimeoutMs` parses if present;
- `SidecarIdleTimeoutMs` parses if present;
- `SidecarLaunchArgs`, if present, is a single string.

Verbatim from ADR 0021 decision 4 (failure mapping; no new SQLSTATE):

| Condition | Result |
|---|---|
| No launch values | Operator-started behavior, unchanged. |
| Launch values present but unusable (relative/missing executable, non-loopback endpoint, unparseable timeout) | Host-only environment; `IM001` on the connect entrypoints. |
| Spawn fails (access denied, not executable) | Host-only environment; `IM001` on the connect entrypoints, with the OS error on stderr. |
| Child exits before readiness, or the readiness deadline expires | Environment allocation fails, like today's channel or handshake failure; details on stderr because no handle exists. |
| Child exits after the session is established | `08S01`, transport down, as today. |
| Child exits during `free_env` teardown | Ignored. |
| Idle stop with no connected connection | Not a failure. The next sidecar-backed call relaunches and reopens; a failed relaunch uses the rows above. |
| Idle stop while a connection is connected | Cannot occur: the timer requires zero connected connections. |

Verbatim from ADR 0021 decision 3 (spawn, step 3) and decision 5 (security
boundaries):

> 3. Assign the child to the process-wide kill-on-close Job Object
>    (`platform::keep_child_on_host_exit`, the helper the setup provider already
>    uses). A nesting refusal is reported and is not fatal, matching the setup
>    provider's behavior.

> - The process tree is bounded: the Job Object's
>   `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` kills the sidecar and its descendants
>   when the host exits, and the idle stop terminates it explicitly.
>   The host does not loop on respawn, so a crashing executable cannot become a
>   fork bomb.

Verbatim from `docs/developer/grpc-deployment.md`, "Host-launched sidecar" (spawn and
readiness):

> - **Spawn and readiness.** The executable is quoted as the first command-line
>   token and the configured args plus the host's bind and material flags are
>   appended; the host environment is
>   inherited, the child's current directory is the executable's directory,
>   stdin is the launch-material pipe (stdout and stderr are inherited), and the
>   child joins the process-wide kill-on-close Job Object so it dies with the
>   host. A nesting refusal is reported on stderr and is not fatal.

## Behavior rule

**Launch mode.** Enabled only by a present, non-empty `SidecarLaunchExecutable` naming an
absolute existing file. `SidecarLaunchArgs` is one verbatim string: the host
never invokes a shell, never expands `%VAR%`, and never splits it.
`SidecarLaunchTimeoutMs` is the readiness deadline (absent/empty `10000`, `0`
disables). `SidecarIdleTimeoutMs` is the idle-stop grace (absent/empty
`300000`, `0` disables) and is read only in launch mode: without
`SidecarLaunchExecutable` it has no effect and cannot make a key unusable. A key with
`SidecarLaunchExecutable` must also have a loopback `TransportEndpoint` and parse both
timeouts (and `SidecarLaunchArgs` must be a string), or it is
present-but-unusable: the environment is host-only and the connect entrypoints
report `IM001`. A key with only `SidecarLaunchExecutable` is *present* configuration, so its
missing required values (`ProtocolType`, `TransportEndpoint`) report
`IM001`, never `IM002`.
`SidecarCommand`, `TransportType`, and `IpcTimeoutMs` stay unread and inert; a
key carrying only those stays `IM002`.

**Spawn.** At the first environment allocation that needs the launched server
(and only after the launch values validate), the host creates the child with
the executable quoted as the first command-line token and `SidecarLaunchArgs`
appended verbatim; the host environment is inherited; the child's current
directory is the executable's directory; stdin is a pipe carrying the launch
material (the host closes its write end after the framed payload), while stdout
and stderr are inherited; the child is created with the `CREATE_NO_WINDOW`
creation flag (`0x08000000`), so no console window is created for the child
(a GUI host such as `odbcad32.exe` or ODBC Test launching a console sidecar
such as `java.exe` gets no console window); the child is assigned
to the process-wide kill-on-close Job Object through
`platform::keep_child_on_host_exit`, and a nesting refusal is reported on
stderr and is not fatal. The host terminates and reaps the child on every path
that ends its life (launch failure, idle stop, host exit via the job).

**Launcher registry.** One entry per driver key and endpoint, process-wide, so
one launched process serves every environment of that key. The registry lock is
never held across spawn, dial, I/O, or channel work. The dial retries only
connection-level failures (connection refused/reset, or a TLS handshake that
fails before the peer is ready) under `SidecarLaunchTimeoutMs`; it stops
retrying as soon as the child exits, and it fails a TLS trust or authentication
rejection immediately (no retry). The `hello`/`alloc_env` handshake then runs
under its existing 30-second host constant (`ENV_HANDSHAKE_TIMEOUT`).

**Environment free.** `SQLFreeHandle(SQL_HANDLE_ENV)` sends the best-effort
`free_env` and closes the channel; it does **not** stop the child. The child's
lifetime is the idle rule.

**Idle stop.** When no connection under any environment that shares the process
is connected for `SidecarIdleTimeoutMs`, the host closes every open channel of
that entry (best effort, **no** `free_env`), terminates and reaps the child,
and records the process gone. The timer is armed at spawn, re-armed when the
last connected connection disconnects (or its environment is freed), and any
new connection cancels it. The stop uses the existing channel idle condition —
no request in flight and no connected connection (`Channel`'s `in_flight` and
`connected`) — applied to every channel of the entry; no second notion of idle
is introduced. A zero value disables the stop, so the process lives until the
host-exit Job Object closes; the host-exit ABI tests below prove that a normal
host exit and a `TerminateProcess` both end the child. The existing per-channel
`TransportIdleTimeoutMs` close is independent: the process outlives a channel
close, and the transparent reopen re-dials the same child while it is alive.

**Relaunch.** After an idle stop the next sidecar-backed call — an environment
allocation, `SQLConnect`, or `SQLDriverConnect` — relaunches the child under the
same launch values and reopens the channel; environment handles stay valid and
the existing reopen path re-allocates every disconnected DBC. The relaunch is
bounded by `SidecarLaunchTimeoutMs` and reports the decision-4 mapping on
failure. A crash or early exit of a live process is **not** respawned under an
existing environment: calls fail `08S01` and the transport is down, exactly as
today; a new environment may launch a replacement (an exited child is reaped
before the replacement is spawned).

**Failure mapping.** No new SQLSTATE. A launch failure is never a statement
data error. The decision-4 table above is the whole mapping; a local
configuration defect (`IM001`) is never `08001`.

## API contract

### `sdk/src/config.rs`

- New constants: `REGISTRY_SIDECAR_LAUNCH` (`"SidecarLaunchExecutable"`),
  `REGISTRY_SIDECAR_LAUNCH_ARGS` (`"SidecarLaunchArgs"`),
  `REGISTRY_SIDECAR_LAUNCH_TIMEOUT` (`"SidecarLaunchTimeoutMs"`),
  `REGISTRY_SIDECAR_IDLE_TIMEOUT` (`"SidecarIdleTimeoutMs"`),
  `DEFAULT_SIDECAR_LAUNCH_TIMEOUT` (10 s), `DEFAULT_SIDECAR_IDLE_TIMEOUT`
  (300 s), and `PROPERTY_SIDECAR_LAUNCH*` diagnostic names.
- `RegistryValues` gains the four raw strings; `read_registry` reads them.
- `DriverConfig` gains:
  - `sidecar_launch: Option<PathBuf>`,
  - `sidecar_launch_args: Option<String>`,
  - `sidecar_launch_timeout: Option<Duration>`,
  - `sidecar_idle_timeout: Option<Duration>`,
  - `driver_key: String` (the resolved registry key path, for the launcher key).
  The `Option<Duration>` shape is defended: `None` is "disabled" (the value
  `0`), `Some(default)` is absent/empty, exactly like `transport_idle_timeout`.
  Without `sidecar_launch`, all four launch fields are `None` and the raw values
  are never parsed. `sidecar_launch` is part of
  `RegistryValues::has_any_connection_value`, so a launch-only key is present
  configuration.
- `DriverConfig::resolve` validates the executable (absolute, exists, is a
  file), keeps `SidecarLaunchArgs` verbatim, and parses both timeouts with a
  shared `parse_launch_timeout(property, raw, default)` helper.
- New `ConfigError` variants, all classified `IM001` in
  `ConfigError::sql_state` (the match is exhaustive, so the mapping is forced):
  - `InvalidLaunchPath { value: String, reason: &'static str }`,
  - `InvalidLaunchTimeout { property: &'static str, value: String }`,
  - `LaunchRequiresLoopback { endpoint: String }`.
  A non-string `SidecarLaunchArgs` is the existing `RegistryType` (`IM001`).

### `sdk/src/transport.rs`

- `GrpcClientPlan` gains `launch: Option<LaunchPlan>`.
- `pub struct LaunchPlan { pub key: LaunchKey, pub executable: PathBuf,
  pub args: Option<String>, pub launch_timeout: Option<Duration>,
  pub idle_timeout: Option<Duration> }`, built in `build_grpc_client_plan`
  after `classify_endpoint`: a launch value with `!classification.loopback` is
  `LaunchRequiresLoopback`. This is the one place the loopback rule (including
  the `localhost` resolution rule) already lives, so launch mode reuses it
  instead of adding a second classification.

### `sdk/src/platform.rs`

- `pub fn spawn_child(program: &Path, args: Option<&str>) -> Result<(Child, ChildStdin), PlatformError>`:
  builds `"<program>"` plus one space plus `args` verbatim, sets
  `current_dir(program.parent())`, sets the `CREATE_NO_WINDOW` creation flag
  (`0x08000000`) so no console window is created for the child, pipes stdin
  (returning the write end for the launch material), inherits stdout and
  stderr, and spawns. No shell, no `CommandLineToArgvW` split, no expansion.
- `pub fn terminate_child(child: &mut Child)`: `kill()` then `wait()`, errors
  swallowed, idempotent (reap).
- `pub fn child_exited(child: &mut Child) -> bool`: `try_wait` (also reaps).
- `keep_child_on_host_exit` is reused unchanged; its `Err` is reported on
  stderr and not fatal.

### `sdk/src/launcher.rs` (new)

- `pub struct LaunchKey { pub driver: String, pub host: String, pub port: u16 }`
  (`Hash`, `Eq`).
- `struct LaunchedSidecar`: the child (`Mutex<Option<Child>>`), the state
  (`Running`/`Gone`), the per-entry idle thread and its `Condvar`, the
  registered channels (`Mutex<Vec<Weak<Channel>>>`), and a connected count.
- `pub fn acquire(plan: &GrpcClientPlan) -> Result<Arc<Sidecar>, SidecarError>`:
  look up or insert the entry under the registry lock, release the lock, then
  spawn-if-needed (reaping an exited child first) and dial with retry under the
  launch deadline. `Environment::establish_sidecar` and
  `Environment::reopen` call this instead of `Sidecar::connect_grpc` when
  `plan.launch.is_some()`.
- `pub fn release(key: &LaunchKey)` (env free/drop), `register_channel(key,
  Weak<Channel>)`, `connection_opened(key)`, `connection_closed(key)`: the
  last three are called from `Environment::connection_connected` /
  `connection_disconnected` and from channel install/reopen; `request_completed`
  is called from `Channel::complete` through a registered observer.
- The idle thread per entry: armed at spawn, cancelled on `connection_opened`,
  re-armed on the last `connection_closed`, `release`, and `request_completed`;
  at expiry it checks the connected count is zero and every registered channel
  reports the existing idle condition, then closes each channel
  (`Channel::close_for_process_stop`), terminates and reaps the child, and sets
  `Gone`. A busy channel defers the stop until its next completion.
- Any launch failure after spawn terminates and reaps the child and records the
  entry `Gone`, so the next attempt spawns fresh.
- `#[cfg(not(windows))]` stub that is never reached (the host is Windows-only).

### `sdk/src/odbc/handles/channel.rs`

- `pub(super) fn is_idle(&self) -> bool`: `in_flight == 0 && connected == 0`
  (the predicate `idle_deadline` already uses).
- `pub(super) fn close_for_process_stop(&self)`: stop and join the idle thread
  **without** setting `stopping`, take the open sidecar without `free_env`,
  shut it down, and leave the state `IdleClosed` with the plan retained so the
  existing reopen path can re-dial. (Unlike `stop_and_take`, which makes the
  channel `Dead` for `SQLFreeHandle(ENV)`.)
- `Channel::complete`, `connection_connected`, `connection_disconnected` notify
  the registered launcher observer after updating their counters.

### `sdk/src/odbc/handles/env.rs`

- `establish_sidecar`: after `grpc_client_plan`, call `launcher::acquire` in
  launch mode; keep every existing mapping (`Config` → `IM001`,
  transport/TLS → `08001`, handshake `Server` → `HY000`, `Rejected` → allocation
  error). A launch readiness/early-exit failure is an allocation error (no
  handle; details on stderr).
- `install_sidecar`: register the channel with the launcher entry.
- `acquire`/`ensure_sidecar` (the entrypoint-facing path): an `IdleClosed`
  channel hands the caller the retained plan, so `reopen` in launch mode calls
  `launcher::acquire` (relaunch if `Gone`) instead of
  `Sidecar::connect_grpc`, then runs the existing handshake,
  `restore_connections`, and `finish_reopen`. `ensure_sidecar` therefore
  relaunches on the next `SQLConnect`/`SQLDriverConnect` without any new
  entrypoint logic.
- `dissolve` and `Drop`: call `launcher::release` exactly once, before the
  early return for a channel that is already closed/dead.
- `connection_connected`/`connection_disconnected`: forward to the channel as
  today; the channel forwards to the launcher.

## Test plan

All test code lives under `sdk/`, which the tester role does not edit; the coder
writes these tests against this spec. Everything is `#[cfg(windows)]`.

### Config unit tests (`sdk/src/config.rs`, `tests` module)

- `launch_absent_is_off` — no `SidecarLaunchExecutable`: all four launch fields `None`;
  the key loads.
- `launch_empty_is_off` — `SidecarLaunchExecutable=""` (and `"   "`): launch off; args and
  both timeouts inert.
- `launch_relative_path_is_im001` — `sidecar.exe`, `.\sidecar.exe`,
  `C:relative\sidecar.exe`: `InvalidLaunchPath`, `IM001`.
- `launch_missing_file_is_im001` — absolute path that does not exist.
- `launch_directory_is_im001` — an absolute existing directory.
- `launch_accepts_an_absolute_existing_file` — the path is stored unchanged.
- `launch_args_are_kept_verbatim` — `--bind 127.0.0.1:8443 --flag "a b" & x`
  stored exactly, one string, no split.
- `launch_args_non_string_is_im001` — a `REG_DWORD` `SidecarLaunchArgs`:
  `RegistryType`, `IM001`.
- `launch_timeout_absent_or_empty_is_10s` — absent and `""` both
  `Some(10 s)`.
- `launch_timeout_zero_disables` — `0` is `None`.
- `launch_timeout_negative_or_non_numeric_is_im001` — `-1`, `abc`, `1.5`, and a
  `u64` overflow: `InvalidLaunchTimeout`, `IM001`.
- `idle_timeout_absent_or_empty_is_300s` — absent and `""` both `Some(300 s)`.
- `idle_timeout_zero_disables` — `0` is `None`.
- `idle_timeout_negative_or_non_numeric_is_im001` — same shapes as the launch
  timeout.
- `idle_timeout_without_launch_is_inert` — `SidecarIdleTimeoutMs=abc` and no
  `SidecarLaunchExecutable`: loads, field `None`.
- `launch_timeout_without_launch_is_inert` — `SidecarLaunchTimeoutMs=abc` and no
  `SidecarLaunchExecutable`: loads, field `None`.
- `launch_requires_a_loopback_endpoint` — `https://203.0.113.10:443` with mTLS:
  `LaunchRequiresLoopback`, `IM001`; `https://127.0.0.1:8443` and
  `https://[::1]:8443` are accepted.
- `retired_names_do_not_enable_launch` — `SidecarCommand` naming an existing
  executable, plus `TransportType` and `IpcTimeoutMs`: launch `None`, key loads.
- `launch_only_key_is_im001_not_im002` — only `SidecarLaunchExecutable`: present
  configuration, so the missing required value (`ProtocolType`/`TransportEndpoint`)
  is `MissingRegistryValue`, `IM001`.
- `launch_loopback_still_requires_a_credential` — loopback launch with no token
  and no client identity: `LoopbackCredentialRequired`, `IM001`.

### Platform test (`sdk/src/platform.rs`, `tests` module)

- `spawn_child_quotes_the_program_and_keeps_args_verbatim` — copy the test
  executable into a temp directory whose name contains a space; spawn it with
  an argument string containing spaces, quotes, and `&`; an `#[ignore]` child
  helper in the same test binary records `current_dir` and `args_os` to a file
  named by an inherited environment variable; assert the executable resolved,
  the argument tail is byte-identical, and the cwd is the executable's
  directory.
- `spawn_child_inherits_the_standard_handles` — the same child helper records
  the three `GetStdHandle` values; assert stdin is the spawn's pipe, stdout and
  stderr are non-null and equal to the parent's inherited handles, and no
  stdout/stderr pipe was created.
- `spawn_child_creates_no_console_window` — the same probe child records
  `GetConsoleWindow() == null` (or an equivalent observable check that no
  console window exists); the test asserts the recorded value proves the child
  has no console window, so a GUI host launching a console sidecar creates no
  console window.
- `terminate_child_kills_and_reaps` — a long-lived child (`cmd /c ping -n 30
  127.0.0.1`); `terminate_child`; `child_exited` is true and the process handle
  is released.
- `a_spawned_child_joins_the_host_job` — the existing test stays; assert a
  nesting refusal is returned as `Err` and is not fatal at the call site.

### ABI tests (`sdk/abi-tests/tests/launch.rs`)

Fixture and mock changes the coder must make:

- `crates/flex-odbc-test-support/src/driver_config.rs`:
  - `DriverConfigFixture::launch_mode(executable: &Path, launch_args: &str)`:
    mint material and write it (reuse `Material::generate`/`write_material`),
    pick a free loopback port (bind `127.0.0.1:0`, read the port, drop the
    listener; retry the whole fixture up to three times on a port race), write
    `ProtocolType=protobuf`, `TransportEndpoint=https://127.0.0.1:<port>`,
    `TransportTlsServerName=localhost`, `TransportTokenFile=<token>`,
    `SidecarLaunchExecutable=<executable>`, `SidecarLaunchArgs=<launch_args>`, and
    install `DllTrustRootsGuard` exactly as `start_forwarder` does when
    `FLEX_ODBC_DLL` is set. It starts **no** child. It exposes `port()`,
    `token_path()`, `server_certificate()`, and `set_timeouts(launch_ms,
    idle_ms)`.
  - `registry_value_name` gains `"sidecar.launch"`, `"sidecar.launch_args"`,
    `"sidecar.launch_timeout_ms"`, `"sidecar.idle_timeout_ms"`.
  - helpers `free_loopback_port() -> u16`, `launch_args_for(port, cert, key,
    token, bind) -> String` (quoted paths), `port_is_open(port) -> bool`, and
    `wait_for_port(port, open, timeout)`.
- Mock: no new flags. The launch arguments are the existing `--tls-cert`,
  `--tls-key`, `--bind 127.0.0.1:<port>`, `--token-file` (no
  `--exit-on-free-env`, so the process survives `free_env`). `MOCK_SIDECAR_MODE`
  is read from the inherited environment, which also proves the inheritance
  rule. The launch-count test uses a test-only wrapper executable
  (`%SystemRoot%\System32\cmd.exe` with `/c echo x >> "<marker>" & "<mock>"
  <flags>`) to count spawns; that is test configuration, not a host shell.

Tests:

- `launch_success_allocates_and_connects` — env and DBC allocate, `SQLConnect`
  succeeds, the endpoint is listening.
- `launch_missing_executable_is_host_only_im001` — env allocates, DBC
  allocates; `SQLConnect` and `SQLDriverConnect` return `SQL_ERROR` with
  `IM001`.
- `launch_spawn_failure_is_host_only_im001` — `SidecarLaunchExecutable` names an existing
  non-executable file: same result, OS error on stderr.
- `launch_readiness_timeout_fails_allocation` — the child runs but binds another
  port; `SidecarLaunchTimeoutMs=1000`: `SQLAllocHandle(ENV)` is `SQL_ERROR` with
  a null output handle, elapsed ≥ 1000 ms and < 10 s; the child is gone.
- `launch_early_exit_fails_allocation_promptly` — the child exits before
  listening (missing TLS material); allocation is `SQL_ERROR`, null handle,
  elapsed well under a 30 s launch timeout.
- `launch_shared_process_serves_two_environments_once` — two environments under
  the same key both allocate and connect; the launch marker has exactly one
  line.
- `launch_idle_stop_after_last_disconnect` — `SidecarIdleTimeoutMs=2000`:
  connect, `SQLDisconnect`; the endpoint is still open at +500 ms and refuses
  within 15 s.
- `launch_connected_but_idle_holds_channel_and_process` —
  `TransportIdleTimeoutMs=1000`, `SidecarIdleTimeoutMs=800`: connect, wait
  three idle timeouts; the connection still executes a request and the endpoint
  is open; `SQLDisconnect`; the channel and the process both close.
- `launch_relaunch_after_idle_stop_reopens_the_channel` — after an idle stop,
  `SQLConnect` on the existing DBC succeeds and the endpoint is listening
  again; a second environment allocation also succeeds.
- `launch_env_free_does_not_stop_the_child` — `SidecarIdleTimeoutMs=5000`:
  `SQLFreeHandle(ENV)` (after the DBC); the endpoint is open at +200 ms; it
  refuses within 20 s.
- `launch_crash_is_not_respawned_under_the_environment` —
  `MOCK_SIDECAR_MODE=die-after-connect`: connect, then `SQLExecDirect` fails
  `08S01`; the endpoint stays closed; a new environment allocation succeeds and
  relaunches a replacement.
- `launch_zero_idle_timeout_keeps_the_child` — `SidecarIdleTimeoutMs=0`,
  `TransportIdleTimeoutMs=500`: connect, `SQLDisconnect`, wait 3 s; the
  endpoint is still open (no idle stop). The child's lifetime is then the test
  process; the host-exit tests below prove the Job Object kill-on-close rule
  explicitly.

Host-exit tests (the launched child must not outlive its host process; the
current random-port fixture `DriverConfigFixture::launch_mode` and
`LAUNCH_ARGS_TEMPLATE` from `sidecar-launch-random-port.md` are used, and the
host-exit Job Object rule is unchanged by that spec):

- `launch_host_exit_kills_the_sidecar` — normal host exit. The parent creates a
  launch-mode fixture with `SidecarIdleTimeoutMs=0` (so the idle stop cannot be
  the cause), sets `MOCK_SIDECAR_PIDFILE` to `<fixture.dir()>/sidecar.pid` and
  the helper's ready/stop file paths, and spawns the helper process. The helper
  allocates ENV + DBC and `SQLConnect`s to `mock`, writes the ready file, and
  waits for the stop file; the parent waits for readiness, reads the sidecar
  pid and port, asserts the sidecar is alive, creates the stop file, waits for
  the helper to exit normally (exit 0), then asserts the sidecar process exits
  within 15 s and the port closes within 15 s.
- `launch_host_terminate_kills_the_sidecar` — `TerminateProcess`. The same
  setup; the parent calls `Child::kill()` (TerminateProcess on Windows) and
  reaps the helper, then asserts the sidecar process exits within 15 s and the
  port closes within 15 s.
- `host_exit_helper` — the `#[ignore]` helper test re-exec'd by the two tests;
  it returns immediately unless `FLEX_ODBC_HOST_EXIT_READY_FILE` is set. It
  loads the DLL, allocates ENV + DBC, `SQLConnect`s to `mock`, writes the ready
  file, polls for `FLEX_ODBC_HOST_EXIT_STOP_FILE` (bounded at 60 s), and
  returns normally without freeing the handles (the process exit is the host
  exit).

Helper mechanism and observation: re-exec the same ABI test binary with
`--ignored --exact host_exit_helper` (the `platform.rs` `spawn_child_probe`
pattern); no new binary target and no `sdk/abi-tests/Cargo.toml` change is
needed (`Child::kill()` is `TerminateProcess` on Windows, and cleanup uses
`taskkill /F /PID`). The parent creates the launch-mode fixture, which sets
`FLEX_ODBC_ODBCINST_ROOT` and `FLEX_ODBC_ODBCINI_ROOT` in its environment; the
helper inherits those overrides and `FLEX_ODBC_DLL`, so it reads the same
driver key and loads the same DLL. The parent sets `MOCK_SIDECAR_PIDFILE`,
`FLEX_ODBC_HOST_EXIT_READY_FILE`, and `FLEX_ODBC_HOST_EXIT_STOP_FILE` in its
environment before spawning the helper, which inherits them. Readiness is the
helper's ready file (written after `SQLConnect` succeeds); the sidecar pid
comes from the mock's `MOCK_SIDECAR_PIDFILE` and the port from the fixture's
`--bind-port-file` (`wait_for_bound_ports`), both black-box observations. The
parent asserts `process_is_running(pid)` and `port_is_open(port)` before the
host exit. Every wait is bounded: readiness 15 s (also polling
`child.try_wait()` so an early helper failure is reported with its exit
status), helper exit 10 s, sidecar exit and port close 15 s, helper self-wait
60 s. A drop guard kills and reaps the helper if it is still running and
best-effort terminates the sidecar pid (`taskkill /F /PID <pid>`) if it is
still alive after a failure, so a regression cannot leak a process; the fixture
then drops and deletes the registry tree and temp directory.

## Expected outcomes

| Case | Action | Allocation / connect result | Process / channel state |
|---|---|---|---|
| Launch absent | load the key | loads; launch fields `None` | no child |
| Launch empty | load the key | loads; launch off | no child |
| Relative executable | load the key | `IM001` (`InvalidLaunchPath`) | no child |
| Missing executable (config) | load the key | `IM001` (`InvalidLaunchPath`) | no child |
| Directory executable | load the key | `IM001` (`InvalidLaunchPath`) | no child |
| Absolute existing executable | load the key | loads; path stored | no child |
| Args with spaces/quotes | load the key | loads; string verbatim | no child |
| Non-string args | load the key | `IM001` (`RegistryType`) | no child |
| Launch timeout absent/empty | load the key | `Some(10 s)` | no child |
| Launch timeout `0` | load the key | `None` (disabled) | no child |
| Launch timeout bad | load the key | `IM001` (`InvalidLaunchTimeout`) | no child |
| Idle timeout absent/empty | load the key | `Some(300 s)` | no child |
| Idle timeout `0` | load the key | `None` (disabled) | no child |
| Idle timeout bad | load the key | `IM001` (`InvalidLaunchTimeout`) | no child |
| Idle timeout without launch | load the key | loads; value inert | no child |
| Launch timeout without launch | load the key | loads; value inert | no child |
| Non-loopback endpoint with launch | load + plan | `IM001` (`LaunchRequiresLoopback`) | no child |
| `127.0.0.1` / `[::1]` endpoint | load + plan | plan carries `LaunchPlan` | no child |
| Retired names with launch absent | load the key | loads; launch `None` | no child |
| Launch-only key | load the key | `IM001` (missing required value) | no child |
| Loopback launch, no credential | load + plan | `IM001` (`LoopbackCredentialRequired`) | no child |
| Spawn contract | `spawn_child` | spawn succeeds from a spaced path | argv verbatim, cwd = exe dir, stdin pipe, stdout/stderr inherited, no console window, job member |
| Terminate | `terminate_child` | reaped | process gone |
| Success | ENV + DBC + `SQLConnect` | `SQL_SUCCESS` | one child, one channel open, connected |
| Missing executable (ABI) | ENV + DBC + connect | `SQL_ERROR`/`IM001` | host-only, no child |
| Spawn failure | ENV + DBC + connect | `SQL_ERROR`/`IM001` | host-only, no child |
| Readiness timeout | `SQLAllocHandle(ENV)` | `SQL_ERROR`, null handle | child terminated and reaped |
| Early exit | `SQLAllocHandle(ENV)` | `SQL_ERROR`, null handle | child already exited, reaped |
| Two environments | two ENV + DBC + connect | both `SQL_SUCCESS` | one child, two channels |
| Idle stop after disconnect | connect, disconnect, wait | no failure | channels closed, child gone |
| Connected but idle | connect, wait 3× timeouts | connection still usable | channel open, child alive |
| Disconnect after idle hold | `SQLDisconnect`, wait | no failure | channel closed, child gone |
| Relaunch | `SQLConnect` / new ENV after stop | `SQL_SUCCESS` | one new child, channel reopened |
| Env free, no stop | `SQLFreeHandle(ENV)`, wait | no failure | channel closed; child alive until the idle stop |
| Crash after session | connect, then execute | `08S01` on the execute | child gone, no relaunch under that env; a new env relaunches |
| Zero idle timeout | connect, disconnect, wait | no failure | child lives (job-only lifetime) |
| Host normal exit | helper ENV + DBC + connect, then normal exit | helper exit 0 | sidecar exits within 15 s; port closes |
| Host TerminateProcess | helper ENV + DBC + connect, then `TerminateProcess` | helper terminated | sidecar exits within 15 s; port closes |

## Replay plan

- No ODBC call is replayed: these are host lifecycle and configuration tests,
  not function baselines. No `DriverApi` method, no scenario filter, no
  `PENDING_REPLAY` entry, no `step_matches`.
- Every test above is a native Rust test; all of them live under `sdk/`, which
  the tester role does not edit. The coder writes them from this spec.
- Prerequisites (the ABI tests load a DLL and a mock from `target/`):
  `cargo build -q -p flex-odbc --features test-trust-roots --target-dir target\test-dll`;
  `cargo build -q -p flex-odbc-test-harness`;
  `$env:FLEX_ODBC_DLL = "$PWD\target\test-dll\debug\flex_odbc.dll"`.
- Commands:
  `cargo test -q -p flex-odbc --lib -- --test-threads=1` (config and platform);
  `cargo test -q -p flex-odbc-abi-tests --test launch -- --test-threads=1`
  (the auto-discovered target name for `sdk/abi-tests/tests/launch.rs`);
  `.\scripts\gate.ps1` once before handoff.
- The host-exit tests are native Rust ABI tests in
  `sdk/abi-tests/tests/launch.rs`; the existing command
  `cargo test -q -p flex-odbc-abi-tests --test launch -- --test-threads=1`
  runs them. The helper is re-exec'd from the same test binary with
  `--ignored --exact host_exit_helper`, so the prerequisites and commands are
  unchanged.
- Test-only observation is black box: the child is observed through the
  endpoint (`port_is_open`), the bind-port file, and the sidecar pid
  (`MOCK_SIDECAR_PIDFILE`), never through host internals. Tests use generous
  margins (poll to 15–20 s; assert "not yet" at ≤ 500 ms against a ≥ 800 ms
  grace) so they do not depend on scheduler timing.

## Conflicts / pending

- **Allocation failure vs. today's host-only `08001`.** ADR 0021 decision 4 says
  a child exit before readiness or a readiness-deadline expiry makes
  "environment allocation fail", and `.claude/rules/odbc-behavior.md` says only
  a channel/TLS/handshake failure fails allocation. Today
  `Environment::establish_sidecar`/`finish_establish`
  (`sdk/src/odbc/handles/env.rs:117-165`) instead record `08001` and return
  `Ok(())`, so `SQLAllocHandle(ENV)` succeeds host-only. This spec follows the
  ADR row for launch readiness/early exit (`SQL_ERROR`, null handle, details on
  stderr) and leaves the existing non-launch behavior unchanged. A TLS trust or
  authentication rejection after spawn keeps the existing establish-time
  mapping (host-only, `08001`) and is not retried. The coder implements the ADR
  row; the pre-existing non-launch discrepancy is out of scope for this task.
- **`SidecarLaunchTimeoutMs=0`.** The ADR says `0` disables the deadline, which
  means a child that never binds would block the allocation indefinitely. The
  spec tests only the parse (`None`); no ABI test uses `0` for the launch
  timeout.
- **Host-exit Job Object.** The production path already assigns the launched
  child to the process-wide kill-on-close Job Object
  (`sdk/src/platform/windows.rs::keep_child_on_host_exit`, called from
  `sdk/src/launcher.rs::spawn`). The host-exit tests are expected to pass
  without a production change. If they expose a real gap (for example, a
  nesting refusal under the test runner's job), record it in
  `docs/archive/deferred/open.md` and report it to the architect; do not weaken the
  test.
- No capture, reference, or replay conflict exists.
