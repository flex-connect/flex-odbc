# OAuth2 engine, interactive flow, and connect integration (Phase 8)

Tasks: `8-oauth-engine`, `8-oauth-interactive`, `8-oauth-host`, and
`8-oauth-proxy` (fixture `8-oauth-proxy-fixture`). Contract:
`8-oauth-system-trust-contract`, which supersedes the CA half of
`8-oauth-ca-proxy-contract`, amended by `8-oauth-sidecar-discovery-contract`
and `8-oauth-token-response-fields-contract`.
Frozen contract for the coder; the architect owns this file.

Normative sources: ADR 0009 decisions 4-9 (frozen design), the Reference digest
and shared contract in `README.md`, RFC 6749 §2.3.1, RFC 7636, RFC 8252, and
OpenID Connect Discovery 1.0. There is no SQL Server capture. Static inference,
bare credential values, and the auth-config wire shape are `auth-wire.md`. The WinHTTP
proxy and TLS behavior used by the production transport is documented at
https://learn.microsoft.com/en-us/windows/win32/winhttp/winhttp-sessions-overview.

## Scope

- `8-oauth-engine`: the OAuth2 key surface and presets, discovery, PKCE, token
  requests, the token cache, refresh, and the `HttpTransport` seam.
- `8-oauth-interactive`: the system-browser launch, loopback callback, consent
  timeout, and NOPROMPT/completion-mode policy.
- `8-oauth-host`: wiring auth into `SQLConnect`/`SQLDriverConnect`, the
  auth-config merge, and the SQLSTATE mapping.
- `8-oauth-proxy`: `OAuth2Proxy` parsing, validation, the transport policy,
  the `IM001` rejection of supplied `OAuth2CaFile`/`OAuth2CaCert`, and the
  hermetic policy tests. The contract itself is the docs-only
  `8-oauth-system-trust-contract`; it supersedes the CA half of
  `8-oauth-ca-proxy-contract`.

## Frozen design

### 1. OAuth2 configuration surface (ADR 0009 §5)

OAuth2 is selected by any `OAuth2*` key. All keys are ASCII case-insensitive
connection-string/DSN attributes.

| Key | Required | Meaning |
|---|---|---|
| `OAuth2Preset` | no | `oidc`, `authorization_code`, or `client_credentials` |
| `OAuth2Flow` | no | `authorization_code` (the default unless a preset selects another flow) or `client_credentials` |
| `OAuth2ClientId` | conditional | public client identifier; required unless the sidecar auth-config supplies `default_client_id` |
| `OAuth2ClientSecret` | conditional | secret for a confidential client; required for client credentials |
| `OAuth2ClientAuth` | no | `basic` (default) or `post` |
| `OAuth2DiscoveryUrl` | conditional | exact OIDC discovery document URL (https); used instead of the issuer-derived URL |
| `OAuth2Issuer` | conditional | issuer for OIDC discovery when `OAuth2DiscoveryUrl` is absent |
| `OAuth2AuthorizationEndpoint` | conditional | authorization endpoint (https) |
| `OAuth2TokenEndpoint` | conditional | token endpoint (https) |
| `OAuth2Scope` | no | space-delimited scope string |
| `OAuth2RedirectUri` | no | loopback redirect (default `http://127.0.0.1:<ephemeral>/callback`) or a private-use custom-scheme redirect (ADR 0009 decision 12) |
| `OAuth2AccessToken` | no | literal pre-acquired access token (decision 2) |
| `OAuth2RefreshToken` | no | literal pre-acquired refresh token (decision 2) |
| `OAuth2HttpTimeoutMs` | no | HTTP deadline; default 30000 |
| `OAuth2InteractiveTimeoutMs` | no | consent wait; default 300000 |
| `OAuth2Proxy` | no | `system` (default), `none`, or `http://host:port` |

The OAuth2/OIDC provider HTTPS connection trusts the Windows system trust
store only. `OAuth2CaFile` and `OAuth2CaCert` are removed from the accepted
surface; a connection string that still supplies either is `IM001` naming the
system store (fail closed), never a silent fallback.

Presets supply only non-secret defaults:

| Preset | Flow | Requires |
|---|---|---|
| `oidc` | authorization code unless `OAuth2Flow` overrides | `OAuth2Issuer` or `OAuth2DiscoveryUrl` (discovery supplies the endpoints) |
| `authorization_code` | authorization code | authorization and token endpoints |
| `client_credentials` | client credentials | token endpoint, client id, client secret |

- `OAuth2Flow` overrides the preset's flow. `client_credentials` requires a
  token endpoint and a client secret. `authorization_code` requires an
  authorization endpoint, a token endpoint (or an issuer or discovery URL for
  discovery), and a client id; the client secret is optional for a public
  client using PKCE.
- `OAuth2ClientAuth` selects how a configured secret is presented at the token
  endpoint: HTTP Basic (default, RFC 6749 §2.3.1) or form
  `client_secret_post`. A public client sends only `client_id`.
- An unknown preset or flow, a missing required key, a non-https endpoint
  (including `OAuth2DiscoveryUrl`), a non-loopback redirect, or a timeout that
  is not a positive integer is `IM001`.
- `OAuth2DiscoveryUrl` is an explicit discovery point. When present it wins
  over `OAuth2Issuer`, and the host fetches exactly that URL instead of
  `<issuer>/.well-known/openid-configuration`. It is validated whenever
  present, even when the selected flow makes no request (a pre-acquired access
  token), so a non-https value is `IM001` rather than an ignored key. Any
  `OAuth2*` key still selects the OAuth2 family.
- A literal pre-acquired access token (`OAuth2AccessToken`) skips discovery
  and acquisition, so `OAuth2Issuer`, both endpoints, and `OAuth2ClientId` are
  not required; the OAuth2 family is satisfiable from the literal token alone.
  The token is sent as-is with unknown expiry.
- A literal pre-acquired refresh token (`OAuth2RefreshToken`) used for silent
  refresh still requires a token endpoint and a client id (plus a secret when
  the client is confidential).
- The removed `OAuth2AccessTokenFile`/`OAuth2AccessTokenEnv` and
  `OAuth2RefreshTokenFile`/`OAuth2RefreshTokenEnv` keys are `IM001` naming the
  literal key (`auth-wire.md` §2); they are not ignored.
- There is no connection-string key for the token-response JSON names in v1
  (no `OAuth2TokenResponse*` surface). The only override is the sidecar
  `OAuth2Provider.token_response_fields` map (`auth-wire.md` §4, ADR 0009
  decision 4), read only when the sidecar advertises `supports_auth_config`;
  the five names default to the RFC 6749 §5.1 names and the expiry mode
  defaults to relative seconds.
- There is no vendor preset catalog in v1.

**Custom-scheme redirect (ADR 0009 decision 12).** The loopback default is
unchanged; a custom scheme is opt-in through `OAuth2RedirectUri` alone, and
there is no `OAuth2RedirectScheme` key.

- The accepted form is the path-absolute private-use URI `scheme:/path`, for
  example `myapp:/callback`. The scheme is
  `ALPHA *( ALPHA / DIGIT / "+" / "-" / "." )`, at least two ASCII characters,
  case-insensitive, and normalized to lowercase; `http`, `https`, and `file`
  are rejected. The path begins with `/`, has one or more non-empty segments,
  is preserved exactly, and carries no authority, userinfo, port, query,
  fragment, or non-ASCII character. The authority form `myapp://callback` is
  `IM001`. The URI is at most 2048 bytes and the scheme at most 64 characters.
