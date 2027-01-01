# Host-chosen random loopback port for local launch (Phase 7)

This spec supersedes the fixed-endpoint parts of
[`sidecar-launch-idle-stop.md`](sidecar-launch-idle-stop.md): the required
loopback `TransportEndpoint`, `LaunchRequiresLoopback`, the endpoint-keyed
launcher entry, and the fixed-port ABI fixture. The spawn, idle-stop,
relaunch, and failure-mapping rules of that spec remain in force except where
this spec restates them.

## Reference

This is not an ODBC entrypoint, so there is no Microsoft ODBC reference page,
no SQL Server scenario, no baseline capture, no `REQUIRED_SCENARIOS` change, and
no replay. The normative sources are:

- ADR 0021 decisions 1, 4, 6, 7, and 8 (`docs/adr/0021-sidecar-launch.md`).
- `docs/developer/grpc-deployment.md`, "Values", "Host-launched sidecar", and
  "Failure SQLSTATEs".
- ADR 0007 decisions 5-7 (idle close, transparent reopen, deadlines) and ADR
  0008 decisions 5 and 10 (establish-time `08001`, no inherited-handle
  bootstrap).

## Reference digest

### ADR 0021 decision 8 (verbatim)

> ### 8. The host chooses a random loopback port
>
> A fixed `TransportEndpoint` makes two host processes that share a driver key
> collide on the bind port, and it forces a local deployment to pin a port that
> may already be in use. In launch mode the host therefore owns the address:
>
> - It binds a loopback listener on port 0, reads the assigned port, releases
>   the listener, and substitutes the decimal port for every `{port}` in
>   `SidecarLaunchArgs`.
> - It dials `https://127.0.0.1:<port>`. A configured `TransportEndpoint` is not
>   read in launch mode. `TransportTlsServerName` still names the identity the
>   server certificate must present, so a certificate whose subject is a DNS
>   name works without pinning the address.
> - The listener is released before the child binds, so another process can take
>   the port. If the child exits before readiness, the host chooses a new port
>   and retries, bounded by `SidecarLaunchTimeoutMs` and a small attempt cap. A
>   relaunch after an idle stop chooses a new port.
> - The launcher entry is keyed by the driver key, not the endpoint; each host
>   process has its own entry and its own port, so applications do not collide.
>
> `SidecarLaunchArgs` must contain `{port}`; without it the sidecar cannot learn
> the address, so the key is present-but-unusable (`IM001`). The substitution is
> a literal replacement of the token, not shell or `%VAR%` expansion.

### ADR 0021 decision 4 failure mapping (verbatim, unchanged)

| Condition | Result |
|---|---|
| No launch values | Operator-started behavior, unchanged. |
| Launch values present but unusable (relative/missing executable, args without `{port}`, unparseable timeout, no token or client certificate) | Host-only environment; `IM001` on the connect entrypoints. |
| The chosen port is taken before the child binds | The host chooses another port and retries within the readiness deadline; the failed attempt is invisible to the application. |
| Spawn fails (access denied, not executable) | Host-only environment; `IM001` on the connect entrypoints, with the OS error on stderr. |
| Child exits before readiness, or the readiness deadline expires | Environment allocation fails, like today's channel or handshake failure; details on stderr because no handle exists. |
| Child exits after the session is established | `08S01`, transport down, as today. |
| Child exits during `free_env` teardown | Ignored. |
| Idle stop with no connected connection | Not a failure. The next sidecar-backed call relaunches and reopens; a failed relaunch uses the rows above. |
| Idle stop while a connection is connected | Cannot occur: the timer requires zero connected connections. |

### ADR 0021 decision 1 launch values and present-but-unusable rule (verbatim)

| Value | Meaning |
|---|---|
| `SidecarLaunchExecutable` | Absolute path to the sidecar executable. Present and non-empty enables launch mode. |
| `SidecarLaunchArgs` | Argument text appended after the executable. Must contain `{port}` in launch mode; the host substitutes the decimal port it chose. Otherwise passed verbatim; no shell, no variable expansion, no split by the host. |
| `SidecarLaunchTimeoutMs` | Optional readiness deadline in milliseconds. Absent or empty is `10000`; `0` disables the deadline; a negative or non-numeric value is unusable. |
| `SidecarIdleTimeoutMs` | Optional idle-stop grace in milliseconds. Absent or empty is `300000`; `0` disables the idle stop; a negative or non-numeric value is unusable. It does not enable launch mode by itself. |

> `TransportEndpoint` is required only when launch mode is off. In launch mode
> the host derives the endpoint: it chooses a free loopback port and dials
> `https://127.0.0.1:<port>`, so a configured `TransportEndpoint` is not read
> (decision 8).

