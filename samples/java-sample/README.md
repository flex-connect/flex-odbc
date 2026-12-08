# Java sidecar sample

A working Java sidecar for the flex-odbc host (requires JDK 21 and Maven). It
speaks protocol version 1: a `Request`/`Response` envelope inside the host's
framing,

```
[u32 little-endian length][Request or Response protobuf]
```

on stdin/stdout. The CSV backend answers the fixture queries from the source
CSVs.

## Build

```powershell
mvn -B -f samples\java-sample\pom.xml verify
# -> samples\java-sample\target\java-sidecar.jar
```

`verify` runs checkstyle and the JUnit tests; `package -DskipTests` builds the
executable jar only. The shaded jar's manifest class is
`dev.flexconnect.odbc.Main`.

## Use it with the driver

The driver reads only the registered `ODBCINST.INI` driver key. Register it
with `scripts\build-sdk.ps1 -Register`, or create
`HKLM\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc` by hand and set:

```text
SidecarCommand = java -jar ..\samples\java-sample\target\java-sidecar.jar
ProtocolType   = protobuf
```

There is no `driver.properties` and no `FLEX_ODBC_CONFIG`; the process current
directory is never searched.

The CSV backend loads `customers.csv` and `orders.csv` from the directory named
by `FLEX_ODBC_SAMPLE_DATA` at startup; an unset variable, missing file, or
malformed CSV is a startup failure on stderr with a non-zero exit.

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

`--grpc` serves the same CSV backend through the unary `Sidecar.Call` over TLS
instead of stdin/stdout (ADR 0007, ADR 0008):

```powershell
java -jar samples\java-sample\target\java-sidecar.jar --grpc `
  --tls-cert server.pem --tls-key server-key.pem `
  [--bind 127.0.0.1:8443] [--client-ca client-ca.pem] `
  [--token-file token.txt] [--idle-timeout-ms 300000]
```

`--grpc` must be the first argument. `--tls-cert` and `--tls-key` are required,
and at least one of `--client-ca` (mutual TLS) or `--token-file` (bearer token)
is required; there is no anonymous or plaintext mode. `--bind` defaults to
`127.0.0.1:8443` and `--idle-timeout-ms` to 300000 (0 disables the idle close).
A successful bind writes `java-sidecar: grpc listening on <addr>` to stderr.
Each accepted channel gets one session; `free_env`, channel close, idle close,
and shutdown run its cleanup exactly once. Log to stderr only.

## Test

```powershell
mvn -B -f samples\java-sample\pom.xml verify
```

The suite includes the gRPC server tests: TLS loopback with a generated client,
per-channel sessions and cleanup, auth before dispatch, cancel/`HY008`,
configuration validation and redaction, and flag parsing.

The harness can drive the compiled jar as an external process:

```powershell
cargo run -p flex-odbc-test-harness -- --library --replay --queries `
  --sidecar "java -jar samples\java-sample\target\java-sidecar.jar"
```

## Packages

```
Main  ->  server  ->  controller  ->  backend  ->  model
                                       |            |
                                       +-> view ----+-> data
```

- `Main` (`dev.flexconnect.odbc`) — composition root.
- `model` — fixture entities, result metadata, row values, cursor/page policy,
  and normalized-query dispatch. No protobuf.
- `data` — CSV discovery, headers, parsing, and validation. No protobuf.
- `view` — protobuf `Result`/`Page`/`Row`/`Cell` projection and response
  factories.
- `backend` — `SidecarBackend` and `CsvBackend`; owns connection/cursor state
  and SQLSTATE decisions.
- `controller` — `RequestRouter` and the environment/connection/statement
  handlers.
- `transport` — `FrameCodec` (4-byte little-endian length, 64 MiB cap).
- `server` — `SidecarServer` owns the pipe read/decode/route/write loop;
  `Grpc*` owns the TLS listener, per-channel session, auth, cancel
  interception, and idle close for `--grpc`.

Log to stderr only; stdout is the frame stream. Answer every request in order
and echo the request id.
