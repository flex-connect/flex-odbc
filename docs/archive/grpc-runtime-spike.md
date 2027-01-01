> **Archived 2026-12-31.** Historical spike evidence for
> [ADR 0007](../adr/0007-grpc-transport.md). Still-applicable technical facts
> were extracted to [sidecar-guide.md](../developer/sidecar-guide.md); this
> file keeps the full spike record (decision, evidence, timings, versions,
> constraints, deferred items).

# gRPC runtime spike: blocking SessionTransport bridge

- **Status:** Complete (2026-12-07). Evidence for
  [ADR 0007](../adr/0007-grpc-transport.md) §2–§4; no implementation is
  committed.
- **Decision:** Build the future `SessionTransport` on tonic/tokio behind a
  blocking bridge, not on a gRPC client whose generated synchronous methods
  block (`grpcio`).
- **Prototype:** a throwaway crate under `target/grpc-spike/` (git-ignored, not
  part of this PR). Reproduce with
  `cargo run --quiet --manifest-path target/grpc-spike/Cargo.toml`.
- **Scope:** the seam in `sdk/src/ipc/mod.rs` only. No pipe behavior, service
  definition, proto change, or ODBC layer is touched.

## Question

`SessionTransport::into_split` hands the sidecar a `SessionSender`, a
`SessionReceiver`, and a `SessionAbort`. The sender runs on the writer thread,
the receiver blocks on the reader thread, and `abort` must unblock an
in-progress `recv` (ADR 0007 §3). Can that seam be carried over gRPC with one
unary RPC per `Request`, the 64 MiB message bound, and TLS, without forking
`Session` dispatch?

## Decision

Use **tonic 0.14 + tokio 1.54** with a bridge owned by the transport:

- A multi-thread tokio `Runtime` is owned by the transport. The runtime is
  created and entered before `Endpoint::connect_lazy`; the last of the sender,
  receiver, and abort halves drops it.
- `send` enqueues a cloned `Request` on an unbounded channel. A writer task
  `tokio::spawn`s **one unary Call per request**, keyed by `request_id`, and
  pushes each completed `Result<Response, IpcError>` to a response queue.
- `recv` blocks on a `std::sync::mpsc` channel filled by the async side, so it
  runs on the existing reader OS thread with no executor.
- `abort` trips a `CancellationToken`. Each call future is `select!`ed against
  it, so dropping the future cancels the RPC, and a sentinel unblocks `recv`
  even when no call is in flight. The spike's single session-scoped token is
  session-fatal: it stays tripped, so it is evidence for unblocking `recv`,
  not a transport design. The transport must cancel per request (a fresh token
  or deadline per in-flight call) so `SessionAbort` cancels only the calls in
  flight and the session survives (ADR 0007 §3).
- Client and server both set `max_decoding_message_size` and
  `max_encoding_message_size` to 67,108,864 bytes.
- TLS uses tonic's `tls-ring` (rustls) feature: `ServerTlsConfig` identity plus
  `ClientTlsConfig::ca_certificate` and `domain_name`.

Reject `grpcio`: it wraps gRPC C-core (CMake + C++). Its generated synchronous
unary methods block and cannot be cancelled from another thread, so a
cancellation-capable blocking seam still needs an async-to-blocking wrapper on
top. Its message limits are channel defaults overridable per call, but it buys
no simplicity while costing portability and build time. See the comparison
below.

## Evidence

Prototype run on Windows 11, 16 logical CPUs, `cargo 1.100.1`, protoc on PATH.

| # | Property | Observed |
|---|---|---|
| 1 | send on writer thread, recv on reader thread | 20/20 sequential round-trips matched; 20 tasks spawned |
| 2 | one unary task per request | 10 concurrent sends spawned 10 tasks; all responses matched |
| 3 | 64 MiB bound | 5 MiB echo matched (above the 4 MiB default); 64 MiB + 1 rejected in 10–18 ms |
| 4 | abort cancels in-flight RPC and unblocks recv | `recv` returned in 0.1–0.3 ms with `aborted`; server handler was dropped after 300 ms |
| 5 | TLS handshake | self-signed localhost cert, `https://` call succeeded |

Proof 3 detail: with the client encode limit enabled, the oversized send fails
locally as `Internal: h2 protocol error: http2 error`; with the client limit
disabled, the server rejects it as `OutOfRange: decoded message length too
large: found 67108891, limit 67108864`. Neither is `RESOURCE_EXHAUSTED`, so the
transport must not infer a size failure from the gRPC status code alone.

Proof 4 detail: the server handler slept 30 s; the abort fired 300 ms after
send; the server logged that the handler was dropped, so the RPC was cancelled
rather than abandoned.

Resolved versions: tonic / tonic-prost / tonic-prost-build 0.14.9, prost
0.14.6, tokio 1.54.1, tokio-util 0.7.20, hyper 1.13.1, h2 0.4.21, rustls
0.23.48, rcgen 0.14.12; 157 packages in `Cargo.lock`.

## Build cost

A cold debug build (target directory deleted; crate sources already in the
registry cache) took **23.91 s**. `cargo fetch` was warm and was not timed, so
the network/cold-cache cost is not measured. The release profile was not
measured. This cost was low enough that the spike ran inside the queued stage.

`grpcio` was not built. Its build pulls `grpcio-sys 0.13.0+1.56.2-patched`
(gRPC C-core 1.56.2) and needs CMake and a C++ toolchain; that cost is
unmeasured and is a risk for the decision, not evidence against it. Its API
shape alone (`Environment`/`ChannelBuilder`/`Client`, blocking generated
unary methods, `ClientUnaryCall::cancel`, channel-default
`max_receive_message_len`/`max_send_message_len` overridable per call through
`CallOption`) is a poorer fit for the seam than the tonic bridge.

## Constraints for the transport tasks

- Create and enter the runtime before connecting. `Endpoint::connect_lazy()`
  panics outside a runtime context (`there is no reactor running`).
- Tonic 0.14 split its codegen: use `tonic-prost` / `tonic-prost-build`; the
  TLS features are `tls-ring` or `tls-aws-lc`, not a plain `tls`. `tonic-build`
  has no `configure()` hook.
- Enforce the 64 MiB bound at the transport's encode/decode boundary
  (`max_*_message_size`), before allocation. There is no 4-byte frame prefix
  over gRPC (ADR 0007 §2). A gRPC size rejection is not a stable status code
  (see proof 3); map it explicitly.
- A long-lived task must not hold the runtime-owning `Arc` together with the
  request sender, or dropping the bridge cannot tear the runtime down. Never
  drop a `Runtime` inside async code: Tokio panics (`cannot block`). Keep the
  last owner on an OS thread.
- Define one abort sentinel, or drain duplicates: both the per-call cancel
  branch and the abort watcher can enqueue an abort result.
- Prost holds an encoded copy, so each in-flight request or response costs
  about 2× its payload. With the one-data-request slot an environment peaks at
  roughly 128 MiB for a pair of 64 MiB messages; five concurrent calls reach
  about 640 MiB only if the slot is relaxed.
- TLS was proved with a self-signed leaf used directly as the trust root.
  mTLS, trust-root configuration, and token authentication remain ADR 0008.
- This spike did not exercise the `Session` dispatcher; responses are matched
  by `request_id` there, so the receiver may return them in any order.

## Deferred

- Release-profile build cost and cold-registry fetch cost.
- `grpcio` build cost (not measured; decision does not depend on it).
- Data-path behavior through `Session` (serialization, cancel capability) —
  owned by `7-grpc-transport-client` and `7-grpc-session-composition`.
