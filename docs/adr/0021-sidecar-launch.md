# 0021 — Optional host-side sidecar launch (“auto-spin”)

- **Status:** Accepted (2026-12-15, project-owner direction; task architect
  design; revised 2026-12-16 with the project owner for the idle-stop
  lifecycle, decision 7, and the host-chosen loopback port in decision 8;
  accepted and implemented 2026-12-16 by the server idle policy (#722), the
  host launcher with the idle stop (#723), the host-chosen random port (#728),
  and the `build-sdk.ps1 -Register` launch mode (#729); amended 2026-12-16 by
  `7-launch-owned-material`, which moves the authentication material into the
  host and supersedes the file provisioning of `-Register -SidecarLaunchExecutable`
  (decision 9); amended 2026-12-20 by `sidecar-launch-no-console-window`, which
  records the `CREATE_NO_WINDOW` spawn contract in decisions 3 and 6). The decisions below
  are the architect's recommended resolution, and the code, configuration, and
  documentation changes landed with those tasks.
- **Implementation:** implemented — `sdk/src/launcher.rs`, `sdk/src/config.rs`
- **Date:** 2026-12-15
- **Deciders:** project owner (direction), task architect (design)
- **Related:** ADR 0001 (sidecar per environment), ADR 0002 §2 and §5
  (deadlines and cancellation), ADR 0007 decisions 5–7 (idle close,
  gRPC-only transport, attribute-derived deadlines), ADR 0008 decisions 1–4 and
  10 (TLS, token delivery, read-once material), ADR 0009 and ADR 0011
  (data-source authentication), `docs/grpc-deployment.md`,
  `docs/deferred.md`, `sdk/src/config.rs`, `sdk/src/platform.rs`
  (setup-provider Job Object)
- **Amends:** ADR 0007 decision 6, “There is no local-process production
  mode.” This ADR adds an opt-in local-process mode for a loopback sidecar;
  gRPC remains the only transport, and a deployment that does not set the
  launch values is unchanged. It narrows ADR 0001's one-process-per-environment
  rule for launch mode: the launched process is shared, while each environment
  keeps its own channel and `alloc_env` session.
- **Wire impact:** none. No proto field, capability bit, or
  `PROTOCOL_VERSION` change. A launched sidecar is indistinguishable on the
  wire from an operator-started one.

## Context

Today the host is a pure gRPC client. `SQLAllocHandle(SQL_HANDLE_ENV)` dials
the `TransportEndpoint` from the resolved driver key; the sidecar must already
be running. The operator starts it and keeps it running for the session
(`docs/grpc-deployment.md`, the three sample READMEs). ADR 0007 decision 6
removed the pipe, `sdk/src/supervisor.rs`, `ProcessSupervisor`, the sidecar Job
Object path, and `Sidecar::spawn`, and states plainly: “There is no
local-process production mode.” `SidecarCommand`, `TransportType`, and
`IpcTimeoutMs` are retired names: a stale value is unknown and ignored
(`sdk/src/config.rs:341-342`, ADR 0007 decision 6), and `IpcTimeoutMs` is
replaced by deadlines derived from the ODBC timeout attributes (decision 7).
Deployment automation is explicitly not implemented (ADR 0007 closing note).

The project owner directed on 2026-12-15 that a turnkey single-machine path be
designed: the host starts the sidecar on demand — “auto-spin” — so a demo or a
desktop deployment does not need a second shell or a service manager. The
feature must not regress the operator-started remote contract and must not
reuse the retired names.

On 2026-12-16 the owner settled the process lifecycle. The host, not an
environment free, owns the stop: a launched sidecar keeps running while any
connection under it is connected, and the host stops it only after a grace
period with no connected connection. An idle connection is still a
connection, so no request needs to be in flight for it to hold the process.
That makes the server's own channel idle policy part of the contract: a
connected session must count as activity, or the server would close the
channel under an idle connection before the process rule can matter
(decision 7).

### Two deployment modes, one transport contract

The driver ships in two shapes that share the same wire and authentication
contract:

| Mode | Sidecar | Who starts it | Driver-key values |
|---|---|---|---|
| Fat/local driver | same machine as the application | the host, on demand, at the first environment allocation | `Transport*` plus `SidecarLaunch*` |
| Remote/shared | a separate machine | the sidecar itself (service manager or operator) | `Transport*` only |

`TransportEndpoint`, `TransportTls*`, `TransportTokenFile`, and
`TransportIdleTimeoutMs` are the transport contract in both modes. They are
not renamed to `Sidecar*`: they describe how the host reaches the sidecar, not
the sidecar process. The new `SidecarLaunch*` values are process lifecycle and
exist only in the fat/local mode. `SidecarCommand` stays a retired pipe-era
name; the new values are `SidecarLaunchExecutable`, `SidecarLaunchArgs`, and
`SidecarLaunchTimeoutMs`.

Four facts constrain the design:

1. **The driver key is the only configuration source.** Discovery is the
   resolved `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` key; there is no
   `driver.properties`, no `FLEX_ODBC_CONFIG`, and the process CWD is never
   searched (ADR 0007). `FLEX_ODBC_ODBCINST_ROOT` is a test/deployment override
   that names an `HKCU` path and is never set in production.
2. **gRPC is the only transport.** Optional behavior is negotiated by `hello`
   capability bits, and there is no second transport (ADR 0007 decision 6).
   Starting a process is process lifecycle, not a transport change; the wire
   and the handshake stay as they are.
3. **Authentication is unchanged.** A loopback endpoint is still
   authenticated: `ProtocolType=protobuf`, TLS with a system-store trust root,
   and `TransportTokenFile` or a client certificate pair (ADR 0008). The
   launch feature must not create an anonymous path or pass a secret on a
   command line.
4. **The registry key is admin-writable.** A launch value turns driver
   configuration into process execution. That is acceptable only as an
   explicit, local, administrator-controlled mode with a bounded process tree,
   not as a side effect of ordinary discovery.

## Decisions

### 1. Opt-in, new configuration values — the retired names stay retired

Launch mode is enabled only by new `Sidecar*` values. The `Transport*` values
remain the transport contract and are neither renamed nor replaced;
`TransportEndpoint` is required only outside launch mode (decision 8):

| Value | Meaning |
|---|---|
| `SidecarLaunchExecutable` | Absolute path to the sidecar executable. Present and non-empty enables launch mode. |
| `SidecarLaunchArgs` | Optional argument text appended after the executable. Passed verbatim (no shell, no variable expansion, no split by the host); it carries no material path (decision 9) and must not set `--bind`/`-bind` or contain `{port}`. The host appends `--bind 127.0.0.1:<port>` and `--launch-material-stdin` at each spawn. |
| `SidecarLaunchTimeoutMs` | Optional readiness deadline in milliseconds. Absent or empty is `10000`; `0` disables the deadline; a negative or non-numeric value is unusable. |
| `SidecarIdleTimeoutMs` | Optional idle-stop grace in milliseconds. Absent or empty is `300000`; `0` disables the idle stop; a negative or non-numeric value is unusable. It does not enable launch mode by itself. |

`TransportEndpoint` is required only when launch mode is off. In launch mode
the host derives the endpoint: it chooses a free loopback port and dials
`https://127.0.0.1:<port>`, so a configured `TransportEndpoint` is not read
(decision 8). Launch mode reads only `ProtocolType`, `SidecarLaunchExecutable`,
`SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`, and `SidecarIdleTimeoutMs`:
`TransportEndpoint`, `TransportTlsCert`, `TransportTlsKey`,
`TransportTlsServerName`, `TransportTokenFile`, and `TransportIdleTimeoutMs`
are not read, and a present value is ignored like `TransportEndpoint` today.
The host mints the bearer token and the server certificate itself and delivers
them over the child's stdin (decision 9), so there is no material file to name
and no loopback credential rule to satisfy. A key with
no launch values behaves exactly as today (operator-started or remote). A key
with `SidecarLaunchExecutable` present must satisfy all of the following or it is
present-but-unusable (`IM001` on the connect entrypoints, host-only
environment):

- `SidecarLaunchExecutable` is absolute, exists, and is a file;
- `SidecarLaunchArgs`, if present, does not set `--bind`/`-bind` and does not
  contain `{port}`;
- `SidecarLaunchTimeoutMs` parses if present;
- `SidecarIdleTimeoutMs` parses if present.

`SidecarIdleTimeoutMs` is read only in launch mode; without `SidecarLaunchExecutable` it
has no effect. `TransportIdleTimeoutMs` is read only outside launch mode: in
launch mode the process idle stop bounds the child and closes its channels, so
a configured value is not read and is ignored.

`SidecarCommand`, `TransportType`, and `IpcTimeoutMs` are not aliases and are
not read. The new `SidecarLaunch*` names share the `Sidecar` prefix but are
distinct from the retired pipe-era `SidecarCommand` (a full command line): a
stale `SidecarCommand` stays unknown and cannot silently start a process.

### 2. A launched process is shared; a session is per environment

One launched process serves the host process for one driver key. The first
environment that needs it spawns it; later environments dial the same derived
endpoint and run their own `hello`/`alloc_env` on their own TLS channel. Each
environment keeps its own channel, session, connection and statement state,
exactly as with a shared operator-started server. The process is tracked per
driver key in the host process; it is stopped by the idle rule in decision 3,
not by an environment free, or by the host-exit job object if the host
crashes. A second host process has its own registry and its own random port,
so two applications using the same driver key do not collide (decision 8).

This narrows ADR 0001 rather than discarding it: the isolation boundary in
launch mode is the sidecar's per-channel session (already the gRPC server
model in Rust, C#, and Java), not a per-environment process. The trade-off is
explicit: a crashed launched process affects every environment that shares it,
whereas operator-started deployments may still run one process per
environment. Launch mode is a single-machine convenience, not a
multi-tenant isolation claim.

A second launch attempt while a live process exists does not spawn. If the
shared process has crashed, a new environment may relaunch it; existing
environments whose transport died stay down (`08S01`) and recover by
reconnecting through a new environment, as today. An idle-stopped process is
different: the host stopped it deliberately, so the next sidecar-backed call
relaunches it, including under an environment that still exists (decision 3).

### 3. Lifecycle: spawn before dialing, readiness bounded, idle stop

At the first `SQLAllocHandle(SQL_HANDLE_ENV)` that needs the launched server:

1. Validate the launch values (decision 1) before spawning.
2. Choose a free loopback port (decision 8), append `--bind 127.0.0.1:<port>`
   to `SidecarLaunchArgs`, and create the child with the executable quoted as
   the first command-line token, the configured args plus the host's bind and
   material flags appended verbatim, the host environment inherited, and the
   child's current directory set to the executable's directory. The host
   creates one stdin pipe for the launch
   material (decision 9) and closes its write end after the framed payload;
   stdout and stderr stay inherited, so sidecar logs remain visible and a full
   output pipe buffer cannot deadlock it. The child is created with
   `CREATE_NO_WINDOW` (`0x08000000`), so a GUI host (for example `odbcad32.exe`
   or ODBC Test) launching a console sidecar such as `java.exe` creates no
   console window; inherited stdout and stderr handles still work when the
   parent has them.
3. Assign the child to the process-wide kill-on-close Job Object
   (`platform::keep_child_on_host_exit`, the helper the setup provider already
   uses). A nesting refusal is reported and is not fatal, matching the setup
   provider's behavior.
4. Dial `https://127.0.0.1:<port>` and retry only connection-level failures
   (connection refused, reset, or a TLS handshake that fails because the
   listener is not ready yet) until `SidecarLaunchTimeoutMs`; stop retrying if
   the child exits. A TLS trust rejection and a listener that has not finished
   TLS startup both surface as a closed connection, so a failed handshake
   against an endpoint that already accepts is retried only inside a bounded
   2-second readiness settle and then fails as an establish-time TLS failure
   (`08001`), while an authentication rejection fails immediately. The
   `hello`/`alloc_env` handshake then runs under its existing 30-second host
   constant (ADR 0007 decision 7).

The chosen port is released before the child binds, so another process can
take it. If the child exits before readiness, or the TLS handshake presents a
certificate whose pinned key does not match the one the host minted for that
child, the host chooses a new port, mints fresh material, and retries, bounded
by `SidecarLaunchTimeoutMs` and a small attempt cap; the failed attempt is
invisible to the application. A pin mismatch never falls back to the system
store; exhausting the attempts fails the allocation as an establish-time
transport failure (`08001`).

A successful launch proceeds to the existing channel and session setup. The
host never waits on the child's stdout for a readiness record: the endpoint is
the readiness signal, and no inherited-handle bootstrap is introduced (ADR
0008 decision 10).

On `SQLFreeHandle(SQL_HANDLE_ENV)` for the shared process, the host sends the
best-effort `free_env` and closes the channel. It does not stop the child: the
child's lifetime is the idle rule below, so an application that frees and
reallocates environments does not pay a process start each cycle.

The idle rule stops the child when no connection under any environment that
shares it is connected for `SidecarIdleTimeoutMs` (decision 1). The timer is
armed when the child starts and re-armed when the last connected connection
disconnects or its environment is freed; any new connection cancels it. At
expiry the host closes every channel that is still open (best effort, no
`free_env`), terminates and reaps the child, and records that the shared
process is gone. A connected-but-idle connection holds both its channel and
the process: no request has to be in flight for it to count. A zero value
disables the idle stop, so the process lives until the host-exit Job Object
closes.

The channel idle close (ADR 0007 decision 5) still closes an environment's
channel after `TransportIdleTimeoutMs` when no request is in flight and no
connection is connected. It is independent of the process idle rule: the
process outlives a channel close, and the transparent reopen re-dials the same
child while it is alive. After an idle stop, the next sidecar-backed call — an
environment allocation, `SQLConnect`, or `SQLDriverConnect` — relaunches the
child under the same launch values with a newly chosen port and reopens the
channel at the new endpoint; environment handles stay valid and the existing
reopen path re-allocates every disconnected DBC. The relaunch is bounded by
`SidecarLaunchTimeoutMs` and reports the decision-4 mapping if it fails.

A crash or early exit of a live shared process is not respawned under an
existing environment. Calls fail `08S01` and the transport is down, exactly as
today; a new environment may launch a replacement.

### 4. Failure mapping is the existing configuration and transport mapping

| Condition | Result |
|---|---|
| No launch values | Operator-started behavior, unchanged. |
| Launch values present but unusable (relative/missing executable, args setting `--bind`/`-bind` or containing `{port}`, unparseable timeout) | Host-only environment; `IM001` on the connect entrypoints. |
| Minting the launch material fails (certificate generation, framing) or writing it to the child's stdin fails | Host-only environment; `IM001` on the connect entrypoints; no secret appears in the diagnostic. |
| The launched listener presents a certificate whose pinned key does not match the minted one | The host draws a new port, mints fresh material, and respawns within `SidecarLaunchTimeoutMs` and the attempt cap; the failed attempt is invisible. Exhausting the attempts fails the allocation as `08001`, never via the system store. |
| The chosen port is taken before the child binds | The host chooses another port and retries within the readiness deadline; the failed attempt is invisible to the application. |
| Spawn fails (access denied, not executable) | Host-only environment; `IM001` on the connect entrypoints, with the OS error on stderr. |
| Child exits before readiness, or the readiness deadline expires | Environment allocation fails, like today's channel or handshake failure; details on stderr because no handle exists. |
| Child exits after the session is established | `08S01`, transport down, as today. |
| Child exits during `free_env` teardown | Ignored. |
| Idle stop with no connected connection | Not a failure. The next sidecar-backed call relaunches and reopens; a failed relaunch uses the rows above. |
| Idle stop while a connection is connected | Cannot occur: the timer requires zero connected connections. |

No new SQLSTATE is introduced. A launch failure is never reported as a data
error on a statement.

### 5. Security boundaries

- Only administrators can write the `HKLM` driver key, so launch mode does not
  give an unprivileged user a new execution primitive. Under the test override
  `FLEX_ODBC_ODBCINST_ROOT`, the key is user-writable and a launch runs in the
  user's own context; tests may rely on that, and production never sets the
  override.
- The host executes the path itself with `CreateProcess`-style argument
  passing; there is no shell, no `cmd /c`, and no environment expansion from
  the driver key. Relative paths are rejected, and the working directory is
  the executable's directory.
- No secret is placed on the command line, in the environment, or on disk in
  launch mode: the host mints the token, certificate, and key per spawn, holds
  them in redacted, zeroizing buffers, writes the framed payload to the
  child's inherited stdin pipe, and zeroizes the buffers after the write
  (decision 9). `SidecarLaunchArgs` is configuration, not a credential
  channel, and carries no material path.
- The launched child's server certificate is authenticated by an SPKI pin the
  host minted for that child, not by the system store, so a listener that
  answers the chosen port with another certificate fails the attempt. The pin
  is per child and per spawn and is never a driver-key value.
- The process tree is bounded: the Job Object's
  `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` kills the sidecar and its descendants
  when the host exits, and the idle stop terminates it explicitly.
  The host does not loop on respawn, so a crashing executable cannot become a
  fork bomb.
- The idle stop bounds a launched process's lifetime: with no connected
  connection it is terminated after the grace period, and the host does not
  respawn it until a call needs it.
- Launch mode is loopback-only: the host derives `127.0.0.1:<port>` and never
  dials a configured remote address while launch mode is on. A remote endpoint
  keeps the operator-started contract, where the host has no authority to
  start a remote process. The host supplies the loopback bind address itself
  (`--bind 127.0.0.1:<port>`), and the launch configuration rejects a
  configured `--bind`/`-bind` token or `{port}` placeholder instead of
  trusting the child's default.
- The launch executable is re-checked at every spawn, not only at
  configuration discovery. It must be a regular file the host can open with
  `FILE_SHARE_READ`, and its DACL may grant write only to the current user,
  the owner when an ACE uses the `OWNER RIGHTS` SID and the owner is the
  current user, Administrators, or Local System. Write means the
  write-specific file rights after `MapGenericMask`; read and execute rights,
  including `READ_CONTROL` and `SYNCHRONIZE`, are accepted, deny ACEs are
  ignored, and inherited ACEs count. Every access-allowed ACE type, including
  object and callback ACEs, is checked, and the walk fails closed (refused as
  unverifiable) on a NULL DACL, an oversized ACL, a `GetAce` failure before
  the ACE count, or an access-allowed ACE type whose mask cannot be
  interpreted. A target writable by another principal is `IM001` before any
  process is created. An Authenticode signature or a hash pin is not part of
  v1; the per-child SPKI pin and token are the authentication.
- The random port is not a secret and is not a security control. It exists to
  avoid collisions between host processes; the per-child pin and token are the
  authentication.

### 6. Implementation boundaries and tests

The host launcher stays in the host and does not touch the wire, the proto
set, or a sample's server code; decision 7 is the separate server-side
deliverable.

- `sdk/src/config.rs`: the launch values, `SidecarIdleTimeoutMs`, and the
  no-`--bind`/no-`{port}` rule; launch mode reads only `ProtocolType` and the `Sidecar*`
  values, so the endpoint and the transport material and idle keys are
  unread; the retired names remain unread.
- `sdk/src/platform.rs`: spawn, Job Object assignment, terminate, and wait;
  the existing helper is reused, extended to hand the child an inherited stdin
  pipe and return its write end, and to create the child with
  `CREATE_NO_WINDOW` so no console window appears.
- `sdk/src/launcher.rs`: the host-owned registry keyed by the driver key; it
  owns the chosen port, the child, the idle timer, the relaunch path, and the
  per-child launch material. Each spawn mints a random bearer token and an
  ephemeral self-signed certificate and key with `rcgen` (a production
  dependency of `flex-odbc`), frames the three blocks, writes them to the
  child's stdin, and keeps only the token and the leaf's SPKI SHA-256 for that
  child. A relaunch mints fresh material.
- `sdk/src/transport.rs` and `sdk/src/ipc/`: the client plan carries the
  per-child pin and token for a launch dial; the TLS configuration for a
  launch plan uses a pinning server-certificate verifier in place of the
  system store and presents no client identity. `ConfigError` drops the remote
  mutual-TLS variant; every endpoint requires at least one client credential.
- Tests: config unit tests for every accept/reject shape, both timeouts, the
  no-`--bind`/no-`{port}` rule, the ignored transport material and idle keys in launch mode,
  and the retired names staying inert; unit tests for minting and framing, a
  pin match and a pin mismatch, and a relaunch minting fresh material; a
  platform test for spawn/job/terminate, the stdin pipe, and that the spawned
  console child has no console window (`GetConsoleWindow() == null`); ABI tests that
  point a test driver key at a launched sidecar, covering success with no
  material file on disk, missing executable, readiness timeout, early exit,
  an impostor listener with a different certificate, shared-process reuse by
  two environments, the idle stop, relaunch after an idle stop, and a
  connected-but-idle DBC holding both the channel and the process. The
  conformance fixture gains the bare `--launch-material-stdin` flag on the
  mock so the ABI tier can exercise the launched path; the harness's own
  sidecar spawning is unchanged.
- Server idle policy (decision 7): `crates/flex-odbc-server` and the C# and
  Java sample servers treat a connected session as active, with a server-suite
  test in each language. This is a separate deliverable from the host
  launcher, and it also fixes operator-started deployments.
- Docs after implementation: `docs/grpc-deployment.md` (the key table with
  the launch read set, `{port}`, a host-launched section, the host-owned
  material, and the connected-session idle rule), `docs/sidecar-guide.md`,
  `BUILD.md`, and the sample READMEs. The Java Power BI guide may then offer
  launch mode as an alternative to its manual sidecar shell.

### 7. A connected session counts as server activity

The server-side idle close must not end a channel while a connection under its
session is connected. The server already learns connections from its own
`alloc_connect`/`free_connect` handling, so the rule is: close an idle channel
after its idle timeout only when no call is in flight and no connection is
connected. This mirrors the host's channel idle close (ADR 0007 decision 5)
and is what makes “an idle connection keeps the sidecar alive” true end to
end. It changes the Rust server SDK and the C# and Java sample servers; the
Java server's current gRPC `maxConnectionIdle` transport policy must become a
session-level watcher so a connected session can hold the channel. No wire
change, and the rule applies to operator-started servers too.

### 8. The host chooses a random loopback port

A fixed `TransportEndpoint` makes two host processes that share a driver key
collide on the bind port, and it forces a local deployment to pin a port that
may already be in use. In launch mode the host therefore owns the address:

- It binds a loopback listener on port 0, reads the assigned port, releases
  the listener, and appends `--bind 127.0.0.1:<port>` to `SidecarLaunchArgs`.
- It dials `https://127.0.0.1:<port>`. A configured `TransportEndpoint` is not
  read in launch mode. The launch dial verifies the minted certificate against
  `127.0.0.1` (the SAN the host mints); `TransportTlsServerName` is not read.
- The listener is released before the child binds, so another process can take
  the port. If the child exits before readiness, the host chooses a new port
  and retries, bounded by `SidecarLaunchTimeoutMs` and a small attempt cap. A
  relaunch after an idle stop chooses a new port.
- The launcher entry is keyed by the driver key, not the endpoint; each host
  process has its own entry and its own port, so applications do not collide.

The host appends the bind option itself, so `SidecarLaunchArgs` must not set
`--bind`/`-bind` or contain `{port}`; such a key is present-but-unusable
(`IM001`). The configured text is passed verbatim, not shell or `%VAR%`
expansion.

### 9. The host owns the launch material

Launch mode no longer depends on operator-provisioned files or the system
trust store. At each spawn the host mints:

- a random bearer token: 32 CSPRNG bytes, unpadded base64url (printable
  ASCII, 43 characters), with the entropy buffer zeroized after encoding;
- an ephemeral self-signed server certificate with the SAN `127.0.0.1` and its
  unencrypted private key, with `rcgen` (now a production dependency of
  `flex-odbc`, using the `ring` backend the workspace already builds).

It appends `--bind 127.0.0.1:<port>` and the bare flag
`--launch-material-stdin` to `SidecarLaunchArgs`, writes exactly three
length-prefixed blocks to the
child's stdin — the certificate PEM (leaf first), the private-key PEM, and the
token, each a 4-byte little-endian length followed by that many bytes — and
then closes the write end. The framing is the sidecar contract frozen in
`docs/test-specs/phase-7/launch-material-channel.md`; the payload is a few
KiB, below the pipe buffer, so the write does not wait on the child reading.
The child reads stdin to EOF before it binds.

The material is held in redacted, zeroizing `Secret` buffers and is zeroized
after the write. No secret is written to disk, placed on the command line, or
put in the environment. The host keeps only the token it must present as
`authorization: Bearer` metadata and the leaf's SPKI SHA-256 pin for that
child, in the launcher's per-child state; the private key is dropped after the
write.

The host pins the minted leaf's SPKI SHA-256 for that child and verifies it on
the handshake in place of the system store: the launch TLS plan uses a
`rustls` `ServerCertVerifier` (through tonic's `Endpoint::tls_config_with_verifier`)
that accepts only a presented leaf whose SPKI hash equals the pin and whose
handshake signature verifies. It consults no root store and presents no client
identity, and it never falls back to the system store. The pin is per child
and per spawn; it is not a driver-key value and has no configuration surface.

A pin mismatch is a failed attempt, like a lost port: the host draws a new
port, mints fresh material, and respawns, bounded by `SidecarLaunchTimeoutMs`
and the attempt cap. Exhausting the attempts fails the allocation as an
establish-time transport failure (`08001`); it never degrades to a store-trust
handshake. Minting, framing, or stdin-write failures are local defects
(`IM001`). A relaunch after an idle stop, and a replacement launched by a new
environment after a crash, mint fresh material; an established environment
keeps the token and pin of the child it established against.

The child must accept the bare flag. The Rust server SDK and the Rust, C#, and
Java samples do; the mock sidecar gains it for the ABI tier. A sidecar that
does not accept the flag exits at argument parsing, which surfaces as an early
exit and a failed allocation, exactly like any other unusable executable.

## Consequences

**Positive.** A single-machine demo becomes turnkey: allocate an environment
and the driver starts the server. There is no second shell, no service
manager, and no change to the wire, authentication, or existing deployments.
Operator-started and remote deployments are untouched when the launch values
are absent. A quiet application does not keep a process alive indefinitely:
after the grace period with no connection the host stops it, and a connected
but idle application keeps it. Two host processes using the same driver key no
longer collide on a fixed port; each gets its own sidecar on its own port.
Launch mode is self-contained: it provisions no file, imports no root into the
system store, and needs no ACL work, and the per-child pin trusts exactly the
process the host started.

**Negative and risks.**

- The driver key becomes an execution surface, bounded by administrator write
  access and the loopback rule. A mistaken path fails the environment rather
  than silently dialing an unrelated listener.
- A shared process is a shared failure domain. Launch mode is not an isolation
  or multi-tenant feature; ADR 0001's per-environment process boundary remains
  the operator-started default.
- Readiness adds startup latency (up to the configured deadline) to the first
  environment allocation. The deadline is deliberately separate from
  `IpcTimeoutMs`, which stays retired.
- The child inherits the host's stdout and stderr; stdin is the launch-material
  pipe. A host that redirects stderr owns the sidecar's log destination; the
  driver adds no log file.
- The host does not respawn a crashed process under a live environment, so an
  application that keeps one environment open still needs its normal
  reconnect path after a crash. An idle stop is different: the host performed
  it, so the next sidecar-backed call relaunches.
- The first call after an idle stop pays a process start, bounded by
  `SidecarLaunchTimeoutMs`.
- The server idle policy change (decision 7) touches the Rust SDK and both
  sample servers; until it lands, an idle connection still loses its channel
  at the server's idle timeout.
- The host can lose the port race between choosing it and the child's bind; it
  retries, so a launch can take slightly longer.
- A configured `TransportEndpoint` is ignored while launch mode is on, so an
  operator cannot pin a local port. The other transport keys, including
  `TransportTlsServerName` and `TransportIdleTimeoutMs`, are likewise unread
  in launch mode; the process idle stop replaces the channel idle close.
- Cross-process sharing of one sidecar is not supported: each host process
  runs its own.
- `rcgen` and its `ring` backend become production dependencies of the host
  DLL, and every launch pays certificate generation.
- A launched sidecar must accept the bare `--launch-material-stdin` flag and
  the three-block payload. An older sidecar exits at argument parsing and the
  allocation fails; there is no file-based fallback.
- Windows-only, like the host itself; Unix is #4.

## Alternatives considered

- **Keep operator-started only.** Status quo; the owner asked for a turnkey
  single-machine path.
- **Reuse `SidecarCommand` / `TransportType` / `IpcTimeoutMs`.** Rejected:
  those names are retired and documented as unknown/ignored, and their
  pipe-era semantics (full command line, pipe mode, per-request timeout)
  differ from a launched gRPC server. Reusing them would silently change the
  meaning of stale keys.
- **Keep operator-provisioned files and the system store for launch mode.**
  Rejected by the project owner (2026-12-16): a turnkey launch must not need a
  material directory, a root-store import, or an ACL step, and the host that
  starts the child is the one party that can hand it a per-child credential.
- **Pass the material on the command line or in the environment.** Rejected:
  argv and the environment are readable by same-user processes, and both are
  exactly the channels ADR 0008 decision 4 rejects for a secret.
- **Let the child write the material to a temporary file.** Rejected: it puts
  the private key on disk, which is the property this decision removes.
- **Pin the certificate by DER instead of SPKI.** Rejected: the SPKI hash is
  the same security property without depending on the certificate encoding,
  and rustls exposes the SPKI directly.
- **Keep a service manager or a wrapper script.** A Windows service or Task
  Scheduler entry is the right production answer for a long-lived shared
  server. This ADR covers the desktop/demo case where the host's lifetime is
  the deployment's lifetime; it does not replace a service manager.
- **One process per environment in launch mode.** Rejected for v1 because a
  single driver key names one endpoint, so concurrent environments would
  collide on the bind port. A per-environment port or an inherited-port
  bootstrap would be a new configuration and bootstrap contract; the shared
  process with per-channel sessions reuses the existing server model.
- **Stop the launched process on the channel idle close.** Rejected: the
  channel close fires at `TransportIdleTimeoutMs` even while an environment
  is still in use, and stopping there makes the next call pay a full process
  start. The chosen rule stops only after a grace period with no connected
  connection.
- **Stop the launched process on the last environment free.** Rejected: an
  application that frees and reallocates environments, or disconnects and
  reconnects, would pay a process start each cycle. The idle rule keeps the
  process across a quiet gap and still bounds its lifetime.
- **Keep a fixed `TransportEndpoint` in launch mode.** Rejected: two host
  processes that share a driver key collide on the bind port, and the second
  cannot start its sidecar.
- **Pass the port in an environment variable.** Rejected: the host appends
  `--bind 127.0.0.1:<port>` to the command line, which is visible and needs no
  hidden input; an environment variable would be a hidden channel.
- **Let the sidecar bind port 0 and report the address.** Rejected: the host
  does not read the child's stderr (no pipes), and ADR 0008 decision 10 rules
  out an inherited-handle bootstrap.

## References

- ADR 0001 — one sidecar per environment; this ADR narrows it to one shared
  process plus one session per environment in launch mode.
- ADR 0007 — gRPC-only transport (decision 6), idle close and transparent
  reopen (decision 5), attribute-derived deadlines (decision 7), and the
  “deployment automation not implemented” status.
- ADR 0008 — system-store trust, token/certificate material, restricted token
  file ACL, and the no-inherited-handle-bootstrap decision.
- `docs/grpc-deployment.md` — the operator-started contract this ADR leaves
  intact.
- `sdk/src/config.rs` — the registry value table and the stale-value rule.
- `sdk/src/launcher.rs`, `sdk/src/transport.rs`, and `sdk/src/ipc/` — the
  per-child minting, the stdin delivery, and the pinning verifier.
- `docs/test-specs/phase-7/launch-material-channel.md` — the frozen
  three-block stdin contract the host writes.
- `rcgen` — the certificate generation the host uses for the ephemeral leaf.
- `sdk/src/platform.rs` — `keep_child_on_host_exit` and the setup-provider Job
  Object precedent.
- `crates/flex-odbc-server/src/server.rs` — the server idle watch that decision
  7 changes; the C# and Java sample servers carry the same policy.
- `docs/deferred.md` — implementation tracker for this ADR.
