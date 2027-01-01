# ADR 0028 notes — Advertise environment-scoped SQLGetInfo capability values in the hello handshake

Companion notes for [ADR 0028](../0028-hello-capability-advertisement.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## 7. Effect on the mock, the server crate, the samples, tests, and docs

- **Mock sidecar** (`test-harness/src/bin/mock_sidecar/`):
  - Hello (`mod.rs:3638-3692`, exhaustive literal at `:3661`) reads
    `HelloRequest.supports_get_info_advertisement`; it sets
    `supports_get_info_advertisement` and populates `get_info_values` only
    when the request bit is true. The response bit comes from a helper in
    `handlers/info.rs` beside `wide_decimal_advertised` (`:49`) and
    `enumeration_advertised` (`:55`): advertised by default with an empty
    `get_info_values` list, so every existing test keeps the host defaults;
    withheld by `MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES=1` (response bit false,
    list empty) so the no-advertisement path stays testable.
  - One comma-separated list variable,
    `MOCK_SIDECAR_GET_INFO_VALUES=<InfoTypeName>=<payload>[,<InfoTypeName>=<payload>...]`
    (for example `MOCK_SIDECAR_GET_INFO_VALUES=SQL_GROUP_BY=1,SQL_CATALOG_TERM=db`).
    The mock has its own `const` table of the 61 advertisable names (canonical
    ODBC 3.x names, no aliases), ids, and formats in `handlers/info.rs`; it
    does not import the host's `info` module (the mock binary's only
    `flex_odbc` import is a test at `mod.rs:5862`) and needs no host
    visibility change. An unknown name, or a numeric payload that does not
    parse as ASCII decimal per the ODBCINST override grammar, is a fixture
    error: the mock prints a stderr message and exits non-zero at startup. An
    empty payload for a `Text` InfoType emits `text: ""` (the oneof-presence
    case); a text payload must not contain a comma. For a Y/N InfoType any
    payload is emitted as the text (including a lowercase value, so the
    host's malformed-as-absent path is reachable through this switch too).
  - `MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED=<case>` appends one malformed
    entry to the list: `unknown` (an undefined id such as 180),
    `non-advertisable` (`SQL_SQL_CONFORMANCE` 118; ignored, host default 1
    applies), `txn-capable` (`SQL_TXN_CAPABLE` 46; ignored, ADR 0027 behavior
    unchanged), `driver-name` (`SQL_DRIVER_NAME` 6; ignored, host identity
    applies), `wrong-variant` (a number for a text InfoType or text for a
    numeric one), `out-of-width` (65536 for a `SmallInt`), `missing-value` (a
    `GetInfoValue` with no oneof arm), `duplicate` (two entries for the same
    id), `bad-yes-no` (`"y"` for a Y/N InfoType), `long-text` (129 bytes of
    text), or `name-len-over-128` (129 for `SQL_MAX_TABLE_NAME_LEN`).
  - The three fixed variable names (`MOCK_SIDECAR_GET_INFO_VALUES`,
    `MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES`,
    `MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED`) join the removal list in
    `SidecarConfig::with_config` (`test-harness/src/lib.rs:150-189`); no
    `flex-odbc-test-support` change is needed.
  - The `get_info` dispatch (`mod.rs:4081-4095`) and `request_name`
    (`mod.rs:1841`) are unchanged: advertised capability values never cross
    the wire as a `get_info` request.
- **Server crate.** `hello` is exempt and ungoverned; there is no
  classification, authorization, generated-operation, or `ServerConfig`
  change. The hello handler returns the `HelloResponse`, so advertising is its
  choice. The exhaustive `HelloResponse` literal in
  `crates/flex-odbc-server/src/tests.rs:169` gains
  `supports_get_info_advertisement: false` and `get_info_values: Vec::new()`.
  The pending ADR 0023 `Capabilities` struct and hello mapping gain the fields
  if ADR 0023 lands first.
- **Samples.** The Rust sample (in the function PR, per the sample follow-up
  split) adds `supports_get_info_advertisement: false` and `get_info_values:
  Vec::new()` to its `HelloResponse` literal
  (`samples/rust-sample/src/view/response_factory.rs:218`); its `get_info`
  handler is unchanged. The C# and Java samples regenerate the proto bindings;
  the new fields default false/empty (`ResponseFactory.cs:178` and
  `ResponseFactory.java:144` may set them explicitly for clarity), and their
  `GetInfo` handlers are unchanged. A sample advertises the mechanism and
  values only in a later slice (Slice 2) once its backend's capabilities are
  verified.
- **Tests.**
  - Host unit tests (`sdk/src/odbc/info.rs`): the advertisable-set predicate
    (61 ids accepted; the 4 excluded capability ids and the identity/ABI,
    cursor, forwarded, and H2-owned ids rejected); per-format validation
    (`Text`/`Number` mismatch, missing oneof, `SmallInt` 65535 vs 65536,
    `Integer` 4294967295 vs 4294967296, Y/N exact vs lowercase, text of 128
    bytes accepted vs 129 rejected, `SQL_MAX_TABLE_NAME_LEN` 128 accepted vs
    129 rejected, duplicate id); precedence (override beats advertisement;
    advertisement beats built-in default; malformed or ambiguous-alias
    override falls through to the advertisement; malformed advertisement falls
    through to the built-in default); an advertised `SQL_GROUP_BY = 0` and an
    advertised empty string are accepted (oneof presence);
    `SQL_TXN_CAPABLE`/`SQL_SQL_CONFORMANCE` entries ignored; non-advertisable
    ids keep their behavior.
  - Handshake and environment tests (`sdk/src/sidecar.rs` and
    `sdk/src/odbc/handles/env.rs`): the host hello sets
    `supports_get_info_advertisement = true`; a reply with the bit true and a
    list installs the validated map; a reply with the bit absent/false leaves
    it empty even with a non-empty list; an idle close keeps the last map and
    a never-connected DBC still answers the advertised value; a reopen
    replaces the map; a failed reopen (handshake or `restore_connections`
    failure) keeps the previous map; a failed establish (`08001`) has no map
    and a later connect reports the stored failure.
  - SDK conformance (`test-harness/tests/connection_get_info.rs`): the default
    mock (bit true, empty list) returns the host defaults; an advertised
    value (`MOCK_SIDECAR_GET_INFO_VALUES=SQL_GROUP_BY=1`) is returned;
    `SqlGetInfo.SQL_GROUP_BY=2` beats the advertised 1; the withheld bit
    (`MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES=1`) returns the default with no
    `get_info` request (report line absent); each malformed case is ignored:
    `non-advertisable` (118), `wrong-variant`, `out-of-width`,
    `missing-value`, `duplicate`, `bad-yes-no`, `long-text`, and
    `name-len-over-128` leave the host default applying with `SQL_SUCCESS`, and
    `unknown` (180) answers `HY096` (the reserved-range response; the
    advertisement is ignored and the normal classification applies);
    `txn-capable` (46) leaves ADR 0027's behavior unchanged (connected
    fallback `SmallInt` 0 when `supports_txn_capable` is absent);
    `driver-name` (6) leaves the host identity `flex_odbc.dll` applying; an
    advertised value on an
    allocated-but-never-connected DBC is returned (the host-owned rule) and
    is `08003` after disconnect; a host-only environment returns the defaults;
    `SQLGetInfoW` returns the same value with UTF-16LE text and the InfoType's
    ANSI numeric width. The override test needs
    `SidecarConfig::set_driver_value(name, value)` (`test-harness/src/lib.rs`,
    whose fixture is private); Slice 1 adds it if ADR 0027 Slice 1 has not
    landed (the ABI tier already has `DriverConfigFixture::set`).
  - `grpc_conformance` (`test-harness/src/grpc_conformance.rs`): a raw hello
    with `HelloRequest.supports_get_info_advertisement` false receives a
    response without the response bit and with an empty list, even when the
    mock's `MOCK_SIDECAR_GET_INFO_VALUES` is set.
  - ABI (`sdk/abi-tests/tests/connect.rs`): an advertised value and the
    override-over-advertisement precedence at the C ABI (via
    `DriverConfigFixture::set`).
  - Proto (`crates/flex-odbc-proto/tests/wire.rs`): pin
    `HelloRequest.supports_get_info_advertisement` field 15 (tag `(15 << 3) |
    0 = 120`, varint `0x78`), `HelloResponse.supports_get_info_advertisement`
    field 20 (tag `(20 << 3) | 0 = 160`, varint `0xA0 0x01`), and
    `HelloResponse.get_info_values` field 21 (tag `(21 << 3) | 2 = 170`,
    varint `0xAA 0x01`), a `GetInfoValue` round trip with `text` (including
    `""`) and `number` (including `0`) and the absent-value case, absent
    fields decode to false/empty, and the new fields collide with no existing
    field (fields 17–19 are not required to stay unclaimed, since ADR 0027
    Slice 1 claims 19); the schema compatibility guard (`PROTO_COMPAT_BASE=main;
    cargo test -q -p flex-odbc-proto --test schema_compat`) must pass.
  - Exhaustive `HelloResponse` literals gain
    `supports_get_info_advertisement: false, get_info_values: Vec::new()`:
    `sdk/src/ipc/grpc.rs:1361`, `sdk/src/odbc/connect.rs:845`,
    `sdk/src/odbc/ffi/cancel.rs:453`, `sdk/src/odbc/ffi/env.rs:594`, `:651`,
    `:846`, `crates/flex-odbc-server/src/tests.rs:169`,
    `test-harness/src/grpc_conformance.rs:616`, `:675`,
    `tools/perf/src/mock/server.rs:343`,
    `samples/rust-sample/src/view/response_factory.rs:218`. The mock's literal
    (`test-harness/src/bin/mock_sidecar/mod.rs:3661`) sets
    `supports_get_info_advertisement` from the helper and `get_info_values`
    from the fixture. The `..Default::default()` literals need no edit. The
    host hello (`sdk/src/sidecar.rs:781`) gains
    `supports_get_info_advertisement: true`; the exhaustive `HelloRequest`
    literal in `sdk/src/ipc/grpc.rs:1332` and
    `crates/flex-odbc-server/src/tests.rs:299` gain the field.
  - Baseline: no scenario, capture, `REQUIRED_SCENARIOS`, or
    `test-data/expected` change; the advertised values are host/sidecar
    contract values, not SQL Server captures.
