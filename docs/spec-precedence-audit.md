# Specification-precedence audit: capture-over-reference decisions

- **Status:** inventory complete; the follow-up fixes are queued as
  `7-spec-fix-*` and the ambiguous items are tracked below for a later
  decision. This document changes no implementation, capture, ADR history, or
  existing deferred decision.
- **Date:** 2026-12-06
- **Governing rule:** the ODBC 3.5 reference decides behavior and SQLSTATEs; a
  checked-in SQL Server capture is the oracle only where the reference is
  silent or explicitly leaves the behavior driver-defined. A contradicting
  capture is a documented deviation, never the host expectation
  (`CLAUDE.md`, `docs/deferred.md` preamble, ADR 0006's 2026-12-06 superseding
  note).
- **Sources read:** `docs/deferred.md` (by section), ADR 0006, the Phase 5
  test specs, `test-harness/src/function_baseline_replay.rs::PENDING_REPLAY`
  (all 26 entries), the host descriptor/row-count/info/truncation code, and
  the reference pages linked per row.

## Classification

| Code | Meaning | Action |
|---|---|---|
| **(a)** | The reference states a rule; the host follows a contradicting capture. | Flip the host to the reference, keep the capture as a documented deviation. |
| **(b)** | The reference is silent or explicitly driver-defined (or the host already follows the reference and the *capture* is the deviation). | No change; the capture stays. |
| **(c)** | The reference text is genuinely ambiguous (two passages conflict, or a precondition has no defined outcome). | Record the exact question and the page text; decide before changing behavior. |

## (a) Explicit conflicts — host follows the capture

| # | Decision / scenario | Evidence | Required host / test / spec change | Proposed scope |
|---|---|---|---|---|
| A1 | `SQLGetDescField` on an unset IPD or IRD `SQL_DESC_ROWS_PROCESSED_PTR` returns `HY091`; the reference types it `SQLULEN *`, IRD/IPD R/W, default null pointer. The write path already accepts it. | ADR 0006:106-112; `docs/deferred.md:1565-1583`; host `sdk/src/odbc/descriptor.rs:726-747` (`header_pointer` returns `None` for an unset IRD/IPD) and `sdk/src/odbc/ffi/statement.rs:4697-4703` (`HY091`). Reference: [SQLSetDescField](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17) header table row `SQL_DESC_ROWS_PROCESSED_PTR` = `SQLULEN *`, `IRD: R/W IPD: R/W`, `IRD: Null ptr IPD: Null ptr`. | Return success with a null pointer for an unset IRD/IPD header; keep `HY016` on an IRD record write and `07009` on an IPD record-0 write (already reference-correct). Add host unit tests for both defaults. Keep captured `get_desc_field_header_defaults` (`HY091`) as an explicit `PENDING_REPLAY` deviation with the reference reason. Amend ADR 0006 with a superseding note. | `7-spec-fix-desc-rows-processed-ipd` (queued): `sdk/src/odbc/descriptor.rs`, `sdk/src/odbc/ffi/statement.rs` comments, ABI test, `test-harness/src/function_baseline_replay.rs`, spec. **Include the IRD read default** even though only the IPD is captured; the reference classifies the IRD R/W too. ARD/APD are `Unused` (undefined), so their current success-with-null stays (b). One function, one PR. |
| A2 | `SQLGetDescField(ARD, 7, SQL_DESC_COUNT)` returns `SQL_NO_DATA` (`get_desc_field_header_with_rec_number`); the reference says `RecNumber` is ignored for a header field. | `docs/deferred.md:1543-1551`; host `sdk/src/odbc/ffi/statement.rs:4677-4692` (application descriptors return `SQL_NO_DATA` once `RecNumber` exceeds the count; IRD/IPD already ignore it); ADR 0006:97-98,144-148. Reference: [SQLGetDescField](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescfield-function?view=sql-server-ver17) `RecNumber` argument: "If the *FieldIdentifier* argument indicates a header field, *RecNumber* is ignored." | Ignore `RecNumber` for every header field (remove the application-descriptor out-of-range gate) and return the header value. Add unit tests for a nonzero `RecNumber` on an ARD and an explicit descriptor. Mark the captured scenario as a `PENDING_REPLAY` deviation. Reconcile the reference: the separate "SQL_NO_DATA if *RecNumber* is greater than the current number of descriptor records" rule addresses record fields; the header-specific rule is explicit and wins for header fields. | `7-spec-fix-desc-header-recnum` (queued): host read path, ABI test, `PENDING_REPLAY`, spec. One function, one PR. |
| A3 | `SQLGetDescField` posts diagnostics on the descriptor handle (`SQL_HANDLE_DESC`); the reference says to read them with `SQL_HANDLE_STMT` on the statement handle. The captured scenarios read them from the descriptor. | `docs/deferred.md:1531-1541`; host `sdk/src/odbc/ffi/statement.rs:4672` (`desc.diags.clear()`), `4679-4703`, `4770`; `sdk/src/odbc/ffi/diagnostics.rs:302-303`; ADR 0006:157-160. Reference: [SQLGetDescField](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescfield-function?view=sql-server-ver17) Diagnostics: "an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*." | For a descriptor associated with a statement (all four implicit descriptors, and an explicit descriptor once it can be bound), clear and post on the parent statement's diagnostic sink, and have the tests read `SQL_HANDLE_STMT`. The captured `SQL_HANDLE_DESC` reads become documented deviations (`PENDING_REPLAY` where asserted). **Standalone explicit descriptor sub-case (c):** the reference wording presumes an association and names no handle for a descriptor with no statement; keep the descriptor handle there and document the choice. Applies to the shared ANSI/wide body. | `7-spec-fix-desc-diagnostics-handle` (queued): host read path (shared by `SQLGetDescField` and `SQLGetDescFieldW`), ABI and replay tests, `PENDING_REPLAY`, spec, deferred entry. One function, one PR. |