- A custom-scheme redirect applies only to the authorization-code flow.
  `client_credentials` and `device_code` ignore `OAuth2RedirectUri` as today.
  The URI is validated whenever the authorization-code flow is selected;
  `NOPROMPT` and `SQLConnect` still never prompt, so they validate it but never
  run the callback path.
- Registration is a per-user setup action: the setup UI writes
  `HKCU\Software\Classes\<scheme>` (default `URL:<scheme>`, `URL Protocol` =
  `""`, `shell\open\command` =
  `"<driver dir>\flex-odbc-oauth-callback.exe" --scheme <scheme> "%1"`), never
  `HKLM`/`HKCR`, and never elevates. A foreign key is never overwritten; setup
  reports a conflict and the DSN cannot use that scheme. The helper is a small
  workspace binary (`flex-odbc-oauth-callback.exe`) staged beside
  `flex_odbc.dll`; it is not a sidecar and speaks no host protocol.
- The configured URI is sent verbatim as `redirect_uri`; the scheme is
  lowercased only for registration and the callback-channel identity, so the
  authorization server's exact match sees the configured spelling.
- Connect prechecks the `shell\open\command` value before launching the
  browser; a missing or foreign registration is `IM001` with no browser
  launch. Connect never writes the registry. The precheck runs only when the
  interactive flow will actually launch the browser; under `NOPROMPT` or
  `SQLConnect` the connect fails `28000` as today.
- The callback is one-shot over a per-user named pipe
  (`\\.\pipe\flex-odbc-oauth-<id>`, `<id>` a stable digest of the normalized
  scheme) rather than a loopback listener. The helper forwards the browser's
  invocation and keeps the URI in memory only; it never writes, logs, or
  prints it. The host checks the pipe client is the registered helper image
  (`GetNamedPipeClientProcessId` plus the image path), accepts exactly one
  bounded message, validates the path and `state`, replies, closes and deletes
  the pipe. A second callback is refused. The pipe id is deterministic per
  scheme, so a second concurrent connect on the same scheme fails `HY000`;
  connects on different schemes are independent. A same-user process is inside
  the trust boundary; the DACL and the helper-image check, plus PKCE S256 and
  the one-shot `state` check, are the defenses.
- If another application owns or steals the scheme, the connect fails closed:
  a foreign registration is `IM001` before launch, and a stolen callback
  expires as `HY008`. Any callback that reaches the pipe is still subject to
  the `state` check and the one-shot rule: a wrong or missing `state` or
  `error=access_denied` is `28000`, and a callback with neither `code` nor
  `error` is `HY000`.
- Tests use a test-only `FLEX_ODBC_SCHEME_ROOT` override naming a
  `HKCU`-relative root for scheme registration (default
  `Software\Classes`); production never sets it.

**Enterprise HTTP keys (ADR 0009 §5-§6).**

- The provider chain is validated against the Windows system trust store.
  There is no external PEM trust-root key. A supplied `OAuth2CaFile` or
  `OAuth2CaCert` is `IM001` naming the system store as the only trust source;
  it is never ignored, so a user is not misled into believing pinning is
  active. Hostname, validity, key usage, and chain building are always
  enforced. There is no skip-verify, ignore-unknown-CA, plaintext, or other
  relax-validation option, and none may be added.
- `OAuth2Proxy` is `system` (default when absent or empty), `none`, or an
  explicit `http://host:port`. The scheme is case-insensitive, the port is
  required and `1..=65535`, and a DNS name, an IPv4 literal, or a bracketed
  IPv6 literal is accepted. Userinfo, a path (including a trailing `/`), a
  query, a fragment, or any other value is `IM001`. An explicit proxy applies
  to every OAuth2 request and has no bypass list; `system` uses the
  machine/user WinHTTP proxy settings, automatic detection including a PAC
  file or WPAD, and the system bypass list; `none` is direct.
- An `https://host:port` proxy is deferred and is `IM001`. The explicit proxy
  is reached in plaintext and tunnels only `https` endpoints. The endpoint
  stays `https` end to end inside the CONNECT tunnel; a proxy never terminates
  the endpoint TLS and never downgrades it to plaintext.
- Every endpoint, explicit or discovered, is an absolute `https` URL with a
  non-empty host; the scheme is case-insensitive and the port defaults to 443.
  A userinfo component or a fragment is `IM001`; a query component is
  preserved as part of the request target (an explicit host rule; RFC 6749
  §3.1 permits one on the authorization endpoint). A proxy never relaxes this:
  an `http` endpoint is `IM001` even with a proxy, and the endpoint is never
  plaintext.
- Proxy authentication is not part of v1; the host adds no credential key or
  source, sends no `Proxy-Authorization` on an explicit proxy, and never
  prompts. Under `system`, WinHTTP may reuse ambient system proxy
  authentication (WPAD, NTLM, and similar); that is system configuration, not
  a host credential. A proxy that still demands credentials the system cannot
  supply, an explicit 407, or a refused CONNECT tunnel is `08001`.
- The proxy is a transport (egress) setting only. It does not change the cache
  partition key or any request field. It is validated whenever present, even
  when the flow makes no HTTP request (a pre-acquired access token), so a bad
  value is `IM001`. Any `OAuth2*` key selects the OAuth2 family, so a proxy
  key alone still requires a satisfiable flow.

### 2. Discovery (ADR 0009 §6)

- When an endpoint is absent, the host discovers it. The discovery point is
  chosen in this order: an explicit `OAuth2DiscoveryUrl`; else an explicit
  `OAuth2Issuer`; else a sidecar `OAuth2Provider.discovery_url`; else a sidecar
  `issuer`. An explicit key always beats the sidecar. Sidecar fields are read
  only when the sidecar advertises `supports_auth_config`. The host fetches a
  discovery URL exactly as supplied over HTTPS; for an issuer it fetches
  `<issuer>/.well-known/openid-configuration`. No discovery runs when the
  explicit and sidecar endpoints already satisfy the selected flow.
- If an issuer is supplied (explicit or sidecar), the document's `issuer` must
  match it exactly after exactly one trailing slash is normalized; a mismatch
  is `IM001`. If no issuer is supplied, the document's `issuer` becomes the
  effective issuer and no match is performed.
- `authorization_endpoint`, `token_endpoint`, and
  `device_authorization_endpoint` must be https when present, and the selected
  flow's required endpoints must be present. Missing required metadata or a
  non-https advertised endpoint is `HY000`; a non-https `OAuth2DiscoveryUrl` or
  sidecar `discovery_url` is `IM001`; a network or TLS failure is `08001`.
- Metadata is cached under a discovery cache key: the normalized supplied
  issuer when one is configured (explicit or sidecar), else the exact discovery
  URL. The document's issuer does not key the entry, so a fetch that adopts it
  does not move the entry. The fixed five-minute TTL, expiry re-fetch,
  token-transport-failure re-fetch, single-flight, and discard-on-expiry rules
  below apply unchanged, keyed by this cache key. There is no TTL configuration
  key.
- An entry is fresh while `now - fetched_at < 300 seconds`, where `fetched_at`
  is the monotonic time the fetch completed; a fresh entry is served without a
  request. At `now - fetched_at >= 300 seconds` the entry is stale, and the
  next acquisition re-fetches; a successful fetch resets `fetched_at`.
- An expiry-triggered re-fetch that fails surfaces the ordinary discovery
  mapping — malformed JSON or a missing/non-https required endpoint `HY000`,
  issuer mismatch `IM001`, network or TLS failure `08001` — and discards the
  stale entry, so the next acquisition fetches again rather than serving
  metadata past its TTL.
- Discovery is single-flight per discovery cache key: concurrent cold, expiry,
  and token-failure re-fetches share one HTTP request.