A key with `SidecarLaunchExecutable` present must satisfy all of the following or it is
present-but-unusable (`IM001` on the connect entrypoints, host-only
environment):

- `SidecarLaunchExecutable` is absolute, exists, and is a file;
- `SidecarLaunchArgs` is present and contains `{port}`;
- `SidecarLaunchTimeoutMs` parses if present;
- `SidecarIdleTimeoutMs` parses if present;
- the TLS/token material satisfies the loopback credential rule (a token file
  or a client certificate pair; a loopback endpoint with neither is `IM001`).

## Behavior rule

**Launch mode.** Enabled only by a present, non-empty `SidecarLaunchExecutable` naming an
absolute existing file. Without it the key behaves exactly as today:
`TransportEndpoint` is required, parsed, and classified, and the launch values
are inert. `SidecarCommand`, `TransportType`, and `IpcTimeoutMs` stay unread.

**Endpoint is not read in launch mode.** `TransportEndpoint` is optional and is
not read at all when launch mode is on: its syntax is never validated, a remote
or malformed value is accepted and ignored, and a wrong registry type for that
one value is ignored too. It is never parsed, never classified, and never used
as the dial address. `ProtocolType`, `TransportTls*`, `TransportTokenFile`, and
`TransportIdleTimeoutMs` keep their meaning. A launch-only key is *present*
configuration, so a missing `ProtocolType` is `IM001`, never `IM002`.

**Arguments.** `SidecarLaunchArgs` is required in launch mode and must contain
the literal token `{port}`. Absent, empty, whitespace-only, or without the token
is present-but-unusable `IM001`. The text is stored and passed verbatim; the
only transformation is a literal replacement of every `{port}` with the
decimal port the host chose. There is no shell, no `%VAR%` or other expansion,
and no split by the host.

**Credentials.** In launch mode the TLS/token rule is evaluated as loopback: a
`TransportTokenFile` or a client certificate+key pair is required; neither is
`IM001`, and a half pair is `IM001`. `TransportTlsServerName` keeps its
meaning. When it is absent in launch mode the default verification name is
`127.0.0.1` (the dial host), so a certificate whose subject is a DNS name
requires the explicit name.

**Port choice.** The port is chosen per spawn: bind a loopback listener on
`127.0.0.1:0`, read the assigned port, release the listener before spawning the
child, substitute the port, and dial `https://127.0.0.1:<port>`. The launcher
entry is keyed by the driver key only; each host process has its own entry and
its own port. A live child keeps its port: a channel reopen while the child is
alive re-dials that same port and does not draw a new one.

**Retry and readiness.** The readiness dial retries only connection-level
failures (connection refused/reset, or a TLS handshake that fails before the
peer is ready) under the overall `SidecarLaunchTimeoutMs`, as today. If the
child exits before readiness, the host terminates and reaps it, chooses a NEW
port, and respawns, bounded by an attempt cap of 3 total spawn attempts AND the
overall deadline; the failed attempt is invisible to the application. A
readiness-deadline expiry with a live child fails the allocation and does not
choose a new port (the child is terminated and reaped). A spawn failure (an OS
error from process creation) is `IM001` with no retry. Ports are distinct
within one acquire and a relaunch never reuses the previous child's port (the
draw excludes them; re-draw is bounded), so the tests below are deterministic.

**Relaunch.** After an idle stop the next sidecar-backed call relaunches the
child under the same launch values with a newly chosen port and reopens the
channel at that endpoint; environment handles stay valid. A crash or early exit
of a live shared process is not respawned under an existing environment (calls
fail `08S01`); a new environment may launch a replacement.

**No wire or protocol change.** No proto field, no `PROTOCOL_VERSION` change, no
server idle-policy change, and no new SQLSTATE. `ConfigError::
LaunchRequiresLoopback` becomes unreachable and is removed with its `IM001`
match arm, because the endpoint is never classified in launch mode.

## API contract

### `sdk/src/config.rs`

- `DriverConfig.transport_endpoint` becomes `Option<TransportEndpoint>`:
  `Some` outside launch mode, `None` in launch mode. Existing non-launch tests
  adapt with `.expect(...)`; the `setup_engine` test constructor sets `Some`.
- `RegistryValues.transport_endpoint` stays `Option<String>`, but
  `read_registry` reads it **only when launch mode is off**. Determine launch
  mode first from the raw `SidecarLaunchExecutable` (trimmed, non-empty), then:
  `let transport_endpoint = if launch_on { None } else { read(...)? };`.
  A wrong registry type for `TransportEndpoint` is therefore ignored in launch
  mode and remains `RegistryType`/`IM001` outside it.
