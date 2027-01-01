# enumerate::establish launcher establishing guard (Phase 0, host/tooling)

Plan task: `refactor-t10-enumerate-establishing`. Finding: accepted
concurrency finding T10 (low) in `docs/audits/concurrency/agreed-findings.md`
(`:289-309`, "`enumerate::establish` lacks the launcher `establishing` guard");
tracking item `docs/tracking/items/2026-12/T10.md`.

This is a **host/tooling** fixture, not an ODBC function capture. There is no
ODBC reference URL and no Reference digest is needed: this is a
behavior-preserving refactor with no ODBC reference. There is no SQL Server
scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline
JSON, no `PENDING_REPLAY` work, and no `docs/archive/deferred/open.md` change. Nothing
under `tools/sqlserver-baseline/`, `test-data/expected/`, `proto/`, `samples/`,
`scripts/`, or `docs/archive/deferred/open.md` changes. The tester changes only this
spec and `test-harness/tests/enumerate_establishing_guard.rs`; the coder
implements the fix and unit tests in `sdk/src/odbc/enumerate.rs` (and
`launcher::tests` for the idle-stop-deferred behavior), updates the T10 status
in `docs/audits/concurrency/agreed-findings.md`, closes
`docs/tracking/items/2026-12/T10.md`, and regenerates the tracking views
(`items.csv`) with `.\scripts\update-tracking.ps1`.

## Scope

In scope (behavior-preserving refactor; no wire, server, or ODBC behavior
change):

1. **Hold the launcher `establishing` guard in `enumerate::establish`.** At the
   branch base, `establish` (`sdk/src/odbc/enumerate.rs:131-195`) calls
   `env.connect_sidecar(&plan)` (`:144`), runs `sidecar::run_handshake` (`:166`),
   and calls `env.install_probe_session` (`:168`) without holding
   `launcher::establishing`. `launcher::idle_loop`
   (`sdk/src/launcher.rs:1448-1533`) gates the idle stop on
   `state.establishing > 0` (`:1455`); `launcher::establishing(plan: &LaunchPlan)
   -> Establishing` is at `:927` and `Establishing` drops at `:905-924`. Guards
   already exist at `sdk/src/odbc/handles/env.rs:494-495`, `:541`, and `:816`
   (`let _establishing = plan.launch.as_ref().map(launcher::establishing);`).
   With `SidecarIdleTimeoutMs` configured, the idle loop can see
   `connected == 0`, `establishing == 0`, and an expired `idle_deadline` during
   the handshake and stop the child before the channel is registered. Create
   the guard from `plan.launch` before `connect_sidecar` and keep it alive
   through `install_probe_session`.
2. **Implementation surface.** `sdk/src/odbc/enumerate.rs` only, apart from this
   fixture/spec, the coder's unit tests, the T10 status line in
   `docs/audits/concurrency/agreed-findings.md`, and the T10 tracking item plus its
   generated views. No new dependency and no public API change is required.

Out of scope:

- No change to `launcher::idle_loop`'s `establishing` gate, `Establishing::drop`'s
  decrement/re-arm, or `launcher::establishing`'s increment; those are existing
  behavior and are regression-pinned, not modified.
- No change to `connect_sidecar`, `run_handshake`,
  `install_probe_session`, or any other enumeration stage's outcomes, error
  mapping, deadline handling, or order beyond holding the guard.
- No change to the `plan.launch` shape or launch lifecycle.
- No wire-protocol, server, mock, sample, export-list, or conformance change.
- No existing test expectation, spec, baseline, or test-data change.
- No change to `docs/archive/deferred/open.md` (no DEF entries).
- No `.claude/` writes and no `Cargo.toml`/`Cargo.lock` change.

## Target contract

