# gRPC transport deployment and operator guide

gRPC over TLS is the only transport. A sidecar runs as a gRPC server, and the
host is always the client: it opens a driver key's TLS channel to
`TransportEndpoint` (or, in launch mode, to the loopback port it chooses) at
`SQLAllocHandle(SQL_HANDLE_ENV)` for the default `flex-odbc` key, or at connect
for any other resolved driver key, and drives the version-1 `Request`/`Response`
envelope over the unary `Sidecar.Call` RPC. There is no feature gate. This guide
is the operator reference for building,
configuring, provisioning, and troubleshooting that deployment. The design
decisions are in [ADR 0007](../adr/0007-grpc-transport.md) (transport) and
[ADR 0008](../adr/0008-grpc-auth.md) (authentication material).

The transport carries the same wire contract, not a second protocol. It reuses
`proto/*.proto` and `PROTOCOL_VERSION = 1`; the envelope is unchanged.

## Build

The gRPC client and the Rust server SDK are built unconditionally; there is no
feature gate. A plain build carries the transport.

```powershell
# Driver DLL
cargo build --release -p flex-odbc

# Rust sample sidecar
cargo build -p flex-odbc-rust-sample

# gRPC unit and end-to-end tests
cargo test -p flex-odbc --lib -- --test-threads=1
cargo test -p flex-odbc-test-harness --test grpc_conformance -- --test-threads=1
```

`scripts/test.ps1` runs the gRPC tiers in the normal suite. See
[BUILD.md](../../BUILD.md) for the full command set.

## Configuration

Configuration comes only from the resolved `ODBCINST.INI` driver key
(`HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>`, 64-bit view), resolved per
connection. There is no `driver.properties` and no `FLEX_ODBC_CONFIG`; the
process CWD is never searched. The test tiers use `FLEX_ODBC_ODBCINST_ROOT` (a
path relative to `HKCU`) instead of `HKLM`; production never sets it.

