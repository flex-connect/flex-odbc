---
id: DEF-2026-12-07-mid-session-oauth2-token-refresh-is-not
kind: def
state: resolved
status_text: resolved (2026-12-09, task `8-oauth-refresh-contract`)
title: Mid-session OAuth2 token refresh is not defined
date: 2026-12-07
track: security
order: 239
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, while writing ADR 0009
- Observed: the host acquires a token at connect and sends one
  `OAuth2Auth` access token. There is no message to push a refreshed token to
  the sidecar, so a token rejected after connect returns `28000` on that
  call; a new connection refreshes.
- Expected: ADR 0009 decision 6 records this as a v1 limitation.
- Resolved (2026-12-09, task `8-oauth-refresh-contract`): ADR 0009 decision 6
  (**Mid-session refresh (reactive)**) and
  `docs/test-specs/phase-8/auth-refresh-wire.md` freeze exactly one v1 path.
  The sidecar signals a rejected token with an `OperationResponse`
  `success = false` / `28000`; the host acquires a fresh token
  non-interactively from the cache or a refresh grant, sends
  `Request.refresh_auth = 37` carrying only the access token, and retries the
  operation once. The capability bit is `supports_auth_refresh = 7` in both
  hello messages and `PROTOCOL_VERSION` stays 1. A refresh-acquisition failure
  is `28000`, a sidecar `success = false` reply surfaces its own `sql_state`,
  and a transport failure is `08S01`. Proactive refresh near expiry stays out of
  v1. The lane-1 tasks `8-oauth-refresh-wire` and `8-oauth-refresh-samples`
  implement it.
- Needed: nothing.
- Implemented (2026-12-10, tasks `8-oauth-refresh-wire` and
  `8-oauth-refresh-samples`): the `28000` signal, `supports_auth_refresh`, the
  access-token-only `Request.refresh_auth = 37` / `Response.refresh_auth = 15`,
  the one-retry host path, the mock modes, and the Rust/C#/Java sample support
  landed. Proactive refresh near expiry remains out of v1.
