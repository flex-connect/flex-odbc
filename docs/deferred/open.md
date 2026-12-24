# Deferred work — open items

Open items only. Full history and detail: `docs/deferred/archive/YYYY-MM.md`.
Record new items in this file using the format in `docs/deferred.md`.

### DEF-2026-12-24-perf-ci-stage2-compare-enforce — CI perf job is report-only; Stage 2 compare/enforce and runner-captured release baselines are not implemented — open
- Function: ci
- Needed: capture `local-release.json` and `mock-release.json` on the GitHub `windows-latest` runner (re-capture `local-release.json` for the #953 tag keys), add `-Compare ... -Enforce -RequireMatch` to the CI `perf` job (non-required), and collect 20 green enforced runs across ≥2 runner images before proposing Stage 3; owner decision for the required-check promotion.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-24-perf-ci-stage2-compare-enforce`

### DEF-2026-12-21-longvarchar-200kb-capture-uses-text-type — 200 KB LONGVARCHAR query case captures SQL Server `text`/`varchar(max)` spellings — open
- Function: cross-cutting
- Needed: the Trino sidecar trigger fired (its ANSI profile passes `varchar(max)`/`text` through and Trino rejects them); the fixture-table resolution landed in `fix/longvarchar-fixture-table`: the case is now `longvarchar_20kb` with pure ANSI query text `select long_text from longvarchar_fixture`, and the capture tool creates/drops `dbo.longvarchar_fixture (long_text text)` with one 20,000-byte `a` cell. The old SQL Server-spelled SQL stays as an ANSI pass-through fixture (`ansi_pass_longvarchar_tsql_spelling`). Remaining conditional: the Trino sidecar has no `LONGVARCHAR` type, so its metadata (`SQL_VARCHAR` 12) still differs from the captured `-1`/`2147483647`; that needs a Trino baseline or documented skip, and its fixture seed needs `dbo.longvarchar_fixture`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-21-longvarchar-200kb-capture-uses-text-type`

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
- Task: sql-documented-deviation-closeout
- Needed: the host exposes the bookmark record on the implicit and explicit ARD, so recor…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-15-sqlgetdescrec-rejects-populated-implicit`

### DEF-2026-12-12-sqlparamdata-with-a-null-valueptrptr-pag — SQLParamData with a null ValuePtrPtr: p… — open (reference gap)
- Function: SQLParamData, SQLPutData
- Task: sql-documented-deviation-closeout
- Needed: no host change is implied. The scenario is `flex/dm`: the Driver Manager owns o…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-12-sqlparamdata-with-a-null-valueptrptr-pag`

### DEF-2026-12-11-csv-samples-route-integratedauth-but-do — CSV samples route `IntegratedAuth` but … — open (by design)
- Function: docs
- Needed: none for the host contract. A real Windows-auth backend is deployment/backend w…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-11-csv-samples-route-integratedauth-but-do`

### DEF-2026-12-08-sql-driver-odbc-ver-capture-is-03-52-the — `SQL_DRIVER_ODBC_VER` capture is "03.52… — documented deviation
- Function: SQLGetInfo
- Task: sql-documented-deviation-closeout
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
- Task: sql-get-cursor-name-multibyte-ansi-capture
- Needed: capture a non-ASCII (DBCS) cursor name on a client whose active code page is DB…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-05-multibyte-ansi-cursor-name-truncation-is`

### DEF-2026-12-05-the-wide-dm-path-access-violates-on-a-no — the wide DM path access-violates on a n… — open
- Function: SQLNativeSql
- Task: sql-native-sql-w-invalid-handle-direct-ffi
- Needed: no wide after-free scenario; `native_sql_w_null_handle` pins `SQL_INVALID_HANDL…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-05-the-wide-dm-path-access-violates-on-a-no`

