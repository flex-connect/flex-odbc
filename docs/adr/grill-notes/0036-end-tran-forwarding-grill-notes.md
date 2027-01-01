# ADR 0036 grill notes

Review record, not normative. The durable decisions belong in the ADR.

Date: 2026-12-22. Scope: design only; no implementation was assessed.

## Method

Three independent read-only reviewers, one per lens, reviewed the draft ADR
against the Microsoft ODBC 3.5 reference, the repository at `0618543d`, and the
phase-5 `sql-end-tran.md` spec:

- reference — verified every normative ODBC claim and SQLSTATE (SQLEndTran,
  SQLSetConnectAttr, SQLDisconnect, SQLGetInfo) against the reference pages;
- code-impact — verified every file, field number, literal, guard test, and
  claim about current host/mock/sample behavior against the code;
- adversarial — attacked the capability negotiation, the autocommit mirror,
  the disconnect exception, ENV fan-out semantics, and the deferred slices.

One counter-round: the architect answered every challenge, the same three
agents conceded or defended with new evidence, and the architect resolved the
one new challenge raised in the counter-round (G29). The ADR and the phase-5
spec carry the accepted amendments.

Revision 2026-12-29 (CMP002-autocommit-endtran-txn-capable, task `c4-2-end-tran-gate`): the owner decision
moved the transaction gate from `HelloResponse.supports_transactions` (bit 23)
to the sidecar's `SQL_TXN_CAPABLE` answer (`supports_txn_capable`, bit 19) and
replaced the host-local `HYC00` refusal with a host-local `01S02` ON
substitution. The same three lenses (reference, code-impact, adversarial)
re-reviewed the revised ADR against the CMP002-autocommit-endtran-txn-capable finding and the code;
rows G30–G35 are the revision challenges.

## Outcome

29 challenges: 29 resolved, 0 partial, 0 open.

Revision 2026-12-29: 6 further challenges (G30–G35): 6 resolved, 0 partial,
0 open. The largest amendments: the `SQL_TXN_CAPABLE` value decides the host
gate and bit 23 is wire-compatibility only (G32); a sidecar reporting
`SQL_TC_NONE` (or withholding bit 19) gets the autocommit-only host gate —
`SQL_AUTOCOMMIT_OFF` answers `01S02` and stays ON with no 102 frame, the
getter answers ON locally, and `SQLEndTran` is a no-op (G30); pre-connect 102
is recorded and resolved at connect only when recorded (G31); query and
transport failures map through the existing error paths without leaking a
connected DBC (G33); the gate applies only with a sidecar session (G34); and
the mock, docs, and tests move to the value gate (G35).

