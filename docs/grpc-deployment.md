# gRPC transport deployment and operator guide

`TransportType=grpc` runs the sidecar behind a remote, TLS-only gRPC endpoint
instead of the default stdin/stdout pipe. The host is always the client: it
connects to `TransportEndpoint` at `SQLAllocHandle(SQL_HANDLE_ENV)` and drives
the same version-1 `Request`/`Response` envelope over the unary
`Sidecar.Call` RPC. This guide is the operator reference for building,
configuring, provisioning, and troubleshooting that deployment. The design
decisions are in [ADR 0007](adr/0007-grpc-transport.md) (transport) and
[ADR 0008](adr/0008-grpc-auth.md) (authentication material).

The gRPC transport is not a second wire protocol. It reuses `proto/*.proto` and
`PROTOCOL_VERSION = 1`; the envelope is unchanged and the 4-byte frame prefix
stays pipe-only.

## Build and feature gating

The gRPC client and the Rust server SDK are behind the `grpc` feature. A
default build compiles no tonic, keeps the pipe loop, and stores `IM001` for a
`grpc` configuration at environment allocation.

```powershell
# Driver DLL with the gRPC client
cargo build --release -p flex-odbc --features grpc

# Rust sample sidecar with the gRPC server
cargo build -p flex-odbc-rust-sample --features grpc

# gRPC unit tests (client, server, end-to-end harness)
cargo test -p flex-odbc --features grpc --lib -- --test-threads=1
cargo test -p flex-odbc-test-harness --features grpc --test grpc_conformance -- --test-threads=1
```

`scripts/test.ps1` and the default CI `build-test` job stay feature-free; the
opt-in `grpc-conformance` CI job runs the feature build, tests, and the DLL
query wave. See [BUILD.md](../BUILD.md) for the full command set.

## Configuration

Configuration comes only from the resolved `ODBCINST.INI` driver key
(`HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>`, 64-bit view). There is no
`driver.properties` and no `FLEX_ODBC_CONFIG`; the process CWD is never
searched. The test tiers use `FLEX_ODBC_ODBCINST_ROOT` (a path relative to
`HKCU`) instead of `HKLM`; production never sets it.

A `grpc` configuration:

- sets `TransportType=grpc` and `TransportEndpoint=https://host[:port]`;
- sets `ProtocolType=protobuf`;
- must **not** set `SidecarCommand` (a pipe setting, rejected as inapplicable,
  `IM001`);
- may set `IpcTimeoutMs` (the same per-request deadline as the pipe).

Any TLS or token-file value present under `TransportType=pipe` is also
inapplicable (`IM001`). An empty value counts as absent.

### Values

All values are `REG_SZ` under the driver key.

