# Channel reserve_notice process-stop claim (Phase 0, host/tooling)

Plan task: `refactor-t9-reserve-notice-stop-claim`. Finding: accepted
concurrency finding T9 (low) in `docs/audits/concurrency/agreed-findings.md`
(`:258-275`, "`Channel::reserve_notice` bypasses stop_claim").

This is a **host/tooling** fixture, not an ODBC function capture. There is no
ODBC reference URL and no Reference digest is needed: this is a
behavior-preserving refactor with no ODBC reference. There is no SQL Server
scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline
JSON, no `PENDING_REPLAY` work, and no `docs/archive/deferred/open.md` change. Nothing
under `tools/sqlserver-baseline/`, `test-data/expected/`, `proto/`, `samples/`,
`scripts/`, or `docs/archive/deferred/open.md` changes. The tester changes only this
spec and `test-harness/tests/reserve_notice_stop_claim.rs`; the coder implements
the fix and unit tests in `sdk/src/odbc/handles/channel.rs` and updates the T9
status in `docs/audits/concurrency/agreed-findings.md` only.

## Scope

In scope (behavior-preserving refactor; no wire, server, or ODBC behavior
change):

1. **Honor the process-stop claim in `reserve_notice`.** At the branch base,
   `reserve_notice` (`sdk/src/odbc/handles/channel.rs:181-195`) ignores
   `stop_claim`, sees `ChannelState::Open`, increments `in_flight`, and
   returns `Reservation::Acquired`. `claim_process_stop` (`:413-422`) sets
   `stop_claim` only when `in_flight == 0 && connected == 0`, and
   `close_for_process_stop` (`:438-468`) does not re-check `in_flight`; it
   replaces the state with `IdleClosed` and shuts the sidecar down while a
   notice is in flight, losing the teardown notice and recording a spurious
   `08S01` on the environment handle. Make `reserve_notice` return
   `Reservation::NoSession` when `stop_claim` is set, before acquiring the
   in-flight slot.
2. **Implementation surface.** `sdk/src/odbc/handles/channel.rs` only, apart
   from this fixture/spec and the T9 status line in
   `docs/audits/concurrency/agreed-findings.md`. No new dependency and no public API
   change is required.

Out of scope:

- No change to `sdk/src/odbc/handles/env.rs`: `Reservation::NoSession` already
  maps to `NotifyOutcome::Sent` in `notify_on` (`:1031-1034`), so a notice that
  loses to a process stop sends nothing and records no `08S01`.
- No change to the `Reservation` enum variants or their meanings.
- No change to `claim_process_stop`'s idle gate (`in_flight == 0 && connected
  == 0`), `release_process_stop_claim`, or `close_for_process_stop`'s
  state transition and shutdown sequence.
- No change to `reserve`, `begin_reopen`, `begin_reopen_until`,
  `finish_reopen`, `install`, idle-close, or any ODBC behavior.
- No wire-protocol, server, mock, sample, export-list, or conformance change.
- No existing test expectation, spec, baseline, or test-data change.
- No change to `docs/archive/deferred/open.md` (no DEF entries).
- No `.claude/` writes and no `Cargo.toml`/`Cargo.lock` change.

## Target contract

Chosen contract (the finding's smallest proposed fix):

- **`reserve_notice` checks `stop_claim` before acquiring.** Under the channel
  state lock, when `data.stop_claim` is set, `reserve_notice` returns
  `Reservation::NoSession` without incrementing `in_flight`, without returning
  `Reservation::Acquired`, and without touching the sidecar. The check happens
  before the `Open`/`Acquired` path and before any `in_flight += 1`, in the
  same critical section as the state read, so there is no window between the
  check and the slot increment in which `claim_process_stop` can set the claim.
- **Existing outcomes are preserved.** An open, unclaimed channel still returns
  `Reservation::Acquired` and increments `in_flight` (the returned `Active`
  still decrements it on drop). A `Dead` channel still returns
  `Reservation::Dead`. A host-only or `IdleClosed` channel still returns
  `Reservation::NoSession`.
- **No overlap with the process stop.** Either `claim_process_stop` observes
  `in_flight > 0` and returns `false`, or a later `reserve_notice` observes
  `stop_claim` and returns `NoSession`. A claimed channel never hands out
  `Reservation::Acquired`, so `close_for_process_stop` cannot replace the state
  with `IdleClosed` and shut the sidecar down while a notification notice is in
  flight; the notice is not lost and no spurious `08S01` is recorded.
- **No behavior change otherwise.** `notify_on` still maps `NoSession` to
  `NotifyOutcome::Sent`, a real notice on an unclaimed open channel still
  sends the same frame with the same deadline and reporter, and the process
  stop still closes the channel to `IdleClosed` and shuts the sidecar down.

The finding's alternative (`claim_process_stop` re-checks `in_flight` after
setting the claim and releases if a notice started) is not the chosen
contract. If the coder believes it is required instead, raise it through the
architect and the tester revises the spec and structural assertion (bounded
iteration per roadmap) while still requiring that `Acquired` and a successful
claim never overlap.

## Required coder unit tests

The coder writes unit tests in the `mod tests` block of
`sdk/src/odbc/handles/channel.rs`, using the existing `plan` helper and the
existing `FakeSidecarClient` test double (`crate::sidecar_test_support`),
covering:

- **A claimed channel reports `NoSession` and keeps the slot free.** Install
  an open channel with a fake sidecar and idle close disabled
  (`idle_timeout: None`); `claim_process_stop()` returns `true`;
  `reserve_notice()` returns `Reservation::NoSession`; `in_flight` stays `0`
  (not incremented) and the fake sidecar receives no request. After
  `release_process_stop_claim()`, `reserve_notice()` returns
  `Reservation::Acquired`, `in_flight` becomes `1`, and dropping the `Active`
  returns `in_flight` to `0`, after which `claim_process_stop()` succeeds
  again.
- **`claim_process_stop` and `reserve_notice` never overlap.** Run both calls
  concurrently (scoped threads with a `Barrier`, repeated over many
  iterations); record each iteration's `claim_process_stop` result and
  `reserve_notice` outcome. Assert an iteration never has both a successful
  claim and `Reservation::Acquired` (a successful claim must pair with
  `NoSession`; an `Acquired` reservation must pair with a `false` claim).
  Release the claim and drop any `Active` each iteration. Bound every wait
  (channel `recv_timeout` or joining threads that do not block on I/O); no
  unbounded waits.
- **Process-stop close never runs with an acquired notice.**
  `reserve_notice()` while the channel is open returns `Acquired`;
  `claim_process_stop()` then returns `false`; dropping the `Active` leaves
  `in_flight == 0`; `claim_process_stop()` returns `true`; `reserve_notice()`
  now returns `NoSession`; `close_for_process_stop()` moves the channel to
  `IdleClosed` and shuts the fake sidecar down once
  (`FakeSidecarClient::shutdown_count() == 1`).
- **Existing outcome distinctions stay green.** `Dead` still returns
  `Reservation::Dead`; host-only and idle-closed channels return
  `Reservation::NoSession`. Existing channel tests
  (`idle_deadline_requires_no_request_and_no_connected_handle`,
  `host_only_channel_never_reopens`,
  `idle_closed_channel_reopens_and_retries_after_a_failure`,
  `disabled_idle_close_has_no_deadline`,
  `begin_reopen_until_expires_while_another_caller_reopens`) stay green.

The structural test in `test-harness/tests/reserve_notice_stop_claim.rs` is the
red fixture; the coder's tests are the behavior oracle.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib channel::tests -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test reserve_notice_stop_claim -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/reserve_notice_stop_claim.rs` is the executable form of
this spec. It is a red structural assertion fixture: it fails on the current
tree and passes once `reserve_notice` honors the process-stop claim. It adds no
dependencies, reads `sdk/src/odbc/handles/channel.rs` relative to
`CARGO_MANIFEST_DIR`'s parent, normalizes CRLF to LF, strips Rust comments and
string-literal contents, tokenizes the source, and ignores the inline
`mod tests` block. It does not reference channel internals at compile time, so
it compiles on the current tree.

