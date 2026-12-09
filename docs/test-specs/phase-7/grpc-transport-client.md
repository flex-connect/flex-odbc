# gRPC `SessionTransport` (Phase 7)

Task: `7-grpc-transport-client`. Branch: `feat/grpc-transport-client`.
Frozen contract for the coder; the architect owns this file.

There is no ODBC entrypoint and no SQL Server capture. The normative sources
are ADR 0007 §2, §3, and §5, the runtime spike's transport constraints, and
`docs/architecture/grpc-runtime-spike.md`. No `function-baselines.json` /
`query-baselines.json` change, no `REQUIRED_SCENARIOS` change, no export-table
change. The oracle is the host unit tests listed below.

## Scope

Implement `sdk/src/ipc/grpc.rs` as a blocking `SessionTransport` over the unary
`Sidecar.Call` RPC. The transport is the seam only:

- In scope: one unary task per request, blocking `send`/`recv` bridged to a
  transport-owned runtime, the 64 MiB encode/decode bound, tonic error to
  `IpcError` mapping, abort cancelling in-flight calls and unblocking `recv`,
  fail-fast after an unrecoverable transport failure, and unit tests against an
  in-process tonic server.
- Out of scope: wiring into `Sidecar`/`Session`, timeout fate policy, config
  selection, TLS/mTLS/token authentication and endpoint validation (ADR 0008,
  `7-grpc-client-auth`), server SDKs, and ODBC SQLSTATE selection. Do not edit
  `sdk/src/sidecar.rs`, `session.rs`, `supervisor.rs`, `odbc/`, or `env.rs`
  except the `IpcError` variant noted below.

## Frozen design (architect-settled)

1. **Feature gate.** Add a `grpc` feature to the `flex-odbc` crate; it enables
   `flex-odbc-proto/grpc` and optional `tokio`/`tokio-util` dependencies. Gate
   the module `#[cfg(feature = "grpc")] pub mod grpc;`. The default pipe build
   must not compile tonic or tokio (ADR 0007 §2, `flex-odbc-proto` feature
   design). Add `tokio = "1.54"` and `tokio-util = "0.7"` to
   `[workspace.dependencies]`; the lock already has both. Tests may use a
   dev-dependency on `tokio-stream` (net) for the in-process server.
2. **Public surface.** `GrpcTransport::connect(endpoint: &str) -> Result<Self,
   IpcError>`. It creates a multi-thread tokio `Runtime` owned by the transport,
   builds the channel inside runtime context (`Endpoint::from_shared` +
   `connect`; `connect_lazy` panics outside a runtime), and connects eagerly so
   an unreachable endpoint fails at construction with `IpcError::Closed`.
   Plaintext loopback is used by the tests; TLS and endpoint scheme rules are
   `7-grpc-client-auth` and must not be invented here.
3. **64 MiB bound.** A transport constant of 67,108,864 bytes.
   - Client: set `max_encoding_message_size` and `max_decoding_message_size`
     on the generated `SidecarClient`.
   - `send` rejects a request whose `prost::Message::encoded_len()` exceeds
     the bound synchronously with `IpcError::Protocol`, before the request is
     queued or encoded. This is the explicit mapping; the spike proved the
     gRPC status for a size rejection is not stable.
   - Server tests configure the generated `SidecarServer` with the same
     encode/decode limits.
4. **Blocking bridge.** `send(&mut self, &Request)` clones the request,
   enqueues it on a tokio unbounded channel, and returns without waiting for
   the runtime. A dispatch task spawns exactly one unary call per request,
   keyed by `request_id`. Each call pushes `Result<Response, IpcError>` onto a
   `std::sync::mpsc` queue; `recv` blocks on that queue on the existing OS
   thread. Responses may arrive in any order; `Session` routes by
   `request_id`.
5. **Runtime ownership.** The runtime lives in the state shared by the split
   halves and abort action, and no spawned task holds that owning `Arc`. All
   three parts are dropped on OS threads, so the last drop tears the runtime
   down outside async context (never "cannot block"). A long-lived task must
   not keep the runtime alive.
6. **Abort.** `SessionAbort::abort` cancels every call currently in flight
   (a cancellation token per in-flight `request_id`, registered by the call
   task and removed when it finishes) and enqueues exactly one abort sentinel
   so `recv` unblocks even when no call is in flight. The call task's
   cancellation branch does not enqueue a second sentinel; abort is
   idempotent. The transport does not decide session fate (ADR 0007 §3):
   `recv` surfaces the abort and `7-grpc-session-composition` decides.
7. **Errors.**
   - Add one variant to `IpcError`: `Aborted` (message: the request was
     aborted). It is the `recv` result after `abort`.
   - `Code::Cancelled` status -> `Aborted`; `Code::Unavailable` and a failed
     eager connect -> `Closed`; every other call `Status` (including decode
     and size failures reported by tonic) -> `Protocol` carrying the code and
     message. A response whose `protocol_version` is not
     `ipc::PROTOCOL_VERSION` is `Protocol`.
   - Any of `Closed`/`Protocol` from a call is unrecoverable: mark the
     transport dead. After that, `send` returns `Closed` immediately and
     `recv` returns queued results, then `Closed`, without blocking.
   - No SQLSTATE string is produced by the transport. The existing call sites
     keep mapping an establishing failure to `08001` and an established-
     connection failure to `08S01`; composition owns that choice. The
     exception is the non-fatal server failure below, which is `HY000`.