- `DriverConfig::resolve` branches before parsing the endpoint:
  1. `protocol_type` is required and must be `protobuf` (unchanged).
  2. `transport_idle_timeout` parses (both modes, unchanged).
  3. Launch mode: validate the executable (unchanged), then
     `validate_launch_args`, then both launch timeouts, then
     `validate_loopback_credentials`; set `transport_endpoint = None`.
  4. Non-launch: require and parse `TransportEndpoint`, then
     `validate_credentials(&endpoint, &grpc_auth)`; launch fields stay `None`.
  Error precedence inside launch mode is executable, args, launch timeout,
  idle timeout, credentials.
- New helper `fn validate_launch_args(raw: Option<&str>) -> Result<String,
  ConfigError>`: a non-empty value containing `{port}` is returned verbatim;
  otherwise `ConfigError::InvalidLaunchArgs { value, reason }`.
- New `ConfigError::InvalidLaunchArgs { value: String, reason: &'static str }`,
  classified `IM001` in `ConfigError::sql_state`. Remove
  `ConfigError::LaunchRequiresLoopback` and its `sql_state` arm.
- New `pub(crate) fn validate_loopback_credentials(auth: &GrpcAuthKeys) ->
  Result<(), ConfigError>` in `sdk/src/transport.rs` (called from both
  `config::resolve` and `build_grpc_client_plan`): a half pair is
  `IncompleteTlsIdentity`; a bad server name is the existing error; no token
  and no full pair is `LoopbackCredentialRequired { endpoint: "127.0.0.1" }`
  (the dial host, because no port exists yet). The existing
  `validate_credentials` keeps its non-launch behavior.
- `has_any_connection_value` still counts `SidecarLaunchExecutable`; a whitespace-only
  launch is absent (unchanged).

### `sdk/src/transport.rs`

- `LaunchPlan` keeps `{ key: LaunchKey, executable: PathBuf, args:
  Option<String>, launch_timeout: Option<Duration>, idle_timeout:
  Option<Duration> }`; `args` is `Some` in launch mode.
- `LaunchKey` becomes `pub struct LaunchKey { pub driver: String }` (`Hash`,
  `Eq`, `PartialEq`, `Debug`); drop `host` and `port`.
- `build_grpc_client_plan` branches before `classify_endpoint`:
  - Launch mode: `validate_loopback_credentials(&config.grpc_auth)?`; the
    server name is the explicit `TransportTlsServerName` (validated) or
    `"127.0.0.1"`; read the material exactly as today; return
    `GrpcClientPlan { uri_host: "127.0.0.1", port: 0, server_name, loopback:
    true, cert_pem, key_pem, token, token_property, idle_timeout:
    config.transport_idle_timeout, launch: Some(LaunchPlan { key: LaunchKey {
    driver: config.driver_key.clone() }, .. }) }`. The endpoint is never
    touched, so `LaunchRequiresLoopback` is not raised.
  - Non-launch: the existing path, unchanged, `launch: None`.
  - Factor the PEM/token reading and pair validation into one helper shared by
    both branches.
- New `impl GrpcClientPlan { pub(crate) fn for_launch_dial(&self, port: u16) ->
  GrpcClientPlan }`: a clone with `uri_host = "127.0.0.1"`, `port = port`, and
  every other field (including `server_name`, material, `idle_timeout`, and
  `launch`) unchanged. The base plan keeps the placeholder `127.0.0.1:0`; the
  launcher clones per dial, and a `Channel` that retains the base plan re-dials
  through the launcher, which supplies the live child's port.

### `sdk/src/launcher.rs`

- `LaunchKey` is the driver-key-only key above. `LaunchSpec` keeps the
  executable, args, and timeouts; add `last_port: Option<u16>` and
  `port: Option<u16>` to `EntryState` (the live child's port and the most
  recently stopped port).
- `fn choose_loopback_port(exclude: &[u16]) -> Result<u16, SidecarError>`: bind
  `127.0.0.1:0`, read `local_addr().port()`, drop the listener, and re-draw
  (bounded, for example 8 draws) when the port is in `exclude`. A bind failure
  is a local launch defect (`IM001`), not retried.
- `fn substitute_port(args: &str, port: u16) -> String`: `args.replace("{port}",
  &port.to_string())`; every occurrence, no other transformation.
- `fn spawn(spec: &LaunchSpec, port: u16) -> Result<Child, SidecarError>`: calls
  `platform::spawn_child(&spec.executable, Some(&substitute_port(args, port)))`,
  then the existing `keep_child_on_host_exit` best-effort.
