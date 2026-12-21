# Java sidecar sample

A working Java sidecar for the flex-odbc host (requires JDK 21 and Maven). It
speaks protocol version 1 over the unary `Sidecar.Call` gRPC method on a TLS
listener. The host opens one channel per ODBC environment and creates one
application session per accepted channel. H2 is the backend: it seeds a named
in-memory H2 database from the source CSVs and executes the host-normalized
ANSI text. The implementer-facing contract is
[docs/developer/sidecar-guide.md](../../docs/developer/sidecar-guide.md).

A step-by-step Power BI Desktop demo is in [docs/developer/java-power-bi-demo.md](../../docs/developer/java-power-bi-demo.md).

The catalog keys are the host normalizer's ANSI output; the host normalizes
unconditionally (ADR 0017 §7), so a raw T-SQL spelling that reaches the backend
misses with `HYC00`. `prepare`
accepts any text with no metadata, deferring validation to execute.

## Build

```powershell
mvn -B -f samples\java-sample\pom.xml verify
# -> samples\java-sample\target\java-sidecar.jar
```

`verify` runs checkstyle and the JUnit tests; `package -DskipTests` builds the
executable jar only. The shaded jar's manifest class is
`dev.flexconnect.odbc.Main`.

## Run the server

The host is always the gRPC client and connects to the `TransportEndpoint` in
the driver key; by default it does not start the process. Start the server
first:

```powershell
java -jar samples\java-sample\target\java-sidecar.jar `
  --tls-cert server.pem --tls-key server-key.pem `
  --client-ca client-ca.pem --bind 127.0.0.1:8443
```

```text
java-sidecar --tls-cert <PEM> --tls-key <PEM>
    [--bind <ADDR>] [--client-ca <PEM>] [--token-file <PATH>]
    [--idle-timeout-ms <N>]
java-sidecar --launch-material-stdin [--bind <ADDR>]
    [--idle-timeout-ms <N>]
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
- A missing value, unknown flag, unreadable file, or invalid configuration is
  a stderr usage error and a nonzero exit.
- Each accepted channel gets one session; a `free_env` reply, channel close,
  idle close, or shutdown runs its cleanup exactly once. Log to stderr only. A
  successful bind writes `java-sidecar: grpc listening on <addr>` to stderr.
- `FLEX_ODBC_SAMPLE_BACKEND` selects the backend: unset, blank, or `h2` is H2;
  any other value is a stderr usage error and exit 2. It is an environment
  variable, not a command-line flag.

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

To let the driver start this server instead, set `SidecarLaunchExecutable` to the JDK's
`java.exe` and `SidecarLaunchArgs` to `-jar <path>\java-sidecar.jar`. Do not add
the bind or material flags: in launch mode the host mints the token and an
ephemeral certificate per spawn, appends `--bind 127.0.0.1:<port>` and
`--launch-material-stdin`, and writes the payload to the JVM's stdin, which this
sample accepts. No `TransportEndpoint` is needed and a configured one is
ignored: the host chooses the loopback port at each spawn. Configured args that
set `--bind`/`-bind` or contain `{port}` are `IM001`. The host then spawns the
process at the first environment allocation, shares it across environments, and
stops it after `SidecarIdleTimeoutMs` with no connected connection. See
[docs/developer/grpc-deployment.md](../../docs/developer/grpc-deployment.md#host-launched-sidecar).

The H2 backend loads `customers.csv` and `orders.csv` from the directory named
by `FLEX_ODBC_SAMPLE_DATA` when it creates a channel's session; an unset
variable or a missing or malformed file rejects that channel and is reported on
stderr. It seeds a named in-memory database with a `dbo` schema and lower-cased
identifiers, and executes the normalized ANSI text it receives without
translating T-SQL. The catalog and result metadata come from the checked-in
catalog model.

## Data-source authentication

The sidecar advertises `supports_auth_material`, `supports_auth_config`,
`supports_integrated_auth`, and `supports_certificate_auth` in its hello reply
(ADR 0009, ADR 0011). It answers `auth_config` with anonymous, Basic,
integrated, and certificate as the accepted methods and no required family,
and `connect` accepts `AnonymousAuth`, `BasicAuth`, `IntegratedAuth`, or
`CertificateAuth`; any other received family is rejected with `28000`. The
integrated marker is acknowledged only: the sample records its `allow_ui`
value and performs no real SSPI exchange or credential prompt (ADR 0011
decision 2). The certificate marker is routed only: the sample records whether
the source is a store or a file and loads no real certificate, store, file, or
TLS client certificate. A malformed `AuthMaterial` (no single kind, an empty
required field, or a non-`Bearer` token type) is `HY000`. When the host sends
no `auth`
field, the sample parses credentials from the connection string. The sidecar
never logs the connection string or the material.

## Test

```powershell
mvn -B -f samples\java-sample\pom.xml verify
```

The suite includes the gRPC server tests: TLS loopback with a generated client,
per-channel sessions and cleanup, auth before dispatch, cancel/`HY008`,
configuration validation and redaction, and flag parsing.

The harness can drive the compiled jar as an external process. It appends its
own TLS material flags, so pass a bare command line:

```powershell
cargo run -p flex-odbc-test-harness -- --library --replay --queries `
  --sidecar "java -jar samples\java-sample\target\java-sidecar.jar"
```

## Packages

```text
Main -> server -> controller -> backend -> model
                                  |          |
                                  +-> view --+-> data
```

- `Main` (`dev.flexconnect.odbc`) — composition root.
- `model` — fixture entities, result metadata, row values, cursor and page
  policy, and normalized-query dispatch. No protobuf.
- `data` — CSV discovery, headers, parsing, and validation. No protobuf.
- `view` — protobuf `Result`/`Page`/`Row`/`Cell` projection and response
  factories.
- `backend` — `SidecarBackend`, `H2Backend` (the sample's H2 wire and seam, with
  JDBC confined to that class), and the shared `WireBackend` wire layer. Owns
  connection/cursor state and SQLSTATE decisions.
- `controller` — `RequestRouter` and the environment/connection/statement
  handlers.
- `server` — `GrpcServer` owns the TLS listener and per-channel lifecycle;
  `GrpcService` handles auth, cancel interception, and dispatch;
  `GrpcSession` holds the session state; `GrpcOptions` parses the flags.

Log to stderr only. Echo `protocol_version` and `request_id`; the host
validates both.
