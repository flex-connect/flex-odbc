---
id: DEF-2026-12-08-sqlsetenvattr-rejects-sql-attr-output-nt
kind: def
state: resolved
status_text: resolved (2026-12-10)
title: `SQLSetEnvAttr` rejects `SQL_ATTR_OUTPUT_NTS = SQL_TRUE`
date: 2026-12-08
track: odbc
order: 231
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetEnvAttr
- Found by: architect, while implementing `SQLGetEnvAttr`
  (`5-sql-get-env-attr`)
- Observed: `SQLGetEnvAttr` reports the documented fixed
  `SQL_ATTR_OUTPUT_NTS` (`SQL_TRUE`), but the landed `SQLSetEnvAttr` accepts
  only `SQL_ATTR_ODBC_VERSION`; setting `SQL_ATTR_OUTPUT_NTS` to `SQL_TRUE`
  returns `HY092`. The reference's attribute table says that set returns
  `SQL_SUCCESS` and that `SQL_FALSE` is `HYC00`.
- Expected: [SQLSetEnvAttr
  `SQL_ATTR_OUTPUT_NTS`](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetenvattr-function?view=sql-server-ver17).
- Resolved: `5-sql-set-env-attr-output-nts` adds the host-local setter arm.
  `SQL_TRUE` is `SQL_SUCCESS` with no sidecar frame or stored state, allowed
  before or after a connection; `SQL_FALSE` is `SQL_ERROR`/`HYC00`; any other
  integer is `SQL_ERROR`/`HY024`. Unit, SDK conformance, and ABI coverage pin
  it. Spec: `docs/test-specs/phase-5/sql-get-env-attr.md`.
- Residual: none. The `.claude/rules/odbc-behavior.md` `SQLSetEnvAttr` bullet
  was updated to the landed behavior (the `SQL_ATTR_OUTPUT_NTS` setter arm and
  the getter's fixed value) from the main session on 2026-12-10.
