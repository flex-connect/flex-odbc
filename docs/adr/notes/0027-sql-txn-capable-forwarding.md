# ADR 0027 notes — Forward SQL_TXN_CAPABLE through a capability-gated get_info request

Companion notes for [ADR 0027](../0027-sql-txn-capable-forwarding.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## 4. Effect on the mock, the server crate, the samples, tests, and docs

- **Mock sidecar** (`test-harness/src/bin/mock_sidecar/`):
  - Hello (`mod.rs:3661`) sets `supports_txn_capable` from a helper in
    `handlers/info.rs` next to `wide_decimal_advertised` (`:49`) and
    `enumeration_advertised` (`:55`): advertised by default (like wide
    decimal), withheld by `MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE=1` so the
    fallback path stays testable.
  - The `get_info` dispatch (`mod.rs:4081`) answers a connected InfoType 46
    with a numeric reply carrying the fixture value. The per-InfoType fixture
    switches, checked before the value/default arm and taking precedence over
    the global `get-info-fail`/`get-info-malformed` modes for InfoType 46,
    are:
    - `MOCK_SIDECAR_TXN_CAPABLE=<0-4>` — the numeric value answered; default
      `SQL_TC_NONE` (0), matching the mock's autocommit-only attribute policy
      (`handlers/attributes.rs:249`); a non-zero value is the internal fixture
      mode described in decision 3;
    - `MOCK_SIDECAR_TXN_CAPABLE_FAIL_SQLSTATE=<state>` (with optional
      `MOCK_SIDECAR_TXN_CAPABLE_FAIL_MESSAGE`) — a failure reply with that
      SQLSTATE; tests assert the exact SQLSTATE the mock returns;
    - `MOCK_SIDECAR_TXN_CAPABLE_MALFORMED=<text|missing|out-of-range>` — a
      success reply with a text value, no value, or an out-of-range number
      (for example 5), each of which the host must reject as `HY000`.
    A `handlers/info.rs` helper builds the numeric
    `GetInfoResponse { value: Some(Number(n)) }` reply beside `info_text`
    (`:4`), `info_failure` (`:18`), and `info_malformed` (`:33`).
  - `request_name` (`mod.rs:1841`) already maps `GetInfo(_)` to `"get_info"`;
    tests assert the report line's presence on the advertised path and its
    absence on the withheld path.
- **Server crate.** `get_info` is already governed (`build.rs:4`) and
  `authorization.rs:174` already extracts `connection_id`; there is no
  classification, authorization, generated-operation, or `ServerConfig`
  change. The hello handler returns the `HelloResponse`, so advertising the
  bit is its choice. The exhaustive `HelloResponse` literal in
  `crates/flex-odbc-server/src/tests.rs:169` gains `supports_txn_capable:
  false`; the pending ADR 0023 `Capabilities` struct and hello mapping gain
  the field if ADR 0023 lands first.
- **Samples.** The Rust sample (in the function PR, per the sample follow-up
  split) adds `supports_txn_capable: false` to its `HelloResponse` literal
  (`samples/rust-sample/src/view/response_factory.rs:218`); its CSV backend is
  autocommit-only and its `get_info` handler keeps returning `HYC00` for 46
  (unreachable while the bit is false). The C# and Java samples regenerate the
  proto bindings; the new field defaults to false (`ResponseFactory.cs:178`
  may set `SupportsTxnCapable = false` for clarity; the Java builder at
  `ResponseFactory.java:144` defaults it false), and their `GetInfo` handlers
  are unchanged. A sample advertises the bit and answers 46 only after
  transaction control lands (Slice 2).
- **Tests.**
  - Host unit tests (`sdk/src/odbc/info.rs`):
    `sqlgetinfo_name_parses_to_info_type` (`:1083`) changes the invariant to
    the host-owned set plus `SQL_TXN_CAPABLE` (72 distinct ids, 77 spellings)
    and moves `SQL_TXN_CAPABLE` out of the negative list;
    `non_host_owned_names_are_ignored` (`:1224`) removes `SQL_TXN_CAPABLE`,
    replaces the stale `get_info(connection, 26)` assertion and the "(26)"
    comment (`:1262`) with the 46 fallback (`SmallInt(0)`) and a separate
    assertion that 26 (`SQL_DEFAULT_TXN_ISOLATION`) remains a plain
    `SQLUINTEGER` default 0; new tests cover the `SqlGetInfo.SQL_TXN_CAPABLE`
    parse (0–4 accepted; 5 and 65535 malformed-as-absent; 65536 malformed),
    override precedence over the sidecar value and the fallback, availability
    unchanged, fallback without the bit, advertised + numeric 0–4,
    text/missing/5 → `Malformed`, failure mapping, and the cache (hit, miss,
    clear on disconnect).
  - SDK conformance (`test-harness/tests/connection_get_info.rs`): the
    default mock returns a 2-byte 0 and sends `get_info` (report line
    present); the withheld bit (`MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE=1`) on a
    connected DBC returns a 2-byte 0 with no request;
    `MOCK_SIDECAR_TXN_CAPABLE=2` returns 2; `SqlGetInfo.SQL_TXN_CAPABLE=1`
    beats the mock's 2; the override on an unconnected DBC is `08003`;
    malformed (`text`, `missing`, `out-of-range`) is `HY000`; the failure
    switch maps its configured SQLSTATE; `08003` before connect, after
    disconnect, and on a host-only environment; `SQLGetInfoW` returns the
    2-byte numeric value; a cached second call sends no second request. The
    SDK-conformance override test needs a driver-key setter on `SidecarConfig`
    (`test-harness/src/lib.rs:99-261`, whose `DriverConfigFixture` is
    private); Slice 1 adds `SidecarConfig::set_driver_value(name, value)` (or
    exposes the fixture) and lists `test-harness/src/lib.rs`.
  - ABI (`sdk/abi-tests/tests/connect.rs`): override precedence and `08003`
    availability for `SQL_TXN_CAPABLE`, alongside the existing override tests
    (`:2788`, `:2841`, `:2996`, `:3064`).
  - Proto (`crates/flex-odbc-proto/tests/wire.rs`): pin
    `HelloResponse.supports_txn_capable` field 19 (tag `(19 << 3) | 0 = 152`,
    varint `0x98 0x01`; encoded `[0x98, 0x01, 0x01]`), absent decodes false,
    the default reply adds no bytes, and fields 17/18 stay unclaimed here; the
    schema compatibility guard (`PROTO_COMPAT_BASE=main; cargo test -q -p
    flex-odbc-proto --test schema_compat`) must pass.
  - Exhaustive `HelloResponse` literals gain `supports_txn_capable`:
    `sdk/src/ipc/grpc.rs:1361`, `sdk/src/odbc/connect.rs:845`,
    `sdk/src/odbc/ffi/cancel.rs:453`, `sdk/src/odbc/ffi/env.rs:594`, `:651`,
    `:846`, `crates/flex-odbc-server/src/tests.rs:169`,
    `test-harness/src/bin/mock_sidecar/mod.rs:3661`,
    `test-harness/src/grpc_conformance.rs:616`, `:675`,
    `tools/perf/src/mock/server.rs:343`,
    `samples/rust-sample/src/view/response_factory.rs:218`. The
    `SidecarCapabilities` literals use `..Default::default()` and need no
    edit; the struct and `From<&HelloResponse>` (`sdk/src/sidecar.rs:146`) add
    the field. The host hello (`sdk/src/sidecar.rs:781`) is unchanged.
  - `sdk/src/sidecar.rs` tests: the handshake copies the bit into
    `SidecarCapabilities`; a hello with the bit absent leaves it false.
  - Baseline (`tools/sqlserver-baseline/Scenarios/InfoScenarios.cs`): no
    `SQL_TXN_CAPABLE` scenario exists today and Slice 0 adds none. Slice 1
    adds the return-only `get_info_txn_capable` scenario source for parity
    with `get_info_dbms_name`/`get_info_dbms_ver`; the operator re-captures
    (baselines are never hand-edited), the replay matches `return` only, and
    the captured value is recorded, not asserted, so the mock's default
    `SQL_TC_NONE` need not match SQL Server's value. The mock and host tests
    pin both paths.
- **Docs.** `docs/developer/sidecar-guide.md` §5 (capability table row for
  `supports_txn_capable`, advertised only when InfoType 46 is answered
  truthfully and not for a non-`NONE` value until H2 forwards transaction
  control) and §6 (`get_info` row notes InfoType 46 when advertised);
  `docs/developer/conformance-matrix.md` (SQLGetInfo row: forwarded
  `SQL_TXN_CAPABLE` when advertised, the override, and the fallback);
  `docs/test-specs/phase-4/sql-get-info.md` (the contract note added by this
  ADR task, marked "effective with Slice 1 (ADR 0027)"). The wire-protocol
  and ODBC-behavior rule updates are delivered as an operator-applied draft
  under `docs/archive/agent-changes/` if the implementation lane cannot write
  `.claude/`. No `test-data/expected` edit: the baseline change is the
  operator's re-capture of the new scenario source.

## 5. Staged implementation slices

- **Slice 0 — this task (docs only).** ADR 0027, its grill notes, and the
  phase-4 spec revision (the fixture commit, landing before the ADR commit;
  the amended sections are marked "effective with Slice 1 (ADR 0027)"). No
  proto, SDK, mock, sample, server-crate, or baseline change.
- **Slice 1 — wire, host, server-crate literal, mock, Rust sample literal,
  compile parity, tests, docs, scenario source.** One implementation task and
  one PR: the shared files (`proto/driver.proto`, `sdk/src/sidecar.rs`,
  `sdk/src/odbc/info.rs`, `sdk/src/odbc/handles/connection.rs`,
  `test-harness/src/lib.rs`, the mock, the Rust sample) change once (D2). It
  adds `HelloResponse.supports_txn_capable = 19`,
  `SidecarCapabilities.supports_txn_capable` and its handshake copy, the
  `SQL_TXN_CAPABLE`/`SQL_TC_*` constants, the override name, 0–4 payload
  validation, and precedence, the numeric forward/validate/cache/fallback
  path, the exhaustive literal updates, the `get_info_txn_capable` scenario
  source, the tests above, and the docs. It does not change `SQLEndTran`,
  autocommit, `SQL_SQL_CONFORMANCE`, or InfoTypes 26/72. The mock advertises
  by default and answers `SQL_TC_NONE`; the samples leave the bit false.
- **Slice 2 — transaction policy and advertisement (later, after the H2
  ADR).** The H2 transaction-policy ADR decides autocommit ownership,
  `SQLEndTran`, `SQL_SQL_CONFORMANCE`, InfoTypes 26/72, and the final
  transaction capability shape (it may redefine, extend, or reserve
  `supports_txn_capable`, with no second independent gate). With transaction
  control, the samples and real sidecars that implement it advertise
  `supports_txn_capable` and answer their backend's value, and the sample
  handlers implement InfoType 46. The host fallback stays: it is a meaningful
  answer (`SQL_TC_NONE` for an autocommit-only sidecar), not a legacy shim, so
  there is no fallback-removal slice. The queued `hello-capability-adr`
  extends decision 1.

## Follow-ups

- The owner approves this ADR and moves Status to `Accepted`; any grill
  challenge left `open` is reported with its owner question.
- The Slice 1 implementation task is queued separately; it is not part of this
  docs-only task. It includes the `SidecarConfig::set_driver_value` fixture
  extension and the `get_info_txn_capable` scenario source with the operator's
  re-capture.
- The queued `hello-capability-adr` task extends decision 1 and must not carry
  `SQL_TXN_CAPABLE` (or another data-source value) in `hello`.
- The H2 transaction-policy ADR (CMP002-autocommit-endtran-txn-capable) decides autocommit, `SQLEndTran`,
  `SQL_SQL_CONFORMANCE`, InfoTypes 26/72, and the final transaction capability
  shape (it may redefine, extend, or reserve `supports_txn_capable`, with no
  second independent gate); sample transaction support and advertisement
  follow it.
- The lane-2 docs task closes
  `WIR019-sql-txn-capable-stays-at-the-reference-d` when the ADR is
  accepted; this task does not edit `docs/tracking/items/` or
  `docs/tracking/items/2026-12/`.
