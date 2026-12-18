# Device authorization grant (Phase 8)

Tasks: `8-oauth-device-code-contract` (this contract, lane 2) and
`8-oauth-device-code` (implementation, lane 1), amended by
`8-oauth-sidecar-config` (owner decision 2026-12-17: the sidecar is the
admin-configured source of truth for OAuth2 provider and client configuration).
Frozen contract for the coder; the architect owns this file.

Normative sources: RFC 8628 (the device authorization grant), ADR 0009
decisions 5-10 as amended, RFC 6749 §4.1.3 and §5 (the token endpoint and
error response shape), RFC 8414 / OpenID Connect Discovery 1.0 (the
`device_authorization_endpoint` metadata field). The Microsoft ODBC reference
is normative for the connect entrypoints and the SQLSTATE meanings; it is
silent on the device flow, so ADR 0009 decides the flow and the mapping.

There is no ODBC entrypoint and no SQL Server capture. `task-tester` is not
applicable: no baseline scenario, `REQUIRED_SCENARIOS` change, or replay
assertion exists. The oracle is the host tests named below and the
`ScriptedTransport` seam. No `function-baselines.json` /
`query-baselines.json`, `test-data/expected/*`, `REQUIRED_SCENARIOS`, or
export-table change is part of either task.

## Reference digest (RFC 8628, verbatim)

Device authorization request, §3.1:

> **client_id** REQUIRED if the client is not authenticating with the
> authorization server as described in Section 3.2.1 of [RFC6749].
>
> **scope** OPTIONAL. The scope of the access request as described by
> Section 3.3 of [RFC6749].

Device authorization response, §3.2:

> **device_code** REQUIRED. The device verification code.
>
> **user_code** REQUIRED. The end-user verification code.
>
> **verification_uri** REQUIRED. The end-user verification URI on the
> authorization server. The URI should be short and easy to remember as end
> users will be asked to manually type it into their user agent.
>
> **verification_uri_complete** OPTIONAL. A verification URI that includes the
> "user_code" (or other information with the same function as the "user_code"),
> which is designed for non-textual transmission.
>
> **expires_in** REQUIRED. The lifetime in seconds of the "device_code" and
> "user_code".
>
> **interval** OPTIONAL. The minimum amount of time in seconds that the client
> SHOULD wait between polling requests to the token endpoint. If no value is
> provided, clients MUST use 5 as the default.

Device access token request, §3.4:

> **grant_type** REQUIRED. Value MUST be set to
> "urn:ietf:params:oauth:grant-type:device_code".
>
> **device_code** REQUIRED. The device verification code.
>
> **client_id** REQUIRED if the client is not authenticating with the
> authorization server as described in Section 3.2.1 of [RFC6749].

Polling, §3.5:

> Before each new request, the client MUST wait at least the number of seconds
> specified by the "interval" parameter (see Section 3.2) or 5 seconds if none
> was provided, and respect any increase in the polling interval required by
> the "slow_down" error.
>
> A variant of the "authorization_pending" error is the "slow_down" error,
> which indicates that the client should increase its polling interval by 5
> seconds.
>
> **access_denied**: The authorization request was denied by the end user.
>
> **expired_token**: The "device_code" has expired, and the device
> authorization session has concluded.

Discovery metadata, §4:

> **device_authorization_endpoint** OPTIONAL. URL of the authorization
> server's device authorization endpoint.

## Frozen design

### 1. Key and flow surface (ADR 0009 §5)

