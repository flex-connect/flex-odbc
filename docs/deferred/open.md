# Deferred work — open items

Open items only. Full history and detail: `docs/deferred/archive/YYYY-MM.md`.
Record new items in this file using the format in `docs/deferred.md`.

### DEF-2026-12-19-static-analysis-coverage-codeql-rust-only — Static analysis coverage: CodeQL analyzes Rust only — open
- Function: ci
- Needed: decide whether to add `csharp`/`java-kotlin`/`actions` to the CodeQL matrix, enable GitHub Code Quality, or accept the gap; revisit when the samples ship in a release, a C#/Java sidecar becomes a supported implementation, a C#/Java security issue appears, or CI has budget for a compiled-language CodeQL build.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-19-static-analysis-coverage-codeql-rust-only`

### DEF-2026-12-19-datetime-interval-code-write-does-not-rederive-the-concise-type — A `SQL_DESC_DATETIME_INTERVAL_CODE` write does not re-derive the concise type on a concise datetime/interval record — open
- Function: SQLSetDescField
- Needed: derive `SQL_DESC_CONCISE_TYPE` from the subcode for any datetime/interval effective type (not only a verbose `SQL_DESC_TYPE` write), update the phase-5 spec's override rule, and add a test; separate fix PR per D4.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-19-datetime-interval-code-write-does-not-rederive-the-concise-type`

### DEF-2026-12-19-sql-desc-type-accepts-concise-datetime-types — `SQL_DESC_TYPE` accepts concise datetime/interval types instead of `HY021` — open
- Function: SQLSetDescField
- Needed: reject a `SQL_DESC_TYPE` write of a concise datetime/interval type (11, 91/92/93, 101-113) with `HY021` per the reference, and add a test; separate fix PR per D4.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-19-sql-desc-type-accepts-concise-datetime-types`

### DEF-2026-12-19-ipd-does-not-report-column-size-and-decimal-digits — The IPD does not report `ColumnSize`/`DecimalDigits` as `SQL_DESC_LENGTH`/`SQL_DESC_PRECISION` — open
- Function: SQLBindParameter
- Needed: add the IPD `SQL_DESC_LENGTH`/`SQL_DESC_PRECISION` arms from the binding's `ColumnSize`/`DecimalDigits` (and the APD equivalents the reference assigns), with tests; separate fix PR per D4.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-19-ipd-does-not-report-column-size-and-decimal-digits`

### DEF-2026-12-19-decimal-digits-validation-misses-2x-time-types — `DecimalDigits` validation misses the ODBC 2.x time/timestamp SQL types — open
- Function: SQLBindParameter
- Needed: add `SQL_TIME`/`SQL_TIMESTAMP` (10/11) to `decimal_digits_is_mapped` so a negative `DecimalDigits` is `HY104`, with a test; separate fix PR per D4.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-19-decimal-digits-validation-misses-2x-time-types`

### DEF-2026-12-19-sql-unbind-clears-the-bookmark-record — `SQLFreeStmt(SQL_UNBIND)` clears the bookmark record — open
- Function: SQLFreeStmt
- Needed: keep the bookmark record on `SQL_UNBIND` (the reference says it does not unbind the bookmark column), correct the phase-0/phase-2 spec lines, and add a test; separate fix PR per D4.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-19-sql-unbind-clears-the-bookmark-record`

### DEF-2026-12-19-null-data-writes-the-separate-length-buffer — NULL data writes `SQL_NULL_DATA` to the separate octet-length buffer — open
- Function: SQLFetch
- Needed: leave the separate octet-length buffer unmodified on NULL data per the SQLFetch reference, update the pinned test, and add a test; separate fix PR per D4.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-19-null-data-writes-the-separate-length-buffer`

### DEF-2026-12-19-sqlsetpos-position-moves-the-rowset — `SQLSetPos(SQL_POSITION)` moves the rowset start — open
- Function: SQLSetPos
- Needed: decide whether to keep the task-goal behavior (documented deviation) or keep `RowsetPosition` as the rowset start and track the cursor row separately; update the spec/test if changed.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-19-sqlsetpos-position-moves-the-rowset`

