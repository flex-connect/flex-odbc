# ADR 0041 notes — Scrollable cursor concurrency: keyset-driven, dynamic, and mixed cursors, row identity/version, and updatable-cursor simulation

Companion notes for [ADR 0041](../0041-scrollable-cursor-concurrency.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## 10. Implementation follow-up

This task is docs-only: it writes this ADR, the grill notes, the phase-9 spec
update (the task's fixture commit), and resolves the two DEF entries by design
(the task's implemented commit). Implementation is separate queued work:

1. **Host + wire + mock (Slice 1).** Proto fields and enums; the two hello
   bits; capability plumbing in `crates/flex-odbc-server/src/capability.rs`,
   `router.rs` (`hello()`), and `tests.rs`, plus the exhaustive hello literals
   in `sdk/src/sidecar.rs`, `sdk/src/ipc/grpc.rs`, and any test/helper literal
   (`SidecarCapabilities`, `HelloResponse`); the new ODBC constants in
   `sdk/src/odbc/mod.rs` (`SQL_SO_KEYSET_DRIVEN`/`DYNAMIC`/`MIXED`,
   `SQL_SCCO_OPT_ROWVER`/`OPT_VALUES`,
   `SQL_CA2_OPT_ROWVER_CONCURRENCY`/`OPT_VALUES_CONCURRENCY`,
   `SQL_CA2_SENSITIVITY_ADDITIONS`/`DELETIONS`/`UPDATES`,
   `SQL_SS_UPDATES`, `SQL_SS_DELETIONS`, `SQL_CA2_SIMULATE_UNIQUE`,
   `SQL_SC_NON_UNIQUE`/`TRY_UNIQUE`/`UNIQUE`, and the `SQL_CA1_POS_*`/
   `LOCK_NO_CHANGE` bits where absent); `CursorType`/`CursorCapabilities`/
   `StatementAttributes` (types, implied changes, substitution, `MAX_KEYSET_SIZE`,
   `HY107`, `SQL_ATTR_SIMULATE_CURSOR` host-owned and in `owns()`, the
   static+LOCK sensitivity correction, `INSENSITIVE` setting `READ_ONLY`, the
   `keyset_size == 0` open-cursor guard); the live fetch engine and status
   mapping; `SetPosRequest` key addressing and conditional concurrency
   (`01001`); `SQLGetInfo` values; the mock sidecar's live mode (in-memory
   keys/versions/keysets), its `SIMULATE_CURSOR` branch (now unreachable from a
   new host) and capability literal; conformance tests plus the phase-9 spec
   scenarios; the phase-5 `sql-attributes.md` and phase-11
   `server-sdk-router.md` expectations affected by the corrections.
2. **Samples (Slice 2).** Rust, C#, and Java sample sidecars: row keys and
   versions, keyset/dynamic/mixed over their in-memory data, conditional
   `SetPos`, and the new hello bit; cross-implementation tests.
3. **Static+LOCK correction tests (Slice 3).** Update every existing test and
   spec expectation that changes: `INSENSITIVE` with `SQL_CONCUR_LOCK` reads
   back `UNSPECIFIED` on sidecars that keep LOCK (static + 6 + 11 or live +
   11; incapable sidecars keep `INSENSITIVE` on the read-only substitute);
   `SQL_ATTR_CURSOR_SENSITIVITY = INSENSITIVE` resets concurrency to
   `READ_ONLY`; static `ATTRIBUTES1` includes `SQL_CA1_POS_POSITION` with
   static support; `SQL_ATTR_SIMULATE_CURSOR` succeeds on 6 + 11 sidecars;
   `SQL_ATTR_KEYSET_SIZE = 0` on an open cursor keeps the installed size.
4. **Docs.** `docs/developer/sidecar-guide.md` capability table and cursor
   sections, `docs/developer/odbc-support.md`,
   `docs/developer/conformance-matrix.md`, and the phase-9 spec's
   permanent-deviation notes once the capability is implemented. Lanes cannot
   edit `.claude/`; Slice 4 prepares operator-applied drafts under
   `docs/archive/agent-changes/` for the wire rule (new capability bits and field
   shapes) and the ODBC behavior rule (cursor attributes, sensitivity matrix,
   SQLGetInfo values), following `docs/archive/agent-changes/bulk-operations-wire-rule.md`.

The phase-9 spec update in this PR states the capability-gated behavior and
names these slices; it does not change any shipped expectation for a sidecar
without `supports_live_cursors` beyond the corrections listed in section 11.

## Implementation status

Design only (Status Proposed). No host, mock, sample, or proto code changes in
this PR. The task's fixture commit updates the phase-9 spec
(`sql-fetch-scroll.md`, `sqlsetpos.md`) with the capability-gated expectations
and the follow-up slices; the task's implemented commit adds this ADR, the
grill notes, and the `docs/tracking/items/` resolution.
