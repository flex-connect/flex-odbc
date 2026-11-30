# Rust sidecar sample

A minimal, working sidecar for the flex-odbc host. It speaks the same protocol
as the C# and Java samples:

```
[u32 little-endian length][protobuf payload]
```

on stdin/stdout, one request and one response at a time.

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
containing `FAIL` so the error path can be exercised.

## Extend it

`Backend` in `src/main.rs` is the only place that needs real database logic:

- `connect` — open a session and map failures to `(sql_state, message)`.
- `disconnect` — release it.

The protocol carries no message-type tag, so dispatch is by position: an empty
frame is a disconnect, everything else is a connect. When the host grows
`SQLExecDirect`/`SQLFetch`, add a message envelope (or a type tag) before adding
handlers for `ExecuteRequest` and `FetchRequest`.

## Notes

- Log to stderr only. stdout is the frame stream; a stray `println!` will be
  read as a frame header.
- Keep `MAX_FRAME_BYTES` in sync with the host (64 MiB).