The largest amendments: the execution capability is bit 23 alone with a
host-local `HYC00` gate on `SQL_AUTOCOMMIT_OFF` and a bidirectional sidecar
contract (G2); the autocommit mirror is tri-state (`On`/`Off`/`Unknown`) and
routes conservatively after an outcome-unknown failure (G1); `SQLEndTran`
gains the `SQL_NEED_DATA` `HY010` gate (G6, G20), a `HY008` cancel row (G4,
G21), and `08007` on transport failure (G19); the ENV fan-out stops a
transport failure per session and records the stop-on-timeout deviation (G5,
G27); and the Slice 1 file list, guard tests, and sample arms are complete
(G8, G11–G14). The InfoTypes 26/72 SQL-92 Entry deviation is narrowed and
recorded, closed by Slice 3 (G7, G23, G24).

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | adversarial | The read-only mirror drifts when a `SQL_ATTR_AUTOCOMMIT` set times out, is cancelled, or fails in transport: the sidecar may have applied OFF while the mirror stays ON, so `SQLEndTran` no-ops and `SQLDisconnect` takes the notification path. | resolved — mirror is tri-state (`On`/`Off`/`Unknown`); outcome-unknown failures set `Unknown`; `Unknown` forwards `end_tran` and uses the observing disconnect path; transport shutdown/reopen resets to `On`. | Section 3 mirror rules and staleness sentence; section 4/5 routing; spec conflicts. |
| G2 | adversarial | A bit-23-without-bit-19 sidecar is treated as not capable, but raw `SQL_AUTOCOMMIT_OFF` forward still enters manual commit with a no-op `SQLEndTran`; a bit-19-only sidecar can report non-`NONE` while `SQLEndTran` no-ops. | resolved — execution capability is bit 23 alone, bit 19 stays reporting-only, sidecar contract is bidirectional, and the host refuses `SQL_AUTOCOMMIT_OFF` locally with `HYC00` (no request) when bit 23 is absent. | Section 1 reconciliation and gate; section 3; section 9 table; spec forwarding contract. |
| G3 | adversarial | The observing `SQLDisconnect` path is blocking and can wait behind another connection's in-flight request or return `HYT01` where the notification path returns `SQL_SUCCESS`. | resolved — accepted as the deliberate cost of observing `25000`; stated explicitly. | Section 5 first bullet; spec `SQLDisconnect` paragraph and conflicts. |
| G4 | adversarial | A forwarded `end_tran` is a connection-scoped cancel target: `SQLCancelHandle(dbc)` returns `HY008`, which the reply table omitted and the spec said was never produced. | resolved — `HY008` reply row (transaction outcome unknown, mirror unchanged); ENV continues on a per-connection cancel; spec scope narrowed to shipped-only. | Section 4 reply table and ENV bullets; spec reply table, scenarios, conflicts. |
| G5 | adversarial | Stopping the ENV fan-out on a transport failure is wrong for a multi-session environment (sessions keyed by location); other sessions are healthy. | resolved — only DBCs bound to the failed session are marked failed (each gets `08007` without a request); other sessions continue. | Section 4 ENV transport bullet; spec ENV scope; scenario `end_tran_forward_env_transport_per_session`. |
| G6 | adversarial | `SQLEndTran` has no `SQL_NEED_DATA` `HY010` gate, though the reference's `HY010` row names it and the host gates `SQLDisconnect`/`SQLSetConnectAttr`. | resolved — validation step 6 on both layers (DBC `HY010` before any request); ENV counts a need-data connection as a per-connection `HY010` failure and continues. | Section 4 validation order and ENV bullets; spec validation order, shipped and forwarding scenarios, conflicts. |
| G7 | adversarial | Slice 1 ships a capable driver reporting `SQL_SC_SQL92_ENTRY` and `SQL_TXN_CAPABLE` 1–4 while InfoTypes 26/72 stay 0, which violates the SQL-92 Entry sentence for 72/26. | resolved — SQL-92 claim narrowed to the `SQL_TXN_CAPABLE` sentence; the 26/72 deviation recorded in ADR and spec; Slice 3 closes it (a Slice 1 fix would still miss `SQL_TXN_SERIALIZABLE`). | Section 6; Consequences recorded deviations; spec conflicts. |
| G8 | adversarial | Section 7 lists too few exhaustive `HelloRequest`/`HelloResponse` literals. | resolved — every literal listed (grpc.rs, connect.rs, cancel.rs, ffi/env.rs, server tests.rs, grpc_conformance.rs, tools/perf mock server.rs). | Section 7 host/server/tests bullets. |
| G9 | adversarial | Mock fixture names diverge from existing conventions and an unbounded hang keeps the data slot busy. | resolved — reuse shared `MOCK_SIDECAR_SQLSTATE`/`MESSAGE` and bounded `MOCK_SIDECAR_MODE=hang-end-tran`; keep `NO_DATA`/`UNEXPECTED` shape fixtures. | Section 7 mock `end_tran` bullet; spec test plan. |
| G10 | adversarial | The docs list omits the `.claude/rules/wire-protocol.md` envelope-entry update (and its list already misses `get_type_info = 44`). | resolved — operator-applied wire-protocol draft adds `end_tran = 45` and corrects `get_type_info = 44`. | Section 7 docs bullet; Follow-ups. |
| G11 | code-impact | Adding fields 17/23 breaks exhaustive hello literals beyond those listed (grpc.rs, connect.rs, cancel.rs, ffi/env.rs, server tests.rs, grpc_conformance.rs, tools/perf mock). | resolved — full literal list added to section 7 and Slice 1. | Section 7 host/server/tests bullets; Slice 1. |
| G12 | code-impact | `server_operation_enum` hard-codes the governed set and counts (35/24/11), and the C#/Java samples have governed maps and context switches that must classify `EndTran`. | resolved — guard test updated (36/25/11); both samples map `EndTran` to `end_tran`, add the connection-id arm, and answer `HYC00` in Slice 1 (Java H2 behavior in Slice 2). | Section 7 tests and samples bullets; Slice 1. |
| G13 | code-impact | The Rust sample controller's `match request.body` is exhaustive with no wildcard. | resolved — adds an `EndTran` arm returning `HYC00`, like `Enumerate`. | Section 7 samples bullet. |
| G14 | code-impact | `operation_governed_partition_is_24_and_11` hard-codes the operation list and 24/11/35 asserts. | resolved — list gains `EndTran`, asserts become 25 governed / 11 exempt / 36 names, test renamed. | Section 7 proto-crate bullet. |
| G15 | code-impact | Section 4 compares `request_with_refresh` to the attribute pass-through (which uses `request_with_connection`), and section 5 leaves the disconnect helper unnamed. | resolved — `end_tran` uses `request_with_refresh`; observing disconnect uses `request_with_connection` (no `28000` retry; `28000` follows `01002`); comparison removed. | Section 4 forward path; section 5 first bullet. |
| G16 | code-impact | The mirror reset list names sidecar shutdown, but `shutdown_on` never touches connections; a transparent reopen re-allocates autocommit-ON with no transaction. | resolved — reset in `restore_connections_on`; reopen loses the transaction and reverts to `On`; no reset in `shutdown_on`. | Section 3 reset bullet; spec autocommit mirror paragraph. |
| G17 | code-impact | The reply table did not match shared `map_reply` (`NO_DATA` returns `SQL_NO_DATA`; `status = SUCCESS` with `success = false` returns `SQL_SUCCESS`). | resolved — `SQLEndTran` uses a dedicated mapping: `ERROR` or `success = false` is `SQL_ERROR`, `NO_DATA` is `HY000`; `response.rs` added to the host list. | Section 4 mapping paragraph and table; section 7 host bullet; spec reply table. |
| G18 | code-impact | Stale line references in the ADR (end_tran functions, info.rs, Rust sample literal). | resolved — corrected to `connection.rs:412`, `env.rs:1130`, `info.rs:844`, `response_factory.rs:221`. | Context and section 7. |
| G19 | reference | A transport failure during `SQLEndTran` maps to `08S01`, but the reference's `08007` row is exactly the DBC-scope connection failure during transaction; `25S01`–`25S03` are global-transaction rows. | resolved — transport failure maps to `08007`; the host synthesizes no `25S01`–`25S03` (sidecar values pass through); spec updated. | Section 4 reply table, ENV bullets, deviations; spec conflicts and outcomes. |
| G20 | reference | The validation order omits the reference's `HY010` `SQL_NEED_DATA` clause, which the host already enforces for `SQLDisconnect` and `SQLSetConnectAttr`. | resolved — step 6 added to both layers; ENV per-connection `HY010` failure; spec "not produced" list updated. | Section 4 validation order; spec validation order and scenarios. |
| G21 | reference | The forward path can be cancelled (`HY008`) but the reply table and spec said `HY008` is never produced and that `SQLCancelHandle` is never honored. | resolved — `HY008` row added; ENV continues; spec corrected (shipped path sends no request; forward path can return `HY008`). | Section 4 reply table and ENV bullets; spec. |
| G22 | reference | The `SQLDisconnect` `25000` sentence was paraphrased rather than quoted verbatim. | resolved — the Comments sentence is quoted verbatim and the sidecar contract uses "incomplete transaction (not committed or rolled back with `SQLEndTran`)". | Context and section 3/5; spec companion facts and disconnect paragraph. |
| G23 | reference | "With a transaction-capable sidecar the reference's SQL-92 rule is satisfied" overstates: SQL-92 Entry also requires 72 to include `SQL_TXN_SERIALIZABLE` and 26 to be a supported level. | resolved — claim narrowed to the `SQL_TXN_CAPABLE` sentence; the 26/72 requirement is recorded as unmet until Slice 3; with 72 = 0 no valid isolation value is discoverable. | Section 6; Consequences deviations; spec conflicts. |
| G24 | reference | `SQL_DEFAULT_TXN_ISOLATION` (26) and `SQL_TXN_ISOLATION_OPTION` (72) are called host-owned defaults, but they are connection-required and need an open connection. | resolved — described as connection-required reference defaults (0) that require an open connection (`08003` before connect); Slice 3 makes them capability-aware or forwarded. | Context and section 6; spec conflicts. |
| G25 | reference | The ADR relies on `HYT01` without noting the reference conflict: the `SQL_ATTR_CONNECTION_TIMEOUT` description says `HYT00`. | resolved — conflict recorded; the function-specific `SQLEndTran`/`SQLDisconnect` `HYT01` row wins, consistent with the existing `SQLDisconnect` rule. | Context connection-timeout bullet; section 4; spec companion facts and conflicts. |
| G26 | reference | The mock's `HYC00` for unsupported isolation levels versus `HY024` for invalid values was not justified; the reply said the mock returned `HYC00` for both. | resolved — the mock already answers `HY024` for an out-of-set value and `HYC00` for the three defined unsupported levels; policy recorded and Slice 3 aligns InfoType 72 discovery. | Section 6; spec conflicts. |
| G27 | reference | The ENV fan-out stop on a per-connection timeout contradicts the reference's "attempt ... on all connections" and is a recorded deviation, not just a host choice. | resolved — recorded as a deviation in ADR and spec (per-request timeout, latency bound); transport stop is per session and other sessions continue. | Section 4 ENV bullets; Consequences deviations; spec conflicts. |
| G28 | reference | The spec gave the wrong reason for no suspended state (no asynchronous execution); the reference condition is driver ODBC version 3.8 or later. | resolved — reason corrected: the host advertises `SQL_DRIVER_ODBC_VER` `"03.50"`, below the 3.8 threshold; no async mode either. | Spec argument rules and conflicts. |
| G29 | adversarial | New in the counter-round: the pre-connect `SQL_AUTOCOMMIT_OFF` gate description contradicted today's behavior — before connect the host forwards using the default session, so an old sidecar returns `HYC00` at set time rather than at connect replay. | resolved — the local gate applies at set time in both connected and pre-connect states using the effective session (default before connect, bound after), after the config-failure checks; if the default session is capable but the bound session at connect is not, replay rejects the recorded OFF with `HYC00`. | Section 1 gate bullet; section 3 ownership; spec local-gate paragraph and scenario `end_tran_forward_autocommit_off_gate_pre_connect`. |
| G30 | reference | Refusing `SQL_AUTOCOMMIT_OFF` with `HYC00` on a `SQL_TC_NONE` sidecar contradicts the reference's `01S02` substitution permission and breaks clients (pyodbc) that default to autocommit OFF and treat a set failure as connect failure. | resolved — the host substitutes ON with `SQL_SUCCESS_WITH_INFO`/`01S02`, keeps the mirror ON, sends no 102 frame, and the getter answers ON locally; `SQLEndTran` is a no-op with no request. | Section 1 gate, section 3 ownership; Alternatives; CMP002-autocommit-endtran-txn-capable scenarios. |
| G31 | adversarial | A pre-connect `SQL_AUTOCOMMIT_OFF` cannot be classified until the bound session's capability is known, and an unconditional InfoType 46 query at connect would add a frame to every connect default. | resolved — a pre-connect 0/1 set validates (`HY024` else) and records the attribute with no frame; connect queries `SQL_TXN_CAPABLE` only when a 102 was recorded, then `SQL_TC_NONE` drops it (mirror ON, no frame, no warning) and 1–4 replays it after GetInfo. | Section 1 pre-connect and replay rules; section 3 replay; `connect.rs` tests. |
| G32 | adversarial | With bit 23 as the gate, a bit-19-only sidecar reported `SQL_TXN_CAPABLE` 1–4 while `SQLEndTran` no-oped; with bit 19 only, a `SQL_TC_NONE` connection still forwarded autocommit OFF and manual commit. | resolved — `SQL_TXN_CAPABLE` 1–4 decides forwarding for both autocommit and `SQLEndTran`, 0 (or withheld bit 19) is the host-local autocommit-only gate; bit 23 and request bit 17 remain for wire compatibility only. | Section 1 reconciliation; section 4 gate; section 9 table. |
| G33 | code-impact | InfoType 46 can fail after connect replay or during `SQLEndTran`; the ADR did not say how query failures map or how an ENV fan-out treats them without leaking a connected DBC. | resolved — a query failure posts through `post_info_error` and fails connect (tearing down with `terminate_browse_binding`), sets `Unknown` on transport; ENV posts, records the failure, and continues; a transport failure finishes that session with `08007`. | Section 1 replay, section 4 reply and ENV bullets; `info.rs`, `connect.rs`, `env.rs` tests. |
| G34 | code-impact | The host-local gate must not mask the host-only configuration-failure environment (`IM002`/`IM001`), and out-of-range values need a host-local error. | resolved — the gate runs only with a sidecar session (`has_sidecar_session`); an autocommit value other than 0/1 is `HY024`; host-only environments keep their existing `08S01` mapping. | Section 1 gate, section 3 ownership; `ffi/connection.rs` tests. |
| G35 | code-impact | The mock, conformance harness, ABI steps, docs, and the stale bit-23 comment describe bit 23 as the execution gate. | resolved — mock default `SQL_TXN_CAPABLE` 0, `MOCK_SIDECAR_TXN_CAPABLE` and `MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE` fixtures, transaction mode keeps DML, and the developer docs, compliance status, and ADR follow the value gate. | Section 7 mock/tests/docs; `sidecar-guide`, `odbc-support`, `conformance-matrix`, `CMP002-autocommit-endtran-txn-capable` tracking. |