For a no-install test path, set `FLEX_ODBC_ODBCINST_ROOT` to a registry path
relative to `HKCU`: the host resolves the driver key under it instead of
`HKLM\SOFTWARE\ODBC\ODBCINST.INI`. Host-launched mode with
`SidecarLaunchExecutable = java.exe`, `SidecarLaunchArgs = -jar '<jar>'`,
`ProtocolType=protobuf`, and `SqlDialect=ansi` needs no MSI install or HKLM
write. Per-driver key resolution (`DRIVER={name}` in the connection string or
the DSN's `Driver=` value) is current behavior (ADR 0034, landed in #904).

### Per-connection driver key

A connection resolves its driver key in this order:

1. An explicit `DRIVER=` in the connection string. Presence is what counts: a
   blank `DRIVER=` suppresses the DSN lookup and falls back to `flex-odbc`.
2. Otherwise the resolved DSN's `Driver=` value.
3. Otherwise `flex-odbc`.

The driver key is the canonical registry subkey name: matching is
case-insensitive and the host uses the subkey's actual casing. If the
identifier is a DLL path, it matches the ODBCINST.INI entry whose `Driver` value
is that path. An unregistered identifier falls back to `flex-odbc`. This
per-driver key resolution is current behavior (ADR 0034, landed in #904).

Each driver key has its own transport configuration: endpoint or launch mode,
TLS and authentication material, `SqlGetInfo.*` overrides, sidecar hello
advertisement, and `SqlDialect`. The default `flex-odbc` session is established
at `SQLAllocHandle(SQL_HANDLE_ENV)`; a non-default key's session is established
at connect, on the first connection that resolves to that key. Each key's
configuration and material are snapshotted when its session is established: the
default key at environment allocation, a non-default key at first session
establishment. A default key configuration failure leaves a host-only
environment with the stored `IM002`/`IM001`/`08001`/`HY000` failure; a valid
non-default key can still connect, while a connect that resolves to the default
key reports the stored failure. A missing or setup-only non-default key reports
`IM002`; an unusable one reports `IM001`. `SQL_DRIVER_NAME` stays
`"flex_odbc.dll"` on every key unless overridden by
`SqlGetInfo.SQL_DRIVER_NAME` in that key.

A configuration requires:

- `TransportEndpoint=https://host[:port]`, unless launch mode is on (the host
  derives a loopback endpoint there and never reads a configured value);
- `ProtocolType=protobuf` (case-insensitive);
- outside launch mode, at least one client credential: a client certificate
  and key pair (`TransportTlsCert` + `TransportTlsKey`) or a
  `TransportTokenFile` token, or both. Loopback and remote endpoints follow the
  same rule. Launch mode needs no credential value: the host mints a token and
  an ephemeral certificate and delivers them to the child it starts.

Unknown values, including a stale `TransportType`, `SidecarCommand`,
`IpcTimeoutMs`, or `TransportTlsCa`, are ignored and do not count as
configuration. An empty value counts as absent. `TransportTlsCa` was removed:
outside launch mode server trust comes from the Windows system store, and in
launch mode from a per-child certificate pin (see
[Trust roots and private CAs](#trust-roots-and-private-cas)).

### Values

All values are strings under the driver key: `REG_SZ`, or `REG_EXPAND_SZ` with
its `%VAR%` references expanded by the host.

| Value | Required | Shape |
|---|---|---|
| `TransportEndpoint` | outside launch mode | `https://host[:port]`, no userinfo/path/query/fragment; not read at all in launch mode |
| `ProtocolType` | yes | `protobuf` (case-insensitive) |
| `TransportTlsCert` | outside launch mode | PEM file, client certificate chain, leaf first; not read in launch mode |
| `TransportTlsKey` | outside launch mode | unencrypted PEM private key (PKCS#8, PKCS#1, or SEC1); not read in launch mode |
| `TransportTlsServerName` | no | DNS name used for verification and SNI; absent or empty uses the endpoint host; not read in launch mode (the launch dial uses `127.0.0.1`) |
| `TransportTokenFile` | no | path; first line, ASCII-trimmed, is the token; not read in launch mode |
| `TransportIdleTimeoutMs` | no | decimal milliseconds; absent or empty is 300000, `0` disables the host idle close; not read in launch mode |
| `SidecarLaunchExecutable` | no | absolute path to a sidecar executable; present and non-empty enables host launch mode |
| `SidecarLaunchArgs` | no | argument text appended to the executable verbatim (no shell, no expansion, no split); must not set `--bind`/`-bind` or contain `{port}` |
| `SidecarLaunchTimeoutMs` | no | decimal milliseconds; absent or empty is 10000, `0` disables the readiness deadline |
| `SidecarIdleTimeoutMs` | no | decimal milliseconds; absent or empty is 300000, `0` disables the idle stop; read only in launch mode |
| `SidecarLaunchSha256` | no | optional SHA-256 pin of the launch executable: 64 hexadecimal characters (case-insensitive), ASCII-trimmed; absent, empty, or whitespace-only means no pin; read only in launch mode |
| `TraceFile` | no | path to the driver-owned call trace file; absolute or relative to the DLL directory; absent or empty disables tracing; read in launch and non-launch modes; diagnostic-only |
| `TraceMaxBytes` | no | decimal bytes; absent, empty, malformed, or non-positive is 10485760; clamped to 1024..=1073741824; read in launch and non-launch modes; diagnostic-only |

Paths are absolute, or relative to the DLL directory. The CWD is never the
base, and there is no `~` expansion; a path value stored in a `REG_EXPAND_SZ`
value has its `%VAR%` references expanded as stated above. Outside launch mode,
`TransportTokenFile` is the only token source; a driver key carrying
`transport.token` or `transport.token.env` is ignored.

Launch mode reads only `ProtocolType`, `SidecarLaunchExecutable`,
`SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`, `SidecarIdleTimeoutMs`,
`SidecarLaunchSha256`, and the diagnostic-only `TraceFile`/`TraceMaxBytes`. A
present value of any other transport key is ignored there, even when it is
malformed, so a key switched to launch mode does not need its old endpoint or
material values removed.

`TransportIdleTimeoutMs` bounds the host's idle close: with no request in
flight and no connected connection, the channel closes after that interval and
the next sidecar-backed call reopens it (ADR 0007 §5 as amended by ADR 0034
decision 2). A negative, non-numeric, or overflowing value is
present-but-unusable configuration, so a connect entrypoint reports `IM001`.

The `SidecarLaunch*` values enable a host-launched sidecar (see
[Host-launched sidecar](#host-launched-sidecar) below). They are not aliases
for the retired `SidecarCommand`, `TransportType`, `IpcTimeoutMs`, or
`SidecarLaunch`, which stay unknown and ignored. A key with no launch value
behaves exactly as before.

The Windows installer (`.\scripts\build-installer.ps1`, see
[BUILD.md](../../BUILD.md#windows-installer)) writes the same driver key and
`ODBC Drivers` entry as `.\scripts\build-sdk.ps1 -Register`. Remote mode takes
`TRANSPORTENDPOINT`, `TRANSPORTTOKENFILE`, `TRANSPORTTLSCERT`, and
`TRANSPORTTLSKEY`; the host verifies the server
certificate against the endpoint host, so the installer writes no
`TransportTlsServerName` and no `TransportIdleTimeoutMs` (the driver defaults
apply). `TRANSPORTMAXCALLMS` is retired (ADR 0044): the installer removes a
stale `TransportMaxCallMs` value. Launch mode takes `SIDECARLAUNCEXECUTABLE`, optional
`SIDECARLAUNCHARGS`, `SIDECARLAUNCHTIMEOUTMS`, and `SIDECARIDLETIMEOUTMS`. The
installer validates the mode, endpoint, credential pair, launch arguments (no
`--bind`/`-bind`, no `{port}`), file paths, and driver name before writing the
registry, and removes the stale pre-gRPC values, the retired `SidecarLaunch`
and `TransportMaxCallMs`, and the other mode's values. It installs no sidecar,
DSN, or 32-bit binary.

### Trust roots and private CAs

Outside launch mode, server authentication uses the **Windows system trust
store, and only that store**. There is no trust-root value in the driver key:
`TransportTlsCa` is removed and is ignored as an unknown value. The driver does
not read a PEM root bundle, does not replace the store, and does not add a root
to it.

- The sidecar's server certificate must chain to a root CA the machine store
  trusts. The sidecar presents any intermediate certificates from its
  `--tls-cert` PEM (leaf first), so only the root must be in the store; a
  public CA works with no local configuration.
- A private or enterprise CA must be distributed to the machine store by OS
  policy (for example AD CS or Group Policy) before the session is established:
  at `SQLAllocHandle(ENV)` for the default key, or at the first connect for a
  non-default key. The driver reads whatever the store contains at that
  snapshot; a store change needs a new environment.
- A deployment that still sets `TransportTlsCa` is not repaired by the key.
  Remove it and either distribute the root through policy or reissue the
  sidecar certificate from a CA the store already trusts. If the certificate
  does not chain, establish fails closed with `08001`; there is no downgrade.
- The test tiers inject a test root through a feature-gated test seam
  (ADR 0008 decision 11). That seam is absent from the release DLL and is not
  a deployment configuration; do not look for a registry or DSN equivalent.
- Launch mode is the exception: the host authenticates the child it started
  with a per-child SPKI pin, not the store. It mints an ephemeral self-signed
  leaf and trusts exactly that leaf's public key for that child (ADR 0008
  decision 12). No store import is needed, no root is read, and there is no
  fallback to the store; a listener on the chosen port that presents another
  certificate fails the attempt.

## Deployment shapes

### Local (loopback) with mutual TLS

```text
TransportEndpoint      = https://127.0.0.1:8443
ProtocolType           = protobuf
TransportTlsCert       = client.pem
TransportTlsKey        = client-key.pem
```

The server certificate must chain to the Windows system trust store and be
valid for `127.0.0.1`. A certificate issued for `localhost` is usable with
either `https://localhost:8443` or `TransportTlsServerName=localhost`; the
override changes only the verification and SNI name, never the connect target.

### Local (loopback) with a bearer token

```text
TransportEndpoint      = https://127.0.0.1:8443
ProtocolType           = protobuf
TransportTokenFile     = sidecar.token
```

The server certificate must chain to the system store. Loopback still uses
TLS; there is no plaintext mode. A loopback token may come **only** from
`TransportTokenFile`; a `transport.token` or `transport.token.env` key is
ignored. At least one credential is required, so an anonymous loopback channel
cannot be configured.

### Host-launched sidecar

Launch mode is an opt-in local-process deployment: the host starts the sidecar
itself at the first environment allocation that needs it, so a single-machine
demo needs no second shell or service manager (ADR 0021). The wire and the
handshake are unchanged, but the host supplies the authentication: it mints a
token and an ephemeral certificate per spawn and pins that child's leaf, so the
store and the operator's material are not involved.

In launch mode the host owns the address and the authentication material: it
chooses a free loopback port, dials `https://127.0.0.1:<port>`, and mints the
token and server certificate itself. No `TransportEndpoint`, `TransportTls*`,
`TransportTokenFile`, or `TransportIdleTimeoutMs` is needed, and a configured
value is ignored.

```text
ProtocolType              = protobuf
SidecarLaunchExecutable   = C:\Program Files\flex-odbc\flex-odbc-mock-sidecar.exe
SidecarLaunchArgs         = --flag value
SidecarLaunchTimeoutMs    = 10000
SidecarIdleTimeoutMs      = 300000
SidecarLaunchSha256       = <64 hex characters>   # optional
```

- **Present but unusable is `IM001`.** `SidecarLaunchExecutable` must be an
  absolute, existing file, `SidecarLaunchArgs` (optional) must not set
  `--bind`/`-bind` or contain `{port}`, and both timeouts must parse. A
  launch-only key is *present* configuration, so its missing `ProtocolType` is
  `IM001`, never `IM002`. Launch mode reads no credential value, so it does not
  fail for a missing or malformed one.
- **Launch path trust.** At load and again at every spawn the host checks the
  executable, its immediate parent, and every ancestor up to and including the
  volume root (ADR 0042). A write-granting ACE is accepted only for the current
  user, Administrators (`S-1-5-32-544`), Local System (`S-1-5-18`), or
  `NT SERVICE\TrustedInstaller`, or for `OWNER RIGHTS` when the object's owner
  is one of those principals (an owner that is itself `OWNER RIGHTS` or null is
  refused). Inherit-only ACEs (such as `CREATOR OWNER`) and non-access system
  ACEs do not count. The immediate parent must not grant another principal
  `FILE_ADD_FILE`, `FILE_ADD_SUBDIRECTORY`, `FILE_DELETE_CHILD`, `DELETE`,
  `WRITE_DAC`, or `WRITE_OWNER`; ancestors use the narrower `DELETE`,
  `FILE_DELETE_CHILD`, `WRITE_DAC`, `WRITE_OWNER` mask, so create-child rights
  on an ancestor (for example `C:\`'s `Authenticated Users` create-subdirectory
  ACE) are not a refusal. There is no admin-only-tree requirement:
  `C:\Program Files\flex-odbc` and a user-owned development tree both pass. A
  path with a `..` component, a `\\?\` or `\\.\` prefix, a UNC or device path,
  a component ending in a dot or space, a non-fixed drive, a reparse point
  (symbolic link or junction) on the executable or any directory on the path,
  or a final path that resolves elsewhere (subst drive, 8.3 alias) is refused.
  Use a real directory, not a junctioned install directory. A configured path
  in a directory writable by another principal is refused.
- **Optional executable hash pin.** `SidecarLaunchSha256` pins the launch
  executable's SHA-256. Absent, empty, or whitespace-only means no pin and the
  default behavior is unchanged. Otherwise the value is ASCII-trimmed and must
  be exactly 64 hexadecimal characters (case-insensitive); a malformed value is
  `IM001`. The host checks the launch path (file, immediate-parent, and
  ancestor DACLs) first, then hashes the held executable handle and compares; a
  mismatch or an unreadable file is `IM001` before any process is created. The
  check runs again at every spawn, and the executable and immediate-parent
  handles stay open with read sharing from that recheck through
  `CreateProcessW`, so the executable cannot be modified, renamed, or deleted
  and the parent cannot be renamed while the child is created. The DACL check
  is point-in-time, not an integrity proof: a principal that once had write
  access to the parent could plant the executable and rewrite the parent DACL
  to accepted principals. Deployments that need integrity against a previously
  writable parent must set `SidecarLaunchSha256`. This is an executable-file
  pin, separate from the per-child server-certificate SPKI pin; Authenticode is
  not verified.
- **The host owns the material.** At each spawn the host mints a random
  32-byte bearer token, an ephemeral self-signed server certificate (SAN
  `127.0.0.1`) and its key. It appends `--bind 127.0.0.1:<port>` and the bare
  flag `--launch-material-stdin` to `SidecarLaunchArgs`, writes the three
  length-prefixed blocks (certificate PEM, key PEM, token) to the child's
  stdin, and closes the write end. No secret is written to disk, placed on the
  command line, or put in the environment; the material is held in zeroizing
  buffers and the private key is dropped after the write. The launcher keeps
  only the token and the certificate pin for that child. A relaunch mints
  fresh material.
- **The arguments stay verbatim.** The host appends the bind option and the
  flag but never invokes a shell, expands `%VAR%`, splits the text, or expands
  `{cert}`, `{key}`, or `{token}`: those are not material placeholders.
  `SidecarLaunchArgs` carries no material path and no bind address. The child
  must accept `--bind <ADDR>` and the bare `--launch-material-stdin` flag and
  read its stdin to EOF before it binds.
- **Authentication is pinned to the child.** The host authenticates the server
  certificate with an SPKI pin minted for that child, in place of the system
  store, and presents the minted bearer token; it presents no client
  certificate. The child validates the token from the material it read on
  stdin. There is no anonymous path, no store fallback, and no store import.
- **The host chooses the port.** At each spawn the host binds a loopback
  listener on port 0, reads the assigned port, releases the listener, and
  appends `--bind 127.0.0.1:<port>` to `SidecarLaunchArgs`; it then dials
  `https://127.0.0.1:<port>`. Because the listener is released before the
  child binds, another process can take the port; if the child exits before it
  is ready the host chooses a new port and retries, up to 3 spawn attempts
  within `SidecarLaunchTimeoutMs`, and the failed attempt is invisible to the
  application.
- **Spawn and readiness.** The executable is quoted as the first command-line
  token and the configured args plus the host's bind and material flags are
  appended; the host environment is
  inherited, the child's current directory is the executable's directory,
  stdin is the launch-material pipe, stdout is inherited, and stderr is a pipe
  owned by the host (ADR 0032), and the child joins the process-wide
  kill-on-close Job Object so it dies with the host. A nesting refusal is
  reported on stderr and is not fatal. The host writes the framed payload,
  closes stdin, and then dials the chosen port, retrying connection-level
  failures until `SidecarLaunchTimeoutMs` (absent/empty `10000`, `0` disables);
  it stops retrying if the child exits. A pinned-certificate mismatch is
  recorded explicitly and is a failed attempt: the host terminates the child,
  draws a new port, mints fresh material, and respawns, bounded by the deadline
  and the attempt cap. A bounded 2 s readiness settle covers a listener that
  has not finished its TLS startup; any other handshake failure is fatal. There
  is no system-store fallback (the settle is recorded in `docs/tracking/items/`).
- **Stderr capture and redaction.** Immediately after the spawn, on every
  attempt (independent of `SidecarIdleTimeoutMs`), the launcher pins the host
  module and starts a stderr reader thread and a mirror thread. The reader
  drains the pipe for the child's whole lifetime, so a chatty child cannot
  block on a full pipe, and never waits on the host's stderr or on the mirror.
  It redacts before anything is stored or mirrored: every exact contiguous
  occurrence of the host-minted token becomes `[redacted-token]` (including a
  token split across reads, and a near-complete prefix of at least 16
  characters at a mismatch or EOF), and every literal PEM block from
  `-----BEGIN ` through `-----END `, its label, and the closing `-----` becomes
  one `[redacted-pem]` (an unterminated block suppresses through EOF). The
  redacted bytes feed a bounded tail (newest 4096 bytes, at most 20 lines,
  control characters removed, lossy UTF-8) and a bounded mirror queue; when
  the queue is full the chunk is dropped from the mirror only and the pipe
  keeps draining. The mirror writes through its own duplicated copy of the
  host's stderr handle, not the process-wide Rust stderr lock, so a slow
  mirror does not serialize the diagnostic line; with no valid host stderr
  handle it discards. Finishing a capture uses one shared 2 s drain budget for
  reader EOF and mirror drain, and detaches a still-blocked thread at the
  bound (its residual read end lives until a descendant closes stderr or the
  host exits). Redaction covers exact contiguous token bytes and literal PEM
  blocks only: a child that line-wraps or encodes the token, or prints bare
  certificate or key bodies without PEM markers, is out of scope and can still
  leak them. The material itself stays stdin-only; no secret is written to
  disk, argv, or the environment.
- **Older sidecars.** A sidecar built before #739 rejects the host-appended
  `--launch-material-stdin` at argument parsing with a non-zero exit: the Java
  and Rust samples print `--launch-material-stdin requires a value`, and the
  C# sample prints `unknown flag: --launch-material-stdin`. The host does not
  special-case the message; it captures and surfaces it like any other early
  exit. Rebuild the sidecar to fix it.
- **One process per driver key.** One launched process serves every environment
  of that driver key; each environment keeps its own TLS channel and
  `hello`/`alloc_env` session. Each host process has its own entry and its own
  port, so two applications sharing a driver key do not collide.
- **Free does not stop the child.** `SQLFreeHandle(SQL_HANDLE_ENV)` sends the
  best-effort `free_env` and closes the channel, but leaves the process
  running.
- **Idle stop and relaunch.** When no connection under any sharing environment
  is connected and no request is in flight for `SidecarIdleTimeoutMs`
  (absent/empty `300000`, `0` disables), the host closes every open channel
  (best effort, no `free_env`), terminates and reaps the child, and records it
  gone. The next sidecar-backed call draws a new port, mints fresh material,
  relaunches the child under the same values, and dials the new endpoint;
  environment handles stay valid. A connected-but-idle connection holds both
  its channel and the process.
- **Failure mapping.** A crash or early exit of a live process is `08S01` and is
  not respawned under that environment; a new environment may launch a
  replacement. A child that exits before readiness, a pin mismatch that
  exhausts the attempt cap, or a missed deadline fails the environment
  allocation as `08001`, with details on stderr. The early-exit and
  pin-mismatch failure messages carry the exit code (decimal, negative for an
  exception termination) and the bounded redacted stderr tail, so the
  allocation failure line and the setup dialog's Test message show them; a
  readiness-deadline expiry keeps the `Timeout` message and its captured tail
  appears only on the host diagnostic line. Each failed attempt emits one
  `flex-odbc: launched sidecar failed: executable=<path> args=<args> exit
  code=<code|unknown> stderr=<tail|(empty)>` line to stderr (or to
  `FLEX_ODBC_TRACE_FILE` when set). A local material mint, frame, or stdin-write
  defect (child still alive) is `IM001`; a failure to start the stderr capture
  is a host-only `IM001` configuration defect, not a fabricated early exit.

### Remote with a client certificate or a token

```text
TransportEndpoint      = https://sidecar.example.internal:443
ProtocolType           = protobuf
TransportTlsCert       = client.pem
TransportTlsKey        = client-key.pem
# Optional second credential; either one alone satisfies the host rule:
TransportTokenFile     = sidecar.token
```

A remote (non-loopback) endpoint always uses TLS and requires at least one
client credential: a client certificate pair, a bearer token, or both. Neither
alone is mandatory and neither is a substitute for TLS. The sidecar's policy
remains the authority: a server that requires mutual TLS or a token rejects an
unauthenticated host, which surfaces as `08001` (establish) or `08S01` (after a
session). The server certificate must chain to the Windows system trust store;
a private or enterprise root is distributed to the machine store by OS policy,
not named in the driver key (see
[Trust roots and private CAs](#trust-roots-and-private-cas)).

A load balancer alias or an IP-reached endpoint whose certificate names a
different host sets `TransportTlsServerName`:

```text
TransportEndpoint      = https://203.0.113.10:443
TransportTlsServerName = sidecar.example.internal
```

### Endpoint grammar and loopback classification

This section applies to a configured endpoint, that is, outside launch mode.

`TransportEndpoint` is `scheme://host[:port]`:

- Scheme is `https` (case-insensitive); `grpc`, `http`, `http+unix`, and a bare
  `host:port` are rejected.
- No userinfo, query, or fragment. A trailing `/` is the empty path; any other
  path is rejected. IPv6 literals are bracketed (`[::1]`). The port defaults
  to 443 and must be `1..=65535`.
- `0.0.0.0`, `::`, empty hosts, and multicast addresses are rejected.
- A host is loopback when it is an IPv4 literal in `127.0.0.0/8`, the IPv6
  literal `::1`, or the name `localhost` that resolves **exclusively** to such
  addresses. If `localhost` resolves to any non-loopback address, the endpoint
  is remote and requires at least one client credential.
- Syntax is validated when the configuration is parsed (no I/O); DNS resolution
  and the loopback decision happen at `SQLAllocHandle(ENV)`. A resolution
  failure or an empty answer is `IM001`.

## Provisioning authentication material

All material is read once per session, when its driver key's session is
established: at `SQLAllocHandle(SQL_HANDLE_ENV)` for the default `flex-odbc`
key, or at the first connect for a non-default key. There is no in-process
reload, rotation, renegotiation, or reconnect: a changed client certificate, a
system store changed after a session's snapshot, or a changed token requires a
new environment. Producing,
delivering, and rotating that material is deployment tooling; the runbook is
[Credential lifecycle and rotation](#credential-lifecycle-and-rotation) below,
and the contract is ADR 0008 decision 10.

Launch mode provisions nothing. The host mints the token and the ephemeral
server certificate at each spawn and delivers them over the child's stdin, so
there is no material file, no ACL step, and no store import; the file-based
flow below applies to operator-started sidecars (ADR 0021 decision 9).

### Certificates and keys

- PEM only for configured client material. DER and PKCS#12 files, encrypted
  private keys and passphrases, and the Windows certificate store as a
  client-identity source are not read in v1. Outside launch mode, server trust
  roots come from the Windows system store only; there is no PEM root-bundle
  value.
- The client certificate file is the chain, leaf first. The key must match the
  leaf. The pair is validated locally when the session is established (at
  `SQLAllocHandle(ENV)` for the default key, at the first connect for a
  non-default key): a mismatched pair is `IM001` and never reaches the TLS
  handshake. Paths may appear in the diagnostic; PEM contents and key bytes
  never do.
- The server certificate must chain to a root CA in the Windows system store
  and be valid for the endpoint host or `TransportTlsServerName`. The server
  supplies the intermediates from its PEM, so they are not installed on the
  client machine.
- TLS 1.2 or later is required; TLS 1.3 is preferred. There is no skip-verify,
  insecure, cipher, ALPN, or minimum-version key.

A minimal local PKI can be minted for testing with `openssl` (or the harness's
`rcgen` test PKI). Keep the CA key offline in a real deployment. A locally
minted CA is not trusted by the driver unless its root is distributed to the
machine store by policy; for hermetic tests, use the harness's feature-gated
test seam instead of installing the root:

```text
openssl req -x509 -newkey rsa:2048 -nodes -days 3650 \
  -keyout ca-key.pem -out ca.pem -subj "/CN=flex-odbc local CA"
openssl req -newkey rsa:2048 -nodes -keyout server-key.pem -out server.csr \
  -subj "/CN=localhost"
openssl x509 -req -in server.csr -CA ca.pem -CAkey ca-key.pem -CAcreateserial \
  -days 825 -out server.pem -extfile <(printf "subjectAltName=DNS:localhost,IP:127.0.0.1")
openssl req -newkey rsa:2048 -nodes -keyout client-key.pem -out client.csr \
  -subj "/CN=flex-odbc host"
openssl x509 -req -in client.csr -CA ca.pem -CAkey ca-key.pem -CAcreateserial \
  -days 825 -out client.pem -extfile <(printf "extendedKeyUsage=clientAuth")
```

### Bearer tokens

- `TransportTokenFile` is the only source: the file's first line with leading
  and trailing ASCII whitespace removed. Store it with an ACL restricted to the
  account that runs the driver (and, when the sidecar shares the file, the
  account that runs the sidecar), for example:
  `icacls sidecar.token /inheritance:r /grant:r "%USERNAME%:R"`.
- A non-empty value that cannot yield a token (unreadable or empty file) is
  `IM001`; it does **not** fall through to another source.
- A driver key carrying `transport.token` or `transport.token.env` is ignored;
  `TransportTokenFile` is the only token source.
- The token must be a legal gRPC metadata value: non-empty and every byte
  visible ASCII (`0x20..=0x7E`) or HTAB.
- The host sends `authorization: Bearer <token>` on every `Call`, including the
  out-of-band cancel call. The token is never placed in the envelope.
- Secrets are held behind a redacted type and best-effort zeroized on drop.
  Diagnostics may name the failing key or path; they never contain the token,
  key bytes, PEM contents, or the `Authorization` header.

## Credential lifecycle and rotation

The host reads every credential once per session (at
`SQLAllocHandle(SQL_HANDLE_ENV)` for the default key, at the first connect for
a non-default key); the sidecar reads its copy once at start. Neither reloads,
refreshes, renegotiates, or reconnects. Minting, distribution, ACLs, and rotation ordering are
deployment-tooling steps; the driver only reads what the tooling places. ADR
0008 decision 10 is the contract and the ownership table.

### Token delivery to a local sidecar

Mint a fresh token per sidecar start, write it to a file, and grant read access
only to the account that runs the host and the account that runs the sidecar:

```powershell
$bytes = [System.Security.Cryptography.RandomNumberGenerator]::GetBytes(32)
$token = [Convert]::ToBase64String($bytes)
Set-Content -Path C:\flex-odbc\sidecar.token -Value $token -NoNewline -Encoding ascii
icacls C:\flex-odbc\sidecar.token /inheritance:r `
  /grant:r "$($env:USERNAME):R" "CONTOSO\svc-flexodbc:R"
```

Name the same file in the driver key (`TransportTokenFile`) and on the
sidecar's command line (`--token-file`), or write one copy per account. The
driver key is machine-scoped, so the file must be readable by every account
that loads that key; when the token must be per-user, run the host and sidecar
under one service account. This file-based flow is for an operator-started
sidecar; launch mode has no token file and no ACL step because the host mints
the token and writes it to the child's stdin (ADR 0021 decision 9).

### Rotating a token

There is no refresh. Rotate by re-establishing:

1. Mint the new token and write it to a new file; do not overwrite the live
   file in place.
2. Restart the sidecar with `--token-file` pointing at the new token.
3. Point `TransportTokenFile` at the new file and allocate a new environment.

Environments allocated before the rotation keep the old token. Once the
sidecar rejects it, their next call is `08S01`; they are not retried or
reconnected and must be replaced. An environment allocated after the sidecar
rotated but still reading a stale token fails its first authenticated call
with `08001`.

### Certificates: issuance, renewal, and the store

- Issue and renew out of band; keep the CA key offline; distribute the leaf
  chain and key as ACL-restricted PEM files.
- Replace a client certificate and key, then allocate a new environment.
  Replace the sidecar's `--tls-cert` and `--tls-key`, then restart it. A live
  environment never picks up a new file.
- The Windows certificate store is not read to select a client certificate or
  key in v1 and there is no store or thumbprint key; the system trust store is
  the only server-trust source. Export a client identity to PEM and ACL the
  files; a store-backed identity mode is not a configuration option.

### Encrypted keys and passphrases

The key must be an unencrypted PEM (PKCS#8, PKCS#1, or SEC1). There is no
accepted passphrase source and the driver never prompts. Protect the key at
rest with a file ACL, optionally plus EFS or BitLocker, and give the driver an
unencrypted PEM. An encrypted or malformed key is `IM001`.

### Lifecycle SQLSTATEs

The pinned mapping in [Failure SQLSTATEs](#failure-sqlstates) is unchanged; a
lifecycle event reuses it. A missing, unreadable, empty, encrypted, or
mismatched token or key file, or a bad path, is `IM001` at allocation. An
expired or peer-rejected certificate, or one the system store no longer
trusts, is `08001`. A token revoked under a live environment is `08S01` on
the next call. Recovery is a new environment after the material is fixed.

## Server side

The Rust server SDK is `crates/flex-odbc-server`, built unconditionally. On top
of the `SessionHandler`/`SessionFactory` server contract it provides the
capability traits (`EnvironmentBackend`, `ConnectionBackend`,
`StatementBackend`, and the optional capability traits) and the typed `Router`
(`RouterBuilder`, `Capabilities`, `Shared`, and `RouterSessionFactory`). A
`Router` implements `SessionHandler` and answers the envelope, capability
gaps, hello derivation, and dispatch; an application implements the capability
traits and returns a `Router` from its `SessionFactory::create` (or uses
`RouterSessionFactory`). The C# and Java samples implement the same server
contract (Kestrel/ASP.NET Core gRPC and Netty) and run a gRPC server by
default. The Rust sample is shown here:

```text
rust-sidecar --tls-cert <PEM> --tls-key <PEM>
    [--bind <ADDR>] [--client-ca <PEM>] [--token-file <PATH>]
    [--idle-timeout-ms <N>]
```

The C# (`CSharpSidecar.dll ...`) and Java (`java-sidecar.jar ...`) samples take
the same flags; see their READMEs for the language-specific build commands.

- `--bind` defaults to `127.0.0.1:8443`; `127.0.0.1:0` asks the OS for an
  ephemeral port and prints the bound address on stderr.
- `--tls-cert`/`--tls-key` are required, unless `--launch-material-stdin`
  supplies the certificate and key. At least one of `--client-ca`
  (mutual TLS) or `--token-file` (bearer token) is required; there is no
  anonymous mode. `--launch-material-stdin` is a bare flag that reads the
  certificate, key, and token from stdin and cannot be combined with the
  material flags.
- `--tls-cert` is the server certificate chain, leaf first. The Rust, C#, and
  Java samples load every certificate in the PEM and present the intermediates
  in the handshake, so a chain whose intermediate is not in the client's trust
  store still completes. Append the intermediate certificates to the leaf
  (`cat leaf.pem intermediate.pem > server.pem`); a leaf-only PEM keeps working
  for a certificate signed directly by a root.
- The listener is TLS-only, enforces the 64 MiB message bound, authenticates
  before dispatch, and intercepts cancel with `HY008` for the cancelled call.
- One application session is created per accepted channel and cleaned up
  exactly once on a `free_env` reply, channel close, idle close, or server
  shutdown.
- Logs go to stderr only; the wire is gRPC, not a stdio stream. In launch mode
  the host captures, redacts, and mirrors that stderr for diagnostics.

The server SDK's idle policy closes a channel after `DEFAULT_IDLE_TIMEOUT`
(300 seconds) with no activity. A connected connection counts as activity: the
close requires no call in flight and no connection under the channel's session
connected, so a channel with an open connection stays live until the last
connection disconnects. The Router reports the count through
`ConnectionBackend::connected_count` (`Router::connected_count` delegates to
it). `--idle-timeout-ms 0` disables the idle close.

## Timeouts, cancellation, and session fate

- Each request carries the deadline its ODBC attribute defines, in seconds; `0`
  means no deadline. `SQL_ATTR_LOGIN_TIMEOUT` bounds connect and the
  authentication exchange (`HYT00` on the DBC); `SQL_ATTR_QUERY_TIMEOUT` bounds
  prepare/execute/fetch (`HYT00` on the statement); `SQL_ATTR_CONNECTION_TIMEOUT`
  bounds catalog and information requests (`HYT01` on the calling handle); the
  environment handshake uses a fixed 30-second host constant. On expiry the
  transport cancels the in-flight RPC; that request is lost but the session
  stays alive and later requests proceed (ADR 0007 §3).
- `08001`/`08S01` are reserved for a channel that closed, authentication that
  failed, an unsupported protocol version, or a malformed reply; a missed
  attribute deadline is none of those.
- A user `SQLCancel`/`SQLCancelHandle` is a second unary call. The sidecar's
  hello advertises `supports_cancel`; a server that does not advertise it never
  receives a cancel call. At most one cancel is outstanding; a concurrent cancel
  is an advisory success with no call.
- A timed-out request is abandoned and the session stays usable (ADR 0007 §3).
  The gRPC `abort` cancels the in-flight tokens and enqueues an `Aborted`
  sentinel, so `recv` returns deterministically; there is no five-second grace
  or channel-teardown backstop (ADR 0008 §6).
- The client imposes an internal 1-second connect timeout so an unreachable
  endpoint fails fast. The 64 MiB message bound applies in both directions.
- There is no cross-environment pooling. With no request in flight and no
  connection bound to that session connected, the host closes an idle channel
  after `TransportIdleTimeoutMs` and reopens it transparently on the next
  sidecar-backed call (ADR 0007 §5 as amended by ADR 0034 decision 2).
  `SQLFreeHandle(ENV)` sends `free_env` on every open session and closes every
  channel. A channel closed by the server or lost to a transport failure is
  not reopened, so a later call on that session fails fast.

## Failure SQLSTATEs

| Condition | SQLSTATE |
|---|---|
| Missing or invalid key, unreadable or malformed PEM, cert/key pair mismatch, unreadable or empty token source, invalid token value, invalid endpoint syntax, an endpoint with neither a client certificate nor a token | `IM001` |
| `SidecarLaunchExecutable` relative, missing, or a directory; a launch path with `..`, a `\\?\`/`\\.\` prefix, UNC, device, non-fixed drive, a component ending in a dot or space, a reparse point, a final path that resolves elsewhere, or a file, immediate-parent, or ancestor DACL granting write access to an unaccepted principal; `SidecarLaunchArgs` setting `--bind`/`-bind` or containing `{port}`; a launch-material mint, frame, or stdin-write failure (child alive); a failure to start the launch stderr capture; a loopback port that cannot be chosen | `IM001` |
| TLS handshake failure, untrusted/expired/hostname-mismatched server certificate, a launched child that exits before readiness or whose pinned-certificate mismatch exhausts the attempt cap, rejected client certificate, required token rejected on the first call, unreachable endpoint | `08001` |
| A later call rejected as `UNAUTHENTICATED`/`PERMISSION_DENIED`, expired or revoked token, closed channel, transport failure mid-operation | `08S01` |
| A chosen port taken before the launched child binds, or a launched child that presents a certificate the pin rejects | No SQLSTATE: the host chooses another port, mints fresh material, and retries (up to 3 spawn attempts within `SidecarLaunchTimeoutMs`); exhausting them fails the allocation as `08001` |

In launch mode a configured `TransportEndpoint` is ignored, so an operator
cannot pin a port; the host chooses it. A port lost between the host's draw and
the child's bind, and a pinned-certificate mismatch, are retried with a new
port and fresh material (up to 3 spawn attempts within
`SidecarLaunchTimeoutMs`); the application sees only the final outcome. An
exhausted attempt cap or a readiness deadline that expires with a live child
fails the environment allocation as `08001`, with details on stderr because no
handle exists. An early exit or pin-mismatch exhaustion carries the exit code
and bounded redacted stderr tail in the failure message (and the setup dialog's
Test message); a readiness-deadline expiry keeps the `Timeout` message and its
tail appears only on the host diagnostic line. A failure to start the stderr
capture is host-only `IM001`. There is never a fallback to the system store.

A local configuration defect is never `08001`: the environment is allocated
host-only with the stored `IM001`, and the connect entrypoints report it.
An establish-time authentication failure also leaves a host-only environment,
but records `08001`; `08S01` applies only after a session exists. There is no
retry and no reconnect after any of these failures.

## Operations and verification

- A deployment can be exercised without a database through the harness:
  `cargo build -p flex-odbc-test-harness`, then
  `target\debug\flex-odbc-test-harness.exe --dll <dll>` (the unified run over
  every tier; the deprecated tier aliases and `--case`/`--scenario` still work).
  Without a `--sidecar` command it starts an in-process TLS CSV
  server; with one, each `--sidecar` entry is a gRPC server command started
  once with minted PKI and a token.
- A prebuilt developer bundle is available for sidecar implementers without a
  Rust toolchain: download and extract `flex-odbc-<version>-dev-x64.zip`, then
  run `flex-odbc-test-harness.exe --dll flex_odbc_debug.dll --sidecar "<command>"`
  from the extracted directory. Fixtures resolve beside the executable
  (`test-data/`), and the harness sets `FLEX_ODBC_SAMPLE_DATA` for every
  sidecar it starts. The bundled `flex_odbc_debug.dll` carries the
  `test-trust-roots` seam; the release `flex_odbc.dll` is for Driver Manager
  (`--dm`) runs and real ODBC applications and is not bundled. The bundle also
  ships `flex_odbc_setup_debug.dll` with `config/setup-schema.json`,
  `flex_odbc_dm_proxy.dll` for Driver Manager call tracing, and Java/C#/Rust
  `samples/` reference source. No release DLLs, no registration scripts, and
  no crates or workspace manifest are shipped; project/build files are not
  included.
- The sample data comes from `FLEX_ODBC_SAMPLE_DATA`; the harness sets it for
  every sidecar it starts.
- Troubleshoot from the sidecar's stderr. In launch mode the host drains and
  mirrors the child's stderr to the host's stderr, keeps the newest redacted
  bytes as the diagnostic tail, and includes it in the `launched sidecar
  failed` line and in early-exit or pin-mismatch failure messages. A TLS or
  authentication failure is summarized by category; secrets are never logged,
  and redaction covers only exact contiguous token bytes and literal PEM blocks
  (transformed encodings are out of scope).
- Rotating a certificate, a system-store root, or a token means allocating a
  new environment after deployment tooling updates the material; an existing
  environment keeps the material it read. Follow
  [Rotating a token](#rotating-a-token) and the certificate steps above. Launch
  mode has nothing to rotate: each spawn mints a fresh token and certificate,
  and a relaunch after an idle stop picks them up.

## Release

The release workflow `.github/workflows/release.yml` publishes the Windows
installer (MSI) and the developer bundle from a `v<version>` tag. The GitHub
release carries four assets:

- `flex-odbc-<version>-x64.msi`
- `flex-odbc-<version>-x64.msi.sha256`
- `flex-odbc-<version>-dev-x64.zip`
- `flex-odbc-<version>-dev-x64.zip.sha256`

Verify the downloaded assets against the `.sha256` files: each is one ASCII
line `<lowercase sha256>  <filename>`; check with
`Get-FileHash -Algorithm SHA256` or `certutil -hashfile`.

The MSI installs the release driver (`flex_odbc.dll`, `flex_odbc_setup.dll`);
the developer bundle ships `flex_odbc_debug.dll` for `--dll` + `--sidecar`
runs, `flex_odbc_setup_debug.dll` with `config/setup-schema.json`,
`flex_odbc_dm_proxy.dll`, and sample reference source (no release DLLs, no
registration scripts, and no crates or workspace manifest); the release driver
is for `--dm` runs (see
[Operations and verification](#operations-and-verification)).

Signing is optional and operator-owned: the workflow signs the MSI when
`SIGNING_PFX_BASE64` (and optionally `SIGNING_PFX_PASSWORD`) is configured;
unsigned builds are allowed; signing material is never committed; the
developer bundle is not signed.

Dry run: `workflow_dispatch` derives the version from `Cargo.toml`, builds and
tests the artifacts, uploads the `flex-odbc-release` artifact, and skips
release creation.

Procedure summary: bump `Cargo.toml`, commit, tag `v<version>`, push the tag.
See [BUILD.md](../../BUILD.md#release) for the full procedure.

## Documentation follow-ups

- `docs/architecture/code-map.md` and `docs/architecture/design-review.md` are
  git-ignored generated snapshots. Refresh them with the `architecture-cartographer`
  and `architecture-evaluator` agents after a structural change; this guide is
  the tracked operator reference.
