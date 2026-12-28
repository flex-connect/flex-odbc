---
id: DEF-2026-12-07-vendor-oauth2-presets-are-not-built-into
kind: def
state: resolved
status_text: resolved (2026-12-24, deferred-vendor-oauth2-presets-closeout)
title: Vendor OAuth2 presets are not built into the host
date: 2026-12-07
track: security
order: 237
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, while writing ADR 0009
- Observed: v1 presets are flow bundles (`oidc`, `authorization_code`,
  `client_credentials`); vendor endpoints come only from the sidecar's
  `AuthConfigResponse.oauth2` metadata (owner decision 2026-12-17: explicit
  provider keys are `IM001`). There is no host-side
  `salesforce`/`azure`/`snowflake` catalog.
- Expected: ADR 0009 decision 5; the sidecar auth-config is the only
  provider-metadata source, and a host catalog is additive.
- Needed: add vendor presets only if a sidecar cannot supply the metadata;
  they are non-secret defaults and need no wire change.
- Resolved (2026-12-24, deferred-vendor-oauth2-presets-closeout): closed as
  resolved by design; the item's condition ("add vendor presets only if a
  sidecar cannot supply the metadata") is not met. The host queries the
  sidecar's OAuth settings after `hello` and before any host-side OAuth flow:
  `resolve_auth_selection` (`sdk/src/odbc/connect.rs:1247`) runs the
  `auth_config` exchange at `connect.rs:919`, before `build_connect_auth`
  (`:925`) and `acquire_oauth2` (`:1402`). `AuthConfigResponse.oauth2`
  (`proto/auth.proto:127`, `:143`) carries the provider metadata (endpoints,
  discovery URL, issuer, client id, flows, default flow, client auth, scope,
  redirect URI, timeouts, token-response fields), and `OAuth2Preset` plus the
  other provider keys are `IM001` (`sdk/src/oauth/config.rs:1777`). ADR 0009
  decision 5 states there is no host preset table. No host, wire, or baseline
  change.
