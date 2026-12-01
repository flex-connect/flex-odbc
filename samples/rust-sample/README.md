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

`config/driver.properties` in the repository root already points at it (the
command is relative to that file, so it resolves from anywhere):

```properties
implementation.cmd=..\target\debug\rust-sidecar.exe
protocol.type=protobuf
ipc.mode=pipe
```

Select it with `FLEX_ODBC_CONFIG`:

```powershell
$env:FLEX_ODBC_CONFIG = "$PWD\config\driver.properties"
```

The sidecar accepts any non-empty connection string and rejects strings
containing `FAIL` so the error path can be exercised. It loads the fixture
`customers.csv` and `orders.csv` from the directory named by
`FLEX_ODBC_SAMPLE_DATA` at startup; an unset variable, missing file, or
malformed CSV is a startup failure on stderr with a non-zero exit. The harness
sets the variable to `test-harness/data` for every sidecar it spawns.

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
    object, mapping failures to `(sql_state, message)`.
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
