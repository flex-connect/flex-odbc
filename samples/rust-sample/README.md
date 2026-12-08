# Rust sidecar sample

A minimal, working sidecar for the flex-odbc host. It speaks protocol version 1:
a versioned `Request`/`Response` envelope inside the host's framing,

```
[u32 little-endian length][Request or Response protobuf]
```

on stdin/stdout, one request and one response at a time. The host spawns one
sidecar per ODBC environment and calls `alloc_env` at `SQLAllocEnv`.

## Build

```powershell
cargo build -p flex-odbc-rust-sample
# -> target\debug\rust-sidecar.exe
```

## Use it with the driver

The driver reads only the registered `ODBCINST.INI` driver key. Register it
with `scripts\build-sdk.ps1 -Register`, or create
`HKLM\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc` by hand and set:

```text
SidecarCommand = C:\path\to\flex-odbc\target\debug\rust-sidecar.exe
ProtocolType   = protobuf
```

There is no `driver.properties` and no `FLEX_ODBC_CONFIG`; the process current
directory is never searched. A relative `SidecarCommand` resolves against the
DLL directory.

The sidecar accepts any non-empty connection string and rejects strings
containing `FAIL` so the error path can be exercised. It loads the fixture
`customers.csv` and `orders.csv` from the directory named by
`FLEX_ODBC_SAMPLE_DATA` at startup; an unset variable, missing file, or
malformed CSV is a startup failure on stderr with a non-zero exit. The harness
sets the variable to `test-data` for every sidecar it spawns.

## Data-source authentication

The sidecar advertises `supports_auth_material` and `supports_auth_config` in
its hello reply (ADR 0009). It answers `auth_config` with anonymous and Basic
as the accepted methods and no required family, and `connect` accepts
`AnonymousAuth` or `BasicAuth`; any other received family is rejected with
`28000`. A malformed `AuthMaterial` (no single kind, an empty required field,
or a non-`Bearer` token type) is `HY000`. When the host sends no `auth` field,
the sample keeps its legacy connection-string parse. The sidecar never logs
the connection string or the material.

## gRPC mode

The optional `grpc` feature serves the same backend over the remote transport
(TLS only) using `crates/flex-odbc-server`. The default build keeps the pipe
loop and compiles no tonic.

```powershell
cargo build -p flex-odbc-rust-sample --features grpc
cargo test -p flex-odbc-rust-sample --features grpc
```

```text
rust-sidecar --grpc --tls-cert <PEM> --tls-key <PEM>
    [--bind <ADDR>] [--client-ca <PEM>] [--token-file <PATH>]
    [--idle-timeout-ms <N>]
```

- `--bind` defaults to `127.0.0.1:8443`; `--bind 127.0.0.1:0` reports the
  ephemeral port on stderr (`rust-sidecar: grpc listening on <addr>`).
- `--idle-timeout-ms` defaults to `300000`; `0` disables the idle close.
- `--tls-cert`/`--tls-key` are required. At least one of `--client-ca`
  (mutual TLS) or `--token-file` (bearer token; first ASCII-trimmed line) is
  required; there is no anonymous mode.
- A missing value, unknown flag, unreadable file, or invalid configuration is
  a stderr usage error and a failure exit. Without the feature, `--grpc` is a
  usage error rather than a silent pipe fallback.
- The SDK owns cancel interception (the hello advertises `supports_cancel` and
  a cancelled call reports `HY008`). The CSV backend's handler is blocking and
  cannot interrupt a running query; a late result is discarded and the next
  call runs after it returns.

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
cargo run -p flex-odbc-test-harness -- --library --sidecar "target\debug\rust-sidecar.exe"
cargo run -p flex-odbc-test-harness -- --dll target\release\flex_odbc.dll `
  --sidecar "target\debug\rust-sidecar.exe"
cargo run -p flex-odbc-test-harness -- --library --replay --queries `
  --sidecar "target\debug\rust-sidecar.exe"
```

`scripts/test.ps1` builds all three samples, runs the lifecycle against this
one, and runs `--replay --queries` against the Rust, C#, and Java samples.

## Extend it

The crate is a library (`src/lib.rs`) plus a thin `src/main.rs`. The layers are:

```
main  ->  server  ->  controller  ->  backend  ->  model
                                       |            |
                                       +-> view ----+-> data
```

- `model` — fixture entities, result metadata, row values, cursor/page policy,
  and normalized-query dispatch. No protobuf.
- `data` — reads `customers.csv` and `orders.csv` from
  `FLEX_ODBC_SAMPLE_DATA` and validates every row. No protobuf.
- `view` — projects the model onto protobuf `Result`/`Page`/`Row`/`Cell` and
  builds response envelopes.
- `backend` — `Backend` in `src/backend/mod.rs` is the implementer surface;
  `CsvBackend` in `src/backend/csv_backend.rs` loads the fixture data and
  answers the sample queries:
  - `alloc_env` / `free_env` — load and release client libraries or other
    environment state.
  - `set_env_attr` — apply `SQL_ATTR_ODBC_VERSION` and any future environment
    attributes.
  - `alloc_connect` / `free_connect` — create and release connection objects.
    `alloc_connect` returns the unique `connection_id`.
  - `connect` / `disconnect` — open and close the data source for a connection
    object, mapping failures to `(sql_state, message)`. `connect` receives the
    optional ADR 0009 `AuthMaterial`; when it is present it is authoritative
    and the backend must not parse credentials from the string.
- `controller` — `RequestRouter` in `src/controller/mod.rs` routes the envelope
  and delegates to the handlers.
- `transport` — `FrameCodec` in `src/transport/frame.rs` owns the framing.
- `server` — `src/server.rs` owns the read/decode/route/write loop.

Every handler returns an `OperationResponse`; the host maps `success`,
`sql_state`, and `error_message` to ODBC diagnostics.

## Notes

- Log to stderr only. stdout is the frame stream; a stray `println!` will be
  read as a frame header.
- Keep `MAX_FRAME_BYTES` in sync with the host (64 MiB).
- Answer every request in order and echo the request id; the host validates
  both `protocol_version` and `request_id`.