## (c) Reference ambiguous — exact open question

| # | Decision / scenario | Evidence | Open question and the page text to read | Current state / proposed follow-up |
|---|---|---|---|---|
| C1 | `SQLGetDescFieldW` with an odd `BufferLength` (capture tolerates it; host treats it as bytes and floors to whole units). | `docs/deferred.md:1627-1643`; host `sdk/src/odbc/ffi/strings.rs:378-389`; spec `docs/test-specs/phase-5/sql-get-desc-field-w.md:175-183`; reference [SQLGetDescField](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescfield-function?view=sql-server-ver17). | The `BufferLength` argument says "If the value in \**ValuePtr* is of a Unicode data type (when calling **SQLGetDescFieldW**), the *BufferLength* argument must be an even number." The SQLSTATE table defines `HY090` only for "*BufferLength* was less than zero" and marks it **(DM)**. So the reference states a precondition but defines no outcome for violating it. Decide whether odd is `HY090` by analogy with `SQLGetInfoW`/`SQLColAttributeW` (whose tables do define the odd case) or tolerated as the capture shows. | No flip now: the host's reading (tolerate, treat as a byte count) follows the only explicit SQLSTATE. The asymmetry is deliberate and documented. Add a follow-up task only if a decision removes the ambiguity; otherwise the capture stays (b-like), but the precedent should not be cited as reference-backed. Note `SQLSetDescFieldW` odd bytes is a separate (b) item: its page defines no even rule at all (`docs/deferred.md:1707-1722`). |
| C2 | IRD `SQLGetDescField` before prepare (`get_desc_field_ird_before_prepare`) and after a directly executed cursor is closed (`get_desc_field_ird_after_close_cursor`) both return `SQL_NO_DATA` with `HY007`; host matches the capture. | `docs/deferred.md:1553-1563`; host `sdk/src/odbc/ffi/statement.rs:4715-4729`; reference [SQLGetDescField](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescfield-function?view=sql-server-ver17). | The Returns section says "SQL_NO_DATA is returned if *DescriptorHandle* is an IRD handle and the statement is in the prepared or executed state but there was no open cursor associated with it." The `HY007` row says the diagnostic belongs to an IRD "associated with a *StatementHandle* as an IRD, and the associated statement handle had not been prepared or executed", and the table preamble says the return code for an SQLSTATE is `SQL_ERROR` unless noted. The two passages overlap for "before prepare" and leave open (i) whether `HY007` may accompany `SQL_NO_DATA` and (ii) whether the Returns `SQL_NO_DATA` rule overrides the `HY007` `SQL_ERROR` before prepare. | No flip now; the capture is the oracle only because the reference is ambiguous. Resolve by reading the Returns paragraph and the `HY007` row together; if the specific Returns paragraph governs, the host is already correct and no change is needed. Add a follow-up decision task (docs-only) rather than a behavior change. |