### DEF-2026-12-19-sql-describe-param-timeout-sqlstate — `SQLDescribeParam` timeout SQLSTATE `HYT00` vs the reference's `HYT01` — open
- Function: SQLDescribeParam
- Needed: decide whether to keep `HYT00` (documented deviation) or switch to `HYT01`; update the spec/test if changed.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-19-sql-describe-param-timeout-sqlstate`

### DEF-2026-12-19-wire-protocol-rule-catalog-timeout — `.claude/rules/wire-protocol.md` still says `SQL_ATTR_CONNECTION_TIMEOUT` for catalog calls — open
- Function: docs
- Needed: an operator edit to `.claude/rules/wire-protocol.md`; the lane cannot write `.claude/`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-19-wire-protocol-rule-catalog-timeout`

### DEF-2026-12-18-sidecar-client-seam-adr — Sidecar client seam and explicit handle parents (S6) — open
- Function: cross-cutting
- Needed: S6 is ADR-pending: ADR 0024 decides the `SidecarClient`/`SidecarConnector` seam, explicit parent handles, the registry narrowing, and the migration path; implementation follows the ADR.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-18-sidecar-client-seam-adr`

### DEF-2026-12-18-server-sdk-router-adr — Server SDK typed router and capability… — open
- Function: cross-cutting
- Needed: S5 is ADR-pending: ADR 0023 decides the typed Router, capability-split traits,…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-18-server-sdk-router-adr`

### DEF-2026-12-18-sql-normalization-seam-adr — SQL normalization extension seam and si… — open
- Function: cross-cutting
- Needed: S2 is ADR-pending: ADR 0022 decides the seam, profiles, and opt-out.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-18-sql-normalization-seam-adr`

### DEF-2026-12-18-wire-rule-needs-the-rewrite-safety-amend — Wire rule needs the rewrite-safety amen… — open
- Function: docs
- Needed: an operator edit to `.claude/rules/wire-protocol.md`; documentation only, no be…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-18-wire-rule-needs-the-rewrite-safety-amend`

### DEF-2026-12-18-gitattributes-normalize — Full-repo .gitattributes normalization — open
- Function: tooling
- Needed: an operator applies full-repo line-ending normalization and the 18 `.claude/` r…
- Draft: `docs/agent-changes/gitattributes-agent-dir-normalize.md`
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-18-gitattributes-normalize`

### DEF-2026-12-17-sqlgettypeinfo-is-host-only-a-backend-s — `SQLGetTypeInfo` is host-only; a backen… — open
- Function: cross-cutting
- Needed: an additive type-info request (per-type or all-types, with `max_rows` and later…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-17-sqlgettypeinfo-is-host-only-a-backend-s`

