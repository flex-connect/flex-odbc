# C# and Java gRPC server SDKs (Phase 7)

Task: `7-grpc-server-sdks-csharp-java`. Branch:
`feat/grpc-server-sdks-csharp-java`. Frozen contract for the coder; the
architect owns this file.

There is no ODBC entrypoint and no SQL Server capture. `task-tester` is not
applicable: no baseline scenario, `REQUIRED_SCENARIOS` change, or replay
assertion exists. The normative sources are ADR 0007 §2, §4, §5 (unary
`Sidecar.Call`, trust boundary, one environment per channel), ADR 0008 §2, §5,
§7 (server authentication, auth-before-dispatch, secret handling), ADR 0002 §4
(cancel contract), `proto/service.proto`, and the landed Rust SDK
(`crates/flex-odbc-server`, `docs/test-specs/phase-7/grpc-server-sdk-rust.md`),
which fixes the shape this task ports.

No `function-baselines.json` / `query-baselines.json` change, no
`REQUIRED_SCENARIOS` change, no export-table change, and no
`PROTOCOL_VERSION = 1` or `proto/*.proto` change. The pipe samples' framed
stdin/stdout bytes and behavior are unchanged.

## Scope

Port the landed Rust server SDK to the C# and Java samples:

- In scope: a gRPC server surface in each sample that owns a TLS-only
  listener, bearer-token and/or mutual-TLS authentication before dispatch, one
  application session per accepted channel, unary `Request`/`Response`
  dispatch through the sample's unchanged `RequestRouter`/backend, cancel
  interception with `HY008` for the cancelled call, the 64 MiB message bound,
  a bounded idle close, exactly-once session cleanup, and stderr-only logging;
  a `--grpc` mode for each sample; and a minimal end-to-end handshake /
  `alloc_env` / `free_env` conformance test per language.
- Out of scope: the host client (landed), the Rust SDK (landed), the
  end-to-end harness gRPC tier (landed, Rust-only), deployment/provisioning,
  authorization policy beyond "valid credential", audit shipping, streaming,
  reconnect, and multiplexing inside one session.

Do not add a second transport or a second schema. The generated C# and Java
service stubs already exist (`Grpc.Tools` `GrpcServices="Both"`,
`protoc-gen-grpc-java`); use them.

## Frozen design (architect-settled)

The two ports mirror the Rust public shape; names may follow each language's
convention, but the behavior below is fixed. Place code by domain under each
sample's existing `Server`/`server` area (config, session, service, listener);
do not restructure `RequestRouter` or the backend, and do not touch the pipe
server loop.

### 1. Configuration and secret handling

- Constants: `MAX_MESSAGE_SIZE = 64 * 1024 * 1024`; default idle timeout
  300 s; `0` disables the idle close.
- `TlsIdentity`: server certificate chain PEM, unencrypted private-key PEM,
  optional client-CA PEM (bytes, leaf first).
- `AuthToken`: opaque string. `Debug`/`toString` redact as `AuthToken(***)`;
  the raw value is exposed only for the credential comparison. Read from the
  first line of a file with leading/trailing ASCII whitespace trimmed; an
  empty result is a configuration error. Hold the token so it is not
  accidentally logged, and best-effort clear it on close where the language
  allows (C# `byte[]`, Java `byte[]`/`char[]`; do not rely on `String`
  zeroization).
- `ServerConfig`: bind endpoint, `TlsIdentity`, optional token, idle timeout.
  `Validate` parses/loads the certificate and key material and requires at
  least one credential: a token or a client CA. An anonymous listener is
  rejected (ADR 0008 §2). A local defect (unparseable PEM, no credential,
  bad bind) fails before the listener accepts, with a fixed message that never
  contains the token or PEM bytes. Paths may appear in errors; contents may
  not.
- Logging is stderr only. Never write protocol bytes, tokens, PEM contents,
  or `authorization` metadata to stdout or a log line. Nothing is written to
  stdout by the gRPC mode.

### 2. Listener and per-channel session

- One TLS listener; there is no plaintext mode and no anonymous fallback.
- `Bind(config, factory)` validates, starts the listener, and exposes the
  bound address (port `0` selects an ephemeral port) and a live-connection
  count. `ServeBlocking`/`serve` waits until shutdown; a close path stops the
  listener, closes live sessions, and waits for their cleanup. The exact
  framework mechanism (Kestrel connection middleware/features in C#; Netty
  `ServerTransportFilter` in Java) is the coder's choice, but the observable
  behavior is fixed.
