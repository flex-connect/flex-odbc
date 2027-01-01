# Disconnect frees all statements (G3-4; Phase 0, tooling/refactor)

Plan task: `refactor-g3-4-disconnect-frees-statements`. Finding: accepted memory
finding G3-4 in `docs/audits/memory/agreed-findings.md` (`### G3-4`).

This is a **host-local tooling** fixture, not an ODBC function capture. There is
no ODBC reference URL and no Reference digest is needed: the change is
documentation, a test-only mock counter, and a conformance test, with no
wire-format change and no ODBC SQLSTATE/return-code change. There is no SQL
Server scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no
baseline JSON, no `PENDING_REPLAY` work, and no `docs/archive/deferred/open.md` change.
Nothing under `tools/sqlserver-baseline/`, `test-data/expected/`, `samples/`,
`scripts/`, or `docs/archive/deferred/open.md` changes. The tester changes this spec and
`test-harness/tests/disconnect_frees_statements.rs`. The coder implements the
proto/guide contract text, the test-only mock statement counter, and the G3-4
status update in `docs/audits/memory/agreed-findings.md`; the architect closes
`docs/tracking/items/2026-12/G3-4.md` and regenerates the tracking views.

## Scope

In scope (no wire change, no new field, no new dependency, no `.claude/` write):

1. **Contract comment in `proto/connection.proto`.** State on
   `DisconnectRequest` that a successful `disconnect` releases every statement
   under the connection (cursor, pending page, result, and attribute state),
   that the host sends no per-statement `free_stmt` on disconnect, and that the
   connection and session stay open for a later `connect` on the same
   `connection_id`. `FreeConnectRequest` states the connection object is
   released together with any remaining statement state. Comments only; no
   field, tag, or wire change.
2. **`docs/developer/sidecar-guide.md`.** Update the `disconnect` row
   (`:856`) to state that a successful reply releases every statement under the
   connection while the session stays open, and make the teardown paragraph
   (`:111-123`) explicit that the host sends no per-statement `free_stmt` when
   it disconnects, so `disconnect` (and `free_connect`) must release all
   statement state (cursor, page, result, attributes).
3. **Test-only statement counter in the mock sidecar.** Track open statements
   per connection and append one report line on a successful `disconnect` and
   on a successful `free_connect` (contract below). Test double only.
4. **Conformance fixture `test-harness/tests/disconnect_frees_statements.rs`.**
   Open and prepare three statements, disconnect, assert the counter line and
   that no `free_stmt` frame preceded the disconnect, then reconnect and
   execute; a second test guards the `free_connect` report line.

Out of scope:

- No host change. `SQLDisconnect` (`sdk/src/odbc/ffi/connection.rs:1176-1281`)
  already frees statements and descriptors locally
  (`handles::free_statements`/`free_descriptors` at `:1220-1221`) and sends one
  `disconnect` notice with no per-statement `free_stmt`; `Connection::release`
  (`sdk/src/odbc/handles/connection.rs:539-593`) sends `disconnect` then
  `free_connect`.
- No wire/proto message change; no change to `sdk/`, `samples/`, or `scripts/`.
- No change to the G3-3/G3-X1 teardown resend behavior.
- No change to `SQLDisconnect`'s `01002`/`HYT01` handling.

## Base state (re-verified at `origin/main` `556e1368`)

- `proto/connection.proto:24-27` — `DisconnectRequest { uint64 connection_id
  = 1; }` has no statement-free contract comment; `FreeConnectRequest`
  (`:29-31`) has none either.
- `docs/developer/sidecar-guide.md:856` — the `disconnect` row says only
  `Connection; the session stays open`. `:111-115` says the sidecar must
  release the server-side cursor on `free_stmt` and the server-side connection
  and its statements on `disconnect`/`free_connect`; `:102-106` and `:855-857`
  do not state that the host sends no per-statement `free_stmt` on disconnect.
