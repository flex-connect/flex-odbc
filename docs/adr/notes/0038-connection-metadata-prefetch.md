# ADR 0038 notes — Connection metadata prefetch and change notifications

Companion notes for [ADR 0038](../0038-connection-metadata-prefetch.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## 6. Effect on the mock, the server crate, the samples, tests, and docs

- **Mock sidecar** (`test-harness/src/bin/mock_sidecar/`):
  - Hello sets `supports_connection_info` by default, withheld by
    `MOCK_SIDECAR_WITHHOLD_CONNECTION_INFO=1` so the fallback path stays
    testable.
  - The `connect` reply includes the initial bundle for the 14 ids. The mock
    answers `get_info` for all 14 ids when the bit is advertised.
  - Switches cover: overriding each bundle value; omitting selected ids from
    the initial bundle (`MOCK_SIDECAR_CONNECTION_INFO_OMIT=<id,...>`);
    malformed entries (`MOCK_SIDECAR_CONNECTION_INFO_MALFORMED=<id,...>`);
    and emitting a delta on a chosen connection-scoped response (for example
    `MOCK_SIDECAR_CONNECTION_INFO_CHANGE_ON_EXECUTE=<id>=<value>` and
    `MOCK_SIDECAR_CONNECTION_INFO_CHANGE_ON_SET_ATTRIBUTE=<id>=<value>`).
    The exact switch names are chosen by the coder and added to the
    `EnvGuard` cleanup list in `test-harness/src/lib.rs`.
  - The mock logs only the InfoType id, never the value, for
    `connection_info` switches and deltas; a test asserts the report contains
    no user-name value.
  - `request_name` already maps the request bodies; tests assert the report
    line shows no per-id `get_info` request when the bundle supplies the
    value, and shows the lazy `get_info` when the bundle omits it.
- **Server crate.** `HelloRequest`/`HelloResponse` literals gain
  `supports_connection_info`; every exhaustive `Response` literal in the
  workspace gains `connection_info: Vec::new()` (or `..Default::default()`).
  The production literals in `crates/flex-odbc-server/src/service.rs` and
  `sdk/src/sidecar.rs` are included; `controller/mod.rs:413` is a `Request`
  literal, not a `Response`. The server crate does not need a new governed
  request, authorization change, or `ServerConfig` flag.
- **Samples.** The Rust sample adds the new fields to its literals; its CSV
  backend keeps returning `HYC00` for unsupported ids while the bit is false.
  The C# and Java samples regenerate the proto bindings; the new fields
  default to false/empty and their handlers are unchanged. A sample advertises
  the bit only when its backend can answer all 14 ids and send changes.
- **Tests.**
  - Host unit tests (`sdk/src/odbc/info.rs`): bundle validation (allowed ids,
    format, YesNo, SmallInt bounds, Integer bounds, per-InfoType text cap,
    malformed entries ignored in the initial bundle and clearing in a delta,
    unknown/host-owned ids ignored, duplicate malformed-as-absent),
    precedence (override > bundle > hello advertisement > lazy `get_info` >
    default), cache hit/miss/clear, lazy fallback for all 14 ids, new-id
    failure/malformed fallback to host default, old
    `supports_txn_capable`/`supports_user_name` fallback, `SQL_DATA_SOURCE_NAME`
    and cursor values unchanged, change application, mutable invalidation on
    timeout/cancel/transport error, attribute-set invalidation, and lifecycle
    clearing.
  - SDK conformance (`test-harness/tests/connection_get_info.rs`): the default
    mock returns the bundle values without per-id `get_info` requests;
    withheld bit falls back; omitted id triggers lazy `get_info`; malformed
    entry is ignored in the initial bundle and clears in a delta; a change on
    execute updates the cache; a change on `SQL_ATTR_CURRENT_CATALOG` set
    updates `SQL_DATABASE_NAME`; a change on an error reply is applied; a
    change on the first `28000` refresh reply is applied; pre-connect
    `set_attribute` does not install a bundle; a failed connect installs no
    bundle; timeout/cancel clears mutable entries; disconnect/reconnect clears
    the cache; `SQL_ATTR_RESET_CONNECTION` success clears and failure leaves
    the cache unchanged; ANSI and `SQLGetInfoW`; `SQL_DATA_SOURCE_NAME` and
    `SQL_CURSOR_COMMIT_BEHAVIOR` unchanged; the mock report contains no
    user-name value.
  - ABI (`sdk/abi-tests/tests/connect.rs`): bundle values through the DLL,
    override precedence for 46/47, `08003` before connect/after disconnect,
    and the wide form.
  - Proto (`crates/flex-odbc-proto/tests/wire.rs`): pin
    `HelloRequest.supports_connection_info` field 18 (tag `(18 << 3) | 0 =
    144`, varint `0x90 0x01`; encoded `[0x90, 0x01, 0x01]`),
    `HelloResponse.supports_connection_info` field 25 (tag `(25 << 3) | 0 =
    200`, varint `0xC8 0x01`; encoded `[0xC8, 0x01, 0x01]`), and
    `Response.connection_info` field 3 (tag `(3 << 3) | 2 = 26 = 0x1A`,
    repeated `GetInfoValue`); absent decodes empty; the default reply adds no
    bytes; the schema compatibility guard
    (`PROTO_COMPAT_BASE=main; cargo test -q -p flex-odbc-proto --test
    schema_compat`) must pass.
  - Exhaustive literals compile parity across the host, server crate, mock,
    harness, perf mock, and Rust sample.
  - No new SQL Server baseline scenario is required for this ADR; the
    existing scenarios cover only 17/18/46 (and no capture covers the 10 new
    ids), so the mock-sidecar wire tests are the oracle. A return-only
    scenario can be added later with an operator re-capture if baseline parity
    is wanted.
- **Docs.** `docs/test-specs/phase-4/sql-get-info.md` (bundle section,
  precedence, 14 ids, change signal, invalidation, tests);
  `docs/developer/sidecar-guide.md` §5 (capability table row for
  `supports_connection_info`) and §6 (`Response.connection_info` contract,
  `get_info` for the 14 ids); `docs/developer/conformance-matrix.md`
  (SQLGetInfo and SQLGetInfoW rows); `.claude/rules/wire-protocol.md`
  (capability bits, `Response.connection_info`, sidecar contract);
  `.claude/rules/odbc-behavior.md` (SQLGetInfo bundle/precedence/invalidation);
  `docs/test-specs/phase-10/read-path-cost.md` (`cached_dbms`/`cache_dbms`).
  The rule updates are delivered as an operator-applied draft under
  `docs/archive/agent-changes/` if the implementation lane cannot write `.claude/`.
  No `test-data/expected` edit.

## 7. Staged implementation slices

- **Slice 0 — docs only.** ADR 0038, its grill notes, the phase-4 spec
  revision, the sidecar guide/conformance matrix updates, and the rule drafts.
  No proto, SDK, mock, sample, server-crate, or baseline change.
- **Slice 1 — wire, host, mock, tests, docs.** One implementation commit (or a
  small commit series within one PR): the shared files (`proto/driver.proto`,
  `sdk/src/sidecar.rs`, `sdk/src/sidecar_test_support.rs`,
  `sdk/src/odbc/auth/oauth_flow.rs`, `sdk/src/session.rs`,
  `sdk/src/odbc/info.rs`, `sdk/src/odbc/handles/connection.rs`,
  `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/connect.rs`,
  `sdk/src/odbc/ffi/connection.rs`, `test-harness/src/lib.rs`, the mock, the
  Rust sample) change once (D2). It adds the two capability bits,
  `Response.connection_info = 3`, the per-connection cache, the connect
  bundle, validation, lazy fallback, change application, invalidation, the
  mock switches, the exhaustive literal updates, the tests above, and the
  docs. It does not add new InfoTypes outside the 14 or change the override
  table.

## Follow-ups

- The owner approves this ADR and moves Status to `Accepted`; any grill
  challenge left `open` is reported with its owner question.
- Sidecar implementations (including flex-odbc-trino and the samples) that
  want the bundle advertise `supports_connection_info = 25`, answer all 14
  `get_info` ids, include the initial bundle on `connect`, and send deltas for
  mutable values.
- If ADR 0031 lands, apply the `SQL_KEYWORDS` reconciliation (override remains,
  not host-owned, `08003` availability, bundle over hello advertisement) and
  add a precedence test.
- If ADR 0036 lands, verify `SQL_DEFAULT_TXN_ISOLATION` and
  `SQL_TXN_ISOLATION_OPTION` bundle values coexist with its transaction
  execution bits.
- If the sidecar accepts `SQL_ATTR_RESET_CONNECTION` (raw id 116, ODBC 3.8 /
  DM-only), add the host-side cache clear after a successful reply and a
  conformance test; the host currently has no named constant for it.
- Record and fix the existing `SQL_DATA_SOURCE_NAME` deviation
  (`dbc.server_name()` vs the reference's DSN name) separately.
- A return-only `SQLGetInfo` scenario source with an operator re-capture can
  be added later if baseline parity for the non-user-name bundle values is
  wanted; this change adds none.
