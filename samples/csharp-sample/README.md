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

## Test

```powershell
dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --nologo
```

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
- `Server/` — `SidecarServer` owns the read/decode/route/write loop.

Log to stderr only; stdout is the frame stream. Answer every request in order
and echo the request id.
