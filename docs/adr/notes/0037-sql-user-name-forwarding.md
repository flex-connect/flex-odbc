# ADR 0037 notes — Forward SQL_USER_NAME through a capability-gated get_info request

Companion notes for [ADR 0037](../0037-sql-user-name-forwarding.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## 3. Effect on the mock, the server crate, the samples, tests, and docs

- **Mock sidecar** (`test-harness/src/bin/mock_sidecar/`):
  - Hello (`mod.rs:3819`) sets `supports_user_name` from a helper in
    `handlers/info.rs` next to `txn_capable_advertised`: advertised by default,
    withheld by `MOCK_SIDECAR_WITHHOLD_USER_NAME=1` so the fallback path stays
    testable.
  - The `get_info` dispatch (`mod.rs:4227`) answers a connected InfoType 47
    with a text reply carrying the fixture value. The per-InfoType fixture
    switches, checked before the value/default arm and taking precedence over
    the global `get-info-fail`/`get-info-malformed` modes for InfoType 47, are:
    - `MOCK_SIDECAR_USER_NAME=<text>` — the text answered; default
      `"mock_user"`. The switch reads `std::env::var` directly (not the
      empty-filtering `env_var` helper) so `MOCK_SIDECAR_USER_NAME=` expresses
      an empty-string reply;
    - `MOCK_SIDECAR_USER_NAME_FAIL_SQLSTATE=<state>` (with optional
      `MOCK_SIDECAR_USER_NAME_FAIL_MESSAGE`) — a failure reply with that
      SQLSTATE; tests assert the exact SQLSTATE the mock returns;
    - `MOCK_SIDECAR_USER_NAME_MALFORMED=<number|missing>` — a success reply
      with a numeric value or no value, each of which the host must reject as
      `HY000`.
    A `handlers/info.rs` helper builds the text reply beside `info_text`,
    `info_failure`, and `info_malformed`.
  - `request_name` already maps `GetInfo(_)` to `"get_info"`; tests assert the
    report line's presence on the advertised path and its absence on the
    withheld path.
  - The five switches (`MOCK_SIDECAR_WITHHOLD_USER_NAME`,
    `MOCK_SIDECAR_USER_NAME`, `MOCK_SIDECAR_USER_NAME_FAIL_SQLSTATE`,
    `MOCK_SIDECAR_USER_NAME_FAIL_MESSAGE`, `MOCK_SIDECAR_USER_NAME_MALFORMED`)
    join the `EnvGuard` cleanup list at `test-harness/src/lib.rs:414-462` that
    removes every `MOCK_SIDECAR_*` variable before spawning a sidecar.
- **Server crate.** `get_info` is already governed and `authorization.rs`
  already extracts `connection_id`; there is no classification, authorization,
  generated-operation, or `ServerConfig` change. The exhaustive
  `HelloResponse` literal in `crates/flex-odbc-server/src/tests.rs:169` gains
  `supports_user_name: false`; the capability-copy test lives in
  `sdk/src/sidecar.rs`.
- **Samples.** The Rust sample adds `supports_user_name: false` to its
  `HelloResponse` literal (`samples/rust-sample/src/view/response_factory.rs`);
  its CSV backend keeps returning `HYC00` for 47 (unreachable while the bit is
  false). The C# and Java samples regenerate the proto bindings; the new field
  defaults to false and their `GetInfo` handlers are unchanged. A sample
  advertises the bit and answers 47 only when its backend has a database user
  to report.
- **Tests.**
  - Host unit tests (`sdk/src/odbc/info.rs`):
    `sqlgetinfo_name_parses_to_info_type` changes the invariant to the
    host-owned set plus `SQL_TXN_CAPABLE` and `SQL_USER_NAME` (73 distinct ids,
    78 spellings on the current tree; the test asserts the tree's actual
    counts); new tests cover the `SqlGetInfo.SQL_USER_NAME` parse (literal text
    accepted, empty absent), override precedence over the sidecar value and the
    fallback, availability unchanged, fallback without the bit (empty string,
    no request), advertised + text reply, advertised + empty-string reply
    (cached, no second request), number/missing → `Malformed`, failure mapping,
    the cache (hit, miss, clear on disconnect and on reopen), and that a hello
    advertisement entry for 47 is ignored.
  - SDK conformance (`test-harness/tests/connection_get_info.rs`): the default
    mock returns `"mock_user"` and sends `get_info` (report line present); the
    withheld bit (`MOCK_SIDECAR_WITHHOLD_USER_NAME=1`) on a connected DBC
    returns the empty string with no request; `MOCK_SIDECAR_USER_NAME=alice`
    returns `"alice"`; `MOCK_SIDECAR_USER_NAME=` (empty) returns the empty
    string and caches it (no second request); `SqlGetInfo.SQL_USER_NAME=bob`
    beats the mock's value; the override on an unconnected DBC is `08003`;
    malformed (`number`, `missing`) is `HY000`; the failure switch maps its
    configured SQLSTATE; `08003` before connect, after disconnect, and on a
    host-only environment; `SQLGetInfoW` returns the UTF-16LE text; a cached
    second call sends no second request; disconnect/reconnect clears the cache
    (a new request is sent after reconnect).
  - ABI (`sdk/abi-tests/tests/connect.rs`): override precedence and `08003`
    availability for `SQL_USER_NAME`, alongside the existing override tests.
  - Proto (`crates/flex-odbc-proto/tests/wire.rs`): pin
    `HelloResponse.supports_user_name` field 24 (tag `(24 << 3) | 0 = 192`,
    varint `0xC0 0x01`; encoded `[0xC0, 0x01, 0x01]`), absent decodes false,
    the default reply adds no bytes; this ADR does not claim field 23 (ADR
    0036 claims it as `HelloResponse.supports_transactions`), and field 24 was
    the next free field when this ADR landed; the
    schema compatibility guard (`PROTO_COMPAT_BASE=main; cargo test -q -p
    flex-odbc-proto --test schema_compat`) must pass.
  - Exhaustive `HelloResponse` literals gain `supports_user_name`:
    `sdk/src/ipc/grpc.rs`, `sdk/src/odbc/connect.rs`,
    `sdk/src/odbc/ffi/cancel.rs`, `sdk/src/odbc/ffi/env.rs`,
    `crates/flex-odbc-server/src/tests.rs`,
    `test-harness/src/bin/mock_sidecar/mod.rs`,
    `test-harness/src/grpc_conformance.rs`, `tools/perf/src/mock/server.rs`,
    `samples/rust-sample/src/view/response_factory.rs`. The
    `SidecarCapabilities` literals use `..Default::default()` and need no
    edit; the struct and `From<&HelloResponse>` (`sdk/src/sidecar.rs`) add the
    field. The host hello (`sdk/src/sidecar.rs`) is unchanged.
  - `sdk/src/sidecar.rs` tests: the handshake copies the bit into
    `SidecarCapabilities`; a hello with the bit absent leaves it false.
  - Baseline (`tools/sqlserver-baseline/Scenarios/InfoScenarios.cs`): no
    `SQL_USER_NAME` scenario is added by this change. The value is
    connection-scoped and the SQL Server capture would record the capture
    login, not a portable expectation; the host unit and SDK conformance tests
    pin both paths. A return-only scenario source can be added later with an
    operator re-capture if parity with `get_info_txn_capable` is wanted.
- **Docs.** `docs/developer/sidecar-guide.md` §5 (capability table row for
  `supports_user_name`, advertised only when InfoType 47 is answered
  truthfully) and §6 (`get_info` row notes InfoType 47 when advertised);
  `docs/developer/conformance-matrix.md` (SQLGetInfo and SQLGetInfoW rows:
  forwarded `SQL_USER_NAME` when advertised, the override, and the fallback);
  `docs/test-specs/phase-4/sql-get-info.md` (the contract note added by this
  ADR task, marked "effective with Slice 1 (ADR 0037)"); `docs/tracking/items/`
  and `docs/tracking/items/2026-12/` (the fallback deviation entry). The
  wire-protocol and ODBC-behavior rule updates are delivered as an
  operator-applied draft under `docs/archive/agent-changes/` if the implementation lane
  cannot write `.claude/`. No `test-data/expected` edit.

## 4. Staged implementation slices

- **Slice 0 — docs only.** ADR 0037, its grill notes, the phase-4 spec
  revision, and the `docs/tracking/items/` fallback-deviation entry (the
  fixture commit, landing before the implementation commit; the amended
  sections are marked "effective with Slice 1 (ADR 0037)"). No proto, SDK,
  mock, sample, server-crate, or baseline change.
- **Slice 1 — wire, host, server-crate literal, mock, Rust sample literal,
  compile parity, tests, docs.** One implementation commit: the shared files
  (`proto/driver.proto`, `sdk/src/sidecar.rs`, `sdk/src/odbc/info.rs`,
  `sdk/src/odbc/handles/connection.rs`, `sdk/src/odbc/mod.rs`,
  `test-harness/src/lib.rs`, the mock, the Rust sample) change once (D2). It
  adds `HelloResponse.supports_user_name = 24`,
  `SidecarCapabilities.supports_user_name` and its handshake copy, the
  `SQL_USER_NAME` constant, the override name, the text forward/validate/cache/
  fallback path, the exhaustive literal updates, the tests above, and the
  docs. It does not change `SQL_DBMS_NAME`/`SQL_DBMS_VER`, `SQL_TXN_CAPABLE`,
  or any other InfoType.

## Follow-ups

- The owner approves this ADR and moves Status to `Accepted`; any grill
  challenge left `open` is reported with its owner question.
- The flex-odbc-trino sidecar advertises `supports_user_name = 24` and answers
  `get_info` InfoType 47 with its database user; the host change alone leaves
  the empty-string fallback in place.
- A return-only `get_info_user_name` scenario source with an operator
  re-capture can be added later if baseline parity with
  `get_info_txn_capable` is wanted; this change adds none.