- `Entry::ensure_running(self: &Arc<Self>, exclude: &[u16]) -> Result<(Ensured,
  u16), SidecarError>`: when `Running` and the child is alive, return
  `(AlreadyRunning, state.port)` without drawing a port; when `Gone`, draw a
  port with `choose_loopback_port` passing `exclude` plus `state.last_port`,
  spawn, store `state.port = Some(port)`, and return `(Spawned, port)`. A spawn
  error marks the entry `Gone` and is returned immediately (no retry).
- `pub fn acquire(plan: &GrpcClientPlan) -> Result<Arc<Sidecar>, SidecarError>`
  in launch mode:
  ```
  let deadline = launch.launch_timeout.map(|t| Instant::now() + t);
  let mut tried: Vec<u16> = Vec::new();
  let mut attempts = 0;
  loop {
      if deadline.is_some_and(|d| Instant::now() >= d) {
          return Err(SidecarError::Launch(...));   // no further spawn
      }
      let (ensured, port) = entry.ensure_running(&tried)?;
      tried.push(port);
      let spawned = matches!(&ensured, Ensured::Spawned);
      match entry.dial(&plan.for_launch_dial(port), ensured, deadline) {
          Ok(sidecar) => return Ok(sidecar),
          Err(DialFailure::ChildExited) if spawned => {
              attempts += 1;
              entry.fail_launch();               // terminate/reap, mark Gone, last_port = port
              if attempts >= MAX_LAUNCH_ATTEMPTS {
                  return Err(SidecarError::Launch(...));
              }
          }
          Err(other) => return Err(other.into_error()),
      }
  }
  ```
  `const MAX_LAUNCH_ATTEMPTS: usize = 3` counts total spawns. A readiness-deadline
  expiry with a live child is `DialFailure::Deadline`: `fail_launch` once (it was
  ours) and return the launch error without a new port. An `AlreadyRunning`
  child that exits during the dial is not respawned by this acquire. A TLS
  trust or authentication rejection is `DialFailure::Fatal` (no retry).
- `fail_launch`, `reap_exited`, and the idle-stop path all set
  `last_port = state.port.take()` and record `Gone`, so a replacement or a
  relaunch draws a new port. `ensure_running` that observes an exited `Running`
  child reaps it (recording `last_port`) and spawns the replacement.
- `dial` and `endpoint_accepts` use the per-dial clone (the real port), never
  the placeholder `port = 0`.
- Observers (`register_channel`, `connection_opened`, `connection_closed`,
  `request_completed`, `release`) and the idle thread are unchanged apart from
  the smaller key.

### `sdk/src/odbc/handles/channel.rs` and `env.rs`

No behavioral change. `Channel::install` keeps storing the base plan (port 0)
and the launch key; `Reopen::Plan` → `env::reopen` → `connect_plan` →
`launcher::acquire` supplies the current port. `establishing`, `register_channel`,
`release`, and the idle-stop forwarding stay as they are. Make `connect_plan`
reachable from `setup_engine` (`pub(crate)` on the helper and its `env` module,
or a `pub(crate)` re-export in `handles`) so the setup path below shares it.

### `sdk/src/setup_engine/enumerate.rs`

- Schema enumeration builds the same plan and currently calls
  `Sidecar::connect_grpc(&plan)` directly (`enumerate.rs:167`). In launch mode
  the base plan dials the placeholder port 0, so enumeration would fail
  `08001` instead of using the launched sidecar. Replace that call with the
  shared launch-aware connect (`connect_plan`) so `launcher::acquire` spawns or
  relaunches the child; `env.install_sidecar` already registers the channel and
  the launch key, so the existing free path releases the entry. `acquire`
  returns `Arc<Sidecar>`; adapt the `Arc::new(sidecar)` at the install site.
  This is a discovered integration point not named in the task brief; see
  "Conflicts / pending".

### `crates/flex-odbc-test-support/src/driver_config.rs`

- `LAUNCH_ARGS_TEMPLATE` becomes (the fixture substitutes `{cert}`, `{key}`,
  `{token}`, and `{port_file}`; it leaves `{port}` for the host):
  `--tls-cert "{cert}" --tls-key "{key}" --bind 127.0.0.1:{port} --token-file "{token}" --bind-port-file "{port_file}"`.
- `DriverConfigFixture::launch_mode(executable, launch_args_template)`: mint
  material, write it, create `<dir>/bound-ports.txt`, substitute the four
  tokens, and write `ProtocolType=protobuf`, `TransportTlsServerName=localhost`,
  `TransportTokenFile`, `SidecarLaunchExecutable`, `SidecarLaunchArgs`. It writes **no**
  `TransportEndpoint` and starts no child. Remove the port pick and the
  3-attempt port-race loop.
