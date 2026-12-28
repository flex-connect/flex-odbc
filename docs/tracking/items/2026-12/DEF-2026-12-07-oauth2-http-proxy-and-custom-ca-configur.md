---
id: DEF-2026-12-07-oauth2-http-proxy-and-custom-ca-configur
kind: def
state: resolved
status_text: resolved (2026-12-09, task `8-oauth-system-trust-contract`)
title: OAuth2 HTTP proxy and custom CA configuration were deferred
date: 2026-12-07
track: security
order: 242
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, while writing ADR 0009
- Observed: the OAuth2 HTTP client uses the Windows system trust store and
  system proxy, and endpoints must be https. There was no `OAuth2Proxy` or CA
  key, and the tests use the in-process `ScriptedTransport` seam instead of a
  local HTTPS server, so no test CA is installed.
- Expected: ADR 0009 decisions 5-6 and
  `docs/test-specs/phase-8/oauth-flows.md` freeze `OAuth2Proxy` as
  `system`/`none`/explicit-`http`; external PEM trust roots
  (`OAuth2CaFile`/`OAuth2CaCert`) are not supported (the Windows system store
  is the only source) and a supplied CA key is `IM001`.
- Needed: no CA design work; the CA half is closed. Still deferred: proxy
  authentication and proxy-credential storage, an `https://` proxy, and a
  real-TLS test tier (GH-runner-only provisioned test CA installed in the
  machine Root store; the default gate stays hermetic). Do not add an
  insecure, plaintext, or skip-verify mode.