- A token request (code exchange, client-credentials, refresh, or device-code
  poll) against a discovered endpoint that fails with `08001` triggers one
  best-effort metadata re-fetch. The current call still surfaces its original
  `08001` and does not retry the token request; a failed re-fetch keeps the
  previous metadata and does not replace the reported error. A non-transport
  token failure (an OAuth `error`, `HY000`, or an HTTP status from the
  endpoint), and an explicitly configured endpoint, do not trigger a re-fetch.
- The request uses the enterprise HTTP policy from §1: the Windows system
  trust store and the selected proxy. A TLS failure under the system store, or
  a proxy/network failure, is `08001`.

### 3. Token requests and PKCE (ADR 0009 §6)

- Client credentials: `POST` to the token endpoint with
  `grant_type=client_credentials` and `scope` when set, plus the client
  authentication selected by `OAuth2ClientAuth`.
- Authorization code: generate a `code_verifier` of 43-128 characters from a
  CSPRNG and `code_challenge = base64url(SHA-256(verifier))` (S256 only;
  `plain` is rejected). Generate a CSPRNG `state`. Open the system browser at
  the authorization endpoint with `response_type=code`, `client_id`,
  `redirect_uri`, `scope`, `state`, `code_challenge`, and
  `code_challenge_method=S256`. Receive exactly one callback on the loopback
  listener, validate `state`, then exchange the `code` with
  `grant_type=authorization_code`, `code`, `redirect_uri`, `client_id`,
  `code_verifier`, and the client secret when configured.
- The token response is read through the effective field map (`auth-wire.md`
  §4, ADR 0009 decision 4): the RFC 6749 §5.1 names (`access_token`,
  `token_type`, `expires_in`, `refresh_token`, `scope`) unless the sidecar
  supplies `OAuth2Provider.token_response_fields`. The map applies to every
  token response the host parses: the authorization-code exchange, client
  credentials, the refresh grant, and the device-code poll. It must carry the
  effective access-token and token-type keys, and the type must be `Bearer`
  (case-insensitive); a missing or different value is `HY000` (malformed
  response). The effective `expires_in` and `refresh_token` keys are optional:
  a missing or null `expires_in` keeps `expires_at = 0` (unknown expiry, not
  reused as fresh); a missing `refresh_token` keeps today's fresh/interactive
  fallback (client credentials re-acquire, authorization code re-runs the
  interactive flow, a literal `OAuth2RefreshToken` is used as before); a
  missing `scope` records no scope. `expiry_mode = RELATIVE_SECONDS` (the
  default, including `UNSPECIFIED`) computes `expires_at = receipt time +
  expires_in`; `ABSOLUTE_UNIX_SECONDS` uses the value directly as `expires_at`,
  so a past value is already expired and is not reused. The value is a
  non-negative integer or a string that parses as one; a negative, fractional,
  non-numeric, or unparseable value is `HY000`. An invalid field name or an
  unknown expiry mode is `IM001` before any token request, validated whenever
  the sidecar provider is consumed, even with a literal access token
  (fail-closed, like `discovery_url`). The 60-second reuse margin, cache
  partition, and persisted `expires_at` rules are unchanged, and
  `OAuth2Auth.expires_at_unix_seconds` carries the computed value (0 for
  unknown). An OAuth `error` response is classified by its `error` code, never
  by echoing the raw body.
- RFC 7636 §4.1 defines the verifier alphabet as the unreserved characters
  `[A-Za-z0-9-._~]`.
- Every token request uses the enterprise HTTP policy from §1; a TLS, proxy,
  or network failure is `08001`. The policy is not part of the cache partition
  key.

### 4. Cache, refresh, and single-flight (ADR 0009 §6)

- The cache's first tier is in-memory and process-global. The protected
  persistent second tier is ADR 0009 decision 6 and `oauth-token-cache.md`;
  this flow's cache rules are unchanged by it.
- An entry is partitioned by a SHA-256 key over the client identity and grant:
  issuer (or token endpoint), client id, scope, flow, a hash of the client
  secret, and the application `UID` when supplied.
- Entries hold the access token, expiry, refresh token, and scope; they are
  zeroized on eviction, expiry, or process exit.
- A token with a known expiry is reused while `expires_at - now > 60 seconds`;
  a token with unknown expiry is not reused.
- Concurrent connects with the same partition key share one acquisition
  (single-flight).
- An expired entry with a refresh token is refreshed with
  `grant_type=refresh_token`; a rotated refresh token replaces the cached one.
- An `invalid_grant` response evicts the entry and falls back to a fresh flow,
  interactive only when the connect call allows it (decision 7). Without a
  refresh token or a permitted interactive flow, the connect fails `28000`.
- There is no mid-session refresh or token push in v1. A token rejected after
  connect is `28000` on that call; a new connection refreshes.

### 5. Interactive flow and NOPROMPT (ADR 0009 §7)

- Only the authorization-code flow is interactive.
- `SQL_DRIVER_NOPROMPT` and `SQLConnect` never open a browser. A cached,
  unexpired access token, a silent refresh, the client-credentials flow, and a
  pre-acquired token are allowed; otherwise the connect fails
  `SQL_ERROR`/`28000` with a diagnostic saying interactive consent is required.
- `SQL_DRIVER_PROMPT`, `SQL_DRIVER_COMPLETE`, and
  `SQL_DRIVER_COMPLETE_REQUIRED` may open the system browser. The completion
  mode is the consent policy; there is no separate interactive key.
- The loopback listener binds `127.0.0.1` on an ephemeral port unless
  `OAuth2RedirectUri` fixes the port, serves exactly one request, validates
  `state`, returns a minimal HTML page, and closes. This is the default and is
  unchanged.
- A loopback redirect URI must be `http` on a loopback host (`127.0.0.1`,
  `[::1]`, or `localhost`), have no query or fragment, and default its path to
  `/callback`; a non-loopback or `https` redirect is `IM001`.
- A custom-scheme redirect (`scheme:/path`) uses the one-shot named-pipe
  callback described in §1 instead of the loopback listener. The host
  prechecks the per-user registration before launching the browser; the helper
  forwards exactly one callback; the host validates the path and `state` and
  serves it once. A second callback is refused. A foreign registration is
  `IM001` before launch; a stolen callback expires as `HY008`; a wrong or
  missing `state` or `error=access_denied` is `28000`; a callback with neither
  `code` nor `error` is `HY000`.
- The consent wait is bounded by `OAuth2InteractiveTimeoutMs`. A timeout or a
  local cancellation is `SQL_ERROR`/`HY008`; a failure to launch the browser or
  create the custom-scheme callback channel is `SQL_ERROR`/`HY000`. A helper
  that cannot forward is not directly observable and surfaces as the consent
  timeout (`HY008`).
- The browser launch is a `BrowserLauncher` seam so tests drive the callback
  without a real browser; for the custom-scheme path the test seam invokes the
  callback helper (or writes to the named pipe) with a synthetic URI.

### 6. Connect integration and auth-config merge (ADR 0009 §4, §7)

The connect entrypoints (`SQLConnect` and `SQLDriverConnect`, ANSI and wide)
run, in order:

1. Build the completed connection string (existing behavior) and infer the
   family (`auth-wire.md`).
2. If both capability bits are advertised, send `auth_config` and merge the
   reply. An empty `methods` list means no configuration.
3. If OAuth2 is selected, validate its keys, then acquire a token:
   literal pre-acquired token, cache reuse, silent refresh, client
   credentials, or the interactive authorization-code flow as the completion
   mode permits.
4. Build one `AuthMaterial` and send `connect` with it only when
   `supports_auth_material` is advertised.
5. Map every failure through §8; a `success = false` auth-config reply posts its
   own state and sends no `connect`.

