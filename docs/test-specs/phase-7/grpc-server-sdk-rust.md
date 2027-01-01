# Rust gRPC server SDK and sample gRPC mode (Phase 7)

Task: `7-grpc-server-sdk-rust`. Branch: `feat/grpc-server-sdk-rust`.
Frozen contract for the coder; the architect owns this file.

There is no ODBC entrypoint and no SQL Server capture. `task-tester` is not
applicable: no baseline scenario, `REQUIRED_SCENARIOS` change, or replay
assertion exists. The normative sources are ADR 0007 §2, §4, §5 (envelope
framing, trust boundary, one environment per channel), ADR 0008 §2, §5, §7
(server authentication, auth-before-dispatch, secret handling), ADR 0002 §4
(cancel contract), and `proto/service.proto`. The oracle is the new tests below.

No `function-baselines.json` / `query-baselines.json` change, no
`REQUIRED_SCENARIOS` change, no export-table change, and no
`PROTOCOL_VERSION = 1` or `proto/*.proto` change. The pipe sample's framed
stdin/stdout bytes are unchanged.

## Scope

Add a Rust gRPC server SDK and a gRPC mode for the Rust sample:

- In scope: a new `flex-odbc-server` workspace crate (feature `grpc`) with a
  TLS-only listener, bearer-token and/or mutual-TLS authentication before
  dispatch, one application session per channel, `Request`/`Response` unary
  dispatch through an application handler, cancel interception with `HY008`
  for the cancelled call, the 64 MiB message bound, a bounded idle-close
  policy, cleanup on channel close, and stderr-only logging; a `--grpc` mode
  for `samples/rust-sample` that wires `CsvBackend` + `RequestRouter` into that
  SDK; and sample/SDK unit tests.
- Out of scope: the host client (landed), the C#/Java server SDKs
  (`7-grpc-server-sdks-csharp-java`), the end-to-end harness conformance path
  (`7-grpc-conformance`), deployment, provisioning/rotation, authorization
  policy beyond "valid credential", audit shipping, streaming, reconnect, and
  per-environment multiplexing inside one session.

The Rust sample's generated client stubs are already available through the
`flex-odbc-proto` `grpc` feature; do not add another schema or service.

## Frozen design (architect-settled)

### 1. Crate, feature gate, and dependencies

- New workspace member `crates/flex-odbc-server`, package `flex-odbc-server`,
  lib `flex_odbc_server`. It is gRPC-only by nature but keeps the project's
  feature convention: `default = []`, and
  `grpc = ["flex-odbc-proto/grpc", "dep:tonic", "dep:tokio", ...]`. All real
  code and tests are behind `#[cfg(feature = "grpc")]`; a default build
  compiles no tonic (same rule as `flex-odbc` and `flex-odbc-proto`).
