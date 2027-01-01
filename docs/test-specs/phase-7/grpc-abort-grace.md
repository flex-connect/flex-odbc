# gRPC abort grace: retire the `ABORT_GRACE` backstop (Phase 7)

Task: `7-grpc-abort-grace`. Branch: `feat/grpc-abort-grace`.
This is a documentation/design resolution, not an ODBC entrypoint and not new
protocol behavior. The architect owns the decision and the documentation edits;
`task-tester` writes this spec. There is no SQL Server capture and no
`tools/sqlserver-baseline/Scenarios/` change: the behavior is driver-internal
transport construction, and the ADRs are the oracle. No `function-baselines.json`
/ `query-baselines.json` change, no `REQUIRED_SCENARIOS` change, no export-table
change, no `proto/*.proto` or `PROTOCOL_VERSION = 1` change, and no change to the
pipe frame bytes.

## Decision (normative)

ADR 0008 §6's `ABORT_GRACE` backstop is **retired**. v1 has no five-second
watchdog and no channel-teardown backstop. The gRPC host-side `recv` is
guaranteed to return after `SessionAbort::abort` because the abort enqueues an
`IpcError::Aborted` sentinel directly on the transport result channel before it
returns; the reader loop treats that sentinel as a per-request event and keeps
receiving, so the session stays usable. The grace branch has no reachable
trigger and is removed from the normative text rather than implemented.

The fail-fast paths that do end a session are unchanged: a truly closed channel,
a protocol/malformed reply, or a failed authentication is still detected by
`recv`/`read_loop` and marks the session dead (ADR 0007 §3).

## Evidence: why `recv` cannot stay blocked after `abort`

No Microsoft ODBC reference page applies: this is not an entrypoint, and the
reference is silent on a driver-internal transport bound. The normative source is
the seam contract plus the landed code.

| Claim | Code path |
|---|---|
| The seam contract requires `abort` to wake a blocked `recv`. | `sdk/src/ipc/mod.rs:92-100` (`SessionAbort::abort` "MUST unblock an in-progress `SessionReceiver::recv`"). |
| A missed request deadline calls the abort action. | `sdk/src/sidecar.rs:160-177`; the `IpcError::Timeout` arm calls `self.transport.abort_request()` at `:165-169`. |
| A missed cancel acknowledgement uses the same per-request abort. | `sdk/src/sidecar.rs:224-255`; `abort_request` is `sdk/src/sidecar.rs:402-404`. |
| `abort` enqueues the sentinel on the same channel `recv` blocks on, before returning. | `sdk/src/ipc/grpc.rs:318-329`; `results_tx.send(Err(IpcError::Aborted))` at `:328`. `Shared.results_tx` is held by the transport state (`:222-231`), and `GrpcReceiver::recv` blocks on the paired `results_rx` (`:284-295`). |
| The result sender is always available to the abort action (unbounded channel, no dependency on the RPC task). | `sdk/src/ipc/grpc.rs:227` (`Sender`, unbounded `std::sync::mpsc`); `send` does not block and cannot be gated by a dying RPC. |
| The abort is idempotent; a duplicate abort cannot swallow the one sentinel already queued for a blocked `recv`. | `sdk/src/ipc/grpc.rs:321-325` (`abort_sent.swap(true)`); the first abort both sets the flag and enqueues at `:328`. |
| `abort_sent` is reset per send, so the session is reusable and the next request can time out and abort again. | `sdk/src/ipc/grpc.rs:251-275`; reset at `:267`. The transport is usable for the next operation (ADR 0007 §3). |
| The reader treats `Aborted` as a per-request event: it discards it and keeps receiving. | `sdk/src/sidecar.rs:477-492`; `Err(IpcError::Aborted) => continue` at `:481`. |
| A truly closed channel is still fatal: `recv` reports `Closed` and marks the transport dead. | `sdk/src/ipc/grpc.rs:284-309`; a closed result channel returns `IpcError::Closed` and sets `dead` at `:304-307`; fatal results set `dead` at `:297-301` and `is_fatal` at `:440-447`. |
| Any other reader error stops the reader and marks the session dead. | `sdk/src/sidecar.rs:482-491`; `transport_stopped` is `sdk/src/session.rs:345-352` (`mark_dead` + `wake_waiters`). |

Why the sentinel, not the RPC cancellation, is the guarantee: `recv` blocks on
the mpsc result channel, not directly on the gRPC call. `abort` both cancels the
registered RPC tokens (`cancel_in_flight`, `sdk/src/ipc/grpc.rs:354-360`, called
at `:327`) and, independently, enqueues the sentinel at `:328`. Even if a
future runtime failed to observe the cancellation, the channel message is
already visible to the blocked receiver, so the read loop returns. The only
way `abort` returns without enqueuing is the idempotent early return, and that
happens only when a prior abort already queued a sentinel that has not yet been
consumed.

## Why the 5-second watchdog alternative is rejected

- **Unreachable production branch.** With the real transport, `abort` always
  enqueues and `recv` always returns. A grace timeout could fire only if
  `SessionAbort` violated its contract.
- **No honest test without a fake.** Exercising it needs a fake non-cooperative
  transport that ignores cancellation, plus a wall-clock 5 s (or a shortened
  constant) sleep. That tests the fake, not the driver, and adds flaky timing to
  the suite.
- **Couples `recv` back to `abort`.** The seam deliberately makes the transport
  responsible for waking `recv` (`sdk/src/ipc/mod.rs:92-100`). A host-side
  watchdog moves that responsibility into the reader and re-splits the one
  contract the split was introduced to express.
