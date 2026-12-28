---
id: DEF-2026-12-09-sidecar-driven-oauth2-discovery
kind: def
state: resolved
status_text: resolved (2026-12-10, task `8-oauth-sidecar-discovery`)
title: Sidecar-driven OAuth2 discovery
date: 2026-12-09
track: security
order: 185
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, task `8-oauth-sidecar-discovery-contract`
- Observed: the landed auth-config exchange carries `issuer`, full endpoints,
  `default_scope`, and `default_client_id`, but has no `discovery_url` or
  `device_authorization_endpoint`, and the host has no explicit
  `OAuth2DiscoveryUrl` key. The `SQLDriverConnect` echo returns an
  application-supplied OAuth2 access token, refresh token, or client secret
  unchanged.
- Expected: ADR 0009 decisions 4, 6, and 9 and
  `docs/test-specs/phase-8/auth-wire.md` and `oauth-flows.md` freeze
  `OAuth2Provider.discovery_url` (field 7) and
  `device_authorization_endpoint` (field 8), the explicit
  `OAuth2DiscoveryUrl` key, the explicit-then-sidecar precedence, exact-URL
  fetching, issuer matching, the `IM001`/`HY000`/`08001` mapping, the discovery
  cache key (normalized supplied issuer when known, else the discovery URL),
  and echo redaction of `OAuth2AccessToken`, `OAuth2RefreshToken`, and
  `OAuth2ClientSecret` to `***`. `PWD` is unchanged. There is no wire version
  bump; the new fields are optional and gated by `supports_auth_config`.
- Needed: the lane-1 task `8-oauth-sidecar-discovery` implements the proto
  fields, key parsing, precedence, cache key, and redaction; no further design
  work.
- Resolved (2026-12-10, task `8-oauth-sidecar-discovery`): the proto fields 7-8,
  the explicit `OAuth2DiscoveryUrl` key, the explicit-then-sidecar precedence,
  exact-URL fetching, issuer matching, the discovery cache key, and the echo
  redaction landed. `8-auth-abi-coverage-sidecar-discovery` added ABI cases for
  sidecar discovery precedence, the non-https `IM001` (naming
  `OAuth2DiscoveryUrl`), a full sidecar provider config, and echo redaction.
- Superseded (2026-12-17, `8-oauth-sidecar-config`): the explicit
  `OAuth2DiscoveryUrl` key and explicit-then-sidecar precedence are replaced by
  sidecar-authoritative provider configuration; the key is `IM001` and the
  provider `discovery_url` wins over `issuer`.
