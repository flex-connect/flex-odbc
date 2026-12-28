---
id: DEF-2026-12-17-claude-rules-wire-protocol-md-still-says
kind: def
state: resolved
status_text: resolved (2026-12-20, docs/rules-sweep)
title: `.claude/rules/wire-protocol.md` still says the raw connection string crosses the wire
date: 2026-12-17
track: cross-cutting
order: 67
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, task `10-secrets-auth`.
- Observed: the rule file describes the `auth_config`/`connect` connection
  string as raw; the host now sends the redacted form (ADR 0009 decision 9).
- Needed: the operator updates the rule text; the lane cannot write `.claude/`.
- Resolved: the wire rule now describes the redacted connection string
  (`wire_connection_string` drops the secret keys; `OutConnectionString` echoes
  `***` for supplied secrets and omits them with `SAVEFILE`; never logged).
