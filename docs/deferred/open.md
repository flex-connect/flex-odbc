# Deferred work — open items

Open items only. Full history and detail: `docs/deferred/archive/YYYY-MM.md`.
Record new items in this file using the format in `docs/deferred.md`.

### DEF-2026-12-24-perf-mock-dm-baseline-stale — checked-in `mock-dm.json` still has the 21-phase mock list after the mock target grew to 28 phases — open
- Function: perf tooling (`tools/perf/baselines/mock-dm.json`, nightly DM compare)
- Needed: an elevated operator refresh of `tools/perf/baselines/mock-dm.json` to the 28 mock phases (the `perf-mock-phases` additions and renamed scan page phases) via the nightly `perf-benchmark.yml` report-only dispatch and the capture-and-refresh steps in `docs/test-specs/phase-0/perf-dm-nightly.md`; until then `report::dm_baselines_are_valid` accepts the 21-phase baseline as a prefix of `mock::PHASES` and the nightly DM compare reports the missing phases (degraded).
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-24-perf-mock-dm-baseline-stale`

### DEF-2026-12-24-claude-rules-odbc-behavior-host-local-07002 — `.claude/rules/odbc-behavior.md` and `wire-protocol.md` do not state the host-local `07002` rule — open
- Function: docs
- Needed: an operator edit to `.claude/rules/odbc-behavior.md` (`SQLExecDirect`/`SQLExecute` bullets) and `.claude/rules/wire-protocol.md` (parameter sentence) for the host-local fewer-bound-than-markers `07002` pre-check (marker scan with `ScanRules`, all distinct APD parameter numbers including data-at-execution and output-only bindings, no request on mismatch, sidecar retains ordering/greater-than/per-parameter-number checks); the lane cannot write `.claude/`. Draft: `docs/agent-changes/host-local-07002-rule.md`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-24-claude-rules-odbc-behavior-host-local-07002`

### DEF-2026-12-24-perf-tolerance-docs-stale — other perf specs and ADR 0016 still state the old 50%/30% p95 tolerance — open
- Function: docs
- Needed: refresh the stale tolerance statements outside `perf-local.md`/`perf-mock.md`: `docs/test-specs/phase-0/java-sidecar-perf-target.md` (50% provisional tolerance, default 50.0), `docs/test-specs/phase-0/perf-dm-nightly.md` (default 50.0), and ADR 0016 §4/§8 (30%); the shared contract in `docs/test-specs/phase-0/perf-local.md` now sets the default to 200% with a per-phase override.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-24-perf-tolerance-docs-stale`

### DEF-2026-12-24-claude-rules-odbc-behavior-data-at-execution — `.claude/rules/odbc-behavior.md` still says `SQLSetPos` data-at-execution is `HYC00` and omits the `SQLSetEnvAttr` phase gate — open
- Function: docs
- Needed: an operator edit to `.claude/rules/odbc-behavior.md` for the column data-at-execution flow in `SQLSetPos`/`SQLBulkOperations` (`SQL_NEED_DATA`, `SQLParamData` bound-address tokens, `SQLPutData` chunks, final `SQLParamData` performing the operation) and the environment-wide `SQLSetEnvAttr` `HY010` gate during the streamed-output and `SQL_NEED_DATA` phases; the lane cannot write `.claude/`. Draft: `docs/agent-changes/bulk-operations-behavior-rule.md`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-24-claude-rules-odbc-behavior-data-at-execution`

### DEF-2026-12-23-sql-browse-connect-wire-rule — `.claude/rules/wire-protocol.md` lacks the `browse_connect` envelope entry and `supports_browse_connect` capability — open
- Function: SQLBrowseConnect, SQLBrowseConnectW
- Needed: an operator edit to `.claude/rules/wire-protocol.md` for the additive capability-gated `browse_connect = 47` request (`BrowseConnectRequest { connection_id, in_connection_string }`), `browse_connect = 18` reply (`BrowseConnectResponse { success, sql_state, error_message, complete, out_connection_string, diagnostics }`), and `HelloRequest.supports_browse_connect = 19` / `HelloResponse.supports_browse_connect = 26` capability bits (no `PROTOCOL_VERSION` bump); the lane cannot write `.claude/`. Draft: `docs/agent-changes/browse-connect-wire-rule.md`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-23-sql-browse-connect-wire-rule`

### DEF-2026-12-23-claude-rules-odbc-behavior-sql-attr-max-length — `.claude/rules/odbc-behavior.md` still says `SQL_ATTR_MAX_LENGTH`/`SQL_ATTR_ASYNC_ENABLE` are sidecar-owned and async on is `HYC00` — open
- Function: docs
- Needed: an operator edit to `.claude/rules/odbc-behavior.md` updating the statement-attribute, connection-attribute, and `SQLGetInfo` bullets for host-owned `SQL_ATTR_MAX_LENGTH`, host-owned `SQL_ATTR_ASYNC_ENABLE` at both scopes, statement-level async execution with `SQLCompleteAsync`, and host-local `SQL_ASYNC_MODE = SQL_AM_STATEMENT` (2); the lane cannot write `.claude/`. Draft: `docs/agent-changes/sql-attr-max-length-behavior-rule.md`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-23-claude-rules-odbc-behavior-sql-attr-max-length`

