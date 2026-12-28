---
id: DEF-2026-12-10-sqlsetenvattr-sql-attr-cp-match-is-hy092
kind: def
state: resolved
status_text: resolved (2026-12-10)
title: `SQLSetEnvAttr(SQL_ATTR_CP_MATCH)` is `HY092` while the getter's is `HYC00`
date: 2026-12-10
track: odbc
order: 173
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetEnvAttr
- Found by: reviewer, while reviewing `5-sql-set-env-attr-output-nts`
- Observed: `SQL_ATTR_CP_MATCH` (202) is a valid ODBC 3.0 environment attribute
  implemented by the Driver Manager. `SQLGetEnvAttr` reports `HYC00` for it,
  while `SQLSetEnvAttr` falls through to `HY092`. The behavior predates the
  `SQL_ATTR_OUTPUT_NTS` change and the new setter arm does not touch it.
- Expected: [SQLSetEnvAttr
  SQLSTATE](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetenvattr-function?view=sql-server-ver17).
  The setter's `HYC00` row is marked (DM) and scoped to
  `SQL_ATTR_OUTPUT_NTS` `SQL_FALSE`, so `HY092` for `SQL_ATTR_CP_MATCH` is
  defensible, but the getter/setter asymmetry needs one decision.
- Resolved: `5-sql-set-env-attr-cp-match` settles one rule for both
  entrypoints: `SQL_ATTR_CP_MATCH` is a valid ODBC 3.0 environment attribute
  the driver does not implement (the Driver Manager performs the match), so
  `SQLSetEnvAttr` now returns `SQL_ERROR`/`HYC00` like the getter, matching the
  attribute id before the value and storing no state. The `HY092` fall-through
  stays for an undeclared id, a connection attribute, and the ODBC 3.8
  `SQL_ATTR_CONNECTION_POOLING` (above the 3.5 version, so "not valid for the
  version"). Unit, SDK conformance, and ABI coverage pin it. Spec:
  `docs/test-specs/phase-5/sql-get-env-attr.md`.
- Residual: `.claude/rules/odbc-behavior.md`'s `SQLSetEnvAttr` bullet still
  says the setter returns `HY092` for `SQL_ATTR_CP_MATCH`; the harness's
  sensitive-file guard denies writes under `.claude/`, so the one-line rule
  update rides with the other rules-staleness items. No code change.
