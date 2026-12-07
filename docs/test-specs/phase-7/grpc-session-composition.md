# gRPC session composition (Phase 7)

Task: `7-grpc-session-composition`. Branch: `feat/grpc-session-composition`.
Frozen contract for the coder; the architect owns this file.

There is no ODBC entrypoint and no SQL Server capture. `odbc-tester` is not
applicable: no baseline scenario, `REQUIRED_SCENARIOS` change, or replay
assertion exists. The normative sources are ADR 0007 §3 and §5, ADR 0002 §2,
and the landed seam in `sdk/src/ipc/`. The oracle is the host unit tests below.

No `function-baselines.json` / `query-baselines.json` change, no
`REQUIRED_SCENARIOS` change, no export-table change. The pipe wire format,
`PROTOCOL_VERSION = 1`, `ipc/frame.rs`, and `ipc/pipe.rs` do not change.

## Scope

Make `Sidecar` composition transport-selectable and split per-request abort
from session death:

- In scope: a transport-neutral supervisor in `sdk/src/supervisor.rs`;
  `Sidecar::spawn` stays the pipe constructor and gains a feature-gated
  `Sidecar::connect_grpc`; `SessionAbort::close` as the terminal action;
  per-transport deadline policy; the gRPC branch of `alloc_env`; unit tests
  against an in-process tonic server.
- Out of scope: TLS/mTLS/token authentication, endpoint scheme rules, and
  `08001`/`08S01` auth mapping (`7-grpc-client-auth`); server SDKs
  (`7-grpc-server-sdk-rust`); config keys (none are added or changed);
  per-environment multiplexing; ODBC SQLSTATE selection.

## Frozen design (architect-settled)

1. **Transport-neutral supervisor.** Replace `ProcessSupervisor` with a
   `SessionSupervisor` that owns what is not pipe-specific: the split
   `SessionSender`/`SessionReceiver`/`SessionAbort`, the writer and reader
   threads, and one `SessionFate`.
   - `SessionSupervisor::pipe(spec, session) -> Result<Self, SidecarError>`
     keeps today's child/job/stdio spawn, builds `PipeTransport`, and selects
     `SessionFate::KillsSession`.
   - `#[cfg(feature = "grpc")] SessionSupervisor::grpc(endpoint, session)`
     calls `GrpcTransport::connect`, maps a failure to a new
     `SidecarError::Connect(#[source] IpcError)`, and selects
     `SessionFate::AbortsRequest`.
   - Both share one private `start(transport, fate, session)` that splits the
     seam exactly as the pipe does now (writer thread, reader thread).
   - `Sidecar` holds `session: Arc<Session>` and `transport: SessionSupervisor`.
     `Sidecar::spawn(spec, timeout)` is unchanged. Add
     `#[cfg(feature = "grpc")] pub fn connect_grpc(endpoint: &str, timeout:
     Option<Duration>) -> Result<Self, SidecarError>`.
   - `#[cfg(test)] SessionSupervisor::from_parts(abort, writer)` keeps the
     existing `SessionFate::KillsSession` shape so the pipe policy tests stay
     process-free.

2. **Deadline policy lives behind the composition seam.** `SessionFate` is
   `KillsSession` for the pipe and `#[cfg(feature = "grpc")] AbortsRequest`
   for gRPC (ADR 0007 §3).
   - A missed `ipc.timeout.ms` deadline (`IpcError::Timeout`) and a missed
     cancel acknowledgement (`Timeout` or `Closed`) call one policy method
     instead of `abort_session()` directly.
   - `KillsSession` runs today's `abort_session()` sequence unchanged: mark
     dead, close the writer, abort the transport, wake waiters, clear the
     in-flight record.
   - `AbortsRequest` calls only `SessionAbort::abort` (cancel the in-flight
     RPCs and unblock `recv`); it must not mark the session dead, wake
     waiters, or clear the in-flight record. The timed-out request already
     removed its own waiter and in-flight record. The next request runs on the
     same session (ADR 0007 §3).
   - `shutdown`/`terminate`/`Drop` always perform the full teardown for both
     transports.

3. **Terminal close is distinct from per-request abort.** Add
   `fn close(&self)` to `SessionAbort` with a default body of `self.abort()`,
   so `PipeAbort` is unchanged (killing the child closes the pipe).
   - `GrpcAbort::close` stops the transport for good: set the shared dead
     flag through a close-once guard, cancel every in-flight token, and queue
     exactly one `Err(IpcError::Closed)` so a blocked `recv` returns.
   - `GrpcAbort::abort` keeps today's semantics: cancel the in-flight calls
     and queue one `Err(IpcError::Aborted)`; it leaves the transport usable.
   - Full teardown calls `close`, not `abort`, so the gRPC reader thread
     observes `Closed`, exits, and `join` completes. The pipe is byte-identical
     because its default `close` is `abort`. Do not detach the reader thread.

4. **Reader-loop fate is transport-neutral.** The reader loop treats
   `IpcError::Aborted` as a per-request event: discard it and continue. Every
   other `recv` error or clean EOF ends the loop and calls
   `Session::transport_stopped()`. The pipe never returns `Aborted`, so its
   behavior and its `transport_stopped` path are unchanged. This is what keeps
   a gRPC timeout from marking the session dead.

