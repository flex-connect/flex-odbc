# Static data-source authentication wire and host policy (Phase 8)

Task: `8-auth-wire-static`, amended by `8-auth-bare-value-surface`,
`8-oauth-sidecar-discovery-contract`, `8-oauth-token-response-fields-contract`,
and `8-oauth-sidecar-config` (owner decision 2026-12-17: the sidecar is the
admin-configured source of truth for OAuth2 provider and client
configuration). Branch: `feat/data-source-auth-wire-static`. Frozen contract
for the coder; the architect owns this file.

This spec is the source of truth for `8-auth-bare-value-impl`; where the queue
record's summary differs (for example on `ApiKeyName` or the `ApiKeyAuth`
fields), this spec wins.

Normative sources: ADR 0009 decisions 1-4 and 9 (frozen design), the Reference
digest and shared contract in `README.md`, and the ODBC reference pages cited
there. There is no SQL Server capture. OAuth2 acquisition, discovery, cache,
refresh, and the interactive flow are `oauth-flows.md`; this slice stops at
building and forwarding the material and at the auth-config exchange.

## Scope

- In scope: proto `AuthMaterial`/`ConnectRequest.auth = 3`, the hello
  capability bits, `auth_config` request/reply, host inference and precedence,
  bare credential values, Basic/UID-only/anonymous, bearer/API-key material,
  the auth-config provider authority and validation, redaction, and the mock
  and sample routing defaults.
- Out of scope: OAuth2 config validation, discovery, PKCE, token requests,
  cache, refresh, browser/loopback consent, and the connect-entrypoint
  completion-mode policy (all `oauth-flows.md`).

## Frozen design

### 1. Inference and precedence (ADR 0009 §1)

The family is inferred from the completed connection string: the application's
string plus DSN values plus the `SQLConnect` `UID`/`PWD` arguments (ADR 0005
§6). Keys are ASCII case-insensitive; the first occurrence wins. The precedence
table is verbatim in `README.md`.

- Highest-precedence family whose defining condition is met wins. Lower-family
  keys are ignored, not an error.
- The API-key family is selected by a non-empty `ApiKey` or by a non-empty
  `ApiKeyName`; `ApiKey` is the required value. `ApiKeyName` alone is
  `IM001`, not anonymous.
- The Bearer family is selected by a non-empty `AccessToken`.
- A selected family with a missing or invalid required key is `IM001`; no
  fall-through to a lower family.
- `PWD` without `UID` is `IM001`.
- A `UID` with an empty `PWD` value is Basic with an empty password; an absent
  `PWD` key is UID-only.
- An empty value counts as absent for `ApiKey`, `ApiKeyName`, `AccessToken`,
  `OAuth2AccessToken`, and `OAuth2RefreshToken`, but not for `UID`/`PWD`. It
  also does not count as absent for `OAuth2ClientSecret` or `OAuth2Proxy`:
  their presence selects OAuth2, an empty secret is a missing secret for a
  flow that requires one, and an empty proxy means `system`.
- An unknown or vendor key (for example `Authentication=...`) is forwarded
  unchanged and selects no family. A **removed** credential key is not
  unknown: it is `IM001` (see §2). A **sidecar-owned** OAuth2 provider key is
  also `IM001` before inference (see §2). An unknown key with an `OAuth2`
  prefix is not sidecar-owned; it is forwarded and still selects OAuth2 by
  presence.
- Inference runs before the auth-config exchange, so the host knows the family
  it would use. For OAuth2, the sidecar's provider metadata is authoritative
  (§4); the host does not merge connection-string provider keys with it.

### 2. Bare credential values and removed keys (ADR 0009 §2)

The host carries bare per-connection values. It does not read credential
files or environment variables, and it does not choose API-key placement.

| Key | Family | Required | Meaning |
|---|---|---|---|
| `ApiKey` | API key | yes | the secret value |
| `ApiKeyName` | API key | no | the parameter/header name; empty counts as absent |
| `AccessToken` | Bearer | yes | the bearer token value |
| `OAuth2AccessToken` | OAuth2 | no | a literal pre-acquired access token |
| `OAuth2RefreshToken` | OAuth2 | no | a literal pre-acquired refresh token |

- `ApiKeyName` is not placement policy. The sidecar applies the supplied name,
  or its configured default when the name is absent or empty, and owns
  whether the key is a header or a query parameter. The host sends no
  location.
- Bearer material is sent as `Authorization: Bearer <token>`; an API key is
  applied by the sidecar under the supplied or default name. Basic is the
  data source's native user/password mechanism; UID-only supplies the user
  without a password. The host contract is the family and the bare values.
- A literal secret is normal; it is still never logged.

**Removed keys.** The completed connection string is scanned before
inference. Any of these keys, by presence (case-insensitive, even with an
empty value), is `IM001` and names the replacement:

| Removed key | Replacement / action |
|---|---|
| `ApiKeyFile`, `ApiKeyEnv` | `ApiKey` (literal value) |
| `ApiKeyLocation` | none; the sidecar owns header/query placement |
| `BearerToken` | `AccessToken` |
| `BearerTokenFile`, `BearerTokenEnv` | `AccessToken` (literal value) |
| `OAuth2AccessTokenFile`, `OAuth2AccessTokenEnv` | `OAuth2AccessToken` (literal value) |
| `OAuth2RefreshTokenFile`, `OAuth2RefreshTokenEnv` | `OAuth2RefreshToken` (literal value) |
| `OAuth2CaFile`, `OAuth2CaCert` | none; the Windows system trust store is the only trust source |

- The error fires even when a valid replacement key is also present: a stale
  DSN must not silently authenticate with a value the application did not
  intend.
- The diagnostic contains the removed key and the replacement name (or, for
  `ApiKeyLocation`, states that the sidecar owns placement; for the CA keys,
  names the system store). Tests assert `IM001` plus a message substring naming
  both; never pin full prose.
- `ApiKeyName` and `AccessToken` are valid keys, not removed ones.

**Sidecar-owned OAuth2 provider keys.** The owner decision of 2026-12-17 makes
the sidecar the admin-configured source of truth for OAuth2 provider and
client configuration. Any of these keys, by presence (case-insensitive, even
with an empty value), is `IM001` before inference, the auth-config exchange,
and `connect`:

`OAuth2Preset`, `OAuth2Flow`, `OAuth2ClientId`, `OAuth2ClientAuth`,
`OAuth2DiscoveryUrl`, `OAuth2Issuer`, `OAuth2AuthorizationEndpoint`,
`OAuth2TokenEndpoint`, `OAuth2DeviceAuthorizationEndpoint`, `OAuth2Scope`,
`OAuth2RedirectUri`, `OAuth2HttpTimeoutMs`, `OAuth2InteractiveTimeoutMs`.

- There is no override and no fallback to the sidecar's value; the error fires
  even when a valid host-side key is also present.
- The diagnostic names the key and says the sidecar owns OAuth2 provider
  configuration; it never includes the value.
