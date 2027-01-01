# ADR 0029 grill notes

Review record, not normative. The ADR is
[0029-parameter-arrays.md](../0029-parameter-arrays.md).

- **Date:** 2026-12-21
- **Scope:** design only (the ADR; no implementation in this task)
- **ADR status:** Proposed (owner approval pending)

## Method

Three independent read-only `adr-griller` reviewers, one per lens, ran in
parallel on the draft ADR:

- **reference** — checked the ODBC 3.5 Programmer's Reference pages
  (`SQLSetStmtAttr`, `SQLSetDescField`, `SQLBindParameter`, `SQLGetDiagField`,
  `SQLMoreResults`, "Using Arrays of Parameters") against the draft's claims
  and SQLSTATEs.
- **code-impact** — checked the draft's wire shape, file list, and slice plan
  against the repository (proto imports, exhaustive Rust literals, capability
  plumbing, mock/sample behavior, budget paths).
- **adversarial** — attacked the design for unbounded replies, undefined
  cases, migration/rollback, and pre-validation behavior.

One counter-round: the architect answered every challenge; the same three
reviewers were resumed with the replies. The code-impact and adversarial
reviewers conceded all their challenges; the reference reviewer conceded all
but its G6, which it defended with the `SQLBindParameter` "Ignoring a Set of
Parameters" text (the row-status mapping is in the reference). The architect
verified the text and kept the mapping. All 34 challenges are resolved; no
`open` rows.

## Outcome