Merge rules: explicit connection-string/DSN values win; the sidecar fills only
absent client id, scope, endpoints, `discovery_url`, and
`device_authorization_endpoint`; a sidecar `discovery_url` fills an absent
discovery point and wins over a sidecar `issuer`; no discovery runs when the
explicit or sidecar endpoints already satisfy the selected flow; a client
secret, refresh token, or access token is never taken from the sidecar; if the
application supplied no family key and the sidecar sets `required = OAUTH2`,
the host selects OAuth2 and uses the sidecar's `OAuth2Provider` metadata; an
explicit family the sidecar does not list is rejected `28000` without switching
families.

### 7. SQLSTATE mapping (ADR 0009 §8)

| Condition | SQLSTATE |
|---|---|
| Host auth configuration defect: unknown preset/flow, missing required key, a removed credential key naming the replacement, a supplied `OAuth2CaFile`/`OAuth2CaCert` (naming the system store), non-https endpoint (including a non-https `OAuth2DiscoveryUrl` or sidecar `discovery_url`), non-loopback redirect, an invalid custom-scheme redirect URI, a custom scheme not registered for the current user or registered to another application, issuer mismatch, invalid timeout, invalid `OAuth2Proxy`, an `https://` proxy, an invalid `token_response_fields` name (over-length, control character, duplicate, or reserved `error`), or an unknown expiry mode | `IM001` |
| Inferred OAuth2 family with no `supports_auth_material` | `IM001` |
| Sidecar rejects the OAuth2 material at connect | `28000` |
| `AuthConfigResponse.success = false` | the reply's `sql_state` |
| Malformed `AuthConfigResponse` or `AuthMaterial` | `HY000` |
| Auth-config exchange transport failure | `08001` |
| OAuth2 `access_denied`, state/PKCE mismatch, `invalid_grant` with no permitted fallback | `28000` |
| OAuth2 token/discovery endpoint network or TLS failure, including a certificate that does not chain to the system store, a proxy DNS/TCP failure, and a proxy 407 or refused CONNECT | `08001` |
| Malformed OAuth2 HTTP or JSON response, a missing/non-https required endpoint in the fetched discovery document, or a missing/non-Bearer token type | `HY000` |
| Malformed authorization-code callback request (neither `code` nor `error`, an empty message, or an oversized message), or a custom-scheme callback channel that cannot be created | `HY000` |
| Interactive consent timeout or local cancellation, including a custom-scheme callback consumed by another application or a helper that cannot forward | `HY008` |
| Browser launch failure | `HY000` |
| Token rejected by the data source after connect | `28000` on that call |

## Mock OIDC server contract

The default gate's mock OIDC server is the in-process `ScriptedTransport` in
`sdk/src/oauth/http.rs` (unit and SDK-conformance tests share it):

- It binds no port, opens no socket, and installs no trust root; it returns
  fixed discovery and token responses and records only non-secret request
  fields. No external network.
- It answers a supplied discovery URL (fetched verbatim) or
  `/.well-known/openid-configuration` and the token endpoint, and records the
  request URL, the `grant_type`, `client_id`, `scope`, `state`, the presence of
  `code_verifier`, and the request's `HttpPolicy`. It never records token
  values or trust material.
- Deterministic: fixed JSON fixtures, no clock or socket, bounded waits, no
  redirect to an external host.
- A real HTTPS listener with a provisioned test CA is the GH-runner-only tier
  described under Test seams; it is not part of the default gate.

| Mode | Behavior |
|---|---|
| `success` | Discovery matches; token reply has `access_token`, `token_type=Bearer`, optional `expires_in` and `refresh_token`. |
| `issuer-mismatch` | Discovery `issuer` differs from the configured issuer. |
| `missing-token-endpoint` | Discovery omits `token_endpoint`. |
| `non-https-endpoint` | Discovery advertises an `http` endpoint. |
| `malformed-discovery` | Discovery body is invalid JSON or lacks required fields. |
| `discovery-http-error` | Discovery returns a non-success status. |
| `untrusted-certificate` | A scripted transport error equivalent to a TLS handshake failing because the system store does not trust the server certificate. |
| `invalid_grant` | Token reply is `{"error":"invalid_grant"}`. |
| `access_denied` | Token reply is `{"error":"access_denied"}`. |
| `non-bearer-type` | Token reply has `token_type` other than `Bearer`. |
| `malformed-token` | Token body is invalid JSON or lacks `access_token`. |
| `timeout` | Token request is delayed beyond `OAuth2HttpTimeoutMs`. |
| `rotated-refresh` | The first refresh returns a new `refresh_token`; later refreshes accept only the new one. |
| `renamed-fields` (`TokenMode::RenamedFields`) | The token reply uses the JSON keys named by the configured `token_response_fields` map instead of the RFC 6749 names. |

## Test seams

- `HttpTransport`: `get_json(url, policy, timeout)` and
  `post_form(request, policy, timeout)` returning status, headers, and body.
  `policy` is `HttpPolicy { tls: TlsPolicy, proxy: ProxyPolicy }`:
  `TlsPolicy` is `System` (the only variant; there is no custom-root,
  insecure, or plaintext variant), and `ProxyPolicy` is `System`, `None`, or
  `Explicit { host: String, port: u16 }` (explicit is plaintext HTTP only).
  Production applies the policy to WinHTTP; tests inject a scripted transport
  or use the mock OIDC server.
- `ScriptedTransport` records each request's policy. `RecordedHttpRequest`
  gains `policy: RecordedHttpPolicy`, where TLS is recorded as `System` and
  the proxy records `System`, `None`, or the explicit host/port. Policy
  `Debug` prints the same summary and never contains trust material. Tests
  assert the selected policy on discovery and token requests; the ABI tier
  cannot install the seam, so policy cases are SDK conformance only.
- `BrowserLauncher`: `launch(url)`. Production opens the system browser. The
  test launcher records the URL, extracts `state`/`code_challenge`/
  `redirect_uri`, and drives exactly one loopback callback; a failing launcher
  returns an error. No real browser is opened.
- These are test-only constructor parameters. The ABI tier cannot install
  `HttpTransport` or `BrowserLauncher`, so any case needing either seam
  (interactive or scripted HTTP) is SDK conformance only.
- Time is a parameter to the cache/refresh API (a `now` argument or test
  clock); no test sleeps for expiry.

**Real TLS and real proxy tier (GH-runner only).** The default gate stays
hermetic and uses `ScriptedTransport`; it never installs a trust root and never
opens a real TLS connection. A real transport test runs only on a GH runner
that provisions a test CA (per `docs/deferred.md`): the runner generates the
CA, installs it in the machine Root store for the duration of the test, serves
discovery and token endpoints from a real HTTPS listener, and runs a local
CONNECT proxy. The cases assert the listener validates through the system
store, and a supplied `OAuth2CaFile`/`OAuth2CaCert` is `IM001` before any
request. The proxy cases assert the explicit proxy is used, no
`Proxy-Authorization` is sent, and a 407 or refused CONNECT is `08001`.

## Required tests

All waits are bounded (2 s). Tests that mutate `FLEX_ODBC_CONFIG`,
`MOCK_SIDECAR_*`, or the process-global cache run with `--test-threads=1`.

### Unit (`sdk/src/oauth/**`)

Configuration (`sdk/src/oauth/config.rs`):

