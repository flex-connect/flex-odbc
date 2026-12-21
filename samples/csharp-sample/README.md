# C# sidecar sample

A working C# sidecar for the flex-odbc host (requires .NET 10). It speaks
protocol version 1 over the unary `Sidecar.Call` gRPC method on a TLS
listener. The host opens one channel per ODBC environment and creates one
application session per accepted channel. This is the reduced CSV starter
(ADR 0015): it answers two fixture queries, `customer_types` and
`longvarchar_200kb`; every other data operation, catalog request, forwarded
attribute, and `SQLSetPos` is `SQL_ERROR`/`HYC00` with a diagnostic (never
`IM001`). The catalog has two keys, the host normalizer's ANSI output for
`customer_types` and `longvarchar_200kb`; the host normalizes unconditionally
(ADR 0017 §7), so an unnormalized T-SQL spelling misses and is `HYC00`.
`prepare` and `describe_param` stay implemented so the harness lifecycle marker
probe runs.
The implementer-facing contract is
[docs/developer/sidecar-guide.md](../../docs/developer/sidecar-guide.md).

## Build

```powershell
dotnet build samples\csharp-sample\src\Sidecar.csproj -c Debug
# -> samples\csharp-sample\src\bin\Debug\net10.0\CSharpSidecar.dll
```

## Run the server

The host is always the gRPC client and connects to the `TransportEndpoint` in
the driver key; by default it does not start the process. Start the server
first:

```powershell
dotnet samples\csharp-sample\src\bin\Debug\net10.0\CSharpSidecar.dll `
  --tls-cert server.pem --tls-key server-key.pem `
  --client-ca client-ca.pem --bind 127.0.0.1:8443
```

```text
csharp-sidecar --tls-cert <PEM> --tls-key <PEM>
    [--bind <ADDR>] [--client-ca <PEM>] [--token-file <PATH>]
    [--idle-timeout-ms <N>] [--principal <NAME>]
csharp-sidecar --launch-material-stdin [--bind <ADDR>]
    [--idle-timeout-ms <N>] [--principal <NAME>]
```

- `--tls-cert` and `--tls-key` are required. At least one of `--client-ca`
  (mutual TLS) or `--token-file` (bearer token; first ASCII-trimmed line) is
  required; there is no anonymous or plaintext mode.
