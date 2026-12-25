---
paths:
  - "test-harness/**"
  - "test-harness/**/*"
---

## Test harness rule pointer

`test-harness/**` does not auto-load the ODBC or wire rule files. When a
harness edit needs a behavior or protocol invariant, read only the matching
file:

- Connection, cancel, handles, enumeration, setup glue: `.claude/rules/odbc-connect.md`
- Prepare, execute, more-results, close/free, async: `.claude/rules/odbc-execute.md`
- Bind, parameters, data-at-execution: `.claude/rules/odbc-bind.md`
- Descriptors and attributes: `.claude/rules/odbc-attributes.md`
- Fetch, describe, row count: `.claude/rules/odbc-fetch.md`
- `SQLGetData`: `.claude/rules/odbc-get-data.md`
- Scroll, bookmarks, `SQLSetPos`, bulk: `.claude/rules/odbc-cursor.md`
- `SQLGetInfo`, functions, type info: `.claude/rules/odbc-info.md`
- Catalog functions: `.claude/rules/odbc-catalog.md`
- Diagnostics: `.claude/rules/odbc-diagnostics.md`
- ANSI/wide forms: `.claude/rules/odbc-strings-wide.md`
- Envelope, dispatch, schema: `.claude/rules/wire-protocol.md`
- Capabilities and authentication: `.claude/rules/wire-capabilities.md`
- Results, diagnostics, SQL text: `.claude/rules/wire-results.md`
- Discovery and lifecycle: `.claude/rules/config.md`

Search the rule file; do not read a large rule or baseline whole.
