# OAuth2 engine, interactive flow, and connect integration (Phase 8)

Tasks: `8-oauth-engine`, `8-oauth-interactive`, `8-oauth-host`.
Frozen contract for the coder; the architect owns this file.

Normative sources: ADR 0009 decisions 4-8 (frozen design), the Reference digest
and shared contract in `README.md`, RFC 6749 §2.3.1, RFC 7636, RFC 8252, and
OpenID Connect Discovery 1.0. There is no SQL Server capture. Static inference,
secret sources, and the auth-config wire shape are `auth-wire.md`.

## Scope

- `8-oauth-engine`: the OAuth2 key surface and presets, discovery, PKCE, token
  requests, the token cache, refresh, and the `HttpTransport` seam.
- `8-oauth-interactive`: the system-browser launch, loopback callback, consent
  timeout, and NOPROMPT/completion-mode policy.
- `8-oauth-host`: wiring auth into `SQLConnect`/`SQLDriverConnect`, the
  auth-config merge, and the SQLSTATE mapping.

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
| `OAuth2Issuer` | conditional | issuer for OIDC discovery |
| `OAuth2AuthorizationEndpoint` | conditional | authorization endpoint (https) |
| `OAuth2TokenEndpoint` | conditional | token endpoint (https) |
| `OAuth2Scope` | no | space-delimited scope string |
| `OAuth2RedirectUri` | no | loopback redirect; default `http://127.0.0.1:<ephemeral>/callback` |
| `OAuth2AccessToken` / `OAuth2AccessTokenFile` / `OAuth2AccessTokenEnv` | no | pre-acquired access token sources (decision 2) |
| `OAuth2RefreshToken` / `OAuth2RefreshTokenFile` / `OAuth2RefreshTokenEnv` | no | refresh token sources (decision 2) |
| `OAuth2HttpTimeoutMs` | no | HTTP deadline; default 30000 |
| `OAuth2InteractiveTimeoutMs` | no | consent wait; default 300000 |

Presets supply only non-secret defaults:

| Preset | Flow | Requires |
|---|---|---|
| `oidc` | authorization code unless `OAuth2Flow` overrides | `OAuth2Issuer` (discovery supplies the endpoints) |
| `authorization_code` | authorization code | authorization and token endpoints |
| `client_credentials` | client credentials | token endpoint, client id, client secret |

- `OAuth2Flow` overrides the preset's flow. `client_credentials` requires a
  token endpoint and a client secret. `authorization_code` requires an
  authorization endpoint, a token endpoint (or an issuer for discovery), and a
  client id; the client secret is optional for a public client using PKCE.
- `OAuth2ClientAuth` selects how a configured secret is presented at the token
  endpoint: HTTP Basic (default, RFC 6749 §2.3.1) or form
  `client_secret_post`. A public client sends only `client_id`.
- An unknown preset or flow, a missing required key, a non-https endpoint, a
  non-loopback redirect, or a timeout that is not a positive integer is
  `IM001`.
- A pre-acquired access-token source skips discovery and acquisition, so
  `OAuth2Issuer`, both endpoints, and `OAuth2ClientId` are not required; the
  OAuth2 family is satisfiable from the token source alone. The token is sent
  as-is with unknown expiry.
- A pre-acquired refresh token used for silent refresh still requires a token
  endpoint and a client id (plus a secret when the client is confidential).
- There is no vendor preset catalog in v1.

### 2. Discovery (ADR 0009 §6)

- When an endpoint is absent and `OAuth2Issuer` is known, fetch
  `<issuer>/.well-known/openid-configuration` over HTTPS.
- The document's `issuer` must match the configured issuer exactly (a trailing
  slash is normalized); a mismatch is `IM001`.
- `authorization_endpoint` and `token_endpoint` must be https and present;
  malformed metadata is `HY000`; a network or TLS failure is `08001`.
- Metadata is cached per issuer for the process lifetime; a new process
  re-fetches.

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
- The token response must carry `access_token` and a `token_type` of `Bearer`
  (case-insensitive); a missing or different value is `HY000`. `expires_in` and
  `refresh_token` are optional. An OAuth `error` response is classified by its
  `error` code, never by echoing the raw body.
- RFC 7636 §4.1 defines the verifier alphabet as the unreserved characters
  `[A-Za-z0-9-._~]`.

### 4. Cache, refresh, and single-flight (ADR 0009 §6)

- The cache is in-memory and process-global; nothing is persisted.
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
  `state`, returns a minimal HTML page, and closes.
