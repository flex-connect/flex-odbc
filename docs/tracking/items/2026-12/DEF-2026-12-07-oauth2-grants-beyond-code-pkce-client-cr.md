---
id: DEF-2026-12-07-oauth2-grants-beyond-code-pkce-client-cr
kind: def
state: wontfix
status_text: resolved (2026-12-24, won't-do)
title: OAuth2 grants beyond code+PKCE, client credentials, and device code are out of v1
date: 2026-12-07
track: security
order: 240
rationale: owner decision 2026-12-24: JWT bearer, token exchange, DPoP, and OAuth2 over mTLS are explicitly not supported and won't be done
evidence: `docs/deferred/archive/2026-12.md:5516-5538`, ADR 0009 decision 10
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, while writing ADR 0009
- Observed: the JWT bearer grant, token exchange, DPoP/token binding, and
  OAuth2 over mutual TLS to the data source are not part of the inference or
  acquisition surface. The device authorization grant is now implemented by
  queue task `8-oauth-device-code` (contract in ADR 0009 decisions 5-10 and
  `docs/test-specs/phase-8/oauth-device-code.md`).
- Expected: ADR 0009 decisions 1 and 5; each remaining grant adds keys and
  flow logic.
- Needed: a later ADR per remaining grant if a target data source requires
  it.
- Resolved (2026-12-24, won't-do): owner decision — the JWT bearer grant
  (RFC 7523), token exchange (RFC 8693), DPoP/token binding (RFC 9449), and
  OAuth2 over mutual TLS (RFC 8705) are explicitly not supported and won't be
  done. None can be supported without a host-side change: the host owns OAuth2
  token acquisition (ADR 0009 decision 6), so JWT bearer and token exchange
  need new host-side keys, signing, and flow logic, and DPoP and mTLS also
  need sidecar/proto changes. The implemented surface stays authorization code
  + PKCE, client credentials, device code, the refresh grant, and literal
  access/refresh tokens; simple JWT bearer-token auth (a JWT access token
  presented as a bearer token, e.g. Trino's JWT authenticator) is already
  supported through `AccessToken` and `OAuth2AccessToken`.
