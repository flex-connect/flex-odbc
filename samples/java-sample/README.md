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

```properties
implementation.cmd=java -jar ..\samples\java-sample\target\java-sidecar.jar
```

The CSV backend loads `customers.csv` and `orders.csv` from the directory named
by `FLEX_ODBC_SAMPLE_DATA` at startup; an unset variable, missing file, or
malformed CSV is a startup failure on stderr with a non-zero exit.

## Test

```powershell
mvn -B -f samples\java-sample\pom.xml verify
```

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
- `server` — `SidecarServer` owns the read/decode/route/write loop.

Log to stderr only; stdout is the frame stream. Answer every request in order
and echo the request id.
