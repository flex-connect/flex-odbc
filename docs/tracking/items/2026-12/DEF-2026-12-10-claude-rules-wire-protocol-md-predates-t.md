---
id: DEF-2026-12-10-claude-rules-wire-protocol-md-predates-t
kind: def
state: resolved
status_text: resolved (2026-12-11, main session)
title: `.claude/rules/wire-protocol.md` predates the bare-value auth surface
date: 2026-12-10
track: docs
order: 161
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, task `8-auth-docs-reconcile`
- Observed: the path-scoped rule names `ConnectRequest.auth = 3`,
  `auth_config = 35`, and the material/config capability bits, and it now
  carries `supports_auth_refresh`, `Request.refresh_auth = 37`, and
  `Response.refresh_auth = 15` (D26, 2026-12-11). It does not state
  that the auth material carries only bare values (`ApiKey` with an optional
  `ApiKeyName`, `AccessToken`, and literal `OAuth2AccessToken`/
  `OAuth2RefreshToken`), that the sidecar owns API-key placement, or that
  `ApiKeyAuth` has no `location` field and `ApiKeyLocation` is removed.
- Expected: the rule matches `proto/auth.proto` and `proto/driver.proto`.
- Resolved (2026-12-11, main session): the bullet from
  `docs/agent-changes/wire-protocol-bare-value.md` is applied to
  `.claude/rules/wire-protocol.md`; the refresh and `-TlsCa` wording stays as
  it was.