## (b) Reference silent or driver-defined — the capture stays

| # | Decision / scenario | Evidence | Why (b) |
|---|---|---|---|
| B1 | `SQLRowCount` reports `0` for a zero-row SELECT and `-1` for a non-empty SELECT / successful non-query. | `docs/deferred.md:904-920`; host `sdk/src/odbc/ffi/statement.rs:1828-1841` (catalog install) and the execute install comment at `102-110`; reference [SQLRowCount](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17). | The reference defines the count only for UPDATE/INSERT/DELETE and the bulk/positioned operations; "For other statements and functions, the driver may define the value returned." The capture is the oracle. |
| B2 | `SQL_BIT` is treated as exact numeric: `SQL_DESC_NUM_PREC_RADIX` 10, precision 1, unsigned 1. | `docs/deferred.md:944-956`; host `sdk/src/odbc/descriptor.rs:281-287`; reference [SQLColAttribute](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17) field descriptions and the column-size appendix. | The reference gives radix 10 for exact numeric, 2 for approximate, 0 for non-numeric, and the column-size appendix groups SQL_BIT with the numeric types (precision 1). Treating it as exact numeric is reference-consistent; the capture agrees. |
| B3 | Wide truncation splits a straddling surrogate pair (keeps the lone high surrogate, warns `01004`) in `SQLNativeSqlW`, `SQLGetCursorNameW`, `SQLGetDescFieldW` (and `SQLGetDescRecW`). | `docs/deferred.md:1470-1484`, `1610-1625`; specs `docs/test-specs/phase-5/sql-native-sql-w.md:298-303`, `sql-get-cursor-name-w.md:274-287`, `sql-get-desc-field-w.md:166-174`, `sql-get-desc-rec-w.md:292-294`; host `sdk/src/odbc/ffi/connection.rs:1139-1142`, `sdk/src/odbc/ffi/statement.rs:4186-4189`, `sdk/src/odbc/ffi/strings.rs:383-386`. | The reference requires truncation to `BufferLength` minus the nul unit but is silent on surrogate boundaries. The capture is the oracle. (Note the opposite convention, pair-safe truncation, is used where no capture contradicts; see "Not precedence items" below.) |
| B4 | `SQLGetInfo` returns `HYC00` for the captured InfoType 9999. | `docs/deferred.md:320-360`; host `sdk/src/odbc/info.rs:57-64`; reference [SQLGetInfo](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17). | 9999 is a driver-specific-range value, and the reference says `HYC00` for a driver-specific value the driver does not support; the capture agrees. The broader gap (defined-but-inapplicable InfoTypes must return defaults; ODBC-reserved-undefined values get `HY096`) is an open implementation gap already recorded at `docs/deferred.md:320-340`, **not** a capture-over-reference flip. Track it there, not as a `7-spec-fix-*` precedence task. |
| B5 | The three Driver-Manager-scoped `PENDING_REPLAY` deviations: `set_env_attr_invalid_attribute` (`HY011` capture vs `HY092` host), `connect_empty_connection_string` (`IM002` vs `08001`), `diag_rec_iteration` (cascade of the first). | `docs/deferred.md:1972-2008`; `test-harness/src/function_baseline_replay.rs:252-265`. | The host already follows the reference; the captured values are Driver Manager behavior the driver never sees. No flip. |

## PENDING_REPLAY inventory (all 26 entries)

The 26 explicit entries in `test-harness/src/function_baseline_replay.rs:252-357`
are reconciled as follows. None requires a precedence flip; the descriptor
entries either already follow the reference (the capture is the deviation) or
are covered by A1–A3.

