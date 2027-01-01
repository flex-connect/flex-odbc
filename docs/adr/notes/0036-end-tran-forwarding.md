# ADR 0036 notes — `SQLEndTran` commit/rollback forwarding

Companion notes for [ADR 0036](../0036-end-tran-forwarding.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## 7. Effect on the mock, the server crate, the samples, tests, and docs

- **Mock sidecar** (`test-harness/src/bin/mock_sidecar/`):
  - Default mode is unchanged: `supports_transactions` is false, the hello
    literal adds the field as false, `SQL_AUTOCOMMIT_OFF` is `HYC00`,
    `SQL_TXN_CAPABLE` defaults to `SQL_TC_NONE` (0), and every existing test
    stays green.
  - New fixture mode `MOCK_SIDECAR_TRANSACTIONS=1`: the hello handler (which
    already stores `host_supports_parameter_arrays` at `mod.rs:3757`) also
    stores `host_supports_transactions = hello_request.supports_transactions`;
    when both the mode and the host bit are set, `HelloResponse` advertises
    `supports_transactions = true` and `supports_txn_capable = true` unless
    `MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE=1` (a contract-violating fixture for the
    host's defensive fallback); InfoType 46 answers
    `MOCK_SIDECAR_TXN_CAPABLE` or, in the mode, the default `SQL_TC_DML` (1).
    `MOCK_SIDECAR_TXN_CAPABLE=<0-4>` can decouple the reported value from the
    fixture's wire behavior (used to test the host's NONE gate against a sidecar
    that would accept 102, and the forwarding path against one that would
    reject it), and `MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE=1` withholds bit 19 while
    leaving the transaction wire fixtures in place. With the mode on but the
    host bit false, the session behaves as default (bit 23 false, OFF `HYC00`,
    InfoType 46 answers 0).
  - Transaction state per connection in the mode: the connection attribute
    store gains an autocommit flag (default ON) and an `in_transaction` flag.
    Setting OFF stores it; setting ON while OFF commits (clears
    `in_transaction`) and stores ON; `get_attribute(SQL_ATTR_AUTOCOMMIT)`
    returns the stored value; a `SQL_ATTR_TXN_ISOLATION` change while
    `in_transaction` is `HY011`; a successful execute/exec-direct while in
    manual-commit mode sets `in_transaction`; `end_tran` commit/rollback clears
    it and answers success (also when no transaction is open); a commit or
    rollback failure fixture leaves it unchanged.
  - `end_tran` dispatch: `request_name` maps `EndTran` to `"end_tran"`; the
    unimplemented-function reply maps it to `SQLEndTran`; the request carries
    no page bounds. The reply is an `OperationResponse`. Failure fixtures reuse
    the mock's existing switches: `MOCK_SIDECAR_SQLSTATE` with optional
    `MOCK_SIDECAR_MESSAGE` (for example `40001`, `HYC00`), and
    `MOCK_SIDECAR_MODE=hang-end-tran` (the existing bounded `hang-<operation>`
    hold, released so the session stays usable, to exercise `HYT01`); shape
    fixtures `MOCK_SIDECAR_END_TRAN_NO_DATA=1` (returns `NO_DATA` to exercise
    the host's `HY000`) and `MOCK_SIDECAR_END_TRAN_UNEXPECTED=1` (returns a
    non-operation reply). Without transaction support active for the session it
    answers `HYC00`; `END_TRAN_OPERATION_UNSPECIFIED`/unknown answers `HY012`;
    unknown/closed connection ids follow the existing `HY000`/`08003`
    convention.
  - `disconnect`: in the mode, an incomplete transaction (not committed or
    rolled back with `end_tran`) with autocommit OFF answers
    `OperationResponse success = false, sql_state = "25000"`; otherwise the
    existing success reply. The connection and its attribute store stay intact
    on `25000`; a successful disconnect keeps the existing behavior.
  - Request reporting and the mock's unit tests cover the new request name and
    reply; the `page bounds` helper skips it (no `max_rows`/`max_bytes`).
- **Server crate** (`crates/flex-odbc-server/`): `build.rs` adds `"end_tran"`
  to `GOVERNED`; `authorization.rs` adds the `EndTran` connection-id arm;
  `tests.rs` adds `supports_transactions` to the exhaustive `HelloResponse`
  and `HelloRequest` literals and a context test for `EndTran`; `service.rs`
  is unchanged.
- **Proto crate** (`crates/flex-odbc-proto/`): the generated `Operation` enum
  gains `EndTran`; `src/lib.rs`'s `operation_governed_partition_is_24_and_11`
  list gains `EndTran`, its asserts become 25 governed / 11 exempt / 36 names,
  and the test is renamed accordingly; the cases table grows 35 → 36 with an
  `EndTran` round-trip; `tests/wire.rs` adds the request/reply round-trip; the
  schema compatibility guard sees only additive fields.
- **Host** (`sdk/src/`): `sidecar.rs` keeps `supports_transactions` in
  `SidecarCapabilities`, `From<&HelloResponse>`, and the handshake request for
  wire compatibility and bit 19 in `supports_txn_capable`; `ipc/grpc.rs`
  updates its exhaustive `HelloRequest`/`HelloResponse` test literals;
  `session.rs` adds the `EndTran` arm to its exhaustive body match;
  `odbc/attributes.rs` adds the tri-state autocommit mirror;
  `odbc/info.rs` exposes the shared `txn_capable_value` and `post_info_error`
  helpers; `odbc/handles/connection.rs` and `odbc/handles/env.rs` route
  `SQLEndTran` through `txn_capable_value`, keep the ENV fan-out, and reset the
  mirror in `restore_connections_on`; `odbc/ffi/connection.rs` updates
  `SQLEndTran`, `set_connect_attr` (the `SQL_TXN_CAPABLE` gate with `01S02`
  substitution and pre-connect recording), `get_connect_attr` (local ON under
  `SQL_TC_NONE`/before connect), and `SQLDisconnect`; `odbc/ffi/cancel.rs` and
  `odbc/ffi/env.rs` update their exhaustive hello literals; `odbc/connect.rs`
  skips 102 in the early replay, resolves `SQL_TXN_CAPABLE` after a successful
  connect only when a pre-connect 102 was recorded, and replays or drops 102
  with the mirror update; `odbc/response.rs` gains the dedicated `end_tran`
  reply mapping; `odbc/diag.rs` adds the `25000` and `08007` states.
- **Samples:** all three samples compile against the regenerated bindings
  (C#/Java generate at build time). The Rust sample's `HelloResponse` literal
  (`samples/rust-sample/src/view/response_factory.rs:221`) adds
  `supports_transactions: false`, and its controller's exhaustive
  `match request.body` (`samples/rust-sample/src/controller/mod.rs`) gains an
  `EndTran` arm returning `HYC00`, like `Enumerate`. The C# and Java samples'
  governed-operation maps and connection-id context switches gain `EndTran`
  (`end_tran`) and answer `HYC00` without executing transactions. The Rust and
  C# CSV samples stay autocommit-only (no bit 23, `SQL_AUTOCOMMIT_OFF`
  refused, `SQL_TC_NONE`). The Java H2 sample keeps autocommit-only in Slice 1
  and gains transaction support in Slice 2.
- **Tests:** unit tests for the tri-state mirror, capability copy, the
  `SQL_TXN_CAPABLE` gate (`01S02`/ON for `SQL_TC_NONE`, `HY024` invalid value,
  pre-connect recording and local getter, query-failure mapping), routing,
  reply mapping (including `HY008`, `08007`, `NO_DATA`), ENV fan-out
  (per-session transport stop, `HY010`, query failure), and disconnect `25000`;
  the ABI test `end_tran_through_the_dll` covers the default `SQL_TC_NONE`
  gate, withheld bit 19, `MOCK_SIDECAR_TXN_CAPABLE=1` without transaction mode
  (forwarded OFF rejected by the mock), and the transaction-mode sections
  (`MOCK_SIDECAR_TRANSACTIONS=1`: OFF accepted, commit/rollback forwarded,
  OFF→ON commit, ENV fan-out with per-connection failures, `25000` disconnect
  keeps the connection, `HYT01`/`HY008`/`HY000`/`08007` mapping, capability-
  absent fallback unchanged, `SQL_NEED_DATA` `HY010`);
  `test-harness/tests/connection_attributes.rs` covers the default/gate and
  transaction-mode attributes; `test-harness/tests/connection_get_info.rs`
  keeps the wire query behavior; `test-harness/tests/server_operation_enum.rs`
  updates its `GOVERNED` copy (24 → 25, add `end_tran`), the three
  `Request.body` field-count asserts (35 → 36), the governed/exempt assert
  (24/11 → 25/11), and the names count (35 → 36);
  `test-harness/src/grpc_conformance.rs` and `tools/perf/src/mock/server.rs`
  update their hello literals; cross-implementation runs exercise the mock and
  any advertising sample.
- **Docs:** `docs/developer/sidecar-guide.md` capability table explains bit 19
  as the reporting and transaction gate and bit 23 as wire-compatibility only,
  the transaction section and request table carry the `SQL_TXN_CAPABLE` gate
  and `end_tran = 45` contract; `docs/developer/odbc-support.md` updates
  `SQLEndTran`, `SQLSetConnectAttr`, and `SQLGetConnectAttr`; the
  `docs/developer/conformance-matrix.md` rows,
  `docs/audits/compliance/agreed-findings.md` CMP002-autocommit-endtran-txn-capable status, and the tracking item are
  updated;
  `docs/test-specs/phase-5/sql-end-tran.md` and the operator-applied
  `.claude/rules/odbc-connect.md` update remain for the operator if the lane
  cannot write them.

## 8. Staged slices

- **Slice 0 (this task, docs-only):** ADR 0036, its grill notes, and the
  phase-5 `sql-end-tran.md` update. No proto, host, mock, or sample change.
- **Slice 1 (follow-up task `end-tran-forwarding`):** the additive wire change
  (proto, `build.rs`, server crate, proto tests), the host execution bit (its
  bit-23 gate and local `HYC00` refusal are superseded by the CMP002-autocommit-endtran-txn-capable revision
  below), the local `SQL_AUTOCOMMIT_OFF` gate and tri-state autocommit mirror,
  the DBC and
  ENV `SQLEndTran` paths (including the `HY010` gate, `HY008`/`08007` mapping,
  and per-session transport stop), the `SQLDisconnect` observing `25000` path,
  the mock transaction fixture mode and fixtures, the sample compile and
  classification updates (Rust controller arm, C#/Java governed maps and
  context arms), the `server_operation_enum` guard and hello-literal updates,
  the unit/ABI/harness/cross-implementation tests, and the documentation
  updates (including the operator-applied `.claude/rules/` drafts). The
  existing autocommit-only behavior stays the fallback.
- **Slice 2 (follow-up task):** the Java H2 sample advertises
  `supports_transactions` (when the host bit is set), maps JDBC
  `setAutoCommit(false)`/`commit`/`rollback` to the attribute and `end_tran`
  paths, reports its `SQL_TXN_CAPABLE` value, answers `25000` on disconnect
  with an active transaction, and answers `HY011` for an isolation change with
  an open transaction.
- **Slice 3 (follow-up task):** transaction-isolation InfoTypes
  `SQL_DEFAULT_TXN_ISOLATION` (26) and `SQL_TXN_ISOLATION_OPTION` (72), making
  them capability-aware or forwarded through `get_info` and reconciling the
  sidecar's `SQL_ATTR_TXN_ISOLATION` policy with the SQL-92 Entry requirement
  (`SQL_TXN_SERIALIZABLE`).
- **CMP002-autocommit-endtran-txn-capable revision (2026-12-29, task `c4-2-end-tran-gate`):** replaces the
  bit-23 execution gate with the `SQL_TXN_CAPABLE` gate: shared value helper
  and error mapping, `01S02`/ON host-local autocommit gate, local getter,
  pre-connect 102 recording with post-connect resolution/replay, `SQLEndTran`
  and ENV fan-out gated by the resolved value, unit/ABI/harness test updates,
  and the developer/compliance/tracking docs. No protocol, proto, mock, or
  sample change.
- **Removal (owner decides timing):** when every supported sidecar reports
  `SQL_TXN_CAPABLE` 1–4 (or the `supports_transactions` compatibility bit is
  retired), the autocommit-only fallback can drop its `SQL_TC_NONE` gate,
  reserve `HelloRequest` field 17 and `HelloResponse` field 23 (never reuse;
  ADR 0017 precedent), and keep `end_tran` and the host's autocommit-ON no-op.
  Until then the gate and the no-op fallback stay.

## Follow-ups

- The `end-tran-forwarding` task (Slice 1) implements the wire change, host
  paths, mock mode, tests, and docs.
- The Java H2 sample transaction support (Slice 2).
- Transaction-isolation InfoTypes 26/72 (Slice 3).
- Phase-4 `sql-get-info.md` H2 note, `docs/developer/sidecar-guide.md`,
  `docs/developer/conformance-matrix.md`, and the deferred-entry closure (lane
  2's close task).
- The `.claude/rules/odbc-behavior.md` `SQLEndTran`, `SQLDisconnect`, and
  `SQLSetConnectAttr` bullet updates and the `.claude/rules/wire-protocol.md`
  envelope-entry update (`end_tran = 45`; also correct the already-missing
  `get_type_info = 44`) as operator-applied drafts if the lane cannot write
  `.claude/`.
- The dual-path removal when every supported sidecar advertises
  `supports_transactions` (owner decides the timing).
