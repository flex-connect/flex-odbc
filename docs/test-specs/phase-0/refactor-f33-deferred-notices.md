# Deferred teardown notice flush (Phase 0, tooling)

Plan task: `refactor-f33-deferred-notices`. Finding: accepted concurrency
finding F33 (low) in `docs/audits/architecture/agreed-findings.md` (`:482-502`,
"F33 — low — deferred teardown notices wait for the next request").

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-preserving
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred/open.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, `sdk/src/session.rs`,
`proto/`, `samples/`, `scripts/`, or `docs/archive/deferred/open.md` changes. The
tester changes only this spec and `test-harness/tests/deferred_notice_flush.rs`;
the coder implements the fix and unit tests in `sdk/src/sidecar.rs` and
updates the F33 status in `docs/audits/architecture/agreed-findings.md` only.

## Scope

In scope (behavior-preserving refactor; no wire, server, or ODBC behavior
change):

1. **Flush deferred notices when the round-trip slot frees.** `notify`
   (`:551-574`) uses `session.try_acquire` and pushes a `DeferredNotice` when
   the slot is busy; `request_as` (`:410-521`) flushes deferred notices only
   when a later request takes the slot (`:444`); `notify` flushes only when a
   later notice takes the slot (`:572`); `flush_deferred` (`:582-601`) has no
   timer or background caller. An idle session keeps deferred teardown notices
   queued indefinitely. Flush them when the round-trip slot releases, without
   waiting for a later request or notice.
2. **Guard-wrapper shape (natural implementation).** Add a production guard
   wrapper in `sdk/src/sidecar.rs` that owns the session `SlotGuard` and whose
   `Drop` calls `flush_deferred` while the slot is still held, and use it for
   the slot acquisitions in both `request_as` and `notify`. A short background
   task is also acceptable only if it preserves notice order and failure
   reporting; the structural test pins the guard-wrapper shape (see
   "Conflicts / pending").
3. **Implementation surface.** `sdk/src/sidecar.rs` only, apart from this
   fixture/spec and the F33 status line in
   `docs/audits/architecture/agreed-findings.md`. `sdk/src/session.rs` (`Slot`,
   `SlotGuard`, `acquire_until`, `try_acquire`) is not changed. No new
   dependency and no public API change.

Out of scope:

- No change to `sdk/src/session.rs` or the session `SlotGuard`.
- No change to when `notify` defers: a busy slot still queues the notice and
  returns `NotifyOutcome::Deferred` immediately without waiting.
- No change to `NotifyOutcome`, `TeardownFailureReporter`, `DeferredNotice`,
  `flush_deferred`'s write path, logging text, or failure reporting.
- No change to frame order: deferred notices stay FIFO and still precede the
  next request's or notice's own frame.
- No change to request/response deadlines, cancellation, retries, refresh, or
  any ODBC behavior.
- No existing test expectation, spec, baseline, or test-data change.
- No wire-protocol, server, mock, sample, export-list, or conformance change.
- No change to `docs/archive/deferred/open.md` (no DEF entries).
- No `.claude/` writes and no `Cargo.toml`/`Cargo.lock` change.

## Target contract

- **Flush on slot release.** When a holder of the round-trip slot releases it,
  any queued deferred teardown notices are written then, even when no later
  request or notice arrives. Every release path of `request_as` (success, error
  return, or the queued-cancel return after acquiring the slot) and the slot
  held by `notify` releases through the guard, so a notice queued while the
  slot was busy is written when the holder finishes.
- **Flush while the slot is still held.** The guard's `Drop` runs
  `flush_deferred` before releasing the session `SlotGuard` (an owned
  `SlotGuard` field drops after `Drop::drop` returns; an explicit release
  inside `Drop` must come after `flush_deferred`). No second frame may take the
  slot between the deferred flush and the release.
- **Order preserved.** Deferred notices stay FIFO in the `deferred` queue: they
  are written in the order they were queued, and any notice still queued when
  a request or notice takes the slot is written before that request's or
  notice's own frame. The explicit pre-frame `flush_deferred` call in
  `request_as` (`:444`) and `notify` (`:572`) stays, before `write_after` /
  `send_notice` respectively.
- **Failure reporting preserved.** `flush_deferred` keeps its semantics: a
  failed deferred write logs to stderr (`crate::trace::warn`), drops that
  notice, and invokes its reporter, which records `08S01` on the environment
  that queued it; a successful deferred write invokes nothing and records no
  diagnostic. The guard `Drop` must not panic, return a value, or swallow the
  reporter.
- **No behavior change otherwise.** Same single-execution path, same
  responses, same notify outcomes, same sequence/cancellation behavior; the
  existing deferred-notice unit tests stay green.

## Required coder unit tests

The coder writes unit tests in the `mod tests` block of `sdk/src/sidecar.rs`
covering:

