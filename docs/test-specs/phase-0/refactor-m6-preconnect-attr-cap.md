# Pre-connect attribute retention cap (Phase 0, tooling)

Plan task: `refactor-m6-preconnect-attr-cap`. Finding: accepted memory finding
M6 (low) in `docs/audits/memory/agreed-findings.md` (section "### M6").

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-preserving
refactor with no ODBC behavior, SQLSTATE, or wire-protocol change. There is no
SQL Server scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no
baseline JSON, no `PENDING_REPLAY` work, and no `docs/archive/deferred/open.md` change.
Nothing under `tools/sqlserver-baseline/`, `test-data/expected/`, `proto/`,
`samples/`, `scripts/`, or `docs/archive/deferred/open.md` changes from the tester. The
tester changes only this spec and
`test-harness/tests/preconnect_attr_cap.rs`; the coder implements the dedup in
`sdk/src/odbc/handles/connection.rs`, adds unit tests there and in
`sdk/src/odbc/connect.rs`, and updates the M6 status in
`docs/audits/memory/agreed-findings.md` only.

## Scope

In scope (behavior-preserving refactor; no wire, server, or ODBC behavior
change):

1. **Dedup by attribute in `record_pre_connect_attribute`.** The record holds
   at most one entry per attribute id. A repeated pre-connect set for an
   attribute that is already recorded replaces that entry's value in place
   (latest value wins) and keeps the entry's original position. A first-time
   attribute appends. Distinct attributes keep their relative (first-set)
   order. `clear_pre_connect_attributes` and `pre_connect_attributes` keep
   their existing signatures and behavior.
2. **Behavior-preserving replay.** `replay_pre_connect_attributes` still
   iterates the recorded entries in order and sends one frame per entry; the
   effective replayed attributes are the same (latest value per attribute).
   The record is **not** cleared on connect, disconnect, or reconnect: a later
   reconnect to another session replays the same retained attributes. The
   existing `connect_reconnect_to_the_default_key_rebinds_and_replays`
   (`sdk/src/odbc/connect.rs:3590`) requires this.
3. **Implementation surface.** `sdk/src/odbc/handles/connection.rs`
   (`record_pre_connect_attribute`; whole file may carry the change and unit
   tests), `sdk/src/odbc/connect.rs` (unit tests only; no runtime behavior
   change), and the M6 status in `docs/audits/memory/agreed-findings.md`: the
   `**Status:** open.` line in the M6 section and the
   `| M6 | Connection.pre_connect_attributes grows per set and survives connect | open |`
   row in the "Ours-only findings (missed by Grok)" table, following the M9
   status-update pattern (`fixed` plus the task reference, code location, unit
   tests, and fixture). No public API change is required.

Out of scope:

- No change to connect, reconnect, disconnect, bind, replay, or release
  behavior; the record still survives connect and is cleared only by
  `Connection::release` (`sdk/src/odbc/handles/connection.rs:494`).
- No cap on the number of *distinct* attributes and no text-value cap (a text
  value still bounds at `MAX_STRING_BYTES` as today).
- No change to the forwarded `SQLSetConnectAttr` policy, the recorded value
  type, wire messages, mock, samples, baseline, capture, or conformance data.
- No new dependency; no change to `Cargo.toml`/`Cargo.lock`.
- No change to `docs/archive/deferred/open.md` (no DEF entries).
- No `.claude/` writes.

## Base state (re-verified at `origin/main` `7d2dc991`)

- `sdk/src/odbc/handles/connection.rs:58` —
  `pre_connect_attributes: Mutex<Vec<(SQLINTEGER, set_attribute_request::Value)>>`.
  Initialized empty at `:228`.
- `sdk/src/odbc/handles/connection.rs:254-262` —
  `record_pre_connect_attribute` locks and `push`es without dedup or cap.
- `sdk/src/odbc/handles/connection.rs:265-269` —
  `pre_connect_attributes` returns a clone of the record.
- `sdk/src/odbc/handles/connection.rs:272-274` —
  `clear_pre_connect_attributes` clears the record.
- `sdk/src/odbc/handles/connection.rs:494` — `Connection::release` clears the
  record (the only clear).
- `sdk/src/odbc/ffi/connection.rs:1767-1769` — every successful forwarded
  `SQLSetConnectAttr` while `!dbc.is_connected()` calls
  `record_pre_connect_attribute`.
