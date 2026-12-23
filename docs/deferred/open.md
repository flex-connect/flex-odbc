# Deferred work — open items

Open items only. Full history and detail: `docs/deferred/archive/YYYY-MM.md`.
Record new items in this file using the format in `docs/deferred.md`.

### DEF-2026-12-22-sql-driver-connect-pwd-without-uid-non-prompt — `SQLDriverConnect` COMPLETE/COMPLETE_REQUIRED does not prompt to collect a missing `UID` when `PWD` is supplied — open
- Function: SQLDriverConnect
- Needed: optional follow-up; prompting to collect a missing `UID` is out of scope for `driver-connect-complete-credential-prompt`. The existing ADR 0009 family inference rejects `PWD` without `UID` with `IM001` (and removed credential keys or contradictory selectors keep their inference errors); ADR 0039 decision 1 keeps that error as a non-prompt trigger, so a `COMPLETE`/`COMPLETE_REQUIRED` connection string with `PWD` and no `UID` returns `IM001` rather than opening the setup dialog. A follow-up could define how the dialog collects a missing user ID (or a schema user property) without changing the inference-error contract.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-22-sql-driver-connect-pwd-without-uid-non-prompt`

### DEF-2026-12-22-sql-user-name-empty-fallback — `SQL_USER_NAME` returns the empty string when the sidecar does not advertise `supports_user_name` — open
- Function: SQLGetInfo
- Needed: a sidecar that knows the connection's database user advertises `HelloResponse.supports_user_name = 24` and answers `get_info` InfoType 47 with `success = true` and `Text` (the database user, or the empty string when the connection has none); the host fallback is the reference's inapplicable-default empty string, not a truthful value for a connected data source. The originating flex-odbc-trino sidecar must advertise the bit and answer InfoType 47 before the host forwards the value.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-22-sql-user-name-empty-fallback`

### DEF-2026-12-22-describe-param-timeout-wire-rule — `.claude/rules/wire-protocol.md` still assigns `SQLDescribeParam` to `SQL_ATTR_QUERY_TIMEOUT` — open
- Function: docs
- Needed: an operator edit to `.claude/rules/wire-protocol.md` moving `SQLDescribeParam` from the `SQL_ATTR_QUERY_TIMEOUT` group to the `SQL_ATTR_CONNECTION_TIMEOUT` group in the data-dispatch deadline bullet; the lane cannot write `.claude/`. Draft: `docs/agent-changes/describe-param-timeout-wire-rule.md`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-22-describe-param-timeout-wire-rule`

### DEF-2026-12-22-sqlsetpos-follow-up-refresh-failure-tests — SQLSetPos cross-page UPDATE follow-up REFRESH failure branches have no host-local tests — open
- Function: SQLSetPos
- Needed: a mock `set-pos` hook that can fail the follow-up `set_pos` REFRESH request (empty page, operation error/`NoData`, unexpected reply, transport/timeout, cursor closed) plus a cross-page UPDATE scenario covering those branches; the mock `set-pos` mode currently has no hook to fail the second request.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-22-sqlsetpos-follow-up-refresh-failure-tests`

### DEF-2026-12-22-claude-rules-odbc-behavior-sqlsetpos-positioning — `.claude/rules/odbc-behavior.md` `SQLSetPos` bullet still says UPDATE/DELETE positioning is open — open
- Function: docs
- Needed: an operator edit to `.claude/rules/odbc-behavior.md` replacing the `SQLSetPos` bullet's open-positioning fragment with the implemented behavior (every operation positions on `RowNumber`; UPDATE refreshes the buffered row from the updated rowset element); the lane cannot write `.claude/`. Draft: `docs/agent-changes/sqlsetpos-positioning-rule.md`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-22-claude-rules-odbc-behavior-sqlsetpos-positioning`

