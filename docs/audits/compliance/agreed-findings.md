# Agreed compliance findings

Update (2026-12-29): CMP002 is fixed by task `c4-2-end-tran-gate`. The host
asks the sidecar's `SQL_TXN_CAPABLE` and gates `SQL_ATTR_AUTOCOMMIT`,
`SQLGetConnectAttr(SQL_ATTR_AUTOCOMMIT)`, and `SQLEndTran` forwarding on its
value (ADR 0036 revised in place, still Proposed); `supports_transactions`
(bit 23) is wire-compatibility only. `docs/developer/odbc-support.md` and
`docs/developer/sidecar-guide.md` follow the revised ADR; the rule file
`.claude/rules/odbc-connect.md` is operator-applied.

Current state (2026-12-27): the recurring compliance audit re-verified the
2026-12-16 Grok intake (CMP001..CMP024) against base `2120401d` (HEAD `b1dc7d0c`,
branch `chore/audit-2026-12-26`). It minted **0 new findings** (no `CMP025` in that
run). Of the 24 prior findings: **7 closed this run** (CMP001, CMP005, CMP007, CMP017,
CMP018, CMP022, CMP023), **6 already fixed** in the prior ledger (CMP008..CMP012,
CMP014), **2 carried open** (CMP004, CMP015), **2 disputed at audit time**
(CMP002, CMP019; both decided 2026-12-27), **5
accepted by design** (CMP003, CMP006, CMP013, CMP021, CMP024), and **2 refuted**
(CMP016, CMP020). The 2026-12-27 Grok review reconciliation
(`.local/grok-reviews/04-odbc-compliance-review.md`, Pass 4 re-run at
`8bda09a2`) added **9 findings: CMP025 (High), CMP026–CMP030 (Medium), CMP031–CMP033 (Low)**;
CMP029–CMP033 were fixed between Grok's reviewed commit and the audit base.

- Counts: **2 carried open, 7 closed this run, 0 new, 2 disputed; 9
  Grok-reconciliation findings (CMP025–CMP033: 4 open, 5 fixed).**
- Owner decisions (2026-12-27): CMP002 — follow the ODBC standard: default
  autocommit ON; ask the sidecar `SQL_TXN_CAPABLE` before/after connection and
  use it; autocommit mode decides `SQLEndTran` behavior; agree with Grok
  2026-12-24 H1 option (1) (autocommit-only host gate: `01S02` and keep ON for
  OFF, getter locally, do not forward 102) but ask the sidecar
  `SQL_TXN_CAPABLE`. CMP019 — accept ADR 0029; update
  `.claude/rules/odbc-info.md:52-55`.
- Audit date: 2026-12-26; Grok reconciliation: 2026-12-27. Base commit:
  `2120401d` (`origin/main` at run time; HEAD `b1dc7d0c`, branch
  `chore/audit-2026-12-26`). Code is identical between base and HEAD
  (`git diff --stat 2120401d HEAD -- sdk proto crates samples test-harness` is
  empty).
- Inputs: `docs/compliance/compliance-map.md` (compliance-cartographer
  refresh) and `docs/compliance/compliance-review.md` (compliance-evaluator,
  prior-finding re-verification and cold-read candidates). Both are git-ignored
  snapshots; this file is the tracked deliverable. The Grok reconciliation
  input is `.local/grok-reviews/04-odbc-compliance-review.md`.
- Reconciliation: one cartographer counter-round re-verified the prior-finding
  statuses and the two disputed items in code (`file:line`). No new finding was
  raised, so no finding was accepted, rejected, withdrawn, or disputed this
  round beyond the two carried disputes. The optional second counter-round was
  not used. The 2026-12-27 Grok reconciliation re-verified every Grok-only
  finding at `b1dc7d0c`; see the reconciliation section at the end.
- Method: `.claude/skills/compliance-audit/SKILL.md`. Run it interactively with
  `/compliance-audit`, or unattended with `.\scripts\audit.ps1 -Kind
  compliance`, which snapshots the ledger, runs the audit, guards it against a
  lost prior ID, and commits the result after a pass; it never pushes.
- Line numbers below are at HEAD `b1dc7d0c` unless noted. The 2026-12-16
  round-4 sections keep their original line numbers as the historical record and
  carry a 2026-12-26 status line.
- This is a findings ledger, not a rewrite plan. Each accepted finding maps to
  one reviewable change through the normal tester → coder → reviewer roles.

## Run header (2026-12-26)

- Date: 2026-12-26
- Base commit: `2120401d85ac3275eb818d77638c3dcea6b4c1a3`
- Measured tree: HEAD `b1dc7d0c2a6e14cfcd1d2dc6c04d3d3ae758b6f8` (branch
  `chore/audit-2026-12-26`).
- Inputs: `docs/compliance/compliance-map.md` and
  `docs/compliance/compliance-review.md` (git-ignored snapshots).
- Counts: **2 carried open (CMP004, CMP015), 7 closed this run (CMP001, CMP005,
  CMP007, CMP017, CMP018, CMP022, CMP023), 0 new, 2 disputed (CMP002, CMP019).**
- Prior ledger: `docs/compliance/agreed-findings.md` (CMP001..CMP024). New IDs
  continue from `CMP025`; no round-4 ID is minted.
- Guard: `.\scripts\check-audit-deliverable.ps1 -Deliverable
  docs/compliance/agreed-findings.md -Prefix CMP -BaselineRef HEAD`.

## Prior findings status (2026-12-26)

| ID | Prior | Current | Evidence |
|---|---|---|---|
| CMP001 (H1) | ACCEPT (High), tasked | **fixed** | `sdk/src/odbc/ffi/connection.rs:1151-1223` (`disconnect_observing`) and `:1226-1330` (`SQLDisconnect`): a non-observing failed notice tears down locally and returns `SQL_SUCCESS_WITH_INFO`/`01002`; a timeout keeps the connection with `HYT01`; the observing `25000` path keeps the connection with `SQL_ERROR`; other observing failures tear down and return `01002` SWI. Prior evidence (teardown then `SQL_ERROR`) no longer holds. |
| CMP002 (H2) | Needs an ADR (High) | **fixed (2026-12-29, task c4-2-end-tran-gate)** | `sdk/src/odbc/info.rs` `txn_capable_value` reads the sidecar's `SQL_TXN_CAPABLE` (InfoType 46, bit 19) and `sdk/src/odbc/ffi/connection.rs` `gate_autocommit` implements the `SQL_TC_NONE` autocommit-only gate (`01S02`/ON, local getter, no 102 frame); `sdk/src/odbc/handles/connection.rs` and `handles/env.rs` `end_tran` forward only for capability 1–4; `sdk/src/odbc/connect.rs` records pre-connect 102 and replays it after connect. ADR 0036 revised in place (still Proposed); `docs/developer/odbc-support.md` and `sidecar-guide.md` updated. Prior evidence (host no-op, `HYC00` refusal, bit-23 gate) no longer holds. Rule `.claude/rules/odbc-connect.md` is operator-applied. |
| CMP003 (H3) | Accepted by design (Low) | **by-design** | `sdk/src/odbc/ffi/allocation.rs:92-99` (ENV `establish_sidecar` failure writes stderr and returns `SQL_ERROR`). Prior evidence holds; citation refreshed from `:34-49`. |
| CMP004 (H4) | Already tracked (Low) | **still open / already tracked** | `sdk/src/odbc/ffi/allocation.rs:199-219` `free_handle_impl` DBC path checks only live statements/descriptors then `dbc.release()`; no `connected` check. Prior evidence holds. |
| CMP005 (H5) | ACCEPT (Low), tasked | **fixed** | `sdk/src/odbc/ffi/allocation.rs:236-249` `SQLFreeHandle(STMT)` in need-data → `HY010`; `sdk/src/odbc/ffi/cancel.rs:144-147` `NoOperation` clears `data_at_execution` and discards streamed state; `need_data_gate`/`streamed_phase_gate`/`active_phase_gate` applied across entrypoints. Prior evidence (no gate) no longer holds. |
| CMP006 (H6) | Accepted by design (Low) | **by-design** | `sdk/src/odbc/ffi/allocation.rs:78-80` null output → `SQL_INVALID_HANDLE`; `sdk/src/odbc/handles/env.rs:310` preset `SQL_OV_ODBC3`; `sdk/src/odbc/ffi/env.rs:83-90` `HY024`. Prior evidence holds; citations refreshed. |
| CMP007 (D1) | ACCEPT (Low–Medium), Part 3 | **fixed** | `proto/diagnostic.proto:15-22` `Diagnostic` carries `native_error`/`row_number`/`column_number`/`class_origin`; repeated diagnostics on replies; `sdk/src/odbc/response.rs:159-160,208-222,244-245` use the diagnostics slice; `sdk/src/odbc/diag.rs:374-378` `DiagRecord::from_reply` carries `native_error`. Prior evidence (one diagnostic, native 0) no longer holds. |
| CMP008 (D2) | ACCEPT (Medium), resolved 2026-12-22 | **fixed** | `sdk/src/odbc/diag.rs:413-468` `sanitize_state`/`sanitize_record`; class matches severity; raw state appended. Prior evidence holds as resolved. |
| CMP009 (D3) | ACCEPT (Medium), resolved 2026-12-21 | **fixed** | `sdk/src/odbc/ffi/diagnostics.rs:281-700` implements `NUMBER`, `RETURNCODE`, `CURSOR_ROW_COUNT`, `ROW_COUNT`, `DYNAMIC_FUNCTION`, `DYNAMIC_FUNCTION_CODE`, `SQLSTATE`, `NATIVE`, `MESSAGE_TEXT`, `CLASS_ORIGIN`, `SUBCLASS_ORIGIN`, `CONNECTION_NAME`, `SERVER_NAME`, `ROW_NUMBER`, `COLUMN_NUMBER`; the `W` form mirrors. Prior evidence holds as resolved. |
| CMP010 (D4) | ACCEPT (Medium), resolved 2026-12-22 | **fixed** | `sdk/src/odbc/diag.rs:807-835` `insert_record` sorts by `record_key` (row group, row, rank) and evicts the newest warning before errors; `push`/`push_reply` preserve `SQL_ERROR`. Prior evidence holds as resolved. |
| CMP011 (D5) | ACCEPT (Low, partial), resolved 2026-12-22 | **fixed** | `sdk/src/odbc/ffi/connection.rs:1007-1016` `post_no_environment` → `08S01`; `sdk/src/odbc/connect.rs:1080-1086` auth/server failure → `08001`; cancel stays `08001` per ADR 0002. Prior evidence holds as resolved. |
| CMP012 (D6) | ACCEPT (Medium), resolved 2026-12-22 | **fixed** | `sdk/src/odbc/ffi/diagnostics.rs:14,109-119` `MESSAGE_PREFIX` and `composed_message`; ANSI `MESSAGE_TEXT` uses `write_output_string_whole_chars_short` (`:414-419`). Prior evidence holds as resolved. |
| CMP013 (D7) | Accepted by design / already tracked (Low) | **by-design / already tracked** | `sdk/src/odbc/ffi/statement/fetch.rs:3469-3477` `SQLRowCount` returns `SQL_NO_DATA` after a zero-row searched DML; `.claude/rules/odbc-execute.md` documents the deviation. Prior evidence holds. |
| CMP014 (B1) | ACCEPT (Medium), satisfied by #817 | **fixed** | `sdk/src/odbc/statement_text.rs:13-19` `MAX_STATEMENT_BYTES = 64 MiB - 64 KiB`, `MAX_STATEMENT_UNITS = MAX_STATEMENT_BYTES / 2`; `sdk/src/odbc/info.rs:623` `SQL_MAX_STATEMENT_LEN = MAX_STATEMENT_UNITS as u32`; over-cap statement text → `HY000`. Prior evidence holds as satisfied. |
| CMP015 (B2) | Already tracked (Low) | **still open / already tracked** | `sdk/src/odbc/result_set.rs:2418-2425` `write_bound_character` raw cut `capacity_bytes.min(encoded.len())`; bound ANSI character columns can split a DBCS character. Prior evidence holds. |
| CMP016 (B3) | REFUTED | **refuted** | `sdk/src/odbc/result_set.rs:2359-2365` `bind_offset` returns 0 for column-wise binding or a null pointer; `:2293-2304` formula; no column-wise offset field. Prior evidence holds. |
| CMP017 (B4) | ACCEPT (Medium), tasked | **fixed** | `sdk/src/odbc/descriptor/binding.rs:10-26` `ColumnBinding` has `octet_length`; `sdk/src/odbc/descriptor/record.rs:256` `effective_column_binding`; `sdk/src/odbc/descriptor/mod.rs:1077-1089` `bound_columns_into` uses it. Prior evidence no longer holds. |
| CMP018 (F1) | ACCEPT (Critical), tasked | **fixed** | `sdk/src/odbc/convert/types.rs:136-138,182-184,284-291` `CType` `Long`/`Short`/`Tinyint` and `normalized()`; `sdk/src/odbc/convert/to_c.rs:117` applies `normalized()`; `:1702-1704` maps to signed 3.x types. Prior evidence no longer holds. |
| CMP019 (F2) | ADDRESSED by ADR 0029 (Medium) | **disputed — fixed in code; ADR 0029 Proposed** | `sdk/src/odbc/convert/parameter/array.rs` parameter arrays; `sdk/src/odbc/info.rs:296-305` `SQL_PARAM_ARRAY_ROW_COUNTS`/`SQL_PARAM_ARRAY_SELECTS`; `sdk/src/odbc/ffi/statement/exec.rs` parameter-array execution. Prior evidence (forwarded, never executed) no longer holds. Rule `.claude/rules/odbc-info.md:52-55` is stale; doc-code-audit DOC090. |
| CMP020 (F3) | REFUTED | **refuted** | `sdk/src/odbc/ffi/statement/fetch.rs:1988-1990,2002-2016` executed non-query → `24000`; same at `:2765-2776`. Prior evidence holds. |
| CMP021 (F4) | Accepted by design (Low) | **by-design** | `sdk/src/odbc/ffi/statement/attributes.rs:400` `SQLCloseCursor`; `release_cursor` keeps the cursor on error, documented/pinned. Prior evidence holds. |
| CMP022 (F5) | ACCEPT (Medium), tasked | **fixed** | `sdk/src/odbc/handles/env.rs:414-425` `sql_type_for_app`; `sdk/src/odbc/ffi/statement/fetch.rs:3137,3377`; `sdk/src/odbc/ffi/statement/exec.rs:3034`; `sdk/src/odbc/ffi/statement/mod.rs:98-131` catalog mapping + ODBC2 binary precision; `sdk/src/odbc/type_info.rs` `BASIC` 18 types includes 9/10/11 and 91/92/93. Prior evidence no longer holds. |
| CMP023 (F6) | ACCEPT (Medium, partial), tasked | **fixed** | `sdk/src/odbc/info.rs:132-136` override lookup before advertised/host/default; `:609-639` valid values (`SQL_AF_ALL`, `MIXED`, `SENSITIVE`, `"Y"`, `"\\"`); `sdk/src/odbc/type_info.rs` 18 ANSI-named types. Prior evidence no longer holds. |
| CMP024 (F7) | Accepted by design (Low) | **by-design** | `sdk/src/odbc/ffi/statement/fetch.rs:1752-1762,1811-1821` errors propagate before `write_fetch_outputs` (`:1591,2302`); mid-rowset failure leaves rows-fetched/status unwritten. Prior evidence holds. |