- `sdk/src/odbc/connect.rs:1066` — `bind_connection` calls
  `replay_pre_connect_attributes`; `:1112-1118` iterates
  `dbc.pre_connect_attributes()` (a clone) in order and sends one
  `set_attribute` frame per entry; it does not clear the record.
- Existing in-crate tests: `connect_replays_pre_connect_forwarded_attributes_in_order`
  (`connect.rs:3474`, distinct attributes `SQL_ATTR_ACCESS_MODE` and 102),
  `connect_reconnect_to_the_default_key_rebinds_and_replays` (`connect.rs:3590`),
  `connect_records_only_pre_connect_forwarded_sets_and_clears_on_dbc_free`
  (`connect.rs:3734`), `connect_post_connect_sets_are_not_recorded`
  (`connect.rs:3773`), and `connect_pre_connect_forwarded_set_on_host_only_default_session_fails_and_is_not_replayed`
  (`connect.rs:3799`). None sets the same attribute twice before connect.

The finding's cited line numbers (`connection.rs:72`, `:165-173`, `:398`;
`connect.rs:1064`, `:1110-1116`, `:3738-3774`) are from an older snapshot; the
evidence above is the base state at `7d2dc991`.

## Target contract

- `record_pre_connect_attribute(attribute, value)` keeps exactly one entry per
  `attribute` id in the record:
  - first set of an attribute appends `(attribute, value)`;
  - a later set of an already recorded attribute replaces that entry's value
    with the new `value` in place, keeping its original position;
  - setting other attributes in between does not change the relative order of
    distinct attributes (first-set order).
- `pre_connect_attributes()` returns the deduplicated entries in that order
  (clone semantics unchanged).
- `clear_pre_connect_attributes()` still empties the record.
- Replay sends one `set_attribute` request per recorded entry, in record order,
  with the latest recorded value per attribute; a repeated pre-connect set of
  one attribute produces one replayed `set_attribute` frame, not one per set.
- Reconnecting (after `SQLDisconnect`) to another driver key replays the same
  retained record; a successful connect does not clear it.
- Post-connect sets are still not recorded; a rejected pre-connect set is
  still not recorded; `SQLFreeHandle(SQL_HANDLE_DBC)` still clears the record.
- All existing connect, replay, attribute, and conformance behavior and tests
  stay green.

## Required coder unit tests

The coder writes unit tests covering:

- **In `sdk/src/odbc/handles/connection.rs` `mod tests`:**
  - **Dedup and latest value.** Recording the same attribute twice with
    different values leaves one entry and yields the latest value from
    `pre_connect_attributes()`.
  - **Relative order.** Recording distinct attributes (and re-recording one of
    them) keeps one entry per attribute in first-set order, with the re-set
    entry updated in place rather than duplicated at the end.
  - **Clear.** `clear_pre_connect_attributes()` empties a deduplicated record.
- **In `sdk/src/odbc/connect.rs` `mod tests`:**
  - **Replay once with the latest value.** With two pre-connect sets of
    `SQL_ATTR_ACCESS_MODE` (for example `1` then `0`), connecting to
    `DRIVER=flex-odbc-alt;` sends exactly one replayed `set_attribute` frame
    between `alloc_connect` and `connect`, carrying the latest value.
  - **Distinct attributes replay in first-set order.** Distinct attributes
    (existing `connect_replays_pre_connect_forwarded_attributes_in_order` stays
    green; extend or add a case that re-sets one attribute and still expects
    one frame per distinct attribute in order).
  - **Reconnect replay preserved.** A repeated pre-connect set replays once on
    the alt bind and the retained record replays again after disconnect on the
    reconnect to `DRIVER=flex-odbc;`; keep
    `connect_reconnect_to_the_default_key_rebinds_and_replays` green unchanged.
  - Existing tests
    `connect_records_only_pre_connect_forwarded_sets_and_clears_on_dbc_free`,
    `connect_post_connect_sets_are_not_recorded`, and
    `connect_pre_connect_forwarded_set_on_host_only_default_session_fails_and_is_not_replayed`
    stay green.

