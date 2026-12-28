---
id: DEF-2026-12-03-sqlnumparams-reports-the-prepared-text-s
kind: def
state: resolved
status_text: resolved
title: SQLNumParams reports the prepared text's marker count
date: 2026-12-03
track: odbc
order: 344
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: architect, on the user's direction (placeholder until sidecar
  parsing)
- Observed: after a successful prepare the host reported 0 whether or not
  anything was bound; it was a placeholder, not the marker count.
- Expected: the [SQLNumParams
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumparams-function?view=sql-server-ver17)
  defines the answer as the IPD `SQL_DESC_COUNT`, i.e. the markers in the
  statement. Bindings do not define it.
- Resolution: the host counts the markers in the text a successful prepare
  stored (`sdk/src/odbc/parameters.rs`), skipping string literals, quoted and
  bracketed identifiers, and `--`/`/* */` comments; bindings do not change the
  count, and `HY010` precedes it. `statement_bind_parameter` and the ABI tier
  cover the count.