### DEF-2026-12-22-sql-diag-class-origin-implementation — ADR 0035 owner approval and `default_class_origin` implementation follow-up — open
- Function: SQLGetDiagField
- Needed: owner approval of ADR 0035 (`docs/adr/0035-sql-diag-class-origin.md`, currently Proposed), then a follow-up task to change `default_class_origin` in `sdk/src/odbc/ffi/diagnostics.rs`, its unit test, and the specs so class `HY` (including `HYT00`/`HYT01`) derives `"ISO 9075"` and only class `IM` derives `"ODBC 3.0"`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-22-sql-diag-class-origin-implementation`

### DEF-2026-12-21-queue-runner-hardening-spec-freeze-prefix — `docs/test-specs/phase-11/queue-runner-hardening.md` still describes the doubled `fixture freeze:` prefix — open
- Function: tooling
- Needed: a tester fixture revision to the frozen spec so `Reason` is defined as the unprefixed reason (or the spec states the single `fixture freeze: ` prefix) and `last_error`/`Message`/event detail match `Test-DeliveryGuard`; this task's scope forbids `docs/test-specs/` changes.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-21-queue-runner-hardening-spec-freeze-prefix`

### DEF-2026-12-21-longvarchar-200kb-capture-uses-text-type — 200 KB LONGVARCHAR query case captures SQL Server `text`/`varchar(max)` spellings — open
- Function: cross-cutting
- Needed: none while every sidecar backend accepts `varchar(max)`/`text`; if a backend rejects them, capture from a fixture table with a `text` column or drop the case to `SQL_VARCHAR` and revisit the cross-impl row.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-21-longvarchar-200kb-capture-uses-text-type`

### DEF-2026-12-21-column-detail-metadata-wire-rule — `.claude/rules/wire-protocol.md` lacks the `ColumnDetail` wire rule — open
- Function: docs
- Needed: an operator edit to `.claude/rules/wire-protocol.md` for the ADR 0033 `Column.detail = 7` / `ColumnDetail` wire contract (13 optional fields, additive with no `PROTOCOL_VERSION` bump, absent-field fallback, malformed numeric value `HY000`, `base_table_name` feeding both table names, `local_type_name` fallback); the lane cannot write `.claude/`. Draft: `docs/agent-changes/column-detail-metadata-wire-rule.md`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-21-column-detail-metadata-wire-rule`

### DEF-2026-12-21-column-detail-metadata-behavior-rule — `.claude/rules/odbc-behavior.md` `SQLColAttribute` bullet still calls `TYPE_NAME` purely derived — open
- Function: docs
- Needed: an operator edit to `.claude/rules/odbc-behavior.md` for the ADR 0033 supplied `Column.detail` path (14 detail descriptor fields, phase-10 Part 3 fallback, malformed numeric value `HY000`); the lane cannot write `.claude/`. Draft: `docs/agent-changes/column-detail-metadata-behavior-rule.md`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-21-column-detail-metadata-behavior-rule`

### DEF-2026-12-21-sql-normalization-seam-wire-rule — `.claude/rules/wire-protocol.md` SQL-text bullet still says normalization is unconditional with no capability negotiation — open
- Function: docs
- Needed: an operator edit to `.claude/rules/wire-protocol.md` for the ADR 0022 stage-1 contract (field 17 `supports_raw_sql`, default normalized, raw opt-out keeps encoding validation, `SqlDialect` profiles/key/override, profile-aware `SQLNumParams`); the lane cannot write `.claude/`. Draft: `docs/agent-changes/sql-normalization-seam-wire-rule.md`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-21-sql-normalization-seam-wire-rule`

### DEF-2026-12-20-dev-bundle-test-script-no-selftest — `scripts/test-dev-bundle.ps1` has no self-test for its summary and missing-zip failure paths — open
- Function: tooling
- Task: dev-bundle-test-script-selftest
- Needed: decide whether to add a pure-output self-test for `Assert-BundleSummary` and the missing-zip `-RequireRun` path (requires a spec revision to the `test-dev-bundle.ps1` contract); the script is exercised end-to-end by the `Developer bundle build` CI job.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-20-dev-bundle-test-script-no-selftest`

### DEF-2026-12-19-static-analysis-coverage-codeql-rust-only — Static analysis coverage: CodeQL analyzes Rust only — open
- Function: ci
- Task: codeql-scorecard-hygiene
- Needed: decide whether to add `csharp`/`java-kotlin`/`actions` to the CodeQL matrix, enable GitHub Code Quality, or accept the gap; revisit when the samples ship in a release, a C#/Java sidecar becomes a supported implementation, a C#/Java security issue appears, or CI has budget for a compiled-language CodeQL build.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-19-static-analysis-coverage-codeql-rust-only`