- Remove `port()`; add `bind_port_file(&self) -> &Path`. Keep
  `server_certificate()`, `server_key()`, `token_path()`, `set_timeouts()`,
  `set_launch_args()`, `set()`, `dir()`, and the trust-root setup.
- `launch_args_for(cert, key, token, bind: &str, port_file: &Path) -> String`:
  the standard argument string with `bind` inserted after `--bind` (the caller
  passes `"127.0.0.1:{port}"` for the standard case or a fixed port for the
  readiness case), every path quoted, and any `{port}` left literal.
- `bound_ports(path: &Path) -> Vec<u16>`: parse complete non-empty lines as
  decimal ports. `wait_for_bound_ports(path, count, timeout) ->
  Option<Vec<u16>>`: poll until at least `count` lines exist.
- Keep `free_loopback_port()`, `port_is_open()`, `wait_for_port()`; update
  `substitute_launch_args` to replace the four tokens and never `{port}`.

### `test-harness/src/bin/mock_sidecar.rs`

- Add the test-only flag `--bind-port-file <PATH>` to `grpc_mode::Options` and
  the parser, and to `GRPC_USAGE`. After `flex_odbc_server::bind` succeeds and
  before `serve_blocking`, append `format!("{}\n", bound.local_addr().port())`
  to the file (create/append, flush/close). A write failure prints to stderr
  and exits non-zero. This flag is test infrastructure only: it is not an
  operator or sample flag and is not documented in `docs/developer/grpc-deployment.md`.

### Documentation (the coder implements)

- `docs/developer/grpc-deployment.md`: the key table (`TransportEndpoint` required only
  outside launch mode; `SidecarLaunchArgs` required in launch mode and must
  contain `{port}`; `TransportTlsServerName` default `127.0.0.1` in launch
  mode); the launch example without `TransportEndpoint` and with
  `--bind 127.0.0.1:{port}`; the "present but unusable" bullet without the
  loopback-endpoint condition and with the args/`{port}` condition; spawn and
  readiness with the port choice, substitution, and the lost-port retry (up to
  3 attempts within the deadline); "one process per driver key" (not endpoint);
  relaunch on a new port; the failure table with the lost-port row and the
  note that a configured endpoint is ignored so an operator cannot pin a port;
  the endpoint-grammar section applies only outside launch mode.
- `BUILD.md`: the value table (`TransportEndpoint` required only outside launch
  mode; `SidecarLaunchArgs` required and must contain `{port}`) and the
  launch-mode paragraph (no loopback endpoint needed, the host chooses the
  port, `{port}`, the endpoint is ignored, args without `{port}` is `IM001`).
- `samples/rust-sample/README.md`, `samples/csharp-sample/README.md`,
  `samples/java-sample/README.md`: the launch paragraph states that
  `SidecarLaunchArgs` must include `--bind 127.0.0.1:{port}` (after the Java
  `-jar ...`), that no `TransportEndpoint` is needed, and that the host chooses
  the port. Java's `java.exe` launch keeps the same rule.
- `docs/archive/deferred.md`: retitle the 2026-12-16 "Local launch mode: host-chosen
  random port" item to `— resolved (2026-12-16, 7-sidecar-launch-random-port)`
  with a one-line resolution note.

## Test plan

All test code lives under `sdk/`, `crates/flex-odbc-test-support/`, and the
mock, which the tester role does not edit; the coder writes these tests against
this spec. Everything is `#[cfg(windows)]`.

### Config unit tests (`sdk/src/config.rs`, `mod launch`)

Keep the existing tests that still hold: `launch_absent_is_off`,
`launch_empty_is_off`, `launch_relative_path_is_im001`,
`launch_missing_file_is_im001`, `launch_directory_is_im001`,
`launch_accepts_an_absolute_existing_file`, `launch_args_non_string_is_im001`,
the four timeout tests, the two inert-without-launch tests,
`retired_names_do_not_enable_launch`, `launch_only_key_is_im001_not_im002`, and
`whitespace_launch_only_key_is_im002_not_im001`. Delete
`launch_requires_a_loopback_endpoint`.

