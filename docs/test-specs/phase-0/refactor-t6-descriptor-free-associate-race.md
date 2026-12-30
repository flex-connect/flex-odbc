# Descriptor free vs statement association race (Phase 0, host/tooling)

Plan task: `fix/concurrency-t6-descriptor-free-associate-race`. Finding:
accepted concurrency finding T6 (low) in `docs/concurrency/agreed-findings.md`
(`:249`, "Descriptor free vs `SQLSetStmtAttr(APP_ROW_DESC/APP_PARAM_DESC)`
associate race").

This is a **host-local concurrency** fixture, not an ODBC function capture.
There is no ODBC reference URL and no Reference digest is needed: this is a
host-internal concurrency fix with no wire, sidecar, or ODBC behavior change.
There is no SQL Server scenario, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` change, no baseline JSON, no `PENDING_REPLAY` work, and no
`docs/deferred/open.md` change. Nothing under `tools/sqlserver-baseline/`,
`test-data/expected/`, `proto/`, `samples/`, `scripts/`, or
`docs/deferred/open.md` changes. The tester changes only this spec and the red
unit tests: the `mod tests` block of `sdk/src/odbc/handles/statement.rs` and a
new `mod tests` block in `sdk/src/odbc/ffi/statement/attributes.rs`. The coder
implements the fix in `sdk/src/odbc/handles/registry.rs`,
`sdk/src/odbc/handles/statement.rs`, and
`sdk/src/odbc/ffi/statement/attributes.rs`, updates the T6 status in
`docs/concurrency/agreed-findings.md` and
`docs/tracking/items/2026-12/T6.md`, and keeps these tests green.

## Scope

In scope (behavior-preserving concurrency fix; no wire, server, or ODBC
behavior change):

1. **Close the descriptor free/association race.** At the branch base,
   `free_desc` (`sdk/src/odbc/handles/registry.rs:636`) snapshots
   `dbc.statements()`, calls `stmt.dissociate_descriptor` for each, removes the
   descriptor from `dbc.descriptors()`, then removes the token from the
   registry. A concurrent `SQLSetStmtAttr(STMT,
   SQL_ATTR_APP_ROW_DESC/SQL_ATTR_APP_PARAM_DESC, desc)` resolves the
   descriptor (`DescCtx::resolve`), checks kind/parent, and calls
   `associate_app_descriptor` (`sdk/src/odbc/handles/statement.rs:1382`) after
   the dissociate loop but before the registry removal. The statement ends up
   associated with a descriptor whose handle is freed.
2. **Implementation surface.** `sdk/src/odbc/handles/registry.rs`,
   `sdk/src/odbc/handles/statement.rs`, and
   `sdk/src/odbc/ffi/statement/attributes.rs`, apart from this fixture/spec and
   the T6 status lines. No new dependency and no public API change is required.

Out of scope:

- No wire/proto, sidecar, mock, sample, export, or ABI change.
- No change to descriptor allocation, `SQLDisconnect` teardown, registry parent
  rules, or `SQLFreeHandle` return codes for other handle types.
- No existing test expectation, spec, baseline, or test-data change.
- No change to `docs/deferred/open.md` (no DEF entries).
- No `.claude/` writes and no `Cargo.toml`/`Cargo.lock` change.

## Target contract

Agreed fix contract (the coder implements this; the tests define it):

1. **Association re-checks liveness under the association lock.**
   `Statement::associate_app_descriptor` takes the statement's association slot
   lock (`app_row_desc`/`app_param_desc`), re-checks
   `handles::is_live(handle.get())` under that lock, and stores only when the
   descriptor token is still live. It may return `bool` to report rejection;
   the tests ignore the return value and observe the association slot.
2. **Free removes the token before dissociating.** `free_desc` removes the
   descriptor token from the registry BEFORE dissociating statements. An
   association that checked liveness before removal is cleared by the later
   dissociate; one that checks after removal is rejected.
3. **Rejected association is HY024.** `set_app_descriptor` maps a rejected
   association to `SQL_ERROR`/`HY024` (same as an unresolvable descriptor
   handle) and leaves the implicit descriptor.

The coder may add a per-connection descriptor lock or another mechanism if
needed, but the observable contract above stays the same.

## Required coder unit tests

The coder keeps the tester's three tests and may add focused unit tests of the
chosen mechanism covering:

- **Association after descriptor free is rejected.** Allocate env/dbc/stmt/desc
  via `handles::alloc_*`, take the descriptor `Arc` via `handles::get_desc`,
  free the descriptor via `handles::free(SQL_HANDLE_DESC, ...)`, call
  `associate_app_descriptor` for `SQL_ATTR_APP_ROW_DESC` and
  `SQL_ATTR_APP_PARAM_DESC`, and assert the statement keeps its implicit
  descriptor token for both attributes.
- **Free ordering.** Hold the statement's `app_row_desc` lock, spawn a thread
  calling `handles::free(SQL_HANDLE_DESC, ...)`, poll
  `!handles::is_live(desc_id.get())` with a bounded 2-second timeout while the
  lock is held, then drop the lock and join. Assert the token became non-live
  while the lock was held, free returned `SQL_SUCCESS`, and the association is
  cleared to the implicit descriptor.
- **Regression pin.** `set_app_descriptor` (the FFI `SQLSetStmtAttr` body) with
  a freed descriptor handle returns `SQL_ERROR`/`HY024` and leaves the implicit
  descriptor; a live descriptor associates and freeing it reverts the
  statement to the implicit descriptor.

Every wait is bounded (2-second poll with a 5 ms interval); the guard is always
dropped and the thread joined before asserting so a red run does not leak a
blocked thread.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib handles::statement::tests -- --test-threads=1
cargo test -q -p flex-odbc --lib ffi::statement::attributes::tests -- --test-threads=1
.\scripts\gate.ps1
```

All must be green after implementation. The existing unit, ABI, SDK
conformance, and golden suites in `gate.ps1` are the behavior regression oracle
and must stay green. On the branch base, the two new race tests are red and the
regression pin is green (see the replay plan).

## Test contract

The race tests live in the `mod tests` block of
`sdk/src/odbc/handles/statement.rs` (the association lock is a private field).
The regression pin lives in a new `mod tests` block in
`sdk/src/odbc/ffi/statement/attributes.rs` and calls `set_app_descriptor`
directly with a connected handle allocated through `handles::alloc_*`. All
three tests use `handles::alloc_env`/`alloc_dbc`/`alloc_stmt`/`alloc_desc`,
`handles::free`, `handles::get_desc`, `handles::get_stmt`, `handles::get_dbc`,
and `handles::is_live` (`pub(crate)`), and clean up every handle before their
final assertions. No test touches the wire or a sidecar.

| Test | Assertion | Current tree | After fix |
| --- | --- | --- | --- |
| `associating_a_freed_descriptor_is_rejected` | After `SQL_HANDLE_DESC` free, `associate_app_descriptor` for both app descriptor attributes does not store the freed token; `descriptor_handle` equals `implicit_descriptor_handle` | **red**: the freed token is stored and `descriptor_handle` reports it | **green** |
| `descriptor_free_removes_the_token_before_dissociating_statements` | While the statement's `app_row_desc` lock is held, `SQL_HANDLE_DESC` free removes the token from the registry within 2 s; free returns `SQL_SUCCESS`; the association is cleared | **red**: the token stays live until the dissociate step acquires the lock, so the poll times out | **green** |
| `set_app_descriptor_with_a_freed_handle_is_hy024_and_keeps_the_implicit_descriptor` | Live descriptor associates; freeing it reverts to implicit; `set_app_descriptor` with the freed handle returns `SQL_ERROR`/`HY024` and leaves the implicit descriptor | green (regression pin) | **green** |

The tests do not pin the return type of `associate_app_descriptor`, the lock
type used by the fix, or where in `free_desc` the token removal is placed
relative to the `dbc.descriptors()` removal; they pin only the observable
contract above.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to ODBC capture. Every test is a host-only
  tooling fixture (`replay: none`, `portability: host`). All run green after
  implementation. No SQL Server capture, no baseline JSON, no deviation entry
  in `docs/deferred/open.md`.
- Behavior regression is frozen by `handles::registry::tests`,
  `handles::statement::tests`, `ffi::statement::attributes::tests`, and the
  full suite in the acceptance commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `associating_a_freed_descriptor_is_rejected` | host-only tooling (`replay: none`, `portability: host`) | red: the freed descriptor token is stored | **green** |
| `descriptor_free_removes_the_token_before_dissociating_statements` | host-only tooling (`replay: none`, `portability: host`) | red: the token stays live while the association lock is held | **green** |
| `set_app_descriptor_with_a_freed_handle_is_hy024_and_keeps_the_implicit_descriptor` | host-only tooling (`replay: none`, `portability: host`) | green (regression pin) | **green** |

## Conflicts / pending

- None. The T6 fix is a host concurrency fix with no reference conflict and no
  capture dependency.
- **Assertion correction.** The task text proposed asserting
  `stmt.descriptor_handle(attr).is_none()`. `Statement::descriptor_handle`
  returns the associated token or else the statement's implicit descriptor
  token (`sdk/src/odbc/handles/statement.rs:1341-1348`), and `handles::alloc_stmt`
  assigns non-zero implicit tokens, so `is_none()` holds neither before nor
  after the fix. The test instead asserts `descriptor_handle(attr)` is not the
  freed token and equals `implicit_descriptor_handle(attr)`, which is red on
  current code and green after the contract's rejection behavior.
- If the coder chooses a different mechanism than the agreed contract, the
  tests still pass as long as the observable outcome matches; if the coder
  believes a different observable outcome is required, raise the spec/test
  defect through the architect (bounded iteration per roadmap).
