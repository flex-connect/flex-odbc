---
id: CMP027-odbc-escape-sequence-translation
kind: issue
state: resolved
status_text: superseded by F32 (owner decision 2026-12-27)
title: ODBC escape sequences are only partly translated (default tsql profile lacks Appendix E renames; postgres pass-through).
date: 2026-12-27
track: compliance
priority: medium
effort: M
rationale: ODBC escape sequences are only partly translated (default tsql profile lacks Appendix E renames; postgres pass-through).
evidence: `sdk/src/odbc/sql_normalize`, `sdk/src/odbc/info.rs`
action: superseded by F32 (owner decision 2026-12-27): the host normalizer becomes dialect-neutral; no Appendix E renames
source: docs/compliance/agreed-findings.md
plan: PT-09
updated: 2026-12-27
---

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
  F32.