### DEF-2026-12-22-describe-param-timeout-wire-rule — `.claude/rules/wire-protocol.md` still assigns `SQLDescribeParam` to `SQL_ATTR_QUERY_TIMEOUT` — open
- Function: docs
- Needed: an operator edit to `.claude/rules/wire-protocol.md` moving `SQLDescribeParam` from the `SQL_ATTR_QUERY_TIMEOUT` group to the `SQL_ATTR_CONNECTION_TIMEOUT` group in the data-dispatch deadline bullet; the lane cannot write `.claude/`. Draft: `docs/agent-changes/describe-param-timeout-wire-rule.md`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-22-describe-param-timeout-wire-rule`

### DEF-2026-12-22-claude-rules-odbc-behavior-sqlsetpos-positioning — `.claude/rules/odbc-behavior.md` `SQLSetPos` bullet still says UPDATE/DELETE positioning is open — open
- Function: docs
- Needed: an operator edit to `.claude/rules/odbc-behavior.md` replacing the `SQLSetPos` bullet's open-positioning fragment with the implemented behavior (every operation positions on `RowNumber`; UPDATE refreshes the buffered row from the updated rowset element); the lane cannot write `.claude/`. Draft: `docs/agent-changes/sqlsetpos-positioning-rule.md`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-22-claude-rules-odbc-behavior-sqlsetpos-positioning`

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

### DEF-2026-12-18-sql-normalization-seam-adr — SQL normalization extension seam and si… — open
- Function: cross-cutting
- Needed: S2 is ADR-pending: ADR 0022 decides the seam, profiles, and opt-out.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-18-sql-normalization-seam-adr`

### DEF-2026-12-17-secrets-auth-hardening-accepted-limitati — Secrets/auth hardening accepted limitat… — accepted
- Function: cross-cutting
- Needed: accepted limitation: bearer metadata has no `Zeroize` in tonic; keys drop…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-17-secrets-auth-hardening-accepted-limitati`

### DEF-2026-12-17-end-to-end-30x-no-resend-over-a-real-htt — End-to-end 30x no-resend over a real HT… — deferred
- Function: cross-cutting
- Needed: the GH-runner-only real-TLS tier already recorded (2026-12-07, 2026-12-08) adds…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-17-end-to-end-30x-no-resend-over-a-real-htt`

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

### DEF-2026-12-11-csv-samples-route-integratedauth-but-do — CSV samples route `IntegratedAuth` but … — open (by design)
- Function: docs
- Needed: none for the host contract. A real Windows-auth backend is deployment/backend w…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-11-csv-samples-route-integratedauth-but-do`

### DEF-2026-12-08-sql-driver-odbc-ver-capture-is-03-52-the — `SQL_DRIVER_ODBC_VER` capture is "03.52… — documented deviation
- Function: SQLGetInfo
- Needed: no baseline change; `scripts/build-sdk.ps1` registers `DriverODBCVer "03.50"` s…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-sql-driver-odbc-ver-capture-is-03-52-the`

### DEF-2026-12-08-the-dm-posts-no-01004-for-a-truncated-sq — The DM posts no 01004 for a truncated S… — open
- Function: cross-cutting
- Needed: none for the host. The DM tier accepts `01004` or no record and prints a `NOTE`…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-the-dm-posts-no-01004-for-a-truncated-sq`

### DEF-2026-12-07-oauth2-grants-beyond-code-pkce-client-cr — OAuth2 grants beyond code+PKCE, client … — open
- Function: security
- Needed: a later ADR per remaining grant if a target data source requires it.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-07-oauth2-grants-beyond-code-pkce-client-cr`

### DEF-2026-12-05-multibyte-ansi-cursor-name-truncation-is — Multibyte ANSI cursor-name truncation i… — open (capture blocked on a DBCS client)
- Function: SQLGetCursorName
- Needed: capture a non-ASCII (DBCS) cursor name on a client whose active code page is DB…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-05-multibyte-ansi-cursor-name-truncation-is`

### DEF-2026-12-05-the-wide-dm-path-access-violates-on-a-no — the wide DM path access-violates on a n… — open
- Function: SQLNativeSql
- Needed: no wide after-free scenario; `native_sql_w_null_handle` pins `SQL_INVALID_HANDL…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-05-the-wide-dm-path-access-violates-on-a-no`

### DEF-2026-12-02-sqlnumresultcols-with-a-null-columncount — SQLNumResultCols with a null ColumnCoun… — open
- Function: SQLNumResultCols
- Needed: no behavior change. If a direct-FFI policy is ever wanted, capture it below the…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-02-sqlnumresultcols-with-a-null-columncount`