| Value | Required | Shape |
|---|---|---|
| `TransportEndpoint` | yes | `https://host[:port]`, no userinfo/path/query/fragment |
| `ProtocolType` | yes | `protobuf` (case-insensitive) |
| `IpcTimeoutMs` | no | per-request deadline in ms; default 30000, `0` disables |
| `TransportTlsCa` | no (system roots when absent) | PEM file of trust roots |
| `TransportTlsCert` | conditional | PEM file, client certificate chain, leaf first |
| `TransportTlsKey` | conditional | unencrypted PEM private key (PKCS#8, PKCS#1, or SEC1) |
| `TransportTlsServerName` | no | DNS name used for verification and SNI |
| `TransportTokenFile` | no | path; first line, ASCII-trimmed, is the token |

Paths are absolute, or relative to the DLL directory. The CWD is never the
base, and there is no `~` or environment-variable expansion. The former
`transport.token` (literal) and `transport.token.env` sources are removed; the
token file is the only source.

## Deployment shapes

### Local (loopback) with mutual TLS

```text
TransportType          = grpc
TransportEndpoint      = https://127.0.0.1:8443
ProtocolType           = protobuf
TransportTlsCa         = ca.pem
TransportTlsCert       = client.pem
TransportTlsKey        = client-key.pem
```

The server certificate must be valid for `127.0.0.1`. A certificate issued for
`localhost` is usable with either `https://localhost:8443` or
`TransportTlsServerName=localhost`; the override changes only the verification
and SNI name, never the connect target.

### Local (loopback) with a bearer token

```text
TransportType          = grpc
TransportEndpoint      = https://127.0.0.1:8443
ProtocolType           = protobuf
TransportTlsCa         = ca.pem
TransportTokenFile     = sidecar.token
```

Loopback still uses TLS; there is no plaintext mode. A loopback token may come
**only** from `TransportTokenFile`. The former `transport.token.env` and
literal `transport.token` sources do not exist. At least one credential is
required, so an anonymous loopback channel cannot be configured.

### Remote with mutual TLS

```text
TransportType          = grpc
TransportEndpoint      = https://sidecar.example.internal:443
ProtocolType           = protobuf
TransportTlsCa         = corp-root.pem
TransportTlsCert       = client.pem
TransportTlsKey        = client-key.pem
# Optional; never a substitute for the client certificate:
TransportTokenFile     = sidecar.token
```

Remote (non-loopback) endpoints **require** `TransportTlsCert` plus
`TransportTlsKey`; a bearer token does not replace mutual TLS. When
`TransportTlsCa` is absent, the Windows system trust store is used. When it is
set, the server chain is validated against exactly those roots; the value
selects the root set and does not add to the system store.

A load balancer alias or an IP-reached endpoint whose certificate names a
different host sets `TransportTlsServerName`:

```text
TransportEndpoint      = https://203.0.113.10:443
TransportTlsServerName = sidecar.example.internal
```

### Endpoint grammar and loopback classification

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
in-process reload, rotation, renegotiation, or reconnect: a changed
certificate, trust root, or token requires a new environment.

### Certificates and keys

- PEM only. DER, PKCS#12, encrypted private keys and passphrases, and the
  Windows certificate store are not read in v1.
- The client certificate file is the chain, leaf first. The key must match the
  leaf. A mismatched pair is detected at the TLS handshake and reported as
  `08001`.
- The server certificate must chain to `TransportTlsCa` (or the system roots)
  and be valid for the endpoint host or `TransportTlsServerName`.
- TLS 1.2 or later is required; TLS 1.3 is preferred. There is no skip-verify,
  insecure, cipher, ALPN, or minimum-version key.

A minimal local PKI can be minted for testing with `openssl` (or the harness's
`rcgen` test PKI). Keep the CA key offline in a real deployment:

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
  account that runs the driver, for example:
  `icacls sidecar.token /inheritance:r /grant:r "%USERNAME%:R"`.
- A non-empty value that cannot yield a token (unreadable or empty file) is
  `IM001`; it does **not** fall through to another source.
- The former `transport.token.env` and literal `transport.token` sources are
  removed; a driver key carrying those names is ignored.
- The token must be a legal gRPC metadata value: non-empty and every byte
  visible ASCII (`0x20..=0x7E`) or HTAB.
- The host sends `authorization: Bearer <token>` on every `Call`, including the
  out-of-band cancel call. The token is never placed in the envelope.
- Secrets are held behind a redacted type and best-effort zeroized on drop.
  Diagnostics may name the failing key or path; they never contain the token,
  key bytes, PEM contents, or the `Authorization` header.

## Server side

The Rust server SDK is `crates/flex-odbc-server` (feature `grpc`). The C# and
Java samples implement the same server contract (Kestrel/ASP.NET Core gRPC and
Netty) and expose the same `--grpc` flag surface. The Rust sample is shown
here:

```text
rust-sidecar --grpc --tls-cert <PEM> --tls-key <PEM>
    [--bind <ADDR>] [--client-ca <PEM>] [--token-file <PATH>]
    [--idle-timeout-ms <N>]
```

The C# (`CSharpSidecar.dll --grpc ...`) and Java (`java-sidecar.jar --grpc
...`) samples take the same flags; see their READMEs for the language-specific
build commands.

- `--bind` defaults to `127.0.0.1:8443`; `127.0.0.1:0` asks the OS for an
  ephemeral port and prints the bound address on stderr.
- `--tls-cert`/`--tls-key` are required. At least one of `--client-ca`
  (mutual TLS) or `--token-file` (bearer token) is required; there is no
  anonymous mode.
- The listener is TLS-only, enforces the 64 MiB message bound, authenticates
  before dispatch, and intercepts cancel with `HY008` for the cancelled call.
- One application session is created per accepted channel and cleaned up
  exactly once on a `free_env` reply, channel close, idle close, or server
  shutdown.
- Logs go to stderr only; the protocol never uses stdout.

The server SDK's idle policy closes a channel after `DEFAULT_IDLE_TIMEOUT`
(300 seconds) with no activity, and never while a call is in flight.
`--idle-timeout-ms 0` disables the idle close.

## Timeouts, cancellation, and session fate

- `ipc.timeout.ms` (default 30000, `0` disables) bounds every request. On
  expiry the gRPC transport cancels the in-flight RPC; the session stays alive
  and later requests proceed (ADR 0007 §3). The timed-out request reports
  `08001` while establishing and `08S01` on an established connection.
- A user `SQLCancel`/`SQLCancelHandle` is a second unary call with the same
  deadline. The sidecar's hello advertises `supports_cancel`; a server that
  does not advertise it never receives a cancel frame.
- ADR 0008 §6 fixes a five-second `ABORT_GRACE` backstop before the channel is
  torn down. Its deterministic trigger is deferred in v1: `abort` cancels the
  in-flight tokens and pushes an `Aborted` sentinel so `recv` returns
  deterministically. See [docs/deferred.md](deferred.md).
- The client imposes an internal 1-second connect timeout so an unreachable
  endpoint fails fast. The 64 MiB message bound applies in both directions.
- There is no reconnect and no pooling. `SQLFreeHandle(ENV)` sends `free_env`
  and closes the channel; a later call on a dead session fails fast.

## Failure SQLSTATEs

| Condition | SQLSTATE |
|---|---|
| Missing or invalid key, unreadable or malformed PEM, unreadable or empty token source, invalid token value, invalid endpoint syntax, loopback token from env/literal, auth key under `pipe`, `grpc` in a default build | `IM001` |
| TLS handshake failure, cert/key mismatch, untrusted/expired/hostname-mismatched server certificate, rejected client certificate, required token rejected on the first call, unreachable endpoint | `08001` |
| A later call rejected as `UNAUTHENTICATED`/`PERMISSION_DENIED`, expired or revoked token, closed channel, transport failure mid-operation | `08S01` |

A local configuration defect is never `08001`: the environment is allocated
host-only with the stored `IM001`, and the connect entrypoints report it.
An establish-time authentication failure also leaves a host-only environment,
but records `08001`; `08S01` applies only after a session exists. There is no
retry and no reconnect after any of these failures.

## Operations and verification

- A deployment can be exercised without a database through the harness:
  `cargo build -p flex-odbc-test-harness --features grpc`, then
  `target\debug\flex-odbc-test-harness.exe --dll <dll> --grpc --queries`
  (or `--replay`). This starts an in-process TLS CSV server and drives the
  same lifecycle and golden tiers as the pipe.
- The sample data comes from `FLEX_ODBC_SAMPLE_DATA`; the harness sets it on
  every spawn.
- Troubleshoot from the sidecar's stderr. A TLS or authentication failure is
  summarized by category; secrets are never logged.
- Rotating a certificate, trust root, or token means allocating a new
  environment after updating the material; an existing environment keeps the
  material it read.

## Documentation follow-ups

- `docs/architecture/code-map.md` and `docs/architecture/design-review.md` are
  git-ignored generated snapshots. Refresh them with the `code-cartographer`
  and `architecture-evaluator` agents after a structural change; this guide is
  the tracked operator reference.
- `.claude/rules/wire-protocol.md` still describes the pipe-only wire and
  should mention the gRPC unary service and metadata authentication. The queue
  harness guards `.claude/`, so this is recorded in
  [docs/deferred.md](deferred.md) for an interactive session.