| Test | Assertion |
| --- | --- |
| `reserve_notice_honors_the_process_stop_claim` | The inherent `reserve_notice` body checks `stop_claim` positively (not negated and not compared false), returns `Reservation::NoSession` after that check and before `Reservation::Acquired`, and checks `stop_claim` before incrementing `in_flight`; it still returns `Reservation::Acquired` for an open unclaimed channel, still reserves the in-flight slot, and still reports `Reservation::Dead` for a dead channel. Red: `reserve_notice` never mentions `stop_claim` |
| `process_stop_claim_and_close_contract_stays_intact` | The inherent `claim_process_stop` body still gates on `stop_claim`, `in_flight`, and `connected`; the inherent `close_for_process_stop` body still moves to `IdleClosed` and calls `shutdown`. Green on the current tree; a regression pin that the refactor does not weaken the process-stop close path |

The test does not pin the helper names beyond the existing public-in-crate
`reserve_notice` / `claim_process_stop` / `close_for_process_stop` functions,
the exact formatting of the guard (`if data.stop_claim`, a combined condition,
or a match arm), the order of the non-claim branches, or error-message text
(stripped with string literals where relevant). It pins only that the stop
claim is tested before any slot acquisition and before `Acquired`, while keeping
the `NoSession` / `Dead` / `Acquired` distinction.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to ODBC capture. Every test is a host-only
  tooling fixture (`replay: none`, `portability: host`). All run green in their
  own binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by `channel::tests` and the full suite in the
  acceptance commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `reserve_notice_honors_the_process_stop_claim` | host-only tooling (`replay: none`, `portability: host`) | red: `reserve_notice` ignores `stop_claim` | **green** |
| `process_stop_claim_and_close_contract_stays_intact` | host-only tooling (`replay: none`, `portability: host`) | green (regression pin) | **green** |

## Conflicts / pending

- None. The T9 fix is a single-file behavior-preserving refactor with no
  reference conflict and no capture dependency.
- The structural test pins the chosen `reserve_notice` contract. If the coder
  instead wants the finding's alternative (`claim_process_stop` re-checking
  `in_flight` after setting the claim), the coder raises the spec/test defect
  through the architect and the tester revises the structural assertion to
  accept that shape while still requiring that a successful claim and
  `Reservation::Acquired` never overlap.
- The coder's unit tests prove the behavior (slot stays free while claimed,
  mutual exclusion under concurrency, and close never runs with an acquired
  notice); the structural test alone does not execute the concurrency.
