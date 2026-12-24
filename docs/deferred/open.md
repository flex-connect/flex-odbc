# Deferred work — open items

Open items only. Full history and detail: `docs/deferred/archive/YYYY-MM.md`.
Record new items in this file using the format in `docs/deferred.md`.

### DEF-2026-12-24-tonic-bearer-metadata-zeroize — tonic `AsciiMetadataValue` has no `Zeroize`, so the session-lifetime bearer metadata copy is not wiped on drop — accepted
- Function: security
- Tracking: https://github.com/grpc/grpc-rust/issues/3170
- Needed: accepted limitation: tonic 0.14.11's `AsciiMetadataValue` has no `Zeroize` implementation, so the session-lifetime `authorization: Bearer` metadata copy in `sdk/src/ipc/grpc.rs` (`Shared.token`) is not wiped on drop; the source `String` is zeroized and `set_sensitive(true)` is set. Revisit when tonic adds `Zeroize`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-24-tonic-bearer-metadata-zeroize`

### DEF-2026-12-24-perf-ci-stage2-compare-enforce — CI perf job is report-only; Stage 2 compare/enforce and runner-captured release baselines are not implemented — open
- Function: ci
- Needed: Stage 2 landed in `perf-ci-stage2` (runner-captured release baselines, merge-base `-Compare ... -Enforce -RequireMatch` in the non-required CI `perf` job, `commit` and `cpu` ignored in every comparison); remaining: collect 20 green enforced runs across ≥2 runner images before proposing Stage 3, and the owner decision for the required-check promotion.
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

### DEF-2026-12-08-sql-driver-odbc-ver-capture-is-03-52-the — `SQL_DRIVER_ODBC_VER` capture is "03.52… — documented deviation
- Function: SQLGetInfo
- Task: sql-documented-deviation-closeout
- Needed: no baseline change; `scripts/build-sdk.ps1` registers `DriverODBCVer "03.50"` s…
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-08-sql-driver-odbc-ver-capture-is-03-52-the`