- Dependencies under the feature: `flex-odbc-proto/grpc`, `tonic`
  (`transport`, TLS via the proto feature's `tls-ring`), `tokio`
  (`rt-multi-thread`, `macros`, `net`, `sync`, `time`), `tokio-stream` (`net`),
  `prost`, `thiserror`. Add `tokio-stream` to `[workspace.dependencies]` if it
  is not already there. Dev-dependencies: `rcgen`, `tempfile`,
  `flex-odbc-proto/grpc`, and `tokio` with `macros`/`rt-multi-thread`.
- Place modules by domain: `config` (listener/TLS/token configuration and
  redaction), `session` (the application traits and per-channel state),
  `service` (generated `Sidecar` implementation: auth, cancel, dispatch),
  `server` (accept loop, TLS, per-connection task, idle policy, shutdown).
  Tests live flat beside those modules (D16).

### 2. Public surface

Freeze these names and shapes; the C#/Java tasks port the same shape.

```rust
pub const MAX_MESSAGE_SIZE: usize = 64 * 1024 * 1024;
pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(300);

pub struct TlsIdentity {
    pub cert_pem: Vec<u8>,   // server certificate chain, leaf first
    pub key_pem: Vec<u8>,    // unencrypted private key
    pub client_ca_pem: Option<Vec<u8>>, // when set, a client certificate is required
}

pub struct AuthToken(String);          // Debug/Display redact: `AuthToken(***)`
impl AuthToken {
    pub fn new(token: impl Into<String>) -> Self;
    pub fn expose(&self) -> &str;
    /// First line with leading/trailing ASCII whitespace removed; empty is an error.
    pub fn from_first_line(bytes: &[u8]) -> Result<Self, ServerError>;
}

pub struct ServerConfig {
    pub bind: SocketAddr,
    pub tls: TlsIdentity,
    pub token: Option<AuthToken>, // when set, every Call needs `authorization: Bearer <token>`
    pub idle_timeout: Duration,   // Duration::ZERO disables the idle close
}

pub struct SessionReply { pub response: Response, pub close: bool }

pub trait SessionHandler: Send + 'static {
    /// Route one envelope. Must echo the request id.
    fn call(&mut self, request: Request) -> SessionReply;
    /// Channel closed, idle-closed, or after a `close` reply. Runs once.
    fn close(&mut self) {}
}

pub trait SessionFactory: Send + Sync + 'static {
    type Session: SessionHandler;
    /// One session per accepted channel. The error is logged to stderr and
    /// rejects the connection; it never reaches a client as data.
    fn create(&self) -> Result<Self::Session, String>;
}

pub enum ServerError {
    Config(String), // bad TLS PEM, no credential, bad bind; IM001-shaped, no secret
    Io(std::io::Error),
}
```

- `ServerConfig::validate(&self) -> Result<(), ServerError>` parses the PEM
  material and requires **at least one** credential: `token.is_some()` or
  `tls.client_ca_pem.is_some()`. An anonymous listener is rejected (ADR 0008
  §2: there is no anonymous mode).
- `bind(config, factory) -> Result<BoundServer, ServerError>` binds the
  listener synchronously (so `local_addr()` is available before serving) and
  validates before binding. `BoundServer` exposes `local_addr()` and
  `async fn serve(shutdown: impl Future<Output = ()>) -> Result<(), ServerError>`.
  `serve_blocking(config, factory) -> Result<(), ServerError>` owns a runtime
  and serves until the process ends; the sample calls it.
- `BoundServer::live_connections() -> usize` counts accepted channels that are
  still open (tests and operational logging).

### 3. Per-channel session and dispatch

- The accept loop gives each accepted TCP channel its own session from
  `SessionFactory::create()`. Sessions are never shared across channels and
  there is no pooling (ADR 0007 §5). A session is the server-side `alloc_env`
  scope: `alloc_env` through the handler initializes it and `free_env` ends it.
- Each channel is served by its own generated `SidecarServer` with
  `max_encoding_message_size(MAX_MESSAGE_SIZE)` and
  `max_decoding_message_size(MAX_MESSAGE_SIZE)`, mounted on a per-connection
  `tonic::transport::Server` so the generated service holds exactly one
  session.
- Dispatch serializes handler calls on one session (the `RequestRouter` and
  `CsvBackend` are `&mut`); each call runs on a blocking task under a
  `std::sync::Mutex<Session>`. Cancel calls must not wait for the handler.
- `SessionReply.close == true` (a routed `free_env`) marks the session closed:
  the response is still returned, then `SessionHandler::close` runs once and
  drops the application state. Later calls on that channel get
  `tonic::Status::failed_precondition` with no secret.
- `SessionHandler::close` runs exactly once, on the first of: a `close` reply,
  the channel ending (client drop or idle close), or server shutdown. It is
  idempotent by guard; it must not be skipped when the client drops abruptly.
- A handler panic must not abort the server: catch it inside the blocking
  task, log a fixed line to stderr, answer `Status::internal("sidecar handler
  panicked")` for that call, and leave the session usable.

### 4. Authentication before dispatch

- TLS is mandatory; there is no plaintext listener and no anonymous fallback
  (ADR 0008 §2). `TlsIdentity::client_ca_pem` set => `ServerTlsConfig` with
  `client_ca_root` and `client_auth_optional(false)`.
- `ServerConfig.token` set => every `Call`, including the first `hello` and
  any cancel, must carry `authorization: Bearer <token>`; validate it before
  the handler runs. Missing or wrong => `Status::unauthenticated` with a fixed
  message; the token is never logged, echoed, or put in a diagnostic.
- A local configuration defect (unparseable PEM, no credential) fails `bind`
  with `ServerError::Config`; it never starts a listener.
- `ServerConfig` and `AuthToken` `Debug` redact the token.

### 5. Cancel interception (ADR 0002 §4, ADR 0007 §2)

Cancel is one concurrent unary `Call` carrying `request::Body::Cancel`; the
SDK owns it so the application router stays transport-neutral.

- The SDK tracks in-flight `request_id`s per session with a cancellation token.
  The cancel call is handled without taking the session's handler mutex.
- Handshake: after the handler answers a `Hello` request, the SDK sets
  `HelloResponse.supports_cancel = true` on the reply. The pipe sample's
  `RequestRouter` is unchanged and keeps advertising `false`, so pipe bytes are
  identical.
- Cancel for an in-flight target: cancel the target token and reply
  `CancelResponse { target_request_id, accepted: true, success: true,
  sql_state: "", error_message: "" }`.
- Cancel for a target that is not in flight: reply `accepted: true,
  success: false, sql_state: "HY008"` (the operation already completed).
- When the token fires before the handler finishes, the original call is
  answered with `HY008` in that request's reply shape — `OperationResponse`
  with `success: false, sql_state: "HY008"` for the operation family,
  `GetInfoResponse`, and `DescribeParamResponse` similarly — and the handler
  result is discarded. The session stays alive: the next call runs normally
  (ADR 0007 §3's per-request fate, applied server-side).
- A dropped RPC (client deadline expiry or channel cancellation) must remove
  the in-flight entry on drop; the session stays usable. The blocking handler
  is not interruptible in the sample, so a late result is discarded and the
  next call proceeds after it returns. Document this as the sample's backend
  limitation, not a protocol change.
- `PROTOCOL_VERSION` negotiation, echo validation, and the envelope stay the
  application handler's job (`RequestRouter`), unchanged.

### 6. 64 MiB and idle policy

- `MAX_MESSAGE_SIZE` is the same 64 MiB bound as the host pipe and client; set
  it on every per-connection generated `SidecarServer`. An over-bound request
  is rejected by the transport (`ResourceExhausted`) and never reaches the
  handler.
- Idle policy: a channel with no in-flight call and no activity for
  `idle_timeout` is closed by the server, its `SessionHandler::close` runs, and
  `live_connections()` decreases (ADR 0007 consequences: abandoned sessions
  need a server-side idle policy). Activity means a dispatched call started or
  finished. `Duration::ZERO` disables the close. The default is
  `DEFAULT_IDLE_TIMEOUT` (300 s).
- Logging is stderr only: listener address, connection/config/idle errors, and
  no protocol bytes or secrets. Nothing is written to stdout.

### 7. Rust sample `--grpc` mode

- `samples/rust-sample` gains a `grpc` feature:
  `grpc = ["dep:flex-odbc-server", "flex-odbc-server/grpc"]` (optional path
  dependency). The default sample build stays tonic-free and byte-identical;
  `run()` without `--grpc` keeps the frame loop exactly as today.
- `src/grpc.rs` (feature-gated) parses the mode and serves:

  ```
  rust-sidecar --grpc --tls-cert <PEM> --tls-key <PEM>
      [--bind <ADDR>] [--client-ca <PEM>] [--token-file <PATH>]
      [--idle-timeout-ms <N>]
  ```

  `--bind` defaults to `127.0.0.1:8443`; `--idle-timeout-ms` defaults to
  300000 (0 disables); `--tls-cert`/`--tls-key` are required. At least one of
  `--client-ca` or `--token-file` is required. A missing value, unknown flag,
  unreadable file, or `ServerError::Config` is a stderr usage error and a
  failure exit. The token file uses the first ASCII-trimmed line.
- The session adapter is the only new glue:

  ```rust
  struct CsvSession { backend: CsvBackend }        // one per channel
  impl SessionHandler for CsvSession {
      fn call(&mut self, request: Request) -> SessionReply {
          let routed = RequestRouter::route(request, &mut self.backend);
          SessionReply { response: routed.response, close: routed.close }
      }
      fn close(&mut self) { self.backend.free_env(); }
  }
  ```

  `CsvSessionFactory::create()` loads the fixture data per channel (the
  existing `CsvBackend::load`). Do not extract or restructure `RequestRouter`;
  the pipe path must stay untouched.
- On a successful bind the sample writes
  `rust-sidecar: grpc listening on <addr>` to stderr, so `--bind 127.0.0.1:0`
  reports an ephemeral port.
- Without the feature, `--grpc` is a stderr usage error with a failure exit
  (do not silently fall back to pipe mode).

### 8. Documentation

Update on implementation: `docs/adr/0007-grpc-transport.md` implementation
status (Rust server SDK landed; C#/Java and deployment queued),
`docs/adr/0008-grpc-auth.md` implementation status (Rust server side landed),
the gRPC bullet in `docs/archive/deferred.md`, `samples/rust-sample/README.md` (gRPC
mode and flags), and `BUILD.md` (new crate, feature build/test commands).
Record the sample's non-interruptible-handler cancel limitation in
`docs/archive/deferred.md`.

## Required tests

All waits are bounded (2 s unless a test's own bound says otherwise). SDK tests
run under `--features grpc`; every network test uses a real loopback listener
and generated client, never a live sample process. TLS tests mint an in-memory
CA/server leaf (SAN `localhost`, `127.0.0.1`) and client leaf with `rcgen`;
no private keys are checked in.

### `flex-odbc-server` (behind `#[cfg(all(test, feature = "grpc"))]`)

| Test | Contract |
|---|---|
| `session_is_created_per_channel_and_serves_handshake` | Two concurrent channels get distinct sessions; each `hello`/`alloc_env` round-trips with its own request id and `protocol_version` 1; `supports_cancel` is `true` on the hello reply; `live_connections()` is 2. |
| `free_env_reply_closes_the_session_once` | A `free_env` handler reply with `close` returns the response, then `SessionHandler::close` runs exactly once; a later call on the channel fails `failed_precondition`; channel close does not run `close` a second time. |
| `cancel_wins_and_the_original_call_reports_hy008` | A handler blocks the first call; a concurrent cancel returns `accepted: true, success: true`; the original call returns its reply shape with `sql_state == "HY008"`; the session is not dead and a later call succeeds. |
| `cancel_for_a_completed_request_is_hy008_not_accepted` | Cancel after the target completed returns `success: false` and `HY008`; the session stays usable. |
| `client_cancellation_removes_the_in_flight_entry` | A client drops a call (deadline expiry or task cancel) while the handler runs; the in-flight map is empty afterwards and a later call succeeds. |
| `channel_close_runs_session_cleanup` | Dropping the client channel makes the server call `SessionHandler::close` and `live_connections()` reach 0 within the bound. |
| `idle_channel_is_closed_and_cleaned_up` | With `idle_timeout = 100 ms`, a connected but quiet channel is closed, cleanup runs, and `live_connections()` reaches 0 within the bound; an in-flight call is not idle-closed. |
| `missing_or_wrong_token_is_unauthenticated` | With a token configured, no token and a wrong token both return `Status::unauthenticated` before the handler runs; the correct token dispatches. |
| `mutual_tls_is_required_when_a_client_ca_is_configured` | With `client_ca_pem` set and no token, a client without a certificate fails the TLS handshake and the handler never runs; a client presenting the minted leaf dispatches. |
| `plaintext_client_cannot_reach_the_listener` | An `http://` client against the TLS listener fails to connect; no call is dispatched. |
| `no_credential_configuration_is_rejected` | `validate`/`bind` rejects a config with neither a token nor a client CA; unparseable cert/key PEM is `ServerError::Config`; the token never appears in a config error. |
| `oversize_request_is_rejected_before_dispatch` | A `Call` whose encoded message exceeds 64 MiB fails with `ResourceExhausted` (or the client-side equivalent) and the handler is not called; `MAX_MESSAGE_SIZE` is exactly 67,108,864. |
| `handler_panic_returns_internal_and_keeps_the_session` | A panicking handler answers `Status::internal`; the session is usable for the next call. |
| `auth_token_debug_and_errors_redact_the_secret` | `format!("{:?}", AuthToken)` and a `ServerConfig` containing it never print the token bytes. |

### `flex-odbc-rust-sample` (`--features grpc`)

| Test | Contract |
|---|---|
| `default_build_still_serves_the_pipe_handshake` | Existing server test stays green; the pipe `HelloResponse.supports_cancel` remains `false`. |
| `grpc_session_routes_hello_alloc_env_and_free_env` | The `CsvSession` adapter answers `hello` (`implementation == "rust-sidecar"`), `alloc_env`, `alloc_connect`/`connect`, and `free_env`; `free_env` yields `close == true`; `close()` releases the backend. No network needed. |
| `grpc_flag_parsing_requires_tls_and_a_credential` | Flag parsing rejects a missing cert/key, a missing credential, an unknown flag, and a missing value; it accepts the documented full form and maps `--idle-timeout-ms`. |
| `grpc_end_to_end_serves_the_sample_over_tls` | `BoundServer` with a minted TLS identity and a token file serves a generated-client `hello`/`alloc_env`/`free_env`; the hello advertises cancel; the channel closes and cleanup runs. |

## Gate

Default gate unchanged: `cargo fmt --all -- --check`, `cargo clippy
--workspace --all-targets -- -D warnings`, `.\scripts\test.ps1`. Because the
new crate and the sample mode are feature-gated, also run once on the branch
with PowerShell:

```
cargo test -q -p flex-odbc-server --features grpc -- --test-threads=1
cargo test -q -p flex-odbc-rust-sample --features grpc -- --test-threads=1
cargo clippy -q -p flex-odbc-server --features grpc --all-targets -- -D warnings
cargo clippy -q -p flex-odbc-rust-sample --features grpc --all-targets -- -D warnings
```

The default flex-odbc build, the default sample build, and every existing pipe
conformance, replay, and query tier must stay green and tonic-free. Record
both feature results and the default-build check in the handoff.
