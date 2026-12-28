---
id: DEF-2026-12-10-claude-rules-odbc-behavior-md-sqlgetinfo
kind: def
state: resolved
status_text: resolved (2026-12-10, main session)
title: `.claude/rules/odbc-behavior.md` SQLGetInfo bullet is stale
date: 2026-12-10
track: odbc
order: 170
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetInfo
- Found by: task-reviewer, reviewing `4-docs-hy096-closeout` (Phase 4)
- Observed: the SQLGetInfo bullet still says every other InfoType is
  `SQL_ERROR`/`HYC00` and lists `SQL_DRIVER_ODBC_VER` as `"03.52"`. The host
  returns `"03.50"` (`sdk/src/odbc/info.rs`) and classifies ODBC-reserved
  undefined values (0-999 and 10000-19999) as `HY096`, with `HYC00` only for
  unsupported driver-specific values.
- Expected: the path-scoped rule matches the landed behavior and the
  current-facing spec.
- Resolved: the main session updated the bullet to `"03.50"` and to the landed
  classification (reference defaults for defined InfoTypes, `HY096` for
  reserved-undefined values, `HYC00` for unsupported driver-specific values).
  No code change.