| Test | Contract |
|---|---|
| `preset_oidc_requires_an_issuer` | `OAuth2Preset=oidc` without `OAuth2Issuer` is `IM001`. |
| `preset_authorization_code_requires_endpoints_and_client_id` | Missing authorization endpoint, token endpoint (or issuer), or client id is `IM001`. |
| `preset_client_credentials_requires_token_endpoint_client_id_and_secret` | Each missing item is `IM001`. |
| `oauth2_flow_overrides_the_preset_flow` | `OAuth2Flow` changes the preset's flow. |
| `unknown_preset_or_flow_is_im001` | An unknown value is a configuration defect. |
| `endpoints_must_be_https` | An `http` endpoint is `IM001`. |
| `endpoint_userinfo_or_fragment_is_im001` | A userinfo or fragment component is a host configuration defect; a query component is preserved. |
| `redirect_must_be_http_loopback_without_query_or_fragment` | `https`, a non-loopback host, a query, or a fragment is `IM001`; `127.0.0.1`, `[::1]`, and `localhost` are accepted. |
| `redirect_defaults_to_ephemeral_loopback_callback` | Absent `OAuth2RedirectUri` is `http://127.0.0.1:<ephemeral>/callback`. |
| `timeouts_must_be_positive_integers` | Zero, negative, or non-numeric is `IM001`; defaults are 30000 and 300000. |
| `client_auth_defaults_to_basic_and_accepts_post` | Absent is Basic; `post` is accepted; any other value is `IM001`. |
| `pre_acquired_access_token_requires_no_issuer_endpoints_or_client_id` | The OAuth2 family is satisfiable from the literal token alone; no discovery or token request is made. |
| `pre_acquired_refresh_token_requires_a_token_endpoint_and_client_id` | A silent refresh is allowed with them; a missing token endpoint or client id is `IM001`; a confidential client also needs a secret. |
| `supplied_ca_keys_are_im001_naming_the_system_store` | `OAuth2CaFile` or `OAuth2CaCert`, alone or together, is `IM001` before any request; neither is ignored. |
| `system_trust_is_the_only_tls_policy` | The parsed policy is `TlsPolicy::System`; no configuration selects a custom root, skip-verify, or plaintext mode. |
| `proxy_defaults_to_system_and_accepts_none_and_explicit_http` | Absent/empty and `system` are System; `none` is direct; `http://host:port` is explicit (scheme case-insensitive). |
| `https_proxy_is_im001` | `https://host:port` is a host configuration defect. |
| `proxy_requires_a_valid_port_and_rejects_userinfo_path_query_fragment` | A missing/zero/out-of-range port, userinfo, path (including `/`), query, or fragment is `IM001`. |
| `unknown_proxy_value_is_im001` | Any other value is a host configuration defect. |
| `proxy_is_validated_without_an_http_request` | With a pre-acquired access token, a bad proxy value is still `IM001`. |
| `proxy_does_not_change_the_cache_partition_key` | The key is identical with and without the proxy. |
| `custom_scheme_redirect_accepts_path_absolute_private_scheme` | `myapp:/callback`, `com.example.app:/oauth2redirect`, and `my-app+1:/cb` are accepted; the scheme is normalized to lowercase and the path is preserved exactly. |
| `custom_scheme_redirect_rejects_authority_reserved_and_malformed_forms` | `myapp://callback`, a query or fragment, `http:/cb`, `https:/cb`, `file:/cb`, a one-character scheme, non-ASCII, and an over-length URI are `IM001`. |
| `custom_scheme_redirect_requires_a_matching_per_user_registration` | A missing `HKCU\Software\Classes\<scheme>` key, a foreign `shell\open\command`, or an unreadable key is `IM001` before any browser launch; the driver's helper command is accepted. |
| `loopback_default_and_grammar_are_unchanged_with_custom_schemes` | Absent is the ephemeral loopback; loopback URIs still validate; `https` and non-loopback hosts remain `IM001`. |
| `custom_scheme_is_ignored_for_client_credentials_and_device_code` | Those flows make no redirect request and do not reject a custom-scheme `OAuth2RedirectUri`. |

Discovery (`sdk/src/oauth/discovery.rs`):

| Test | Contract |
|---|---|
| `discovery_fetches_the_well_known_document` | The request targets `<issuer>/.well-known/openid-configuration`. |
| `discovery_issuer_must_match_exactly_with_trailing_slash_normalized` | A mismatch is `IM001`; a trailing slash is ignored. |
| `discovery_requires_https_present_endpoints` | A missing or non-https endpoint is `HY000`. |
| `malformed_discovery_metadata_is_hy000` | Invalid JSON or a missing required field is `HY000`. |
| `discovery_network_or_tls_failure_is_08001` | A transport or TLS error is `08001`. |
| `discovery_metadata_is_cached_per_issuer_for_the_ttl` | A second acquisition for the same normalized issuer within 300 s issues no request; a different issuer fetches. |
| `discovery_metadata_is_refetched_at_the_ttl_boundary` | At exactly 300 s the entry is stale and one re-fetch occurs; a success resets the clock, so 299 s after it reuses. |
| `expired_discovery_refetch_failure_surfaces_the_discovery_mapping` | Malformed → `HY000`, issuer mismatch → `IM001`, unreachable → `08001`; the stale entry is not served and the next acquisition fetches again. |
| `discovery_refetch_is_single_flight_per_issuer` | Two concurrent acquisitions at expiry issue one GET and observe one result. |
| `token_transport_failure_refetches_discovery_once_without_retrying_the_token_request` | A token `08001` issues one discovery GET and the call still returns `08001`; the token POST count stays one; a successful re-fetch resets the TTL. |
| `token_transport_failure_with_a_failed_refetch_keeps_the_previous_metadata` | A failed re-fetch leaves the cached endpoints and `fetched_at` unchanged and still reports the original `08001`. |
| `non_transport_token_failure_does_not_refetch_discovery` | An OAuth `error` or a malformed token response issues no discovery GET. |
| `explicit_token_endpoint_does_not_refetch_discovery` | With a configured token endpoint, a transport failure issues no discovery GET. |
| `discovery_url_fetches_the_exact_supplied_url` | An explicit `OAuth2DiscoveryUrl` is fetched verbatim, not `<issuer>/.well-known/openid-configuration`. |
| `explicit_discovery_point_wins_over_sidecar_provider` | An explicit `OAuth2DiscoveryUrl`/`OAuth2Issuer` beats a sidecar `discovery_url`/`issuer`. |
| `sidecar_discovery_url_fills_an_absent_discovery_point_and_wins_over_sidecar_issuer` | With no explicit point, the sidecar `discovery_url` is fetched and the sidecar `issuer` is ignored. |
| `no_discovery_when_explicit_or_sidecar_endpoints_are_complete` | Complete explicit or sidecar endpoints satisfy the flow and issue no discovery request. |
| `non_https_discovery_url_is_im001` | A non-https `OAuth2DiscoveryUrl` or sidecar `discovery_url` is `IM001` before any request. |
| `discovery_url_issuer_must_match_when_supplied` | With an explicit or sidecar issuer, a document `issuer` mismatch is `IM001`; one trailing slash is normalized. |
| `discovery_url_without_an_issuer_adopts_the_document_issuer` | With no supplied issuer, the document's `issuer` becomes the effective issuer and no match is performed. |
| `discovery_cache_key_is_the_normalized_issuer_or_the_discovery_url` | A configured issuer keys by its normalized form; otherwise the exact discovery URL keys the entry; the document issuer does not key it. |
| `sidecar_default_scope_is_the_full_space_delimited_string` | `OAuth2Provider.default_scope` is used as one space-delimited scope string; no repeated-scopes field exists. |

Token requests and PKCE (`sdk/src/oauth/token.rs`, `sdk/src/oauth/pkce.rs`):