The behavioral fixture in `test-harness/tests/preconnect_attr_cap.rs` is the
red fixture; the coder's unit tests are the in-crate behavior oracle.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib connect::tests -- --test-threads=1
cargo test -q -p flex-odbc --lib handles::connection::tests -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test preconnect_attr_cap -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/preconnect_attr_cap.rs` is the executable form of this
spec. It builds a temporary driver configuration with
`DriverConfigFixture::with_sidecar(mock)` (`mock =
env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")`), installs the fixture
certificate through `flex_odbc::ipc::trust_roots::TrustRootsGuard::install`,
adds a second driver key `flex-odbc-alt` copying `ProtocolType`,
`TransportEndpoint`, `TransportTlsServerName`, and `TransportTokenFile` from the
default key, and sets `MOCK_SIDECAR_REPORT` to a temp report path under the
fixture directory (removing `MOCK_SIDECAR_MODE`, `MOCK_SIDECAR_SQLSTATE`, and
`MOCK_SIDECAR_MESSAGE`) through an `EnvGuard`. It drives the FFI directly
(`SQLAllocHandle`, `SQLSetConnectAttr`, `SQLDriverConnect`,
`SQLGetConnectAttr`, `SQLDisconnect`, `SQLFreeHandle`), connects to
`DRIVER=flex-odbc-alt;` to force a bind to the alt session and replay, reads
the mock report (one `request <name>` line per frame), and counts
`request set_attribute` lines between the last `request alloc_connect` and the
next `request connect`. It adds no dependency and pins no internal helper
name, cap, or storage detail.

| Test | Assertion |
| --- | --- |
| `pre_connect_duplicate_attribute_replays_once_with_latest_value` | Set `SQL_ATTR_ACCESS_MODE` to `SQL_MODE_READ_ONLY` then `SQL_MODE_READ_WRITE` pre-connect, connect to `DRIVER=flex-odbc-alt;`: exactly 1 replayed `set_attribute` frame between the last `alloc_connect` and the next `connect`, and `SQLGetConnectAttr(SQL_ATTR_ACCESS_MODE)` returns `SQL_MODE_READ_WRITE` (red: current tree replays 2 frames) |
| `distinct_pre_connect_attributes_all_replay_once` | Set `SQL_ATTR_ACCESS_MODE=SQL_MODE_READ_ONLY` and `SQL_ATTR_LOGIN_TIMEOUT=30` pre-connect, connect to `DRIVER=flex-odbc-alt;`: 2 replayed `set_attribute` frames, and both values read back (green guard) |
| `reconnect_to_default_key_replays_retained_pre_connect_attribute` | Set `SQL_ATTR_ACCESS_MODE=SQL_MODE_READ_ONLY` pre-connect, connect to `DRIVER=flex-odbc-alt;` (1 replayed frame), `SQLDisconnect`, connect to `DRIVER=flex-odbc;`: 1 replayed `set_attribute` frame between the last `alloc_connect` and the next `connect` on the default session, and the value reads back (green guard; fails if the record is cleared after replay) |

The fixture is deterministic and fast, performs no SQL, no capture, and no
sleep; each test owns its driver configuration lock and cleans up its handles
and environment guard.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by `connect::tests`,
  `handles::connection::tests`, and the full suite in the acceptance commands,
  which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `pre_connect_duplicate_attribute_replays_once_with_latest_value` | host-only tooling | red: repeated pre-connect attribute replays 2 frames | **green** |
| `distinct_pre_connect_attributes_all_replay_once` | host-only tooling | green; guards distinct-attribute replay | **green** |
| `reconnect_to_default_key_replays_retained_pre_connect_attribute` | host-only tooling | green; guards reconnect replay retention | **green** |

## Conflicts / pending

- **Clearing the record after replay is rejected.** The finding's first
  suggestion ("clear the record after a successful replay") conflicts with the
  existing connect unit test
  `connect_reconnect_to_the_default_key_rebinds_and_replays`
  (`sdk/src/odbc/connect.rs:3590`), which sets a pre-connect attribute once,
  connects to `flex-odbc-alt`, disconnects, reconnects to the default key, and
  asserts the attribute is replayed again on the default session. Clearing
  after replay would break that test and the task's "same replayed attributes
  and connect behavior" constraint. Dedup by attribute in
  `record_pre_connect_attribute` satisfies the finding's retention-growth
  concern for repeated sets while preserving reconnect replay; the record
  still survives connect and is still cleared only by
  `Connection::release`.
- No reference conflict, no capture dependency, and no pending replay entry.
- No delivery tracking item change; M6 is a memory finding, not a DEF entry.
