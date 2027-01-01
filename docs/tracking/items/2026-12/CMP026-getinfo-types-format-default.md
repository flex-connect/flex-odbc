---
id: CMP026-getinfo-types-format-default
kind: issue
state: resolved
status_text: resolved (2026-12-29, task C6, PR #1081)
title: many defined SQLGetInfo types still return the format default.
date: 2026-12-27
track: compliance
priority: medium
effort: M
rationale: many defined SQLGetInfo types still return the format default.
evidence: `sdk/src/odbc/info.rs`
action: Give the common folding and metadata types honest host defaults, or have each sidecar advertise them through `get_info_values`; make `SQL_DESCRIBE_PARAMETER` follow the same sidecar capability that `SQLGetFunctions` uses.
source: docs/compliance/agreed-findings.md
plan: PT-10
updated: 2026-12-31
---

- **Defect.** `get_info` falls to `format.default_value()` for a defined type
  with no cursor, parameter-array, host, capability, override, or advertised
  value (`sdk/src/odbc/info.rs:110-139`); `default_value` returns `"N"` for
  `YesNo`, `""` for `Text`, and 0 for numbers (`:74-81`). `defined_format` lists
  the defined ids (`:322-353`), but `host_value` (`:528-550`) and
  `capability_value` (`:609`) do not answer many of them. Examples:
  `SQL_SUBQUERIES` (95) = 0, `SQL_UNION` (96) = 0, `SQL_LIKE_ESCAPE_CLAUSE`
  (113) = `"N"`, `SQL_DESCRIBE_PARAMETER` (10002) = `"N"` (although
  `SQLDescribeParam` is exported and `SQLGetFunctions` reports it supported
  unless the sidecar lists it unimplemented; `sdk/src/odbc/functions.rs:131,214`),
  `SQL_OUTER_JOINS` (38) = `""`, `SQL_KEYWORDS` (89) = `""`,
  `SQL_PROCEDURE_TERM` (40) = `""`, `SQL_TXN_ISOLATION_OPTION` (72) = 0,
  `SQL_DEFAULT_TXN_ISOLATION` (26) = 0, `SQL_PROCEDURES` (21) = `"N"`,
  `SQL_EXPRESSIONS_IN_ORDERBY` (27) = `"N"`. The Rust sample advertises no
  `get_info_values` (`samples/rust-sample/src/backend/mod.rs:36-37`), so the
  defaults apply.
- **Impact.** Power BI and Tableau use subquery, union, and predicate
  capabilities to decide what SQL to send; with 0 they may avoid `UNION` or
  subqueries, or pull more data. A blank outer-join or keyword answer gives
  generic tools no guidance.
- **Authority.** SQLGetInfo (Information Types table; default values for
  defined but inapplicable types),
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17.
- **Fix shape.** Give the common folding and metadata types honest host
  defaults, or have each sidecar advertise them through `get_info_values`; make
  `SQL_DESCRIBE_PARAMETER` follow the same sidecar capability that
  `SQLGetFunctions` uses.
- **Status (2026-12-27).** Open (Medium). From the Grok review reconciliation
  (Grok 2026-12-24 M1, residual of Dec 16 F6 / CMP023); re-verified at HEAD
  `b1dc7d0c`.
- PR: #1081
- Resolved (2026-12-29, task C6): connection-scoped host defaults for
  `SQL_SUBQUERIES` (31), `SQL_UNION` (3), `SQL_LIKE_ESCAPE_CLAUSE` (`"Y"`),
  `SQL_OUTER_JOINS` (`"F"`), `SQL_KEYWORDS` (sorted SQL-92 reserved words),
  `SQL_PROCEDURE_TERM` (`"procedure"`), `SQL_PROCEDURES` (`"Y"`), and
  `SQL_EXPRESSIONS_IN_ORDERBY` (`"Y"`); `SQL_DEFAULT_TXN_ISOLATION` and
  `SQL_TXN_ISOLATION_OPTION` follow `SQL_TXN_CAPABLE` (0 for `SQL_TC_NONE`,
  else `SQL_TXN_READ_COMMITTED`); `SQL_DESCRIBE_PARAMETER` follows the
  `SQLGetFunctions` capability for `SQLDescribeParam`.
