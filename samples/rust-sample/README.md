# Rust sidecar sample

A minimal, working sidecar for the flex-odbc host. It speaks protocol version 1
over the unary `Sidecar.Call` gRPC method on a TLS listener. The host opens one
channel per ODBC environment and creates one application session per accepted
channel. The implementer-facing contract is
[docs/developer/sidecar-guide.md](../../docs/developer/sidecar-guide.md).

This is a reduced starter sample (ADR 0015). It answers the `customer_types`
all-types fixture query and the `longvarchar_200kb` 200 KB `LONGVARCHAR` fixture
query, and returns `HYC00` for every other statement, catalog call, and
forwarded attribute, declaring those gaps in its `hello` reply.
The catalog has two keys, the host normalizer's ANSI output for `customer_types`
and `longvarchar_200kb`; the host normalizes unconditionally (ADR 0017 §7), so
an unnormalized T-SQL spelling misses and is `HYC00`. `prepare` accepts any text
and `describe_param` reports `VARCHAR(10 * n)` for its markers, which keeps the
shared lifecycle tier runnable.

## Build

```powershell
cargo build -p flex-odbc-rust-sample
# -> target\debug\rust-sidecar.exe
```

In the developer bundle (`flex-odbc-<version>-dev-x64.zip`), the `crates/`
directory and the workspace `Cargo.toml` sit at the extracted root, so
`cargo build -p flex-odbc-rust-sample` works from the extracted root. It needs
a Rust toolchain and fetches crates from crates.io.

## Run the server

The host is always the gRPC client and connects to the `TransportEndpoint` in
the driver key; it does not start the process. Start the server first:

```powershell
target\debug\rust-sidecar.exe --tls-cert server.pem --tls-key server-key.pem `
  --client-ca client-ca.pem --bind 127.0.0.1:8443
```

```text
rust-sidecar --tls-cert <PEM> --tls-key <PEM>
    [--bind <ADDR>] [--client-ca <PEM>] [--token-file <PATH>]
    [--idle-timeout-ms <N>]
rust-sidecar --launch-material-stdin [--bind <ADDR>]
    [--idle-timeout-ms <N>]
```

- `--bind` defaults to `127.0.0.1:8443`; `--bind 127.0.0.1:0` asks the OS for
  an ephemeral port and reports it on stderr
  (`rust-sidecar: grpc listening on <addr>`).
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
- `--idle-timeout-ms` defaults to `300000`; `0` disables the idle close.
- A missing value, unknown flag, unreadable file, or invalid configuration is
  a stderr usage error and a nonzero exit.
- The SDK owns cancel interception. The hello advertises `supports_cancel`, and
  a cancelled call reports `HY008`. Each call also receives a cloneable
  `CancelToken`; the CSV handler checks it in every source-row and page-row loop
  and returns `HY008` itself, so a scan stops promptly instead of running to
  completion.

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
absolute or relative to the DLL directory. `scripts\build-sdk.ps1 -Register
-TransportEndpoint ... -TokenFile ...` writes the connection values.

To let the driver start this server instead, add `SidecarLaunchExecutable` (the absolute
path to `rust-sidecar.exe`) to the key; `SidecarLaunchArgs` is optional. Do not
add the bind or material flags: in launch mode the host mints the token and an
ephemeral certificate per spawn, appends `--bind 127.0.0.1:<port>` and
`--launch-material-stdin`, and writes the payload to the child's stdin, which
this sample accepts. No `TransportEndpoint` is needed and a configured one is
ignored: the host chooses the loopback port at each spawn. Configured args that
set `--bind`/`-bind` or contain `{port}` are `IM001`. The host then spawns the
process at the first environment allocation, shares it across environments, and
stops it after `SidecarIdleTimeoutMs` with no connected connection. See
[docs/developer/grpc-deployment.md](../../docs/developer/grpc-deployment.md#host-launched-sidecar).

The sidecar accepts any non-empty connection string and rejects strings
containing `FAIL` so the error path can be exercised. It loads the fixture
`customers.csv` and `orders.csv` from the directory named by
`FLEX_ODBC_SAMPLE_DATA` when it creates a channel's session; an unset variable
or a missing or malformed file rejects that channel and is reported on stderr.
The harness sets the variable to `test-data` for every sidecar it starts.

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

Unit tests run inside the sample crate:

```powershell
cargo test -p flex-odbc-rust-sample
```

Functional conformance is external: build the binary, then let the harness
drive it as a separate process. The sample crate has no dependency on the
harness.

```powershell
cargo build -p flex-odbc-rust-sample
cargo build -p flex-odbc-test-harness
cargo run -p flex-odbc-test-harness -- --library --sidecar `
  "target\debug\rust-sidecar.exe"
cargo run -p flex-odbc-test-harness -- --dll target\release\flex_odbc.dll `
  --sidecar "target\debug\rust-sidecar.exe"
