# Deferred work — open items

Open items only. Full history and detail: `docs/deferred/archive/YYYY-MM.md`.
Record new items in this file using the format in `docs/deferred.md`.

### DEF-2026-12-24-perf-ci-stage2-compare-enforce — CI perf job Stage 2 compare/enforce landed; Stage 3 required-check promotion remains — open
- Function: ci
- Needed: Stage 2 landed in `perf-ci-stage2` (#980/#984): runner-captured release baselines (`mock-release.json` is the DLL transport), merge-base `-Compare ... -Enforce -RequireMatch` in the non-required CI `perf` job, and all four provenance keys (`commit`, `cpu`, `dll_sha256`, `jar_sha256`) ignored in every comparison (value, presence, and absence; owner decision 2026-12-24); remaining: collect 20 green enforced runs across ≥2 runner images, then the owner decision for the required-check promotion (including the grill notes' open questions on recording the runner image and requiring a demonstrated regression catch).
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-24-perf-ci-stage2-compare-enforce`

### DEF-2026-12-24-browse-connect-pwd-residual — `browse_connect` still sends `PWD`, `ApiKey`, and `AccessToken` in `in_connection_string` — accepted
- Function: SQLBrowseConnect, SQLBrowseConnectW
- Needed: `BrowseConnectRequest` has no auth material field, so `browse_wire_connection_string` keeps `PWD`, `ApiKey`, and `AccessToken` in `in_connection_string` (ADR 0009 decision 9); a wire change adding structured auth to browse is required to drop them.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-24-browse-connect-pwd-residual`

### DEF-2026-12-21-longvarchar-200kb-capture-uses-text-type — 200 KB LONGVARCHAR query case captures SQL Server `text`/`varchar(max)` spellings — open
- Function: cross-cutting
- Needed: the Trino sidecar trigger fired (its ANSI profile passes `varchar(max)`/`text` through and Trino rejects them); the fixture-table resolution landed in `fix/longvarchar-fixture-table`: the case is now `longvarchar_20kb` with pure ANSI query text `select long_text from longvarchar_fixture`, and the capture tool creates/drops `dbo.longvarchar_fixture (long_text text)` with one 20,000-byte `a` cell. The old SQL Server-spelled SQL stays as an ANSI pass-through fixture (`ansi_pass_longvarchar_tsql_spelling`). Remaining conditional: the Trino sidecar has no `LONGVARCHAR` type, so its metadata (`SQL_VARCHAR` 12) still differs from the captured `-1`/`2147483647`; that needs a Trino baseline or documented skip, and its fixture seed needs `dbo.longvarchar_fixture`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-21-longvarchar-200kb-capture-uses-text-type`