- `launch_without_endpoint_loads` — launch key with `ProtocolType`, token, and args `--bind 127.0.0.1:{port}`, no `TransportEndpoint`: loads; `transport_endpoint` is `None`, `sidecar_launch` is `Some`.
- `launch_with_a_valid_endpoint_ignores_it` — the same key plus `TransportEndpoint=https://203.0.113.10:443` (remote): loads; `transport_endpoint` is `None`, launch is on; `grpc_client_plan` succeeds with `loopback == true`.
- `launch_with_a_malformed_endpoint_ignores_it` — the same key plus `TransportEndpoint="http://127.0.0.1:1/nope?x"` and `"not an endpoint"`: loads; `transport_endpoint` is `None`.
- `launch_with_a_non_string_endpoint_ignores_it` — the same key with `TransportEndpoint` written as `REG_DWORD`: loads (the value is not read in launch mode).
- `launch_args_require_port` — absent, `""`, `"   "`, and `"--bind 127.0.0.1:8443"`: `InvalidLaunchArgs`, `IM001`.
- `launch_args_accept_one_and_many_ports` — `"--bind 127.0.0.1:{port}"` and `"--a {port} --b {port}"`: load; stored byte-for-byte.
- `launch_args_are_kept_verbatim` (update) — `--bind 127.0.0.1:{port} --flag "a b" & x`: stored exactly, one string, `{port}` intact.
- `launch_loopback_credential_token_only` — token file, no cert/key: loads; `grpc_auth.token_file` set, cert/key `None`.
- `launch_loopback_credential_cert_pair_only` — cert and key, no token: loads; both set, token `None`.
- `launch_loopback_credential_neither_is_im001` — no token, no cert/key: `LoopbackCredentialRequired`, `IM001`.
- `launch_loopback_credential_half_pair_is_im001` — cert without key and key without cert: `IncompleteTlsIdentity`, `IM001`.
- `launch_default_server_name_is_the_dial_host` — with token material and no `TransportTlsServerName`, `grpc_client_plan().server_name == "127.0.0.1"`; with `TransportTlsServerName=sidecar.example`, it is that name.
- `launch_plan_key_is_the_driver_key_only` — the plan's `launch.key.driver` equals `config.driver_key`, `uri_host == "127.0.0.1"`, `port == 0`, `loopback == true`.
- `launch_absent_still_requires_an_endpoint` — `ProtocolType` plus token, no launch, no endpoint: `MissingRegistryValue` (`transport.endpoint`), `IM001`.
- `launch_dial_clone_carries_the_chosen_port` — `plan.for_launch_dial(4567)`: `uri_host == "127.0.0.1"`, `port == 4567`, and `server_name`, material, `idle_timeout`, and `launch` are unchanged from the base plan.

### Launcher unit tests (`sdk/src/launcher.rs`, `mod tests`)

The child helper is test configuration only: `cmd.exe` with an argument string
that logs the substituted port and then exits or holds. `launch_args` contain
`{port}`; `Entry` is driven directly. Each test that reaches the process-wide
registry uses a unique `driver` key in its `LaunchKey` (the test name), so
tests cannot share an entry. Keep `defer_stop_keeps_the_rearmed_idle_deadline`
and `defer_stop_keeps_an_expired_deadline_armed`.

- `choose_loopback_port_returns_a_bindable_loopback_port` — `choose_loopback_port(&[])` returns a port; `TcpListener::bind(("127.0.0.1", port))` succeeds.
- `substitute_port_replaces_every_token` — `"--bind 127.0.0.1:{port} --x {port}"` with `4567` yields two `4567`s and no `{port}`; a string without the token is unchanged.
- `lost_port_retries_three_distinct_ports_then_fails` — args `/c echo {port} >> "<log>"` (the child exits immediately); `acquire` with a 5 s deadline returns `Err`; the log has exactly 3 lines with 3 distinct ports and no `{port}`.
- `readiness_deadline_expiry_does_not_respawn` — args `/c echo {port} >> "<log>" & ping -n 2 127.0.0.1 >nul` (the child holds without binding); `acquire` with a 300 ms deadline returns `Err` after about 300 ms; the log has exactly 1 line; the child is terminated.
- `relaunch_chooses_a_new_port` — `ensure_running(&[])` returns port A and logs it; `fail_launch()`; `ensure_running(&[])` returns port B; the log has 2 lines and B differs from A.
- `endpoint_accepts_uses_the_dial_port` — bind a listener on `127.0.0.1:0` (port P); build a base plan with `port == 0` and a dial clone with P; `endpoint_accepts(&dial)` is true and `endpoint_accepts(&base)` is false.

### ABI tests (`sdk/abi-tests/tests/launch.rs`)

Fixture: use `DriverConfigFixture::launch_mode(&mock(), LAUNCH_ARGS_TEMPLATE)`
for the standard cases; read the host-chosen port with
`wait_for_bound_ports(fixture.bind_port_file(), 1, Duration::from_secs(15))`
after the first allocation or connect, and count launches by the number of
lines. The launched child is always the mock itself; the `cmd.exe` wrapper and
the launch marker are removed. For the readiness-timeout case, build the args
with a different fixed bind port and keep an innocuous `{port}` in the
port-file path (the host substitutes it; the path is unused by the assertion);
verify the fixed port is free before allocating and retry the setup if another
process took it, so the mock cannot exit early and shorten the elapsed
assertion.

