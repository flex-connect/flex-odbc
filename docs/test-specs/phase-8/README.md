# Data-source authentication (Phase 8)

Task: `8-auth-test-spec`. Branch: `feat/data-source-auth-test-spec`.
Frozen test contract for the coder; the architect owns this file.

There is no ODBC entrypoint and no SQL Server capture. `task-tester` is not
applicable: no baseline scenario, `REQUIRED_SCENARIOS` change, or replay
assertion exists. The oracle is the host tests named in the specs. ADR 0009
is the frozen design and is normative over any capture; there are no captures
for this phase. The Microsoft ODBC reference is normative for the connection
entrypoints and for the SQLSTATE meanings; RFC 6749 §2.3.1, RFC 7636,
RFC 8252, and OpenID Connect Discovery 1.0 are normative where ADR 0009 cites
them.

No `function-baselines.json` / `query-baselines.json` change, no
`REQUIRED_SCENARIOS` change, and no export-table change in this task. The proto
additions (`ConnectRequest.auth`, `auth_config`, hello bits) belong to the
coder's `8-auth-wire-static` slice; this task only freezes their tests.
`8-auth-bare-value-surface` later reduces `ApiKeyAuth` to `name` and `value`
and removes the `ApiKeyLocation` enum (`auth-wire.md` §2-§3).

## Scope and task split