### DEF-2026-12-18-server-sdk-router-adr — Server SDK typed router and capability… — open
- Function: cross-cutting
- Task: server-sdk-router
- Needed: S5 is ADR-pending: ADR 0023 decides the typed Router, capability-split traits,…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-18-server-sdk-router-adr`

### DEF-2026-12-18-sql-normalization-seam-adr — SQL normalization extension seam and si… — open
- Function: cross-cutting
- Needed: S2 is ADR-pending: ADR 0022 decides the seam, profiles, and opt-out.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-18-sql-normalization-seam-adr`

### DEF-2026-12-17-sqlgettypeinfo-is-host-only-a-backend-s — `SQLGetTypeInfo` is host-only; a backen… — open
- Function: cross-cutting
- Needed: ADR 0026 (`docs/adr/0026-type-info-request.md`) is Proposed (PR #863, commit `3ab6e18b`): an additive capability-gated type-info request (`Request.get_type_info = 44`, `HelloRequest.supports_type_info = 13`, `HelloResponse.supports_type_info = 18`, `max_rows` plus `fetch` pages, host-local fallback when absent or false); owner approval, then the follow-up Slice 1 implementation task.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-17-sqlgettypeinfo-is-host-only-a-backend-s`

### DEF-2026-12-17-sql-txn-capable-stays-at-the-reference-d — `SQL_TXN_CAPABLE` stays at the referenc… — open
- Function: cross-cutting
- Needed: ADR 0027 (`docs/adr/0027-sql-txn-capable-forwarding.md`) is Proposed (PR #865, commit `076937f1`): `HelloResponse.supports_txn_capable = 19` gates forwarding `SQL_TXN_CAPABLE` (InfoType 46) through the existing connection-scoped `get_info` request, keeping `SQL_TC_NONE` when absent or false; owner approval, then the follow-up Slice 1 implementation task.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-17-sql-txn-capable-stays-at-the-reference-d`

### DEF-2026-12-17-secrets-auth-hardening-accepted-limitati — Secrets/auth hardening accepted limitat… — accepted
- Function: cross-cutting
- Needed: accepted limitation: bearer metadata has no `Zeroize` in tonic; keys drop…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-17-secrets-auth-hardening-accepted-limitati`

### DEF-2026-12-17-end-to-end-30x-no-resend-over-a-real-htt — End-to-end 30x no-resend over a real HT… — deferred
- Function: cross-cutting
- Needed: the GH-runner-only real-TLS tier already recorded (2026-12-07, 2026-12-08) adds…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-17-end-to-end-30x-no-resend-over-a-real-htt`

### DEF-2026-12-15-java-h2-signed-tinyint-keeps-the-sql-sma — Java H2 signed TINYINT keeps the SQL_SM… — open
- Function: docs
- Task: java-signed-tinyint
- Needed: if an H2 signed `TINYINT` should describe as `SQL_TINYINT` (-6, size 3), the ho…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-15-java-h2-signed-tinyint-keeps-the-sql-sma`

### DEF-2026-12-15-sidecar-hello-capability-advertisement-f — Sidecar hello capability advertisement … — open
- Function: SQLGetInfo
- Needed: ADR 0028 (`docs/adr/0028-hello-capability-advertisement.md`) is Proposed (PR #869, commit `c5d73bf4`): `HelloRequest.supports_get_info_advertisement = 15`, `HelloResponse.supports_get_info_advertisement = 20`, and `repeated GetInfoValue get_info_values = 21`, keeping the ODBCINST > hello > built-in > connector precedence; owner approval, then the follow-up Slice 1 implementation task.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-15-sidecar-hello-capability-advertisement-f`

### DEF-2026-12-15-sqlsrv32-rejects-the-sql-type-date-sql-t — SQLSRV32 rejects the SQL_TYPE_DATE/SQL_… — open (capture limitation)
- Function: SQLBindParameter
- Needed: open as a documented capture limitation.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-15-sqlsrv32-rejects-the-sql-type-date-sql-t`

### DEF-2026-12-15-sqlgetdescrec-rejects-populated-implicit — SQLGetDescRec rejects populated implici… — capture deviation
- Function: SQLGetDescRec
- Needed: the host exposes the bookmark record on the implicit and explicit ARD, so recor…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-15-sqlgetdescrec-rejects-populated-implicit`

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

### DEF-2026-12-12-bulk-operations-are-out-of-v1 — Bulk operations are out of v1 — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Task: bulk-operations
- Needed: a row-operation-array design and a multirow wire shape; data-at-execution colum…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-12-bulk-operations-are-out-of-v1`

### DEF-2026-12-12-sqlsetpos-on-an-unpositioned-forward-onl — SQLSetPos on an unpositioned forward-on… — accepted deviation
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: no code change. `docs/developer/conformance-matrix.md` notes the observed precedence in t…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-12-sqlsetpos-on-an-unpositioned-forward-onl`

### DEF-2026-12-12-bookmark-capture-deviations-column-0-sho — Bookmark capture deviations: column 0, … — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: nothing for the host's design; flex follows the reference and decision 12. The …
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-12-bookmark-capture-deviations-column-0-sho`

### DEF-2026-12-11-csv-samples-route-integratedauth-but-do — CSV samples route `IntegratedAuth` but … — open (by design)
- Function: docs
- Needed: none for the host contract. A real Windows-auth backend is deployment/backend w…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-11-csv-samples-route-integratedauth-but-do`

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
- Task: codeql-scorecard-hygiene
- Needed: verify the "Security > Policy" repository setting and re-run Scorecard. If the …
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-11-scorecard-securitypolicyid-policy-detect`

### DEF-2026-12-11-scorecard-ciibestpracticesid-no-openssf — Scorecard CIIBestPracticesID: no OpenSS… — open
- Function: ci
- Task: codeql-scorecard-hygiene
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

### DEF-2026-12-08-sqlsrv32-s-default-cursor-sensitivity-is — SQLSRV32's default cursor sensitivity i… — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: nothing; the host behavior is correct and the scenario stays in `PENDING_REPLAY…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-sqlsrv32-s-default-cursor-sensitivity-is`

### DEF-2026-12-08-sqlsrv32-leaves-the-rows-fetched-count-a — SQLSRV32 leaves the rows-fetched count … — open
- Function: SQLFetchScroll, SQLExtendedFetch
- Needed: nothing; the capture is the documented deviation and the scenario is a permanen…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-sqlsrv32-leaves-the-rows-fetched-count-a`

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
- Task: phase-10-part-6-diagnostics
- Needed: raise or redesign the record cap if a real application needs every per-row detail; `extended_fetch_all_rows_error` is a PENDING_REPLAY capture deviation…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-07-per-row-diagnostic-ordering-beyond-01s01`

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

### DEF-2026-12-02-output-parameters-and-data-at-execution — Output parameters and data-at-execution… — output values and data-at-execution resolved; streamed kinds bind, streaming slice open
- Function: SQLBindParameter
- Needed: the ODBC 3.8 streamed kinds bind and enforce the execute-time 07007 rule, but the streaming slice (SQL_PARAM_DATA_AVAILABLE, SQLGetData on parameters, SQLParamData token, SQLMoreResults, deferred bound output write-back) still returns HYC00 at execute; it is a separate surface from data-at-execution.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-02-output-parameters-and-data-at-execution`

### DEF-2026-12-02-a-freed-connection-handle-as-an-sql-hand — A freed connection handle as an SQL_HAN… — open
- Function: SQLGetDescField, SQLSetDescField, SQLGetDescRec, SQLSetDescRec, SQLCopyDesc
- Needed: no driver behavior change. Keep the defined invalid-parent cases; if the freed-…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-02-a-freed-connection-handle-as-an-sql-hand`

### DEF-2026-12-02-sqlnumresultcols-with-a-null-columncount — SQLNumResultCols with a null ColumnCoun… — open
- Function: SQLNumResultCols
- Needed: no behavior change. If a direct-FFI policy is ever wanted, capture it below the…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-02-sqlnumresultcols-with-a-null-columncount`

