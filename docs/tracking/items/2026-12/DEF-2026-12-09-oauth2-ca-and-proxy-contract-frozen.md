---
id: DEF-2026-12-09-oauth2-ca-and-proxy-contract-frozen
kind: def
state: resolved
status_text: resolved (CA half superseded)
title: OAuth2 CA and proxy contract frozen
date: 2026-12-09
track: security
order: 188
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, task `8-oauth-ca-proxy-contract`
- Observed: ADR 0009 decisions 5, 6, 8, and 10 and
  `docs/test-specs/phase-8/oauth-flows.md` froze PEM-only
  `OAuth2CaFile`/`OAuth2CaCert` roots that replace the Windows trust store,
  `OAuth2Proxy` as `system`/`none`/explicit, and the `IM001`/`08001` mapping.
  WinHTTP has no per-session custom-root API, so the CA contract could not be
  implemented without a validation bypass, and the task blocked.
- Expected: `8-oauth-system-trust-contract` supersedes the CA half: the
  Windows system store is the only trust source and a supplied CA key is
  `IM001`. The proxy grammar and mapping carry forward.
- Needed: no further CA design work.
