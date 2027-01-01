# ADR 0026 notes — Additive sidecar type-info request and capability bit

Companion notes for [ADR 0026](../0026-type-info-request.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## 7. Effect on the mock, the samples, tests, and docs

- **Mock sidecar.** Advertise `supports_type_info` by default, with a
  withhold switch mirroring `MOCK_SIDECAR_WIDE_DECIMAL=0` (for example
  `MOCK_SIDECAR_TYPE_INFO=0`) so the fallback path stays testable. Its
  default type-info table follows the version-family contract: 15 rows under
  the effective ODBC 3.x (the 12 non-datetime host rows plus 91/92/93) and
  15 rows under ODBC 2.x (the 12 non-datetime rows plus 9/10/11), with the
  host table's names and attributes and the same filtering (all, per-type,
  valid-unsupported empty, invalid `HY004`). The 16 baseline entries / 15
  replay scenarios (`get_type_info_null_handle` never replays) stay green
  because they match `return`/`sql_state` only. Add:
  - a distinct-table mode with a driver-specific type code and more than 500
    rows (or a byte-bounded page) so a test forces a real `FetchRequest` and
    proves the host installed the backend's rows rather than its static
    table; tests assert the mock's `request get_type_info` report line;
  - failure, no-result, no-page, malformed-page, and multi-page modes, and a
    static/bookmark mode that sets `Row.bookmark` and honors
    `start_row`/`bookmark`/`bookmark_offset` on the catalog cursor;
  - `GetTypeInfo` arms in `request_name` (`mod.rs:1831`),
    `unimplemented_reply` (`:1875`, `SQLGetTypeInfo`), and
    `page_bounds_violation` (`:2952`).
- **Samples.** The Rust sample (in the function PR, per the sample
  follow-up split) advertises `supports_type_info` and dispatches
  `get_type_info` to a backend table consistent with its own `SQLColumns`
  `TYPE_NAME` output. The proto change regenerates the C# and Java bindings,
  so the Java sample's exhaustive `GrpcService.governedOperation` switch and
  `buildContext`, and the C# sample's `GovernedOperation`/`BuildContext`,
  receive the minimal `get_type_info` arms in Slice 1 (compile/authorization
  parity); the full C# and Java handlers and their capability advertisement
  follow the standard `sample-csharp-<fn>` and `sample-java-<fn>` tasks. A
  sample that does not implement the request does not advertise the bit.
- **Tests.** SDK conformance covers both capability states:
  - fallback (withheld bit): the host-local 18-row table, unchanged;
  - sidecar-backed (mock default): the version-family table under ODBC 3.x
    and ODBC 2.x, with a sidecar-backed test proving `SQLGetTypeInfo`
    `DATA_TYPE` matches `SQLColumns` `DATA_TYPE` under ODBC 2.x; a distinct
    table with a driver-specific code; valid-unsupported codes (101, -80,
    144, 6, -6) as empty results and 9999 as `HY004`; backend failure;
    missing `Result`; malformed page; multi-page `fetch`; metadata via the
    IRD; static cursor and bookmarks; open cursor `24000`; prepared-state
    clearing on success and preservation on a backend rejection; clearing on
    a malformed success reply, timeout, or a cancel (both a locally tripped
    cancel and an in-flight cancel answered `HY008`); null/stale/disconnected
    handles; `SUCCESS_WITH_INFO`.
  - Existing tests that assume the call is host-local are revised:
    `test-harness/tests/catalog_call_template.rs:1361` ("`get_type_info` is
    host-local and must not send a request") keeps the template/preamble
    assertions but allows the capability-gated request;
    `test-harness/tests/statement_get_type_info.rs` (fallback assertions on
    the withheld bit; sidecar-backed assertions on the default mock);
    `test-harness/tests/statement_catalog_type_names.rs` (the parity check
    for the default mock's version-family table and the fallback's 18 rows);
    `test-harness/tests/statement_static_cursor.rs:566-620`
    (`static_host_catalog_is_served_locally`, withheld bit or sidecar
    counterpart); `test-harness/tests/statement_bookmarks.rs:393-459`
    (`host_local_catalog_pages_carry_bookmarks`, withheld bit plus a
    sidecar-backed bookmark test);
    `test-harness/tests/stmt_state_conformance.rs:1779`
    (`get_type_info_resets_the_catalog_state`, sidecar path);
    `test-harness/tests/domain_types.rs:2618-2628` (the `type_info.rs` source
    scan, kept while the fallback exists);
    `test-harness/src/function_baseline_replay/`
    (`call_attribution`) and `test-harness/tests/grpc_conformance.rs:1634`
    (the call is no longer unconditionally host-local);
    `sdk/abi-tests/tests/catalog_type_info.rs` (withheld bit for the
    host-local assertions plus a sidecar-backed ABI check);
    `tools/client-simulator/tests/replay_catalog.rs` (the mock-backed
    catalog replay).
  - The `max_bytes` test helper in `sdk/src/odbc/ffi/catalog.rs:850-864`
    (which matches every catalog request body and panics on an unexpected
    one) gains the `GetTypeInfoRequest` arm.
  - A parity test compares the mock's default type-info table (per effective
    ODBC version) and valid-type set with the host table while the fallback
    exists.
  - Proto pinned-byte tests in `crates/flex-odbc-proto/tests/wire.rs` cover
    the new request and hello fields, and the schema compatibility guard
    (`PROTO_COMPAT_BASE=main; cargo test -q -p flex-odbc-proto --test
    schema_compat`) must pass.
  - Exhaustive struct literals gain the new field: `HelloRequest`
    (`sdk/src/ipc/grpc.rs:1332`, `crates/flex-odbc-server/src/tests.rs:299`)
    and `HelloResponse` (`sdk/src/ipc/grpc.rs:1361`,
    `sdk/src/odbc/connect.rs:845`, `sdk/src/odbc/ffi/cancel.rs:453`,
    `sdk/src/odbc/ffi/env.rs:594`, `:651`, `:846`,
    `tools/perf/src/mock/server.rs:343`,
    `test-harness/src/grpc_conformance.rs:616`, `:675`, the mock, and the
    samples). `SidecarCapabilities` literals use `..Default::default()` and
    need no edit; the struct and `From<&HelloResponse>` add the field.