- `launch_success_allocates_and_connects` — env + DBC allocate, `SQLConnect` succeeds; the port file gains one line and that port is listening.
- `launch_missing_executable_is_host_only_im001` — an absolute missing path: DBC allocates, `SQLConnect`/`SQLDriverConnect` are `SQL_ERROR`/`IM001`; no port line.
- `launch_spawn_failure_is_host_only_im001` — an existing non-executable file: same result; no port line.
- `launch_readiness_timeout_fails_allocation` — args bind a different fixed port with a `{port}` in the port-file path; `SidecarLaunchTimeoutMs=1000`: `SQLAllocHandle(ENV)` is `SQL_ERROR` with a null handle, elapsed ≥ 1000 ms and < 10 s; the fixed port closes within 5 s (the child is terminated).
- `launch_early_exit_fails_allocation_promptly` — the mock exits before binding (missing cert/key), 30 s deadline: allocation is `SQL_ERROR`, null handle, elapsed < 5 s; no port line.
- `launch_shared_process_serves_two_environments_once` — two environments connect; the port file has exactly one line.
- `launch_idle_stop_after_last_disconnect` — `SidecarIdleTimeoutMs=2000`: connect, disconnect; the port is open at +500 ms and closes within 15 s.
- `launch_connected_but_idle_holds_channel_and_process` — `TransportIdleTimeoutMs=1000`, `SidecarIdleTimeoutMs=800`: connect, wait 2.5 s; the port is open and a statement executes; disconnect; the port closes within 15 s.
- `launch_relaunch_after_idle_stop_reopens_the_channel` — after the idle stop, `SQLConnect` on the existing DBC succeeds; the port file has a second line with a different port, and that port is listening; a second environment shares it (still two lines); both stop after the last free.
- `launch_relaunch_missing_executable_is_im001` — copy the mock, launch, idle stop, rename the executable, reconnect: `SQL_ERROR`/`IM001`.
- `launch_env_free_does_not_stop_the_child` — `SidecarIdleTimeoutMs=5000`: free the DBC and ENV; the port is open at +200 ms and closes within 20 s.
- `launch_crash_is_not_respawned_under_the_environment` — `MOCK_SIDECAR_MODE=die-after-connect`: connect, execute fails `08S01`; the first port stays closed; a new environment appends a second, different port and succeeds.
- `launch_zero_idle_timeout_keeps_the_child` — `TransportIdleTimeoutMs=500`, `SidecarIdleTimeoutMs=0`: connect, disconnect, wait 3 s; the port is still open.
- `launch_ignores_a_configured_endpoint` — for each of `TransportEndpoint=https://203.0.113.10:443` and `"not an endpoint"`, a fresh fixture (unique driver key) sets the value and connects: `SQL_SUCCESS`, and the port file's port is listening (the configured endpoint is never dialed).
- `launch_default_verification_name_is_the_dial_host` — clear `TransportTlsServerName` with `fixture.set("TransportTlsServerName", "")`; connect succeeds (the minted certificate is valid for `127.0.0.1`).

## Expected outcomes

| Case | Action | Result | Process / channel state |
|---|---|---|---|
| Launch, no endpoint | load + plan | loads; `transport_endpoint` `None`; `LaunchPlan` | no child |
| Launch, valid/remote endpoint | load + plan | loads; endpoint ignored; `loopback == true` | no child |
| Launch, malformed endpoint | load + plan | loads; endpoint ignored | no child |
| Launch, non-string endpoint | load + plan | loads; value not read | no child |
| Args absent/empty/no `{port}` | load | `IM001` (`InvalidLaunchArgs`) | no child |
| Args with one/many `{port}` | load | loads; stored verbatim | no child |
| Token only | load + plan | loads; token material | no child |
| Cert pair only | load + plan | loads; cert/key material | no child |
| Neither credential | load | `IM001` (`LoopbackCredentialRequired`) | no child |
| Half pair | load | `IM001` (`IncompleteTlsIdentity`) | no child |
| No server name | plan | `server_name == "127.0.0.1"` | no child |
| Plan key | plan | key is the driver key; `uri_host 127.0.0.1`, `port 0` | no child |
| No launch, no endpoint | load | `IM001` (missing `transport.endpoint`) | no child |
| Port draw | `choose_loopback_port` | a bindable `127.0.0.1` port | none |
| Substitution | `substitute_port` | every `{port}` replaced; none left | none |
| Lost port | `acquire` | 3 spawn attempts on distinct ports, then `Err` within the deadline | each child reaped |
| Readiness expiry | `acquire` | one attempt, `Err` at the deadline, no new port | child terminated and reaped |
| Spawn failure | `acquire` | `IM001`, no retry | no child |
| Relaunch | `ensure_running` after a stop | a new port | new child |
| ABI success | ENV + DBC + `SQLConnect` | `SQL_SUCCESS` | one child on the chosen port |
| ABI missing executable | connect | `IM001` | host-only, no child |
| ABI spawn failure | connect | `IM001` | host-only, no child |
| ABI readiness timeout | `SQLAllocHandle(ENV)` | `SQL_ERROR`, null handle | child terminated and reaped |
| ABI early exit | `SQLAllocHandle(ENV)` | `SQL_ERROR`, null handle | child already exited |
| ABI two environments | two ENV + DBC + connect | both `SQL_SUCCESS` | one child (one port line) |
| ABI idle stop | connect, disconnect | no failure | port closes |
| ABI connected but idle | connect, wait 2.5 s | request succeeds | port open, child alive |
| ABI relaunch | connect after a stop | `SQL_SUCCESS` | new port, channel reopened |
| ABI env free | free ENV | no failure | child alive until the idle stop |
| ABI crash | connect, execute | `08S01` | no respawn under that env; a new env relaunches on a new port |
| ABI zero idle | disconnect, wait 3 s | no failure | child lives (job-only lifetime) |
| ABI configured endpoint | connect | `SQL_SUCCESS` | the configured endpoint is ignored |
| ABI no server name | connect | `SQL_SUCCESS` | verifies against `127.0.0.1` |