- `sdk/src/odbc/ffi/connection.rs:1212-1222` — `SQLDisconnect`'s teardown
  clears caches and calls `handles::free_statements` / `handles::free_descriptors`
  locally; `:1233-1244` sends one `disconnect` notice and succeeds.
- `sdk/src/odbc/handles/connection.rs:539-593` — `Connection::release` sends
  `disconnect` when still connected (`:552-573`) and then `free_connect`
  (`:575-593`).
- `test-harness/src/bin/mock_sidecar/handlers/dispatch.rs:663-673` — a
  successful `disconnect` clears prepared, direct-executed, batch-result,
  catalog-cursor, static-snapshot, active-statement, and statement-attribute
  state for the connection. `:694-724` — `free_connect` removes the connection
  and clears the same state before replying. Neither handler reports a
  statement count.
- `test-harness/src/bin/mock_sidecar/mod.rs:1914-1966` — `Session` has no
  statement counter. `:1893-1897` — `report_line` appends one atomic line to
  `MOCK_SIDECAR_REPORT` under `REPORT_LOCK`.
- `sdk/src/odbc/handles/registry.rs:519-560` — `handles::free` returns
  `SQL_ERROR`/`HY010` for a parent with live children, so `SQLFreeHandle(DBC)`
  with live statement handles sends nothing (also `sidecar-guide.md:104-106`).

## Target contract

### Proto comment obligation

`DisconnectRequest` carries a contract comment: a successful `disconnect`
releases every statement under the connection (its cursor, pending page,
result, and attribute state), because the host sends no per-statement
`free_stmt` when it disconnects; the connection and session stay open for a
later `connect` on the same `connection_id`. `FreeConnectRequest` carries a
contract comment that a successful `free_connect` releases the connection
object and any remaining statement state under it. No fields added or changed.

### `docs/developer/sidecar-guide.md`

- `disconnect` row (`:856`): the connection's statements are released; the
  session stays open.
- Teardown paragraph (`:111-123`): the host sends no per-statement `free_stmt`
  on disconnect, so a successful `disconnect` must release every statement
  under the connection (cursor, page, result, attribute state) while the
  connection and session stay open for a later `connect` on the same
  `connection_id`; `free_connect` releases the connection object and any
  remaining statements.

### Mock test-only statement counter

Per-profile contract for the mock sidecar (test double only; no wire change):

- `Session` keeps, per connection id, a tracker: a set of distinct statement
  ids seen since the connection's most recent successful `connect` (`opened`)
  and the set of those still open (`open`). `alloc_connect` initialises an
  empty tracker for the new connection id; a successful `connect` resets the
  tracker for that connection id.
- A successful statement-scoped request for an open connection that carries
  `(connection_id, statement_id)` records the id in `opened` and `open`:
  `prepare`, `execute`, `exec_direct`, `fetch`, `describe_param`, catalog
  requests, `more_results`, `set_pos`, and statement-scope
  `set_attribute`/`get_attribute`; `free_cursor` leaves `open` unchanged
  (the statement stays allocated). `free_stmt` removes the statement id from
  `open` and leaves `opened` unchanged.
- On a **successful** `disconnect` (the existing non-incomplete-transaction
  branch at `dispatch.rs:662-681`), after clearing the connection's statement
  state, clear `open` (leaving `opened`) and append exactly one report line
  through `report_line`:
  `statements <connection_id> opened=<N> open=<M>`
  where `N = opened.len()` and `M = open.len()` after the clearing (0 for a
  conforming sidecar).
- On a **successful** `free_connect` (the success branch at
  `dispatch.rs:723`), clear `open`, append the same
  `statements <connection_id> opened=<N> open=<M>` line with `N = opened.len()`
  and `M = 0`, then drop the connection's tracker with the connection record.
- A failed `disconnect` or `free_connect` reply (`08003` disconnected, the
  incomplete-transaction `25000`, `disconnect-fail`, `free-connect-fail`)
  appends no `statements` line.
- The `statements` line is appended after the dispatch's `request <name>` line
  and uses `report_line` so concurrent lines stay whole.

## Test contract