### DEF-2026-12-17-parameter-arrays-are-single-row-an-apd-a — Parameter arrays are single-row; an APD… — open
- Function: cross-cutting
- Needed: an ADR and wire support for a value list per parameter number (`SQL_ATTR_PARAMS…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-17-parameter-arrays-are-single-row-an-apd-a`

### DEF-2026-12-17-sql-txn-capable-stays-at-the-reference-d — `SQL_TXN_CAPABLE` stays at the referenc… — open
- Function: cross-cutting
- Needed: a forwarding decision — a `get_info` extension or a capability bit in `HelloRes…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-17-sql-txn-capable-stays-at-the-reference-d`

### DEF-2026-12-17-b1-residual-the-statement-text-cap-and-i — B1 residual: the statement-text cap and… — open (partially resolved)
- Function: cross-cutting
- Needed: raise the statement-text cap toward the 64 MiB gRPC message bound minus headroo…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-17-b1-residual-the-statement-text-cap-and-i`

### DEF-2026-12-17-secrets-auth-hardening-accepted-limitati — Secrets/auth hardening accepted limitat… — accepted
- Function: cross-cutting
- Needed: accepted limitation: bearer metadata has no `Zeroize` in tonic; keys drop…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-17-secrets-auth-hardening-accepted-limitati`

### DEF-2026-12-17-launch-executable-signature-pin — Launch executable signature pin — deferred
- Function: cross-cutting
- Needed: a separate change adds a signature or hash pin; the per-child SPKI pin and toke…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-17-launch-executable-signature-pin`

### DEF-2026-12-17-end-to-end-30x-no-resend-over-a-real-htt — End-to-end 30x no-resend over a real HT… — deferred
- Function: cross-cutting
- Needed: the GH-runner-only real-TLS tier already recorded (2026-12-07, 2026-12-08) adds…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-17-end-to-end-30x-no-resend-over-a-real-htt`

### DEF-2026-12-17-claude-rules-wire-protocol-md-still-says — `.claude/rules/wire-protocol.md` still … — open
- Function: cross-cutting
- Needed: the operator updates the rule text; the lane cannot write `.claude/`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-17-claude-rules-wire-protocol-md-still-says`

### DEF-2026-12-16-claude-rules-odbc-behavior-md-diagnostic — `.claude/rules/odbc-behavior.md` diagno… — open
- Function: docs
- Needed: an operator with write access to `.claude/` applies the update; the lane cannot…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-16-claude-rules-odbc-behavior-md-diagnostic`

### DEF-2026-12-16-phase-10-part-6-diagnostic-completeness — Phase-10 Part 6 (diagnostic completenes… — open
- Function: docs
- Needed: the scheduler queues a phase-10 Part 6 task and the owner prioritizes it.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-16-phase-10-part-6-diagnostic-completeness`

### DEF-2026-12-16-sql-diag-class-origin-for-the-odbc-defin — `SQL_DIAG_CLASS_ORIGIN` for the ODBC-de… — open
- Function: docs
- Needed: an owner decision on the intended `HY`/`HYT` class origin; until then the host …
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-16-sql-diag-class-origin-for-the-odbc-defin`

### DEF-2026-12-16-claude-rules-wire-protocol-md-omits-the — `.claude/rules/wire-protocol.md` omits … — open
- Function: docs
- Needed: an operator with write access to `.claude/` applies the update; the lane cannot…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-16-claude-rules-wire-protocol-md-omits-the`

### DEF-2026-12-16-sample-cursors-retain-the-whole-result-n — Sample cursors retain the whole result,… — open
- Function: cross-cutting
- Needed: a backend page-provider seam per sample, so the cursor owns a query handle inst…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-16-sample-cursors-retain-the-whole-result-n`

### DEF-2026-12-16-no-200-kb-longvarchar-query-case-for-the — No 200 KB LONGVARCHAR query case for th… — open
- Function: cross-cutting
- Needed: tester fixture revision; the coder does not edit the baseline.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-16-no-200-kb-longvarchar-query-case-for-the`

### DEF-2026-12-16-the-nightly-ratio-gate-is-blind-to-a-mac — The nightly ratio gate is blind to a ma… — open
- Function: ci
- Needed: add a host-side calibration phase to the mock and sidecar workloads and…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-16-the-nightly-ratio-gate-is-blind-to-a-mac`

### DEF-2026-12-16-the-checked-in-mock-driver-manager-basel — The checked-in mock Driver Manager base… — open
- Function: ci
- Needed: regenerate `tools/perf/baselines/mock-dm.json` and update the phase count…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-16-the-checked-in-mock-driver-manager-basel`

### DEF-2026-12-16-part-5-page-retention-has-no-sdk-conform — Part 5 page retention has no SDK-confor… — open
- Function: cross-cutting
- Needed: keep the page-retention truth table as the unit test in `sdk/src/odbc/ffi/state…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-16-part-5-page-retention-has-no-sdk-conform`

### DEF-2026-12-16-claude-rules-call-lifetime-statements-ar — `.claude/rules` call-lifetime statement… — open (operator)
- Function: cross-cutting
- Needed: an operator applies the rule edits outside the lane (a follow-up docs PR; the l…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-16-claude-rules-call-lifetime-statements-ar`

### DEF-2026-12-15-claude-rules-odbc-behavior-md-rowset-siz — `.claude/rules/odbc-behavior.md` rowset… — open
- Function: docs
- Needed: apply in the main session, the only actor allowed to write `.claude/`; a queue …
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-15-claude-rules-odbc-behavior-md-rowset-siz`

### DEF-2026-12-15-java-h2-signed-tinyint-keeps-the-sql-sma — Java H2 signed TINYINT keeps the SQL_SM… — open
- Function: docs
- Needed: if an H2 signed `TINYINT` should describe as `SQL_TINYINT` (-6, size 3), the ho…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-15-java-h2-signed-tinyint-keeps-the-sql-sma`

### DEF-2026-12-15-sidecar-hello-capability-advertisement-f — Sidecar hello capability advertisement … — open
- Function: SQLGetInfo
- Needed: an ADR and a separately queued slice. Not started; this task changes no proto, …
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-15-sidecar-hello-capability-advertisement-f`

### DEF-2026-12-15-conversion-error-messages-echo-the-bound — Conversion error messages echo the boun… — open
- Function: SQLBindParameter
- Needed: drop the value from the conversion messages (or redact it) in a separate fix PR…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-15-conversion-error-messages-echo-the-bound`

### DEF-2026-12-15-sqlsrv32-rejects-the-sql-type-date-sql-t — SQLSRV32 rejects the SQL_TYPE_DATE/SQL_… — open (capture limitation)
- Function: SQLBindParameter
- Needed: open as a documented capture limitation.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-15-sqlsrv32-rejects-the-sql-type-date-sql-t`

### DEF-2026-12-15-bound-value-execute-captures-need-mock-s — Bound-value execute captures need mock-… — open
- Function: SQLBindParameter
- Needed: extend the mock's modeled statements with an equality predicate on a text colum…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-15-bound-value-execute-captures-need-mock-s`

### DEF-2026-12-15-sqlgetdescrec-rejects-populated-implicit — SQLGetDescRec rejects populated implici… — capture deviation
- Function: SQLGetDescRec
- Needed: the host exposes the bookmark record on the implicit and explicit ARD, so recor…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-15-sqlgetdescrec-rejects-populated-implicit`

### DEF-2026-12-13-nightly-driver-manager-perf-job-starts-r — Nightly Driver Manager perf job starts … — open
- Function: docs
- Needed: the owner decides when to check in reviewed DM baselines and whether the nightl…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-13-nightly-driver-manager-perf-job-starts-r`

### DEF-2026-12-13-java-epic — Java epic — scheduled
- Function: docs
- Needed: only `java-strict-acceptance` remains.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-13-java-epic`

### DEF-2026-12-12-adr-0015-starter-tier-wording-conflicts — ADR 0015 starter tier wording conflicts… — open
- Function: docs
- Needed: owner confirmation of the ADR wording amendment. `0-rust-starter` implements th…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-12-adr-0015-starter-tier-wording-conflicts`

### DEF-2026-12-12-wire-rule-for-normalization-is-still-uns — Wire rule for normalization is still un… — open
- Function: docs
- Needed: an operator allow for `.claude/rules/wire-protocol.md`, or a manual edit by the…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-12-wire-rule-for-normalization-is-still-uns`

### DEF-2026-12-12-claude-rules-reject-output-parameters-an — `.claude/rules` reject output parameter… — open
- Function: docs
- Needed: an interactive session outside the queue, because queue briefs cannot write und…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-12-claude-rules-reject-output-parameters-an`

### DEF-2026-12-12-claude-agents-architecture-evaluator-md — `.claude/agents/architecture-evaluator.… — open
- Function: docs
- Needed: an interactive session outside the queue applies the exact before/after proposa…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-12-claude-agents-architecture-evaluator-md`

### DEF-2026-12-12-queue-proposer-rename-and-claude-caller — Queue proposer rename and `.claude/` ca… — open
- Function: tooling
- Needed: a main-session change applying the two exact proposals in the same commit: `doc…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-12-queue-proposer-rename-and-claude-caller`

### DEF-2026-12-12-sqlparamdata-with-a-null-valueptrptr-pag — SQLParamData with a null ValuePtrPtr: p… — open (reference gap)
- Function: SQLParamData, SQLPutData
- Needed: no host change is implied. The scenario is `flex/dm`: the Driver Manager owns o…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-12-sqlparamdata-with-a-null-valueptrptr-pag`

### DEF-2026-12-12-claude-rules-odbc-behavior-md-still-desc — `.claude/rules/odbc-behavior.md` still … — open (lane documentation lock)
- Function: SQLParamData, SQLPutData
- Needed: a follow-up documentation change; the lane harness forbids writing under `.clau…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-12-claude-rules-odbc-behavior-md-still-desc`

### DEF-2026-12-12-bulk-operations-are-out-of-v1 — Bulk operations are out of v1 — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: a row-operation-array design and a multirow wire shape; data-at-execution colum…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-12-bulk-operations-are-out-of-v1`

### DEF-2026-12-12-sqlsetpos-on-an-unpositioned-forward-onl — SQLSetPos on an unpositioned forward-on… — accepted deviation
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: no code change. `docs/conformance-matrix.md` notes the observed precedence in t…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-12-sqlsetpos-on-an-unpositioned-forward-onl`

### DEF-2026-12-12-bookmark-capture-deviations-column-0-sho — Bookmark capture deviations: column 0, … — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: nothing for the host's design; flex follows the reference and decision 12. The …
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-12-bookmark-capture-deviations-column-0-sho`

### DEF-2026-12-11-csv-samples-route-integratedauth-but-do — CSV samples route `IntegratedAuth` but … — open (by design)
- Function: docs
- Needed: none for the host contract. A real Windows-auth backend is deployment/backend w…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-11-csv-samples-route-integratedauth-but-do`

### DEF-2026-12-11-claude-rules-odbc-behavior-md-sqlcolattr — `.claude/rules/odbc-behavior.md` SQLCol… — open
- Function: SQLColAttribute
- Needed: a one-line rule update ("on a character field; numeric fields ignore it"). The …
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-11-claude-rules-odbc-behavior-md-sqlcolattr`

### DEF-2026-12-11-sql-c-default-for-sql-wvarchar-reference — SQL_C_DEFAULT for SQL_WVARCHAR: referen… — open (deviation)
- Function: SQLGetData
- Needed: the two scenarios are `PENDING_REPLAY` with the deviation reason; the host expe…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-11-sql-c-default-for-sql-wvarchar-reference`

### DEF-2026-12-11-sql-c-default-for-sql-uniqueidentifier-r — SQL_C_DEFAULT for SQL_UNIQUEIDENTIFIER:… — open (deviation)
- Function: SQLGetData
- Needed: the scenario is `PENDING_REPLAY` with the deviation reason; the host expectatio…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-11-sql-c-default-for-sql-uniqueidentifier-r`

### DEF-2026-12-11-sqlsrv32-continues-a-character-part-read — SQLSRV32 continues a character part rea… — open (deviation)
- Function: SQLGetData
- Needed: `PENDING_REPLAY` with the deviation reason; do not adopt the SQL Server continu…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-11-sqlsrv32-continues-a-character-part-read`

### DEF-2026-12-11-sqlsrv32-rejects-returning-to-an-earlier — SQLSRV32 rejects returning to an earlie… — open (deviation)
- Function: SQLGetData
- Needed: `PENDING_REPLAY` with the deviation reason; do not drop `SQL_GD_ANY_ORDER` to m…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-11-sqlsrv32-rejects-returning-to-an-earlier`

### DEF-2026-12-11-sqlsrv32-rejects-a-guid-target-on-a-null — SQLSRV32 rejects a GUID target on a NUL… — open (deviation)
- Function: SQLGetData
- Needed: the scenario is `PENDING_REPLAY` with the deviation reason; do not validate the…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-11-sqlsrv32-rejects-a-guid-target-on-a-null`

### DEF-2026-12-11-invalid-datetime-text-sqlgetdata-22007-v — Invalid datetime text: SQLGetData 22007… — open (reference conflict)
- Function: SQLGetData
- Needed: record the conflict in the spec's Conflicts / pending section; no behavior chan…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-11-invalid-datetime-text-sqlgetdata-22007-v`

### DEF-2026-12-11-scorecard-securitypolicyid-policy-detect — Scorecard SecurityPolicyID: policy dete… — open
- Function: ci
- Needed: verify the "Security > Policy" repository setting and re-run Scorecard. If the …
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-11-scorecard-securitypolicyid-policy-detect`

### DEF-2026-12-11-scorecard-ciibestpracticesid-no-openssf — Scorecard CIIBestPracticesID: no OpenSS… — open
- Function: ci
- Needed: a maintainer registers `flex-connect/flex-odbc`, completes the self-assessment,…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-11-scorecard-ciibestpracticesid-no-openssf`

### DEF-2026-12-08-sql-driver-odbc-ver-capture-is-03-52-the — `SQL_DRIVER_ODBC_VER` capture is "03.52… — documented deviation
- Function: SQLGetInfo
- Needed: no baseline change; `scripts/build-sdk.ps1` registers `DriverODBCVer "03.50"` s…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-sql-driver-odbc-ver-capture-is-03-52-the`

### DEF-2026-12-08-the-dm-posts-no-01004-for-a-truncated-sq — The DM posts no 01004 for a truncated S… — open
- Function: cross-cutting
- Needed: none for the host. The DM tier accepts `01004` or no record and prints a `NOTE`…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-the-dm-posts-no-01004-for-a-truncated-sq`

### DEF-2026-12-08-a-driver-side-sqldriverconnectw-error-le — A driver-side SQLDriverConnectW error l… — open
- Function: cross-cutting
- Needed: none for the host; the tier's teardown follows the DM's state.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-a-driver-side-sqldriverconnectw-error-le`

### DEF-2026-12-08-sqlsetdescfield-data-ptr-consistency-che — SQLSetDescField DATA_PTR consistency ch… — resolved for SQLSetDescField and SQLSetDescRec; SQLCopyDesc reuse open
- Function: SQLSetDescField
- Needed: the generic clear-on-type-change rule is a separate follow-up.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-sqlsetdescfield-data-ptr-consistency-che`

### DEF-2026-12-08-sqlsrv32-s-default-cursor-sensitivity-is — SQLSRV32's default cursor sensitivity i… — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: nothing; the host behavior is correct and the scenario stays in `PENDING_REPLAY…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-sqlsrv32-s-default-cursor-sensitivity-is`

### DEF-2026-12-08-sqlsrv32-leaves-the-rows-fetched-count-a — SQLSRV32 leaves the rows-fetched count … — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: nothing; the capture is the documented deviation and the scenario is a permanen…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-sqlsrv32-leaves-the-rows-fetched-count-a`

### DEF-2026-12-08-block-sqlgetdata-on-a-scrollable-rowset — Block `SQLGetData` on a scrollable rows… — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: nothing; flex follows ADR 0010 decision 5, and the scenario stays in `PENDING_R…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-block-sqlgetdata-on-a-scrollable-rowset`

### DEF-2026-12-08-sqlsrv32-accepts-native-keyset-dynamic-c — SQLSRV32 accepts native keyset/dynamic … — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: the keyset/dynamic and updatable-cursor designs recorded above.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-sqlsrv32-accepts-native-keyset-dynamic-c`

### DEF-2026-12-08-sqlsrv32-keeps-sql-rowset-size-separate — SQLSRV32 keeps `SQL_ROWSET_SIZE` separa… — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: nothing for the ADR model; the capture is the documented deviation.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-sqlsrv32-keeps-sql-rowset-size-separate`

### DEF-2026-12-08-sqlgetinfo-cursor-values-are-sql-server — `SQLGetInfo` cursor values are SQL Serv… — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: nothing; the Phase 9 `SQLGetInfo` implementation reports ADR 0010 section 8 val…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-sqlgetinfo-cursor-values-are-sql-server`

### DEF-2026-12-08-sqlextendedfetch-does-not-alias-sql-attr — `SQLExtendedFetch` does not alias `SQL_… — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: nothing for the ADR model; the capture is the documented deviation.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-sqlextendedfetch-does-not-alias-sql-attr`

### DEF-2026-12-08-sqlsrv32-applies-the-bind-offset-on-sqle — SQLSRV32 applies the bind offset on `SQ… — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: nothing; flex follows the reference.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-sqlsrv32-applies-the-bind-offset-on-sqle`

### DEF-2026-12-07-vendor-oauth2-presets-are-not-built-into — Vendor OAuth2 presets are not built int… — open
- Function: security
- Needed: add vendor presets only if a sidecar cannot supply the metadata; they are non-s…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-07-vendor-oauth2-presets-are-not-built-into`

### DEF-2026-12-07-oauth2-grants-beyond-code-pkce-client-cr — OAuth2 grants beyond code+PKCE, client … — open
- Function: security
- Needed: a later ADR per remaining grant if a target data source requires it.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-07-oauth2-grants-beyond-code-pkce-client-cr`

### DEF-2026-12-07-dm-diagnostics-and-cleanup-coverage-is-i — DM diagnostics and cleanup coverage is … — open
- Function: cross-cutting
- Needed: the required `dm-tier` CI job is the confirming run; its first result is the pu…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-07-dm-diagnostics-and-cleanup-coverage-is-i`

### DEF-2026-12-07-keyset-driven-dynamic-and-mixed-cursors — Keyset-driven, dynamic, and mixed curso… — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: a later ADR that adds row identity/version and change detection to the wire.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-07-keyset-driven-dynamic-and-mixed-cursors`

### DEF-2026-12-07-static-cursors-do-not-detect-their-own-c — Static cursors do not detect their own … — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: revisit with positioned updates.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-07-static-cursors-do-not-detect-their-own-c`

### DEF-2026-12-07-the-literal-sqlsetstmtoption-sqlsetscrol — The literal `SQLSetStmtOption`/`SQLSetS… — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: only if a direct-FFI 2.x caller needs the literal entrypoints; the mapped path …
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-07-the-literal-sqlsetstmtoption-sqlsetscrol`

### DEF-2026-12-07-sensitive-updatable-cursors-and-sql-attr — Sensitive/updatable cursors and `SQL_AT… — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: an updatable-cursor design (concurrency, row identity, simulation) before any o…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-07-sensitive-updatable-cursors-and-sql-attr`

### DEF-2026-12-07-per-row-diagnostic-ordering-beyond-01s01 — Per-row diagnostic ordering beyond `01S… — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: raise or redesign the record cap if a real application needs every per-row deta…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-07-per-row-diagnostic-ordering-beyond-01s01`

### DEF-2026-12-06-the-dm-path-for-a-config-failure-diagnos — The DM path for a config-failure diagno… — open
- Function: tooling
- Needed: run `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup` on a provisio…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-06-the-dm-path-for-a-config-failure-diagnos`

### DEF-2026-12-06-sqlsetdescrec-subtype-bookmark-records-a — SQLSetDescRec SubType, bookmark records… — captured 2026-12-08; models deferred
- Function: SQLSetDescRec
- Needed: a SubType/verbose datetime/interval record model (the `SQL_DESC_DATETIME_INTERV…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-06-sqlsetdescrec-subtype-bookmark-records-a`

### DEF-2026-12-05-multibyte-ansi-cursor-name-truncation-is — Multibyte ANSI cursor-name truncation i… — open (capture blocked on a DBCS client)
- Function: SQLGetCursorName
- Needed: capture a non-ASCII (DBCS) cursor name on a client whose active code page is DB…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-05-multibyte-ansi-cursor-name-truncation-is`

### DEF-2026-12-05-the-wide-dm-path-access-violates-on-a-no — the wide DM path access-violates on a n… — open
- Function: SQLNativeSql
- Needed: no wide after-free scenario; `native_sql_w_null_handle` pins `SQL_INVALID_HANDL…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-05-the-wide-dm-path-access-violates-on-a-no`

### DEF-2026-12-05-sqlsrv32-reports-utf-16-byte-lengths-fro — SQLSRV32 reports UTF-16 byte lengths fr… — open
- Function: SQLGetDescField
- Needed: none unless the user prefers mirroring SQLSRV32; then the host would double the…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-05-sqlsrv32-reports-utf-16-byte-lengths-fro`

### DEF-2026-12-05-unknown-non-null-descriptor-handles-cann — Unknown non-null descriptor handles can… — open
- Function: SQLGetDescField
- Needed: none.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-05-unknown-non-null-descriptor-handles-cann`

### DEF-2026-12-02-parameter-markers-are-captured-bind-exec — Parameter markers are captured; bind/ex… — sidecar-dependent `07002` open
- Function: SQLPrepare
- Needed: the `SQLBindParameter`/`SQLExecute` capture is resolved; the sidecar-dependent …
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-02-parameter-markers-are-captured-bind-exec`

### DEF-2026-12-02-server-side-prepare-validation-is-deferr — Server-side prepare validation is defer… — open
- Function: SQLPrepare
- Needed: the `SQLPrepare` slice stores the query and must not fabricate a prepare-time v…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-02-server-side-prepare-validation-is-deferr`

### DEF-2026-12-02-output-parameters-and-data-at-execution — Output parameters and data-at-execution… — output values and data-at-execution resolved; streamed kinds open
- Function: SQLBindParameter
- Needed: the ODBC 3.8 streamed parameter kinds still return `HYC00`; they are a separate…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-02-output-parameters-and-data-at-execution`

### DEF-2026-12-02-a-freed-connection-handle-as-an-sql-hand — A freed connection handle as an SQL_HAN… — open
- Function: SQLGetDescField, SQLSetDescField, SQLGetDescRec, SQLSetDescRec, SQLCopyDesc
- Needed: no driver behavior change. Keep the defined invalid-parent cases; if the freed-…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-02-a-freed-connection-handle-as-an-sql-hand`

### DEF-2026-12-02-sqlnumresultcols-with-a-null-columncount — SQLNumResultCols with a null ColumnCoun… — open
- Function: SQLNumResultCols
- Needed: no behavior change. If a direct-FFI policy is ever wanted, capture it below the…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-02-sqlnumresultcols-with-a-null-columncount`

### DEF-2026-12-02-host-sql-parsing-rewriting-and-optimizat — Host SQL parsing, rewriting, and optimi… — open
- Function: cross-cutting
- Needed: choose and pin a parser, define the rewrite rules and the dialect boundary, kee…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-02-host-sql-parsing-rewriting-and-optimizat`