- A redirect URI must be `http` on a loopback host (`127.0.0.1`, `[::1]`, or
  `localhost`), have no query or fragment, and default its path to `/callback`;
  a non-loopback or `https` redirect is `IM001`.
- The consent wait is bounded by `OAuth2InteractiveTimeoutMs`. A timeout or a
  local cancellation is `SQL_ERROR`/`HY008`; a failure to launch the browser is
  `SQL_ERROR`/`HY000`.
- The browser launch is a `BrowserLauncher` seam so tests drive the callback
  without a real browser.

### 6. Connect integration and auth-config merge (ADR 0009 §4, §7)

The connect entrypoints (`SQLConnect` and `SQLDriverConnect`, ANSI and wide)
run, in order:

1. Build the completed connection string (existing behavior) and infer the
   family (`auth-wire.md`).
2. If both capability bits are advertised, send `auth_config` and merge the
   reply. An empty `methods` list means no configuration.
3. If OAuth2 is selected, validate its keys, then acquire a token:
   pre-acquired source, cache reuse, silent refresh, client credentials, or the
   interactive authorization-code flow as the completion mode permits.
4. Build one `AuthMaterial` and send `connect` with it only when
   `supports_auth_material` is advertised.
5. Map every failure through §8; a `success = false` auth-config reply posts its
   own state and sends no `connect`.

Merge rules: explicit connection-string/DSN values win; the sidecar fills only
absent client id, scope, and endpoints; a client secret, refresh token, or
access token is never taken from the sidecar; if the application supplied no
family key and the sidecar sets `required = OAUTH2`, the host selects OAuth2
and uses the sidecar's `OAuth2Provider` metadata; an explicit family the
sidecar does not list is rejected `28000` without switching families.

### 7. SQLSTATE mapping (ADR 0009 §8)

| Condition | SQLSTATE |
|---|---|
| Host auth configuration defect: unknown preset/flow, missing required key, non-https endpoint, non-loopback redirect, issuer mismatch, unreadable/unset selected source, invalid timeout | `IM001` |
| Inferred OAuth2 family with no `supports_auth_material` | `IM001` |
| Sidecar rejects the OAuth2 material at connect | `28000` |
| `AuthConfigResponse.success = false` | the reply's `sql_state` |
| Malformed `AuthConfigResponse` or `AuthMaterial` | `HY000` |
| Auth-config exchange transport failure | `08001` |
| OAuth2 `access_denied`, state/PKCE mismatch, `invalid_grant` with no permitted fallback | `28000` |
| OAuth2 token/discovery endpoint network or TLS failure | `08001` |
| Malformed OAuth2 HTTP or JSON response, or a missing/non-Bearer token type | `HY000` |
| Interactive consent timeout or local cancellation | `HY008` |
| Browser launch failure | `HY000` |
| Token rejected by the data source after connect | `28000` on that call |

## Mock OIDC server contract

A hermetic test-only server in `test-harness` (unit tests may use the injected
transport instead):

- Binds `127.0.0.1:0` over HTTPS. The harness installs a test CA for the
  server certificate and removes it after the test; no external network.
- Serves `/.well-known/openid-configuration` and a token endpoint, and records
  the `grant_type`, `client_id`, `scope`, `state`, and presence of
  `code_verifier` for assertions. It never records token values.
- Deterministic: fixed JSON fixtures, ephemeral port, bounded waits, no
  redirect to an external host.

| Mode | Behavior |
|---|---|
| `success` | Discovery matches; token reply has `access_token`, `token_type=Bearer`, optional `expires_in` and `refresh_token`. |
| `issuer-mismatch` | Discovery `issuer` differs from the configured issuer. |
| `missing-token-endpoint` | Discovery omits `token_endpoint`. |
| `non-https-endpoint` | Discovery advertises an `http` endpoint. |
| `malformed-discovery` | Discovery body is invalid JSON or lacks required fields. |
| `discovery-http-error` | Discovery returns a non-success status. |
| `untrusted-certificate` | TLS handshake fails (CA not installed). |
| `invalid_grant` | Token reply is `{"error":"invalid_grant"}`. |
| `access_denied` | Token reply is `{"error":"access_denied"}`. |
| `non-bearer-type` | Token reply has `token_type` other than `Bearer`. |
| `malformed-token` | Token body is invalid JSON or lacks `access_token`. |
| `timeout` | Token request is delayed beyond `OAuth2HttpTimeoutMs`. |
| `rotated-refresh` | The first refresh returns a new `refresh_token`; later refreshes accept only the new one. |

## Test seams

