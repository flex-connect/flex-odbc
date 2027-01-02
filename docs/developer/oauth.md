# OAuth2 authentication

Host-side OAuth2: key ownership, discovery, flows, token handling, refresh, and
redaction. The sidecar owns provider and client configuration; the host owns
secrets, acquisition, and the token cache. Decisions:
[ADR 0009](../adr/0009-data-source-auth.md) (4–9, 11),
[ADR 0008](../adr/0008-grpc-auth.md), [ADR 0013](../adr/0013-protected-credential-storage.md).

## Ownership and keys

The sidecar returns `AuthConfigResponse.oauth2` (`OAuth2Provider`): endpoints,
issuer, discovery URL, client id, flow, client auth, scope, redirect URI,
timeouts, and token-response field map. Every provided value is validated
fail-closed as `IM001` (the `redirect_uri` only for the authorization-code
flow), even when a literal access token skips requests.

Sidecar-owned provider keys are `IM001` by presence (even empty, and even
alongside a valid host-side key):

- `OAuth2Preset`, `OAuth2Flow`, `OAuth2ClientId`, `OAuth2ClientAuth`
- `OAuth2DiscoveryUrl`, `OAuth2Issuer`, `OAuth2AuthorizationEndpoint`
- `OAuth2TokenEndpoint`, `OAuth2DeviceAuthorizationEndpoint`
- `OAuth2Scope`, `OAuth2RedirectUri`
- `OAuth2HttpTimeoutMs`, `OAuth2InteractiveTimeoutMs`

Host-side keys:

- `OAuth2ClientSecret` — required for client credentials, forbidden for device
  code.
- `OAuth2AccessToken` — literal token; skips discovery and acquisition.
- `OAuth2RefreshToken` — literal refresh token; never crosses the wire.
- `OAuth2Proxy` — `system` (default), `none`, or `http://host:port`.
- `UID` — user or token-cache partition.

Removed OAuth2 keys are `IM001`: `OAuth2AccessTokenFile`/`Env`,
`OAuth2RefreshTokenFile`/`Env`, `OAuth2CaFile`, `OAuth2CaCert`. TLS trust is
always the Windows system store.

## Discovery

Discovery runs only when the provider endpoints do not satisfy the selected
flow. `OAuth2Provider.discovery_url` (when non-empty) wins over
`OAuth2Provider.issuer`; the host fetches the URL exactly as supplied, or
`<issuer>/.well-known/openid-configuration` for an issuer, over HTTPS.

- Explicit provider endpoints override the document field by field. A supplied
  issuer must match the document's `issuer` after one trailing slash is
  normalized (mismatch `IM001`); with no supplied issuer, the document's issuer
  is adopted.
- Metadata is cached in memory for 300 seconds under the normalized supplied
  issuer, else the exact discovery URL; concurrent fetches share one request. A
  transport failure (`08001`) against a discovered token endpoint triggers one
  best-effort metadata re-fetch; the original error is returned and the token
  request is not retried.
- Missing required metadata or a non-https advertised endpoint is `HY000`; a
  non-https provider endpoint or `discovery_url` is `IM001`; a network or TLS
  failure is `08001`.

## Flows

`default_flow` selects the flow (`UNSPECIFIED` means authorization code);
`flows` restricts the allowed set. `client_auth` is `BASIC` (default) or
`POST` for a configured secret; a public client sends only `client_id`.

| Flow | Required (provider or discovery) |
|---|---|
| authorization code (default) | client id, authorization endpoint, token endpoint; `OAuth2ClientSecret` optional (public client + PKCE) |
| client credentials | client id, `OAuth2ClientSecret`, token endpoint |
| device code | client id, device authorization endpoint, token endpoint; no client secret |
| refresh-only | client id, token endpoint, `OAuth2RefreshToken` |

- Authorization code uses PKCE S256 only, a CSPRNG `state`, the system browser,
  and a loopback redirect (`http://127.0.0.1:<ephemeral>/callback` by default).
- Device code (RFC 8628) posts `client_id` and optional `scope`, presents
  `user_code` and `verification_uri`, and polls at the server interval
  (default 5 s; `slow_down` adds 5 s) until `expires_in` (`28000`) or
  `interactive_timeout_ms` (`HY008`).
- `default_scope` is sent as `scope` on the authorization URL,
  client-credentials request, and device authorization request; not on the code
  exchange or refresh grant.
- A literal `OAuth2AccessToken` short-circuits discovery and acquisition for
  every flow: sent as `Bearer` with unknown expiry and no cache entry; the
  device-code client-secret prohibition still applies.

## Token handling and refresh

The token response is RFC 6749 §5.1 JSON: `access_token` (required,
non-empty), `token_type` (required, `Bearer` case-insensitive), `expires_in`
(optional, non-negative integer or numeric string), `refresh_token` (optional,
non-empty; a rotated value replaces the cached one), and `scope` (optional).
The sidecar may rename keys through `token_response_fields` and set
`expiry_mode` (`relative_seconds` default or `absolute_unix_seconds`); the map
names keys only and never supplies a token, secret, refresh token, or scope
value. An OAuth error is classified by its `error` code (`invalid_grant` →
`28000` with a fresh-flow fallback; others → `28000`), never by echoing the
body.

The process-global in-memory cache partitions by issuer (or token endpoint),
client id, scope, flow, client-secret hash, and `UID`. A token with a known
expiry is reused while `expires_at - now > 60` seconds; unknown expiry is not
reused. Concurrent connects for one key share one acquisition.

An expired entry with a refresh token is refreshed with
`grant_type=refresh_token`; `invalid_grant` evicts it and falls back to a fresh
flow only when the connect permits interaction. Authorization-code and
device-code entries with a refresh token and known expiry also persist in a
per-user DPAPI store under `%LOCALAPPDATA%\flex-odbc\oauth2-token-cache\`
(30-day cap, 64 entries; ADR 0013); other entries and literal tokens stay in
memory only.

Mid-session refresh is reactive only: on a sidecar `28000` for an operation
when both peers advertised `supports_auth_refresh`, the host acquires a
non-interactive token, sends `refresh_auth`, and retries once. A second `28000`
is surfaced; a missed deadline during token acquisition is `HY008`; a transport
failure or missed deadline on the `refresh_auth` frame or the retry is `08S01`.

## Redaction and echo

- `wire_connection_string` drops every `OAuth2ClientSecret`,
  `OAuth2RefreshToken`, `OAuth2AccessToken`, `CertificatePassword`, `PWD`,
  `ApiKey`, and `AccessToken` segment before `auth_config`, `connect`, and
  `browse_connect`. A literal `OAuth2RefreshToken` never crosses the wire.
- The `SQLDriverConnect` `OutConnectionString` echo replaces every supplied
  `OAuth2AccessToken`, `OAuth2RefreshToken`, `OAuth2ClientSecret`, and
  `CertificatePassword` value with `***` (keys and separators unchanged). With
  `SAVEFILE` it instead omits each secret-valued keyword.
- Secrets live in `Secret<T>` (redacted `Debug`, zeroized on drop). Tokens,
  `code_verifier`, `state`, `device_code`, and client secrets never appear in
  diagnostics, logs, or trace output; the HTTP client never logs request or
  response bodies. ADR 0009 decision 9 permits logging only the endpoint host,
  status, and OAuth `error` code.

## References

- [sidecar-guide.md](./sidecar-guide.md) §5;
  [grpc-deployment.md](./grpc-deployment.md).
- Test specs: `docs/test-specs/phase-8/oauth-flows.md`, `auth-wire.md`,
  `auth-refresh-wire.md`.