| Test | Contract |
|---|---|
| `client_credentials_posts_grant_type_scope_and_client_auth` | The form has `grant_type=client_credentials`, the scope, and Basic or `client_secret_post` per `OAuth2ClientAuth`. |
| `authorization_code_generates_a_43_to_128_char_pkce_verifier_and_s256_challenge` | The verifier length and alphabet follow RFC 7636; the challenge is base64url(SHA-256(verifier)). |
| `authorization_code_rejects_plain_pkce` | Only S256 is emitted; no plain challenge is ever produced (no input selects plain). |
| `authorization_code_generates_and_validates_state` | A CSPRNG state is sent and a mismatch is rejected. |
| `authorization_code_exchanges_code_with_verifier_and_configured_secret` | The exchange form carries `grant_type=authorization_code`, `code`, `redirect_uri`, `client_id`, `code_verifier`, and the secret when configured. |
| `token_response_requires_access_token_and_bearer_type` | A missing access token or non-Bearer type is `HY000`. |
| `token_error_is_classified_by_error_code_never_the_body` | `invalid_grant` and `access_denied` map from the code; the raw body is not echoed. |

Token-response field map (`sdk/src/oauth/token.rs`, `sdk/src/oauth/config.rs`):

| Test | Contract |
|---|---|
| `token_response_uses_the_standard_field_names_by_default` | With no sidecar map, an empty map, or empty names, the RFC 6749 §5.1 names are read and the expiry mode is relative seconds. |
| `token_response_renamed_fields_are_parsed_for_every_grant` | A map renaming all five keys is honored by the authorization-code, client-credentials, refresh, and device-code poll parsers; the standard names are then ignored. |
| `absolute_expiry_mode_uses_the_value_as_expires_at` | `ABSOLUTE_UNIX_SECONDS` sets `expires_at` to the value itself; a past value is already expired and is not reused. |
| `missing_expires_in_keeps_unknown_expiry` | A missing or null effective `expires_in` leaves `expires_at = 0` and the token is not reused. |
| `missing_refresh_token_keeps_the_fresh_or_interactive_fallback` | Client credentials re-acquire; authorization code re-runs the interactive flow; a literal `OAuth2RefreshToken` is used. |
| `invalid_token_response_field_name_is_im001` | A non-empty name over 128 UTF-8 bytes or containing a C0 control character or DEL is `IM001` before any token request. |
| `reserved_or_duplicate_token_response_field_name_is_im001` | An effective name equal to `error`, or two equal effective names, is `IM001`. |
| `unknown_token_response_expiry_mode_is_im001` | An expiry-mode value outside the enum is `IM001` before any token request. |
| `token_response_field_map_is_validated_without_a_token_request` | With a literal `OAuth2AccessToken` (no response parsed), an invalid name or unknown expiry mode is still `IM001` (fail-closed). |

Cache and refresh (`sdk/src/oauth/cache.rs`):

| Test | Contract |
|---|---|
| `cache_key_partitions_by_issuer_client_scope_flow_secret_hash_and_uid` | Different client identities or scopes do not share an entry. |
| `known_expiry_is_reused_while_more_than_60_seconds_remain` | 61 s reuses; 59 s does not. |
| `unknown_expiry_is_not_reused` | A response without `expires_in` is not served from the cache. |
| `concurrent_connects_with_one_key_share_one_acquisition` | Two callers trigger one token request. |
| `expired_entry_refreshes_with_the_refresh_grant` | The refresh form carries `grant_type=refresh_token`. |
| `rotated_refresh_token_replaces_the_cached_one` | The new refresh token is used on the next refresh. |
| `invalid_grant_evicts_and_falls_back_to_a_fresh_flow` | The entry is evicted and a fresh acquisition runs. |
| `invalid_grant_without_a_permitted_flow_is_28000` | With no refresh token and NOPROMPT, the connect fails `28000`. |
| `cache_entries_and_code_verifier_zeroize_on_drop` | Dropped entries and verifiers are zeroized. |

Interactive (`sdk/src/oauth/interactive.rs`):

| Test | Contract |
|---|---|
| `loopback_listener_binds_127_0_0_1_on_an_ephemeral_port_and_serves_one_request` | One callback is accepted, then the listener closes. |
| `fixed_redirect_port_is_honored` | An `OAuth2RedirectUri` port is used instead of an ephemeral one. |
| `callback_state_mismatch_is_28000` | A wrong `state` is rejected. |
| `interactive_timeout_is_hy008` | No callback before `OAuth2InteractiveTimeoutMs` is `HY008`. |
| `browser_launch_failure_is_hy000` | A failing launcher is `HY000`. |
| `consent_returns_a_minimal_html_page_and_closes` | A successful callback returns a minimal HTML page and closes. |
| `custom_scheme_callback_serves_one_pipe_request_and_validates_state` | A correct `state` is accepted once; the pipe is closed and deleted after the reply. |
| `custom_scheme_callback_state_mismatch_is_28000` | A wrong or missing `state` is rejected. |
| `custom_scheme_callback_malformed_request_is_hy000` | A callback with neither `code` nor `error`, an empty message, or an oversized message is `HY000`. |
| `custom_scheme_callback_access_denied_is_28000` | A callback with `error=access_denied` is `28000`, not `HY000`. |
| `custom_scheme_callback_timeout_is_hy008` | No callback before the consent timeout, including when another application consumes it or the helper cannot forward, is `HY008`. |
| `custom_scheme_second_callback_is_refused` | A second connection after the first callback is refused. |
| `custom_scheme_callback_channel_busy_is_hy000` | A second concurrent connect on the same scheme cannot create the pipe and is `HY000`. |

Setup registration (`sdk/src/setup/**`):

| Test | Contract |
|---|---|
| `scheme_registration_writes_the_per_user_url_protocol_key` | Under the `FLEX_ODBC_SCHEME_ROOT` test root, the write creates `HKCU\Software\Classes\<scheme>` with `URL:<scheme>`, `URL Protocol` = `""`, and the helper `shell\open\command`; the root is `CurrentUser`, never `LocalMachine`. |
| `scheme_registration_is_idempotent` | A second write with the same command succeeds and leaves one key. |
| `scheme_registration_does_not_overwrite_a_foreign_command` | A pre-existing different `shell\open\command` is left unchanged and the setup reports a conflict. |
| `scheme_registration_removes_only_the_drivers_key` | Removal deletes a matching helper command and refuses to delete a foreign one. |

Transport policy (`sdk/src/oauth/http.rs`):

| Test | Contract |
|---|---|
| `scripted_transport_records_the_tls_and_proxy_policy` | Every request records the policy it was given; discovery and token requests both carry it. |
| `recorded_policy_is_system_trust_and_never_trust_material` | TLS is always recorded as `System`; the record and `Debug` never contain PEM bytes, a root fingerprint, or a custom-root variant. |
| `tls_and_proxy_policy_have_no_custom_or_insecure_variant` | Exhaustively matching the two enums yields only `System` (TLS) and `System`/`None`/`Explicit` (proxy); no custom-root, relax-validation, or plaintext value exists. |

### ABI (`sdk/abi-tests/tests/oauth_abi.rs`)

| Test | Contract |
|---|---|
| `oauth2_noprompt_without_a_token_reports_28000_via_diag_rec` | Mock OIDC `success` is not reached; NOPROMPT with no cache is `SQL_ERROR`/`28000`. |
| `oauth2_discovery_network_failure_reports_08001_via_diag_rec` | Unreachable discovery is `SQL_ERROR`/`08001`. |
| `pre_acquired_access_token_connects_without_network` | `OAuth2AccessToken` connects with the mock sidecar and no OIDC request. |
| `supplied_ca_key_reports_im001_via_diag_rec` | A connection string that sets `OAuth2CaFile` or `OAuth2CaCert` is `SQL_ERROR`/`IM001` on the DBC before any network request, naming the system store. |
| `invalid_proxy_value_reports_im001_via_diag_rec` | A malformed `OAuth2Proxy` is `SQL_ERROR`/`IM001` on the DBC before any network request. |
| `non_https_sidecar_discovery_url_reports_im001_via_diag_rec` | Mock `auth-both` advertising an `http` `discovery_url`: `SQL_ERROR`/`IM001` on the DBC. |