- **Docs.** `docs/developer/sidecar-guide.md` §5 (capability negotiation) and
  §6 (request/response contract table and paging rules);
  `docs/developer/conformance-matrix.md`; `docs/test-specs/phase-4/sql-get-type-info.md`
  (the contract note added by this ADR task),
  `docs/test-specs/phase-5/sql-get-type-info-w.md` (the wide form shares the
  path), and `docs/test-specs/phase-10/type-binding-conformance.md` (2.7,
  2.8, and 2.10 marked as fallback-only; the sidecar-backed expectations
  follow decision 4). The wire-protocol and ODBC-behavior rule updates are
  delivered as an
  operator-applied draft under `docs/archive/agent-changes/` if the implementation
  lane cannot write `.claude/`.

## 8. Staged implementation slices

- **Slice 0 — this task (docs only).** ADR 0026, its grill notes, and the
  phase-4 spec revision. No proto, SDK, mock, sample, or baseline change.
- **Slice 1 — wire, host branch, server SDK, mock, Rust sample, compile
  arms, tests, docs.** One implementation task and one PR: the shared files
  (`proto/driver.proto`, `proto/statement.proto`, `sdk/src/sidecar.rs`,
  `sdk/src/session.rs`, the mock, the Rust sample) change once (D2). It adds
  the fields and capability bits, the capability-gated host branch with the
  unchanged fallback and the state rules in decision 5, the unmapped install,
  the server SDK classification/authorization, the mock handler, the Rust
  sample handler, the minimal C#/Java compile/authorization arms, the tests
  above, and the docs. The fallback stays until the removal criterion is met.
- **Slice 2 — fallback removal (later, deferred).** The removal criterion
  follows ADR 0017's accepted stage-2 precedent and ADR 0022's concrete
  supported-sidecar set: the mock, the three samples, and any documented
  out-of-tree sidecar. When no supported sidecar predates `get_type_info`
  (field 44), the project owner decides to remove the fallback; make
  `get_type_info` unconditional, remove the host-local `type_info::BASIC`
  table and the host-side `is_valid_sql_type` validation, and reserve
  `HelloRequest` field 13 and `HelloResponse` field 18 without reuse. After
  removal, a sidecar that predates field 44 would receive `get_type_info` and
  fail the call (unknown-field/protocol error, surfaced as `HY000`/`08S01`),
  so removal waits until the owner confirms no supported sidecar is older
  than the field. Until then the fallback and the capability bit stay.

## Follow-ups

- The owner approves this ADR and moves Status to `Accepted`; any grill
  challenge left `open` is reported with its owner question.
- The Slice 1 implementation task is queued separately; it is not part of
  this docs-only task. The C# and Java sample handlers follow as the standard
  `sample-csharp-sqlgettypeinfo` / `sample-java-sqlgettypeinfo` tasks.
- The lane-2 docs task closes `DEF-2026-12-17-sqlgettypeinfo-is-host-only-a-backend-s`
  when the ADR is accepted; this task does not edit `docs/tracking/items/`
  or `docs/tracking/items/2026-12/`.
- Slice 2 (fallback removal) is tracked after every supported sidecar
  advertises the capability and the owner decides.