Chosen contract (the finding's smallest proposed fix):

- **Guard created before `connect_sidecar`.** In `enumerate::establish`, a
  guard is obtained from `plan.launch` (for example
  `let _establishing = plan.launch.as_ref().map(launcher::establishing);`, or an
  equivalent named binding at function scope) before `env.connect_sidecar(&plan)`
  is called. While the guard is alive, `idle_loop` sees `establishing > 0` and
  defers the idle stop; the child is not terminated during the handshake even
  when `connected == 0` and `idle_deadline` has expired.
- **Guard alive through `install_probe_session`.** The guard is held in a named
  local variable at function scope (not `let _ = ...`, which drops immediately)
  and is not dropped early: it remains alive across `connect_sidecar`, the
  handshake, and `env.install_probe_session`. It drops when `establish` returns,
  on both the success path and every error path (including the
  `sidecar.shutdown()` error arms), so `Establishing::drop` decrements the count
  and re-arms the idle deadline exactly as today.
- **Call order preserved.** `establish` still calls `connect_sidecar`, then
  `run_handshake`, then `install_probe_session` in that order, with the existing
  error mapping and `sidecar.shutdown()` cleanup.
- **Idle-loop guard and drop semantics preserved.** `idle_loop` still gates the
  stop on the `establishing` count and waits on `idle_deadline`;
  `Establishing::drop` still decrements `establishing` (saturating), re-arms
  `idle_deadline` from `spec.idle_timeout` when the last establishment ends on a
  running, not-stopping entry with no connected handles, and notifies waiters.
- **Behavior-preserving.** Same probe outcome, same handshake and install
  results, and the same idle-stop timing after the guard is released; the only
  change is that the idle stop cannot run during the guarded establishment
  window.

An equivalent guard shape (different binding name, an `if let` extraction of
`plan.launch`, or a helper returning the guard held in a named local) is
acceptable as long as the guard is created before `connect_sidecar` and stays
alive through `install_probe_session`. If the coder believes the structural
test excludes a correct shape, the coder raises the spec/test defect through the
architect and the tester revises the assertion (bounded iteration per roadmap);
the behavior requirement above does not change.

## Required coder unit tests

The coder adds unit tests in the `mod tests` blocks of `sdk/src/odbc/enumerate.rs`
and/or `sdk/src/launcher.rs` (using existing test seams/doubles), covering:

- **The establishing count is held during establish.** A test that
  `enumerate::establish` holds the launcher `establishing` guard across
  `connect_sidecar`, handshake, and `install_probe_session`, and releases it on
  both success and failure. If the existing seams cannot drive `establish`
  without a real sidecar, a `launcher::tests` test that observes `establishing`
  held and the idle stop deferred during establishment, plus a regression test
  of the release path, is acceptable; state any seam limitation in the test
  comment.
- **Idle stop is deferred while establishing.** With an idle timeout configured,
  `connected == 0`, and an expired `idle_deadline`, an environment holding
  `launcher::establishing(&plan)` is not stopped by `idle_loop`; after the guard
  drops, `establishing` returns to `0`, the deadline is re-armed, and the stop
  proceeds only after the timeout. Bound every wait with a deadline; no
  unbounded sleeps or joins that can block on I/O.
- **Existing regressions stay green.** The existing `enumerate::tests`,
  `launcher::tests`, and `channel::tests` suites stay green.

The structural tests in `test-harness/tests/enumerate_establishing_guard.rs`
are the red fixture; the coder's unit tests are the behavior oracle.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib enumerate::tests -- --test-threads=1
cargo test -q -p flex-odbc --lib launcher::tests -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test enumerate_establishing_guard -- --test-threads=1
.\scripts\gate.ps1
```

All must be green after implementation. The existing unit, ABI, SDK
conformance, and golden suites in `gate.ps1` are the behavior regression oracle
and must stay green.

## Test contract

`test-harness/tests/enumerate_establishing_guard.rs` is the executable form of
this spec. It is a red structural assertion fixture: it fails on the current
tree and passes once `enumerate::establish` holds the launcher `establishing`
guard across the establishment calls. It adds no dependencies, reads
`sdk/src/odbc/enumerate.rs` and `sdk/src/launcher.rs` relative to
`CARGO_MANIFEST_DIR`'s parent, normalizes CRLF to LF, strips Rust comments and
string-literal contents, tokenizes the source, and ignores the inline
`mod tests` block. It does not reference driver internals at compile time, so it
compiles on the current tree.

| Test | Assertion |
| --- | --- |
| `establish_holds_the_launcher_establishing_guard` | The `establish` body calls the launcher `establishing` guard (path call `launcher::establishing`, method, or bare call) derived from `launch`; it creates the guard before `connect_sidecar`; the guard is bound to a named variable (`not let _ = ...`) at function scope (not an inner block) and is not dropped before `install_probe_session`. Red: `establish` never mentions `establishing` |
| `establish_calls_connect_handshake_and_install_in_order` | The `establish` body still calls `connect_sidecar`, then `run_handshake`, then `install_probe_session` in that order. Green on the current tree; a regression pin that the refactor does not reorder the establishment steps |
| `idle_loop_still_gates_stop_on_establishing` | The `idle_loop` body still compares the `establishing` count as a stop gate and still waits on `idle_deadline`. Green on the current tree; a regression pin that the idle-loop guard is not weakened |
| `establishing_drop_still_decrements_and_rearms_the_idle_deadline` | The `Establishing::drop` body still decrements `establishing` (`saturating_sub` or `-=`), re-arms `idle_deadline` from `idle_timeout`, and calls `notify_all`. Green on the current tree; a regression pin that the guard release keeps its semantics |

The test does not pin the guard variable name, whether the guard uses
`map(launcher::establishing)`, `if let`, or an equivalent helper, the order of
the non-guard statements, or error-message text (stripped with string literals
where relevant). It pins only that the guard is created from `launch` before
`connect_sidecar`, bound to a named function-scope binding, and kept alive
through `install_probe_session`, while the establishment call order and
launcher idle-stop guard/drop semantics stay intact.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to ODBC capture. Every test is a host-only
  tooling fixture (`replay: none`, `portability: host`). All run green in their
  own binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by `enumerate::tests`, `launcher::tests`, and
  the full suite in the acceptance commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `establish_holds_the_launcher_establishing_guard` | host-only tooling (`replay: none`, `portability: host`) | red: `establish` does not hold `launcher::establishing` | **green** |
| `establish_calls_connect_handshake_and_install_in_order` | host-only tooling (`replay: none`, `portability: host`) | green (regression pin) | **green** |
| `idle_loop_still_gates_stop_on_establishing` | host-only tooling (`replay: none`, `portability: host`) | green (regression pin) | **green** |
| `establishing_drop_still_decrements_and_rearms_the_idle_deadline` | host-only tooling (`replay: none`, `portability: host`) | green (regression pin) | **green** |

## Conflicts / pending

- None. The T10 fix is a single-file behavior-preserving refactor with no
  reference conflict and no capture dependency.
- The structural test pins the chosen guard shape (named function-scope binding
  derived from `launch`, created before `connect_sidecar`, alive through
  `install_probe_session`). If the coder prefers an equivalent shape the test
  does not recognize, the coder raises the spec/test defect through the
  architect and the tester revises the structural assertion while keeping the
  behavior requirement unchanged.
- The coder's unit tests prove the behavior (establishing count held during
  establish, idle stop deferred while establishing, and release re-arms the
  deadline); the structural tests alone do not execute the concurrency.
