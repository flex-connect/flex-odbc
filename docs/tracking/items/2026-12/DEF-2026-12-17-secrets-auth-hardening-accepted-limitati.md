---
id: DEF-2026-12-17-secrets-auth-hardening-accepted-limitati
kind: def
state: resolved
status_text: resolved (2026-12-24, structured-auth-mandatory)
title: Secrets/auth hardening accepted limitations
date: 2026-12-17
track: cross-cutting
order: 64
rationale: resolved by `structured-auth-mandatory` (owner decision 2026-12-24): `wire_connection_string` drops all seven secret keys unconditionally and Basic requires `supports_auth_material`; the tonic bearer metadata is wiped via a zeroizing `Bytes` owner
evidence: `docs/deferred/archive/2026-12.md:1388-1415`, ADR 0009 decision 9
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: security intake G6-1..G6-7, G6-20, G6-22; task `10-secrets-auth`.
- Resolved (2026-12-24, OOB fix): the session-lifetime bearer
  `AsciiMetadataValue` is now backed by a `Bytes` whose `Zeroizing` owner wipes
  the header bytes when the last clone drops (`sdk/src/ipc/grpc.rs`,
  `token_metadata`); it stays marked `set_sensitive(true)`.
- Resolved (2026-12-24, structured-auth-mandatory): the legacy
  connection-string credential path is removed (owner decision 2026-12-24):
  `wire_connection_string` drops `PWD`, `ApiKey`, and `AccessToken`
  unconditionally at the `auth_config` and `connect` send sites, and Basic
  (`UID`/`PWD`) requires `supports_auth_material` (else `IM001` before
  `auth_config` or `connect`); a UID-only or anonymous connect carries no
  secret. `browse_connect` keeps `PWD`, `ApiKey`, and `AccessToken` in
  `in_connection_string` because `BrowseConnectRequest` has no auth material
  field; that residual is `DEF-2026-12-24-browse-connect-pwd-residual` (ADR
  0009 decision 9).
- Accepted at the time: `PWD`, `ApiKey`, and `AccessToken` crossed the wire
  when no structured auth was sent (the sidecar did not advertise
  `supports_auth_material`, the config bit was absent, or the string did not
  parse); the family then failed `IM001` before `connect` or the legacy path
  needed the keys (ADR 0009 decision 9). The keys were dropped whenever
  structured auth was present; the always-drop keys (`OAuth2ClientSecret`,
  `OAuth2RefreshToken`, `OAuth2AccessToken`, `CertificatePassword`) were
  removed in every case. The server principal stays the fixed listener string
  (ADR 0007 §4a). The custom-scheme helper, the deterministic OAuth named
  pipe, and the sidecar-filled endpoint rule were removed with
  `8-remove-oauth-custom-scheme` and `3fdd0ef6`.