- `HttpTransport`: `get_json(url, timeout)` and `post_form(url, fields,
  timeout)` returning status, headers, and body. Production uses HTTPS, the
  Windows system trust store, and the system proxy. Tests inject a scripted
  transport or use the mock OIDC server.
- `BrowserLauncher`: `launch(url)`. Production opens the system browser. The
  test launcher records the URL, extracts `state`/`code_challenge`/
  `redirect_uri`, and drives exactly one loopback callback; a failing launcher
  returns an error. No real browser is opened.
- Both are test-only constructor parameters. The ABI tier cannot install
  `HttpTransport` or `BrowserLauncher`, so any case needing either seam
  (interactive or scripted HTTP) is SDK conformance only.
- Time is a parameter to the cache/refresh API (a `now` argument or test
  clock); no test sleeps for expiry.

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
| `redirect_must_be_http_loopback_without_query_or_fragment` | `https`, a non-loopback host, a query, or a fragment is `IM001`; `127.0.0.1`, `[::1]`, and `localhost` are accepted. |
| `redirect_defaults_to_ephemeral_loopback_callback` | Absent `OAuth2RedirectUri` is `http://127.0.0.1:<ephemeral>/callback`. |
| `timeouts_must_be_positive_integers` | Zero, negative, or non-numeric is `IM001`; defaults are 30000 and 300000. |
| `client_auth_defaults_to_basic_and_accepts_post` | Absent is Basic; `post` is accepted; any other value is `IM001`. |
| `pre_acquired_access_token_requires_no_issuer_endpoints_or_client_id` | The OAuth2 family is satisfiable from the token source alone; no discovery or token request is made. |
| `pre_acquired_refresh_token_requires_a_token_endpoint_and_client_id` | A silent refresh is allowed with them; a missing token endpoint or client id is `IM001`; a confidential client also needs a secret. |

Discovery (`sdk/src/oauth/discovery.rs`):

| Test | Contract |
|---|---|
| `discovery_fetches_the_well_known_document` | The request targets `<issuer>/.well-known/openid-configuration`. |
| `discovery_issuer_must_match_exactly_with_trailing_slash_normalized` | A mismatch is `IM001`; a trailing slash is ignored. |
| `discovery_requires_https_present_endpoints` | A missing or non-https endpoint is `HY000`. |
| `malformed_discovery_metadata_is_hy000` | Invalid JSON or a missing required field is `HY000`. |
| `discovery_network_or_tls_failure_is_08001` | A transport or TLS error is `08001`. |
| `discovery_metadata_is_cached_per_issuer_for_the_process_lifetime` | A second connect to the same issuer does not re-fetch. |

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

### ABI (`sdk/abi-tests/tests/oauth_abi.rs`)

| Test | Contract |
|---|---|
| `oauth2_noprompt_without_a_token_reports_28000_via_diag_rec` | Mock OIDC `success` is not reached; NOPROMPT with no cache is `SQL_ERROR`/`28000`. |
| `oauth2_discovery_network_failure_reports_08001_via_diag_rec` | Unreachable discovery is `SQL_ERROR`/`08001`. |
| `pre_acquired_access_token_connects_without_network` | `OAuth2AccessToken` connects with the mock sidecar and no OIDC request. |

### SDK conformance (`test-harness/tests/oauth_flows.rs`; completion modes also in `connection_driver_connect_prompt.rs`)

| Test | Contract |
|---|---|
| `noprompt_and_sqlconnect_never_launch_the_browser` | No launcher call; no cached token yields `28000`. |
| `complete_modes_launch_the_browser_once` | `PROMPT`, `COMPLETE`, and `COMPLETE_REQUIRED` each launch once. |
| `noprompt_with_a_cached_unexpired_token_connects` | A cached token connects without the launcher. |
| `noprompt_with_a_silent_refresh_connects` | A refresh token connects without the launcher. |
| `noprompt_with_client_credentials_connects` | The client-credentials flow connects without the launcher. |
| `noprompt_with_a_pre_acquired_token_connects` | A pre-acquired source connects without the launcher. |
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
  token source alone. Rationale: §5 says pre-acquired access-token sources skip
  discovery and acquisition.
- **Pre-acquired refresh token.** A silent refresh still requires a token
  endpoint and a client id, plus a secret when the client is confidential.
  Rationale: §6's refresh grant posts to the token endpoint with the client
  identity.

## Conflicts / pending (reference gaps)

- **Interactive consent timeout mapped to `HY008`.** The reference defines
  `HY008` for asynchronous cancellation (see `README.md`); ADR 0009 §7/§8
  explicitly reuses it for a consent timeout. This is a reference gap, not a
  design conflict; follow ADR 0009.