- `--launch-material-stdin` is a bare flag: the server reads the TLS
  certificate chain, private key, and bearer token from stdin before it binds,
  and no material file is opened. The payload is three blocks, each a 4-byte
  little-endian length followed by exactly that many bytes: certificate chain
  PEM (leaf first), unencrypted private-key PEM (PKCS#8, PKCS#1, or SEC1), and
  the bearer token. The whole payload is capped at 1 MiB. The token is
  ASCII-trimmed and must then be non-empty printable ASCII (no CR, LF, NUL, or
  non-ASCII byte; an interior space is legal). The key must match the leaf
  certificate.
- `--launch-material-stdin` cannot be combined with `--tls-cert`, `--tls-key`,
  `--token-file`, or `--client-ca`; with the flag, `--tls-cert`/`--tls-key` are
  not required and mutual TLS is unavailable. A malformed or mismatched
  payload is a stderr error that contains no secret and opens no listener.
  The host still passes the file flags until `7-launch-owned-material`; this
  flag is for an operator or supervisor that owns the child's stdin.
- `--bind` defaults to `127.0.0.1:8443` and `--idle-timeout-ms` to 300000;
  `--idle-timeout-ms 0` disables the idle close.
- A missing value, unknown flag (including the removed `--odbc`), unreadable
  file, or invalid configuration is a stderr usage error and a nonzero exit.
- Each accepted channel gets one session; a `free_env` reply, channel close,
  idle close, or shutdown runs its cleanup exactly once. Log to stderr only. A
  successful bind writes `csharp-sidecar: grpc listening on <addr>` to stderr.

## Use it with the driver

The driver reads only the registered `ODBCINST.INI` driver key. Register a
driver key for the endpoint the server listens on:

```text
TransportEndpoint  = https://127.0.0.1:8443
ProtocolType       = protobuf
# Server trust comes from the Windows system store; there is no TransportTlsCa value.
TransportTlsCert   = client.pem
TransportTlsKey    = client-key.pem
```

A loopback deployment may use `TransportTokenFile = sidecar.token` instead of
`TransportTlsCert`/`TransportTlsKey`. There is no `driver.properties` and no
`FLEX_ODBC_CONFIG`; the process current directory is never searched. Paths are
absolute or relative to the DLL directory.

To let the driver start this server instead, add `SidecarLaunchExecutable` (the absolute
path to the built `CSharpSidecar` executable) to the key; `SidecarLaunchArgs` is
optional. Do not add the bind or material flags: in launch mode the host mints
the token and an ephemeral certificate per spawn, appends `--bind
127.0.0.1:<port>` and `--launch-material-stdin`, and writes the payload to the
server's stdin. No `TransportEndpoint` is needed and a configured one is
ignored: the host chooses the loopback port at each spawn. Configured args that
set `--bind`/`-bind` or contain `{port}` are `IM001`. The host then spawns the
process at the first environment allocation, shares it across environments, and
stops it after `SidecarIdleTimeoutMs` with no connected connection. See
[docs/developer/grpc-deployment.md](../../docs/developer/grpc-deployment.md#host-launched-sidecar).

The CSV backend loads `customers.csv` and `orders.csv` from the directory named
by `FLEX_ODBC_SAMPLE_DATA` when it creates a channel's session; an unset
variable or a missing or malformed file rejects that channel and is reported
on stderr.

## Data-source authentication

The sidecar advertises `supports_auth_material`, `supports_auth_config`,
`supports_integrated_auth`, and `supports_certificate_auth` in its hello reply
(ADR 0009, ADR 0011). It answers `auth_config` with anonymous, Basic,
integrated, and certificate as the accepted methods and no required family,
and `connect` accepts `AnonymousAuth`, `BasicAuth`, `IntegratedAuth`, or
`CertificateAuth`; any other received family is rejected with `28000`. The
integrated marker is acknowledged only: the CSV backend records its `allow_ui`
value and performs no real SSPI exchange or credential prompt (ADR 0011
decision 2). The certificate marker is routed only: the CSV backend records
whether the source is a store or a file and loads no real certificate, store,
file, or TLS client certificate. A malformed `AuthMaterial` (no single kind,
an empty required field, or a non-`Bearer` token type) is `HY000`. When the
host sends no `auth`
field, the sample parses credentials from the connection string. The sidecar
never logs the connection string or the material.

## Test

```powershell
dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --nologo
```

The suite includes the gRPC server tests: TLS loopback with a generated client,
per-channel sessions and cleanup, auth before dispatch, cancel/`HY008`,
configuration validation and redaction, and flag parsing.

The harness can drive the compiled DLL as an external process. It appends its
own TLS material flags, so pass a bare command line. The starter runs the
lifecycle plus its two query cases, not the function-replay wave:

```powershell
$sidecar = "dotnet samples\csharp-sample\src\bin\Debug\net10.0\CSharpSidecar.dll"
cargo run -p flex-odbc-test-harness -- --library --queries --case customer_types `
  --case longvarchar_200kb --sidecar $sidecar
```

## Layers

```text
Program -> server -> controller -> backend -> model
                                     |          |
                                     +-> view --+-> data
```

- `Program.cs` — composition root.
- `Model/` — fixture entities, result metadata, row values, cursor and page
  policy, the marker scan, and normalized-query dispatch. No protobuf.
- `Data/` — CSV discovery, headers, parsing, and validation. No protobuf.
- `View/` — protobuf `Result`/`Page`/`Row`/`Cell` projection and response
  factories.
- `Backend/` — `ISidecarBackend` and the CSV starter backend; owns
  connection/cursor state and SQLSTATE decisions.
- `Controller/` — `RequestRouter` and the environment/connection/statement
  handlers.
- `Server/` — `GrpcServer.cs` owns the TLS listener and per-channel lifecycle;
  `GrpcService.cs` handles auth, cancel interception, and dispatch;
  `GrpcSession.cs` holds the session state; `GrpcOptions.cs` parses the flags.

Log to stderr only. Echo `protocol_version` and `request_id`; the host
validates both.
