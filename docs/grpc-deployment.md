# gRPC transport deployment and operator guide

gRPC over TLS is the only transport. A sidecar runs as a gRPC server, and the
host is always the client: it opens the TLS channel to `TransportEndpoint` (or,
in launch mode, to the loopback port it chooses) at
`SQLAllocHandle(SQL_HANDLE_ENV)` and drives the version-1 `Request`/`Response`
envelope over the unary `Sidecar.Call` RPC. There is no feature gate. This guide
is the operator reference for building,
configuring, provisioning, and troubleshooting that deployment. The design
decisions are in [ADR 0007](adr/0007-grpc-transport.md) (transport) and
[ADR 0008](adr/0008-grpc-auth.md) (authentication material).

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
[BUILD.md](../BUILD.md) for the full command set.

## Configuration

Configuration comes only from the resolved `ODBCINST.INI` driver key
(`HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>`, 64-bit view). There is no
`driver.properties` and no `FLEX_ODBC_CONFIG`; the process CWD is never
searched. The test tiers use `FLEX_ODBC_ODBCINST_ROOT` (a path relative to
`HKCU`) instead of `HKLM`; production never sets it.

A configuration requires:

- `TransportEndpoint=https://host[:port]`, unless launch mode is on (the host
  derives a loopback endpoint there and never reads a configured value);
- `ProtocolType=protobuf` (case-insensitive);
- TLS material: a client certificate and key pair for a remote endpoint, or
  either that pair or a `TransportTokenFile` for a loopback endpoint.