- Each accepted channel gets exactly one application session from
  `SessionFactory.Create()`; sessions are never shared or pooled (ADR 0007
  §5). The session is the server-side `alloc_env` scope.
- `SessionHandler.Call(Request) -> SessionReply { Response, Close }` routes
  through the sample's unchanged `RequestRouter`; it must echo the request id
  (the router already does). `Close()` releases the backend
  (`backend.FreeEnv()` / `freeEnv()`).
- `SessionHandler.Close()` runs exactly once, on the first of: a `Close` reply
  (`free_env`), the channel ending (client drop, idle close, listener
  shutdown). It must not be skipped on an abrupt client drop and must not run
  twice.
- A `Close` reply returns its response first, then marks the session closed;
  later calls on that channel fail `FailedPrecondition` with no secret.
- Handler calls on one session are serialized; a cancel call must not wait
  behind the handler. A handler exception is contained: log one fixed stderr
  line, answer `Internal("sidecar handler panicked")`, and leave the session
  usable. (C# `Exception`; Java `RuntimeException`/`Error` where practical.)
- An accepted channel with no in-flight call, no connected connection, and no
  activity for the idle timeout is closed and cleaned up. An in-flight call is
  never idle-closed, and a connected session counts as activity.

### 3. Authentication before dispatch

- TLS is mandatory. When the client CA is configured, mutual TLS is required:
  a client without a certificate fails the handshake and no call is
  dispatched; a client presenting a leaf signed by the configured CA
  dispatches.
- When a token is configured, every `Call` — including the first `hello` and
  any cancel — must carry gRPC metadata `authorization: Bearer <token>`. Check
  it before the handler runs. Missing or wrong is `Unauthenticated` with a
  fixed message; the token is never logged, echoed, or placed in a diagnostic.

### 4. Cancel interception (ADR 0002 §4, ADR 0007 §2)

Cancel is one concurrent unary `Call` carrying `request::Body::Cancel`; the
SDK owns it so the router stays transport-neutral.

- Track in-flight `request_id`s per session. A duplicate in-flight id is
  `FailedPrecondition`, not an overwrite.
- After the handler answers a `Hello`, set
  `HelloResponse.supports_cancel = true` on the reply. The pipe router is
  unchanged and keeps advertising `false`.
- Cancel for an in-flight target: signal the target and reply
  `CancelResponse { target_request_id, accepted: true, success: true,
  sql_state: "", error_message: "" }`.
- Cancel for a target that is not in flight: `accepted: true, success: false,
  sql_state: "HY008"`.
- When the cancel wins, the original call is answered `HY008` in its reply
  shape (`OperationResponse`, `GetInfoResponse`, or `DescribeParamResponse`
  with `success: false, sql_state: "HY008"`) and the handler result is
  discarded. The session stays alive.
- A client-cancelled/dropped RPC removes its in-flight entry; the session
  stays usable.

### 5. Bounds and shutdown

- Every server enforces the 64 MiB maximum message size in both directions
  (C# gRPC service options; Java `maxInboundMessageSize`). An over-bound
  request is rejected by the transport (`ResourceExhausted`) before the
  handler.
- Shutdown closes the listener, closes every live session exactly once, and
  waits for cleanup; no background thread is left running.
- Bind failure is a stderr usage error and a non-zero exit in the sample.

### 6. Sample `--grpc` mode

Both samples keep their current pipe loop as the default path. The gRPC mode
uses the same flag surface as the Rust sample:

```
<sample> --grpc --tls-cert <PEM> --tls-key <PEM>
    [--bind <ADDR>] [--client-ca <PEM>] [--token-file <PATH>]
    [--idle-timeout-ms <N>]
```

- `--grpc` must be the first argument. `--bind` defaults to
  `127.0.0.1:8443`; `--idle-timeout-ms` defaults to `300000` (`0` disables);
  `--tls-cert`/`--tls-key` are required; at least one of `--client-ca` or
  `--token-file` is required. A missing value, unknown flag, unreadable file,
  or configuration error is a stderr usage error and a non-zero exit; never
  fall back to pipe mode.
- The C# sample keeps its backend selection: `--odbc` selects `OdbcBackend`
  per session; otherwise `CsvBackend.LoadFromEnvironment()` per session. The
  Java sample loads `CsvBackend.loadFromEnvironment()` per session.
- On a successful bind write `<sample>: grpc listening on <addr>` to stderr,
  so `--bind 127.0.0.1:0` reports the ephemeral port.
- The sample's gRPC session adapter is the only new glue; the router and
  backend are unchanged.

### 7. Dependencies and build

- C#: add the server dependency (for example `Grpc.AspNetCore.Server` plus the
  `Microsoft.AspNetCore.App` framework reference) to
  `samples/csharp-sample/src/Sidecar.csproj`; add `Grpc.Net.Client` (and the
  certificate support it needs) to the test project. Keep the existing
  `Grpc.Tools` generation and the pipe build working.
- Java: add `io.grpc:grpc-netty-shaded` (server and test client) at the
  existing `grpc.version`; keep `grpc-api`, `grpc-stub`, and `grpc-protobuf`.
  Checkstyle excludes generated sources already; new sources must pass it.
- No package or option may enable plaintext or skip server-certificate
  verification in the server.

## Required tests

All waits are bounded (2 s unless the test says otherwise). Network tests use
a real loopback listener and the generated client; they do not spawn a sample
process. Tests mint TLS material at run time (C#
`CertificateRequest`/`X509Certificate2`; Java a test helper using the shaded
Netty `SelfSignedCertificate` or the JDK); no private key is checked in.

### C# (`samples/csharp-sample/test`, xunit)

| Test | Contract |
|---|---|
| `HandshakeAllocEnvAndFreeEnvOverTls` | A TLS listener with a token serves `hello` (implementation `csharp-sidecar`, `supports_cancel` true), `alloc_env` success, and `free_env`; the `free_env` reply is returned, `Close` runs once, and a later call is `FailedPrecondition`. |
| `SessionIsCreatedPerChannel` | Two concurrent channels get distinct sessions and each handshake round-trips; live connections reach 2; closing both returns the count to 0. |
| `MissingOrWrongTokenIsUnauthenticated` | With a token configured, no token and a wrong token are `Unauthenticated` before the handler; the correct token dispatches. |
| `NoCredentialOrBadPemIsRejectedAndTokenIsRedacted` | A config with neither token nor client CA, and an unparseable PEM, fail validation; the token never appears in an error or in `ToString`. |
| `CancelWinsAndReportsHy008` | A controllable session blocks the first call; a concurrent cancel returns `success: true`; the original call returns `HY008`; a later call succeeds. |
| `GrpcFlagsRequireTlsAndCredential` | Flag parsing rejects a missing cert/key, a missing credential, an unknown flag, and a missing value; accepts the full form and maps `--idle-timeout-ms`. |

### Java (`samples/java-sample/src/test/java/dev/flexconnect/odbc/server`, JUnit)

The same six contracts with Java names and JUnit assertions. The controllable
session may be a test `SessionHandler`; the end-to-end tests use the real
`CsvBackend`/`RequestRouter` for at least the handshake/alloc/free path.

The pipe regression is the existing suite: `dotnet test
samples\csharp-sample\test\Sidecar.Tests.csproj` and `mvn -B -f
samples\java-sample\pom.xml verify` must stay green, and the harness
`--replay --queries` against both samples must stay green.

## Documentation

Update on implementation: ADR 0007 implementation status (C#/Java server SDKs
landed; deployment queued), ADR 0008 status (server side in all three
languages), `samples/csharp-sample/README.md` and
`samples/java-sample/README.md` (gRPC mode and flags), `BUILD.md` and
`DEVELOPMENT.md` (gRPC sample commands, dependencies, test counts), and
`docs/archive/deferred.md` (what the minimal conformance run does not cover, and
deployment).

## Gate

Default gate unchanged: `cargo fmt --all -- --check`, `cargo clippy
--workspace --all-targets -- -D warnings`, `.\scripts\test.ps1`. In addition,
run with PowerShell:

```
dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --nologo
mvn -B -f samples\java-sample\pom.xml verify
```

The pipe conformance, replay, and query tiers and the existing Rust gRPC
feature tests must stay green. Record the C#/Java test results, the pipe
results, and the gate result in the handoff.
