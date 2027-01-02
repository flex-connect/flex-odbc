# Rust sidecar sample

A minimal, working sidecar for the flex-odbc host. It speaks protocol version 1
over the unary `Sidecar.Call` gRPC method on a TLS listener; the host opens one
channel per ODBC environment and creates one application session per accepted
channel. The implementer-facing contract is
[docs/developer/sidecar-guide.md](../../docs/developer/sidecar-guide.md).

This is a reduced starter sample (ADR 0015). It answers the `customer_types`
all-types fixture query and the `longvarchar_20kb` 20 KB `LONGVARCHAR` fixture
query, and returns `HYC00` for every other statement, catalog call, and
forwarded attribute, declaring those gaps in its `hello` reply. The catalog has
two keys, the host normalizer's ANSI output for `customer_types` and
`longvarchar_20kb`; the host normalizes unconditionally (ADR 0017 §7), so an
unnormalized T-SQL spelling misses and is `HYC00`. `prepare` accepts any text
and `describe_param` reports `VARCHAR(10 * n)` for its markers, which keeps the
shared lifecycle tier runnable.

## Build

```powershell
cargo build -p flex-odbc-rust-sample
# -> target\debug\rust-sidecar.exe
```

In the developer bundle the Rust sample is reference source only; see
[docs/developer/grpc-deployment.md](../../docs/developer/grpc-deployment.md#operations-and-verification).

## Run the server

The host is always the gRPC client and connects to the `TransportEndpoint` in
the driver key; it does not start the process. Start the server first:

```powershell
target\debug\rust-sidecar.exe --tls-cert server.pem --tls-key server-key.pem `
  --client-ca client-ca.pem --bind 127.0.0.1:8443
```

Flags, defaults, and `--launch-material-stdin` are in
[docs/developer/grpc-deployment.md](../../docs/developer/grpc-deployment.md#server-side).
`--bind 127.0.0.1:0` asks the OS for an ephemeral port and reports it on stderr
(`rust-sidecar: grpc listening on <addr>`). The SDK owns cancel interception:
the hello advertises `supports_cancel`, and a cancelled call reports `HY008`.
The CSV handler also checks the per-call `CancelToken` in every row loop and
returns `HY008` itself.

## Use it with the driver

Register a driver key (`scripts\build-sdk.ps1 -Register ...`), or set
`SidecarLaunchExecutable` to `rust-sidecar.exe`; see
[grpc-deployment.md](../../docs/developer/grpc-deployment.md#configuration).

The sidecar accepts any non-empty connection string and rejects strings
containing `FAIL` so the error path can be exercised. It loads the fixture
`customers.csv` and `orders.csv` from the directory named by
`FLEX_ODBC_SAMPLE_DATA` when it creates a channel's session; an unset variable
or a missing or malformed file rejects that channel and is reported on stderr.
The harness sets the variable to `test-data` for every sidecar it starts.

## Data-source authentication

Accepts anonymous, Basic, integrated, and certificate (markers acknowledged
only); other families are `28000`. Rules:
[docs/developer/sidecar-guide.md](../../docs/developer/sidecar-guide.md) §5.

## Test

Unit tests run inside the sample crate:

```powershell
cargo test -p flex-odbc-rust-sample
```

Functional conformance is external: build the binary, then let the
[test harness](../../test-harness/README.md) drive it as a separate process.
The sample crate has no dependency on the harness.

```powershell
cargo build -p flex-odbc-rust-sample
cargo build -p flex-odbc-test-harness
cargo run -p flex-odbc-test-harness -- --library --sidecar `
  "target\debug\rust-sidecar.exe"
cargo run -p flex-odbc-test-harness -- --dll target\release\flex_odbc.dll `
  --sidecar "target\debug\rust-sidecar.exe"
cargo run -p flex-odbc-test-harness -- --library --queries --case customer_types `
  --case longvarchar_20kb --sidecar "target\debug\rust-sidecar.exe"
```

The harness appends its own `--tls-cert`, `--tls-key`, `--bind 127.0.0.1:0`,
and `--token-file` flags to each `--sidecar` command, so pass a bare command
line. `scripts/test.ps1` builds all three samples and runs the lifecycle plus
the two query cases against this sample and the C# starter; the Java sample
runs the full wave (see
[test-harness/README.md](../../test-harness/README.md#replay)).

## Extend it

The crate is a library (`src/lib.rs`) plus a thin `src/main.rs`: `model` and
`data` have no protobuf; `view` projects onto protobuf; `backend` (`CsvBackend`
in `src/backend/csv_backend.rs`) implements the `flex-odbc-server` capability
traits; `router` (`src/backend/mod.rs`) builds the SDK `Router`; `server`
(`src/grpc.rs`) serves it through the SDK. The full sample tour is in
[docs/developer/sidecar-guide.md](../../docs/developer/sidecar-guide.md) §12.