Unknown values, including a stale `TransportType`, `SidecarCommand`,
`IpcTimeoutMs`, or `TransportTlsCa`, are ignored and do not count as
configuration. An empty value counts as absent. `TransportTlsCa` was removed:
server trust comes from the Windows system store only (see
[Trust roots and private CAs](#trust-roots-and-private-cas)).

### Values

All values are strings under the driver key: `REG_SZ`, or `REG_EXPAND_SZ` with
its `%VAR%` references expanded by the host.

| Value | Required | Shape |
|---|---|---|
| `TransportEndpoint` | outside launch mode | `https://host[:port]`, no userinfo/path/query/fragment; not read at all in launch mode |
| `ProtocolType` | yes | `protobuf` (case-insensitive) |
| `TransportTlsCert` | conditional | PEM file, client certificate chain, leaf first |
| `TransportTlsKey` | conditional | unencrypted PEM private key (PKCS#8, PKCS#1, or SEC1) |
| `TransportTlsServerName` | no | DNS name used for verification and SNI; default `127.0.0.1` in launch mode |
| `TransportTokenFile` | no | path; first line, ASCII-trimmed, is the token |
| `TransportIdleTimeoutMs` | no | decimal milliseconds; absent or empty is 300000, `0` disables the host idle close |
| `SidecarLaunch` | no | absolute path to a sidecar executable; present and non-empty enables host launch mode |
| `SidecarLaunchArgs` | launch mode | argument text appended to the executable verbatim (no shell, no expansion, no split); required in launch mode and must contain `{port}` |
| `SidecarLaunchTimeoutMs` | no | decimal milliseconds; absent or empty is 10000, `0` disables the readiness deadline |
| `SidecarIdleTimeoutMs` | no | decimal milliseconds; absent or empty is 300000, `0` disables the idle stop; read only in launch mode |

Paths are absolute, or relative to the DLL directory. The CWD is never the
base, and there is no `~` expansion; a path value stored in a `REG_EXPAND_SZ`
value has its `%VAR%` references expanded as stated above. `TransportTokenFile`
is the only token source; a driver key carrying `transport.token` or
`transport.token.env` is ignored.

`TransportIdleTimeoutMs` bounds the host's idle close: with no request in
flight and no connected connection, the channel closes after that interval and
the next sidecar-backed call reopens it (ADR 0007 §5). A negative,
non-numeric, or overflowing value is present-but-unusable configuration, so a
connect entrypoint reports `IM001`.

The `SidecarLaunch*` values enable a host-launched sidecar (see
[Host-launched sidecar](#host-launched-sidecar) below). They are not aliases
for the retired `SidecarCommand`, `TransportType`, or `IpcTimeoutMs`, which stay
unknown and ignored. A key with no launch value behaves exactly as before.

### Trust roots and private CAs

Server authentication uses the **Windows system trust store, and only that
store**. There is no trust-root value in the driver key: `TransportTlsCa` is
removed and is ignored as an unknown value. The driver does not read a PEM
root bundle, does not replace the store, and does not add a root to it.

- The sidecar's server certificate must chain to a root CA the machine store
  trusts. The sidecar presents any intermediate certificates from its
  `--tls-cert` PEM (leaf first), so only the root must be in the store; a
  public CA works with no local configuration.
- A private or enterprise CA must be distributed to the machine store by OS
  policy (for example AD CS or Group Policy) before the environment is
  allocated. The driver reads whatever the store contains at
  `SQLAllocHandle(ENV)`; a store change needs a new environment.
- A deployment that still sets `TransportTlsCa` is not repaired by the key.
  Remove it and either distribute the root through policy or reissue the
  sidecar certificate from a CA the store already trusts. If the certificate
  does not chain, establish fails closed with `08001`; there is no downgrade.
- The test tiers inject a test root through a feature-gated test seam
  (ADR 0008 decision 11). That seam is absent from the release DLL and is not
  a deployment configuration; do not look for a registry or DSN equivalent.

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
demo needs no second shell or service manager (ADR 0021). It changes only
process lifecycle; the wire, the handshake, and authentication are unchanged,
and a launched sidecar is indistinguishable from an operator-started one.

In launch mode the host owns the address: it chooses a free loopback port and
dials `https://127.0.0.1:<port>`. No `TransportEndpoint` is needed, and a
configured one is ignored.

```text
ProtocolType            = protobuf
TransportTokenFile      = sidecar.token
SidecarLaunch           = C:\Program Files\flex-odbc\flex-odbc-mock-sidecar.exe
SidecarLaunchArgs       = --tls-cert "server.pem" --tls-key "server-key.pem" --bind 127.0.0.1:{port} --token-file "sidecar.token"
SidecarLaunchTimeoutMs  = 10000
SidecarIdleTimeoutMs    = 300000
```

- **Present but unusable is `IM001`.** `SidecarLaunch` must be an absolute,
  existing file, `SidecarLaunchArgs` must be present and contain `{port}`, both
  timeouts must parse, and the TLS/token material must satisfy the loopback
  credential rule (a token file or a client certificate pair). A launch-only key
  is *present* configuration, so its missing `ProtocolType` is `IM001`, never
  `IM002`.
- **Authentication still applies.** A launched sidecar is authenticated exactly
  as a loopback server (TLS plus a token or client certificate). Launch mode
  adds no anonymous path and puts no secret on the command line.
  `SidecarLaunchArgs` is one verbatim string: the host never invokes a shell,
  expands `%VAR%`, or splits it.
- **The host chooses the port.** At each spawn the host binds a loopback
  listener on port 0, reads the assigned port, releases the listener, and
  replaces every `{port}` in `SidecarLaunchArgs` with the decimal port; it then
  dials `https://127.0.0.1:<port>`. The substitution is literal. Because the
  listener is released before the child binds, another process can take the
  port; if the child exits before it is ready the host chooses a new port and
  retries, up to 3 spawn attempts within `SidecarLaunchTimeoutMs`, and the
  failed attempt is invisible to the application. `TransportTlsServerName`
  still names the certificate identity, so a certificate for a DNS name works
  without pinning the address; it defaults to `127.0.0.1`.
- **Spawn and readiness.** The executable is quoted as the first command-line
  token and the substituted args are appended; the host environment is
  inherited, the child's current directory is the executable's directory, no
  stdio pipes are created, and the child joins the process-wide kill-on-close
  Job Object so it dies with the host. A nesting refusal is reported on stderr
  and is not fatal. The host then dials the chosen port, retrying
  connection-level failures until `SidecarLaunchTimeoutMs` (absent/empty
  `10000`, `0` disables); it stops retrying if the child exits. A TLS trust
  rejection and a listener that has not finished its TLS startup both surface as
  a closed connection, so a freshly spawned child gets a bounded 2 s readiness
  settle: a failed handshake against an endpoint that already accepts is retried
  only inside that window and then fails, while an authentication rejection
  fails immediately (the settle is recorded in `docs/deferred.md`).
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
  gone. The next sidecar-backed call draws a new port, relaunches the child
  under the same values, and dials the new endpoint; environment handles stay
  valid. A connected-but-idle connection holds both its channel and the
  process.
- **Failure mapping.** A crash or early exit of a live process is `08S01` and is
  not respawned under that environment; a new environment may launch a
  replacement. A child that exits before readiness or misses the deadline
  fails the environment allocation, with details on stderr.

### Remote with mutual TLS

```text
TransportEndpoint      = https://sidecar.example.internal:443
ProtocolType           = protobuf
TransportTlsCert       = client.pem
TransportTlsKey        = client-key.pem
# Optional; never a substitute for the client certificate:
TransportTokenFile     = sidecar.token
```

Remote (non-loopback) endpoints **require** `TransportTlsCert` plus
`TransportTlsKey`; a bearer token does not replace mutual TLS. The server
certificate must chain to the Windows system trust store; a private or
enterprise root is distributed to the machine store by OS policy, not named in
the driver key (see [Trust roots and private CAs](#trust-roots-and-private-cas)).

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
  is remote and requires mutual TLS.
- Syntax is validated when the configuration is parsed (no I/O); DNS resolution
  and the loopback decision happen at `SQLAllocHandle(ENV)`. A resolution
  failure or an empty answer is `IM001`.

## Provisioning authentication material

All material is read once at `SQLAllocHandle(SQL_HANDLE_ENV)`. There is no
in-process reload, rotation, renegotiation, or reconnect: a changed client
certificate, a system store changed after allocation, or a changed token
requires a new environment. Producing,
delivering, and rotating that material is deployment tooling; the runbook is
[Credential lifecycle and rotation](#credential-lifecycle-and-rotation) below,
and the contract is ADR 0008 decision 10.

### Certificates and keys

- PEM only for configured client material. DER and PKCS#12 files, encrypted
  private keys and passphrases, and the Windows certificate store as a
  client-identity source are not read in v1. Server trust roots come from the
  Windows system store only; there is no PEM root-bundle value.
- The client certificate file is the chain, leaf first. The key must match the
  leaf. The pair is validated locally at `SQLAllocHandle(ENV)`: a mismatched
  pair is `IM001` and never reaches the TLS handshake. Paths may appear in the
  diagnostic; PEM contents and key bytes never do.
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

The host reads every credential once at `SQLAllocHandle(SQL_HANDLE_ENV)`; the
sidecar reads its copy once at start. Neither reloads, refreshes, renegotiates,
or reconnects. Minting, distribution, ACLs, and rotation ordering are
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
under one service account. The host does not spawn the sidecar, and v1 has no
inherited-handle bootstrap.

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

The Rust server SDK is `crates/flex-odbc-server`, built unconditionally. The C#
and Java samples implement the same server contract (Kestrel/ASP.NET Core gRPC
and Netty) and run a gRPC server by default. The Rust sample is shown here:

```text
rust-sidecar --tls-cert <PEM> --tls-key <PEM>
    [--bind <ADDR>] [--client-ca <PEM>] [--token-file <PATH>]
    [--idle-timeout-ms <N>]
```

The C# (`CSharpSidecar.dll ...`) and Java (`java-sidecar.jar ...`) samples take
the same flags; see their READMEs for the language-specific build commands.

- `--bind` defaults to `127.0.0.1:8443`; `127.0.0.1:0` asks the OS for an
  ephemeral port and prints the bound address on stderr.
- `--tls-cert`/`--tls-key` are required. At least one of `--client-ca`
  (mutual TLS) or `--token-file` (bearer token) is required; there is no
  anonymous mode.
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
- Logs go to stderr only; the wire is gRPC, not a stdio stream.

The server SDK's idle policy closes a channel after `DEFAULT_IDLE_TIMEOUT`
(300 seconds) with no activity. A connected connection counts as activity: the
close requires no call in flight and no connection under the channel's session
connected, so a channel with an open connection stays live until the last
connection disconnects. `--idle-timeout-ms 0` disables the idle close.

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
  connected connection, the host closes an idle channel after
  `TransportIdleTimeoutMs` and reopens it transparently on the next
  sidecar-backed call (ADR 0007 §5). `SQLFreeHandle(ENV)` sends `free_env`
  only when the channel is open and closes it. A channel closed by the server
  or lost to a transport failure is not reopened, so a later call on that
  session fails fast.

## Failure SQLSTATEs

| Condition | SQLSTATE |
|---|---|
| Missing or invalid key, unreadable or malformed PEM, cert/key pair mismatch, unreadable or empty token source, invalid token value, invalid endpoint syntax, a loopback endpoint with neither a client certificate nor a token, a remote endpoint without mutual TLS | `IM001` |
| `SidecarLaunch` relative, missing, or a directory; `SidecarLaunchArgs` absent or without `{port}`; launch mode with neither a token file nor a client certificate pair; a loopback port that cannot be chosen | `IM001` |
| TLS handshake failure, untrusted/expired/hostname-mismatched server certificate, rejected client certificate, required token rejected on the first call, unreachable endpoint | `08001` |
| A later call rejected as `UNAUTHENTICATED`/`PERMISSION_DENIED`, expired or revoked token, closed channel, transport failure mid-operation | `08S01` |
| A chosen port taken before the launched child binds | No SQLSTATE: the host chooses another port and retries (up to 3 spawn attempts within `SidecarLaunchTimeoutMs`); exhausting them fails the allocation like a channel or handshake failure |

In launch mode a configured `TransportEndpoint` is ignored, so an operator
cannot pin a port; the host chooses it. A port lost between the host's draw and
the child's bind is retried with a new port (up to 3 spawn attempts within
`SidecarLaunchTimeoutMs`); the application sees only the final outcome. A lost
port that exhausts the attempts or the deadline, and a readiness deadline that
expires with a live child, fail the environment allocation like a channel or
handshake failure, with details on stderr because no handle exists.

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
- The sample data comes from `FLEX_ODBC_SAMPLE_DATA`; the harness sets it for
  every sidecar it starts.
- Troubleshoot from the sidecar's stderr. A TLS or authentication failure is
  summarized by category; secrets are never logged.
- Rotating a certificate, a system-store root, or a token means allocating a
  new environment after deployment tooling updates the material; an existing
  environment keeps the material it read. Follow
  [Rotating a token](#rotating-a-token) and the certificate steps above.

## Documentation follow-ups

- `docs/architecture/code-map.md` and `docs/architecture/design-review.md` are
  git-ignored generated snapshots. Refresh them with the `architecture-cartographer`
  and `architecture-evaluator` agents after a structural change; this guide is
  the tracked operator reference.
