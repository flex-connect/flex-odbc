---
id: SEC044-sidecar-authoritative-oauth2-provider-co
kind: def
state: resolved
status_text: implemented (`3fdd0ef6`)
title: Sidecar-authoritative OAuth2 provider configuration
date: 2026-12-17
track: security
order: 58
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: owner decision (2026-12-17), reconciling
  `docs/security/agreed-findings.md` SEC050 and SEC051 (10-secrets-auth Part 2)
- Observed: the host merged connection-string/DSN OAuth2 provider keys over
  sidecar `AuthConfigResponse.oauth2` metadata, so an application could
  override the admin-configured endpoints, discovery URL, scope, client id,
  flow, client auth, redirect URI, and timeouts. The sidecar-chosen endpoints
  and discovery URL were also an SSRF surface (SEC051), and
  `token_response_fields` allowed a slot to reuse another slot's reserved
  RFC 6749 default name (SEC050).
- Expected: the sidecar is the admin-configured source of truth for OAuth2
  provider and client configuration. Connection-string/DSN provider keys
  (`OAuth2Preset`, `OAuth2Flow`, `OAuth2ClientId`, `OAuth2ClientAuth`,
  `OAuth2DiscoveryUrl`, `OAuth2Issuer`, `OAuth2AuthorizationEndpoint`,
  `OAuth2TokenEndpoint`, `OAuth2DeviceAuthorizationEndpoint`, `OAuth2Scope`,
  `OAuth2RedirectUri`, `OAuth2HttpTimeoutMs`, `OAuth2InteractiveTimeoutMs`)
  are `IM001` by presence, before inference, `auth_config`, or `connect`.
  Secrets (`OAuth2ClientSecret`, literal access/refresh tokens) and
  `OAuth2Proxy` stay host-side. Additive `OAuth2Provider` fields 10-14
  (`default_flow`, `client_auth`, `redirect_uri`, `http_timeout_ms`,
  `interactive_timeout_ms`) and the `OAUTH2_FLOW_DEVICE_CODE`/`OAuth2ClientAuth`
  enum additions are gated by `supports_auth_config` with no version bump.
  OAuth2 requires both `supports_auth_material` and `supports_auth_config`;
  empty `methods` or an absent provider for OAuth2 is `IM001`; every provided
  provider value is validated fail-closed as `IM001`; `token_response_fields`
  adds the reserved cross-name check (SEC050 resolved); discovery uses the
  provider `discovery_url` else `issuer`; SEC051 is accepted by design under the
  sidecar-authoritative decision.
- Needed: the docs-only task `8-oauth-sidecar-config` amended ADR 0009
  decisions 1, 2, 4-6, 8, 10, 12, `oauth-flows.md`, `auth-wire.md`, the phase-8
  README, `docs/sidecar-guide.md` §5, and `docs/security/agreed-findings.md`.
  The lane-1 task `3fdd0ef6` implemented it, including the reserved cross-name
  check in `TokenResponseFields::validate`; no capture deviation and no
  baseline change. The accepted residual for SEC051 is recorded in ADR 0009
  decision 4.