- Removed keys are checked first: when a removed key and a sidecar-owned key
  are both present, the removed key's replacement diagnostic is reported.
- The remaining host-side OAuth2 keys are `OAuth2ClientSecret`,
  `OAuth2AccessToken`, `OAuth2RefreshToken`, and `OAuth2Proxy` (plus `UID`).
  A client secret, access token, refresh token, or proxy is never taken from
  the sidecar.

### 3. `AuthMaterial` and `ConnectRequest.auth` (ADR 0009 §3)

```proto
message ConnectRequest {
    string connection_string = 1;
    uint64 connection_id = 2;
    AuthMaterial auth = 3;          // new
}

message AuthMaterial {
    oneof kind {
        AnonymousAuth anonymous = 1;
        BasicAuth basic = 2;
        UidOnlyAuth uid_only = 3;
        BearerAuth bearer = 4;
        ApiKeyAuth api_key = 5;
        OAuth2Auth oauth2 = 6;
    }
}
message AnonymousAuth {}
message BasicAuth { string user = 1; string password = 2; }
message UidOnlyAuth { string user = 1; }
message BearerAuth { string token = 1; }
message ApiKeyAuth {
    string name = 1;            // optional; empty means the sidecar default
    string value = 2;           // required secret
}
message OAuth2Auth {
    string access_token = 1;
    string token_type = 2;          // "Bearer"
    int64 expires_at_unix_seconds = 3; // 0 = unknown
    string scope = 4;
    string issuer = 5;
}
```

- When `auth` is present it is authoritative: the sidecar uses it and must not
  parse credential keys out of `connection_string`. Structured authentication
  is mandatory: there is no legacy connection-string credential path. `auth` is
  absent only for the UID-only/anonymous carve-out (no secret) or when a
  sidecar lacks `supports_auth_material` (material families then fail `IM001`
  before `connect`); the sidecar never parses a credential key out of the
  string.
- Exactly one `kind` is set. A missing kind, an empty required field, or a
  `token_type` other than `Bearer` (case-insensitive) is a protocol error
  (`SQL_ERROR`/`HY000`). Required non-empty fields are `Basic.user`,
  `UidOnly.user`, `Bearer.token`, `ApiKey.value`, `OAuth2.access_token`, and
  `OAuth2.token_type`; `Basic.password` and `ApiKey.name` may be empty (ADR
  0009 §1-§2). This enumeration is frozen in "Resolved decisions".
- Material is per connection, sent once on `connect`; the sidecar holds only
  what the connection needs and zeroizes it on disconnect or free.
- Refresh tokens, client secrets, and `code_verifier` values never cross the
  wire. The sidecar receives one access token with its expiry.
- `OAuth2Auth.scope` and `.issuer` come from the sidecar provider/effective
  configuration (the provider `default_scope` or the token response's scope,
  and the effective issuer); there is no connection-string `OAuth2Scope` or
  `OAuth2Issuer` key.
- The connection string is forwarded redacted by `wire_connection_string` (all
  seven secret keys dropped) on `auth_config`, `connect`, and `browse_connect`
  and is never logged; `BrowseConnectRequest.auth = 3` carries browse
  credentials authoritatively (ADR 0009 decision 3).

### 4. Auth-config exchange and capability negotiation (ADR 0009 §4)

Pre-connect, after `alloc_connect` and before `connect`, once per connect.

```proto
message HelloRequest {
    // existing fields 1-3
    bool supports_auth_material = 4;   // host can send ConnectRequest.auth
    bool supports_auth_config = 5;     // host can send auth_config
}
message HelloResponse {
    // existing fields 1-3
    bool supports_auth_material = 4;   // sidecar understands ConnectRequest.auth
    bool supports_auth_config = 5;     // sidecar understands auth_config
}
```

- The full structured path (`auth_config`, then `auth`) requires both bits.
  `ConnectRequest.auth` is gated by `supports_auth_material` alone, so a
  material-only sidecar receives `auth` and no `auth_config`. The config bit
  alone is ignored and sends nothing. The host sends `auth_config` only when
  both bits are advertised.
- The OAuth2 family requires **both** bits: a sidecar that does not advertise
  `supports_auth_config` (including a material-only sidecar) is `IM001` for
  any OAuth2 family, even with a literal `OAuth2AccessToken`.
