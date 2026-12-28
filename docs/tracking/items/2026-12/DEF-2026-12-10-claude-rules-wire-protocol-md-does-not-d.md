---
id: DEF-2026-12-10-claude-rules-wire-protocol-md-does-not-d
kind: def
state: resolved
status_text: resolved (2026-12-11, document audit D26)
title: `.claude/rules/wire-protocol.md` does not describe `refresh_auth`
date: 2026-12-10
track: docs
order: 160
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architecture-evaluator, while auditing task
  `7-architecture-audit-refresh`
- Observed: the v1 envelope carries `RefreshAuthRequest refresh_auth = 37` and
  `RefreshAuthResponse refresh_auth = 15`, and both hello sides advertise
  `supports_auth_refresh` (`proto/driver.proto:54-55,71,83,93`;
  `proto/auth.proto:100`), but the path-scoped wire-protocol rule has no
  `refresh_auth` or `supports_auth_refresh` entry.
- Expected: the rule matches `proto/` and the phase-8 refresh spec
  (`docs/test-specs/phase-8/auth-refresh-wire.md`).
- Needed: an interactive session outside the queue; the queue brief forbids
  writes under `.claude/`.
- Resolved (2026-12-11, document audit D26): the rule now lists
  `refresh_auth = 37`, `Response.refresh_auth = 15`, and
  `supports_auth_refresh`, and states that the host sends `refresh_auth` only
  when both peers advertised it.