8. **Byte-identical pipe.** No change to pipe framing, pipe behavior, or
   `PROTOCOL_VERSION`. The envelope is carried directly; do not add a 4-byte
   prefix or wrap it in `bytes` (ADR 0007 §2).

### Server-reported per-request failures (`arch-f3-server-panic`)

The server SDKs deliberately contain a handler panic: the session stays usable
and the call answers the pinned status `internal("sidecar handler panicked")`
(`grpc-server-sdk-rust.md:146-148`; the C#/Java SDKs pin the same message). A
closed session and a duplicate in-flight request id answer
`failed_precondition`. The host must treat both as a failure of one request,
not as an unrecoverable transport failure (ADR 0007 §3: only a closed channel,
an authentication failure, an unsupported protocol version, or a malformed
reply kills the session).

Frozen contract:

- Add a non-fatal `IpcError` variant for a server-reported per-request failure.
  It must carry the peer's status code and message; the exact name and shape
  are the coder's choice (`Server` below).
- `map_status` mapping:
  - `Code::Cancelled` -> `Aborted`, `Code::Unavailable` -> `Closed`,
    `Code::Unauthenticated`/`Code::PermissionDenied` -> `Unauthenticated`:
    unchanged.
  - `Code::FailedPrecondition` -> `Server`.
  - `Code::Internal` -> `Server` **only** when the status message is exactly
    `sidecar handler panicked`, the cross-SDK containment message.
  - Every other status, including an `Internal` with any other message, stays
    `Protocol` and fatal. This keeps tonic's client-side response-decode
    failure, which also arrives as `Internal`, on the fatal path (ADR 0007 §3
    "the reply is malformed").
- `Server` is not fatal: it must not mark the transport dead, `send` must not
  fail fast after it, and later requests must round-trip.
- The FFI boundary reports `Server` as `SQL_ERROR`/`HY000` on the calling
  handle in every phase (establishing or established), and does **not** call
  `env.shutdown()`. This deliberately differs from `08001`/`08S01`: the
  channel is intact and the peer rejected one request. Extend the
  `transport_applied_fate` shutdown gate (or add a sibling predicate) so every
  direct transport-error call site picks up both behaviors; the coder chooses
  the minimal mechanism.
- The advisory-cancel semantics and the cancel-ack `08001` rule are unchanged
  and out of scope (ADR 0002 §4/§5).
- Evidence on both sides: a host transport test that a server failure leaves
  the transport usable, and an end-to-end harness case where the real server
  SDK contains a panicking handler. The existing
  `handler_panic_returns_internal_and_keeps_the_session` server test stays
  green.

## Required unit tests (behind `#[cfg(all(test, feature = "grpc"))]`)

| Test | Contract |
|---|---|
| `request_round_trips_through_the_unary_call` | send then recv returns the server's `Response` with the same `request_id` and `protocol_version` 1. |
| `responses_route_by_request_id` | two requests queued before any recv; both responses are received with their own ids; arrival order is not asserted. |
| `abort_cancels_the_in_flight_call_and_unblocks_recv` | handler started and blocked; abort from another OS thread; recv returns `Aborted` promptly; the handler future is dropped (RPC cancelled). |
| `abort_unblocks_recv_with_no_call_in_flight` | abort before any request; recv returns `Aborted` promptly; a second abort is harmless. |
| `oversize_request_is_rejected_before_send` | request encoded length above 64 MiB; `send` returns `Protocol` synchronously and the handler never runs. |
| `wrong_protocol_version_is_a_protocol_error` | server replies with `protocol_version` 2; recv returns `Protocol` and later sends fail fast. |
| `closed_endpoint_fails_fast` | connect to a port with no listener returns `Closed` within a bounded time. |
| `dropped_channel_fails_fast` | round trip succeeds, server shuts down, then send/recv fail with `Closed` within a bounded time and a later send returns immediately. |
| `status_mapping_is_explicit` | the tonic `Status`/error mapping helper maps `Cancelled` -> `Aborted`, `Unavailable` -> `Closed`, `FailedPrecondition` -> `Server`, `Internal("sidecar handler panicked")` -> `Server`, any other `Internal` (for example tonic's decode failure) -> `Protocol`, and other statuses -> `Protocol`. |
| `server_failure_keeps_the_transport_alive` | a handler answers one call with `internal("sidecar handler panicked")`: `recv` returns `Server`, the transport is not dead, `send` does not fail fast, and the next request round-trips. |

Tests use a real loopback listener with the generated `SidecarServer` on its
own runtime thread, never a live sidecar process. Bound every wait (2 s) so a
regression fails instead of hanging.

## Gate

Default gate unchanged: `cargo fmt --all -- --check`, `cargo clippy
--workspace --all-targets -- -D warnings`, `.\scripts\test.ps1`. Additionally,
because the feature is off by default, run once on the branch:

```
cargo test -q -p flex-odbc --features grpc --lib -- --test-threads=1
cargo clippy -q -p flex-odbc --features grpc --all-targets -- -D warnings
```

The default build must still compile no tonic; note the feature run's result in
the handoff.