`test-harness/tests/disconnect_frees_statements.rs` is the executable form of
this spec. Each test builds its own `SidecarConfig::new(mock)` (mock =
`env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")`), uses the default mock mode,
drives the FFI directly (`alloc_env`, `alloc_connect`, `driver_connect`,
`alloc_handle`, `prepare`/`exec_direct`, `disconnect`, `free_handle`,
`diagnostics`, `expect_success`, `config.reported()`), reads the report after
each synchronous FFI return, uses no sleep, and frees every handle. The report
parsers accept only well-formed lines: `prepare <conn> <stmt> <query>` and
`statements <conn> opened=<N> open=<M>`.

| Test | Assertion | Fixture commit (red) |
| --- | --- | --- |
| `disconnect_frees_all_statements_on_the_sidecar` | default mode; connect, alloc 3 STMT handles, prepare each; report has three `prepare` lines on one connection id with three distinct statement ids and no `statements` line yet; `SQLDisconnect` returns success; no `request free_stmt` line precedes `request disconnect`; exactly one `statements <conn> opened=3 open=0` line; each statement handle is `SQL_INVALID_HANDLE`; reconnect on the same DBC succeeds and executes `select 1` | **red**: mock emits no `statements` line |
| `free_connect_reports_the_same_statement_counts` | default mode; connect, alloc 3 STMT handles, prepare each; free the three handles (the host rejects `SQLFreeHandle(DBC)` with live statement handles as `HY010`); free the connected DBC (release sends `disconnect` then `free_connect`); DBC token invalid; report has `statements <conn> opened=3 open=0` twice, one after `request disconnect` and one after `request free_connect` | **red**: mock emits no `statements` line |

The fixture commit is **RED** until the coder implements the mock counter: the
test compiles and fails on the missing report line (the `statements` record
list is empty). The coder's counter implementation makes both tests green.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification for every test in this spec: host-only tooling
  (`replay: none`, `portability: host`). No SQL Server capture, no baseline
  JSON, no `docs/archive/deferred/open.md` deviation entry.
- Behavior regression is frozen by the existing `test-harness/tests/`
  connection/statement suites (`connection_release.rs`, `statement_free.rs`,
  `teardown_orphan_resend.rs`, `stmt_state_conformance.rs`) and the full suite
  in the acceptance commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `disconnect_frees_all_statements_on_the_sidecar` | host-only tooling (`replay: none`, `portability: host`) | red: no `statements` report line | **green** |
| `free_connect_reports_the_same_statement_counts` | host-only tooling (`replay: none`, `portability: host`) | red: no `statements` report line | **green** |

## Acceptance commands

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc-test-harness --test disconnect_frees_statements -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
.\scripts\gate.ps1
```

The single-test command is expected RED at the fixture commit (the missing
`statements` line); it is green after the coder adds the mock counter. The full
harness suite and `gate.ps1` must be green after implementation.

## Conflicts / pending

- **Fixture commit is RED by design.** Both tests compile and fail on the
  missing `statements` report line until the coder implements the mock counter
  in `test-harness/src/bin/mock_sidecar/`.
- **`free_connect` guard frees statement handles first.** The host rejects
  `SQLFreeHandle(DBC)` while statement handles are live (`HY010`), so the
  `free_connect` guard cannot leave host statement handles open at release. It
  frees the three handles first (`free_stmt` closes them in the mock) and then
  releases the connected DBC; the counter still reports `opened=3` (distinct
  statement ids since connect) and `open=0` on both the `disconnect` and
  `free_connect` frames. The obligation that `free_connect` releases any
  remaining statement state is carried by the proto/guide contract and the
  mock's existing clears; the reached-though-ABI statement population is
  already empty.
- No ODBC reference conflict, no capture dependency, no baseline change, and no
  pending replay entry. No `docs/archive/deferred/open.md` change.
- The coder updates only the G3-4 status rows/sections in
  `docs/audits/memory/agreed-findings.md`; the architect closes
  `docs/tracking/items/2026-12/G3-4.md` and regenerates `docs/tracking/items.csv`.
