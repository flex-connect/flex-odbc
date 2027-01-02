# Java sidecar sample

A working Java sidecar for the flex-odbc host (requires JDK 21 and Maven). It
speaks protocol version 1 over the unary `Sidecar.Call` gRPC method on a TLS
listener; the host opens one channel per ODBC environment and creates one
application session per accepted channel. H2 is the backend: it seeds a named
in-memory H2 database from the source CSVs and executes the host-normalized
ANSI text. The implementer-facing contract is
[docs/developer/sidecar-guide.md](../../docs/developer/sidecar-guide.md).

A step-by-step Power BI Desktop demo is in the `flex-odbc-trino` repository at
`docs/developer/java-power-bi-demo.md`.

The catalog keys are the host normalizer's ANSI output; the host normalizes
unconditionally (ADR 0017 §7), so a raw T-SQL spelling that reaches the backend
misses with `HYC00`. `prepare` accepts any text; known queries return catalog
metadata, unknown SQL succeeds with no metadata and defers validation to
execute.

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

Flags, defaults, and `--launch-material-stdin` are in
[docs/developer/grpc-deployment.md](../../docs/developer/grpc-deployment.md#server-side).
A successful bind writes `java-sidecar: grpc listening on <addr>`.
`FLEX_ODBC_SAMPLE_BACKEND` selects the backend: unset, blank, or `h2` is H2;
any other value is a stderr usage error and exit 2. It is an environment
variable, not a command-line flag.

## Use it with the driver

Register a driver key, or set `SidecarLaunchExecutable` to `java.exe` and
`SidecarLaunchArgs` to `-jar <path>\java-sidecar.jar`; see
[grpc-deployment.md](../../docs/developer/grpc-deployment.md#configuration).

The H2 backend loads `customers.csv` and `orders.csv` from the directory named
by `FLEX_ODBC_SAMPLE_DATA` when it creates a channel's session; an unset
variable or a missing or malformed file rejects that channel and is reported
on stderr. It seeds a named in-memory database with a `dbo` schema and
lower-cased identifiers, and executes the normalized ANSI text it receives
without translating T-SQL. The catalog and result metadata come from the
checked-in catalog model.

## Data-source authentication

Accepts anonymous, Basic, integrated, and certificate (markers acknowledged
only); other families are `28000`. Rules:
[docs/developer/sidecar-guide.md](../../docs/developer/sidecar-guide.md) §5.

## Test

```powershell
mvn -B -f samples\java-sample\pom.xml verify
```

The suite includes the gRPC server tests: TLS loopback with a generated client,
per-channel sessions and cleanup, auth before dispatch, cancel/`HY008`,
configuration validation and redaction, and flag parsing.

The [test harness](../../test-harness/README.md) can drive the compiled jar as
an external process. It appends its own TLS material flags, so pass a bare
command line:

```powershell
cargo run -p flex-odbc-test-harness -- --library --replay --queries --parameters `
  --sidecar "java -jar samples\java-sample\target\java-sidecar.jar"
```

## Packages

`Main` (`dev.flexconnect.odbc`) is the composition root; `data` has no
protobuf; `model` is protobuf-free except `ParameterSubstitution`; `view`
projects onto protobuf; `backend` holds
`SidecarBackend`, `H2Backend` (JDBC confined to that class), and the shared
`WireBackend`; `controller` routes requests; `server` owns the TLS listener,
auth, cancel interception, and flags. The full tour is in
[docs/developer/sidecar-guide.md](../../docs/developer/sidecar-guide.md) §12.
