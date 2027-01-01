# ADR 0009 notes — Data-source authentication

Companion notes for [ADR 0009](../0009-data-source-auth.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## Implementation status

The design was accepted on 2026-12-07 and implemented by the Phase 8 tasks.
There is no SQL Server capture for this phase; the frozen host contract is
`docs/test-specs/phase-8/`.

- **`structured-auth-mandatory` — 2026-12-24 amendment.** Makes structured
  authentication mandatory: `Family::requires_auth_material()` includes
  `Basic`, `wire_connection_string(completed)` drops `PWD`, `ApiKey`, and
  `AccessToken` unconditionally at the `auth_config` and `connect` send sites.
  No proto or wire-schema change.
- **`browse-connect-structured-auth` — 2026-12-30 amendment.** Adds
  `BrowseConnectRequest.auth = 3` (additive, no `PROTOCOL_VERSION` bump) and
  makes `browse_connect` use `wire_connection_string(completed)`, dropping all
  seven secret keys; browse applies the same family inference and capability
  gates as connect (`allow_ui = true` for integrated, OAuth2 from a literal
  `OAuth2AccessToken` only with no `auth_config` exchange). Closes
  `DEF-2026-12-24-browse-connect-pwd-residual`.
- **`8-auth-test-spec` — frozen.**
  `docs/test-specs/phase-8/README.md`, `auth-wire.md`, and `oauth-flows.md`
  name the required unit, ABI, and SDK-conformance cases.
- **`8-auth-wire-static` — landed.** The additive wire shape
  (`ConnectRequest.auth = 3`, `Request.auth_config = 35`,
  `Response.auth_config = 14`, and the two hello capability bits) in
  `proto/auth.proto` and `proto/driver.proto`; family inference,
  anonymous/Basic/UID-only/bearer/API-key material, the auth-config exchange
  and provider handling, and diagnostic redaction in `sdk/src/odbc/auth.rs`.
  The mock gains the `auth-*` modes, and the three samples advertise both bits
  and accept anonymous/Basic.
- **`8-oauth-engine` — landed.** The original key surface and presets
  (superseded for provider configuration by `8-oauth-sidecar-config`), OIDC
  discovery, PKCE (S256 only), client-credentials and authorization-code token
  requests,
  the process-global token cache with the 60-second reuse margin, single-flight,
  and refresh, and the WinHTTP transport with the `ScriptedTransport` test seam
  in `sdk/src/oauth/`.
- **`8-oauth-interactive` — landed.** The system-browser launch, the one-shot
  loopback callback with `state` validation, the consent timeout, and the
  completion-mode/`NOPROMPT` policy in `sdk/src/oauth/interactive.rs` and
  `sdk/src/oauth/browser.rs`.
- **`8-oauth-host` — landed.** Acquisition and auth-config handling wired into
  `SQLConnect` and `SQLDriverConnect`, with the decision-8 SQLSTATE mapping,
  in `sdk/src/odbc/ffi/connection.rs`.
- **`8-auth-docs-status` — landed.** The earlier Phase 8 docs pass updated
  `BUILD.md`, `DEVELOPMENT.md`, the three sample READMEs, the roadmap ledger,
  and `docs/tracking/items/`.
- **`8-auth-docs-reconcile` — landed.** Reconciles this status, ADR 0008's
  system-trust status, `BUILD.md`, `DEVELOPMENT.md`, the three sample READMEs,
  the roadmap Phase 8 ledger, `docs/developer/conformance-matrix.md`, and
  `docs/tracking/items/` with the landed follow-ups.
- **`8-oauth-device-code-contract` — frozen; implemented.** Decisions 5-10 and
  `docs/test-specs/phase-8/oauth-device-code.md` freeze the RFC 8628 key,
  endpoint, polling, presenter, cache, and SQLSTATE contract. The lane-1 task
  `8-oauth-device-code` landed the implementation.
- **`8-oauth-ca-proxy-contract` — superseded (CA half).** Its frozen
  `OAuth2CaFile`/`OAuth2CaCert` replace-the-store trust contract is replaced by
  `8-oauth-system-trust-contract`; its proxy grammar and `IM001`/`08001`
  mapping carry forward. The lane-1 task `8-oauth-ca-proxy` was closed in
  favor of `8-oauth-proxy`; it does not
  implement the CA half.
- **`8-oauth-system-trust-contract` — frozen; implemented.** Decisions 5, 6,
  8, and 10 and
  `docs/test-specs/phase-8/oauth-flows.md` freeze the OAuth2 HTTP surface:
  Windows system trust only, no `OAuth2CaFile`/`OAuth2CaCert` (a supplied key
  is `IM001` naming the system store), `OAuth2Proxy` as
  system/none/explicit-`http`, `https://` proxy deferred and `IM001`, no proxy
  credentials, no skip-verify or plaintext, and the `IM001`/`08001` mapping.
  This supersedes the CA half of `8-oauth-ca-proxy`; that fixture was replaced,
  not amended, by `8-oauth-proxy-fixture`. The lane-1 proxy fixture and
  implementation landed the policy.
- **`8-auth-cancel-connect-contract` — frozen; implemented.** Decision 11 and
  `docs/test-specs/phase-8/cancel-connect.md` freeze
  `SQLCancelHandle(SQL_HANDLE_DBC, ...)` during a connect: the another-thread
  path, the `HY008` observable, the advisory race, the host-side consent
  window, `NOPROMPT`/`SQLConnect`, sidecar connection fate, and thread
  safety. The lane-1 task `8-auth-cancel-connect` landed the implementation.
- **`8-oauth-refresh-contract` — frozen; implemented.** Decision 6
  (**Mid-session refresh (reactive)**) and
  `docs/test-specs/phase-8/auth-refresh-wire.md` freeze the
  reactive rejected-token path: the `OperationResponse` `28000` signal,
  `Request.refresh_auth = 37`, `Response.refresh_auth = 15`, the
  `supports_auth_refresh` bit, non-interactive acquisition, the one-retry
  bound, the SQLSTATEs, and the cancel/deadline interaction. The lane-1 tasks
  `8-oauth-refresh-wire` and `8-oauth-refresh-samples` landed the
  implementation.
- **`8-oauth-protected-cache-adr` — frozen; implemented.** Decision 6
  (**Persistent cache (protected store)**) and
  `docs/test-specs/phase-8/oauth-token-cache.md`
  freeze the DPAPI per-user file store, the persisted fields, the partition-key
  validation, the 30-day and 64-entry eviction, `invalid_grant` deletion, the
  store-unavailable fallback, and the `FLEX_ODBC_OAUTH_CACHE_ROOT` test
  override. The lane-1 task `8-oauth-protected-cache` landed the
  implementation.
- **`8-auth-bare-value-surface` — frozen; implemented.** Decisions 1-3, 5, 8,
  and 9 and
  `docs/test-specs/phase-8/auth-wire.md` freeze the bare-value surface: the
  host carries `ApiKey` (value) with an optional `ApiKeyName`, `AccessToken`,
  and literal `OAuth2AccessToken`/`OAuth2RefreshToken`; the sidecar owns
  API-key placement. `ApiKeyAuth` keeps `name = 1` and `value = 2` and drops
  `location` and the `ApiKeyLocation` enum; `BearerAuth` is unchanged. The
  file/env and placement keys are removed, and a connection string that still
  sets one is `IM001` naming the replacement. The lane-1 task
  `8-auth-bare-value-impl` landed the implementation.
- **`8-oauth-custom-scheme-contract` / `8-oauth-custom-scheme` — superseded
  and removed.** Decision 12 and the custom-scheme contract in
  `docs/test-specs/phase-8/oauth-flows.md` were removed by the owner decision
  of 2026-12-17: desktop loopback is the only supported OAuth2 redirect, and a
  custom-scheme provider `redirect_uri` is `IM001` for the authorization-code
  flow (the sidecar-owned `OAuth2RedirectUri` key is `IM001`). The
  `8-remove-oauth-custom-scheme` task removes the implementation, the
  `flex-odbc-oauth-callback` helper, the named pipe, and the setup
  registration surface.
- **`8-oauth-sidecar-discovery-contract` — frozen; implemented.** Decisions 4,
  6, and 9 and
  `docs/test-specs/phase-8/auth-wire.md` and `oauth-flows.md` freeze
  sidecar-driven OAuth2 discovery: `OAuth2Provider.discovery_url` (field 7)
  and `device_authorization_endpoint` (field 8), the explicit
  `OAuth2DiscoveryUrl` key, the explicit-then-sidecar precedence, exact-URL
  fetching, issuer matching, the `IM001`/`HY000`/`08001` mapping, the discovery
  cache key, and echo redaction of `OAuth2AccessToken`, `OAuth2RefreshToken`,
  and `OAuth2ClientSecret`. No wire version bump. The lane-1 task
  `8-oauth-sidecar-discovery` landed the implementation. The explicit
  `OAuth2DiscoveryUrl` key and explicit-key precedence are superseded by
  `8-oauth-sidecar-config`: the sidecar provider `discovery_url` and the
  discovery cache/issuer rules carry forward, and the explicit key is rejected
  `IM001`.
- **`8-oauth-token-response-fields-contract` — frozen; implemented.** Decisions 4 and 6
  and `docs/test-specs/phase-8/auth-wire.md` and `oauth-flows.md` freeze the
  optional `OAuth2Provider.token_response_fields` map (field 9,
  `OAuth2TokenResponseFields`) with `access_token`, `token_type`,
  `expires_in`, `refresh_token`, and `scope` names, each defaulting to the
  RFC 6749 name, plus `expiry_mode` (`relative_seconds` default,
  `absolute_unix_seconds`). The map applies to every token response and never
  supplies a token, secret, refresh token, or scope value; a non-empty name is
  bounded and free of control characters; a missing `expires_in` keeps
  `expires_at = 0`; a missing `refresh_token` keeps the fresh/interactive
  fallback. No wire version bump; `PROTOCOL_VERSION` stays 1; the fields are
  gated by `supports_auth_config`. The follow-up lane-1 task
  `8-oauth-token-response-fields` landed it (`proto/auth.proto` field 9,
  `sdk/src/oauth/config.rs`, and `test-harness/tests/oauth_flows.rs`); no code
  is part of this contract task. The explicit-key precedence is superseded by
  `8-oauth-sidecar-config` (sidecar-only map plus the reserved cross-name
  rule).
- **`8-oauth-sidecar-config` — frozen; implemented.** Decisions 1, 2, 4-6, 8,
  10, and 12 and `docs/test-specs/phase-8/auth-wire.md`, `oauth-flows.md`, and
  `README.md`
  make the sidecar the admin-configured source of truth for OAuth2 provider and
  client configuration: additive `OAuth2Provider` fields 10-14 and
  `OAUTH2_FLOW_DEVICE_CODE`/`OAuth2ClientAuth`; rejection of the 13
  sidecar-owned connection-string/DSN provider keys as `IM001`; both
  capability bits and a present provider for OAuth2; fail-closed provider
  validation including the reserved cross-name `token_response_fields` check;
  the new `MOCK_SIDECAR_AUTH_OAUTH2_*` mock env vars; and the named host, ABI,
  and SDK-conformance tests. No wire version bump; `PROTOCOL_VERSION` stays 1.
  The lane-1 task `3fdd0ef6` landed the implementation, including the reserved
  cross-name check in `TokenResponseFields::validate`
  (`sdk/src/oauth/config.rs`).

Tests of record: unit tests in `sdk/src/odbc/auth.rs`, `sdk/src/oauth/**`, and
the DPAPI adapter in `sdk/src/platform.rs`;
ABI tests in `sdk/abi-tests/tests/auth_abi.rs` and `oauth_abi.rs`; SDK
conformance in `test-harness/tests/auth_wire.rs` and `oauth_flows.rs`; the
completion-mode connect cases in
`test-harness/tests/connection_driver_connect_prompt.rs`. The connect-cancel
tests are named in `docs/test-specs/phase-8/cancel-connect.md`. The mock OIDC
server is the in-process `ScriptedTransport` seam, not a real HTTPS listener
(see `docs/tracking/items/`).

Unchanged v1 limits (all recorded in `docs/tracking/items/`): vendor OAuth2
presets, save-password and DSN secret persistence, proactive mid-session token
refresh near expiry, Windows integrated
and certificate data-source authentication (contract proposed in ADR 0011),
encrypted client secrets and the
Windows Credential Manager (ADR 0013 keeps both out of v1), OAuth2 proxy
authentication, external PEM trust
roots (the Windows system store is the only source), an `https://` proxy, and
sidecar-owned authorization policy (landed for gRPC per ADR 0007 §4a) and
remote audit shipping. The device authorization grant,
cancel-during-connect, reactive mid-session refresh, the persistent protected
cache, the bare-value surface, sidecar-driven discovery, the
discovery-metadata TTL, and sidecar-supplied token-response field names are
implemented; custom-scheme redirects are removed (owner decision 2026-12-17);
the sidecar-authoritative provider configuration landed in `3fdd0ef6`. The
JWT bearer grant, token exchange, DPoP/token binding, and OAuth2 over mutual
TLS are explicitly not supported and won't be done (owner decision
2026-12-24).
