# ADR 0002 grill notes

Review record, not normative. The durable decisions belong in the ADR.

Date: 2026-12-24. Scope: the §8 amendment (statement-level asynchronous
execution is host-local); no implementation was assessed beyond verifying the
amendment against the tree.

## Method

Three independent read-only reviewers, one per lens:
- reference — checked §8 against the ODBC reference pages (`SQL_ATTR_ASYNC_ENABLE`, `SQLCompleteAsync`, `SQLCancel`, `SQLCancelHandle`, `SQLGetInfo`, the polling page) and the repo rules.
- code-impact — checked §8 against `sdk/src/odbc/async_exec.rs`, `sdk/src/odbc/ffi/complete_async.rs`, `sdk/src/odbc/handles/statement.rs`, `sdk/src/odbc/handles/connection.rs`, `sdk/src/session.rs`, and the phase-5 spec.
- adversarial — attacked the process, the header, the serialization and cancellation claims, and the deviations.

One counter-round; the architect resolved every challenge. The amendment is an
owner-directed in-place amendment of ADR 0002 §8 (the owner-queued task
`sql-attr-metadata-id-async-adr-closeout` directs amending §8 and removing the
out-of-scope statement); the Status line records the amendment and that no
other section changes.

## Outcome

28 challenges: 28 resolved, 0 partial, 0 open.

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | adversarial | In-place rewrite of an accepted decision violates the ADR process; the header claims "no other decision changes" while §8 itself changes. | resolved — the owner-queued task explicitly directs amending §8 in place; the Status line is reworded to "no other section changes" and these notes record the owner-directed in-place amendment. | Status; §8; Method |
| G2 | adversarial | The Grill line cites `0002-ipc-concurrency-cancellation-grill-notes.md`, which does not exist yet. | resolved — the notes file is written after the counter-round as part of this task; the link is intentional. | Grill line; this file |
| G3 | adversarial | "Wire impact: none" is false for the ADR as a whole: §4 added `CancelRequest`/`CancelResponse`, the `supports_cancel` hello bits, and the `Request`/`Response` body field 30. | resolved — the header states the §4 wire impact and that the 2026-12-24 §8 amendment adds none. | Wire impact |
| G4 | adversarial | §8 says any allowed call that would need the occupied data round-trip slot is `HY010`, but an allowed call on another connection queues on the slot. | resolved — the sentence is scoped to the in-flight connection; other connections serialize through the slot. | §8 |
| G5 | adversarial | §8 records the per-connection `HY010` gate but not that it deviates from the reference prose and example. | resolved — recorded as a documented deviation; the spec's prose/example claim is corrected. | §8 deviations; phase-5 spec |
| G6 | adversarial | §8 says the operation "validates synchronously, then runs its existing sidecar request on a host worker thread", but the body runs in a probe, unwinds, and reruns in the worker. | resolved — §8 describes the probe/rerun mechanism and the idempotent pre-request side-effect rule. | §8 |
| G7 | adversarial | An abandoned async operation wedges the connection: the in-flight record stays until polled, and `SQLCancel` does not clear it. | resolved — §8 records that the gate clears only when the application retrieves the final return code (poll or `SQLCompleteAsync`); `SQLCancel` alone does not clear it. | §8 |
| G8 | adversarial | §8 includes `SQLCompleteAsync` without recording that the reference says it is ODBC 3.8 and only implemented in the Driver Manager, beyond the 3.5 target. | resolved — recorded as a documented deviation (3.8-vs-3.5 conformance gap; direct-FFI/ABI rationale). | §8 deviations |
| G9 | adversarial | The "(section 5)" cross-reference for out-of-band cancel is wrong; cancellation is §4. | resolved — corrected to section 4. | §8 |
| G10 | adversarial | §8 says the completed operation reports `HY008` unconditionally; §4 says only when the cancel wins. | resolved — "reports `SQL_ERROR`/`HY008` when the cancel wins". | §8 |
| G11 | adversarial | The header uses a non-standard "Amended by:" field for an in-place amendment. | resolved — the pre-amendment header already carried `Amended by: 0007`, and the task requires updating the amended-by line; the existing convention is kept. | none (header convention) |
| G12 | adversarial | §8 says notification mode is not implemented but does not record the reference's `S1118` for `SQL_ATTR_ASYNC_STMT_EVENT`. | resolved — §8 records that the event attributes are forwarded and rejected as unknown (`HY092`) rather than `S1118`, and the DM-only/connection-level attributes are out of scope. | §8 deviations |
| G13 | reference | The per-connection `HY010` gate blocks other statements on the same connection, but the reference explicitly allows them. | resolved — recorded as a deliberate stricter deviation; the spec's prose/example claim is corrected. | §8 deviations; phase-5 spec |
| G14 | reference | The allowed list includes `SQLGetInfo`, `SQLNativeSql`, `SQLDataSources`, and `SQLDrivers`, while the reference's own example marks `SQLGetInfo(hdbc1)` `HY010`. | resolved — recorded the reference's internal inconsistency and flex's resolution (host-local allowed calls succeed; wire-needing allowed calls `HY010`) as a documented deviation. | §8 deviations |
| G15 | reference | `SQLSetStmtAttr` says the statement `SQL_ATTR_ASYNC_ENABLE` is read-only for statement-level drivers and equals the connection value at allocation time, while the polling page says to set it with `SQLSetStmtAttr`. | resolved — recorded the conflict and the chosen statement-override/connection-default resolution as a documented deviation. | §8 deviations |
| G16 | reference | Flex accepts connection-scope `SQL_ATTR_ASYNC_ENABLE` at any time, while the reference says it must be set before there is an active statement. | resolved — recorded the deviation (accepted at any time as a statement default). | §8 deviations |
| G17 | reference | `SQLCompleteAsync` is ODBC 3.8 and DM-only in the reference, while the repo conformance target is ODBC 3.5. | resolved — recorded the reference statement, the direct-FFI/ABI rationale, and the 3.8-vs-3.5 conformance gap. | §8 deviations |
| G18 | reference | §8 does not record the reference-mandated `S1118` for the notification event attributes or that the callback/context attributes are DM-only. | resolved — recorded the forwarded `HY092` behavior and the DM-only/connection-level attributes as out of scope. | §8 deviations |
| G19 | reference | The reference says `SQLCancel` on an async function clears the canceled function's diagnostic records and posts its own; the repo rule leaves the original operation's records in place. | resolved — recorded the reference rule and the deviation (the original operation keeps its records and owns `HY008`). | §8 deviations |
| G20 | reference | The repo rule still says the sidecar owns async enable and "async on is `HYC00`". | resolved — out of scope for this ADR: the lane cannot write `.claude/`; already tracked as `DEF-2026-12-23-claude-rules-odbc-behavior-sql-attr-max-length` in `docs/deferred/open.md` with a draft. | none (tracked DEF) |
| G21 | reference | §8 says "reports `HY008`" rather than `SQL_ERROR`/`HY008`, and does not record `HY018` (server declined cancel). | resolved — §8 states `SQL_ERROR`/`HY008` and records `HY018` as not implemented. | §8; §8 deviations |
| G22 | reference | §8 does not record what `SQLGetInfo(SQL_MAX_ASYNC_CONCURRENT_STATEMENTS)` returns. | resolved — §8 records that `SQLGetInfo(10022)` returns the reference default 0 while the single data slot serializes in-flight async work and the per-connection gate allows one in-flight async operation per connection. | §8 deviations |
| G23 | code-impact | Header `Wire impact: none` is inaccurate for the ADR as a whole: §4 adds `CancelRequest`/`CancelResponse`, the `supports_cancel` hello bits, and the `Request`/`Response` body field 30. | resolved — the header states the §4 wire impact and that the §8 amendment adds none. | Wire impact |
| G24 | code-impact | The Grill and Amended-by lines link to a notes file that does not exist. | resolved — the notes file is written after the counter-round as part of this task. | this file |
| G25 | code-impact | §8 says the worker takes the per-environment slot, but the slot is per-session and an environment can hold multiple sessions. | resolved — §8 says "the DBC's bound session's single data round-trip slot (per-environment for the default session)". | §8 |
| G26 | code-impact | §8 does not name the async-capable set or the conditional/synchronous exceptions. | resolved — §8 names the set and the exceptions. | §8 |
| G27 | code-impact | §8 says every other operation on the in-flight statement or its connection is `HY010`, but descriptor entrypoints on the connection are not gated. | resolved — §8 qualifies the gate to statement and connection handles and notes descriptor entrypoints are host-local and not gated. | §8 |
| G28 | code-impact | §8 says the worker publishes the existing in-flight record but does not mention the statement-level async record. | resolved — §8 mentions the statement-level async record alongside the existing sidecar in-flight record. | §8 |

## Amendment 2026-12-30 (ADR 0044)

ADR 0044 amends ADR 0002 in place: the "host deadline as backstop" wording in
§5 and Consequences is qualified with "when the ODBC attribute sets one", and
the header's `Amended by` line names 0044. The amendment removes the transport
backstop that ADR 0007 §7 added and changes no other decision of this ADR; its
grill is `0044-odbc-deadlines-only-grill-notes.md` (17 challenges, 17
resolved). No separate grill was run for this wording change.