- **Deferred notice is written when the in-flight request releases the slot
  with no later request or notice.** Hold the slot through a real `request`
  (spawn the request in a scoped thread, receive its frame on the writer
  channel, call `notify` while the request is in flight so it is deferred,
  dispatch the request's reply, join the request), then assert the deferred
  frame reaches the writer channel with no further request or notice sent.
  Bound every wait with `recv_timeout`.
- **Notice order is preserved.** Queue at least two deferred notices (for
  example two `free_stmt` notices with distinct statement ids, or `free_stmt`
  then `disconnect`) while a request holds the slot; complete the request;
  assert both frames are written in FIFO queue order, with no intervening
  request or notice needed. Bound every wait with `recv_timeout`.
- **A failed deferred write on slot release still reports `08S01` on the
  environment.** Defer a notice through `env.notify` while a request holds the
  slot; close the writer receiver; complete the in-flight request so its guard
  release flushes and the deferred write fails; assert the environment has one
  `08S01` diagnostic naming the frame and error. Also keep the success case:
  a successful deferred write on slot release records nothing. Bound every
  wait with `recv_timeout`.
- **Existing deferred-notice tests stay green.** In particular
  `a_teardown_notice_is_deferred_while_the_slot_is_busy_and_delivered_after_release`,
  `a_failed_teardown_send_reports_failed`, and
  `a_failed_deferred_teardown_notice_records_08s01_on_the_environment`. Those
  tests hold the raw `session.request_slot()` and expect the next request to
  flush the deferred notice; that path must keep working.

The structural test in `test-harness/tests/deferred_notice_flush.rs` is the red
fixture; the coder's tests are the behavior oracle.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib sidecar::tests -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test deferred_notice_flush -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/deferred_notice_flush.rs` is the executable form of this
spec. It is a red structural assertion fixture: it fails on the current tree
and passes once a production slot-release guard flushes deferred notices from
its `Drop`, both slot acquisitions are wrapped by that guard, and the
pre-frame `flush_deferred` calls remain. It adds no dependencies, reads
`sdk/src/sidecar.rs` relative to `CARGO_MANIFEST_DIR`'s parent, normalizes CRLF
to LF, strips Rust comments and string-literal contents, and tokenizes the
source. It ignores the inline `mod tests` block and does not reference sidecar
internals at compile time, so it compiles on the current tree.

| Test | Assertion |
| --- | --- |
| `a_production_drop_guard_flushes_deferred_notices` | Outside `mod tests`, a production `impl Drop for <T>` exists whose `drop` body calls `flush_deferred` directly (`flush_deferred(`) or through a same-file helper whose body reaches it. Red: the only production `Drop` impl is `Sidecar`, whose body calls `terminate`, not `flush_deferred` |
| `request_and_notify_wrap_slot_acquisition_in_the_flush_guard` | In `request_as` and `notify`, the slot acquisition (`acquire_until` / `try_acquire`) is wrapped by a production `Drop` guard type from the previous assertion: constructed directly (`T {` or `T::`) after the acquisition or in the same statement, or through a same-file helper called after the acquisition whose body constructs `T`. Red: `request_as` binds `_slot` directly to `acquire_until(...)` and `notify` binds `_slot` directly to `try_acquire()` with no wrapper type |
| `request_and_notify_flush_deferred_before_their_frame` | In `request_as` and `notify`, a direct `flush_deferred(` call sits after the slot acquisition and before the own-frame call (`write_after` in `request_as`, `send_notice` in `notify`). Green on the current tree; a regression pin that the refactor keeps the pre-frame flush |

The test does not pin the guard type name, the helper name, whether the wrapper
is a struct literal or an associated constructor, or the exact formatting of
the slot binding. It does not inspect the order of statements inside
`Drop::drop`; the coder's unit tests prove the flush-on-release order and the
`08S01` reporter behavior.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by the existing `sidecar::tests` deferred-notice
  tests and the full suite in the acceptance commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `a_production_drop_guard_flushes_deferred_notices` | host-only tooling | red: only `Sidecar` has a `Drop` impl, and it does not call `flush_deferred` | **green** |
| `request_and_notify_wrap_slot_acquisition_in_the_flush_guard` | host-only tooling | red: `request_as`/`notify` bind the raw `SlotGuard` with no flush guard | **green** |
| `request_and_notify_flush_deferred_before_their_frame` | host-only tooling | green (regression pin) | **green** |

## Conflicts / pending

- None. The F33 fix is a single-file behavior-preserving refactor with no
  reference conflict and no capture dependency.
- The structural test pins the guard-wrapper shape described in the plan's
  "natural shape". If the coder instead implements the allowed background-task
  variant, the coder raises the spec/test defect through the architect and the
  tester revises the structural assertion (bounded iteration per roadmap) to
  match that shape while still requiring order and failure reporting.
- The existing deferred-notice tests hold the raw `session.request_slot()`
  guard, whose `Drop` is in `sdk/src/session.rs` and is unchanged; dropping it
  does not flush, and the next request/notice still flushes as before, so those
  tests stay green without edits.