| Task | Spec | Slice |
|---|---|---|
| `8-auth-wire-static` | `auth-wire.md` | Proto messages and hello bits, inference, bare credential values, Basic/UID-only/anonymous, bearer/API-key, auth-config exchange, redaction, mock and sample routing defaults |
| `8-auth-bare-value-surface` | `auth-wire.md`, ADR 0009 decisions 1-3, 5, 8, 9 | Bare credential values and removed file/env/placement keys; sidecar-owned API-key placement; docs only, no code |
| `8-auth-bare-value-impl` | `auth-wire.md` | Literal-only inference and material, proto reduction, removed-key rejection, mock/sample/test updates |
| `8-oauth-engine` | `oauth-flows.md` | OAuth2 config and presets, discovery, PKCE, token requests, cache, refresh, `HttpTransport` |
| `8-oauth-interactive` | `oauth-flows.md` | Browser launch, loopback callback, NOPROMPT and completion-mode policy |
| `8-oauth-host` | `oauth-flows.md` (the queue record's spec pointer is this README; the substantive contract is `oauth-flows.md` §6-§7; do not hand-edit the queue file) | `SQLConnect`/`SQLDriverConnect` wiring, auth-config merge, SQLSTATE mapping |
| `8-auth-docs-status` | — | Status, guides, deferred log; no tests |
| `8-oauth-device-code-contract` | `oauth-device-code.md` | RFC 8628 contract in ADR 0009 decisions 5-10; docs only, no code |
| `8-oauth-device-code` | `oauth-device-code.md` | Device authorization grant: key surface, device request/polling, presenter, cache, connect wiring |
| `8-oauth-ca-proxy-contract` | `oauth-flows.md`, ADR 0009 decisions 5, 6, 8, 10 | Superseded by `8-oauth-system-trust-contract` (CA half); proxy grammar carries forward |
| `8-oauth-system-trust-contract` | `oauth-flows.md`, ADR 0009 decisions 5, 6, 8, 10 | System-trust-only and proxy-only contract; docs only, no code |
| `8-oauth-proxy-fixture` | `oauth-flows.md` | Replacement proxy-only fixture and `IM001` supplied-CA-key cases; no code |
| `8-oauth-proxy` | `oauth-flows.md` | Proxy parsing and validation, supplied-CA-key rejection, transport policy, hermetic policy tests |
| `8-oauth-custom-scheme-contract` | `oauth-flows.md`, ADR 0009 decision 12 | Superseded and removed by `8-remove-oauth-custom-scheme` (owner decision 2026-12-17: desktop loopback is the only supported OAuth2 redirect) |
| `8-oauth-custom-scheme` | `oauth-flows.md` | Superseded and removed by `8-remove-oauth-custom-scheme` (owner decision 2026-12-17: desktop loopback is the only supported OAuth2 redirect) |
| `8-remove-oauth-custom-scheme` | `oauth-flows.md`, ADR 0009 decision 12 | Remove custom-scheme redirects: loopback-only `OAuth2RedirectUri`, custom-scheme `IM001`, remove the helper, pipe, and setup registration; docs and tests |
| `8-auth-cancel-connect-contract` | `cancel-connect.md`, ADR 0009 decision 11 | Cancel-during-connect contract: reference digest, `HY008` observable, advisory race, thread safety, `NOPROMPT`, sidecar fate; docs only, no code |
| `8-auth-cancel-connect` | `cancel-connect.md` | Host connect-in-progress cancel window, consent wake, and the named unit, ABI, and SDK-conformance tests |
| `8-oauth-refresh-contract` | `auth-refresh-wire.md`, ADR 0009 decision 6 | Reactive mid-session refresh contract: rejection signal, `refresh_auth` request/reply, capability bit, acquisition and one-retry rules, SQLSTATEs, cancel/deadline interaction; docs only, no code |
| `8-oauth-refresh-wire` | `auth-refresh-wire.md` | Proto entries, the host refresh-and-retry state machine, the mock modes, and the unit/SDK-conformance tests |
| `8-oauth-refresh-samples` | `auth-refresh-wire.md` | Rust/C#/Java sidecars accept, replace, reject, and zeroize the refreshed token; cross-implementation tests |
| `8-oauth-protected-cache-adr` | `oauth-token-cache.md`, ADR 0009 decision 6 | Protected persistent token-cache contract: DPAPI per-user file store, persisted fields, partition-key validation, eviction, `invalid_grant` deletion, in-memory fallback, threat model, test override; docs only, no code |
| `8-oauth-protected-cache` | `oauth-token-cache.md` | `ProtectedTokenStore` seam, DPAPI adapter, second-tier load/save/delete, and the hermetic seam tests |
| `8-oauth-sidecar-discovery-contract` | `oauth-flows.md`, `auth-wire.md`, ADR 0009 decisions 4, 6, 9 | Sidecar `discovery_url`/`device_authorization_endpoint`, explicit `OAuth2DiscoveryUrl`, precedence, issuer, SQLSTATEs, cache key, echo redaction; docs only, no code (explicit-key precedence superseded by `8-oauth-sidecar-config`) |
| `8-oauth-sidecar-discovery` | `oauth-flows.md` | Proto fields, key parsing, precedence, cache key, and redaction implementation |
| `8-oauth-token-response-fields-contract` | `oauth-flows.md`, `auth-wire.md`, ADR 0009 decisions 4, 6 | Optional `OAuth2Provider.token_response_fields` JSON-key map and expiry mode, precedence, validation, fail-closed `IM001`, fallbacks, and the named unit and SDK-conformance tests; docs only, no code (explicit-key precedence superseded by `8-oauth-sidecar-config`) |
| `8-oauth-token-response-fields` | `oauth-flows.md` | Proto field 9, effective-map parsing for every token response, expiry modes, mock-sidecar knobs, and the unit and SDK-conformance implementation |
| `8-oauth-sidecar-config` | `oauth-flows.md`, `auth-wire.md`, ADR 0009 decisions 1, 2, 4-6, 8, 10, 12 | Sidecar-authoritative OAuth2 provider configuration: additive `OAuth2Provider` fields 10-14 and enum additions, sidecar-owned key rejection, provider defaults and fail-closed validation, reserved cross-name token-response check, mock env vars, and named tests; docs only, no code |
| `8-oauth-integrated-auth` | `integrated-auth.md`, ADR 0011 decisions 1-5 and 7-10 | Integrated family: highest-precedence inference, `IntegratedAuth { allow_ui }`, `AUTH_METHOD_INTEGRATED`, `supports_integrated_auth`, the dual capability gate, the completion-mode policy, fail-closed certificate keys, mock outcome modes, three-sample routing, and host/ABI/SDK/sample tests; the certificate family stays deferred |
| `8-certificate-auth-spec` | `certificate-auth.md`, ADR 0011 decisions 1-4 and 6-10 | Certificate family contract: key grammar and the store/file split, incomplete/contradictory matrix, capability gate, auth-config merge, sidecar load outcomes, redaction, mock contract and synthetic fixtures, and the named host/ABI/SDK/sample tests; docs only, no code |
| `8-certificate-auth` | `certificate-auth.md` | `CertificateAuth` proto, host grammar validation and material, the capability gate, the auth-config merge, mock certificate outcomes, and three-sample routing |

## Normative sources and Reference digest

- ADR 0009: `docs/adr/0009-data-source-auth.md` (all twelve decisions).
- ADR 0011: `docs/adr/0011-data-source-integrated-auth.md` (all ten
  decisions; the certificate family is decisions 1-4 and 6-10).
- `SQLDriverConnect`: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- `SQLConnect`: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconnect-function?view=sql-server-ver17
- `SQLCancelHandle` (connection-handle cancel, another-thread path, `HY008`):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcancelhandle-function?view=sql-server-ver17
- Appendix A, ODBC error codes: https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/appendix-a-odbc-error-codes?view=sql-server-ver17
- RFC 6749 §2.3.1 (client password), §6 (refreshing an access token), RFC 7636
  (PKCE), RFC 8252 §7.1 (native apps, loopback redirect), OpenID Connect
  Discovery 1.0
  (`/.well-known/openid-configuration`). The ODBC reference is
  silent on mid-session credential refresh, so ADR 0009 decision 6 and
  `auth-refresh-wire.md` decide the reactive signal and retry rules.
- RFC 8628 (device authorization grant) for `device_code`, with the frozen
  surface, polling rules, presenter, and SQLSTATEs in `oauth-device-code.md`
  and ADR 0009 decisions 5-10. The ODBC reference is silent on the device
  flow, so ADR 0009 decides it.
- WinHTTP proxy and system-store TLS behavior for `OAuth2Proxy`:
  https://learn.microsoft.com/en-us/windows/win32/winhttp/winhttp-sessions-overview,
  https://learn.microsoft.com/en-us/windows/win32/api/winhttp/ns-winhttp-winhttp_proxy_info,
  and automatic detection/PAC resolution via
  https://learn.microsoft.com/en-us/windows/win32/api/winhttp/nf-winhttp-winhttpgetproxyforurl.
  ADR 0009 decisions 5-6 decide the host policy; the API reference settles
  only what the transport can express.

Verbatim from the pages above. Do not paraphrase.

### Returns

`SQLDriverConnect`:
> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_ERROR, SQL_INVALID_HANDLE, or SQL_STILL_EXECUTING.

`SQLConnect`:
> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_INVALID_HANDLE, or SQL_STILL_EXECUTING.

### Completion modes (`SQLDriverConnect`, Driver Guidelines)

> - SQL_DRIVER_PROMPT: The driver displays a dialog box, using the values from the connection string and system information (if any) as initial values. When the user exits the dialog box, the driver connects to the data source. It also constructs a connection string from the value of the **DSN** or **DRIVER** keyword in \***InConnectionString* and the information returned from the dialog box. It places this connection string in the \***OutConnectionString* buffer.
> - SQL_DRIVER_COMPLETE or SQL_DRIVER_COMPLETE_REQUIRED: If the connection string contains enough information, and that information is correct, the driver connects to the data source and copies \***InConnectionString* to \***OutConnectionString*. If any information is missing or incorrect, the driver takes the same actions as it does when *DriverCompletion* is SQL_DRIVER_PROMPT, except that if *DriverCompletion* is SQL_DRIVER_COMPLETE_REQUIRED, the driver disables the controls for any information not required to connect to the data source.
> - SQL_DRIVER_NOPROMPT: If the connection string contains enough information, the driver connects to the data source and copies \***InConnectionString* to \***OutConnectionString*. Otherwise, the driver returns SQL_ERROR for **SQLDriverConnect**.

### UID/PWD argument rules

`SQLDriverConnect` connection-string attribute table:

> | **UID** | A user ID. |
> | **PWD** | The password corresponding to the user ID, or an empty string if there is no password for the user ID (PWD=;). |

`SQLConnect` arguments:

> *UserName* [Input] User identifier.
> *Authentication* [Input] Authentication string (typically the password).

### SQLSTATE definitions

Appendix A names:

> | 08001 | Client unable to establish connection |
> | 28000 | Invalid authorization specification |
> | HY000 | General error |
> | HY008 | Operation canceled |
> | IM001 | Driver does not support this function |

`SQLDriverConnect` diagnostics, in context:

> | 08001 | Client unable to establish connection | The driver was unable to establish a connection with the data source. |
> | 28000 | Invalid authorization specification | Either the user identifier or the authorization string, or both, as specified in the connection string (*InConnectionString*), violated restrictions defined by the data source. |
> | HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the \***szMessageText* buffer describes the error and its cause. |
> | HY008 | Operation canceled | Asynchronous processing was enabled for the *ConnectionHandle*. The function was called, and before it completed execution, **SQLCancelHandle** was called on the *ConnectionHandle*, and then the **SQLDriverConnect** function was called again on the *ConnectionHandle*. Or, the **SQLDriverConnect** function was called, and before it completed execution, **SQLCancelHandle** was called on the *ConnectionHandle* from a different thread in a multithread application. |
> | IM001 | Driver does not support this function | (DM) The driver corresponding to the specified data source name does not support the function. |

`SQLConnect` diagnostics, in context:

> | 28000 | Invalid authorization specification | The value specified for the argument *UserName* or the value specified for the argument *Authentication* violated restrictions defined by the data source. |

Reference-gap notes (not conflicts; ADR 0009 decides explicitly):

- The reference defines `IM001` as a Driver Manager state and `HY008` as an
  asynchronous-cancellation state. ADR 0009 §8 reuses `IM001` for a host-side
  configuration defect (the same convention as ADR 0008 §5) and §7 uses
  `HY008` for an interactive-consent timeout. The specs follow ADR 0009.
- The reference returns `SQL_NO_DATA` when the user cancels a completion
  dialog: "If the user cancels a dialog box presented by the Driver Manager or
  the driver, **SQLDriverConnect** returns SQL_NO_DATA." ADR 0009 §7 maps a
  local cancellation to `HY008`; the specs follow ADR 0009.
- The reference defines `28000` as the data source rejecting the user
  identifier or authorization string. ADR 0009 §8 uses it for any credential
  the data source or sidecar rejects, including OAuth2 `access_denied`,
  `expired_token`, another device-flow OAuth error, a state/PKCE mismatch, and
  an `invalid_grant` with no permitted fallback.
- The reference has no device-flow function and is silent on RFC 8628.
  `oauth-device-code.md` and ADR 0009 decisions 5-10 decide the flow, and the
  SQLSTATE mapping above applies to it; `HY008` and `28000` keep the ADR 0009
  meanings described in the other notes.

## Credential-family precedence (ADR 0009 §1, verbatim)

There is **no `Authentication`, `AuthType`, `AuthMethod`, or `AuthMode`
selector**. The family is inferred from the family-specific keys present in the
completed connection string. Keys are ASCII case-insensitive and first
occurrence wins.

| Precedence | Family | Defining condition | Material |
|---|---|---|---|
| 1 | OAuth2 | any remaining host-side `OAuth2*` key (sidecar-owned provider keys are rejected before inference) | `OAuth2Auth` access token |
| 2 | API key | any of `ApiKey`, `ApiKeyName` | `ApiKeyAuth` |
| 3 | Bearer | `AccessToken` | `BearerAuth` |
| 4 | Basic | `UID` and `PWD` both present | `BasicAuth` |
| 5 | UID-only | `UID` present and `PWD` absent | `UidOnlyAuth` |
| 6 | Anonymous | no credential key | `AnonymousAuth` |

- The highest-precedence family whose defining condition is met is selected;
  lower-family keys are ignored and are not an error.
- A selected family with a missing or invalid required key is `IM001`; the host
  does **not** fall through to a lower family.
- `PWD` without `UID` is `IM001`. A `UID` with an empty `PWD` value is Basic
  with an empty password; an absent `PWD` key selects UID-only.
- `ApiKey` is the required API-key value; `ApiKeyName` is an optional
  parameter/header name. `ApiKeyName` alone is `IM001`, not anonymous.
- An empty value counts as absent for `ApiKey`, `ApiKeyName`, `AccessToken`,
  `OAuth2AccessToken`, and `OAuth2RefreshToken`; it does not count as absent
  for `UID`/`PWD`, `OAuth2ClientSecret`, or `OAuth2Proxy`.
- An unknown key, including a vendor `Authentication=...` key, is forwarded and
  does not select a family. A removed credential key is `IM001`, not unknown
  (see `auth-wire.md` §2).
- The sidecar is the admin-configured source of truth for OAuth2 provider and
  client configuration (owner decision 2026-12-17). Setting any sidecar-owned
  key (`OAuth2Preset`, `OAuth2Flow`, `OAuth2ClientId`, `OAuth2ClientAuth`,
  `OAuth2DiscoveryUrl`, `OAuth2Issuer`, `OAuth2AuthorizationEndpoint`,
  `OAuth2TokenEndpoint`, `OAuth2DeviceAuthorizationEndpoint`, `OAuth2Scope`,
  `OAuth2RedirectUri`, `OAuth2HttpTimeoutMs`, `OAuth2InteractiveTimeoutMs`) is
  `IM001` by presence, before inference, `auth_config`, or `connect`. Host-side
  keys that remain: `OAuth2ClientSecret`, `OAuth2AccessToken`,
  `OAuth2RefreshToken`, `OAuth2Proxy`, and `UID`.

## Consolidated SQLSTATE matrix (ADR 0009 §8, verbatim)

| Condition | SQLSTATE |
|---|---|
| Host auth configuration defect: missing required key, `PWD` without `UID`, a removed credential key (naming the replacement), a supplied `OAuth2CaFile`/`OAuth2CaCert` (naming the system store), any sidecar-owned `OAuth2*` provider key (presence only, before inference/`auth_config`/`connect`), an invalid `OAuth2Proxy` value or grammar, or an `https://` proxy | `IM001` |
| OAuth2 provider configuration defect: sidecar lacks `supports_auth_config` (including material-only, even with a literal `OAuth2AccessToken`), empty `methods` or absent `OAuth2Provider` for an OAuth2 selection, unknown `default_flow`/`client_auth`, default flow not in non-empty `flows`, unknown/`UNSPECIFIED` `flows` entry, non-https provider endpoint/`discovery_url`, invalid provider `redirect_uri` for authorization code, missing per-flow setting, `device_code` with `OAuth2ClientSecret`, invalid `token_response_fields` name, reserved cross-name, or unknown expiry mode, issuer mismatch | `IM001` |
| Sidecar lacks `supports_auth_material` for an inferred bearer, API-key, or OAuth2 family | `IM001` |
| Sidecar rejects the material at connect (family not accepted) | `28000` |
| Sidecar `AuthConfigResponse.success = false` | the reply's `sql_state` |
| Malformed `AuthConfigResponse` (including out-of-enum `methods`/`required`) or `AuthMaterial` | `HY000` |
| Auth-config exchange transport failure | `08001` |
| Data source rejects Basic, UID-only, anonymous, bearer, API key, or OAuth2 material | `28000` |
| OAuth2 `access_denied`, `expired_token`, another device-flow OAuth error, state/PKCE mismatch, `invalid_grant` with no permitted fallback | `28000` |
| OAuth2 token, discovery, or device authorization endpoint network or TLS failure, including a failure or 407 at the configured proxy and a certificate that does not chain to the system store | `08001` |
| Malformed OAuth2 HTTP or JSON response (including a device authorization response missing a required field), or a missing/non-Bearer token type | `HY000` |
| Interactive consent timeout or local cancellation | `HY008` |
| Browser launch or device-code presenter failure | `HY000` |
| Token rejected by the data source after connect | `28000` on that call |

`08001` is a connection-establishment failure; `08S01` stays reserved for the
transport layer (ADR 0002) and is not used for data-source authorization.
Mid-session token refresh is not a connection-establishment path: its
acquisition failures follow ADR 0009 decision 6 and surface `28000` on the
operation, not `08001`, as frozen in `auth-refresh-wire.md`.

## Shared test infrastructure contract

Both specs reference this section. The mock and sample changes belong to the
coder; the names below are frozen so the tests and the implementation agree.

### Mock sidecar auth modes (`test-harness/src/bin/mock_sidecar.rs`)

The default (`MOCK_SIDECAR_MODE` unset or `ok`) advertises
`supports_auth_material` without `supports_auth_config`; `auth-none` is the
no-bits mode for IM001 tests (see
`docs/test-specs/phase-10/mock-default-auth-material.md`). Auth modes add hello
bits, an `auth_config` reply, and connect validation; they follow the existing
single-mode fault-injection pattern.

| `MOCK_SIDECAR_MODE` | Hello bits | `auth_config` reply | `connect` |
|---|---|---|---|
| `auth-none` | neither | not sent | legacy connection-string path |
| `auth-material-only` | `supports_auth_material` | not sent | validates `auth` |
| `auth-config-only` | `supports_auth_config` | available; the host sends none | legacy path |
| `auth-both` | both | methods from `MOCK_SIDECAR_AUTH_METHODS` (default all six), `required` from `MOCK_SIDECAR_AUTH_REQUIRED` (default unspecified), provider from the `MOCK_SIDECAR_AUTH_OAUTH2_*` keys (present iff any is set) | validates `auth` |
| `auth-config-empty` | both | `methods` empty, `required` unspecified | validates `auth` |
| `auth-config-fail` | both | `success=false` with `MOCK_SIDECAR_SQLSTATE`/`MOCK_SIDECAR_MESSAGE` | not reached |
| `auth-config-malformed` | both | a well-formed envelope carrying an unrelated body | not reached |
| `auth-config-hang` | both | reads `auth_config`, never replies (host deadline → `08001`) | not reached |
| `auth-reject` | both | methods list is advisory | returns `28000` |
| `auth-record` | both | accepts all | records the received material |

The material bit alone permits `ConnectRequest.auth` (no `auth_config`); the
config bit alone is ignored; both bits enable the full path (`auth_config`,
then `auth`).

- `MOCK_SIDECAR_AUTH_METHODS` is a comma list of `anonymous`, `basic`,
  `uid_only`, `bearer`, `api_key`, `oauth2`; an unrecognized token is emitted
  as an out-of-enum value for the malformed-reply `HY000` case.
- `MOCK_SIDECAR_AUTH_REQUIRED` is one family name or empty; an unrecognized
  value is emitted out-of-enum for the malformed-reply `HY000` case.
- `MOCK_SIDECAR_AUTH_OAUTH2_ISSUER`, `_DISCOVERY_URL`,
  `_AUTHORIZATION_ENDPOINT`, `_TOKEN_ENDPOINT`,
  `_DEVICE_AUTHORIZATION_ENDPOINT`, `_SCOPE`, `_CLIENT_ID` populate
  `OAuth2Provider`; empty means unset. The `OAuth2Provider` message is present
  iff at least one `MOCK_SIDECAR_AUTH_OAUTH2_*` variable is set; with none set
  it is absent (an OAuth2 selection is then `IM001`).
- `MOCK_SIDECAR_AUTH_OAUTH2_FLOW` (`authorization_code` default,
  `client_credentials`, `device_code`, `unspecified`, or any other value
  emitted as an out-of-enum `default_flow`), `_FLOWS` (comma list of flow
  names; `unspecified` or an unrecognized token is emitted as an out-of-enum
  entry), `_CLIENT_AUTH` (`basic` default, `post`, `unspecified`, or any other
  value emitted as an out-of-enum `client_auth`), `_REDIRECT_URI`,
  `_HTTP_TIMEOUT_MS`, and `_INTERACTIVE_TIMEOUT_MS` (decimal `u64`, default 0)
  populate the additive provider fields 10-14.
- `MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_ACCESS_TOKEN`, `_TOKEN_TYPE`,
  `_EXPIRES_IN`, `_REFRESH_TOKEN`, `_SCOPE`, and `_EXPIRY_MODE` populate
  `OAuth2Provider.token_response_fields`; empty means unset (the RFC 6749
  default), and `_EXPIRY_MODE` is `relative_seconds` (default),
  `absolute_unix_seconds`, or an unrecognized value that is emitted as an
  unknown enum value for the invalid-map `IM001` case.
- `MOCK_SIDECAR_AUTH_REJECT_FAMILY` names one family or `*` to reject at
  `connect` with `28000`.
- `MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE` (with `MOCK_SIDECAR_MESSAGE`):
  after an auth mode accepts `connect`, the next data operation fails with that
  SQLSTATE. Used to model a token rejected after the connection is established
  (`28000`).
- `MOCK_SIDECAR_REPORT` keeps the existing `request <name>` lines (including
  `request connect`) and adds `request auth_config` and `auth <kind>` (plus
  `auth api_key <name>`). It records request names and non-secret material
  fields only; it never records a password, token, API-key value, client
  secret, refresh token, or `code_verifier`.
- The mock applies an API key under the received `name`, or its own default
  header name `X-Api-Key` when the name is empty. The mock chooses the
  placement; the host sends no location.
- The mock validates a received `AuthMaterial`: exactly one kind, required
  fields non-empty (`ApiKey.value` required, `ApiKey.name` optional),
  `token_type` equal to `Bearer` case-insensitively; a violation is `HY000`.
  This catches a host wire-shape regression.

Mid-session refresh adds the `auth-refresh-*` mock modes frozen in
`auth-refresh-wire.md`. They advertise `supports_auth_refresh`, replace the held
token on a valid `refresh_auth`, record `request refresh_auth` without the token
value, and can reject, malform, hang, or keep rejecting to prove the one-retry
bound and the capability gate.

### Mock OIDC server modes

The default gate's mock OIDC server is the in-process `ScriptedTransport` in
`sdk/src/oauth/http.rs` (unit and SDK-conformance tests share it):

- It binds no port, opens no socket, and installs no trust root. No external
  network.
- Serves `/.well-known/openid-configuration` and a token endpoint from fixed
  fixtures; records `grant_type`, `client_id`, `scope`, `state`, the presence
  of `code_verifier`, and the request's `HttpPolicy` without recording token
  values or trust material.
- Discovery modes: `success`, `issuer-mismatch`, `missing-token-endpoint`,
  `non-https-endpoint`, `malformed-discovery`, `discovery-http-error`,
  `untrusted-certificate` (a scripted transport error equivalent to a server
  certificate the system store does not trust).
- Token modes: `success` (`access_token`, `token_type=Bearer`, optional
  `expires_in` and `refresh_token`), `invalid_grant`, `access_denied`,
  `non-bearer-type`, `malformed-token`, `timeout` (beyond the provider
  `http_timeout_ms`), `rotated-refresh` (the first refresh returns a new
  `refresh_token`), `renamed-fields` (`TokenMode::RenamedFields`: the reply
  keys come from the configured `token_response_fields` map).
- A real HTTPS listener with a provisioned test CA is the GH-runner-only tier
  under Determinism rules; it is not part of the default gate.

### `HttpTransport` and `BrowserLauncher` seams

- `HttpTransport` exposes `get_json(url, policy, timeout)` and
  `post_form(request, policy, timeout)` returning status, headers, and body.
  `policy` is `HttpPolicy { tls: System, proxy: System | None | Explicit }`;
  there is no custom-root, insecure, or plaintext variant. Production
  validates against the Windows system trust store and applies the
  `OAuth2Proxy` selection (system, direct, or explicit `http`) under ADR 0009
  decisions 5-6. Tests inject a scripted transport or point at the mock OIDC
  server; `ScriptedTransport` records the policy as `System` TLS and
  system/none/explicit proxy, never trust material.
- `BrowserLauncher` exposes `launch(url)`. Production opens the system browser.
  The test launcher records the URL, extracts `state`/`code_challenge`/
  `redirect_uri`, and drives exactly one loopback callback; a failing launcher
  returns an error. No real browser is opened.
- Both are test-only constructor parameters.
- Time is a parameter to the cache/refresh API (a `now` argument or test
  clock), so expiry and refresh tests never sleep.

### `ProtectedTokenStore` seam

- `ProtectedTokenStore` exposes `load(key, now)`, `save(key, entry, now)`, and
  `delete(key)`. Every method is best-effort: a read failure is a cache miss,
  and a write or delete failure is a no-op the caller ignores. Persistence
  never fails a connect. `CacheKey` keeps the non-secret flow beside its
  digest so the store can validate the payload, and `now` is the same injected
  Unix-seconds clock the in-memory tier uses.
- Production uses the DPAPI per-user file adapter (ADR 0009 decision 6) under
  `FLEX_ODBC_OAUTH_CACHE_ROOT` when set and `%LOCALAPPDATA%` otherwise. Tests
  inject an in-memory scripted store with per-operation fault injection; the
  default gate points the override at a throwaway directory.
- The seam receives the `CacheKey` and the entry fields named in decision 6;
  it never receives the client secret, `code_verifier`, `state`, or an
  in-flight `device_code`. `now` is Unix seconds, so the 30-day cap and token
  expiry are tested without sleeping.

### Redaction assertions

- `Secret<T>` `Debug` is `Secret(***)`; there is no `Display`.
- A diagnostic names the key that failed and never the value.
- A unique sentinel secret must not appear in `MOCK_SIDECAR_REPORT`, the mock
  sidecar's stderr, any `SQLGetDiagRec` text, or `OAuth2Config`'s `Debug`.
- The OAuth2 HTTP client logs only the endpoint host, HTTP status, and OAuth
  `error` code; it never logs `Authorization`, bodies, `code`,
  `code_verifier`, `state`, tokens, `id_token`, `client_secret`, an API key, or
  a password.

### Determinism rules

- No real network and no real TLS in the default gate; the in-process
  `ScriptedTransport` binds no port and the harness installs no trust root. A
  real HTTPS listener and a provisioned test CA are a GH-runner-only tier
  (ADR 0009 decision 10; `docs/archive/deferred.md`). The trust and proxy policy is
  asserted at the seam: TLS is always `System`, and the proxy is
  system/none/explicit.
- No real browser; only the `BrowserLauncher` seam.
- Ephemeral ports only; a test that fixes a redirect port does so explicitly
  through the provider `redirect_uri`.
- Bounded waits: hang and timeout cases use short settings
  (`ipc.timeout.ms`, provider `http_timeout_ms`, provider
  `interactive_timeout_ms`) so the 2 s test bound is achievable; no wall-clock
  sleeps for token expiry.
- Tests that mutate `FLEX_ODBC_CONFIG`, `FLEX_ODBC_OAUTH_CACHE_ROOT`,
  `MOCK_SIDECAR_*`, or process-global caches run with `--test-threads=1`.

## Secret and redaction rules

From ADR 0009 §9:

- All secret material is held behind `Secret<T>`; `AuthMaterial` construction
  uses it. The proto message cannot zeroize, so the host drops it promptly
  after send and the sidecar drops it after use (best effort).
- Diagnostics name the key and never the value. A rejected credential
  is reported by category ("authentication failed"), with the OAuth `error`
  code when the authorization server supplied one, never the raw body.
- The connection string is forwarded unchanged; neither the host nor the
  sidecar logs it, and no wire trace may print it. Any trace facility redacts
  `PWD`, `OAuth2ClientSecret`, `OAuth2AccessToken`, `OAuth2RefreshToken`,
  `AccessToken`, and `ApiKey`.
- `OAuth2AccessToken`, `OAuth2RefreshToken`, and `OAuth2ClientSecret` never
  appear in diagnostics, trace output, `Debug`, any recorded or logged HTTP
  body, or the `SQLDriverConnect` output string.
- `OutConnectionString` redacts each supplied `OAuth2AccessToken`,
  `OAuth2RefreshToken`, and `OAuth2ClientSecret` value to `***`, even when the
  application supplied it. For every other secret it echoes a value only when
  the application supplied it and never adds one the application did not
  supply. `PWD` echo behavior is unchanged, and the echo is never logged.
- When the incoming connection string contains `SAVEFILE`, the echo instead
  omits `PWD`, `OAuth2ClientSecret`, `OAuth2AccessToken`,
  `OAuth2RefreshToken`, `ApiKey`, `AccessToken`, and every keyword the
  resolved driver's setup schema marks secret, removing the key, value, and
  separator rather than replacing the value with `***`. `DRIVER`, `UID`,
  `DSN`, `SAVEFILE`, and non-secret keywords remain so the Driver Manager can
  write a usable file data source. The schema is a driver-key registry read
  with no sidecar spawn and no DSN resolution, and a missing or unreadable
  schema never relaxes the reserved-key omission (ADR 0014 decision 5).
- Token cache entries and the `code_verifier` are zeroized when dropped.

## Deferred items (ADR 0009 §10, one line each)

- Vendor OAuth2 presets in the host; v1 metadata comes only from sidecar
  auth-config (owner decision 2026-12-17; explicit provider keys are rejected
  `IM001`).
- Save-password, DSN secret persistence, and encrypted client-secret storage.
  The persistent protected token cache is frozen by ADR 0009 decision 6
  (**Persistent cache (protected store)**) and `oauth-token-cache.md`;
  `8-oauth-protected-cache` implements it.
- Proactive mid-session token refresh near expiry. The reactive rejected-token
  path is frozen in ADR 0009 decision 6 and `auth-refresh-wire.md`; the lane-1
  tasks `8-oauth-refresh-wire` and `8-oauth-refresh-samples` implement it.
- JWT bearer grant, token exchange, DPoP/token binding, and OAuth2 over
  mutual TLS to the data source are explicitly not supported and won't be done
  (owner decision 2026-12-24). The device authorization grant contract is
  frozen in `oauth-device-code.md` and is implemented by the follow-up
  `8-oauth-device-code`.
- Certificate-based data-source authentication (ADR 0011 accepted 2026-12-11;
  the integrated half landed in `8-oauth-integrated-auth`; the certificate half
  is contract-frozen in `certificate-auth.md` and is implemented by
  `8-certificate-auth`).
- Encrypted client secrets, Windows Credential Manager, and certificate-store
  selection.
- OAuth2 proxy authentication and proxy-credential storage; the frozen proxy
  contract supports `system`, `none`, and an unauthenticated explicit `http`
  proxy only. An `https://` proxy is deferred and is `IM001`.
- External PEM OAuth2 trust roots; the Windows system trust store is the only
  source, and a supplied `OAuth2CaFile`/`OAuth2CaCert` is `IM001`.
- A real TLS OAuth2 test in the default gate; the hermetic gate uses
  `ScriptedTransport`, and a GH-runner-only tier provisions a test CA.
- A discovery-metadata TTL is frozen by ADR 0009 decision 6 (**Discovery
  cache**) and `oauth-flows.md`; `8-oauth-discovery-ttl` implements it.
- Sidecar-driven OAuth2 discovery is contract-frozen by
  `8-oauth-sidecar-discovery-contract` and implemented by
  `8-oauth-sidecar-discovery`; `8-oauth-sidecar-config` makes the sidecar
  provider the only discovery source (explicit `OAuth2DiscoveryUrl`/`OAuth2Issuer`
  are `IM001`).
- Sidecar-supplied token-response field names and the expiry mode are
  contract-frozen in ADR 0009 decision 4 (**Sidecar-supplied token-response
  field names**) and `oauth-flows.md`/`auth-wire.md`; `8-oauth-token-response-fields`
  implements it. `8-oauth-sidecar-config` makes the sidecar map the only source
  and adds the reserved cross-name check (G6-2).
- Explicit connection-string/DSN OAuth2 provider keys overriding sidecar
  metadata are resolved by `8-oauth-sidecar-config` (owner decision 2026-12-17):
  the sidecar is authoritative and those keys are `IM001`.
- Cancel-during-connect is frozen by ADR 0009 decision 11 and
  `cancel-connect.md`; `8-auth-cancel-connect` implements it. Until then the
  consent wait uses only the provider `interactive_timeout_ms`.
- Authorization policy (which principal may use which DSN) and audit logging;
  sidecar-owned.

## Definition of done for the coder

- Unit tests in `sdk/src/**` for inference, secret resolution, wire
  construction, capability negotiation, config validation, PKCE, discovery,
  cache, refresh, and the interactive listener.
- Unit and SDK-conformance tests for the proxy key and the transport policy:
  the proxy grammar, supplied-CA-key rejection, the recorded policy on every
  request, and the `IM001`/`08001` mapping. Real TLS is a GH-runner-only tier;
  the default gate stays hermetic.
- Loopback-only redirect: the provider `redirect_uri` accepts only `http` on a
  loopback host (`127.0.0.1`, `[::1]`, `localhost`), with no query or fragment
  and a path defaulting to `/callback`; a custom-scheme redirect is `IM001` for
  the authorization-code flow, and `client_credentials` and `device_code`
  ignore `redirect_uri`. The connection-string `OAuth2RedirectUri` key is
  sidecar-owned and `IM001`.
- Sidecar-authoritative OAuth2 provider configuration: the host reads provider
  settings only from `AuthConfigResponse.oauth2`, rejects sidecar-owned keys
  before inference, validates every provided provider value fail-closed, and
  requires both `supports_auth_material` and `supports_auth_config` for OAuth2.
- ABI tests in `sdk/abi-tests/tests/` that load the DLL and assert return codes
  and SQLSTATEs through `SQLConnect`/`SQLDriverConnect` and `SQLGetDiagRec`.
- SDK conformance tests in `test-harness/tests/` against the mock sidecar and
  the mock OIDC server, including the connect-wiring cases.
- Mock sidecar auth modes and the three samples' routing defaults implemented
  as frozen above.
- Every test named in `auth-wire.md` and `oauth-flows.md` exists and passes.
- Gate (PowerShell): `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `.\scripts\test.ps1`, plus `--test-threads=1` for config/environment tests.
  If the coder feature-gates the OAuth2 engine, also run that feature's tests
  and clippy; the default build must still compile and stay green.
- No `test-data/expected/*` edit, baseline change, or `REQUIRED_SCENARIOS`
  change.