34 challenges (reference 8, code-impact 12, adversarial 14): 34 resolved, 0
partial, 0 open. The ADR was amended for every accepted challenge; the
amendments are listed in the table. The challenge IDs below are sequential
across the three lenses; the original per-lens ID is in the challenge text
(R = reference, C = code-impact, A = adversarial).

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | reference | R1: ADR says `SQL_DESC_ARRAY_SIZE` on the IPD is `07009`; the reference gives `HY091` for a field invalid for the descriptor handle, and the code returns `HY091`. | resolved — corrected to `HY091` | §1, Context |
| G2 | reference | R2: ADR says sets after processing stopped are "left untouched"; the reference's `SQL_PARAM_UNUSED` explicitly covers a set unused because an earlier error aborted processing. | resolved — unprocessed sets get `SQL_PARAM_UNUSED` | §4, §5 |
| G3 | reference | R3: ADR states the IPD `SQL_DESC_ROWS_PROCESSED_PTR` is `SQLUINTEGER *` as settled fact; the `SQLSetDescField` header table types it `SQLULEN *` for both IRD and IPD while the prose says `SQLUINTEGER *` for IPD, and the code comment says `SQLULEN *` on both. | resolved — cite the prose, note the table contradiction, and store a width tag in the IPD header | §1, Context |
| G4 | reference | R4: ADR says an oversized `SQL_ATTR_PARAMSET_SIZE` is `HY024` "matching `SQL_ATTR_ROW_ARRAY_SIZE`"; the reference substitutes `01S02` for an oversized rowset size, and the repo's `HY024` is an existing deviation the ADR does not cite; the reference does not define 0 as valid for `SQL_ATTR_PARAMSET_SIZE`. | resolved — accept `1..=65535`, reject 0 and larger with `HY024`, cite the existing deviation, and keep the descriptor's 0-allowed behavior | §1 |
| G5 | reference | R5: ADR quotes "Some errors ... cause processing of the subsequent sets ... to stop..." and "When SQLExecute or SQLExecDirect returns before completing..." without a citation; neither quote is on the cited `SQLSetStmtAttr` or "Using Arrays of Parameters" page. | resolved — cite the `SQLBindParameter` page for both quotes | Context |
| G6 | reference | R6: ADR says `SQL_ROW_DELETED`/`UPDATED`/`ERROR` ignore a set and `SQL_ROW_SUCCESS`/`SUCCESS_WITH_INFO`/`ADDED` proceed; the `SQLSetStmtAttr` page only names `SQL_PARAM_PROCEED`/`SQL_PARAM_IGNORE`, and "Using Arrays of Parameters" does not define the mapping. | resolved — the counter-round defense showed the `SQLBindParameter` "Ignoring a Set of Parameters" section defines the mapping; keep it and cite the page | Context, §2 |
| G7 | reference | R7: ADR says the processed count is 0 on a pre-execution error and the failing set number on a host-side conversion error; the reference says the buffer contents are undefined unless the call returns `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO` (or `SQL_NO_DATA`, which sets 0). | resolved — note these are host choices within the reference's "undefined" and cite the rule | §4 |
| G8 | reference | R8: ADR says `SQL_DIAG_ROW_NUMBER` is the row number and `SQL_DIAG_COLUMN_NUMBER` the parameter number; `SQLGetDiagField` says `SQL_DIAG_ROW_NUMBER` is "the row number in the rowset, or the parameter number in the set of parameters" and `SQL_DIAG_COLUMN_NUMBER` is "the column number in the result set or the parameter number in the set of parameters". | resolved — cite `SQLGetDiagField`, state the mapping explicitly, and note `SQL_COLUMN_NUMBER_UNKNOWN` for an undeterminable parameter number | Context, §4 |
| G9 | code-impact | C1: `ParameterRowResult` in `statement.proto` references `OperationStatus`, which is defined in `driver.proto`, and `driver.proto` imports `statement.proto` — a circular proto import that cannot compile. | resolved — move `ParameterRowResult` to `proto/driver.proto` after `OperationStatus` | Header, §3 |
| G10 | code-impact | C2: adding `HelloResponse` field 22, `OperationResponse` field 13, and `Parameter` field 5 breaks exhaustive Rust struct literals far beyond the mock/server `tests.rs`/samples named in §7. | resolved — list the exhaustive literals in §7 and Slice 1 | §7, §8 |
| G11 | code-impact | C3: the ADR says `SQLSetDescField` rejects IPD `SQL_DESC_ARRAY_SIZE` with `07009`; the code returns `HY091`. | resolved — corrected to `HY091` | §1, Context |
| G12 | code-impact | C4: `SQL_ATTR_PARAMSET_SIZE` is said to accept `0..=65535` "matching `SQL_ATTR_ROW_ARRAY_SIZE`", but `set_row_array_size` rejects 0 with `HY024`. | resolved — state the range explicitly (`1..=65535`, 0 and larger `HY024`) and note the divergence | §1 |
| G13 | code-impact | C5: the ADR calls `HY000` the "existing rule" for an oversize parameter budget; the existing budget path returns `HY090` (`ConvertError::invalid_length`), while `HY000` is only the final encoded-length check. | resolved — state `HY090` for the per-set budget path and `HY000` for the final encoded-length check | §2, Consequences |
| G14 | code-impact | C6: the host capability plumbing is not named in §7/§8: `SidecarCapabilities` and `From<&HelloResponse>` need `supports_parameter_arrays`, and the `HelloRequest` literal needs field 16. | resolved — add `sdk/src/sidecar.rs` to §7 and Slice 1 | §7, §8 |
| G15 | code-impact | C7: "The sidecar's batch queue is bounded by the existing page/row limits" is unproven: the mock and Java sample batch queues are unbounded `Vec`/`List` maps. | resolved — state the actual bound (one item per set sent, at most 65,535 sets; the sidecar may reject a larger request with `HY000`) | §3, §6 |
| G16 | code-impact | C8: the mock has no withhold switch for `supports_parameter_arrays`, so the "without the capability: `HYC00`" test in §7 cannot be written as described. | resolved — name `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS` following the `MOCK_SIDECAR_WITHHOLD_CANCEL` pattern | §7, §8 |
| G17 | code-impact | C9: the ADR states the IPD `SQL_DESC_ROWS_PROCESSED_PTR` is `SQLUINTEGER *` as fact; the `SQLSetDescField` header table types it `SQLULEN *` for both IRD and IPD, only the prose says `SQLUINTEGER *` for IPD, and the existing code comment reads `SQLULEN *`. | resolved — cite the prose, note the table contradiction, and state the chosen width tag | §1, Context |
| G18 | code-impact | C10: "A direct wire `set_attribute`/`get_attribute` for one of them is `HY092` ... in the mock and samples" is true for the mock and Java sample but not the Rust/C# CSV starters, which return `HYC00` for every statement attribute. | resolved — keep the six ids in the sidecar's forwarded `HYC00` group (old hosts still see `HYC00`; the new host never forwards them); the CSV starters return `HYC00` for every statement attribute (unchanged); drop the `HY092` claim | §1, §7 |
| G19 | code-impact | C11: the Rust sample's `HelloResponse` literal is in `response_factory.rs`, not `csv_backend.rs`; the C# `HelloResponse` is an object initializer (not exhaustive), so no C# literal update is required. | resolved — correct the file names and note C# needs no change | §7 |
| G20 | code-impact | C12: the six new host-owned attributes need `SQLGetStmtAttr` output widths and new `SQL_PARAM_*`/`SQL_PARAM_BIND_BY_COLUMN` constants that do not exist in `sdk/src/odbc/mod.rs` today; the ADR does not state the get widths. | resolved — state the get widths and list the new constants in Slice 1 | §1, §7, §8 |
| G21 | adversarial | A1: `ParameterRowResult` in `statement.proto` references `OperationStatus`, which is defined in `driver.proto`, and `driver.proto` imports `statement.proto` — a circular proto import that cannot compile. | resolved — move `ParameterRowResult` to `proto/driver.proto` after `OperationStatus` | Header, §3 |
| G22 | adversarial | A2: the operation-array rule accepts row-status values (`SQL_ROW_SUCCESS_WITH_INFO` etc.), which the reference does not define for `SQL_ATTR_PARAM_OPERATION_PTR`; under the SDK values `SQL_ROW_SUCCESS_WITH_INFO` = 1 = `SQL_PARAM_IGNORE`, so "proceed" is unimplementable, and the repo's constants claim SDK parity but list different numbers. | resolved — the mapping is defined in the `SQLBindParameter` "Ignoring a Set of Parameters" section; the repo's `SQL_ROW_SUCCESS_WITH_INFO` is 6 and `SQL_ROW_DELETED` is 1 (collides with `SQL_PARAM_IGNORE`, harmless because both ignore); the numeric claim was wrong | Context, §2 |
| G23 | adversarial | A3: the capability gate is at execute, but the reference says an application detects array support by setting `SQL_ATTR_PARAMSET_SIZE` > 1; the ADR accepts the set against a sidecar without the bit and only returns `HYC00` at execute, so the standard probe reports false support. | resolved — reject `SQL_ATTR_PARAMSET_SIZE` > 1 with `HYC00` at set time when the sidecar lacks the bit; with the bit the set succeeds and stores the value; the descriptor-set path keeps its execute-time gate | §1, §2 |
| G24 | adversarial | A4: the host converts every set C→SQL before checking the 64 MiB budget; `PARAMSET_SIZE` 65,535 × large buffers can allocate gigabytes before the `HY000` check. | resolved — check the running encoded size per set during conversion and abort with `HY090` before materializing the full list; the final encoded-length check is `HY000` | §2, Consequences |
| G25 | adversarial | A5: `parameter_rows` is unbounded: up to 65,535 records with diagnostics/output parameters can exceed the 64 MiB reply bound, failing the whole execute with `HY000` after all sets ran; the ADR bounds only the batch queue. | resolved — cap each row's diagnostics at 16 records and stop adding sets when the encoded reply would exceed `MAX_MESSAGE_SIZE`, returning a partial array with top-level `HY000` and the sets processed so far | §3, §5 |
| G26 | adversarial | A6: `SQL_DESC_ROWS_PROCESSED_PTR` width is ambiguous: the header stores only the address, and "the host writes the width the access path names" has no access path at execute time. | resolved — store a width tag in the IPD header (`SQLULEN` via `SQL_ATTR_PARAMS_PROCESSED_PTR`, `SQLUINTEGER` via `SQLSetDescField` on the IPD) | §1 |
| G27 | adversarial | A7: `SQL_ATTR_PARAMSET_SIZE` accepts 0 but execute behavior for 0 sets is undefined, and the ADR says it matches `SQL_ATTR_ROW_ARRAY_SIZE`, which rejects 0 with `HY024`. | resolved — accept `1..=65535`, reject 0 and larger with `HY024`; the descriptor `SQL_DESC_ARRAY_SIZE` keeps its 0-allowed behavior (0 treated as one row at execute) | §1 |
| G28 | adversarial | A8: no dual-path removal criterion: the ADR adds a capability-gated array path and an old-sidecar `HYC00` gate but never says when the gate/fields 16 and 22 are removed, unlike ADR 0022 §6 and ADR 0017 stage 2. | resolved — add §9: remove the gate and `HYC00` path when every supported sidecar advertises the bit, reserve fields 16/22, owner decides timing | §9 |
| G29 | adversarial | A9: Slices 1–2 ship arrays while data-at-execution and per-set output write-back are deferred to Slice 3 with no interim gate; the capability bit advertises full support, so an app using those features with arrays gets undefined behavior. | resolved — gate data-at-execution arrays and output-capable arrays with `HYC00` before any request until Slice 3 | §8 |
| G30 | adversarial | A10: per-set row counts have two sources (`ParameterRowResult.affected_rows` and the batch queue item) with no stated authority or agreement rule. | resolved — drop `affected_rows`/`affected_rows_unavailable` from `ParameterRowResult`; the batch queue is authoritative | §3 |
| G31 | adversarial | A11: `SQLMoreResults` behavior for an error batch item is unspecified: the sidecar may enqueue "an error" per set, but the host's `SQLMoreResults` maps a failed reply to `SQL_ERROR` and the ADR does not say whether it continues or what `SQL_DIAG_ROW_NUMBER` it posts. | resolved — specify the error item shape (`OperationResponse` with `success = false`, `status = ERROR`, the set's `sql_state`/`error_message`/`diagnostics`), the host mapping (`SQL_ERROR`, `SQL_DIAG_ROW_NUMBER` = the set's original set number), and continuation on a subsequent `SQLMoreResults`; the exact return code is pinned in Slice 0 | §3 |
| G32 | adversarial | A12: the all-ignored case is undefined: the host sends only proceeded sets, and an empty `values` list is `HY000`, so an array where every set is `SQL_PARAM_IGNORE` has no defined path. | resolved — no request, `SQL_SUCCESS`, processed count 0, all statuses `SQL_PARAM_UNUSED`; an empty `values` list is forbidden (`HY000`) | §2, §5 |
| G33 | adversarial | A13: migration/rollback is unaddressed: moving the six attributes host-owned makes updated sidecars answer `HY092` to a direct wire call, so an old host against updated sidecars changes `HYC00` to `HY092`, and external sidecars that implemented the six attributes become unreachable. | resolved — the sidecar keeps the six ids in the forwarded `HYC00` group (old hosts still see `HYC00`); state the compatibility impact and rollback order (host first, sidecars after) | §1, §7, §9 |
| G34 | adversarial | A14: host-side pre-validation aborts the whole array on one bad set, losing the reference's per-set `SQL_PARAM_ERROR`/`SQL_SUCCESS_WITH_INFO` model for conversion errors. | resolved — document the pre-validation rule and its rationale: a conversion error in set k is `SQL_ERROR` with the conversion SQLSTATE and `SQL_DIAG_ROW_NUMBER` = k, no request, processed count k; the per-set model applies to execution errors the sidecar reports | §2, §5 |