cargo run -p flex-odbc-test-harness -- --library --queries --case customer_types `
  --case longvarchar_200kb --sidecar "target\debug\rust-sidecar.exe"
```

The harness appends its own `--tls-cert`, `--tls-key`, `--bind 127.0.0.1:0`,
and `--token-file` flags to each `--sidecar` command, so pass a bare command
line. `scripts/test.ps1` builds all three samples and runs the lifecycle plus
`--queries --case customer_types --case longvarchar_200kb` against this sample
and the C# starter; only the Java sample runs the replay/query/parameter wave,
and its default wave is `--strict-acceptance`.

## Extend it

The crate is a library (`src/lib.rs`) plus a thin `src/main.rs`. The layers are:

```text
main -> server -> router -> backend -> model
                            |          |
                            +-> view --+-> data
```

- `model` — fixture entities, result metadata, row values, cursor and page
  policy, the fixture query matcher, and the `?` marker scan. No protobuf.
- `data` — reads `customers.csv` and `orders.csv` from
  `FLEX_ODBC_SAMPLE_DATA` and validates every row. No protobuf.
- `view` — projects the model onto protobuf `Result`/`Page`/`Row`/`Cell` and
  builds response envelopes.
- `backend` — `CsvBackend` in `src/backend/csv_backend.rs` implements the
  `flex-odbc-server` capability traits (`EnvironmentBackend`,
  `ConnectionBackend`, `StatementBackend`, `CatalogBackend`,
  `AttributeBackend`, `InfoBackend`, `AuthRefreshBackend`,
  `AuthConfigBackend`, and `TypeInfoBackend`); it loads the fixture data and
  answers the sample queries:
  - `alloc_env` / `free_env` — load and release client libraries or other
    environment state.
  - `set_env_attr` — apply `SQL_ATTR_ODBC_VERSION` and any future environment
    attributes.
  - `alloc_connect` / `free_connect` — create and release connection objects.
    `alloc_connect` returns the unique nonzero `connection_id`.
  - `connect` / `disconnect` — open and close the data source for a connection
    object, mapping failures to `(sql_state, message)`. `connect` receives the
    optional `AuthMaterial`; when it is present it is authoritative and the
    backend must not parse credentials from the string.
  - `prepare` / `describe_param` — record the statement's `?` markers and
    report `VARCHAR(10 * n)`, nullable, for each one.
  - `exec_direct`, `fetch`, `free_stmt`, `free_cursor`, `more_results` —
    the `customer_types` and `longvarchar_200kb` queries' result metadata and
    bounded pages; every other statement text, and `execute`, are `HYC00`.
  - `get_info` — the DBMS name and version; other information types are
    `HYC00`. The catalog methods forward their `HYC00` gap.
- `router` — `src/backend/mod.rs` builds the SDK `Router` from one
  `Shared<CsvBackend>` with `RouterBuilder` and the sample's `Capabilities`;
  the SDK router routes each envelope to the registered capability trait.
- `server` — `src/grpc.rs` serves the router through the `flex-odbc-server`
  SDK: the TLS listener, per-channel session, authentication, cancel
  interception, the 64 MiB bound, and the idle close.

Every handler returns an `OperationResponse`, a `GetInfoResponse`, or a
`DescribeParamResponse`; the host maps the status, `sql_state`, and
`error_message` to ODBC diagnostics.

## Notes

- Log to stderr only.
- Echo `protocol_version` and `request_id`; the host validates both.
- Keep the 64 MiB message bound in sync with the host.
- One session per channel. Release its state in `close`, which runs once on a
  `free_env` reply, channel close, idle close, or shutdown.