5. **Request and cancel paths keep their shape.** `request` still takes the
   one data slot, checks dead, registers the waiter, publishes in-flight,
   enqueues through the writer, waits, removes the waiter and in-flight
   record, applies the deadline policy, then validates protocol version,
   echoed id, and body. `cancel` still takes the single cancel slot
   out of band and keeps the capability and `HYC00`/`HY008` semantics. gRPC
   `send` is non-blocking, so it uses the same writer thread and the same
   publish/enqueue ordering as the pipe.

6. **Transport selection in `alloc_env` (`sdk/src/odbc/ffi/env.rs`).** No new
   config keys; `config.rs` is unchanged.
   - `TransportType::Pipe`: the existing `ipc.mode` `IM001`,
     `protocol.type` `IM001`, `CommandSpec::parse`, and `Sidecar::spawn`
     path, unchanged.
   - `TransportType::Grpc`: validate `protocol.type` first (same `IM001`
     message and ordering). With the `grpc` feature, call
     `Sidecar::connect_grpc(config.transport_endpoint, config.ipc_timeout())`.
     Without the feature, keep the host-only stored `IM001` "not implemented"
     path.
   - The `hello` → `alloc_env` handshake, `set_supports_cancel`, and storing
     `Arc<Sidecar>` in `Environment.sidecar` are shared by both transports.
     A connect or handshake failure after a valid configuration is
     `SQLAllocHandle(ENV)` = `SQL_ERROR` with no handle, exactly as a pipe
     spawn failure is today.
   - `SQLFreeHandle(ENV)` keeps sending `free_env` then `shutdown`; for gRPC,
     shutdown sends `free_env` on the channel and then closes it. No reconnect
     and no pooling (ADR 0007 §5).

7. **Feature-gated build.** The default build compiles no tonic and keeps the
   gRPC `IM001`. All gRPC code stays behind `#[cfg(feature = "grpc")]`
   (`SessionFate::AbortsRequest`, `connect_grpc`, `SessionSupervisor::grpc`,
   the `env.rs` arm). The default build must stay warning-free under
   `-D warnings`.

## Required tests

The pipe tests are the existing `sdk/src/sidecar.rs` tests, extended where
noted. gRPC tests are behind `#[cfg(all(test, feature = "grpc"))]` and use a
real loopback listener with the generated `SidecarServer`, never a live
sidecar process. Reuse the transport tests' server helper (extract it to a
`#[cfg(all(test, feature = "grpc"))] pub(crate)` test-support module under
`sdk/src/ipc/grpc.rs`, or define an equivalent). Bound every wait (2 s) so a
regression fails instead of hanging.

| Test | Contract |
|---|---|
| `grpc_request_deadline_cancels_the_rpc_and_keeps_the_session_alive` | Handler for the first request blocks; second handler answers. With a short `ipc.timeout`, `Sidecar::request` returns `IpcError::Timeout` within the bound; the blocked handler future is dropped (server observes cancellation); the session is not dead; a second request succeeds on the same `Sidecar`. |
| `grpc_abort_during_recv_does_not_end_the_session` | With the reader blocked in `recv`, invoke the per-request abort action (test-only `Sidecar` hook is allowed); the reader consumes `Aborted` and continues; the session is not dead and a later request succeeds. |
| `grpc_cancel_ack_timeout_keeps_the_session_alive` | A data request is in flight and `set_supports_cancel(true)`; the server never acknowledges the cancel. `cancel` returns `CancelOutcome::Transport`; the session is not dead; after the data request returns, a new request succeeds. |
| `grpc_connect_failure_is_a_sidecar_error` | `Sidecar::connect_grpc` to a closed loopback port returns `Err(SidecarError::Connect(_))` within the transport's connect bound. |
| `pipe_request_deadline_still_kills_the_session` | Extend the existing `a_request_deadline_aborts_through_the_seam`: the abort still happens exactly once through the seam, the threads are still running, and the session is dead — a following `request` returns `IpcError::Closed` without blocking. |
| `pipe_cancel_ack_deadline_still_kills_the_session` | The existing `a_cancel_ack_deadline_aborts_through_the_seam` is unchanged and green. |

Environment tests (`sdk/src/odbc/ffi/env.rs`):

| Test | Contract |
|---|---|
| `grpc_config_allocates_host_only_env_with_stored_im001` and `grpc_config_connect_reports_stored_im001` | Gate with `#[cfg(not(feature = "grpc"))]`; the default build keeps the host-only `IM001`. |
| `grpc_non_protobuf_protocol_is_rejected_before_grpc_not_implemented` | Stays green in both builds: `protocol.type` is validated before transport construction. |
| `#[cfg(feature = "grpc")] grpc_config_connects_and_installs_the_sidecar` | An in-process server answers `hello` and `alloc_env`; a `grpc` config pointing at its endpoint yields a live environment with `Environment.sidecar` set, no stored failure, and `free_env` plus channel close on free. |

## Gate

Default gate unchanged: `cargo fmt --all -- --check`, `cargo clippy
--workspace --all-targets -- -D warnings`, `.\scripts\test.ps1`. Because the
feature is off by default, also run once on the branch with PowerShell:

```
cargo test -q -p flex-odbc --features grpc --lib -- --test-threads=1
cargo clippy -q -p flex-odbc --features grpc --all-targets -- -D warnings
```

The default build must still compile no tonic, and every existing pipe
conformance, replay, and query tier must stay green. Record both feature
results in the handoff.