### SDK conformance (`test-harness/tests/oauth_flows.rs`; completion modes also in `connection_driver_connect_prompt.rs`)

| Test | Contract |
|---|---|
| `noprompt_and_sqlconnect_never_launch_the_browser` | No launcher call; no cached token yields `28000`. |
| `complete_modes_launch_the_browser_once` | `PROMPT`, `COMPLETE`, and `COMPLETE_REQUIRED` each launch once. |
| `noprompt_with_a_cached_unexpired_token_connects` | A cached token connects without the launcher. |
| `noprompt_with_a_silent_refresh_connects` | A refresh token connects without the launcher. |
| `noprompt_with_client_credentials_connects` | The client-credentials flow connects without the launcher. |
| `noprompt_with_a_pre_acquired_token_connects` | A literal pre-acquired token connects without the launcher. |
| `sidecar_required_oauth2_selects_oauth2_with_provider_metadata` | No application family + `required=OAUTH2` uses the sidecar's provider. |
| `explicit_oauth2_keys_win_over_sidecar_provider_defaults` | Explicit issuer/endpoints/scope/client id are kept. |
| `sidecar_fills_only_absent_client_id_scope_and_endpoints` | Only absent values are taken from the sidecar. |
| `client_secret_refresh_token_and_code_verifier_never_come_from_the_sidecar` | The reply carries none of them; the host never uses a sidecar secret. |
| `explicit_oauth2_family_not_accepted_by_the_sidecar_is_28000` | The host does not switch families; the sidecar rejects. |
| `connect_sends_one_access_token_and_no_refresh_or_client_secret` | The mock report shows one `OAuth2Auth` with the access token kind and no other secret. |
| `token_rejected_after_connect_is_28000_on_that_call` | Mock sidecar `auth-both` (or `auth-record`) with `MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE=28000`: the auth connect succeeds, then the next data call is `28000`; a new connect refreshes. |
| `interactive_consent_callback_completes_the_connect` | The scripted launcher drives one callback; connect succeeds. |
| `interactive_timeout_is_hy008_end_to_end` | No callback before the bound is `HY008`. |
| `access_denied_is_28000_end_to_end` | Mock OIDC `access_denied` is `28000`. |
| `non_bearer_token_type_is_hy000_end_to_end` | Mock OIDC `non-bearer-type` is `HY000`. |
| `malformed_token_response_reports_hy000_via_diag_rec` | A scripted `HttpTransport` returns `malformed-token`; `SQLDriverConnect` is `SQL_ERROR`/`HY000` on the DBC. |
| `system_trust_policy_reaches_the_transport` | Every discovery/token request records `TlsPolicy::System`; no request can carry a custom-root policy. |
| `supplied_ca_key_is_im001_end_to_end` | A connection string with `OAuth2CaFile` or `OAuth2CaCert` is `SQL_ERROR`/`IM001` on the DBC before any request. |
| `explicit_proxy_policy_reaches_the_transport` | `OAuth2Proxy=http://127.0.0.1:3128` records an explicit proxy on every request. |
| `https_proxy_is_im001_end_to_end` | `OAuth2Proxy=https://127.0.0.1:3128` is `SQL_ERROR`/`IM001` on the DBC before any request. |
| `system_and_none_proxy_policies_reach_the_transport` | Absence and `system` record `System`; `none` records direct. |
| `tls_failure_under_system_trust_is_08001` | The scripted `untrusted-certificate` mode maps to `SQL_ERROR`/`08001`. |
| `proxy_connect_failure_is_08001` | A scripted transport error (proxy refused or 407) maps to `SQL_ERROR`/`08001`, not `HY000`. |
| `discovery_ttl_is_enforced_end_to_end` | Two `SQLDriverConnect` calls to the same issuer within the injected clock's TTL issue one discovery GET; advancing past 300 s issues one more. |
| `expired_discovery_refetch_failure_is_08001_end_to_end` | A scripted transport answers the first GET, then fails the expiry re-fetch; the connect is `SQL_ERROR`/`08001` on the DBC. |
| `token_transport_failure_refetches_discovery_but_surfaces_08001` | A token `08001` triggers one discovery re-fetch; the connect still reports `08001`, the token request is not retried, and a later connect reuses the refreshed metadata. |
| `sidecar_discovery_url_drives_discovery_end_to_end` | Mock `auth-both` with a discovery URL and no explicit endpoints: the host fetches that URL and connects. |
| `explicit_discovery_url_wins_over_sidecar_provider` | An explicit `OAuth2DiscoveryUrl` is fetched; the sidecar's `discovery_url` is not. |
| `non_https_sidecar_discovery_url_is_im001_end_to_end` | A non-https sidecar `discovery_url` is `SQL_ERROR`/`IM001` on the DBC. |
| `sidecar_token_response_field_names_drive_the_connect` | Mock `auth-both` sets `MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_ACCESS_TOKEN`, `_TOKEN_TYPE`, `_EXPIRES_IN`, `_REFRESH_TOKEN`, `_SCOPE`, and `_EXPIRY_MODE` (`relative_seconds` default or `absolute_unix_seconds`); the scripted token fixture emits the renamed keys (`TokenMode::RenamedFields`), and the connect parses that response and succeeds. |
| `invalid_sidecar_token_response_field_map_is_im001_end_to_end` | Mock `auth-both` advertises a reserved, duplicate, over-length, or control-character name, or an unknown expiry mode, with a literal access token: `SQL_ERROR`/`IM001` on the DBC before any token request. |
| `discovery_url_issuer_mismatch_is_im001_end_to_end` | A fetched document whose `issuer` differs from the supplied issuer is `SQL_ERROR`/`IM001` on the DBC. |
| `custom_scheme_connect_completes_through_the_registered_handler` | A registered scheme plus a test launcher that invokes the callback helper with a valid URI completes the connect; the authorization request carries the exact custom-scheme `redirect_uri`. |
| `custom_scheme_unregistered_or_foreign_is_im001_without_browser_launch` | A missing registration or another application's `shell\open\command` is `SQL_ERROR`/`IM001` on the DBC and the launcher is never called. |
| `custom_scheme_state_mismatch_is_28000_end_to_end` | A forwarded callback with a wrong `state` is `SQL_ERROR`/`28000`. |
| `custom_scheme_timeout_is_hy008_end_to_end` | No forwarded callback before the bound (including one consumed by another application) is `SQL_ERROR`/`HY008`. |
| `custom_scheme_one_shot_rejects_a_second_callback` | A second forwarded callback after the first is refused and does not change the completed connect. |
| `oauth_callback_helper_forwards_the_uri_and_prints_nothing` | The helper writes the callback request to the pipe and produces no stdout or stderr, including the authorization code. |

### Real TLS and proxy (GH runner only; not in the default gate)

| Test | Contract |
|---|---|
| `system_policy_validates_a_provisioned_test_ca` | The production transport reaches a real HTTPS listener whose CA the runner installed in the machine Root store. |
| `untrusted_listener_fails_08001` | The same listener fails `08001` when its CA is absent from the system store. |
| `supplied_ca_key_is_im001_before_any_request` | A connection string with `OAuth2CaFile` or `OAuth2CaCert` is `IM001` even when a real listener is available. |
| `explicit_proxy_tunnels_https_without_credentials` | A local CONNECT proxy is used for discovery and token requests; no `Proxy-Authorization` is sent; a 407 is `08001`. |

