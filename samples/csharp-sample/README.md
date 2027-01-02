# C# sidecar sample

A working C# sidecar for the flex-odbc host (requires .NET 10). It speaks
protocol version 1 over the unary `Sidecar.Call` gRPC method on a TLS
listener; the host opens one channel per ODBC environment and creates one
application session per accepted channel. The implementer-facing contract is
[docs/developer/sidecar-guide.md](../../docs/developer/sidecar-guide.md).

This is the reduced CSV starter (ADR 0015): it answers `customer_types` and
`longvarchar_20kb`; every other operation is `SQL_ERROR`/`HYC00` with a
diagnostic (never `IM001`). Catalog keys are the host normalizer's ANSI output
(ADR 0017 §7), so an unnormalized T-SQL spelling misses with `HYC00`.
`prepare` and `describe_param` stay implemented for the lifecycle marker probe.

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

Flags, defaults, and `--launch-material-stdin` are in
[docs/developer/grpc-deployment.md](../../docs/developer/grpc-deployment.md#server-side).
A successful bind writes `csharp-sidecar: grpc listening on <addr>`; a missing
value, unknown flag (including the removed `--odbc`), unreadable file, or
invalid configuration is a stderr usage error and a nonzero exit.

## Use it with the driver

Register a driver key, or set `SidecarLaunchExecutable` to the built
`CSharpSidecar` executable; see
[grpc-deployment.md](../../docs/developer/grpc-deployment.md#configuration).

The CSV backend loads `customers.csv` and `orders.csv` from the directory named
by `FLEX_ODBC_SAMPLE_DATA` when it creates a channel's session; an unset
variable or a missing or malformed file rejects that channel and is reported
on stderr.

## Data-source authentication

Accepts anonymous, Basic, integrated, and certificate (markers acknowledged
only); other families are `28000`. Rules:
[docs/developer/sidecar-guide.md](../../docs/developer/sidecar-guide.md) §5.

## Test

```powershell
dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --nologo
```

The suite includes the gRPC server tests: TLS loopback with a generated client,
per-channel sessions and cleanup, auth before dispatch, cancel/`HY008`,
configuration validation and redaction, and flag parsing.

The [test harness](../../test-harness/README.md) can drive the compiled DLL as
an external process. It appends its own TLS material flags, so pass a bare
command line. The starter runs the lifecycle plus its two query cases, not the
function-replay wave:

```powershell
$sidecar = "dotnet samples\csharp-sample\src\bin\Debug\net10.0\CSharpSidecar.dll"
cargo run -p flex-odbc-test-harness -- --library --queries --case customer_types `
  --case longvarchar_20kb --sidecar $sidecar
```

## Layers

`Program.cs` is the composition root; `Model/` and `Data/` have no protobuf;
`View/` projects onto protobuf; `Backend/` owns connection/cursor state and
SQLSTATE decisions; `Controller/` routes requests; `Server/` owns the TLS
listener, auth, cancel interception, and flags. The full tour is in
[docs/developer/sidecar-guide.md](../../docs/developer/sidecar-guide.md) §12.