- **The fate split is already correct.** Per-request abort yields the sentinel
  and the session survives; session death comes from `Closed`/`Protocol`/
  `Unauthenticated` in `recv` and `read_loop`. A watchdog would add a second,
  redundant session-death rule. ADR 0002 §4's cancel-ack-timeout row already
  states the session stays usable.

## Scenarios (acceptance)

There are no SQL Server baseline scenarios. Acceptance is the existing tests
that already pin the guarantee; this task adds no test.

- `abort_cancels_the_in_flight_call_and_unblocks_recv` - a blocked `recv` on an
  in-flight call returns `IpcError::Aborted` within the bound after `abort`, and
  the handler future is dropped (`sdk/src/ipc/grpc.rs:832-860`).
- `abort_unblocks_recv_with_no_call_in_flight` - `abort` with no call in flight
  still wakes `recv` with `IpcError::Aborted` (`sdk/src/ipc/grpc.rs:862-872`).
- `grpc_abort_during_recv_does_not_end_the_session` - the sidecar reader
  discards the `Aborted` sentinel, the session is not dead, and the next
  request succeeds (`sdk/src/sidecar.rs:819-836`).

Supporting timeout-path tests that depend on the same seam:
`a_request_deadline_aborts_the_request_and_keeps_the_session_alive`
(`sdk/src/sidecar.rs:562-589`) and `grpc_cancel_ack_timeout_keeps_the_session_alive`
(`sdk/src/sidecar.rs:863`).

## Expected outcomes

| Observation | Expected | Test |
|---|---|---|
| `recv` after `abort` with an in-flight call | returns `IpcError::Aborted` within the bound; handler dropped | `abort_cancels_the_in_flight_call_and_unblocks_recv` |
| `recv` after `abort` with no call in flight | returns `IpcError::Aborted` within the bound | `abort_unblocks_recv_with_no_call_in_flight` |
| Session after an `Aborted` receive | not dead; a later request succeeds | `grpc_abort_during_recv_does_not_end_the_session` |
| Truly closed channel | `IpcError::Closed`; session marked dead; later calls fail fast | `sdk/src/ipc/grpc.rs:284-309`, `sdk/src/sidecar.rs:482-491` |

Narrow proof run for this spec (not the whole suite):

```powershell
cargo test -q -p flex-odbc --lib abort_ -- --test-threads=1
```

Result: 3 passed, 0 failed (the three tests above).

## Documentation changes (architect)

The retirement is normative once these are removed or rewritten; historical and
deferred prose is **removed**, not annotated as "still deferred".

- `docs/adr/0008-grpc-auth.md` §6 — replace the "waits up to 5 seconds
  (`ABORT_GRACE`)" bullet, the "if `recv` has not returned after the grace"
  teardown bullet, and the "`ABORT_GRACE` is a fixed 5-second constant" bullet
  with the deterministic sentinel-return rule. Remove "plus `ABORT_GRACE`" from
  the user-issued cancel backstop bullet and align it to ADR 0002 §4 as amended.
  Update the implementation-status bullets at `:367-369` and `:385-386` so the
  backstop is retired, not deferred.
- `docs/adr/0007-grpc-transport.md` §3 — remove the backstop sentence at
  `:235-237`; keep the preceding "cancel unblocks `recv`" contract and the
  session-death list.
- `docs/archive/deferred.md` — delete the "ADR 0008 §6 `ABORT_GRACE` backstop is open"
  entry (`:3180-3185`) and remove it from the Phase 7 gRPC remaining-work list.
- `docs/developer/grpc-deployment.md` — replace the `ABORT_GRACE` bullet at `:248-251`
  with the deterministic `recv`-return statement.
- `docs/audits/architecture/doc-code-audit.md` — change the ADR 0008 decision-6 row
  (`:150`) from "deferred (documented)" to the retired/no-code-required verdict
  with current evidence, and update the summary row (`:34`).
- `docs/archive/roadmap.md` — remove `ABORT_GRACE` from the remaining-work lists at
  `:484`, `:495`, and the Phase 7 deferred ledger at `:783`.

Residual references to reconcile for the same consistency rule (the architect
should include them or record why not): `docs/test-specs/phase-7/grpc-conformance.md`
`:562-566` and `:716` still describe the backstop as an open/deferred gap.

## Consistency check

After the change, `grep` for `ABORT_GRACE` across `docs/` must return only
genuine historical records that are not normative requirements (for example the
rejected `ipc.abort.grace.ms` alternative in ADR 0008 "Alternatives
considered"). No normative text may require a five-second watchdog or a
channel-teardown backstop. The ADRs, the deployment guide, `docs/archive/deferred.md`,
the architecture audit, and the roadmap must agree that v1 relies on the
`IpcError::Aborted` sentinel and that the branch is retired.

## Non-goals

- No change to the v1 envelope or `PROTOCOL_VERSION`.
- No change to cancel wire semantics: `HelloResponse.supports_cancel`,
  `CancelRequest`/`CancelResponse`, `HYC00` without support, `HY008` when the
  cancel wins, and at most one outstanding cancel.
- No change to the per-request-versus-session SQLSTATE fate split: a timed-out
  request is `08001` establishing / `08S01` mid-operation and the session stays
  usable; a closed channel, malformed reply, or auth failure is `08S01` and the
  session is dead.
- No change to `SessionAbort`/`SessionReceiver` trait signatures or to the
  reader/writer threading.
- No new SQL Server baseline, `REQUIRED_SCENARIOS` entry, or capture.

## Conflicts / pending

None. The reference is silent (no entrypoint), and the checked-in captures are
not involved. The four code paths inspected (`abort` sentinel enqueue,
per-send `abort_sent` reset, reader `Aborted => continue`, and fatal-channel
marking) agree with the architect decision.
