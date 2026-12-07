# C# sidecar sample

A working C# sidecar for the flex-odbc host (requires .NET 10). It speaks
protocol version 1: a `Request`/`Response` envelope inside the host's framing,

```
[u32 little-endian length][Request or Response protobuf]
```

on stdin/stdout. The default backend answers the fixture queries from the source
CSVs; `--odbc` selects `OdbcBackend`, which opens a real DSN through
`System.Data.Odbc`.

## Build

```powershell
dotnet build samples\csharp-sample\src\Sidecar.csproj -c Debug
# -> samples\csharp-sample\src\bin\Debug\net10.0\CSharpSidecar.dll
```

## Use it with the driver

```properties
implementation.cmd=dotnet ..\samples\csharp-sample\src\bin\Debug\net10.0\CSharpSidecar.dll
```

The CSV backend loads `customers.csv` and `orders.csv` from the directory named
by `FLEX_ODBC_SAMPLE_DATA` at startup; an unset variable, missing file, or
malformed CSV is a startup failure on stderr with a non-zero exit.

## gRPC mode

`--grpc` serves the same backend through the unary `Sidecar.Call` over TLS
instead of stdin/stdout (ADR 0007, ADR 0008):

```powershell
dotnet samples\csharp-sample\src\bin\Debug\net10.0\CSharpSidecar.dll --grpc `
  --tls-cert server.pem --tls-key server-key.pem `
  [--bind 127.0.0.1:8443] [--client-ca client-ca.pem] `
  [--token-file token.txt] [--idle-timeout-ms 300000] [--odbc]
```

`--grpc` must be the first argument. `--tls-cert` and `--tls-key` are required,
and at least one of `--client-ca` (mutual TLS) or `--token-file` (bearer token)
is required; there is no anonymous or plaintext mode. `--bind` defaults to
`127.0.0.1:8443` and `--idle-timeout-ms` to 300000 (0 disables the idle close).
`--odbc` selects `OdbcBackend` per session. A successful bind writes
`csharp-sidecar: grpc listening on <addr>` to stderr. Each accepted channel
gets one session; `free_env`, channel close, idle close, and shutdown run its
cleanup exactly once. Log to stderr only.

## Test

```powershell
dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --nologo
```

The suite includes the gRPC server tests: TLS loopback with a generated client,
per-channel sessions and cleanup, auth before dispatch, cancel/`HY008`,
configuration validation and redaction, and flag parsing.

The harness can drive the compiled DLL as an external process:

```powershell
cargo run -p flex-odbc-test-harness -- --library --replay --queries `
  --sidecar "dotnet samples\csharp-sample\src\bin\Debug\net10.0\CSharpSidecar.dll"
```

## Layers

```
Program  ->  server  ->  controller  ->  backend  ->  model
                                          |            |
                                          +-> view ----+-> data
```

- `Program.cs` — composition root and backend selection (`--odbc`).
- `Model/` — fixture entities, result metadata, row values, cursor/page policy,
  and normalized-query dispatch. No protobuf.
- `Data/` — CSV discovery, headers, parsing, and validation. No protobuf.
- `View/` — protobuf `Result`/`Page`/`Row`/`Cell` projection and response
  factories.
- `Backend/` — `ISidecarBackend` and the CSV/ODBC backends; owns
  connection/cursor state and SQLSTATE decisions.
- `Controller/` — `RequestRouter` and the environment/connection/statement
  handlers.
- `Transport/` — `FrameCodec` (4-byte little-endian length, 64 MiB cap).
- `Server/` — `SidecarServer` owns the pipe read/decode/route/write loop;
  `Grpc*.cs` owns the TLS listener, per-channel session, auth, cancel
  interception, and idle close for `--grpc`.

Log to stderr only; stdout is the frame stream. Answer every request in order
and echo the request id.