OAuth2 is selected by any remaining host-side `OAuth2*` key (or by the
sidecar's `required = AUTH_METHOD_OAUTH2` with no application family key). All
keys are ASCII case-insensitive connection-string/DSN attributes. The sidecar
is the admin-configured source of truth for OAuth2 provider and client
configuration (owner decision 2026-12-17; `oauth-flows.md` §1, `auth-wire.md`
§2/§4): provider settings come only from `AuthConfigResponse.oauth2`
(`OAuth2Provider`), and setting any sidecar-owned provider key is `IM001` by
presence before inference, `auth_config`, or `connect`.

**Sidecar-owned provider keys (presence is `IM001`).** `OAuth2Preset`,
`OAuth2Flow`, `OAuth2ClientId`, `OAuth2ClientAuth`, `OAuth2DiscoveryUrl`,
`OAuth2Issuer`, `OAuth2AuthorizationEndpoint`, `OAuth2TokenEndpoint`,
`OAuth2DeviceAuthorizationEndpoint`, `OAuth2Scope`, `OAuth2RedirectUri`,
`OAuth2HttpTimeoutMs`, `OAuth2InteractiveTimeoutMs`. The diagnostic names the
key and sidecar ownership, never the value; removed keys are checked first.

**Host-side OAuth2 keys (unchanged).**

| Key | Required | Meaning |
|---|---|---|
| `OAuth2ClientSecret` | conditional | secret for a confidential client; required for client credentials, forbidden for `device_code` |
| `OAuth2AccessToken` | no | literal pre-acquired access token; short-circuits every flow |
| `OAuth2RefreshToken` | no | literal pre-acquired refresh token; a silent refresh needs a token endpoint and client id |
| `OAuth2Proxy` | no | `system` (default when absent or empty), `none`, or `http://host:port` |

**Provider fields (`AuthConfigResponse.oauth2`).** The device flow is selected
by the provider `default_flow = OAUTH2_FLOW_DEVICE_CODE` (or `flows` listing
`DEVICE_CODE` with `default_flow` device_code; a non-empty `flows` list must
contain the effective default flow). The provider supplies
`default_client_id`, `default_scope`, `token_endpoint`,
`device_authorization_endpoint`, `discovery_url`, `issuer`, `redirect_uri`,
`http_timeout_ms` (0 = 30000), and `interactive_timeout_ms` (0 = 300000).
`OAuth2Provider` must be present and every provided provider value is validated
fail-closed as `IM001` (`oauth-flows.md` §1, `auth-wire.md` §4).

The `device_code` flow requires:

- a provider `default_client_id`;
- a provider `token_endpoint`, or discovery that supplies it;
- a provider `device_authorization_endpoint`, or discovery that supplies it.

Discovery here is the ADR 0009 decision 6 rule shared with `oauth-flows.md`
§2: the sidecar provider `discovery_url` when non-empty, else the sidecar
provider `issuer`. There is no connection-string discovery point.

`OAuth2ClientSecret` with `device_code` is `IM001`: v1 supports the public
client only, sends `client_id` and no client authentication, and does not
generate PKCE material. A literal pre-acquired access token still
short-circuits the flow (no device authorization request and no token
request), as for every other flow, but the provider message must be present
and every provided provider value is still validated fail-closed; the
`device_code` client-secret prohibition still applies.

The removed `OAuth2AccessTokenFile`/`OAuth2AccessTokenEnv` and
`OAuth2RefreshTokenFile`/`OAuth2RefreshTokenEnv` keys are `IM001` naming the
literal key (`auth-wire.md` §2); they are not ignored.

### 2. Discovery (ADR 0009 §6)

- When the device authorization or token endpoint is absent, the host uses the
  ADR 0009 decision 6 rule: the sidecar provider `OAuth2Provider.discovery_url`
  when non-empty, else the sidecar provider `issuer`. There is no
  connection-string discovery point (the explicit keys are `IM001`). No
  discovery runs when the provider endpoints already satisfy the flow.
- The host fetches a discovery URL exactly as supplied over HTTPS; for an
  issuer it fetches `<issuer>/.well-known/openid-configuration`.
- If a provider issuer is supplied, the document's `issuer` must match it
  exactly (one trailing slash normalized); a mismatch is `IM001`. If no issuer
  is supplied, the document's `issuer` becomes the effective issuer and no
  match is performed.
- `token_endpoint` and `device_authorization_endpoint` must be present for the
  device flow and https when present; missing required metadata or a non-https
  advertised endpoint is `HY000`, a non-https provider `discovery_url` or
  provider endpoint is `IM001`, and a network or TLS failure is `08001`.
- Provider endpoints win over the metadata value. Metadata is cached under the
  discovery cache key from `oauth-flows.md` §2 (the normalized supplied
  provider issuer when known, else the discovery URL) for the fixed five-minute
  TTL from ADR 0009 decision 6 (**Discovery cache**), with single-flight per
  cache key and the same expiry and token-failure re-fetch rules.

### 3. Device authorization request and response

- `POST` to the device authorization endpoint, form-encoded, with `client_id`
  and `scope` when set. No client secret, no `code_verifier`, no
  `redirect_uri`.
- The response is JSON with `device_code`, `user_code`, `verification_uri`,
  and a positive integer `expires_in`. `verification_uri_complete` and
  `interval` are optional; an absent `interval` is 5 seconds. A
  non-positive `interval` or `expires_in` is malformed.
- A missing required field, bad JSON, or a non-success HTTP status without an
  OAuth `error` is `HY000`; a non-success status with an `error` is `28000`,
  classified by the code. A network or TLS failure or the provider
  `http_timeout_ms` deadline is `08001`. A non-https provider endpoint is
  `IM001` before any request; a non-https advertised endpoint is `HY000`
  (§2).
- `device_code` is single-use, is never persisted, and is zeroized when the
  flow ends. It is carried as `Secret<String>`; `user_code`,
  `verification_uri`, and `verification_uri_complete` are `Secret<String>` too,
  so a derived `Debug` cannot print them.

### 4. Polling and bounds (RFC 8628 §3.4-§3.5)

- Poll the token endpoint with `grant_type=
  urn:ietf:params:oauth:grant-type:device_code`, `device_code`, and
  `client_id`, as form fields.
- Wait at least `interval` seconds before the first poll and between later
  polls. `interval` starts at the response value or 5.
- `authorization_pending`: keep polling at the current interval.
- `slow_down`: add 5 seconds to the interval and keep polling; the increment
  is cumulative for the rest of the flow.
- `access_denied` and `expired_token`: end the flow with `28000`.
- Any other OAuth `error` code ends the flow with `28000`, classified by the
  code only. A non-OAuth body, bad JSON, or a non-success status without an
  `error` member is `HY000`. A per-request timeout or transport failure is
  `08001`.
- The flow stops at the earlier of the device code's `expires_in` (`28000`)
  and the provider `interactive_timeout_ms` (`HY008`), measured from the
  device authorization response. No poll is retried past a bound.
- A successful token response follows the existing token rules: `access_token`
  and a case-insensitive `token_type` of `Bearer` are required; `expires_in`
  and `refresh_token` are optional; a missing access token or non-Bearer type
  is `HY000`.

### 5. Token cache and refresh (ADR 0009 §6)

- The device-flow cache partition adds `flow=device_code` and an empty client
  secret hash to the existing key (issuer or token endpoint, client id, scope,
  application `UID`). A device-flow token and an authorization-code token for
  the same client and scope therefore do not collide.
- The 60-second reuse margin and the unknown-expiry rule are unchanged.
- A `refresh_token` from the device response refreshes silently with
  `grant_type=refresh_token` and no prompt; a rotated token replaces the
  cached one. `invalid_grant` with no permitted fallback is `28000`.
- The cache's first tier stays in memory and process-global. The protected
  persistent second tier is ADR 0009 decision 6 and `oauth-token-cache.md`; a
  device-code entry with a refresh token and a known expiry is persistable, and
  these polling and fallback rules are unchanged.

### 6. Presenter, NOPROMPT, and completion modes (ADR 0009 §7)

- `SQL_DRIVER_NOPROMPT` and `SQLConnect` never display a code. With no cached
  unexpired token and no silent refresh, the connect is `SQL_ERROR`/`28000`
  with a diagnostic saying interactive consent is required. The check runs
  before the device authorization request, so no code is issued.
- `SQL_DRIVER_PROMPT`, `SQL_DRIVER_COMPLETE`, and
  `SQL_DRIVER_COMPLETE_REQUIRED` present the code through a
  `DeviceCodePresenter` seam:

```rust
struct DeviceCodePrompt {
    user_code: Secret<String>,
    verification_uri: Secret<String>,
    verification_uri_complete: Option<Secret<String>>,
    expires_in: Duration,
}

trait DeviceCodePresenter: Send + Sync {
    /// Show the prompt. Returns promptly; the presentation may outlive the call.
    fn present(&self, prompt: &DeviceCodePrompt) -> Result<(), AuthError>;
    /// Best-effort dismissal after polling ends.
    fn dismiss(&self);
}
```

- The production presenter shows a Win32 message box with `user_code` and
  `verification_uri`. A message box blocks its thread, so it runs on a
  dedicated thread while the connect thread polls; `dismiss` posts the close.
  When `verification_uri_complete` is present, the presenter also opens it
  through the existing `BrowserLauncher`. A failed `verification_uri_complete`
  launch is not fatal because the base URI and code are visible; a presenter
  that cannot display the prompt at all is `HY000`.
- `ScriptedDeviceCodePresenter` records each `DeviceCodePrompt` and returns
  immediately; no real message box is opened. It has failing and
  launch-failing modes.
- The consent bound is the provider `interactive_timeout_ms` (`HY008`); the
  device code's `expires_in` also ends the flow (`28000`), as in §4.
- The device flow opens no loopback listener; PKCE and the provider
  `redirect_uri` do not apply (the provider `redirect_uri` is ignored, not
  validated, for `device_code`).

### 7. SQLSTATE mapping (ADR 0009 §8)

| Condition | SQLSTATE |
|---|---|
| Missing provider device authorization endpoint with no provider issuer or discovery URL, non-https provider endpoint or discovery URL, configured client secret with `device_code`, unknown provider flow, a sidecar-owned OAuth2 provider key, a removed credential key naming the replacement | `IM001` |
| Device authorization, discovery, or token endpoint network/TLS failure or per-request timeout | `08001` |
| Malformed device authorization response (missing required field, non-positive `expires_in`/`interval`), discovery metadata missing `device_authorization_endpoint` or advertising a non-https endpoint, malformed token response, non-Bearer token type | `HY000` |
| Presenter failure | `HY000` |
| `access_denied` | `28000` |
| `expired_token`, or the device code `expires_in` reached | `28000` |
| Any other OAuth `error` code (for example `invalid_grant`, `invalid_client`, `invalid_scope`) | `28000` |
| Provider `interactive_timeout_ms` reached | `HY008` |
| `NOPROMPT`/`SQLConnect` with no cached token and no silent refresh | `28000` |
| Token rejected by the data source after connect | `28000` on that call |

### 8. Redaction (ADR 0009 §9)

- Never log or place in a diagnostic: `device_code`, `user_code`,
  `verification_uri`, `verification_uri_complete`, access or refresh tokens,
  or the raw HTTP body. All four device-flow values are `Secret<String>`.
- `RecordedHttpRequest` gains `device_code` (and `user_code` if ever sent) to
  `is_secret_form_field`, so the scripted transport keeps the name only, never
  the value.
- The presenter displays `user_code` and the verification URI to the user by
  design; that is the only permitted exposure.
- The in-flight `device_code` is zeroized when the flow ends.

## ScriptedTransport and test seams

Extend `sdk/src/oauth/http.rs`; the names are frozen.

### Device authorization modes

| Mode | Behavior |
|---|---|
| `success` | All required fields; `verification_uri_complete` and `interval=5` present. |
| `minimal` | All required fields; no `verification_uri_complete`, no `interval` (defaults to 5). |
| `missing-device-code` | Omits `device_code` (`HY000`). |
| `missing-user-code` | Omits `user_code` (`HY000`). |
| `missing-verification-uri` | Omits `verification_uri` (`HY000`). |
| `missing-expires-in` | Omits `expires_in` (`HY000`). |
| `malformed` | Invalid JSON (`HY000`). |
| `http-error` | Non-success status with no OAuth `error` (`HY000`). |
| `oauth-error` | Non-success status with `{"error":"invalid_client"}` (`28000`). |
| `timeout` | Delayed beyond the provider `http_timeout_ms` (`08001`). |

### Token modes for the device grant

| Mode | Behavior |
|---|---|
| `device-pending-then-success` | First poll `{"error":"authorization_pending"}`, second poll a success token. |
| `device-slow-down-then-success` | First poll `{"error":"slow_down"}`, second `authorization_pending`, third success. |
| `expired_token` | Every poll `{"error":"expired_token"}` (`28000`). |
| `access_denied` | Every poll `{"error":"access_denied"}` (`28000`). |
| `device-invalid-grant` | Every poll `{"error":"invalid_grant"}` (`28000`). |
| `device-malformed-error` | A 200 body that is not a JSON object with `error` (`HY000`). |

The transport records every request in order. The device authorization request
records `client_id` and `scope`; each poll records `grant_type` and
`client_id`; `device_code` appears only in `secret_fields`. Tests assert the
request count so a premature poll, a skipped wait, or a retry after a bound is
visible.

### Clock seam

The device flow takes a test-only clock:

```rust
trait DeviceCodeClock: Send + Sync {
    /// Monotonic time since the flow started.
    fn now(&self) -> Duration;
    /// Wait; production sleeps, tests advance `now` and record the duration.
    fn sleep(&self, interval: Duration);
}
```

`ScriptedDeviceCodeClock` records every `sleep` and advances `now` by the
requested interval; tests assert the wait sequence (for example `[5 s, 5 s]`,
and `[5 s, 10 s, 10 s]` after one `slow_down`) with no wall-clock sleep.
Expiry is driven by the recorded clock, not by a real timer.

The `DeviceCodePresenter` is installed like the existing
`BrowserLauncher`/`ScriptedTransport` seams (test-only constructor parameter
or process-global installer). The ABI tier cannot install any of these seams,
so presenter, clock, and scripted-HTTP cases are SDK conformance only.

## Required tests

All waits are bounded (2 s). Tests that mutate `MOCK_SIDECAR_*` or the
process-global cache run with `--test-threads=1`.

### Unit (`sdk/src/oauth/`)

Configuration (`sdk/src/oauth/config.rs`):

| Test | Contract |
|---|---|
| `device_code_is_selected_by_the_provider_default_flow` | Provider `default_flow = OAUTH2_FLOW_DEVICE_CODE` selects the device flow; `flows` listing `DEVICE_CODE` with `default_flow` device_code is accepted; the sidecar-owned `OAuth2Flow`/`OAuth2Preset` keys are `IM001`. |
| `device_code_requires_device_and_token_endpoints_and_client_id` | Each missing provider item is `IM001` unless discovery supplies it. |
| `device_code_rejects_a_configured_client_secret` | Host-side `OAuth2ClientSecret` with `device_code` is `IM001`. |
| `device_code_accepts_a_provider_device_authorization_endpoint` | The provider `device_authorization_endpoint` is read, https-validated, and wins over metadata. |
| `device_code_bad_device_endpoint_is_im001` | A provider `http` or malformed endpoint is `IM001`. |
| `device_code_ignores_the_redirect_uri` | A provider `redirect_uri` (including a non-loopback value) does not fail or change the flow; the sidecar-owned `OAuth2RedirectUri` key is `IM001`. |

Discovery (`sdk/src/oauth/discovery.rs`):

| Test | Contract |
|---|---|
| `discovery_supplies_the_device_authorization_endpoint` | The metadata field is read into the config. |
| `discovery_without_a_device_authorization_endpoint_is_hy000` | Missing metadata for the device flow is `HY000`. |
| `discovery_non_https_device_authorization_endpoint_is_hy000` | A non-https advertised endpoint is `HY000`. |
| `device_code_discovery_url_fetches_the_exact_supplied_url` | The sidecar provider `discovery_url` is fetched verbatim and supplies `device_authorization_endpoint`; it wins over the provider `issuer`, and complete provider endpoints mean no discovery. |
| `device_code_non_https_discovery_url_is_im001` | A non-https provider `discovery_url` is `IM001` before any request; the sidecar-owned `OAuth2DiscoveryUrl` key is `IM001`. |

Device flow (`sdk/src/oauth/device.rs`):

| Test | Contract |
|---|---|
| `device_authorization_request_posts_client_id_and_scope` | The form has `client_id` and `scope`; no secret, no `code_verifier`, no `redirect_uri`. |
| `device_authorization_response_requires_device_code_user_code_verification_uri_and_expires_in` | Each missing field is `HY000`. |
| `device_authorization_interval_defaults_to_5` | Absent `interval` yields a 5-second wait. |
| `device_authorization_network_or_tls_failure_is_08001` | Transport failure or timeout is `08001`. |
| `device_authorization_oauth_error_is_28000` | A non-success status with an `error` member is `28000`, classified by code. |
| `device_poll_uses_the_device_code_grant_and_client_id` | The poll form is `grant_type=urn:ietf:params:oauth:grant-type:device_code`, `device_code`, `client_id`. |
| `device_poll_waits_interval_before_the_first_request_and_between_requests` | The recorded waits are `[5 s, 5 s, ...]` for the default interval. |
| `authorization_pending_keeps_polling` | Pending is not terminal; the next poll happens after another interval. |
| `slow_down_adds_5_seconds_to_the_interval` | One `slow_down` changes the waits to `[5 s, 10 s, 10 s, ...]`; two are cumulative. |
| `access_denied_is_28000` | Terminal, one `28000`. |
| `expired_token_is_28000` | Terminal, one `28000`. |
| `device_code_expiry_stops_polling_as_28000` | When `expires_in` is reached the flow is `28000` and no further poll is sent. |
| `interactive_timeout_stops_polling_as_hy008` | When the provider `interactive_timeout_ms` is reached first the flow is `HY008` and no further poll is sent. |
| `device_token_requires_access_token_and_bearer_type` | Missing `access_token` or a non-Bearer type is `HY000`. |
| `device_token_caches_under_the_device_code_flow` | The partition includes `flow=device_code` and no secret hash. |
| `device_refresh_token_refreshes_silently` | A cached device token refreshes with `grant_type=refresh_token` and no prompt. |
| `device_flow_values_never_appear_in_a_diagnostic` | Sentinel `device_code`, `user_code`, and both verification URIs are absent from every error text and debug output. |

Presenter (`sdk/src/oauth/device.rs` or `sdk/src/platform.rs`):

| Test | Contract |
|---|---|
| `presenter_shows_user_code_and_verification_uri` | The recorded prompt carries both. |
| `verification_uri_complete_launches_the_browser` | The scripted launcher records the complete URI. |
| `presenter_failure_is_hy000` | A failing presenter ends the connect with `HY000`. |
| `verification_uri_complete_launch_failure_falls_back_to_the_base_uri` | The connect still reaches the token exchange and succeeds. |

### ABI (`sdk/abi-tests/tests/oauth_abi.rs`)

The ABI tier cannot install the transport or presenter, so it covers only the
pre-network paths.

| Test | Contract |
|---|---|
| `device_code_noprompt_without_a_token_reports_28000_via_diag_rec` | No request is sent; `SQLDriverConnect` (NOPROMPT) is `SQL_ERROR`/`28000`. |
| `device_code_sqlconnect_without_a_token_reports_28000` | `SQLConnect` is `SQL_ERROR`/`28000`. |
| `device_code_missing_device_endpoint_reports_im001_via_diag_rec` | The provider configuration defect is reported before any prompt or request. |
| `device_code_pre_acquired_access_token_connects_without_network` | Host-side `OAuth2AccessToken` with provider `device_code` connects with no device authorization request; the provider message is present and validated. |

### SDK conformance (`test-harness/tests/oauth_device_code.rs`)

| Test | Contract |
|---|---|
| `complete_modes_present_the_code_and_poll_to_success` | `PROMPT`, `COMPLETE`, and `COMPLETE_REQUIRED` present once, then connect. |
| `noprompt_never_presents_a_code_and_fails_28000` | The presenter is never called; `28000`. |
| `sqlconnect_device_code_fails_28000_without_a_prompt` | Same through `SQLConnect`. |
| `verification_uri_complete_is_opened_in_the_browser` | The scripted launcher records the complete URI. |
| `authorization_pending_then_success_completes_the_connect` | The pending poll is followed by a successful token and connect. |
| `slow_down_increases_the_poll_interval_end_to_end` | The recorded waits grow by 5 seconds after `slow_down`. |
| `device_code_expiry_is_28000_end_to_end` | Mock `ScriptedTransport` `expired_token` is `28000`. |
| `interactive_timeout_is_hy008_end_to_end` | No terminal poll before the bound is `HY008`. |
| `access_denied_is_28000_end_to_end` | `access_denied` is `28000`. |
| `cached_device_token_connects_without_a_prompt` | A second connect reuses the cached token; no presenter call. |
| `device_refresh_token_connects_silently` | The refresh grant runs with no presenter call. |
| `device_flow_values_never_appear_in_the_mock_report_diagnostics_or_stderr` | Sentinel `device_code`, `user_code`, and verification URIs are absent from every observable: the mock report, `SQLGetDiagRec` text, the recorded requests and prompt `Debug`, and the sidecar stderr tail captured through the test harness's new bounded accessor. The stderr capture is a bounded tail, so a chatty sidecar cannot exhaust the test process; any occurrence of a sentinel anywhere in the captured tail fails the assertion. |
| `non_https_device_authorization_endpoint_is_im001_end_to_end` | The provider configuration is rejected before any request. |
| `sidecar_owned_device_code_keys_are_im001_end_to_end` | A connection string setting a sidecar-owned key (for example `OAuth2Flow=device_code` or `OAuth2DeviceAuthorizationEndpoint`) is `SQL_ERROR`/`IM001` before `auth_config`/`connect`. |

## Resolved decisions

- **Public-client-only device flow in v1.** A configured
  `OAuth2ClientSecret` is `IM001`; the host sends only `client_id`. Rationale:
  RFC 8628 §3.1/§3.4 make client authentication conditional, and v1 already
  has a confidential-client path (authorization code). A later change can add
  authentication without changing the surface.
- **Sidecar-authoritative provider configuration.** The owner decision of
  2026-12-17 makes the sidecar the admin-configured source of truth for OAuth2
  provider and client configuration. `device_code` is selected by the provider
  `default_flow = OAUTH2_FLOW_DEVICE_CODE`; endpoints, scope, client id,
  discovery URL, redirect URI, and timeouts come from `OAuth2Provider`; the 13
  sidecar-owned connection-string/DSN keys are `IM001`; `OAuth2ClientSecret`
  and `OAuth2Proxy` stay host-side. Rationale: one source of truth; an
  application override could redirect the sidecar's client secret to an
  attacker-controlled endpoint.
- **First poll after one interval.** RFC 8628 §3.5 says "before each new
  request", so the first poll waits `interval` too.
- **`slow_down` is cumulative.** Each `slow_down` adds 5 seconds to the
  current interval, not to the original.
- **Two bounds.** The provider `interactive_timeout_ms` reached first is
  `HY008` (the ADR 0009 consent bound); `expires_in` reached first is `28000`
  (`expired_token` semantics). The earlier bound wins.
- **`interval` before `expires_in`.** The first wait consumes the same
  `expires_in` budget; a code that expires during the first wait is `28000`
  with no poll.
- **Pre-acquired token wins.** Host-side `OAuth2AccessToken` short-circuits the
  device flow exactly as it does the other flows: no request, no presenter.
  The provider message must still be present and every provided provider value
  is still validated fail-closed; the `device_code` client-secret prohibition
  still applies.
- **`verification_uri_complete` launch is best effort.** A launch failure is
  not fatal because the message box shows the base URI and code; a presenter
  that cannot show anything is `HY000`.
- **Redaction treats the URIs as sensitive.** `verification_uri` is public in
  principle, but the flow also carries `verification_uri_complete`, and a log
  that printed one could print the other.
- **The provider `redirect_uri` is ignored** for `device_code`; there is no
  loopback callback, and rejecting it would break a provider configuration
  shared across flows. The connection-string `OAuth2RedirectUri` key is
  sidecar-owned and `IM001`.

## Conflicts / pending

None. The ODBC reference is silent on the device flow, so ADR 0009 decides
the flow and the SQLSTATEs. `HY008` for the consent bound is the documented
ADR 0009 reuse of the ODBC asynchronous-cancellation state; `28000` for
`expired_token` follows the decision-8 default for a rejected credential. Both
are recorded in `README.md`'s reference-gap notes.
