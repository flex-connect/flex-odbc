---
id: DEF-2026-12-09-oauth2-proxy-contract-frozen-implementat
kind: def
state: resolved
status_text: resolved (2026-12-10, task `8-oauth-proxy-fixture`)
title: OAuth2 proxy contract frozen; implementation pending
date: 2026-12-09
track: security
order: 189
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, task `8-oauth-system-trust-contract`
- Observed: ADR 0009 decisions 5, 6, 8, and 10 and
  `docs/test-specs/phase-8/oauth-flows.md` freeze `OAuth2Proxy` as
  `system`/`none`/explicit-`http`, no proxy credentials, `https://` proxy
  deferred and `IM001`, and the `IM001`/`08001` mapping. `sdk/src/oauth` had no
  proxy key yet.
- Expected: the contract is normative; the lane-1 fixture and implementation
  replace the old CA fixture and implement it.
- Needed: none. `OAuth2Proxy` parsing and validation, the per-request policy
  recording, and the WinHTTP system/none/explicit-http wiring landed with the
  proxy-only fixture on the same branch. Still deferred: proxy authentication
  and credential storage, an `https://` proxy, and the GH-runner-only
  real-TLS/proxy tier.