## Replay plan (none)

- This is not an ODBC entrypoint. There is no `DriverApi` method, no scenario
  filter, no `PENDING_REPLAY` entry, no `step_matches`, no `REQUIRED_SCENARIOS`
  change, no `tools/sqlserver-baseline` scenario, and no baseline capture.
- Every test above is a native Rust test written by the coder: config and
  launcher unit tests under `sdk/src/`, ABI tests under `sdk/abi-tests/tests/`,
  and the test-only fixture and mock changes named above.
- Prerequisites for the ABI tier (the tests load a DLL and a mock from
  `target/`): `cargo build -q -p flex-odbc --features test-trust-roots --target-dir target\test-dll`;
  `cargo build -q -p flex-odbc-test-harness`;
  `$env:FLEX_ODBC_DLL = "$PWD\target\test-dll\debug\flex_odbc.dll"`.
- Commands: `cargo test -q -p flex-odbc --lib -- --test-threads=1` (config and
  launcher); `cargo test -q -p flex-odbc-abi-tests --test launch -- --test-threads=1`;
  `.\scripts\gate.ps1` once before handoff.
- Observation is black box: the child is observed through the chosen port
  (`port_is_open`/`wait_for_port`) and the test-only port file, never through
  host internals. Tests poll to 15-20 s and assert "not yet" at ≤ 500 ms
  against a ≥ 800 ms grace.

## Conflicts / pending

- **`TransportEndpoint` of the wrong registry type.** "Not read" is
  interpreted literally: `read_registry` does not read the value in launch
  mode, so a `REG_DWORD` endpoint is ignored as well as a malformed string. A
  coder that reads the value and discards it fails
  `launch_with_a_non_string_endpoint_ignores_it`; the test is the contract.
- **`SidecarLaunchTimeoutMs=0`.** The ADR says `0` disables the deadline, so a
  live child that never binds would block the allocation indefinitely. The
  tests cover only the parse (`None`) and the lost-port retry's 3-attempt cap;
  no ABI test uses `0` for the launch timeout.
- **TLS trust rejection settle.** The deferred item "Launched sidecar: a TLS
  trust rejection waits out a bounded readiness settle" stays open and is
  unchanged: a live child that accepts TCP but fails TLS is a fatal rejection
  after the settle, not a lost-port retry. This task neither fixes nor
  worsens it.
- **Attempt cap and port distinctness** are architect-frozen (3 attempts; a
  draw excludes the ports already tried and the previous child's port). They
  make the retry and relaunch tests deterministic; challenge only with a
  concrete defect.
- **Schema enumeration (discovered).** `sdk/src/setup_engine/enumerate.rs`
  connects directly and would dial the placeholder port 0 in launch mode. The
  spec requires it to use the launch-aware `connect_plan`; this is a concrete
  feature gap, not a new design decision. If the architect wants launch-mode
  schema enumeration out of scope for this task, it must be deferred
  explicitly, because the setup dialog would otherwise report `08001` for a
  launch-mode key.
- **`docs/archive/deferred.md`** resolves the 2026-12-16 "Local launch mode:
  host-chosen random port" item; the coder updates it with the docs.
- No capture, reference, or replay conflict exists.