- **Docs (Slice 1).** `docs/developer/sidecar-guide.md` §5 (capability table
  row for `supports_get_info_advertisement` and the `get_info_values` contract)
  and §6 (hello request/response table); `docs/developer/conformance-matrix.md`
  (SQLGetInfo row: hello advertisement precedence); `docs/test-specs/phase-4/
  sql-get-info.md` (the contract added by this ADR task, marked "effective
  with Slice 1 (ADR 0028)"). The wire-protocol and ODBC-behavior rule updates
  are delivered as an operator-applied draft under `docs/archive/agent-changes/` if
  the implementation lane cannot write `.claude/`. No `test-data/expected`
  edit.

## 8. Staged implementation slices

- **Slice 0 — this task (docs only).** ADR 0028, its grill notes, and the
  phase-4 spec revision (the fixture commit, landing before the ADR commit;
  the amended sections are marked "effective with Slice 1 (ADR 0028)"). No
  proto, SDK, mock, sample, server-crate, or baseline change.
- **Slice 1 — wire, host, server-crate literal, mock, Rust sample literal,
  compile parity, tests, docs.** One implementation task and one PR: the
  shared files (`proto/driver.proto`, `proto/connection.proto`,
  `sdk/src/sidecar.rs`, `sdk/src/odbc/info.rs`, `sdk/src/odbc/handles/env.rs`,
  `test-harness/src/lib.rs`, the mock, the Rust sample) change once (D2). It
  adds `GetInfoValue`, the request/response fields, the
  `SidecarCapabilities.supports_get_info_advertisement` field and its
  handshake copy, the validation helper and the environment-scoped
  advertisement map, the precedence insertion, the mock fixture switches, the
  exhaustive literal updates, the tests above, and the docs. If ADR 0027 Slice
  1 has not landed, the two slices touch some of the same shared files
  (`proto/driver.proto`, `sdk/src/sidecar.rs`, `test-harness/src/lib.rs`, the
  mock, the exhaustive literals) but not the same field numbers; coordinate
  the shared-file edits in the second PR's rebase (D2). The mock advertises by
  default with an empty list; the samples leave the bits false.
  `SQL_TXN_CAPABLE`, `SQL_SQL_CONFORMANCE`, and InfoTypes 26/72 are unchanged.
- **Slice 2 — sample and real-sidecar adoption (later).** Real sidecars and
  samples advertise `supports_get_info_advertisement` and the environment-wide
  capability values their backend verifies (for example the Java H2 sample's
  conversion masks and function support), and a later ADR may widen the
  advertisable set (decision 3) without a wire change. Connection-scoped
  capability values (values that vary per connection or per data source) need
  their own ADR; the H2 transaction-policy ADR owns the transaction InfoTypes.

## Follow-ups

- The owner approves this ADR and moves Status to `Accepted`; any grill
  challenge left `open` is reported with its owner question.
- The Slice 1 implementation task is queued separately; it is not part of this
  docs-only task. It includes the mock fixture switches, the exhaustive
  literal updates, and the docs in decision 7.
- The lane-2 docs task closes
  `WIR018-sidecar-hello-capability-advertisement-f` when the ADR is
  accepted; this task does not edit `docs/tracking/items/` or
  `docs/tracking/items/2026-12/`.
- The H2 transaction-policy ADR (CMP002-autocommit-endtran-txn-capable) still owns `SQL_SQL_CONFORMANCE`,
  `SQL_DEFAULT_TXN_ISOLATION` (26), `SQL_TXN_ISOLATION_OPTION` (72), and the
  final transaction capability shape; it may redefine, extend, or reserve
  `supports_txn_capable`, with no second independent gate.
- A later ADR may widen the advertisable set (without a wire change; decision
  3 names the candidates) or add a connection-scoped advertisement channel for
  data-source capability values.
