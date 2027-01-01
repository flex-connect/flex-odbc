---
id: SEC017-ansi-double-decode-surrogate
kind: grooming
state: resolved
status_text: resolved (2026-12-28, task SEC017-ansi-double-decode-surrogate, PR #1044)
title: ANSI double decode and lone-surrogate loss
date: 2026-12-27
track: security
priority: low
effort: M
rationale: ANSI double decode and lone-surrogate loss
evidence: `mappings.rs:74-80` decodes, normalizes, converts with `String::from_utf16_lossy`, and re-encodes; `statement.rs:551-552` decodes again. `platform.rs:1353-1386` uses flags 0; `:1398-1445` encodes with best-fit. The wide path runs `from_utf16_lossy` at `statement.rs:615`.
action: `10-sql-rewrite-safety` Part 3: normalize once; `MB_ERR_INVALID_CHARS` + `22018`; correct ADR 0017 §2 and the deferred text.
source: docs/security/agreed-findings.md
plan: PT-25
updated: 2026-12-31
---

- **Evidence.** `mappings.rs:74-80` decodes, normalizes, converts with
  `String::from_utf16_lossy`, and re-encodes; `statement.rs:551-552` decodes
  again. `platform.rs:1353-1386` uses flags 0; `:1398-1445` encodes with
  best-fit. The wide path runs `from_utf16_lossy` at `statement.rs:615`.
- **Correction.** The second decode cannot lose bytes (it decodes valid ACP
  output); the first round trip loses only invalid CP_ACP input. The reachable
  loss the review missed is the wide path: a lone surrogate becomes U+FFFD,
  contradicting ADR 0017 §2 and `docs/deferred.md:431`.
- **Disposition.** `10-sql-rewrite-safety` Part 3: normalize once;
  `MB_ERR_INVALID_CHARS` + `22018`; correct ADR 0017 §2 and the deferred text.
- **Status update (2026-12-26): still open (partially fixed).** Fixed:
  `sdk/src/odbc/sql_normalize/mod.rs:191`;
  `sdk/src/odbc/ffi/statement/exec.rs:578-597`; call sites `:808-816,1082-1091`;
  `sdk/src/odbc/ffi/connection.rs:2051-2060,2173-2186`. Residual:
  `sdk/src/odbc/ffi/strings.rs:161-168` lossy `read_wide_string` at
  `connection.rs:208,483,704`, `catalog.rs:264,307`, `attributes.rs:134`,
  `descriptor.rs:1175`; `sdk/src/odbc/convert/parameter/mod.rs:893,1071` are
  direct `String::from_utf16_lossy` calls on `SQL_C_WCHAR` parameter data.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §3.3
  marks fixed per ledger scope; this ledger keeps the residual open (see
  Disputes).
- PR: #1044
- Resolved (2026-12-28, task SEC017-ansi-double-decode-surrogate, PR #1044): `read_wide_string` and the
  `SQL_C_WCHAR` parameter paths reject lone surrogates with `SQL_ERROR`/`22018`
  (`DriverError::InvalidUtf16` / `ConvertError::invalid_character`); valid
  UTF-16 behavior is unchanged.