## Accepted

| ID | Sev | Category | Evidence | Status | One line | Owning area |
|---|---|---|---|---|---|---|
| CMP001 | High | C-HANDLE | reference-conflict | fixed | SQLDisconnect tears down locally, then returns SQL_ERROR. | `sdk/src/odbc/ffi/connection.rs` |
| CMP002 | High | C-SQL | reference-conflict | fixed (2026-12-29, task c4-2-end-tran-gate) | autocommit, SQLEndTran, and SQL_TXN_CAPABLE disagree. | `sdk/src/odbc/handles/connection.rs`, `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/info.rs`, `sdk/src/odbc/connect.rs`, `sdk/src/odbc/ffi/connection.rs` |
| CMP004 | Low | C-HANDLE | reference-silent | open (already tracked) | SQLFreeHandle(DBC) does not check `connected`. | `sdk/src/odbc/ffi/allocation.rs` |
| CMP005 | Low | C-HANDLE | reference-conflict | fixed | no SQL_NEED_DATA gate; SQLCancel does not leave need-data. | `sdk/src/odbc/ffi/allocation.rs`, `sdk/src/odbc/ffi/cancel.rs`, `sdk/src/odbc/ffi/statement` |
| CMP007 | Low–Medium | C-DIAG | reference-silent | fixed | one diagnostic per reply, native error always 0. | `proto/diagnostic.proto`, `sdk/src/odbc/response.rs`, `sdk/src/odbc/diag.rs` |
| CMP008 | Medium | C-DIAG | reference-conflict | fixed | sidecar SQLSTATEs are not validated. | `sdk/src/odbc/diag.rs` |
| CMP009 | Medium | C-DIAG | reference-conflict | fixed | SQLGetDiagField lacks most record and header fields. | `sdk/src/odbc/ffi/diagnostics.rs` |
| CMP010 | Medium | C-DIAG | reference-conflict | fixed | record ordering and eviction can drop the error. | `sdk/src/odbc/diag.rs` |
| CMP011 | Low | C-DIAG | reference-conflict | fixed | wrong SQLSTATE classes on some host paths. | `sdk/src/odbc/ffi/connection.rs`, `sdk/src/odbc/connect.rs` |
| CMP012 | Medium | C-DIAG | reference-conflict | fixed | diagnostic text has no ODBC message prefix. | `sdk/src/odbc/ffi/diagnostics.rs` |
| CMP014 | Medium | C-BUFFER | reference-conflict | fixed | 1 MiB SQL cap vs SQL_MAX_STATEMENT_LEN = 0. | `sdk/src/odbc/statement_text.rs`, `sdk/src/odbc/info.rs` |
| CMP015 | Low | C-BUFFER | reference-silent | open (already tracked) | bound ANSI character columns can split a DBCS character. | `sdk/src/odbc/result_set.rs` |
| CMP017 | Medium | C-FETCH | reference-conflict | fixed | separate indicator/length buffers and descriptor binding. | `sdk/src/odbc/descriptor` |
| CMP018 | Critical | C-FETCH | reference-conflict | fixed | SQL_C_LONG/SHORT/TINYINT rejected on output. | `sdk/src/odbc/convert/types.rs`, `sdk/src/odbc/convert/to_c.rs` |
| CMP019 | Medium | C-FETCH | reference-conflict | fixed (ADR 0029 accepted 2026-12-27) | parameter arrays forwarded, never executed. | `sdk/src/odbc/convert/parameter/array.rs`, `sdk/src/odbc/info.rs`, `sdk/src/odbc/ffi/statement/exec.rs` |
| CMP022 | Medium | C-INFO | reference-conflict | fixed | ODBC 2.x applications get 3.x datetime SQL types. | `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/type_info.rs`, `sdk/src/odbc/ffi/statement` |
| CMP023 | Medium | C-INFO | reference-conflict | fixed | capability metadata and type names. | `sdk/src/odbc/info.rs`, `sdk/src/odbc/type_info.rs` |
| CMP025 | High | C-DIAG | reference-conflict | fixed (2026-12-28, task CMP025) | gRPC DeadlineExceeded is treated as a fatal protocol error (08S01) instead of a timeout (HYT00). | `sdk/src/ipc/grpc.rs`, `sdk/src/error.rs`, `sdk/src/odbc/response.rs` |
| CMP026 | Medium | C-INFO | reference-conflict | fixed (2026-12-29, task CMP026) | many defined SQLGetInfo types still return the format default. | `sdk/src/odbc/info.rs`, `sdk/src/odbc_info.rs` |
| CMP027 | Medium | C-SQL | reference-conflict | open | ODBC escape sequences are only partly translated (default tsql profile lacks Appendix E renames; postgres pass-through). | `sdk/src/odbc/sql_normalize`, `sdk/src/odbc/info.rs` |
| CMP028 | Medium | C-INFO | reference-conflict | fixed (2026-12-29, task CMP028) | SQLGetFunctions reports SQLBrowseConnect as supported even when the sidecar cannot do it. | `sdk/src/odbc/functions.rs`, `sdk/src/odbc/connect.rs` |
| CMP029 | Medium | C-FETCH | reference-conflict | fixed (#955) | bound-column interval reads ignore the ARD interval precision. | `sdk/src/odbc/result_set.rs`, `sdk/src/odbc/convert/to_c.rs`, `sdk/src/odbc/ffi/statement/fetch.rs` |
| CMP030 | Medium | C-FETCH | reference-conflict | fixed (#955) | SQLBulkOperations ignores the ARD SQL_C_NUMERIC precision and scale. | `sdk/src/odbc/ffi/statement/bulk.rs`, `sdk/src/odbc/descriptor/mod.rs` |
| CMP031 | Low | C-FETCH | reference-conflict | fixed (data-at-execution-phase-gaps) | SQLBulkOperations/SQLSetPos data-at-execution columns return HYC00 instead of SQL_NEED_DATA. | `sdk/src/odbc/ffi/statement/bulk.rs`, `sdk/src/odbc/ffi/statement/fetch.rs` |
| CMP032 | Low | C-HANDLE | reference-conflict | fixed (data-at-execution-phase-gaps) | SQLSetEnvAttr is not gated while a streamed output parameter is available. | `sdk/src/odbc/ffi/env.rs` |
| CMP033 | Low | C-INFO | reference-conflict | fixed (sql-attr-metadata-id-async-adr-closeout) | Java sample keeps catalog-less identity under SQL_ATTR_METADATA_ID = SQL_TRUE for statistics, special columns, and privileges. | `samples/java-sample/src/main/java/dev/flexconnect/odbc/model` |

## Disputed — human decision required

Both items were decided by the owner on 2026-12-27; the decisions are recorded
under each item.

### CMP002 / H2 — `SQLEndTran` forwarding and `SQL_TXN_CAPABLE`

- **Side A (code and ADR 0036).** `sdk/src/odbc/handles/connection.rs:499-573`
  forwards `EndTranRequest` when `transaction_capable()` and autocommit is not
  `On`; `sdk/src/odbc/info.rs:904-944` forwards `SQL_TXN_CAPABLE` when
  `supports_txn_capable`; `sdk/src/odbc/ffi/connection.rs:1580-1584` refuses
  autocommit OFF with `HYC00` when the sidecar lacks `supports_transactions`.
  ADR 0036 (`docs/adr/0036-end-tran-forwarding.md:3`) is **Proposed**.
- **Side B (rule and `odbc-support.md`).** `.claude/rules/odbc-connect.md:100-108`
  and `docs/developer/odbc-support.md:42` still say `SQLEndTran` is the
  autocommit-only no-op and sends nothing to the sidecar.
- **Exact question for the human.** Is ADR 0036 accepted (then update the rule
  and `odbc-support.md:42`), or is the forwarding code to be reverted until
  acceptance? (Same question as doc-code-audit DOC089.)
- **Decision (2026-12-27, owner).** Follow the ODBC standard: default
  autocommit ON; ask the sidecar `SQL_TXN_CAPABLE` before/after connection and
  use it; autocommit mode decides `SQLEndTran` behavior (autocommit ON: no-op;
  manual-commit: forward commit/rollback). Agree with Grok 2026-12-24 H1
  design option (1) for a sidecar that reports `SQL_TC_NONE`: autocommit-only
  host gate — `SQL_AUTOCOMMIT_OFF` returns `SQL_SUCCESS_WITH_INFO`/`01S02` and
  keeps ON, `SQLGetConnectAttr` answers ON locally, do not forward 102. The
  gate is driven by the sidecar's `SQL_TXN_CAPABLE` answer, not a hardcoded
  autocommit-only assumption; a sidecar reporting a transaction-capable value
  (1–4) allows manual commit and `SQLEndTran` forwarding. ADR 0036 as written
  (execution bit `supports_transactions = 23`, raw 102 forwarding) does not
  match this decision; a follow-up task/ADR revision is needed, and the rule
  `.claude/rules/odbc-connect.md:100-108` and `odbc-support.md:42` are updated
  with that follow-up.
- **Status (2026-12-29).** Fixed by task `c4-2-end-tran-gate`: ADR 0036 revised
  in place (still Proposed) with the `SQL_TXN_CAPABLE` gate and host-local
  `01S02`/ON substitution, `docs/developer/odbc-support.md` and
  `docs/developer/sidecar-guide.md` updated, and the code and tests
  aligned. `.claude/rules/odbc-connect.md` is operator-applied.

### CMP019 / F2 — parameter arrays and ADR 0029

- **Side A (code and ADR 0029).** Parameter arrays are implemented
  (`sdk/src/odbc/convert/parameter/array.rs`,
  `sdk/src/odbc/info.rs:296-305`, `sdk/src/odbc/ffi/statement/exec.rs`).
  ADR 0029 (`docs/adr/0029-parameter-arrays.md:3`) is **Proposed**.
- **Side B (rule).** `.claude/rules/odbc-info.md:52-55` still says every other
  ODBC 3.5-defined InfoType returns the reference default; the
  `SQL_PARAM_ARRAY_ROW_COUNTS`/`SQL_PARAM_ARRAY_SELECTS` forwarding is not
  reflected there.
- **Exact question for the human.** Is ADR 0029 accepted (then update the
  rule), or is the parameter-array forwarding to be reverted until acceptance?
  (Same question as doc-code-audit DOC090.)
- **Decision (2026-12-27, owner).** Accept ADR 0029 (parameter arrays); update
  `.claude/rules/odbc-info.md:52-55` to reflect the
  `SQL_PARAM_ARRAY_ROW_COUNTS`/`SQL_PARAM_ARRAY_SELECTS` forwarding. ADR 0029
  status is Accepted; the rule is updated; CMP019 is fixed.

## Withdrawn (low, with evidence)

None. No finding was withdrawn.

## Rejected (non-actionable)

- **CMP016 (B3) — column-wise bind offset.** Refuted: the SQLBindCol "Buffer
  Addresses" table says Binding Offset is 0 for column-wise binding or a null
  `SQL_ATTR_ROW_BIND_OFFSET_PTR`; `sdk/src/odbc/result_set.rs:2359-2365`
  implements exactly that and `:2293-2304` implements the formula. The frozen
  specs pin it (`docs/test-specs/phase-5/sql-array-binding.md:688`,
  `sql-row-wise-binding.md:571-574`). The review inverted the rule.
- **CMP020 (F3) — SQLFetch after a non-query.** Refuted: `fetch_rowset` returns
  `24000` for an executed statement with no result set
  (`sdk/src/odbc/ffi/statement/fetch.rs:1988-1990,2002-2016,2765-2776`); fixed
  in #360 and pinned by `test-harness/tests/statement_fetch.rs:245-299`.

## Accepted by design (not findings)

- **CMP003 (H3)** — a driver-level ENV allocation failure has no diagnostic
  handle; the reference prescribes DM `IM004`, and the stderr detail is the
  documented supportability path (`sdk/src/odbc/ffi/allocation.rs:92-99`).
- **CMP006 (H6)** — null `OutputHandlePtr` `HY009` and before-version DBC `HY010`
  are `(DM)`-scoped; the preset ODBC 3 version is documented design and
  direct-FFI callers rely on it; `HY024` for `SQL_OV_ODBC3_80` is defensible for
  a 3.5 driver.
- **CMP013 (D7)** — `SQLRowCount` `SQL_NO_DATA` after a zero-row intermediate DML
  follows the SQLMoreResults page; the capture stays a permanent deviation.
  `docs/deferred.md:3662-3682`; `docs/odbc-support.md:83`.
- **CMP021 (F4)** — a failed cursor release keeps the buffered cursor open by
  design, documented in `docs/odbc-support.md:85-86` and pinned by
  `test-harness/tests/statement_close_cursor_release.rs:176`.
- **CMP024 (F7)** — the SQLFetch reference leaves rowset buffers undefined on a
  non-SUCCESS/SWI return; `SQL_ERROR` is conformant. The mid-rowset loss is a
  limitation, not a spec violation.

## Suggested order (2026-12-26)

Ranked by client impact among the items still open or disputed:

1. **CMP002 (H2, High, decided 2026-12-27)** — fixed (2026-12-29, task
   `c4-2-end-tran-gate`): option (1) autocommit-only host gate driven by the
   sidecar's `SQL_TXN_CAPABLE` answer, default autocommit ON, autocommit mode
   decides `SQLEndTran` behavior; ADR 0036 revised in place and
   `odbc-support.md`/`sidecar-guide.md` updated.
2. **CMP019 (F2, Medium, decided 2026-12-27)** — ADR 0029 accepted and
   `.claude/rules/odbc-info.md:52-55` updated; fixed.
3. **CMP004 (H4, Low, already tracked)** — direct-host childless connected-DBC
   free; the DM's `HY010` is `(DM)`-scoped. `docs/deferred.md:2765-2788`.
4. **CMP015 (B2, Low, already tracked)** — one-shot bound-column DBCS truncation;
   the reference is silent. `docs/deferred.md:4223-4238` and `:4110-4127`.

The 2026-12-16 order for the then-open findings is kept in the Grok intake
section below as the historical record.

## Grok review intake (2026-12-16)

Historical record (2026-12-16). Current statuses are in the 2026-12-26 sections
above; the round-4 sections below keep their original line numbers and carry a
2026-12-26 status line.

## Grok review intake (2026-12-16)

- **Provenance.** `target/grok-reviews/04-odbc-compliance-review.md` is a
  third-party Grok pass read 2026-12-16 against tree `9c9444dd`. It was
  reconciled against `de3260f6` in worktree `.worktrees/grok-findings` (branch
  `feat/grok-review-findings`) using three independent verifier reports:
  `target/grok-reviews/verified/04-a.md` (H1–H6, D1–D3),
  `04-b.md` (D4–D7, B1–B4), and `04-c.md` (F1–F7 and the Top-5 ranking).
  Reconciliation date 2026-12-16.
- **Method.** A finding is ACCEPTED only when a verifier's `file:line` evidence
  was reopened here and the central claim confirmed. The Microsoft ODBC
  Programmer's Reference decides behavior and SQLSTATEs; a capture is the
  oracle only where the reference is silent or explicitly driver-defined.
  Severity is likelihood of breaking a real client (Power BI, Excel, Tableau,
  ADO.NET, SSIS, pyodbc). round-4 IDs are new and reuse no other ledger's IDs.
- **Dedupe sources.** `docs/deferred.md` (grepped), `docs/odbc-support.md`,
  `docs/conformance-matrix.md`, `docs/conversion-matrix.md`,
  `docs/spec-precedence-audit.md`, the frozen phase-5/phase-9 specs, and the
  pending `10-*` tasks in `target/queue/tasks.json`.
- **Authority pages used.** SQLDisconnect, SQLFreeHandle, SQLAllocHandle,
  SQLGetDiagRec, SQLGetDiagField, SQLGetInfo, SQLSetConnectAttr, Auto-Commit
  Mode, SQLCancelHandle, SQLFetch, SQLGetData, SQLBindCol, SQLSetDescField,
  SQLGetTypeInfo, SQLCloseCursor, and Appendix D "C Data Types" and "Datetime
  Data Type Changes" (all `?view=sql-server-ver17`).

| Grok | Severity (adjudicated) | Verdict | Task |
|---|---|---|---|
| H1 | High | ACCEPT — disconnect teardown-then-error | `10-call-lifetime` (extend) |
| H2 | High | ACCEPT — policy contradiction | Needs an ADR (no task) |
| H3 | Low | BY-DESIGN — reference prescribes DM `IM004` | — |
| H4 | Low | ALREADY TRACKED — `docs/deferred.md:2765-2788` | — |
| H5 | Low | ACCEPT — need-data gates | `10-call-lifetime` (extend) |
| H6 | Low | BY-DESIGN — DM-scoped and documented | — |
| D1 | Low–Medium | ACCEPT — fidelity gap | `10-wire-evolution` (already Part 3) |
| D2 | Medium | ACCEPT — SQLSTATE validation | `10-wire-evolution` (extend) |
| D3 | Medium | ACCEPT — missing diag fields | `10-wire-evolution` (extend) |
| D4 | Medium | ACCEPT — record rank/eviction | `10-wire-evolution` (extend) |
| D5 | Low | ACCEPT (partial) — wrong 08001 class | `10-wire-evolution` (extend) |
| D6 | Medium | ACCEPT — diagnostic prefix | `10-wire-evolution` (extend) |
| D7 | Low | BY-DESIGN / RECORDED — `docs/deferred.md:3662-3682` | — |
| B1 | Medium | ACCEPT — cap vs `SQL_MAX_STATEMENT_LEN` | `10-wire-evolution` (extend) |
| B2 | Low | ALREADY TRACKED — `docs/deferred.md:4223-4238` | — |
| B3 | — | REFUTED — code follows the reference table | — |
| B4 | Medium | ACCEPT — ARD record N>0 binding | `10-type-binding-conformance` (new) |
| F1 | Critical | ACCEPT — 2.x output C identifiers | `10-type-binding-conformance` (new) |
| F2 | Medium | ACCEPT (partial) — APD array-size silent path | `10-type-binding-conformance` (new); full arrays need an ADR |
| F3 | — | REFUTED — returns `24000`, tested since #360 | — |
| F4 | Low | BY-DESIGN — pinned and documented | — |
| F5 | Medium | ACCEPT — ODBC 2.x SQL type codes | `10-type-binding-conformance` (new) |
| F6 | Medium | ACCEPT (partial) — invalid enums, type names | `10-type-binding-conformance` (new) |
| F7 | Low | BY-DESIGN — reference leaves buffers undefined | — |

### CMP001 — H1 — High — SQLDisconnect tears down locally, then returns SQL_ERROR

- **Defect.** On a non-timeout transport failure, `SQLDisconnect` posts
  `08S01`/`HY000`, shuts the channel down, clears `connected`, frees the
  statements and descriptors, and still returns `SQL_ERROR`
  (`sdk/src/odbc/ffi/connection.rs:744-779`). The sidecar-reported `08003` arm
  tears down identically and returns the reply's `SQL_ERROR` (`:723-735`). A
  retried disconnect then hits the closed-state gate and returns `08003`
  (`:698-701`).
- **Impact.** The Windows DM keeps a DBC whose `SQLDisconnect` failed in the
  connected state, so `SQLFreeHandle(DBC)` gets DM `HY010` and the application
  can never free the handle. `env.shutdown()` also makes the channel
  permanently `Dead` (`handles/channel.rs:149-186`), so every later request on
  every DBC under that HENV fails until the ENV is freed and reallocated; the
  docs do not say that. Power BI gateway / pooled ADO.NET leak one DBC per
  broken connection.
- **Authority.** SQLDisconnect's SQLSTATE table has no `08S01`; it has
  `01002 Disconnect error — ... the disconnect succeeded (SQL_SUCCESS_WITH_INFO)`.
  Only `25000`/`HYT01` describe an error with the connection still open.
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldisconnect-function?view=sql-server-ver17
- **Fix shape.** After local teardown in both the transport and
  sidecar-`08003`/server-error arms, post `01002` and return
  `SQL_SUCCESS_WITH_INFO`. Keep `SQL_ERROR`/`HYT01` only for the timeout arm,
  which really leaves the connection open. The current behavior is pinned by
  `test-harness/tests/transport_failures.rs:225-239`, `docs/odbc-support.md:39`,
  and `docs/conformance-matrix.md:42`; the fix changes the fixture and docs.
  The DM-level free assertion needs `scripts/test-dm.ps1` (operator-run).
- **Status (2026-12-26).** Fixed: `sdk/src/odbc/ffi/connection.rs:1151-1223,1226-1330`
  returns `01002` SWI after local teardown for a failed non-observing
  disconnect, keeps the connection on `HYT01` timeout and on the observing
  `25000` path. Prior status: ACCEPT (High), tasked as an extension of
  `10-call-lifetime`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table H1
  marks `SQLDisconnect` fixed.

### CMP002 — H2 — High — autocommit, SQLEndTran, and SQL_TXN_CAPABLE disagree

- **Defect.** Every connect attribute except `SQL_ATTR_CURRENT_CATALOG` is
  forwarded as a raw integer (`sdk/src/odbc/ffi/connection.rs:1017,1025-1048`);
  `SQLGetConnectAttr` forwards too (`:1139-1170`). `SQLEndTran` is a host no-op
  (`sdk/src/odbc/handles/connection.rs:183-198`,
  `handles/env.rs:586-597`). `SQL_TXN_CAPABLE` (46) has no host value, so it
  returns `SQL_TC_NONE` (`sdk/src/odbc/info.rs:243,612`). The shipped Rust and
  C# backends reject every connect attribute with `HYC00`
  (`samples/rust-sample/src/backend/csv_backend.rs:672-692`,
  `samples/csharp-sample/src/Backend/CsvBackend.cs:382-403`).
- **Impact.** pyodbc defaults to `autocommit=False`; its connect calls
  `SQLSetConnectAttr(AUTOCOMMIT, OFF)` and raises on failure, so a default
  `pyodbc.connect(dsn)` fails with `HYC00` against every sample sidecar. With
  a permissive sidecar, `commit()`/`rollback()` reach a host no-op, so a
  rollback silently does nothing and the getter can report OFF while no
  transaction exists.
- **Authority.** Auto-Commit Mode ("In databases without transaction support,
  auto-commit mode is the only supported mode"),
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/auto-commit-mode?view=sql-server-ver17;
  SQLSetConnectAttr permits a `01S02` substitution, and SQLGetConnectAttr is
  the read-back,
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17;
  SQLGetInfo says a SQL-92 conformant driver never returns `SQL_TC_NONE`, while
  the host advertises `SQL_SQL_CONFORMANCE = SQL_SC_SQL92_ENTRY`
  (`info.rs:612`). The repo's own spec already says the host accepts only ON
  (`docs/test-specs/phase-5/sql-end-tran.md:8`).
- **Correction.** The review's "SQL_TXN_CAPABLE (46)" is the right id; verifier
  A's "id 26" is wrong (26 is `SQL_DEFAULT_TXN_ISOLATION`). The width is
  correct at 2 bytes (see Cross-cutting X1).
- **Disposition.** Needs an ADR. Two designs: (1) autocommit-only host gate —
  store ON, answer `01S02` and keep ON for OFF, answer the getter locally, do
  not forward 102; or (2) real transactions — add an `EndTran` RPC and a
  `supports_transactions` capability, forward 102/SQLEndTran, and report
  `SQL_TXN_CAPABLE` from the capability. Both reverse ADR 0012 decision 3
  (forwarded attributes, sidecar-owned policy). No task until the ADR decides.
  The `SQL_SQL_CONFORMANCE`/`SQL_TXN_CAPABLE` contradiction is part of the same
  decision.
- **Decision (2026-12-27, owner).** Follow the ODBC standard: default
  autocommit ON; ask the sidecar `SQL_TXN_CAPABLE` before/after connection and
  use it; autocommit mode decides `SQLEndTran` behavior (autocommit ON: no-op;
  manual-commit: forward commit/rollback). Agree with Grok 2026-12-24 H1
  design option (1) for a sidecar that reports `SQL_TC_NONE`: autocommit-only
  host gate — `SQL_AUTOCOMMIT_OFF` returns `SQL_SUCCESS_WITH_INFO`/`01S02` and
  keeps ON, `SQLGetConnectAttr` answers ON locally, do not forward 102. The
  gate is driven by the sidecar's `SQL_TXN_CAPABLE` answer, not a hardcoded
  autocommit-only assumption; a sidecar reporting a transaction-capable value
  (1–4) allows manual commit and `SQLEndTran` forwarding. ADR 0036 as written
  (execution bit `supports_transactions = 23`, raw 102 forwarding) does not
  match this decision; a follow-up task/ADR revision is needed, and the rule
  `.claude/rules/odbc-connect.md:100-108` and `odbc-support.md:42` are updated
  with that follow-up.
- **Status (2026-12-29).** Fixed by task `c4-2-end-tran-gate`: the
  `SQL_TXN_CAPABLE` gate, host-local `01S02`/ON substitution, pre-connect
  record/replay, `SQLEndTran` DBC/ENV forwarding with capability 1–4, and the
  `SQLDisconnect` observing path are implemented; ADR 0036 is revised in place
  (still Proposed), and `.claude/rules/odbc-connect.md` is operator-applied.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 H1 (matched; residual
  `SQL_AUTOCOMMIT_OFF` refused with `HYC00` for non-transaction sidecars; Grok
  recommends `01S02` substitution, which is design option (1) in the Disputed
  section).

### CMP003 — H3 — Low — ENV allocation failure has no diagnostic

- **Defect (fact).** `SQLAllocHandle(ENV)` runs `env.establish_sidecar()`,
  writes to stderr, frees the env, and returns `SQL_ERROR`
  (`sdk/src/odbc/ffi/allocation.rs:34-49`).
- **Adjudication.** By design. The SQLAllocHandle reference says a
  driver-level ENV allocation failure surfaces as the DM's `IM004` on a
  connection handle, and "There is no handle with which to associate
  additional diagnostic information"; the host's stderr detail matches that
  contract. The review's expected `08001` from the first connect is not what
  the reference prescribes. Residual: the cause never reaches a GUI host,
  which is a supportability gap, not a spec violation.
- **Status (2026-12-26).** Accepted by design (Low); re-verified, citation
  refreshed to `sdk/src/odbc/ffi/allocation.rs:92-99`. No task.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 3 (matched; by
  design).

### CMP004 — H4 — Low — SQLFreeHandle(DBC) does not check `connected`

- **Defect (fact).** The DBC arm checks only live statements and descriptors,
  then releases (`sdk/src/odbc/ffi/allocation.rs:110-131`;
  `handles/registry.rs:215-238`).
- **Adjudication.** Already recorded. The reference marks the
  before-`SQLDisconnect` `HY010` row `(DM)`, and `docs/deferred.md:2765-2788`
  records the accepted divergence: the direct host frees a childless connected
  DBC, the DM tier pins the DM's `HY010` with a `NOTE`, and "the host behavior
  stays as is".
- **Status (2026-12-26).** Still open / already tracked (Low); re-verified at
  `sdk/src/odbc/ffi/allocation.rs:199-219`. No task.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 4 (matched;
  tracked).

### CMP005 — H5 — Low — no SQL_NEED_DATA gate; SQLCancel does not leave need-data

- **Defect.** `reset_execution` clears `data_at_execution`
  (`sdk/src/odbc/handles/statement.rs:765-772`), and the execute paths call it,
  so `SQLExecDirect`/`SQLExecute` during a data-at-execution sequence silently
  drop the sequence instead of returning `HY010`. Only `SQLParamData` checks
  the state (`sdk/src/odbc/ffi/statement.rs:1184`); `SQLExecDirect(W)`,
  `SQLExecute`, `SQLPrepare(W)`, `SQLFetch*`, `SQLGetData`, `SQLBindParameter`,
  `SQLSetStmtAttr`, and `SQLCloseCursor` have no `in_need_data()` guard.
  `SQLCancelHandle(STMT)` never clears `data_at_execution`
  (`sdk/src/odbc/ffi/cancel.rs:114-135`). `SQLFreeHandle(STMT)` sends and frees
  unconditionally (`ffi/statement.rs:109-129`), although the reference's
  `HY010` row covers a statement still in need-data.
- **Authority.** SQLCancel: after `SQLExecute`/`SQLExecDirect` returns
  `SQL_NEED_DATA`, `SQLCancel` returns the statement to the pre-execute state;
  other functions in that state are `HY010`.
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcancel-function?view=sql-server-ver17
- **Status (2026-12-26).** Fixed: `sdk/src/odbc/ffi/allocation.rs:236-249`
  `SQLFreeHandle(STMT)` in need-data → `HY010`; `sdk/src/odbc/ffi/cancel.rs:144-147`
  `NoOperation` clears `data_at_execution` and discards streamed state; the
  `HY010` gates are applied across the entrypoints. Prior status: ACCEPT (Low),
  tasked as an extension of `10-call-lifetime`.

### CMP006 — H6 — Low — smaller allocation and version gaps

- **Facts.** A null `OutputHandlePtr` returns `SQL_INVALID_HANDLE` for every
  type (`sdk/src/odbc/ffi/allocation.rs:27-29`); `Environment::new` presets
  `odbc_version = SQL_OV_ODBC3` (`handles/env.rs:59`); `SQL_OV_ODBC3_80` is
  `HY024` (`ffi/env.rs:50-61`).
- **Adjudication.** By design. The `HY009` and before-version `HY010` rows are
  `(DM)`-scoped; the preset ODBC 3 version is documented design and direct-FFI
  callers (ABI/harness) rely on it; `HY024` is a defensible response for a
  value outside a 3.5 driver's supported set (the DM's 3.8 pass-through is not
  established by the review). No host defect.
- **Status (2026-12-26).** Accepted by design (Low); re-verified, citations
  refreshed to `sdk/src/odbc/ffi/allocation.rs:78-80`,
  `sdk/src/odbc/handles/env.rs:310`, and `sdk/src/odbc/ffi/env.rs:83-90`. No
  task.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 5 (matched; by
  design).

### CMP007 — D1 — Low–Medium — one diagnostic per reply, native error always 0

- **Facts.** `OperationResponse`/`AttributeResponse` carry one
  `sql_state`/`error_message` (`proto/driver.proto:198-210,174-185`), and
  `response.rs` hard-codes native 0 (`sdk/src/odbc/response.rs:88,115`).
- **Adjudication.** The reference permits native 0 when there is no native code
  and "zero or more" records, so this is a fidelity/supportability gap, not the
  High compliance bug the review claims. It is already queued as Part 3 of
  `10-wire-evolution` (multi-record `Diagnostic` with native, row, column, and
  class origin across every sql_state-bearing reply).
- **Status (2026-12-26).** Fixed: `proto/diagnostic.proto:15-22` carries
  `native_error`/`row_number`/`column_number`/`class_origin`; repeated
  diagnostics on replies; `sdk/src/odbc/response.rs:159-160,208-222,244-245`
  use the diagnostics slice; `sdk/src/odbc/diag.rs:374-378` carries
  `native_error`. Prior status: ACCEPT (Low–Medium), Part 3.

### CMP008 — D2 — Medium — sidecar SQLSTATEs are not validated

- **Defect.** `state_bytes` copies `min(len, 5)` and zero-pads
  (`sdk/src/odbc/diag.rs:141-147`); `set`/`set_warning`/`push` all use it
  (`:69-105`), and every reply path passes the sidecar's string through
  (`response.rs:83-88,105-115`; `ffi/common.rs:243-281`;
  `ffi/cancel.rs:174-184`; `auth.rs:914-924`;
  `connect.rs:396,423,458,551,677,715`; `info.rs:659`;
  `ffi/statement.rs:2358`). `SQLGetDiagRec` copies all five raw bytes, so a
  short state reaches the client as `"HY\0\0\0"`; `SQLGetDiagRecW` widens the
  raw bytes (`ffi/diagnostics.rs:94-97`).
- **Impact.** A nonconforming sidecar can return a lowercase, short, or
  NUL-padded state, or a `SUCCESS_WITH_INFO` reply carrying a `42` class (and
  an `ERROR` carrying `01`). BI tools branch on the class: `08xxx` reconnect,
  `HYT00` timeout, `42xxx` user SQL error.
- **Authority.** SQLGetDiagRec: the SQLSTATE is a five-character code whose
  first two characters are the class.
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagrec-function?view=sql-server-ver17
- **Fix shape.** One `sanitize_state(raw, fallback) -> [u8;5]` accepting only
  `^[0-9A-Z]{5}$` and otherwise using `HY000` for errors / `01000` for
  warnings, called from `DiagSink::set`, `set_warning`, and `push`; force the
  class to match the return code (error not `01`/`00`, warning `01`); keep the
  raw value in the message text. The `DiagSink` placement covers all reply
  paths and the W form.
- **Status.** ACCEPT (Medium). Tasked as an extension of `10-wire-evolution`.
  Resolved 2026-12-22 by `phase-10-part-6-diagnostics`
  (`docs/test-specs/phase-10/diagnostic-completeness.md`): `DiagSink` sanitizes
  every entry to five `[0-9A-Z]` bytes with the class matching severity
  (`HY000`/`01000` fallback, raw value kept in the message), pinned by
  `sanitize_state_*`, `sanitize_applies_on_every_sink_entry`, and ABI
  `diag_rec_sanitizes_invalid_sidecar_sqlstates`.
- **Status (2026-12-26).** Fixed (resolved 2026-12-22); re-verified at
  `sdk/src/odbc/diag.rs:413-468`.

### CMP009 — D3 — Medium — SQLGetDiagField lacks most record and header fields

- **Defect.** Only `RETURNCODE`, `NUMBER`, `CURSOR_ROW_COUNT`, `SQLSTATE`,
  `NATIVE`, and `MESSAGE_TEXT` are handled
  (`sdk/src/odbc/ffi/diagnostics.rs:11-16,159-214,269-307`); every other
  identifier is `_ => SQL_ERROR`. `SQL_DIAG_ROW_COUNT` on a statement handle is
  a plain `SQL_ERROR` today. `SQL_DIAG_ROW_NUMBER`/`COLUMN_NUMBER` are missing,
  so a rowset with `SQL_ROW_ERROR` rows cannot identify the failing row/column
  (`result_set.rs:1138-1350` posts `22002`/conversion records without them).
  `CLASS_ORIGIN`, `SUBCLASS_ORIGIN`, `CONNECTION_NAME`, `SERVER_NAME`, and
  `DYNAMIC_FUNCTION(_CODE)` are absent.
- **Authority.** SQLGetDiagField: any defined diagnostic field is readable at
  any time; an undefined field returns `SQL_SUCCESS` with an undefined value,
  not `SQL_ERROR`; `ROW_NUMBER` is required for rowset errors.
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17
- **Fix shape.** Answer `SQL_DIAG_ROW_COUNT` (statement, `SQLLEN`),
  `SUBCLASS_ORIGIN`, `CONNECTION_NAME`, `SERVER_NAME`,
  `DYNAMIC_FUNCTION(_CODE)`; return success with an undefined value for a
  defined-but-undefined field; pass `row_index + 1` and the column number into
  `diags.push` from `write_bound_row`. The existing queued task names only
  `NATIVE`/`ROW_NUMBER`/`COLUMN_NUMBER`/`CLASS_ORIGIN`; this extension adds the
  rest.
- **Status.** ACCEPT (Medium). Tasked as an extension of `10-wire-evolution`.
  Resolved 2026-12-21 by `sql-get-diag-field-record-fields`
  (`docs/test-specs/phase-5/sql-get-diag-field-record-fields.md`): the
  remaining record and header fields, the defined-but-undefined rule, and the
  Windows DM copy sequence are implemented and tested on both forms.
- **Status (2026-12-26).** Fixed (resolved 2026-12-21); re-verified at
  `sdk/src/odbc/ffi/diagnostics.rs:281-700`.

### CMP010 — D4 — Medium — record ordering and eviction can drop the error

- **Defect.** `push` evicts the oldest record at `MAX_RECORDS = 16` and always
  sets `last_return_code = SQL_SUCCESS_WITH_INFO`, even for an error state
  (`sdk/src/odbc/diag.rs:94-105,10`). `write_one_bound_row` pushes
  `01S01 "Error in row"` before the failed column's records
  (`ffi/statement.rs:2335-2360`), so record 1 for a failed row is a class-01
  warning even when `rowset_return_code` is `SQL_ERROR`.
- **Authority.** SQLGetDiagField "Sequence of Status Records": within a row,
  records are ranked errors first, class 02 second, class 01 last; the first
  record must be the highest rank.
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17
- **Fix shape.** Give `push` an explicit severity; insert errors before the
  first warning; when full, evict the newest warning before any error; do not
  overwrite an existing `SQL_ERROR` return code with SWI; push the row error
  record before `01S01`.
- **Status.** ACCEPT (Medium). Tasked as an extension of `10-wire-evolution`
  (the queued task names the SWI overwrite but not FIFO eviction or the
  `01S01` order). Resolved 2026-12-22 by `phase-10-part-6-diagnostics`
  (`docs/test-specs/phase-10/diagnostic-completeness.md`): records insert by
  rank (error, class 02, warning), a full sink evicts the newest warning
  before any error, `SQL_ERROR` is preserved, and `SQLExtendedFetch` puts a
  failed row's error record before `01S01`; pinned by
  `push_inserts_errors_before_warnings`,
  `push_orders_class_02_between_error_and_warning`,
  `full_sink_evicts_the_newest_warning_before_errors`,
  `push_does_not_downgrade_an_error`, and `statement_extended_fetch.rs`.
- **Status (2026-12-26).** Fixed (resolved 2026-12-22); re-verified at
  `sdk/src/odbc/diag.rs:807-835`.

### CMP011 — D5 — Low — wrong SQLSTATE classes on some host paths

- **Facts.** `CancelOutcome::Transport` posts `08001`
  (`sdk/src/odbc/ffi/cancel.rs:167-198`); an auth failure in
  `alloc_connect_with_deadline` posts `08S01` (`connect.rs:330-337`); about 30
  "The environment is not available" paths on established handles post `08001`
  (23 in `ffi/statement.rs`, plus `ffi/connection.rs` including `SQLGetInfo`,
  and `cancel.rs`).
- **Adjudication.** Partial. `08001` is a connect-function-only state; on an
  established handle the correct class is `08S01` (or `HY010`). The cancel
  transport case is by design (`ADR 0002:186`; `10-cancel-completeness` pins
  it) and stays. The review's `28000` for the auth failure is not
  reference-backed: `is_auth_failure()` is a transport credential rejection
  inside `SQLAllocHandle(DBC)`, a connect path where `08001` is correct and
  `08S01` is wrong.
- **Authority.** Appendix A SQLSTATE tables: `08001` is listed only for
  SQLBrowseConnect/SQLConnect/SQLDriverConnect; `08S01` is the
  established-connection state.
- **Fix shape.** Change the `NoEnvironment` maps to `08S01` (or `HY010`); change
  `is_auth_failure()` to `08001`, not `28000`; leave `cancel.rs` per ADR 0002.
- **Status.** ACCEPT (Low, partial). Tasked as an extension of
  `10-wire-evolution` (diagnostic SQLSTATE mapping), with
  `sdk/src/odbc/ffi/connection.rs` added to its touches. Resolved 2026-12-22 by
  `phase-10-part-6-diagnostics`: connect auth rejection is `08001`,
  `InfoError::NoEnvironment` in `SQLGetInfo` is `08S01`, `SQLSetEnvAttr` stays
  `08S01`, and `cancel.rs` stays `08001` per ADR 0002; pinned by
  `connect_auth_failure_reports_08001`,
  `mid_session_authentication_rejection_reports_08001`,
  `sql_get_info_no_environment_reports_08s01`,
  `set_env_attr_auth_failure_stays_08s01`, and the existing cancel tests.
- **Status (2026-12-26).** Fixed (resolved 2026-12-22); re-verified at
  `sdk/src/odbc/ffi/connection.rs:1007-1016` and
  `sdk/src/odbc/connect.rs:1080-1086`.

### CMP012 — D6 — Medium — diagnostic text has no ODBC message prefix

- **Defect.** `SQLGetDiagRec`/`SQLGetDiagField(MESSAGE_TEXT)` encode the text
  and call `strings.rs::write_bytes`, a raw byte prefix
  (`sdk/src/odbc/ffi/diagnostics.rs:59,204-212`;
  `ffi/strings.rs:128-161`); no message carries a `[vendor][component]`
  prefix. On a DBCS code page, a truncated message can end in half a lead byte.
- **Authority.** "Diagnostic Messages" requires the format
  `[vendor-identifier][ODBC-component-identifier]component-supplied-text` and
  says the brackets must be included. The reference is silent on multibyte
  truncation; the whole-character rule is the host's own convention, applied
  elsewhere (`write_output_string_whole_chars`, descriptor names).
- **Fix shape.** Prefix host-made messages `[Flex Connect][flex-odbc]` and
  sidecar messages `[Flex Connect][flex-odbc][<SQL_DBMS_NAME>]`; route the
  diagnostic ANSI text through the whole-character writer. Scope this to the
  diagnostic text paths; the systemic `write_bytes` DBCS split (all other
  callers) is B2, already recorded and not reopened here.
- **Status.** ACCEPT (Medium for the prefix, Low for the split). Tasked as an
  extension of `10-wire-evolution`. Resolved 2026-12-22 by
  `phase-10-part-6-diagnostics`: `MESSAGE_TEXT` composes
  `[Flex Connect][flex-odbc]` for host records and
  `[Flex Connect][flex-odbc][<SQL_DBMS_NAME>]` for sidecar records when the
  connection cached a non-empty `SQL_DBMS_NAME` (two-element otherwise; ENV
  always two-element), and ANSI diagnostic text uses the whole-character
  writer; pinned by `message_prefix_is_host_or_sidecar_with_cached_dbms_name`,
  `diagnostic_text_writer_keeps_whole_characters`,
  `diag_message_prefix_through_the_dll`, and
  `get_diag_rec_message_truncation_keeps_whole_characters`. The systemic
  bound-column DBCS split stays B2.
- **Status (2026-12-26).** Fixed (resolved 2026-12-22); re-verified at
  `sdk/src/odbc/ffi/diagnostics.rs:14,109-119,414-419`.

### CMP013 — D7 — Low — SQLRowCount can return SQL_NO_DATA

- **Facts.** `SQLRowCount` returns `SQL_NO_DATA` after `SQLMoreResults` lands on
  a zero-row DML (`sdk/src/odbc/ffi/statement.rs:4367-4415`).
- **Adjudication.** Intentional, recorded deviation. The SQLMoreResults page
  says `SQLRowCount` returns `SQL_NO_DATA` in that state; the SQLRowCount page
  lists only SUCCESS/SWI/ERROR/INVALID_HANDLE. The host follows the first page.
  Recorded in `docs/deferred.md:3662-3682` (the scenario stays
  `PENDING_REPLAY`) and `docs/odbc-support.md:83`.
- **Status (2026-12-26).** Accepted by design / already tracked (Low);
  re-verified at `sdk/src/odbc/ffi/statement/fetch.rs:3469-3477`. No task.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 6 (matched;
  recorded deviation).

### CMP014 — B1 — Medium — 1 MiB SQL cap vs SQL_MAX_STATEMENT_LEN = 0

- **Defect.** `MAX_STRING_BYTES = 1 << 20` / `MAX_STRING_UNITS` cap every input
  string (`sdk/src/odbc/ffi/strings.rs:8,12,20-50,70-100`); `SQLExecDirect(W)`/
  `SQLPrepare(W)` map `StringTooLong` to `HY090` "Invalid string or buffer
  length" (`ffi/statement.rs:530-555,588-618,748,824`); `SQL_MAX_STATEMENT_LEN`
  (105) falls to `Integer(0)` = "no limit" (`info.rs:251,68-76`).
- **Impact.** A generated query over 524,288 UTF-16 units fails with a state
  that blames the length argument, while the client was told there is no
  limit, so it does not split the query. Tableau / Power BI DirectQuery large
  `IN` lists and `UNION ALL` custom SQL reach this size.
- **Authority.** SQLGetInfo: `SQL_MAX_STATEMENT_LEN` reports the real maximum,
  0 only when there is no limit or it is unknown; SQLExecDirect's `HY090` row
  is about an invalid length value, not an over-cap valid statement.
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17
- **Fix shape.** Report the true cap from `SQL_MAX_STATEMENT_LEN`; raise the
  statement-text cap to the gRPC message limit minus headroom (or remove it
  when `TextLength` is explicit); use `HY000`/`42000` for valid-but-too-long
  text. The cap applies to other input strings too, but only statement text
  has the `SQL_MAX_STATEMENT_LEN` mismatch.
- **Status.** ACCEPT (Medium). Tasked as an extension of `10-wire-evolution`.
  Already satisfied by `10-statement-text-cap` (#817) and verified here by
  `phase-10-part-6-diagnostics`: `SQL_MAX_STATEMENT_LEN` reports
  33,521,664 and over-cap statement text is `HY000`.
- **Status (2026-12-26).** Fixed (satisfied by #817); re-verified at
  `sdk/src/odbc/statement_text.rs:13-19` and `sdk/src/odbc/info.rs:623`.

### CMP015 — B2 — Low — bound ANSI character columns can split a DBCS character

- **Facts.** `write_bound_character` uses `capacity_bytes.min(encoded.len())`,
  a raw byte cut (`sdk/src/odbc/result_set.rs:1547-1578`), while
  `write_character` uses `ansi_part_boundary`.
- **Adjudication.** Already tracked. The reference is silent on multibyte
  truncation; `docs/deferred.md:4223-4238` and `:4110-4127` explicitly keep
  the one-shot bound-column truncation unchanged. This is an internal
  consistency issue, not a reference violation. No task.
- **Status (2026-12-26).** Still open / already tracked (Low); re-verified at
  `sdk/src/odbc/result_set.rs:2418-2425`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 1 (matched;
  still open).

### CMP016 — B3 — refuted — column-wise bind offset

- **Claim.** `SQL_ATTR_ROW_BIND_OFFSET_PTR` is ignored for column-wise binding.
- **Refutation.** The SQLBindCol "Buffer Addresses" table says Binding Offset
  is 0 "if column-wise binding is used or if ... `SQL_ATTR_ROW_BIND_OFFSET_PTR`
  is a null pointer"; `bind_offset` implements exactly that
  (`sdk/src/odbc/result_set.rs:1533-1539`), and `bound_address` implements the
  formula (`:1470-1481`). The frozen specs pin it
  (`docs/test-specs/phase-5/sql-array-binding.md:688`,
  `sql-row-wise-binding.md:571-574`). The review inverted the rule.
- **Status (2026-12-26).** Refuted; re-verified at
  `sdk/src/odbc/result_set.rs:2359-2365,2293-2304`. No task.

### CMP017 — B4 — Medium — separate indicator/length buffers and descriptor binding

- **Defect.** `ColumnBinding` has one `indicator` address
  (`sdk/src/odbc/descriptor.rs:282-293`); `SQLBindCol` is the only writer of
  `records[index].binding` (`:1262-1279`); `set_record_pointer` stores
  `SQL_DESC_DATA_PTR`/`INDICATOR_PTR`/`OCTET_LENGTH_PTR` in `overrides`
  (`:2022-2045`), but `bound_columns()` filters `record.binding` only
  (`:1570-1576`). So an ARD record N>0 bound through
  `SQLSetDescField(SQL_DESC_DATA_PTR)` / `SQLSetDescRec` is never fetched —
  the column is silently unbound, contradicting `docs/odbc-support.md:139`.
  `write_bound_row` also writes NULL and length to the single indicator
  (`result_set.rs:1138-1350`), so an application that points
  `SQL_DESC_INDICATOR_PTR` and `SQL_DESC_OCTET_LENGTH_PTR` at different cells
  never gets the length.
- **Authority.** SQLBindCol: "If the indicator buffer and the length buffer
  are separate buffers, the indicator buffer can return only `SQL_NULL_DATA`,
  whereas the length buffer can return all other values";
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17.
  SQLSetDescField: it "can be called to change the binding buffers ... without
  calling SQLBindCol or SQLBindParameter";
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17.
  Record 0's single length/indicator cell is the deliberate decision-12 design
  (`docs/test-specs/phase-9/sql-fetch-scroll.md:1595-1622`) and stays.
- **Fix shape.** Add `octet_length` to `ColumnBinding`; write NULL to the
  indicator and lengths to the octet-length address (fall back to the
  indicator when it is 0); make `bound_columns()` synthesize a binding from a
  per-record `DATA_PTR` override (and honor the two pointer overrides), or
  reject the setter with `HYC00` — never accept a write that fetch ignores.
- **Status (2026-12-26).** Fixed: `sdk/src/odbc/descriptor/binding.rs:10-26`
  `octet_length`; `sdk/src/odbc/descriptor/record.rs:256`
  `effective_column_binding`; `sdk/src/odbc/descriptor/mod.rs:1077-1089`
  `bound_columns_into`. Prior status: ACCEPT (Medium), tasked as the new
  `10-type-binding-conformance`.

### CMP018 — F1 — Critical — SQL_C_LONG/SHORT/TINYINT rejected on output

- **Defect.** `is_known_c_type` omits 4/5/-6
  (`sdk/src/odbc/convert/types.rs:83-85,109-149`); `is_known_parameter_c_type`
  adds them only for `SQLBindParameter` (`:155-157`). The output gates are
  `ResultSet::get_data` (`result_set.rs:775-782`), `SQLBindCol`
  (`ffi/statement.rs:2228-2235`), the bookmark path (`:2166-2173`), and the ARD
  concise-type setter (`descriptor.rs:1690`).
- **Impact.** pyodbc's `GetDataLong` calls `SQLGetData` with `SQL_C_LONG` /
  `SQL_C_ULONG` for `SQL_TINYINT`/`SQL_SMALLINT`/`SQL_INTEGER`; every signed
  integer column fails with `HY003`, so `fetchone()` raises. Older C/C++ and
  VB/ADO-era code binds them too. The Windows DM does not remap them.
- **Authority.** Appendix D "C Data Types" footnote [j]: a 3.x driver that
  should work with 2.x applications should support `SQL_C_SHORT`,
  `SQL_C_LONG`, and `SQL_C_TINYINT` because the DM passes them through; they
  share the signed 3.x layouts.
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17
  SQLGetData's `HY003` row is `(DM)`-scoped to an invalid *TargetType*, so a
  driver-returned `HY003` for a valid C identifier is itself nonconformant.
- **Fix shape.** Normalize 4→`SQL_C_SLONG` (-16), 5→`SQL_C_SSHORT` (-15),
  -6→`SQL_C_STINYINT` (-26) before all four output gates; keep the original
  value for `SQLGetDescField` round-trips; do not change the input parameter
  path. `c_type_size` already covers all three.
- **Tests/docs.** `test-harness/tests/statement_get_data.rs:105` uses 4 as its
  "unknown C identifier" sentinel; change that sentinel and add success cases
  for 4/5/-6. `statement_bind_col.rs:610` uses 9999 (no change).
  `docs/conversion-matrix.md:354-360` documents the `HY003`;
  `docs/deferred.md:3063-3076` is the open record to resolve;
  `docs/odbc-support.md:82` overstates the matrix.
- **Status (2026-12-26).** Fixed: `sdk/src/odbc/convert/types.rs:136-138,182-184,284-291`
  `CType` `Long`/`Short`/`Tinyint` and `normalized()`;
  `sdk/src/odbc/convert/to_c.rs:117,1702-1704` maps to signed 3.x types. Prior
  status: ACCEPT (Critical), tasked as the new `10-type-binding-conformance`.

### CMP019 — F2 — Medium — parameter arrays forwarded, never executed

- **Facts.** `StatementAttributes::owns` omits the six `SQL_ATTR_PARAM*`
  identifiers (`sdk/src/odbc/attributes.rs:258-283`); they are forwarded as
  raw integers, pointer values included (`ffi/statement.rs:7627-7633,7470-7473`);
  `parameter_values` reads element 0 only (`convert/parameter.rs:514-519,600-609`).
- **Mitigation the review understates.** The mock and both sample backends
  reject the group with `HYC00`
  (`test-harness/tests/statement_attributes.rs:885-910`;
  `csv_backend.rs:672-692`), so the shipped path fails loudly. Silent row loss
  needs a sidecar that accepts the attributes, which the documented contract
  tells sidecars not to do.
- **Real host defect the review missed.** `SQLSetDescField`/`SQLSetDescRec`
  accept `SQL_DESC_ARRAY_SIZE` (and `BIND_TYPE`/`BIND_OFFSET_PTR`) on an APD
  (`descriptor.rs:965-1021,1893-1926`), but execution never consults it, so an
  ODBC-correct `SQLSetDescField(apd, 0, SQL_DESC_ARRAY_SIZE, 10)` silently
  sends one row with no `HYC00`/`01S02`. That path is host-owned and is not
  covered by ADR 0012's forwarded-attribute rule.
- **Authority.** SQLSetStmtAttr `SQL_ATTR_PARAMSET_SIZE` (the driver walks the
  set and fills the status/processed arrays) or refuses with `HYC00`/`01S02`.
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17
- **Disposition.** Addressed by ADR 0029 (parameter arrays). The six
  `SQL_ATTR_PARAM*` attributes are host-owned APD/IPD header state (amending
  ADR 0012 decision 3), the host applies the operation array, converts and
  pre-validates each proceeded set, sends `Parameter.values` when the sidecar
  advertises `HelloResponse.supports_parameter_arrays`, and writes the status
  array, processed count, per-row diagnostics, and per-set output parameters
  from `OperationResponse.parameter_rows`; per-set results and row counts ride
  the batch queue (`more_results`). The mock and the Java sample implement the
  value list and advertise the bit; the Rust and C# CSV starters keep the bit
  false and the host keeps the `HYC00` gate against them. The APD descriptor
  gate for `10-type-binding-conformance` is subsumed by the same host-owned
  path.
- **Decision (2026-12-27, owner).** Accept ADR 0029 (parameter arrays); update
  `.claude/rules/odbc-info.md:52-55` to reflect the
  `SQL_PARAM_ARRAY_ROW_COUNTS`/`SQL_PARAM_ARRAY_SELECTS` forwarding. ADR 0029
  status is Accepted; the rule is updated; CMP019 is fixed.
- **Status (2026-12-27).** Fixed — ADR 0029 accepted; rule updated.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table F2
  marks parameter arrays fixed; this ledger now agrees (ADR 0029 accepted and
  `.claude/rules/odbc-info.md:52-55` updated).

### CMP020 — F3 — refuted — SQLFetch after a non-query

- **Claim.** `SQLFetch` returns `HY010` instead of `24000` after an executed
  non-query.
- **Refutation.** The shared `fetch_rowset` gate runs before
  `fetch_forward_only`/`fetch_static` and returns `24000` when
  `stmt.row_count().is_some()` (`sdk/src/odbc/ffi/statement.rs:3247-3302`,
  `:3287`). `SQLFetch`, `SQLFetchScroll`, and `SQLExtendedFetch` all use it.
  The inner `HY010` at `:2959` is unreachable in that state. The behavior
  landed in PR #360 and is pinned by
  `test-harness/tests/statement_fetch.rs:245-299`.
- **Status (2026-12-26).** Refuted; re-verified at
  `sdk/src/odbc/ffi/statement/fetch.rs:1988-1990,2002-2016,2765-2776`. No task;
  the review's suggested test is a duplicate.

### CMP021 — F4 — Low — SQLCloseCursor can leave the cursor open

- **Facts.** `release_cursor` takes `stmt.result` only on a successful reply
  (`sdk/src/odbc/ffi/statement.rs:139-183`); a sidecar error or transport
  failure keeps the buffered cursor, and the transport arm returns `08S01`.
- **Adjudication.** By design / partial. The reference does not require a
  local close (SQLCloseCursor lists `24000/HY000/HY010/HYT01`; SQLFreeStmt lists
  `HY000/HY010/HYT01/HY092`), and the behavior is documented
  (`docs/odbc-support.md:85-86`) and pinned by
  `test-harness/tests/statement_close_cursor_release.rs:176`. The review's
  `SWI 01000` remedy is a design preference. Residue: the transport arm's
  `08S01` is not in either function's SQLSTATE table; it is noted with D5 but
  not tasked because the cursor-retention behavior itself is intentional.
- **Status (2026-12-26).** Accepted by design (Low); re-verified at
  `sdk/src/odbc/ffi/statement/attributes.rs:400`. No task.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 2 (matched; by
  design).

### CMP022 — F5 — Medium — ODBC 2.x applications get 3.x datetime SQL types

- **Defect.** `odbc_version` is stored (`sdk/src/odbc/handles/env.rs:38,59`)
  and only set/read as an attribute (`ffi/env.rs:54,73,84,195`); nothing maps
  SQL types. `describe_col` writes `narrow(column.type_code)` as-is
  (`ffi/statement.rs:4093-4095`); `SQLDescribeParam` writes
  `metadata.data_type` as-is (`:2072-2074`); `type_info.rs:72-96` emits only
  93; catalog `DATA_TYPE` columns pass through from the sidecar.
- **Impact.** An app that sets `SQL_OV_ODBC2` (MS Query, legacy Crystal
  Reports/Access-era tools) gets 91/92/93 from `SQLDescribeCol`,
  `SQLColAttribute`, `SQLDescribeParam`, `SQLGetTypeInfo`, and the catalog
  functions, where it only knows 9/10/11, so date columns appear unknown or are
  skipped.
- **Authority.** "Datetime Data Type Changes": the change affects
  `SQLDescribeCol`, `SQLDescribeParam`, `SQLColAttribute`, `SQLColumns`,
  `SQLGetTypeInfo`, `SQLProcedureColumns`, `SQLStatistics`, and
  `SQLSpecialColumns`; under `SQL_OV_ODBC2` those return 9/10/11, and
  `SQLGetTypeInfo(SQL_ALL_TYPES)` must contain both 9/10/11 and 91/92/93 rows
  regardless of version.
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/datetime-data-type-changes?view=sql-server-ver17
- **Scope the review missed.** ODBC 2.x also switches approximate-numeric
  `COLUMN_SIZE` from decimal to binary precision in the four catalog
  functions; `SQLGetTypeInfo(9/10/11)` currently returns zero rows.
- **Fix shape.** One `sql_type_for_app(env, t)` (91→9, 92→10, 93→11 under
  ODBC2) applied in describe/col-attribute/describe-param and at catalog
  install; add 9/10/11 and 91/92/93 rows to `SQL_ALL_TYPES`; switch the
  ODBC2 approximate-numeric `COLUMN_SIZE` in `SQLColumns`, `SQLGetTypeInfo`,
  `SQLProcedureColumns`, and `SQLSpecialColumns`.
- **Status (2026-12-26).** Fixed: `sdk/src/odbc/handles/env.rs:414-425`
  `sql_type_for_app`; `sdk/src/odbc/ffi/statement/fetch.rs:3137,3377`;
  `sdk/src/odbc/ffi/statement/exec.rs:3034`;
  `sdk/src/odbc/ffi/statement/mod.rs:98-131`; `sdk/src/odbc/type_info.rs`
  `BASIC` 18 types includes 9/10/11 and 91/92/93. Prior status: ACCEPT
  (Medium), tasked as the new `10-type-binding-conformance`.

### CMP023 — F6 — Medium — capability metadata and type names

- **Defect.** `basic_types()` is a fixed seven rows (`-9, -7, 3, 4, 8, 12, 93`)
  with SQL Server spellings (`"nvarchar"`, literal prefix `N'`)
  (`sdk/src/odbc/type_info.rs:72-101`); `get_info` defaults a defined-but-
  unmapped InfoType to 0/`""`/`"N"` (`info.rs:68-76`), and the INI override is
  consulted only inside the `host_value` branch (`:100-119`), so
  `INFO_OVERRIDE_NAMES` cannot fix the defaulted values. The named ids return
  `SQL_AGGREGATE_FUNCTIONS` (169) = 0, `SQL_CORRELATION_NAME` (74) =
  `SQL_CN_NONE`, `SQL_IDENTIFIER_CASE` (28) = 0, `SQL_QUOTED_IDENTIFIER_CASE`
  (93) = 0, `SQL_MULT_RESULT_SETS` (36) = "N", `SQL_SEARCH_PATTERN_ESCAPE`
  (14) = "", and `SQL_MAX_STATEMENT_LEN` (105) = 0, while `SQL_SQL_CONFORMANCE`
  is `SQL_SC_SQL92_ENTRY` (`info.rs:612`).
- **Adjudication (partial).** The reference explicitly permits a partial
  `SQLGetTypeInfo` list and result columns outside it, and defines 0 as the
  not-applicable return for a `SQLUSMALLINT` InfoType, so "missing BIGINT/DATE
  rows" and "0 is invalid" are overstated. The real defects are: (a)
  `SQL_IDENTIFIER_CASE` = 0 and `SQL_QUOTED_IDENTIFIER_CASE` = 0 are not
  defined enum values; (b) `SQL_MULT_RESULT_SETS = "N"` contradicts the
  implemented `SQLMoreResults`; (c) an empty `SQL_SEARCH_PATTERN_ESCAPE`
  breaks `_`/`%` escaping in catalog filters; (d) the SQL-92-Entry claim
  contradicts zero aggregate/correlation capabilities; (e) SQL Server
  `TYPE_NAME`/`N'` values are wrong DDL for PostgreSQL/Trino backends and
  `TYPE_NAME` is what applications use in `CREATE TABLE`; (f) the override
  cannot reach defaulted InfoTypes. `SQL_MAX_STATEMENT_LEN` is B1.
- **Authority.** SQLGetInfo (valid enumerated values; the SQL-92 conformance
  note), https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17;
  SQLGetTypeInfo, https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgettypeinfo-function?view=sql-server-ver17.
- **Fix shape.** Expand the fallback type table with ANSI names and the rows
  the host can produce (`SQL_CHAR`, `SQL_WCHAR`, `SQL_VARCHAR`, `SQL_WVARCHAR`,
  `SQL_SMALLINT`, `SQL_BIGINT`, `SQL_REAL`, `SQL_VARBINARY`, `SQL_TYPE_DATE`,
  `SQL_TYPE_TIME`, `SQL_TYPE_TIMESTAMP`), keeping the 19 columns; set valid
  values consistent with the advertised conformance (`SQL_IC_UPPER`/`MIXED`,
  `SQL_IC_SENSITIVE`, `SQL_CN_ANY`, `SQL_AF_ALL`, a basic
  `SQL_SQL92_PREDICATES` set, `"Y"` for multi-result sets, `"\\"` for the
  escape); move the override lookup above the `host_value` branch. Do not add
  a sidecar-supplied type-info request here (record it as a follow-up); do not
  change `SQL_TXN_CAPABLE` (H2/ADR).
- **Status (2026-12-26).** Fixed: `sdk/src/odbc/info.rs:132-136` override
  lookup before advertised/host/default; `:609-639` valid values;
  `sdk/src/odbc/type_info.rs` 18 ANSI-named types. Prior status: ACCEPT
  (Medium, partial), tasked as the new `10-type-binding-conformance`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 M1 (residual: ~80
  defined `SQLGetInfo` types still return the format default; raised as CMP026).

### CMP024 — F7 — Low — mid-rowset transport errors lose consumed rows

- **Facts.** `fetch_forward_only` and `fetch_static` fill `outcomes`, write the
  bound buffers, and then return `handle_request_failure` if the next-page
  RPC fails (`sdk/src/odbc/ffi/statement.rs:3055-3084,3625-3630`), without
  setting `ROWS_FETCHED_PTR` or the status array.
- **Adjudication.** By design / partial. The SQLFetch reference says the
  contents of the rowset buffers are undefined when the function does not
  return SUCCESS/SWI, and a whole-function error returns `SQL_ERROR`; the
  review's "return SWI and set the rows-fetched count" is not required. The
  residual is unrecoverable forward-only data loss, a quality limitation, not
  a wrong return contract. No deferred entry exists because the current return
  is reference-conformant; a future cursor-level retry design could revisit
  it.
- **Status (2026-12-26).** Accepted by design (Low); re-verified at
  `sdk/src/odbc/ffi/statement/fetch.rs:1752-1762,1811-1821`. No task.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 7 (matched; by
  design).

### Cross-cutting observations (adjudicated)

- **X1 — SQL_TXN_CAPABLE width (verifier A) — REFUTED.** Verifier A claimed
  id 26 is `SQL_TXN_CAPABLE` and is written at 4 bytes into a 2-byte cell. Id
  26 is `SQL_DEFAULT_TXN_ISOLATION` (SQLUINTEGER); `SQL_TXN_CAPABLE` is 46 and
  is already in the `SmallInt` group (`sdk/src/odbc/info.rs:243`), so the write
  width is correct. The mislabel is the unit-test comment/name at
  `info.rs:1201-1202` ("SQL_TXN_CAPABLE (26)"); fix the wording when next
  touched, not a driver defect. The review's id 46 is right.
- **X2 — SQLFreeHandle(STMT) during SQL_NEED_DATA — ACCEPT, folded into H5.**
- **X3 — server-reported disconnect failure has the same teardown-then-error
  shape — ACCEPT, folded into H1.** Any H1 fix covers both arms.
- **X4 — a transport failure permanently kills the ENV — BY DESIGN.** The
  fatal mapping and no-reopen are pinned by ADR 0007 and the phase-7 transport
  contract (architecture ledger 3.2). It amplifies H1; the docs should say the
  ENV must be freed and reallocated, which the H1 change can add.
- **X5 — SQLGetConnectAttr(AUTOCOMMIT) is forwarded — folded into H2 (ADR).**
- **X6 — SQLGetDiagRecW widens raw state bytes — folded into D2** (fix at
  `DiagSink`, not the entrypoint).
- **X7 — SQLGetDiagField returns SQL_ERROR for an undefined-but-defined field —
  folded into D3.**
- **X8 — APD `SQL_DESC_ARRAY_SIZE` silently ignored — folded into F2 and
  tasked.**
- **X9 — SQLGetTypeInfo(SQL_ALL_TYPES) must include 9/10/11 and 91/92/93 —
  folded into F5.**
- **X10 — ODBC2 approximate-numeric COLUMN_SIZE — folded into F5.**
- **X11 — systemic ANSI byte-cut truncation across all `write_bytes` callers —
  B2 is already recorded; D6 tasks only the diagnostic text paths.**
- **X12 — SQL-92-Entry conformance contradicts zero aggregate/correlation and
  SQL_TC_NONE — split: capability defaults in F6, transaction policy in H2
  (ADR).**

### Accepted by design

- **H3** — a driver-level ENV allocation failure has no diagnostic handle; the
  reference prescribes DM `IM004`, and the stderr detail is the documented
  supportability path (`sdk/src/odbc/ffi/allocation.rs:38-40`).
- **H6** — null `OutputHandlePtr` `HY009` and before-version DBC `HY010` are
  `(DM)`-scoped; the preset ODBC 3 version is documented design and direct-FFI
  callers rely on it; `HY024` for `SQL_OV_ODBC3_80` is defensible for a 3.5
  driver.
- **F4** — a failed cursor release keeps the buffered cursor open by design,
  documented in `docs/odbc-support.md:85-86` and pinned by
  `test-harness/tests/statement_close_cursor_release.rs:176`.
- **F7** — the SQLFetch reference leaves rowset buffers undefined on a
  non-SUCCESS/SWI return; `SQL_ERROR` is conformant. The mid-rowset loss is a
  limitation, not a spec violation.
- **X4** — a fatal transport error is not reopened (ADR 0007; phase-7 spec).

### Already tracked

- **H4** — direct-host childless connected-DBC free is an accepted divergence;
  the DM's `HY010` is `(DM)`. `docs/deferred.md:2765-2788`.
- **D7** — `SQLRowCount` `SQL_NO_DATA` after a zero-row intermediate DML
  follows the SQLMoreResults page; the capture stays a permanent deviation.
  `docs/deferred.md:3662-3682`; `docs/odbc-support.md:83`.
- **B2** — one-shot bound-column DBCS truncation is unchanged by design; the
  reference is silent. `docs/deferred.md:4223-4238` and `:4110-4127`.
- **D1** — already queued as `10-wire-evolution` Part 3 (multi-record
  diagnostics). The extension adds D2–D4 detail, not a new task.

### Refuted

- **B3** — column-wise binding offset is 0 per the SQLBindCol "Buffer
  Addresses" table; the code matches and the frozen specs pin it
  (`sql-array-binding.md:688`, `sql-row-wise-binding.md:571-574`).
- **F3** — `fetch_rowset` returns `24000` for an executed statement with no
  result set (`ffi/statement.rs:3287`); fixed in #360 and pinned by
  `statement_fetch.rs:245-299`.
- **X1** — the `SQL_TXN_CAPABLE` 4-byte/2-byte overrun; id 26 is
  `SQL_DEFAULT_TXN_ISOLATION`, and id 46 is already 2 bytes.

### Needs an ADR

2026-12-26: both items are now **Disputed — human decision required** (see the
Disputed section above); the code has landed and the ADRs are Proposed.

- **H2 — host-owned autocommit and transaction policy.** The host forwards
  `SQL_ATTR_AUTOCOMMIT` while `SQLEndTran` is a no-op and
  `SQL_TXN_CAPABLE = SQL_TC_NONE`, and the shipped sidecars reject every
  connect attribute with `HYC00`, so pyodbc's default connect fails. Two
  designs reverse ADR 0012 decision 3: (1) autocommit-only host gate — store
  ON, answer `01S02` and keep ON for OFF, answer `SQLGetConnectAttr` locally,
  do not forward 102; (2) real transactions — add an `EndTran` RPC and a
  `supports_transactions` capability, forward 102/SQLEndTran, and report
  `SQL_TXN_CAPABLE` from the capability. The `SQL_SQL_CONFORMANCE =
  SQL_SC_SQL92_ENTRY` contradiction is part of the decision. No task until the
  ADR records the choice.
- **F2 — full parameter-array support.** Addressed by ADR 0029: host-owned
  `SQL_ATTR_PARAM*` attributes (amending ADR 0012 decision 3), `Parameter.values`
  and `OperationResponse.parameter_rows`, and the capability-gated array path.
  The mock and the Java sample implement it and advertise the bit; the Rust and
  C# CSV starters keep the bit false and the host keeps the `HYC00` gate
  against them.

### Queue mapping

2026-12-26: the recurring audit minted no new finding and no new task; the
2026-12-16 mapping below is the historical record.

- `10-call-lifetime` (lane 1) — **H1** (SQLDisconnect `01002` after local
  teardown, both arms; fixture/doc changes) and **H5** (need-data `HY010`
  gates on the other entrypoints, `SQLFreeHandle(STMT)` need-data gate; Part 2
  already clears `data_at_execution` on cancel). Extra touches:
  `sdk/src/odbc/ffi/connection.rs`, `sdk/src/odbc/ffi/allocation.rs`,
  `test-harness/tests/transport_failures.rs`,
  `test-harness/tests/statement_parameter_execution.rs`,
  `docs/conformance-matrix.md`,
  `docs/test-specs/phase-3/sql-param-data-put-data.md`.
- `10-wire-evolution` (lane 2) — **D1** (already Part 3), **D2** (SQLSTATE
  sanitize/class), **D3** (all defined diag fields, undefined field returns
  success, row/column on bound-row errors), **D4** (rank/eviction, `01S01`
  order, preserve `SQL_ERROR`), **D5** (NoEnvironment → `08S01`, auth →
  `08001`; cancel stays per ADR 0002), **D6** (diagnostic prefix and
  whole-character diagnostic text), **B1** (`SQL_MAX_STATEMENT_LEN` and the
  over-cap state). Extra touches: `sdk/src/odbc/ffi/connection.rs`,
  `sdk/src/odbc/ffi/strings.rs`. D2, D4, D5, and D6 completed by
  `phase-10-part-6-diagnostics` (`docs/test-specs/phase-10/diagnostic-completeness.md`);
  D3 landed separately in `sql-get-diag-field-record-fields`; B1 was already
  satisfied by `10-statement-text-cap` (#817) and verified here.
- `10-type-binding-conformance` (new, lane 2) — **B4**, **F1**, **F2** (APD
  gate only), **F5**, **F6**. Branch `feat/type-binding-conformance`; spec
  `docs/test-specs/phase-10/type-binding-conformance.md`; depends on
  `10-wire-evolution` for the shared `sdk/src/odbc/ffi/statement.rs`,
  `info.rs`, `type_info.rs`, and test-harness files.
- `10-transport-runtime`, `10-read-path-cost`, `10-server-resource-bounds` —
  no compliance finding. Their scope stays architecture/performance/memory.
- No task: H2 (ADR), H3, H4, H6, D7, B2, B3, F3, F4, F7, X1, X4.

Counts: **14 accepted and tasked** (H1, H5, D1–D6, B1, B4, F1, F2, F5, F6),
**1 accepted but needs an ADR** (H2), **4 accepted by design** (H3, H6, F4,
F7), **3 already tracked** (H4, D7, B2), **2 refuted** (B3, F3), and **4
sub-claims corrected** (X1 width, F2 mitigation, F6 "all zero", F7 return
contract).

### Suggested order

2026-12-16 order (historical; the 2026-12-26 order for the remaining open and
disputed items is above). Ranked by client impact, within the grouped PRs:

1. **F1** (Critical, pyodbc signed-integer fetch) — first in
   `10-type-binding-conformance`.
2. **H2** (High, pyodbc default connect / silent commit) — the ADR decision
   gates the fix; without it the reference sidecar rejects `AUTOCOMMIT=OFF`.
3. **H1** (High, leaked DBCs after a sidecar crash) — first in
   `10-call-lifetime`.
4. **D2/D3/D4** (Medium, diagnostics clients read) and **B1** (Medium, large
   generated SQL) in `10-wire-evolution`.
5. **F5/F6/B4** (Medium, type and binding conformance) in
   `10-type-binding-conformance`.
6. **H5** (Low, DM-screened state gate), **D5/D6** (Low/Medium diagnostic
   polish), then the recorded/by-design items.

## Recurring compliance audit

This ledger is now the cumulative deliverable of the `compliance-audit` skill
(`.claude/skills/compliance-audit/SKILL.md`). The 2026-12-16 Grok intake above
uses round-4 IDs; the recurring audit continues at the next unused `CMP` number
after the intake and never mints a round-4 ID. It covers ODBC 3.5 compliance and the
error/diagnostics surface:
handle state transitions, SQLSTATE mapping, `SQLGetDiagRec`/`SQLGetDiagField`,
truncation, redaction, `HY000` fallbacks, buffer and encoding rules, fetch and
parameter edge cases, `SQLGetInfo`/`SQLGetFunctions` answers, escape
translation, and autocommit/transactions.

Run it with `.\scripts\audit.ps1 -Kind compliance` or `/compliance-audit`. The
guard is
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/compliance/agreed-findings.md -Prefix CMP -BaselineRef HEAD`.
A repeated or scheduled run must merge, not replace: re-verify every prior
round-4 and `CMP` finding, mark it `fixed` only with evidence, and never renumber,
reuse, or delete an ID.

## Grok review reconciliation (2026-12-27)

Provenance: `.local/grok-reviews/04-odbc-compliance-review.md` (Grok, Pass 4
re-run, reviewed `main` `8bda09a2`, 2026-12-24). Reconciled 2026-12-27 against
this ledger at `b1dc7d0c` (code identical to the audit base `2120401d`). The
review's 17 findings (2 High, 5 Medium, 10 Minor) are diffed by substance, not
ID. Every Grok-only finding was re-verified in code at `b1dc7d0c`; five of them
(CMP029–CMP033) were fixed between Grok's reviewed commit and the audit base. No
source, test, spec, baseline, or configuration changed in this reconciliation.

Counts: **8 matched** (H1, Minors 1–7), **9 Grok-only** (H2, M1–M5, Minors
8–10; added as CMP025–CMP033), **0 ours-only findings** (all 24 round-4 findings are in
Grok's progress table; three ours-only sub-claims are listed below).

### Matched findings

| Grok | Grok severity | Deliverable entry | Disposition / note |
|---|---|---|---|
| H1 | High | CMP002 (H2, decided 2026-12-27; fixed 2026-12-29, task `c4-2-end-tran-gate`) | `SQL_AUTOCOMMIT_OFF` refused with `HYC00` for non-transaction sidecars; Grok recommends `01S02` substitution (design option 1 in the Disputed section). Owner decision: agree with option (1) but ask the sidecar `SQL_TXN_CAPABLE` and use it. Fixed with the `SQL_TXN_CAPABLE` gate and `01S02`/ON substitution. |
| Minor 1 | Low | CMP015 (B2, open) | Bound ANSI character truncation can split a DBCS character. |
| Minor 2 | Low | CMP021 (F4, by-design) | `SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)` can leave the cursor open. |
| Minor 3 | Low | CMP003 (H3, by-design) | `SQLAllocHandle(ENV)` failure has no diagnostic. |
| Minor 4 | Low | CMP004 (H4, open/tracked) | `SQLFreeHandle(DBC)` does not check `connected`. |
| Minor 5 | Low | CMP006 (H6, by-design) | Small allocation and version gaps. |
| Minor 6 | Low | CMP013 (D7, by-design) | `SQLRowCount` can return `SQL_NO_DATA` after `SQLMoreResults`. |
| Minor 7 | Low | CMP024 (F7, by-design) | Mid-rowset transport error loses rows already copied. |

Grok's progress table also confirms the status of all 24 Dec 16 findings
(CMP001..CMP024): F1, H1, H5, D1–D6, B1, B4, F5, F6 fixed; H2 partly fixed
(CMP002 decided 2026-12-27, fixed 2026-12-29 by task `c4-2-end-tran-gate`);
H3, H6, D7, F4, F7 by
design; H4, B2 tracked; B3, F3 refuted; F2 fixed in code (CMP019 decided
2026-12-27: ADR 0029 accepted and `.claude/rules/odbc-info.md:52-55` updated).

### Grok-only findings (added as CMP025–CMP033)

| Grok | New ID | Severity | One line | Status |
|---|---|---|---|---|
| H2 | CMP025 | High | gRPC `DeadlineExceeded` maps to fatal `Protocol`; a query timeout can shut down the session instead of `HYT00` | fixed (2026-12-28, task CMP025) |
| M1 | CMP026 | Medium | Many defined `SQLGetInfo` types still return the format default (residual of CMP023/F6) | fixed (2026-12-29, task CMP026) |
| M2 | CMP027 | Medium | ODBC escape sequences are only partly translated (default `tsql` profile lacks Appendix E renames; `postgres` pass-through) | open |
| M3 | CMP028 | Medium | `SQLGetFunctions` reports `SQLBrowseConnect` as supported even when the sidecar cannot do it | fixed (2026-12-29, task CMP028) |
| M4 | CMP029 | Medium | Bound-column interval reads ignore the ARD interval precision | fixed (#955; bound-column; streamed output-parameter residual noted) |
| M5 | CMP030 | Medium | `SQLBulkOperations` ignores the ARD `SQL_C_NUMERIC` precision and scale | fixed (#955) |
| Minor 8 | CMP031 | Low | `SQLBulkOperations`/`SQLSetPos` data-at-execution columns return `HYC00` instead of `SQL_NEED_DATA` | fixed (data-at-execution-phase-gaps) |
| Minor 9 | CMP032 | Low | `SQLSetEnvAttr` is not gated while a streamed output parameter is available | fixed (data-at-execution-phase-gaps) |
| Minor 10 | CMP033 | Low | Java sample keeps catalog-less identity under `SQL_ATTR_METADATA_ID = SQL_TRUE` for statistics, special columns, and privileges | fixed (sql-attr-metadata-id-async-adr-closeout) |

### Ours-only findings (missed by Grok)

No finding is ours-only: all 24 round-4 findings are in Grok's progress table. Three
ours-only sub-claims are not in Grok's review:

| Deliverable entry | Ours-only sub-claim |
|---|---|
| CMP002 (X1) | `SQL_TXN_CAPABLE` is id 46 (2 bytes), not id 26 (`SQL_DEFAULT_TXN_ISOLATION`); the width is correct. |
| CMP019 (F2) | The APD `SQL_DESC_ARRAY_SIZE` descriptor path was silently ignored; subsumed by ADR 0029. |
| CMP022 (F5) | ODBC 2.x also switches approximate-numeric `COLUMN_SIZE` from decimal to binary precision in the four catalog functions. |

### New findings (CMP025–CMP033)

#### CMP025 — H2 — High — gRPC DeadlineExceeded is treated as a fatal protocol error

- **Defect.** `with_deadline` attaches the operation deadline as `grpc-timeout`
  (`sdk/src/ipc/grpc.rs:683-700`). `map_status` maps `Cancelled`, `Unavailable`,
  auth codes, `FailedPrecondition`, `ResourceExhausted`, the message-limit text,
  and handler-panic `Internal`; every other code, including
  `Code::DeadlineExceeded`, falls to `IpcError::Protocol`
  (`sdk/src/ipc/grpc.rs:807-826`). `is_fatal` treats `Protocol` as fatal
  (`:842-847`); `transport_applied_fate` does not list `Protocol`
  (`sdk/src/error.rs:572-582`); `request_failure` sets `Fate::ShutdownTransport`
  for a non-per-request error (`sdk/src/odbc/response.rs:42-73`), and only
  `IpcError::Timeout` gets the timeout SQLSTATE (`:48-56`).
- **Impact.** When the client-side gRPC deadline expires before the host's own
  timer, tonic reports `DeadlineExceeded`; the host reports `08S01` and shuts
  the session down instead of `HYT00`/`HYT01`. Clients that treat `08S01` as
  connection loss reconnect or drop the connection; every other connection on
  the session fails until the environment is freed.
- **Authority.** The wire rule says a missed deadline cancels only that RPC and
  keeps the session usable (`.claude/rules/wire-protocol.md:150`);
  `docs/developer/sidecar-guide.md:1335-1342` says the server answers `HYT00` in
  the envelope, not a gRPC `DeadlineExceeded` status.
- **Fix shape.** Map `Code::DeadlineExceeded` to the per-request timeout
  (`IpcError::Timeout`) so the call returns `HYT00`/`HYT01` and the session
  stays alive; add a unit test next to the message-limit case in
  `status_mapping_is_explicit` (`sdk/src/ipc/grpc.rs:1943`).
- **Decision (2026-12-27, owner).** Option 1: keep the ODBC timeout attributes
  (`SQL_ATTR_QUERY_TIMEOUT`/`SQL_ATTR_LOGIN_TIMEOUT`/`SQL_ATTR_CONNECTION_TIMEOUT`)
  as the deadline source and map `Code::DeadlineExceeded` to `IpcError::Timeout`
  so the call returns `HYT00`/`HYT01` and the session stays usable. Option 2
  (`SQL_STILL_EXECUTING`) is not chosen.
- **Status (2026-12-28).** Fixed (task CMP025). `map_status` maps
  `Code::DeadlineExceeded` and tonic's server timeout cancellation to
  `IpcError::Timeout { deadline_ms }` with the call's whole-millisecond budget
  (`sdk/src/ipc/grpc.rs`); `request_failure` posts `HYT00`/`HYT01` and the
  session stays usable. Tests: `deadline_exceeded_maps_to_a_per_request_timeout`
  and `a_server_expired_grpc_timeout_is_a_per_request_timeout`. From the Grok
  review reconciliation (Grok 2026-12-24 H2); re-verified at HEAD `b1dc7d0c`.

#### CMP026 — M1 — Medium — many defined SQLGetInfo types still return the format default

- **Defect.** `get_info` falls to `format.default_value()` for a defined type
  with no cursor, parameter-array, host, capability, override, or advertised
  value (`sdk/src/odbc/info.rs:110-139`); `default_value` returns `"N"` for
  `YesNo`, `""` for `Text`, and 0 for numbers (`:74-81`). `defined_format` lists
  the defined ids (`:322-353`), but `host_value` (`:528-550`) and
  `capability_value` (`:609`) do not answer many of them. Examples:
  `SQL_SUBQUERIES` (95) = 0, `SQL_UNION` (96) = 0, `SQL_LIKE_ESCAPE_CLAUSE`
  (113) = `"N"`, `SQL_DESCRIBE_PARAMETER` (10002) = `"N"` (although
  `SQLDescribeParam` is exported and `SQLGetFunctions` reports it supported
  unless the sidecar lists it unimplemented; `sdk/src/odbc/functions.rs:131,214`),
  `SQL_OUTER_JOINS` (38) = `""`, `SQL_KEYWORDS` (89) = `""`,
  `SQL_PROCEDURE_TERM` (40) = `""`, `SQL_TXN_ISOLATION_OPTION` (72) = 0,
  `SQL_DEFAULT_TXN_ISOLATION` (26) = 0, `SQL_PROCEDURES` (21) = `"N"`,
  `SQL_EXPRESSIONS_IN_ORDERBY` (27) = `"N"`. The Rust sample advertises no
  `get_info_values` (`samples/rust-sample/src/backend/mod.rs:36-37`), so the
  defaults apply.
- **Impact.** Power BI and Tableau use subquery, union, and predicate
  capabilities to decide what SQL to send; with 0 they may avoid `UNION` or
  subqueries, or pull more data. A blank outer-join or keyword answer gives
  generic tools no guidance.
- **Authority.** SQLGetInfo (Information Types table; default values for
  defined but inapplicable types),
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17.
- **Fix shape.** Give the common folding and metadata types honest host
  defaults, or have each sidecar advertise them through `get_info_values`; make
  `SQL_DESCRIBE_PARAMETER` follow the same sidecar capability that
  `SQLGetFunctions` uses.
- **Status (2026-12-29).** Fixed (task CMP026): ten defined InfoTypes now return
  honest connection-scoped host defaults and `SQL_DESCRIBE_PARAMETER` follows
  the `SQLGetFunctions` capability. From the Grok review reconciliation
  (Grok 2026-12-24 M1, residual of Dec 16 F6 / CMP023).

#### CMP027 — M2 — Medium — ODBC escape sequences are only partly translated

- **Defect.** The default dialect is `Tsql` (`sdk/src/odbc/sql_normalize/mod.rs:20-24`);
  the `postgres` profile has `rewrites: Vec::new()` (pass-through) (`:124-131`).
  `EscapeDialect::Tsql` unwraps `{fn name(args)}` generically
  (`sdk/src/odbc/sql_normalize/mappings.rs:66-68`); `ANSI_RENAMES` (`ucase` →
  `UPPER`, `lcase` → `LOWER`, `log` → `LN`, etc.) is used by the `ansi` profile
  only (`:120-125`); `guid`, `call`, `escape`, and `{? = call ...}` pass through
  unchanged (`:634`). `SQL_STRING_FUNCTIONS` advertises `UCASE` and `LCASE`
  (`sdk/src/odbc/info.rs:698-704`).
- **Impact.** With the default profile, `{fn UCASE(x)}` reaches the sidecar as
  `UCASE(x)`, even though the driver says it supports `UCASE`. With
  `SqlDialect=postgres`, no escape is rewritten, so `{d '...'}` and `{fn ...}`
  reach the sidecar with braces. `{call ...}` and `{escape '...'}` pass through
  in every profile. Clients that write escapes (MS Query, Excel, some BI and ORM
  tools) get a syntax error from a backend that does not know ODBC function
  names or brace escapes, unless the DSN sets `SqlDialect=ansi` or the sidecar
  handles them.
- **Authority.** SQLGetInfo `SQL_STRING_FUNCTIONS`; ODBC Appendix E scalar
  functions; the sidecar guide documents the `tsql` profile as the shared ODBC
  escape rewrite and the `ansi` profile as the one with Appendix E scalar
  mappings (`docs/developer/sidecar-guide.md:660-690,800-838`).
- **Fix shape.** Apply the Appendix E renames in the `tsql` profile too; make
  the `postgres` profile at least strip the brace escapes; document which
  escapes each sidecar must handle.
- **Status (2026-12-27).** Open (Medium). From the Grok review reconciliation
  (Grok 2026-12-24 M2); re-verified at HEAD `b1dc7d0c`. Overlaps architecture
  ARC032.

#### CMP028 — M3 — Medium — SQLGetFunctions reports SQLBrowseConnect as supported even when the sidecar cannot do it

- **Defect.** `SQL_API_SQLBROWSECONNECT = 55` is marked supported
  (`sdk/src/odbc/functions.rs:125`), and the test pins `SQL_TRUE` (`:407-416`).
  `SIDECAR_BACKED` does not list `SQL_API_SQLBROWSECONNECT` (`:207-226`), so the
  sidecar's `unimplemented_functions` cannot turn it off. `SQLBrowseConnect`
  returns `HYC00` when the sidecar did not advertise `supports_browse_connect`
  (`sdk/src/odbc/connect.rs:236-242`); the server SDK router default is
  `supports_browse_connect: false` (`crates/flex-odbc-server/src/router.rs:304`).
- **Impact.** A client that checks `SQLGetFunctions(SQL_API_SQLBROWSECONNECT)`
  first is told the function works, then gets `HYC00`.
- **Authority.** SQLGetFunctions: the driver reports whether it supports a
  function; SQLBrowseConnect's `HYC00` row.
- **Fix shape.** Report `SQL_FALSE` for `SQLBrowseConnect` when the connected
  sidecar does not advertise `supports_browse_connect`, the same way
  `SQLGetTypeInfo` follows its capability (`sdk/src/odbc/functions.rs:231-233`).
- **Status (2026-12-29).** Fixed (task CMP028): `SQLGetFunctions` reports
  `SQL_FALSE` for `SQL_API_SQLBROWSECONNECT` (55) in the individual selector,
  the ODBC 2.x array, and the ODBC 3.x bitmap unless the connected sidecar
  advertises `HelloResponse.supports_browse_connect` and does not list
  `SQLBrowseConnect` in `unimplemented_functions`; the export and static table
  entry stay supported. From the Grok review reconciliation
  (Grok 2026-12-24 M3); re-verified at HEAD `b1dc7d0c`.

#### CMP029 — M4 — Medium — bound-column interval reads ignore the ARD interval precision

- **Defect (at Grok's reviewed commit `8bda09a2`).** Bound fetch
  (`write_bound_column`) called `convert(&value, column, binding.target_type,
  binding.buffer_length)`; `convert` always passed `IntervalPrecision::default()`
  (`sdk/src/odbc/convert/to_c.rs:79-91`); the streamed output-parameter read
  (`read_parameter_data`) also used `convert`. `SQLGetData` read the ARD
  `SQL_DESC_DATETIME_INTERVAL_PRECISION` and seconds precision for
  `SQL_ARD_TYPE`/`SQL_C_DEFAULT` (`sdk/src/odbc/ffi/statement/fetch.rs:2709-2718`).
- **Fix landed.** PR #955 (`17758d42`, 2026-12-24) added
  `ard_interval_precision` (`sdk/src/odbc/result_set.rs:1022-1036`) and
  `convert_with_interval_precision` (`sdk/src/odbc/convert/to_c.rs:96-102`);
  `write_bound_column` now reads the ARD record's interval precision
  (`sdk/src/odbc/result_set.rs:1966-1975`). Test:
  `fetch_bound_interval_uses_ard_precision`
  (`test-harness/tests/statement_fetch.rs`). The deferred entries
  `CMP181-sqlfetch-bound-interval-ard-precision` and
  `CMP180-sqlbulkoperations-numeric-ard-precision` were resolved and
  archived (`docs/deferred/archive/2026-12.md:313-337`).
- **Residual.** `read_parameter_data` still calls `convert` with the default
  interval precision (`sdk/src/odbc/result_set.rs:1505`). Whether the APD/IPD
  interval precision should apply to streamed output parameters is not
  established by the reference; no separate finding is minted.
- **Status (2026-12-27).** Fixed (bound-column; #955). From the Grok review
  reconciliation (Grok 2026-12-24 M4); re-verified at HEAD `b1dc7d0c`.

#### CMP030 — M5 — Medium — SQLBulkOperations ignores the ARD SQL_C_NUMERIC precision and scale

- **Defect (at Grok's reviewed commit `8bda09a2`).** `SQLBulkOperations` called
  `parameter::bound_column_value(..., NUMERIC_SOURCE_PRECISION_DEFAULT, 0)`
  (`sdk/src/odbc/ffi/statement/bulk.rs:462-470`), using precision 38
  (`sdk/src/odbc/descriptor/mod.rs:73`) and scale 0 instead of the ARD
  `SQL_DESC_PRECISION`/`SQL_DESC_SCALE`; `SQLSetPos` UPDATE read the ARD
  (`sdk/src/odbc/ffi/statement/fetch.rs:464-469`).
- **Fix landed.** PR #955 (`17758d42`, 2026-12-24) reads
  `record.source_precision()` and `record.source_scale()` from the ARD in the
  bulk path (`sdk/src/odbc/ffi/statement/bulk.rs:485-498,542-548`). Test:
  `bulk_operations_bound_numeric_uses_ard_precision_scale`
  (`test-harness/tests/statement_bulk_operations.rs`).
- **Status (2026-12-27).** Fixed (#955). From the Grok review reconciliation
  (Grok 2026-12-24 M5); re-verified at HEAD `b1dc7d0c`.

#### CMP031 — Minor 8 — Low — SQLBulkOperations/SQLSetPos data-at-execution columns return HYC00 instead of SQL_NEED_DATA

- **Defect (at Grok's reviewed commit `8bda09a2`).** `SQLBulkOperations` and
  `SQLSetPos` returned `HYC00` for data-at-execution columns
  (`sdk/src/odbc/ffi/statement/bulk.rs:438-442`,
  `sdk/src/odbc/ffi/statement/fetch.rs:335-340`); recorded deviation
  `docs/deferred/open.md:46-50`.
- **Fix landed.** `data-at-execution-phase-gaps` (2026-12-24) implemented the
  column data-at-execution flow: `SQLBulkOperations` and `SQLSetPos` return
  `SQL_NEED_DATA` (`sdk/src/odbc/ffi/statement/bulk.rs:329-333,1481-1488,1678-1686`;
  `sdk/src/odbc/ffi/statement/fetch.rs:483,675`), `SQLParamData`/`SQLPutData`
  drive the column chunks, and `SQLCancel` ends the sequence.
  `CMP172-bulk-data-at-execution-need-data` resolved and archived
  (`docs/deferred/archive/2026-12.md:388-413`).
- **Status (2026-12-27).** Fixed (data-at-execution-phase-gaps). From the Grok
  review reconciliation (Grok 2026-12-24 Minor 8); re-verified at HEAD
  `b1dc7d0c`.

#### CMP032 — Minor 9 — Low — SQLSetEnvAttr is not gated while a streamed output parameter is available

- **Defect (at Grok's reviewed commit `8bda09a2`).** `SQLSetEnvAttr` did not
  gate while a statement had a streamed output parameter available; recorded
  deviation `docs/deferred/open.md:41-45`.
- **Fix landed.** `data-at-execution-phase-gaps` (2026-12-24) added the
  environment-wide phase gate: `SQLSetEnvAttr` returns `SQL_ERROR`/`HY010`
  while any live statement under any connection is in the streamed-output phase
  (`SQL_PARAM_DATA_AVAILABLE`) or `SQL_NEED_DATA`
  (`sdk/src/odbc/ffi/env.rs:15-25,66-73`); `SQLGetEnvAttr` stays allowed.
  `CMP182-sqlsetenvattr-streamed-phase-gate` resolved and archived
  (`docs/deferred/archive/2026-12.md:339-363`).
- **Status (2026-12-27).** Fixed (data-at-execution-phase-gaps). From the Grok
  review reconciliation (Grok 2026-12-24 Minor 9); re-verified at HEAD
  `b1dc7d0c`.

#### CMP033 — Minor 10 — Low — Java sample keeps catalog-less identity under SQL_ATTR_METADATA_ID = SQL_TRUE for statistics, special columns, and privileges

- **Defect (at Grok's reviewed commit `8bda09a2`).** The Java sample's
  `StatisticsCatalog`, `SpecialColumnsCatalog`, `TablePrivilegesCatalog`, and
  `ColumnPrivilegesCatalog` used `TableCatalog.identifierMatchesAbsent` for the
  catalog filter under `SQL_TRUE`, matching only the empty identifier, while the
  mock sidecar matches `flex_odbc_test`/`dbo`; recorded deviation
  `docs/deferred/open.md:21-25`.
- **Fix landed.** `sql-attr-metadata-id-async-adr-closeout` (2026-12-24)
  changed the four catalogs to match the catalog identifier against
  `flex_odbc_test` and the schema against `dbo` via
  `TableCatalog.identifierMatches` under `SQL_TRUE`
  (`samples/java-sample/src/main/java/dev/flexconnect/odbc/model/StatisticsCatalog.java:63-64`,
  `SpecialColumnsCatalog.java:63-64`, `TablePrivilegesCatalog.java:49-50`,
  `ColumnPrivilegesCatalog.java:71-72`).
  `CMP177-java-catalog-identity-statistics-privileges` resolved and
  archived (`docs/deferred/archive/2026-12.md:217-249`).
- **Status (2026-12-27).** Fixed (sql-attr-metadata-id-async-adr-closeout).
  From the Grok review reconciliation (Grok 2026-12-24 Minor 10); re-verified at
  HEAD `b1dc7d0c`.

### Disputes / uncertainties

- No finding is disputed. CMP025 (Grok H2) is the only new High finding; it
  contradicts the wire rule's "a missed deadline cancels only that RPC and keeps
  the session usable" sentence and the sidecar guide's statement that the server
  answers `HYT00` in the envelope, not a gRPC `DeadlineExceeded` status.
- CMP002 and CMP019 were decided by the owner on 2026-12-27: CMP002 follows the
  ODBC standard (default autocommit ON, ask the sidecar `SQL_TXN_CAPABLE` and
  use it, autocommit mode decides `SQLEndTran` behavior; option (1) gate for
  `SQL_TC_NONE`); CMP019 accepts ADR 0029 and updates the rule. CMP002 is fixed
  as of 2026-12-29 by task `c4-2-end-tran-gate` (ADR 0036 revised in place,
  still Proposed).
- CMP029 (Grok M4) is fixed for the bound-column path by #955. The streamed
  output-parameter read (`sdk/src/odbc/result_set.rs:1505`) still calls
  `convert` with the default interval precision; whether the APD/IPD interval
  precision should apply to streamed output parameters is not established by the
  reference, so no separate finding is minted.
- CMP026 (Grok M1) is the residual of CMP023 (F6): CMP023 fixed the invalid enums,
  type names, and override lookup; the ~80 defined types that still fall to the
  format default are new.
- CMP027 (Grok M2) overlaps architecture ARC032 (the default `tsql` profile's `{fn}`
  renames); this ledger records the compliance view (escape translation and the
  `SQL_STRING_FUNCTIONS` advertisement).
- CMP033 (Grok Minor 10) is sample-only; the host and mock are unchanged.
