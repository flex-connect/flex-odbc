---
id: ARC032-tsql-profile-fn-renames
kind: issue
state: resolved
status_text: resolved (2026-12-29, task F32, PR #1087)
title: The default `tsql` profile unwraps `{fn ...}` without Appendix E renames, so ODBC scalar function names reach the sidecar
date: 2026-12-27
track: architecture
priority: medium
effort: M
rationale: The default `tsql` profile unwraps `{fn ...}` without Appendix E renames, so ODBC scalar function names reach the sidecar
evidence: `sdk/src/odbc/sql_normalize/mappings.rs`, `sdk/src/odbc/sql_normalize/mod.rs`
action: add the Appendix E renames and `TIMESTAMPADD`/`TIMESTAMPDIFF` handling to the `tsql` profile, or document that sidecar authors must handle ODBC function names.
source: docs/architecture/agreed-findings.md
plan: PT-09
updated: 2026-12-31
---

- Evidence:
  - `sdk/src/odbc/sql_normalize/mod.rs:20-24` makes `SqlDialect::Tsql` the
    default.
  - `sdk/src/odbc/sql_normalize/mappings.rs:65-72` defines `EscapeDialect::Tsql`
    ("`{fn name(args)}` unwraps generically") and `EscapeDialect::Ansi`
    (Appendix E mappings); `:596-632` (`map_escape`) drops `{ fn ` and the
    trailing `}` for any non-`convert` function in the `Tsql` profile and
    normalizes the arguments, leaving the function name unchanged; `:642-703`
    (`map_ansi_fn`) applies `ANSI_RENAMES` (`:122-130`, e.g. `ucase` → `UPPER`)
    and `ANSI_IDENTITY_FUNCTIONS` only in the `Ansi` profile.
  - `docs/developer/sidecar-guide.md:670-685,800-838` documents the `tsql`
    profile as the shared ODBC escape rewrite and the `ansi` profile as the one
    with Appendix E scalar mappings.
- Problem: the seam, dialect key, and raw-SQL opt-out exist (ADR 0022), and the
  bracket false positive is fixed by context checks, but with the default
  profile `{fn UCASE(x)}` still goes to the sidecar as `UCASE(x)`. Sidecars for
  non-ODBC backends still need to know ODBC scalar function names unless the
  DSN sets `SqlDialect=ansi` or the sidecar sets `supports_raw_sql`.
- Smallest fix: add the Appendix E renames and `TIMESTAMPADD`/`TIMESTAMPDIFF`
  handling to the `tsql` profile, or document that sidecar authors must handle
  ODBC function names.
- Scope: one PR in `sdk/src/odbc/sql_normalize/` plus tests; overlaps ARC062
  (normalization seam) and ARC052 (bracket rewriting).
- Decision (2026-12-27, owner): the host normalizer is dialect-neutral:
  tokenize the query and unescape ODBC escape sequences only. Remove the
  dialect-specific parser and rewrites (T-SQL `TOP`, `COUNT_BIG`, bracket
  identifiers) and do not rewrite function names (no Appendix E renames such as
  `UCASE` → `UPPER`, and no `{fn CONVERT(...)}` → `CAST(...)` rewrite;
  `{fn name(args)}` unwraps to `name(args)`). Positive tests use ANSI standard
  SQL (e.g. `FETCH FIRST N ROWS ONLY OFFSET M ROWS` instead of `TOP`/`LIMIT`);
  negative tests assert non-ANSI syntax (`LIMIT N OFFSET M`, `TOP N`) passes
  through unchanged.
- Classification: SQL normalization / design gap (judgment call).
- Counter-round: accepted (medium) from the Grok review reconciliation (Grok
  M5); re-verified at `b91f730c`.
- Status: open (medium).
- PR: #1087
- Resolved (2026-12-29, task F32): the host normalizer is dialect-neutral (ADR 0043): one profile for every `SqlDialect` value, ODBC escape unescaping only; the T-SQL `TOP`/`COUNT_BIG`/bracket rewrites, `{fn CONVERT}` to `CAST`, and Appendix E renames are removed; exact-text consumers and docs are rekeyed.
