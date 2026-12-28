---
id: DEF-2026-12-07-claude-rules-wire-protocol-md-does-not-n
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules/wire-protocol.md` does not name the auth entries
date: 2026-12-07
track: security
order: 246
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, while writing ADR 0009
- Observed: the path-scoped wire rule lists the envelope entries and says the
  host sends every entry today; it does not mention `auth_config`,
  `ConnectRequest.auth`, or the two hello capability bits. The harness guards
  writes under `.claude/`.
- Expected: the rule should name `Request.auth_config = 35` /
  `Response.auth_config = 14`, `ConnectRequest.auth = 3`, and
  `supports_auth_material`/`supports_auth_config`, and say the host sends the
  exchange and the material only when the sidecar advertises the capability.
- Needed: apply when writes under `.claude/` are permitted; no code change.