These cases need a real TLS listener and a provisioned test CA, so they run
only on a GH runner. The default gate stays hermetic and must not require the
certificate store.

## Connect-wiring conformance cases

The `8-oauth-host` slice is complete when these cases pass end to end through
`SQLDriverConnect` (and `SQLConnect` where the case allows no prompt) against
the mock sidecar and mock OIDC server:

- `noprompt_and_sqlconnect_never_launch_the_browser`
- `complete_modes_launch_the_browser_once`
- `noprompt_with_a_cached_unexpired_token_connects`
- `noprompt_with_a_silent_refresh_connects`
- `noprompt_with_client_credentials_connects`
- `noprompt_with_a_pre_acquired_token_connects`
- `sidecar_required_oauth2_selects_oauth2_with_provider_metadata`
- `explicit_oauth2_keys_win_over_sidecar_provider_defaults`
- `sidecar_fills_only_absent_client_id_scope_and_endpoints`
- `client_secret_refresh_token_and_code_verifier_never_come_from_the_sidecar`
- `explicit_oauth2_family_not_accepted_by_the_sidecar_is_28000`
- `connect_sends_one_access_token_and_no_refresh_or_client_secret`
- `token_rejected_after_connect_is_28000_on_that_call`
- `interactive_consent_callback_completes_the_connect`
- `interactive_timeout_is_hy008_end_to_end`
- `access_denied_is_28000_end_to_end`
- `non_bearer_token_type_is_hy000_end_to_end`

## Resolved decisions

- **Issuer trailing slash.** Exactly one trailing `/` is removed from each
  side before comparison. Rationale: §6 says "a trailing slash", singular.
- **60-second boundary.** Keep the strict `expires_at - now > 60` inequality;
  the tests use 61 s and 59 s and do not pin the boundary. Rationale: §6 states
  the inequality.
- **`state`.** Non-empty, single-use, and validated; no length or alphabet
  assertion. Rationale: §6 says only "CSPRNG `state`", and RFC 7636 does not
  cover `state`.
- **Sidecar `required` with no provider metadata and no application key.**
  Only `ANONYMOUS` and `OAUTH2` are satisfiable; any other required value with
  no application family is `IM001` (same decision as `auth-wire.md`).
  Rationale: §4's provider metadata exists only for OAuth2.
- **`required = AUTH_METHOD_UNSPECIFIED`.** The host forwards the explicit
  family and the sidecar validates it on `connect`; tests use consistent
  replies. Rationale: §4 makes the exchange authoritative for acceptance.
- **`success = false` with an empty `sql_state`.** Treat the reply as
  malformed (`HY000`). Rationale: §8 maps a malformed `AuthConfigResponse` to
  `HY000`.
- **Pre-acquired access token.** `OAuth2Issuer`, both endpoints, and
  `OAuth2ClientId` are not required; the OAuth2 family is satisfiable from the
  literal `OAuth2AccessToken` alone. Rationale: §5 says a pre-acquired access
  token skips discovery and acquisition.
- **Pre-acquired refresh token.** A silent refresh still requires a token
  endpoint and a client id, plus a secret when the client is confidential.
  Rationale: §6's refresh grant posts to the token endpoint with the client
  identity.
- **System trust only; no external PEM roots.** The Windows system trust store
  is the only source for OAuth2/OIDC provider TLS. This supersedes the CA half
  of `8-oauth-ca-proxy-contract`. Rationale: the system store is the normal
  first source of CA trust, and provisioning and maintaining external PEM
  bundles is an operational burden. There is no replace, augment, or
  system-plus-custom variant.
- **A supplied CA key fails closed.** `OAuth2CaFile` and `OAuth2CaCert` are
  removed, and a connection string that still sets either is `IM001` naming
  the system store. Rationale: silently ignoring the key would leave a user
  believing certificate pinning is active when it is not.
- **The proxy is transport-only.** It does not enter the cache partition key
  and does not change request fields. Rationale: the token is bound to the
  issuer and client, not the route to it; a proxy change must not discard a
  valid token.
- **Validate even without a request.** A bad proxy value is `IM001` under a
  pre-acquired token. Rationale: a configuration defect must not be silently
  ignored (decision 1's no-fall-through rule).
- **Proxy grammar rejects a path.** `http://proxy:8080/` is `IM001`; the
  grammar is exactly `scheme://host:port`. Rationale: a proxy URL has no
  path, query, or fragment, and accepting a trailing slash would invent a
  normalization rule.
- **An `https` proxy is deferred.** `https://host:port` is `IM001` in v1.
  Rationale: WinHTTP can open TLS to a forward proxy on current Windows, but it
  is untested here and has a known CRL bootstrapping failure; the explicit
  proxy is plaintext and tunnels only `https` endpoints.
- **No proxy authentication.** No credential key, no prompt, no
  `Proxy-Authorization`; 407 is `08001`. Rationale: the task forbids adding
  proxy credentials in v1, and an unauthenticated proxy is the only mode that
  needs no secret-handling design.
- **Custom schemes use the path-absolute form only.** `myapp:/callback` is
  accepted and `myapp://callback` is `IM001`. Rationale: RFC 8252 §7.1
  recommends the path-absolute form, and the authority form is interpreted
  differently across platforms, which would break the authorization server's
  exact redirect match.
- **No `OAuth2RedirectScheme` key.** The scheme comes from
  `OAuth2RedirectUri`. Rationale: one source of truth avoids a key that
  disagrees with the URI and makes exact matching ambiguous.
- **Registration is per-user and at setup, not at connect.** The setup UI
  writes `HKCU\Software\Classes\<scheme>` and never elevates; connect only
  prechecks it. Rationale: a connect must not mutate the machine or another
  user's hive, and a system DSN must not require an elevated write at connect.
- **A foreign scheme fails closed.** Setup never overwrites another
  application's key, and connect rejects a missing or foreign registration
  with `IM001` before launching the browser. Rationale: silently overwriting or
  proceeding would send the authorization code to another application.
- **The callback channel is a one-shot named pipe.** The helper forwards the
  browser invocation to `\\.\pipe\flex-odbc-oauth-<id>` rather than a loopback
  listener. Rationale: the custom-scheme path must not depend on a loopback
  socket, and a one-shot per-user pipe preserves the state check and the
  single-callback rule.
- **The loopback default is unchanged.** Absent `OAuth2RedirectUri` is still
  the ephemeral loopback. Rationale: the custom scheme is opt-in and must not
  change existing DSN behavior.

## Conflicts / pending (reference gaps)

- **Interactive consent timeout mapped to `HY008`.** The reference defines
  `HY008` for asynchronous cancellation (see `README.md`); ADR 0009 §7/§8
  explicitly reuses it for a consent timeout. This is a reference gap, not a
  design conflict; follow ADR 0009.
- **System trust only resolves the WinHTTP custom-root gap.** WinHTTP has no
  per-session root-certificate API, so the superseded replace-the-store
  contract could not be implemented without a validation bypass. System-only
  trust needs no such API: WinHTTP validates against the system store by
  default, and the host must never set `SECURITY_FLAG_IGNORE_UNKNOWN_CA` or any
  other relax-validation flag. The `http`/`none`/`system` proxy keys are
  expressible through `WINHTTP_OPTION_PROXY` and the
  `WINHTTP_ACCESS_TYPE_*` session types.
- **Real TLS needs a provisioned test CA.** The default gate is hermetic and
  installs no trust root (see `docs/deferred.md`). A real HTTPS listener is a
  GH-runner-only tier that installs the test CA in the machine Root store for
  the test; the contract is still tested hermetically at the seam.
