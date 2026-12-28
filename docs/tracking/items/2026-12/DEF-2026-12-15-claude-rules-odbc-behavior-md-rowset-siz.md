---
id: DEF-2026-12-15-claude-rules-odbc-behavior-md-rowset-siz
kind: def
state: resolved
status_text: resolved (2026-12-20, docs/rules-sweep)
title: `.claude/rules/odbc-behavior.md` rowset-size sentence is doc-behind
date: 2026-12-15
track: docs
order: 86
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while reviewing the `memory-m2-rowset-size-cap`
  implementation.
- Observed: `.claude/rules/odbc-behavior.md` says `SQL_ATTR_ROW_ARRAY_SIZE`
  (with the `SQL_ROWSET_SIZE` alias) “accepts any value at or above 1”. After
  M2 the host caps the fetch rowset size at `MAX_ROW_ARRAY_SIZE = 65535` and
  rejects a larger value with `SQL_ERROR`/`HY024`
  (`sdk/src/odbc/attributes.rs`); the ARD header `SQL_DESC_ARRAY_SIZE` write
  shares the cap (`sdk/src/odbc/descriptor.rs`).
- Expected: the rule should read that the attribute accepts `1..=65535` and
  rejects a larger value with `HY024`, leaving the stored value unchanged, and
  that the `SQL_DESC_ARRAY_SIZE` header shares the cap.
- Needed: apply in the main session, the only actor allowed to write
  `.claude/`; a queue task may not.
- Resolved: the `SQLSetStmtAttr` bullet now says
  `SQL_ATTR_ROW_ARRAY_SIZE`/`SQL_ROWSET_SIZE` accepts `1..=65535`, rejects a
  larger value with `HY024` leaving the stored value unchanged, and the ARD
  header `SQL_DESC_ARRAY_SIZE` shares the cap (`HY092` on `SQLSetDescField`).