- A sidecar with neither bit has no legacy path: an inferred Basic, bearer,
  API-key, OAuth2, integrated, or certificate family fails `IM001` before
  `auth_config` or `connect`, so no credential-bearing frame is sent (Decision
  8's `IM001` reuse). Only the UID-only and anonymous carve-out still
  connects: neither carries a secret, `auth` is omitted, and `UID` stays in the
  redacted string.
- `AuthConfigRequest` carries `connection_id` and the redacted connection
  string (`wire_connection_string`, all seven secret keys dropped); it carries
  no secret field and must not be logged.

```proto
message AuthConfigRequest {
    uint64 connection_id = 1;
    string connection_string = 2;
}
message AuthConfigResponse {
    bool success = 1;
    string sql_state = 2;
    string error_message = 3;
    repeated AuthMethod methods = 4;   // accepted families
    AuthMethod required = 5;           // AUTH_METHOD_UNSPECIFIED = none
    OAuth2Provider oauth2 = 6;
}
enum AuthMethod {
    AUTH_METHOD_UNSPECIFIED = 0;
    AUTH_METHOD_ANONYMOUS = 1;
    AUTH_METHOD_BASIC = 2;
    AUTH_METHOD_UID_ONLY = 3;
    AUTH_METHOD_BEARER = 4;
    AUTH_METHOD_API_KEY = 5;
    AUTH_METHOD_OAUTH2 = 6;
}
message OAuth2Provider {
    string issuer = 1;
    string authorization_endpoint = 2;
    string token_endpoint = 3;
    string default_scope = 4;              // full space-delimited string
    string default_client_id = 5;          // public client id, never a secret
    repeated OAuth2Flow flows = 6;
    string discovery_url = 7;              // exact discovery document URL
    string device_authorization_endpoint = 8; // RFC 8628 device endpoint
    OAuth2TokenResponseFields token_response_fields = 9; // JSON key names + expiry mode
    OAuth2Flow default_flow = 10;          // UNSPECIFIED = AUTHORIZATION_CODE
    OAuth2ClientAuth client_auth = 11;     // UNSPECIFIED = BASIC
    string redirect_uri = 12;              // loopback redirect for authorization_code
    uint64 http_timeout_ms = 13;           // 0 = 30000
    uint64 interactive_timeout_ms = 14;    // 0 = 300000
}
enum OAuth2Flow {
    OAUTH2_FLOW_UNSPECIFIED = 0;
    OAUTH2_FLOW_AUTHORIZATION_CODE = 1;
    OAUTH2_FLOW_CLIENT_CREDENTIALS = 2;
    OAUTH2_FLOW_DEVICE_CODE = 3;
}
enum OAuth2ClientAuth {
    OAUTH2_CLIENT_AUTH_UNSPECIFIED = 0;   // BASIC
    OAUTH2_CLIENT_AUTH_BASIC = 1;         // HTTP Basic at the token endpoint
    OAUTH2_CLIENT_AUTH_POST = 2;          // client_secret_post form fields
}
message OAuth2TokenResponseFields {
    string access_token = 1;     // default "access_token"
    string token_type = 2;       // default "token_type"
    string expires_in = 3;       // default "expires_in"
    string refresh_token = 4;    // default "refresh_token"
    string scope = 5;            // default "scope"
    OAuth2ExpiryMode expiry_mode = 6; // default RELATIVE_SECONDS
}
enum OAuth2ExpiryMode {
    OAUTH2_EXPIRY_MODE_UNSPECIFIED = 0;            // relative seconds
    OAUTH2_EXPIRY_MODE_RELATIVE_SECONDS = 1;       // expires_in is a duration
    OAUTH2_EXPIRY_MODE_ABSOLUTE_UNIX_SECONDS = 2;  // expires_in is a Unix time
}
```

- `OAuth2Provider` fields 7-14 (`discovery_url`, `device_authorization_endpoint`,
  `token_response_fields`, `default_flow`, `client_auth`, `redirect_uri`,
  `http_timeout_ms`, `interactive_timeout_ms`) and the `OAUTH2_FLOW_DEVICE_CODE`
  and `OAuth2ClientAuth` enum additions are optional, wire-compatible additions
  with no wire version bump (`PROTOCOL_VERSION` stays 1). The host reads them
  only when the sidecar advertises `supports_auth_config`; an older sidecar
  leaves them unset, and an OAuth2 connect against a sidecar without
  `supports_auth_config` (or without an `oauth2` message) is `IM001`.
  `default_scope` (field 4) stays the full space-delimited scope string; there
  is no repeated-scopes field in v1.
- Provider defaults and validation: `default_flow` `UNSPECIFIED` means
  `AUTHORIZATION_CODE`; `client_auth` `UNSPECIFIED` means `BASIC`; an empty
  `redirect_uri` means `http://127.0.0.1:<ephemeral>/callback` for
  authorization code; zero `http_timeout_ms`/`interactive_timeout_ms` mean
  30000/300000. Every `flows` entry must be a known concrete `OAuth2Flow` value
  (`AUTHORIZATION_CODE`, `CLIENT_CREDENTIALS`, `DEVICE_CODE`); an unknown or
  `OAUTH2_FLOW_UNSPECIFIED` entry is `IM001`; when `flows` is non-empty, the
  effective default flow must be listed, else `IM001`; empty means no
  restriction. A non-empty `redirect_uri` is validated only for authorization
  code (loopback `http`, no query/fragment, path defaulting to `/callback`);
  it is ignored (not validated) for client_credentials and device_code. A
  non-https `discovery_url` or provider endpoint is `IM001` when non-empty; the
  provider `issuer` is not an endpoint and keeps the existing issuer rules. An
  unknown `default_flow` or `client_auth` enum value is `IM001`. A malformed
  reply enum in `methods` or `required` is `HY000`.
- `OAuth2Provider.token_response_fields` (field 9) names the JSON keys of every
  token response the host parses — the authorization-code exchange, client
  credentials, the refresh grant, and the device-code poll — plus the expiry
  mode. An absent or empty name defaults to the RFC 6749 §5.1 name
  (`access_token`, `token_type`, `expires_in`, `refresh_token`, `scope`);
  `OAUTH2_EXPIRY_MODE_UNSPECIFIED` and `RELATIVE_SECONDS` both mean relative
  seconds.
- Token-response field precedence: the sidecar map is the only source; there is
  no connection-string key for these names. The application's literal
  `OAuth2AccessToken`/`OAuth2RefreshToken` pass-through is unchanged and parses
  no response. The map names JSON keys only; the sidecar never supplies an
  access token, refresh token, client secret, or scope value.
- Token-response field validation: a non-empty name is 1-128 UTF-8 bytes and
  contains no C0 control character (U+0000-U+001F) or DEL (U+007F). The five
  effective names are distinct and none is `error`, which is reserved for the
  OAuth error object. An effective name may not reuse another slot's reserved
  RFC 6749 default name (`access_token`, `token_type`, `expires_in`,
  `refresh_token`, `scope`), so the host can never read the IdP's
  `refresh_token` as the access token or otherwise cross-map slots; for
  example, `access_token="refresh_token"` is `IM001`. An invalid name, a
  reserved cross-name, or an unknown expiry-mode value is `IM001` before any
  token request; it is validated whenever the sidecar provider is consumed,
  even when a literal access token means no response is parsed (the same
  fail-closed rule as `discovery_url`). Diagnostics name the field category,
  never the name value or a response body.

Provider authority and merge rules:

- An empty `methods` list means no auth configuration for non-OAuth2 families;
  the host uses its own inference for those families, as if the exchange had
  not happened. If OAuth2 is selected, an empty `methods` list is `IM001`, as
  is a reply without an `OAuth2Provider` message.
- The sidecar is the admin-configured source of truth for OAuth2 provider and
  client configuration (owner decision 2026-12-17). The host reads provider
  settings only from `AuthConfigResponse.oauth2`; there is no merge with
  connection-string/DSN provider keys because those keys are rejected `IM001`
  before the exchange (§2). The host-side keys `OAuth2ClientSecret`,
  `OAuth2AccessToken`, `OAuth2RefreshToken`, and `OAuth2Proxy` (plus `UID`)
  remain authoritative for the material the application supplies. A client
  secret, refresh token, or access token is never taken from the sidecar.
- The host validates every provider value it consumes fail-closed as `IM001`
  (enums, `flows` membership, non-https endpoints/`discovery_url`, redirect URI
  for authorization code, flow requirements, and the token-response map
  including the reserved cross-name rule). A provided provider value is
  validated even when the selected flow makes no request (a pre-acquired access
  token), except that `redirect_uri` is ignored for client_credentials and
  device_code.
- Flow requirements are sourced from the provider: `client_credentials`
  requires a client id, `OAuth2ClientSecret`, and a token endpoint (or
  discovery); `authorization_code` requires a client id, an authorization
  endpoint (or discovery), and a token endpoint (or discovery); `device_code`
  requires a client id, a device authorization endpoint (or discovery), and a
  token endpoint (or discovery), and forbids `OAuth2ClientSecret` (`IM001`). A
  literal `OAuth2AccessToken` skips discovery and token acquisition and relaxes
  the endpoint and client-id requirements, but the provider message must be
  present and every provided provider value is still validated fail-closed; the
  `device_code` client-secret prohibition still applies. A literal
  `OAuth2RefreshToken` still requires a token endpoint and client id.
- Discovery: a provider `discovery_url` wins over a provider `issuer`; the host
  fetches exactly the supplied URL instead of
  `<issuer>/.well-known/openid-configuration`; no discovery runs when the
  provider endpoints already satisfy the selected flow. There is no
  connection-string discovery point.
- If the application supplied no family key (the anonymous candidate) and the
  sidecar sets `required`, the host selects that family and acquires its
  material using the sidecar's provider metadata.
- If the application supplied an explicit family and the sidecar does not list
  it, or lists a different `required`, the sidecar rejects the connect with
  `SQL_ERROR`/`28000`; the host does not silently switch families.
- A genuine exchange transport failure (a channel, TLS, or protocol failure
  the host observes instead of a deadline expiry) is `08001`; expiry of the
  exchange's `SQL_ATTR_LOGIN_TIMEOUT` deadline is `HYT00`. `success = false`
  is surfaced on the DBC with its own `sql_state` and no `connect` is sent. A
  malformed reply is `HY000`.
- The exchange is authoritative for OAuth2 provider configuration and the
  sidecar's acceptance: the sidecar still validates the material it receives on
  `connect`.

### 5. Redaction and echo (ADR 0009 §9)

- All secret material is held behind `Secret<T>`; `OAuth2Config` and any
  `AuthMaterial` builder redact it in `Debug`.
- Diagnostics name the key and never the value. A sidecar-owned OAuth2 key
  diagnostic names the key and says the sidecar owns OAuth2 provider
  configuration; it never echoes the supplied value.
- The connection string is forwarded redacted (`wire_connection_string` drops
  all seven secret keys unconditionally at `auth_config`, `connect`, and
  `browse_connect`: `AuthConfigRequest.connection_string`,
  `ConnectRequest.connection_string`, and
  `BrowseConnectRequest.in_connection_string`) and is never logged; no wire
  trace may print it. `browse_wire_connection_string` and the
  `DEF-2026-12-24-browse-connect-pwd-residual` are removed; browse
  credentials travel only in `BrowseConnectRequest.auth = 3`.
- `OAuth2AccessToken`, `OAuth2RefreshToken`, and `OAuth2ClientSecret` never
  appear in diagnostics, trace output, `Debug`, any recorded or logged HTTP
  body, or the `SQLDriverConnect` output string.
- `OutConnectionString` redacts each supplied `OAuth2AccessToken`,
  `OAuth2RefreshToken`, and `OAuth2ClientSecret` value to `***`, even when the
  application supplied it. For every other secret it echoes a value only when
  the application supplied it and never adds a sidecar-supplied or acquired
  secret. `PWD` echo behavior is unchanged, and the echo is never logged.
- When the incoming (completed) connection string contains `SAVEFILE`
  (ASCII case-insensitive, presence only; ADR 0014 decision 5),
  `OutConnectionString` instead **omits** each secret-valued keyword: `PWD`,
  `OAuth2ClientSecret`, `OAuth2AccessToken`, `OAuth2RefreshToken`, `ApiKey`,
  `AccessToken`, and every connection keyword the resolved driver's setup
  schema marks secret. "Omit" means the key, its value, and its separating `;`
  are removed from the echo; the value is not replaced with `***`. `DRIVER`,
  `UID`, `DSN`, `SAVEFILE` itself, and every non-secret keyword remain, with
  their order and format preserved, so the saved file is still a usable file
  data source. Every other secret-valued keyword keeps the existing `***`
  redaction (`CertificatePassword` is not in the omission list).
- The setup schema for the omission is a driver-key registry read only: the
  driver key is the completed string's `DRIVER` value (ASCII case-insensitive)
  or `flex-odbc` when absent; there is no DSN resolution and no sidecar spawn.
  The key's `SetupSchema` value names a JSON document parsed with the setup
  engine's version-1 schema, and a property the schema marks secret
  (`Schema::is_secret`: declared `secret: true` or a `password` type) is
  omitted. `FLEX_ODBC_ODBCINST_ROOT` is the test seam. A missing, unreadable,
  or malformed schema still omits the six reserved keys; an unreadable schema
  never relaxes the omission. The echo is never logged.

## Mock sidecar auth modes and sample routing defaults

Implement the modes in the `README.md` shared contract in
`test-harness/src/bin/mock_sidecar.rs`, following its existing single-mode
fault-injection pattern. The default `ok` mode advertises
`supports_auth_material` only (no `supports_auth_config`).

The mock's `auth_config` reply carries an `OAuth2Provider` message iff at least
one `MOCK_SIDECAR_AUTH_OAUTH2_*` environment variable is set; with none set the
provider is absent (so an OAuth2 selection against it is `IM001`). The existing
`MOCK_SIDECAR_AUTH_OAUTH2_*` variables keep their meanings and the new ones
freeze the provider fields: `MOCK_SIDECAR_AUTH_OAUTH2_FLOW`
(`authorization_code` default, `client_credentials`, `device_code`,
`unspecified`, or any other value emitted as an out-of-enum `default_flow`),
`MOCK_SIDECAR_AUTH_OAUTH2_FLOWS` (comma list of flow names; `unspecified` or an
unrecognized token is emitted as an out-of-enum entry), and
`MOCK_SIDECAR_AUTH_OAUTH2_CLIENT_AUTH` (`basic` default, `post`, `unspecified`,
or any other value emitted as an out-of-enum `client_auth`),
`MOCK_SIDECAR_AUTH_OAUTH2_REDIRECT_URI`,
`MOCK_SIDECAR_AUTH_OAUTH2_HTTP_TIMEOUT_MS`, and
`MOCK_SIDECAR_AUTH_OAUTH2_INTERACTIVE_TIMEOUT_MS` (decimal `u64`, default 0).
An unknown `MOCK_SIDECAR_AUTH_METHODS` token and an unrecognized
`MOCK_SIDECAR_AUTH_REQUIRED` value are emitted out-of-enum so the host's
malformed-reply `HY000` path is reachable end to end.

Sample routing defaults (all three CSV samples). Hello advertises
`supports_auth_material = true` and `supports_auth_config = true`. The
`auth_config` reply lists `AUTH_METHOD_ANONYMOUS` and `AUTH_METHOD_BASIC`,
`required = AUTH_METHOD_UNSPECIFIED`, and no OAuth2 provider. `connect` accepts
`AnonymousAuth` and `BasicAuth`; any other received kind is rejected with
`28000`. The samples validate a received `AuthMaterial` exactly as the mock
does (exactly one kind, non-empty required fields, `Bearer` `token_type`
case-insensitively) and reject a malformed one with `HY000`. Structured
authentication is mandatory: when `auth` is absent the samples still parse the
connection string for the UID-only/anonymous carve-out (no credential), while
the host never sends Basic without `supports_auth_material` and returns
`IM001` before `connect`; the existing empty-string (`08001`) and `DSN=FAIL`
(`28000`) checks remain. No sample logs the connection string or the material.

Files to change: `samples/rust-sample/src/controller/mod.rs`,
`samples/rust-sample/src/view/response_factory.rs`,
`samples/rust-sample/src/backend/csv_backend.rs`;
`samples/csharp-sample/src/Controller/RequestRouter.cs` (pipe),
`samples/csharp-sample/src/Server/GrpcService.cs` (gRPC),
`samples/csharp-sample/src/View/ResponseFactory.cs`, and
`samples/csharp-sample/src/Backend/CsvBackend.cs`;
`samples/java-sample/src/main/java/dev/flexconnect/odbc/controller/RequestRouter.java`,
`.../server/GrpcService.java`, `.../view/ResponseFactory.java`, and
`samples/java-sample/src/main/java/dev/flexconnect/odbc/backend/CsvBackend.java`.

## Required tests

All waits are bounded (2 s). Config, environment, and process-global tests run
with `--test-threads=1`.

### Unit (`sdk/src/**`)

Inference (new `sdk/src/odbc/auth.rs`; parser `sdk/src/setup/dsn.rs`):

| Test | Contract |
|---|---|
| `inference_selects_the_highest_family` | OAuth2 + API-key + bearer + UID/PWD selects OAuth2; API-key + bearer + Basic selects API key. |
| `inference_does_not_fall_through_on_a_defect` | A malformed selected OAuth2 key with UID/PWD present is `IM001`, not Basic. |
| `pwd_without_uid_is_im001` | A `PWD` key with no `UID` is a configuration defect. |
| `uid_with_empty_pwd_is_basic` | `UID` plus `PWD=` selects Basic with an empty password. |
| `uid_without_pwd_is_uid_only` | `UID` alone selects UID-only. |
| `no_credential_key_is_anonymous` | No credential key selects anonymous. |
| `unknown_and_vendor_keys_do_not_select_a_family` | `Authentication=...` is forwarded and anonymous is selected. |
| `unknown_oauth2_key_selects_oauth2` | An unrecognized `OAuth2*` key still selects the OAuth2 family (and is then rejected as a configuration defect). |
| `sidecar_owned_oauth2_keys_are_im001_before_inference` | Each of the 13 sidecar-owned `OAuth2*` keys is `IM001` by presence (even empty, case-insensitive) before inference, `auth_config`, or `connect`; the diagnostic names the key and sidecar ownership, never the value. |
| `keys_are_ascii_case_insensitive_and_first_occurrence_wins` | Mixed case matches; a repeated key uses its first value. |

Bare values and removed keys (new `sdk/src/odbc/auth.rs`):

| Test | Contract |
|---|---|
| `api_key_is_selected_by_a_value_or_a_name` | A non-empty `ApiKey` selects API key; a non-empty `ApiKeyName` alone also selects it. |
| `api_key_name_alone_is_im001` | A non-empty `ApiKeyName` with no non-empty `ApiKey` is a configuration defect, not anonymous. |
| `api_key_requires_a_value_not_a_name` | `ApiKey` plus an absent or empty `ApiKeyName` builds the material with an empty name; only a missing value is `IM001`. |
| `bearer_is_selected_by_a_non_empty_access_token` | `AccessToken` selects Bearer; `BearerToken` does not. |
| `removed_keys_are_im001_naming_the_replacement` | Each removed key (the ten original keys plus `OAuth2CaFile`/`OAuth2CaCert`, `OAuth2AccessTokenFile`/`OAuth2AccessTokenEnv`, `OAuth2RefreshTokenFile`/`OAuth2RefreshTokenEnv`) is `IM001` and the message names the key and its replacement (or sidecar placement for `ApiKeyLocation`). |
| `removed_key_wins_over_a_valid_replacement` | `BearerToken` plus `AccessToken`, `ApiKeyLocation` plus `ApiKey`, and a removed OAuth2 key plus a valid host-side key, are `IM001`. |
| `removed_key_is_case_insensitive_and_presence_only` | Mixed case matches; an empty removed-key value is still `IM001`. |
| `empty_value_is_absent_for_values_but_not_for_uid_pwd` | `AccessToken=` and `ApiKey=` count as absent; `PWD=`, `OAuth2ClientSecret=`, and `OAuth2Proxy=` still select OAuth2 by presence. |

Wire shape (new `sdk/src/odbc/auth.rs`):

| Test | Contract |
|---|---|
| `auth_material_builds_exactly_one_kind_per_family` | Each of the six families builds exactly one `kind` with the expected variant. |
| `auth_material_rejects_empty_required_fields` | Each required field in §3 empty is `HY000`; `Basic.password` and `ApiKey.name` may be empty. |
| `api_key_material_carries_an_optional_name_and_a_value` | `ApiKeyAuth` has only `name` and `value`; no location field is set. |
| `non_bearer_oauth2_token_type_is_hy000` | A `token_type` other than `Bearer` (any case) is `HY000`. |
| `oauth2_auth_carries_only_access_token_expiry_scope_issuer` | The built message has no refresh token, client secret, or `code_verifier`. |

Capability and merge (new `sdk/src/odbc/auth.rs`):

| Test | Contract |
|---|---|
| `auth_config_is_requested_only_when_advertised` | Both bits send `auth_config`; a config-only or material-only sidecar sends none. |
| `connect_auth_is_sent_only_when_advertised` | `supports_auth_material=true` sets `auth`; false omits it. |
| `material_bit_alone_permits_connect_auth_and_config_alone_is_ignored` | A material-only sidecar receives `auth` and no `auth_config`; a config-only sidecar receives neither. |
| `sidecar_with_neither_bit_makes_material_families_im001` | Basic, bearer, API-key, OAuth2, integrated, and certificate inferred are `IM001` before `auth_config`/`connect` (OAuth2 even with a literal `OAuth2AccessToken`); only the UID-only/anonymous carve-out stays available (no `auth`). |
| `oauth2_requires_both_auth_capability_bits` | A material-only sidecar (no `supports_auth_config`) is `IM001` for any OAuth2 family, including a literal `OAuth2AccessToken`; no `auth_config` is sent. |
| `empty_methods_list_means_no_auth_configuration` | For non-OAuth2 families the host uses its own inference; an OAuth2 selection with empty `methods` is `IM001`. |
| `oauth2_selection_requires_a_provider_message` | An OAuth2 selection whose reply has no `OAuth2Provider` message is `IM001`. |
| `sidecar_provider_is_authoritative` | Provider client id, scope, issuer, endpoints, flow, client auth, redirect URI, and timeouts are read only from `AuthConfigResponse.oauth2`; no connection-string provider key overrides them. |
| `sidecar_discovery_url_wins_over_sidecar_issuer` | With both set, the provider `discovery_url` is the discovery point; with only `issuer`, `<issuer>/.well-known/openid-configuration` is used. |
| `sidecar_full_endpoints_mean_no_discovery` | Provider authorization/token (and device) endpoints satisfy the selected flow, so no discovery request is made. |
| `sidecar_provider_never_carries_a_secret` | The provider reply has no client secret, refresh token, or access token; the host takes none from it. |
| `sidecar_required_anonymous_is_selected_when_no_family_key_is_present` | No application family + `required = ANONYMOUS` selects anonymous. |
| `sidecar_required_family_without_a_material_source_is_im001` | No application family and `required = BASIC`, `UID_ONLY`, `BEARER`, or `API_KEY` is `IM001`; only `ANONYMOUS` and `OAUTH2` (with provider metadata) are satisfiable. |
| `auth_config_request_carries_connection_id_and_raw_string_with_no_secret` | The request has only `connection_id` and the redacted string (`wire_connection_string`, all seven secret keys dropped). |
| `provider_default_flow_defaults_to_authorization_code` | `default_flow = UNSPECIFIED` selects authorization code. |
| `provider_default_flow_selects_each_flow` | `default_flow` selects authorization_code, client_credentials, or device_code. |
| `unknown_provider_flow_enum_is_im001` | An unknown `default_flow` enum value is `IM001`. |
| `provider_flows_restrict_the_default_flow` | A non-empty `flows` list must contain the effective default flow, else `IM001`; an unknown or `UNSPECIFIED` entry is `IM001`; empty means no restriction. |
| `provider_client_auth_defaults_to_basic_and_accepts_post` | `client_auth = UNSPECIFIED` means basic; `POST` is accepted; an unknown value is `IM001`. |
| `provider_redirect_uri_loopback_grammar_and_default` | Empty means `http://127.0.0.1:<ephemeral>/callback`; a loopback `http` URI with no query/fragment is accepted; non-loopback, `https`, query/fragment, or custom scheme is `IM001` for authorization code. |
| `provider_timeouts_default_when_zero_and_apply_when_set` | Zero `http_timeout_ms`/`interactive_timeout_ms` mean 30000/300000; non-zero values bound the HTTP and interactive waits. |
| `provider_endpoints_and_discovery_url_must_be_https` | A non-empty non-https `discovery_url`, authorization, token, or device endpoint is `IM001`. |
| `provider_required_settings_per_flow_are_im001` | Missing client id, secret, or required endpoint (or discovery) per flow is `IM001`; `device_code` with `OAuth2ClientSecret` is `IM001`. |
| `provider_values_are_validated_fail_closed_with_a_literal_access_token` | A literal `OAuth2AccessToken` skips discovery/acquisition but every provided provider value is still validated; the `device_code` client-secret prohibition still applies. |
| `reserved_cross_name_token_response_field_name_is_im001` | An effective token-response name reusing another slot's RFC 6749 default name (for example `access_token="refresh_token"`) is `IM001`. |
| `malformed_reply_enum_is_hy000` | An out-of-enum `methods` or `required` value in the reply is `HY000`. |
| `host_side_oauth2_keys_remain_available` | `OAuth2ClientSecret`, `OAuth2AccessToken`, `OAuth2RefreshToken`, `OAuth2Proxy`, and `UID` keep their parsing and validation. |

Redaction (new `sdk/src/odbc/auth.rs`; `sdk/src/config.rs`; `sdk/src/secret.rs`):

| Test | Contract |
|---|---|
| `driver_config_debug_redacts_every_auth_secret` | No `PWD`, bearer, API-key, OAuth2 access/refresh, or client-secret value appears in `Debug`. |
| `auth_diagnostics_name_the_key_never_the_value` | A failed literal value names the key and not the secret; a removed key names the key and replacement. |
| `out_connection_string_echo_adds_no_secret_the_application_did_not_supply` | An acquired or sidecar-supplied secret is never added to the echo. |
| `out_connection_string_redacts_oauth2_secrets_to_stars` | A supplied `OAuth2AccessToken`, `OAuth2RefreshToken`, or `OAuth2ClientSecret` is echoed as `***`. |
| `pwd_echo_is_unchanged` | `PWD` echo behavior is unchanged by the OAuth2 redaction rule. |
| `savefile_omits_reserved_secret_keys_and_keeps_non_secret_keys` | A `SAVEFILE` string omits the six reserved keys and their separators; `DRIVER`, `UID`, `DSN`, and non-secret keys remain in order. |
| `savefile_omits_a_schema_declared_secret_key` | A readable setup schema naming a `secret: true` keyword causes that keyword to be omitted; a non-secret schema keyword remains. |
| `savefile_with_missing_or_malformed_schema_still_omits_reserved_keys` | An absent, unreadable, or malformed `SetupSchema` never relaxes the reserved-key omission. |
| `without_savefile_the_echo_keeps_pwd_and_redacts_oauth2_secrets` | Without `SAVEFILE`, `PWD`, `AccessToken`, and `ApiKey` are echoed and the OAuth2 secrets stay `***`. |
| `savefile_and_secret_keys_match_case_insensitively` | Mixed-case `SAVEFILE`, reserved keys, and a schema-declared secret keyword are all recognized. |
| `oauth2_secrets_never_appear_in_diagnostics_trace_debug_or_recorded_http_bodies` | The three values are absent from every diagnostic, trace, `Debug`, and recorded HTTP body. |

### ABI (`sdk/abi-tests/tests/auth_abi.rs`)

| Test | Contract |
|---|---|
| `structured_basic_auth_connects_through_the_dll` | Mock `auth-both`; `SQLConnect` with UID/PWD returns `SQL_SUCCESS`. |
| `sidecar_without_material_bit_reports_im001_via_diag_rec` | Mock `auth-none` + a bearer key: `SQL_ERROR`/`IM001` on the DBC. |
| `removed_bearer_token_key_reports_im001_via_diag_rec` | A connection string with `BearerToken` is `SQL_ERROR`/`IM001` naming `AccessToken`; no `connect` is sent. |
| `sidecar_rejection_reports_28000_via_diag_rec` | Mock `auth-reject`: `SQL_ERROR`/`28000`. |
| `auth_config_success_false_reports_its_sqlstate_via_diag_rec` | Mock `auth-config-fail`: `SQL_ERROR` with the reply's state. |
| `auth_config_expiry_reports_hyt00_via_diag_rec` | Mock `auth-config-hang` past `SQL_ATTR_LOGIN_TIMEOUT`: `SQL_ERROR`/`HYT00`. |
| `malformed_auth_config_reply_reports_hy000_via_diag_rec` | Mock `auth-config-malformed`: `SQL_ERROR`/`HY000`. |
| `legacy_sidecar_still_connects_with_uid_pwd` | Flipped (name retained): mock `auth-none`; `SQLConnect` with UID/PWD is `SQL_ERROR`/`IM001`; the report has no `request connect`. |
| `out_connection_string_redacts_oauth2_secrets_via_dll` | `SQLDriverConnect` with the three OAuth2 secrets returns an output string with each replaced by `***`. |
| `sidecar_owned_oauth2_key_reports_im001_via_diag_rec` | A representative sidecar-owned key (for example `OAuth2DiscoveryUrl`) is `SQL_ERROR`/`IM001` naming the key and sidecar ownership, with no `auth_config` or `connect`. |
| `material_only_sidecar_oauth2_reports_im001_via_diag_rec` | Mock `auth-material-only` + OAuth2 (including literal `OAuth2AccessToken`): `SQL_ERROR`/`IM001`. |
| `empty_methods_or_absent_provider_oauth2_reports_im001_via_diag_rec` | Mock `auth-config-empty` or a reply without a provider + OAuth2: `SQL_ERROR`/`IM001`. |
| `invalid_provider_value_reports_im001_via_diag_rec` | Mock with an out-of-enum `default_flow` or non-https endpoint + OAuth2: `SQL_ERROR`/`IM001`. |
| `device_code_with_client_secret_reports_im001_via_diag_rec` | Mock `device_code` provider + `OAuth2ClientSecret`: `SQL_ERROR`/`IM001`. |

### SDK conformance (`test-harness/tests/auth_wire.rs`)

| Test | Contract |
|---|---|
| `hello_capability_bits_are_read_from_the_sidecar` | Each mock auth mode exposes the expected bits. |
| `auth_config_is_exchanged_once_before_connect` | The report shows one `auth_config` before `connect`. |
| `connect_carries_the_inferred_family_authoritatively` | Mock `auth-both` + UID/PWD reports `auth basic` and connects. |
| `auth_material_suppresses_connection_string_credential_parsing` | The report records the material kind; the connection string is forwarded redacted (all seven secret keys dropped). |
| `access_token_literal_is_sent_as_bearer_material` | The report shows `auth bearer` and never the token value. |
| `api_key_name_and_value_are_sent` | The report shows `auth api_key <name>` and never the value; no location is sent. |
| `api_key_without_a_name_uses_the_sidecar_default` | An absent or empty `ApiKeyName` reports the sidecar's default name. |
| `removed_keys_are_rejected_before_connect` | A removed key posts `IM001` and the report has no `request connect`. |
| `legacy_sidecar_without_bits_uses_the_connection_string` | Flipped (name retained): mock `auth-none`; Basic UID/PWD is `SQL_ERROR`/`IM001`; no `request auth_config` and no `request connect`. |
| `uid_only_and_anonymous_connect_without_the_material_bit` | Mock `auth-none`; UID-only (`DSN=mock;UID=user`) and anonymous (`DSN=mock`) return `SQL_SUCCESS`; no `request auth_config`, one `request connect`, no `auth` line; the report keeps `UID` for UID-only. |
| `unparseable_connection_string_is_redacted_and_sends_no_material` | Mock `auth-both` + record knob; both `auth_config` and `connect` lines drop `PWD`/`ApiKey`/`AccessToken` and keep the bare and non-secret segments; no `auth` line. |
| `inferred_structured_family_without_the_material_bit_is_im001` | Mock `auth-none` + bearer: `IM001` and no `connect`. |
| `auth_config_success_false_posts_no_connect` | The report has no `request connect`. |
| `empty_methods_list_uses_host_inference` | Mock `auth-config-empty`; UID/PWD connects Basic. |
| `explicit_family_is_not_switched_on_a_sidecar_mismatch` | The report shows the application's family; the connect is rejected `28000`. |
| `auth_config_expiry_is_hyt00` | Mock `auth-config-hang` past `SQL_ATTR_LOGIN_TIMEOUT`: `SQL_ERROR`/`HYT00`. |
| `malformed_auth_config_reply_is_hy000` | Mock `auth-config-malformed`: `SQL_ERROR`/`HY000`. |
| `secrets_never_appear_in_the_mock_report_or_diagnostics` | A sentinel token is absent from the mock report, every diagnostic, and each spawned sidecar's stderr tail captured through the test harness's new bounded accessor. The capture is a bounded tail, so a chatty sidecar cannot exhaust the test process; any occurrence of the sentinel anywhere in a captured tail fails the assertion. |
| `out_connection_string_echoes_application_pwd_and_adds_no_secret` | An application `PWD` is echoed; an acquired secret is not added. |
| `out_connection_string_redacts_application_supplied_oauth2_secrets` | The `SQLDriverConnect` output string replaces each application-supplied OAuth2 secret with `***`. |
| `savefile_omits_secret_values_from_the_echo` | Mock `auth-both`; `SQLDriverConnect` with `SAVEFILE` omits `PWD`, `ApiKey`, and `AccessToken` from the output string while keeping `DRIVER`, `DSN`, `UID`, and `SAVEFILE`. |
| `sidecar_provider_config_is_authoritative` | Mock provider metadata drives the OAuth2 connect; no connection-string provider key is accepted. |
| `sidecar_owned_oauth2_keys_are_rejected_before_auth_config` | A sidecar-owned key posts `IM001` and the report has no `request auth_config` or `request connect`. |
| `material_only_sidecar_oauth2_is_im001_end_to_end` | Mock `auth-material-only` + OAuth2 (including literal token): `IM001`, no `auth_config`, no `connect`. |
| `empty_methods_or_absent_provider_oauth2_is_im001_end_to_end` | Mock `auth-config-empty` or a provider-less reply + OAuth2: `IM001`, no `connect`. |
| `provider_validation_failures_are_im001_end_to_end` | Out-of-enum flow/client auth, flow not in `flows`, unknown `flows` entry, non-https endpoint/`discovery_url`, invalid redirect URI, reserved cross-name token-response field, and missing per-flow settings each post `IM001` with no token request. |
| `provider_values_take_effect_end_to_end` | `default_flow`, `client_auth`, `redirect_uri`, and the two timeouts from the provider drive the observed flow, token request, redirect, and wait bounds. |
| `provider_scope_and_issuer_are_carried_into_oauth2_auth` | The `OAuth2Auth` sent on `connect` carries the provider/effective scope and issuer. |
| `host_side_oauth2_keys_still_work_end_to_end` | `OAuth2ClientSecret`, literal access/refresh tokens, `OAuth2Proxy`, and `UID` still work; secrets stay redacted. |
| `sidecar_discovery_url_wins_over_sidecar_issuer` | With both provider values set, the mock OIDC server sees the exact `discovery_url` fetch. |
| `sidecar_owned_discovery_url_key_is_im001_end_to_end` | `OAuth2DiscoveryUrl` in the connection string posts `IM001` and no discovery request is made. |
| `malformed_reply_enum_is_hy000_end_to_end` | Mock emits an out-of-enum `methods` or `required` value: `HY000`. |
| `browse_connect_redacts_secret_wire_keys` (`connection_browse_connect.rs`) | Mock `auth-both` + record knob; per-family browse calls keep non-secret keys and drop all seven secret keys and sentinels; the report records each family's `auth` line. |
| `browse_connect_sends_structured_auth_material` | Default mode + record knob; the three-level UID/PWD browse completes with `PWD` in the completed string, the report records `auth basic`, and every browse wire line drops `PWD` and the secret. |
| `browse_connect_unparseable_string_is_redacted_and_sends_no_material` | Default mode + record knob; an unparseable browse string keeps bare and non-secret segments, drops all seven secret keys and sentinels, and records no `auth` line. |
| `browse_connect_uid_only_and_anonymous_send_no_secret` | Default mode + record knob; anonymous and UID-only browse sequences record `auth anonymous`/`auth uid_only` and carry no secret key on the wire. |
| `browse_connect_pwd_sentinel_never_reaches_the_sidecar` (ABI `wire_redaction.rs`) | `auth-both` + record knob; per-family browse calls drop all seven secret keys and sentinels from the recorded wire text. |

## SQLSTATE matrix for this slice

| Condition | SQLSTATE |
|---|---|
| Host auth configuration defect (unknown/missing key, `PWD` without `UID`, a removed credential key naming its replacement) | `IM001` |
| Any sidecar-owned `OAuth2*` connection-string/DSN key (presence only, before inference/`auth_config`/`connect`) | `IM001` |
| OAuth2 family with a sidecar lacking `supports_auth_config` (including material-only, even with a literal `OAuth2AccessToken`) | `IM001` |
| OAuth2 selection with empty `methods` or an absent `OAuth2Provider` message | `IM001` |
| Invalid provider value: unknown `default_flow`/`client_auth`, default flow not in non-empty `flows`, unknown/`UNSPECIFIED` `flows` entry, non-https endpoint/`discovery_url`, invalid `redirect_uri` for authorization code, missing per-flow setting, `device_code` with `OAuth2ClientSecret` | `IM001` |
| Invalid `OAuth2Provider.token_response_fields` name, reserved cross-name, or unknown expiry mode (read when `supports_auth_config`) | `IM001` |
| Any material family (Basic, bearer, API-key, OAuth2, integrated, certificate) with no `supports_auth_material` | `IM001` (no `auth_config` or `connect` frame; UID-only and anonymous are the carve-out and still connect) |
| Sidecar rejects the material at connect | `28000` |
| `AuthConfigResponse.success = false` | the reply's `sql_state` |
| Malformed `AuthConfigResponse` (including out-of-enum `methods`/`required`) or `AuthMaterial` | `HY000` |
| Auth-config exchange transport failure (channel, TLS, or protocol failure observed instead of a deadline expiry) | `08001` |
| Auth-config exchange login-timeout expiry (`SQL_ATTR_LOGIN_TIMEOUT`) | `HYT00` |
| Data source rejects Basic, UID-only, anonymous, bearer, or API-key material | `28000` |
| Token rejected by the data source after connect | `28000` on that call |

## Resolved decisions

- **`AuthMaterial` required fields.** Freeze the list in §3: `Basic.user`,
  `UidOnly.user`, `Bearer.token`, `ApiKey.value`, `OAuth2.access_token`, and
  `OAuth2.token_type` are non-empty; `Basic.password` and `ApiKey.name` may be
  empty and `Anonymous` has none. Rationale: §1 makes an empty `PWD` Basic
  with an empty password, and every other field is the material itself.
- **`ApiKeyName` stays; placement does not.** `ApiKey` is the value and
  `ApiKeyName` is an optional parameter/header name, because the name can
  differ per user or tenant. The sidecar applies the name (or its configured
  default) and owns header/query placement, so `ApiKeyLocation` is removed.
  `ApiKeyAuth` keeps `name = 1` and `value = 2`; the proto is unpublished, so
  the location field and enum are deleted without a compatibility shim.
- **Bearer is renamed, not re-familied.** The family and `BearerAuth` keep the
  HTTP scheme name; the host key becomes `AccessToken` and `BearerToken` is
  removed. `BearerAuth.token` is unchanged on the wire.
- **Removed keys are hard errors.** A stale key is `IM001` even when empty and
  even when a valid replacement is present, so a DSN cannot silently fall back
  to a different credential. The diagnostic names the replacement.
- **`supports_auth_config` without `supports_auth_material`.** The host sends
  no `auth_config`; the config bit alone is ignored. Rationale: the full
  structured path requires both bits, while `ConnectRequest.auth` is gated by
  the material bit alone.
- **Sidecar `required` with no provider metadata and no application key.**
  Only `ANONYMOUS` and `OAUTH2` are satisfiable; any other required value with
  no application family is a host configuration defect (`IM001`). Rationale:
  §4 acquires material only from the sidecar's OAuth2 provider metadata, and
  the reply carries no Basic/bearer/API-key secret.
- **`required = AUTH_METHOD_UNSPECIFIED`.** The host does not reject locally;
  it forwards the explicit family and the sidecar validates it on `connect`.
  Rationale: §4 makes the exchange authoritative for the sidecar's acceptance.
  Tests use consistent replies.
- **`required` names a family other than the explicit application family.**
  The host does not switch or reject locally; it forwards the application's
  explicit family and the sidecar rejects `28000` if it does not accept it.
  Rationale: §4 forbids a silent family switch.
- **`success = false` with an empty `sql_state`.** Treat the reply as
  malformed (`HY000`). Rationale: §8 maps a malformed `AuthConfigResponse` to
  `HY000`, and there is no state to surface.

## Resolved decisions (cont.)

- **Sidecar-authoritative OAuth2 provider configuration (owner decision
  2026-12-17).** The sidecar is the admin-configured source of truth for OAuth2
  provider and client configuration. Connection-string/DSN `OAuth2*` provider
  keys are rejected `IM001` by presence, never merged or used as an override;
  the host reads provider settings only from `AuthConfigResponse.oauth2`.
  Secrets (`OAuth2ClientSecret`, literal access/refresh tokens) and
  `OAuth2Proxy` stay host-side. Additive proto fields 10-14 and the enum
  additions are gated by `supports_auth_config` with no version bump. This
  reconciles `docs/audits/security/agreed-findings.md` G6-2 (reserved cross-name
  token-response check) and G6-3 (accepted by design).
- **Provider validation is fail-closed.** Every provided provider value is
  validated as `IM001` whenever the provider is consumed, even when a literal
  access token means no request is made; `redirect_uri` is the one exception
  and is ignored for client_credentials and device_code. The `device_code`
  client-secret prohibition applies even with a literal access token.
- **`flows` entries are concrete flows.** `OAUTH2_FLOW_UNSPECIFIED` is not a
  valid `flows` entry (`IM001`); an empty `flows` list means no restriction.
- **Malformed reply enums stay `HY000`.** An out-of-enum `methods` or
  `required` value is a malformed reply, not a host configuration defect.
- **`CertificatePassword` under `SAVEFILE` keeps the existing redaction.**
  ADR 0014 decision 5 freezes the omission list at the six reserved keys plus
  schema-declared secret keywords, and this slice changes no other echo
  behavior. Every other secret-valued keyword therefore keeps today's `***`
  redaction under `SAVEFILE`: `CertificatePassword` appears as
  `CertificatePassword=***`, never omitted and never echoed raw. It is not
  added to the omission list because ADR 0014 decision 5 does not name it, and
  an unreadable setup schema never relaxes the six.