- **Host already follows the reference; capture is the documented deviation
  (22 entries).** `get_desc_field_character_truncation` (ANSI byte count 8 vs
  SQLSRV32's UTF-16 count 16); `set_desc_field_ipd_name_character`;
  `set_desc_field_rows_processed_ptr_ird`; `set_desc_field_w_ipd_name_bmp_accent`;
  `set_desc_field_w_ipd_name_surrogate_pair`; `set_desc_field_w_ipd_name_nts`;
  `set_desc_field_w_odd_character_buffer_length`;
  `set_desc_field_w_character_buffer_length_includes_terminator`;
  `get_desc_rec_{ird_after_prepare, ird_after_execute, ird_datetime_subtype,
  ird_after_prepared_close_cursor, ird_before_prepare, ird_after_close_cursor,
  negative_buffer_length}`; `get_desc_rec_w_{ird_metadata_after_execute,
  ird_datetime_subtype, ird_after_prepared_close_cursor, ird_before_prepare,
  ird_after_close_cursor, negative_buffer_length}`;
  `set_desc_rec_implicit_apd_rec_zero`. These are the reference-first
  resolutions recorded in `docs/deferred.md` (SQLGetDescField ANSI, SQLSetDescField,
  SQLSetDescFieldW, SQLGetDescRec/W, SQLSetDescRec sections). Keep them pending
  until the capture is regenerated; do not "fix" the host back to the capture.
- **Driver-Manager behavior; host/reference correct (3 entries).** B5 above.
- **Implementation gap, not a precedence question (1 entry).**
  `set_stmt_attr_app_descriptor_assignment`: the host returns `HYC00` because
  binding an explicit descriptor as `SQL_ATTR_APP_ROW_DESC`/`APP_PARAM_DESC` is
  not implemented (`docs/deferred.md:1498-1511`). The reference and the capture
  both allow it. This is feature work for a later `SQLSetStmtAttr` slice, not a
  capture-over-reference flip.

The A1–A3 captures are currently expected host behavior (no `PENDING_REPLAY`
entry); the fixes create those entries.

## Follow-up tasks

| Task | Class | Scope |
|---|---|---|
| `7-spec-fix-desc-rows-processed-ipd` | (a) A1 | Accept the IPD **and IRD** `SQL_DESC_ROWS_PROCESSED_PTR` default null on read; `PENDING_REPLAY` for the captured IPD `HY091`; unit tests; ADR 0006 note. |
| `7-spec-fix-desc-header-recnum` | (a) A2 | Ignore `RecNumber` for all header fields; `PENDING_REPLAY` for `get_desc_field_header_with_rec_number`; unit tests. |
| `7-spec-fix-desc-diagnostics-handle` | (a) A3 | Post/read on `SQL_HANDLE_STMT` for associated descriptors; document the standalone explicit-descriptor choice; update ABI/replay/spec/deferred. |
| New (after decision) | (c) C1 | Decide odd `SQLGetDescFieldW` `BufferLength` (`HY090` vs tolerate), then either leave the existing decision or change the host and spec. |
| New (after decision) | (c) C2 | Decide `SQL_NO_DATA` + `HY007` semantics for an IRD before prepare / after cursor close; likely docs-only if the Returns paragraph governs. |

No new task is needed for the (b) rows. The SQLGetInfo default-value and
`HY096` gap stays under the existing open item in `docs/deferred.md:320-340`.

## Not precedence items (checked, not capture-over-reference)

- **Pair-safe truncation in the other wide functions**
  (`SQLColAttributeW`, `SQLGetInfoW`, `SQLGetDiagFieldW`, `SQLGetDiagRecW`,
  `SQLDriverConnectW`, `SQLDescribeColW`, etc.). The reference is silent and
  there is no contradicting capture, so the host's pair-safe choice is a
  driver-defined convention, not a followed capture. See
  `docs/test-specs/phase-5/wide-attributes.md:518`, `sql-get-info-w.md:302-303`,
  `sql-get-diag-field-w.md:411-412`.
- **`SQLSetDescField` reference/capture conflicts** (IPD `SQL_DESC_NAME`, IRD
  `SQL_DESC_ROWS_PROCESSED_PTR`, IPD record-0 header). Already resolved in the
  reference's favor (`docs/deferred.md:1647-1675`); the captures are explicit
  `PENDING_REPLAY` deviations.
- **`SQLSetDescFieldW` byte-counted `BufferLength` with no even rule.**
  Resolved by the reference's byte wording; no capture-over-reference issue
  (`docs/deferred.md:1707-1722`).
- **Cursor-name case sensitivity, DBCS cursor-name truncation, ANSI
  `SQLNativeSql` byte-vs-character lengths.** Uncaptured or reference-silent
  gaps, already recorded as open in `docs/deferred.md`; no host/capture
  precedence decision to audit.

## Reference pages

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescfield-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetcursorname-function?view=sql-server-ver17
