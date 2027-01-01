> **Archived 2026-12-31.** Historical plan for F1/F2, superseded by
> [ADR 0002](../adr/0002-ipc-concurrency-cancellation.md) decisions 2 and 3
> and [ADR 0007](../adr/0007-grpc-transport.md). This file keeps the original
> plan record.

# IPC spine fixes: F1 (bounded write) and F2 (terminate liveness)

Status: in progress (2026-12-05). Source: `docs/audits/architecture/agreed-findings.md`
F1 and F2. Contract: ADR 0002 decisions 2 and 3.

## F1 — the request deadline must cover the frame write

**Problem.** `Sidecar::request` takes the writer mutex and calls `send_frame`
before arming the deadline (`sdk/src/sidecar.rs`). `write_all` on a full pipe
blocks forever if the sidecar stopped reading; a single-threaded caller blocks
past `ipc.timeout.ms`, and `send_cancel` takes the same mutex so it cannot help.

**Design.** Move the blocking write off the caller:

- `Sidecar` owns a **writer thread** that owns `PipeWriter` and receives encoded
  frames from an unbounded channel. It is the only writer, so frames stay atomic
  and FIFO.
- `write()` becomes: lock a short `writer` mutex, publish the in-flight record,
  `send` the frame to the channel, unlock. Enqueue is non-blocking.
  Ordering is preserved: a cancel observes the in-flight record only after the
  data frame has been enqueued (publish and enqueue happen under the same short
  lock), so it can never precede its target.
- The caller then waits for the response with the existing deadline. If the
  writer is blocked in `write_all`, the response never arrives, the caller times
  out, and `terminate` kills the child — which closes the pipe and unblocks the
  writer thread. This bounds the caller without a write-completion signal.
- `terminate`: set dead, drop the channel sender, kill/reap the child, clear
  pending, join the writer thread, then join the reader. Join the writer first
  so a blocked write is unblocked by the child kill before we join.
- A writer-thread write error marks the transport dead and wakes waiters, as the
  reader loop does today.

**Test.** Mock `hang` mode + a request frame larger than the pipe buffer (a long
SQL text or many bound parameters). Assert the call returns `08001` within the
deadline and a following call fails fast. This is the test F1 says is missing.

## F2 — `terminate` must not hang on an inherited stdout

**Problem.** `terminate` kills only the direct child, then joins the reader
thread blocked on the child's stdout. A wrapper (`cmd /c ...`, a launcher) can
spawn the real sidecar as a grandchild that inherits stdout; killing the wrapper
leaves the grandchild holding the pipe, so `SQLFreeHandle(ENV)`/`Drop` hangs.

**Design.** Give each environment its own **Job Object** with
`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, created per `Sidecar`, with the child
assigned at spawn (nested inside the existing process-wide host-exit job, which
is fine on Windows 8+). In `terminate`, call `TerminateJobObject` on the
per-environment job before joining the reader/writer; that kills the whole tree,
closes the inherited stdout, and the joins complete. Keep the process-wide job
for host-exit protection.

- Put the job plumbing in `platform.rs` (OS-specific code), exposed as a small
  RAII handle: spawn-time creation/assignment and `terminate`.
- `terminate` stays idempotent and error-swallowing; a job handle is closed on
  drop.
- If `AssignProcessToJobObject` fails during spawn, log and continue (as the
  process-wide job does today) so allocation still works in a non-nesting host.

**Test.** A wrapper command (for example `cmd /c "<mock>"`) whose grandchild
holds stdout. Assert `SQLFreeHandle(ENV)` returns promptly (a few seconds) and
the whole tree is gone; without the per-environment job it would block. Keep the
existing direct-child reaping test.

## Files

- `sdk/src/sidecar.rs` — writer thread, channel, terminate order.
- `sdk/src/platform.rs` — per-environment Job Object (`Job` RAII) and the
  existing process-wide host-exit job kept.
- `sdk/src/ipc/` — no wire change; `PipeWriter` moves into the writer thread.
- Tests: `test-harness/tests/ipc_deadline.rs` (F1) and a new liveness test for
  F2.
- Docs: ADR 0002 decision 2 and `.claude/rules/wire-protocol.md` drop the
  "a blocked write has no deadline" limitation; `docs/deferred.md` removes the
  matching note; `docs/audits/architecture/agreed-findings.md` marks F1/F2 resolved
  when merged.

## Out of scope

Cancellation protocol changes, idle shutdown/reuse (#22), and any wire-format
change. One PR for F1+F2 (they touch the same `sidecar.rs` lifecycle and the
same tests); split only if the reviewer finds the diff unreviewable.
