# ADR 0009: Data-source authentication

- **Status:** Accepted and implemented in Phase 8. The wire shape, static
  credential families, auth-config exchange, OAuth2 engine, interactive
  consent, connect integration, the RFC 8628 device authorization grant,
  cancel-during-connect, reactive mid-session refresh, the DPAPI-protected
  persistent token cache, the bare-value credential surface, sidecar-driven
  discovery, discovery-metadata TTL, and the system-trust-only HTTP policy
  with `OAuth2Proxy` are landed. Decision 12 (custom-scheme redirects) is
  superseded and removed by the owner decision of 2026-12-17: desktop loopback
  is the only supported OAuth2 redirect. The owner decision of 2026-12-17 also
  makes the sidecar the admin-configured source of truth for OAuth2 provider
  and client configuration (decisions 4-6, implemented by `3fdd0ef6`). The
  owner decision of 2026-12-24 declares the JWT bearer grant, token exchange,
  DPoP/token binding, and OAuth2 over mutual TLS explicitly not supported and
  won't-do. The owner decision of 2026-12-24 also makes structured
  authentication mandatory: decisions 3, 4, and 9 drop the legacy
  connection-string credential fallback and make the redaction unconditional,
  with the matching decision 8 SQLSTATE row and the Alternatives/Consequences
  compatibility sentences updated (implemented by `structured-auth-mandatory`;
  grill notes `grill-notes/0009-data-source-auth-grill-notes.md`); no other decision
  changes. The tonic `AsciiMetadataValue` Zeroize limitation is resolved by
  the 2026-12-24 OOB fix (PR #987, commit `e74447dc`) and is not reopened. The
  remaining v1 limits are listed under [Implementation status](#implementation-status)
  and in [docs/deferred.md](../deferred.md).
- **Implementation:** implemented — `sdk/src/odbc/auth.rs`, `sdk/src/oauth/`
- **Date:** 2026-12-07
- **Deciders:** project owner (delegated to the task architect for queue task
  `8-auth-adr`)
- **Related:** ADR 0001 (sidecar per environment), ADR 0002 (IPC concurrency,
  deadlines, cancellation), ADR 0003 (ODBC object model), ADR 0004 (parameter
  values on the wire), ADR 0005 (DSN and setup dialog), ADR 0007 (gRPC
  transport), ADR 0008 (gRPC authentication material)
- **Amends:** none. ADR 0008 authenticates the host to the sidecar over gRPC;
  this ADR authenticates the sidecar to the data source. The two layers are
  independent and may be used together: a gRPC deployment can use mutual TLS
  or a bearer token between host and sidecar *and* OAuth2 between sidecar and
  data source.
- **Amended by:** amended in place 2026-12-24 (structured authentication is
  mandatory; decisions 3, 4, 8, and 9 and the Alternatives/Consequences
  compatibility sentences; grill notes
  `grill-notes/0009-data-source-auth-grill-notes.md`); amended in place 2026-12-30
  (`browse-connect-structured-auth`: `BrowseConnectRequest.auth = 3` and
  `wire_connection_string` on browse; no decision change)
- **Wire impact:** additive to protocol version 1. `ConnectRequest` and
  `BrowseConnectRequest` each gain an `AuthMaterial` field (`auth = 3`); the
  envelope gains an `auth_config`
  request/reply (`Request.auth_config = 35`, `Response.auth_config = 14`) and a
  mid-session `refresh_auth` request/reply (`Request.refresh_auth = 37`,
  `Response.refresh_auth = 15`); the `hello` handshake gains
  `supports_auth_material`, `supports_auth_config`, and
  `supports_auth_refresh` capability bits. `OAuth2Provider` gains additive
  fields 10-14 (`default_flow`, `client_auth`, `redirect_uri`,
  `http_timeout_ms`, `interactive_timeout_ms`) plus `OAUTH2_FLOW_DEVICE_CODE`
  and the `OAuth2ClientAuth` enum; no existing released field changes and no
  `PROTOCOL_VERSION` bump (the additions are gated by
  `supports_auth_config`). The unpublished `ApiKeyAuth.location` field and
  `ApiKeyLocation` enum are removed (decision 3). The 2026-12-24 amendment
  adds no schema change — no proto field, request name, capability bit, or RPC
  changes — but it changes wire content and compatibility: `PWD`, `ApiKey`,
  and `AccessToken` no longer cross the wire in the connection string, and a
  sidecar without `supports_auth_material` receives `IM001` for Basic instead
  of the legacy string. The 2026-12-30 amendment adds
  `BrowseConnectRequest.auth = 3` (additive, no `PROTOCOL_VERSION` bump) and
  drops all seven secret keys from `BrowseConnectRequest.in_connection_string`.
- **Grill:** required — [notes](grill-notes/0009-data-source-auth-grill-notes.md)

## Context

The driver must authenticate to the data source behind the sidecar. Today the
host forwards the application's connection string unchanged, and a sidecar
that wants credentials parses `UID`/`PWD` (or a vendor key) itself. That is
sufficient for Basic authentication and anonymous access, but not for:

- bearer tokens and API keys carried as literal connection-string/DSN values;
- OAuth2, where the host owns the interactive browser flow, PKCE, token
  caching, and refresh, and the sidecar must never see a refresh token or a
  client secret;
- a data source that needs to tell the host which authentication it accepts
  and where its OAuth2 endpoints are.

The host is the trusted component: it runs in the application's process, owns
the connection string and any secret material, and can open a browser. The
sidecar is the data-source adapter: it needs only the material for the
connection it is establishing, and it may be written in a language without
Windows UI or credential APIs. This ADR therefore puts **acquisition and
policy in the host** and **application of the credential in the sidecar**.

This is a different layer from ADR 0008. ADR 0008 covers the gRPC channel
between host and sidecar (TLS, client certificates, bearer tokens as gRPC
metadata). This ADR covers the credential the sidecar presents to the data
source. Neither replaces the other; the pipe transport has no ADR 0008 layer,
and a pipe deployment can still use every data-source method here.

## Decisions

### 1. Credential families and inference

There is **no `Authentication`, `AuthType`, `AuthMethod`, or `AuthMode`
selector**. The family is inferred from the family-specific keys present in
the completed connection string (the application's string plus DSN values and
the `SQLConnect` `UID`/`PWD` arguments, per ADR 0005 §6). Keys are ASCII
case-insensitive and first occurrence wins, like every other connection-string
attribute.

Families, highest precedence first:

| Precedence | Family | Defining condition | Material |
|---|---|---|---|
| 1 | OAuth2 | any remaining host-side `OAuth2*` key (sidecar-owned provider keys are rejected before inference; decision 2) | `OAuth2Auth` access token |
| 2 | API key | any of `ApiKey`, `ApiKeyName` | `ApiKeyAuth` |
| 3 | Bearer | `AccessToken` | `BearerAuth` |
| 4 | Basic | `UID` and `PWD` both present | `BasicAuth` |
| 5 | UID-only | `UID` present and `PWD` absent | `UidOnlyAuth` |
| 6 | Anonymous | no credential key | `AnonymousAuth` |

Rules:

- The **highest-precedence family whose defining condition is met is
  selected**. Keys belonging to lower families are ignored; they are not an
  error, so a connection string may carry a `UID` for the data source
  alongside a bearer token.
- A selected family with a missing or invalid required key is a configuration
  defect (`IM001`). The host does **not** fall through to a lower family: a
  typo in an OAuth2 key must not silently authenticate with `UID`/`PWD`.
- `PWD` without `UID` is `IM001` (no family's condition is met, but a
  credential key is present). A `UID` with an empty `PWD` value is Basic with
  an empty password (the application supplied the key); a `PWD` key that is
  absent selects UID-only.
- An empty value counts as absent for `ApiKey`, `ApiKeyName`, `AccessToken`,
  `OAuth2AccessToken`, and `OAuth2RefreshToken`; it does not count as absent
  for `UID`/`PWD`, whose presence is the signal. It also does not count as
  absent for `OAuth2ClientSecret` or `OAuth2Proxy`: their presence selects the
  OAuth2 family, an empty secret is a missing secret for a flow that requires
  one, and an empty proxy means `system`. `ApiKeyName` alone selects the
  API-key family, and a missing `ApiKey` value is then `IM001`; it does not
  fall through to anonymous.
- An unknown key, including a vendor `Authentication=...` key, is forwarded
  like any other attribute and does not select a family. A **removed**
  credential key is not unknown: it is `IM001` before inference, naming the
  replacement (decision 2). A **sidecar-owned** OAuth2 provider key is also
  `IM001` before inference, naming the sidecar as the owner of OAuth2 provider
  configuration (decision 2). An unknown key with an `OAuth2` prefix is not
  sidecar-owned; it is forwarded like any other unknown attribute and still
  selects the OAuth2 family by presence.

Inference runs in the host before the auth-config exchange (decision 4), so
the host knows which family it *would* use and can apply the sidecar's answer.
For OAuth2, the sidecar's provider metadata is authoritative (decision 4); the
host does not merge connection-string provider keys with it.

### 2. Bare credential values and sidecar-owned placement

The host carries **bare per-connection credential values**. It does not read
credential files, does not read environment variables, and does not decide
where an API key is placed. The values are literal connection-string or DSN
attributes:

| Key | Family | Meaning |
|---|---|---|
| `ApiKey` | API key | the secret value; required |
| `ApiKeyName` | API key | the parameter/header name; optional, and empty counts as absent |
| `AccessToken` | Bearer | the bearer token value; required |
| `OAuth2AccessToken` | OAuth2 | a pre-acquired access token; optional |
| `OAuth2RefreshToken` | OAuth2 | a pre-acquired refresh token; optional |

- A literal secret in an application connection string is normal: the
  application supplied it. It is still never logged (decision 9). The setup
  engine does not persist `PWD` or schema properties marked `secret` (ADR
  0005).
- `ApiKeyName` is not placement policy. It names the parameter or header the
  sidecar should apply, because the name can differ per user or tenant. When
  it is absent or empty, the sidecar uses its configured default name. The
  sidecar owns whether the key is applied as a header or a query parameter;
  the host sends no location field.
- The sidecar applies the material: Bearer as `Authorization: Bearer
  <token>`, an API key under the supplied (or default) name in its own chosen
  placement, and Basic as the data source's native user/password mechanism
  (for HTTP sources, `Authorization: Basic`); UID-only supplies the user
  without a password. The host contract is the family and the bare values,
  not the HTTP header.
- **Removed keys are rejected, not ignored.** A completed connection string
  that still sets `ApiKeyFile`, `ApiKeyEnv`, `ApiKeyLocation`, `BearerToken`,
  `BearerTokenFile`, `BearerTokenEnv`, `OAuth2AccessTokenFile`,
  `OAuth2AccessTokenEnv`, `OAuth2RefreshTokenFile`, or
  `OAuth2RefreshTokenEnv` fails with `IM001` before inference. The diagnostic
  names the removed key and its replacement (or, for `ApiKeyLocation`, that
  the sidecar owns the placement). Presence is the signal: an empty value is
  still a removed key, and the error fires even when a valid replacement key
  is also present. This prevents a stale DSN from silently authenticating
  with a value the application did not intend.
- The replacement mapping is: `ApiKeyFile`/`ApiKeyEnv` → `ApiKey`;
  `BearerToken`/`BearerTokenFile`/`BearerTokenEnv` → `AccessToken`;
  `OAuth2AccessTokenFile`/`OAuth2AccessTokenEnv` → `OAuth2AccessToken`;
  `OAuth2RefreshTokenFile`/`OAuth2RefreshTokenEnv` → `OAuth2RefreshToken`;
  `ApiKeyLocation` has no replacement because the sidecar owns placement.
  `OAuth2CaFile` and `OAuth2CaCert` are removed too and are `IM001` naming the
  Windows system store as the only trust source (decision 5).
- **Sidecar-owned OAuth2 provider keys are rejected, not overridden.** The
  owner decision of 2026-12-17 makes the sidecar the admin-configured source of
  truth for OAuth2 provider and client configuration (decision 4). A completed
  connection string that sets any of `OAuth2Preset`, `OAuth2Flow`,
  `OAuth2ClientId`, `OAuth2ClientAuth`, `OAuth2DiscoveryUrl`, `OAuth2Issuer`,
  `OAuth2AuthorizationEndpoint`, `OAuth2TokenEndpoint`,
  `OAuth2DeviceAuthorizationEndpoint`, `OAuth2Scope`, `OAuth2RedirectUri`,
  `OAuth2HttpTimeoutMs`, or `OAuth2InteractiveTimeoutMs` fails with `IM001`
  before inference, the auth-config exchange, and `connect`. Presence is the
  signal: an empty value is still rejected, the key is ASCII case-insensitive,
  and the error fires even when a valid host-side key is also present. There
  is no override and no fallback to the sidecar's value. The diagnostic names
  the key and says the sidecar owns OAuth2 provider configuration; it never
  includes the value. Removed keys are checked first: when a removed key and a
  sidecar-owned key are both present, the removed key's replacement diagnostic
  is reported.
- The remaining host-side OAuth2 keys are `OAuth2ClientSecret`,
  `OAuth2AccessToken`, `OAuth2RefreshToken`, and `OAuth2Proxy` (plus `UID`,
  shared with Basic and UID-only). A client secret, access token, refresh
  token, or proxy is never taken from the sidecar.

### 3. `AuthMaterial` wire shape

`ConnectRequest` gains an optional `auth` field. When present it is
**authoritative**: the sidecar uses it for the connection and must not parse
secret credential keys out of `connection_string`. Structured authentication
is mandatory (owner decision 2026-12-24): all sidecars are ours and speak the
secured gRPC protocol, so there is no legacy connection-string credential
fallback. When `auth` is absent the sidecar must not parse secret credential
keys out of `connection_string`; the host sends `auth` for every family that
carries a secret or exchange and fails `IM001` before `auth_config` or
`connect` when the sidecar does not advertise `supports_auth_material`
(decision 4). A `UID`-only connect carries no secret: it sends `UidOnlyAuth`
when the bit is advertised and otherwise the sidecar may read `UID` from the
redacted connection string; an anonymous connect carries no credential. The
connection string still crosses the wire for non-secret keys (DSN, server,
database, and the like), redacted per decision 9.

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

- Exactly one `kind` is set. A missing kind, an empty required field, or a
  `token_type` other than `Bearer` (case-insensitive) is a protocol error
  (`SQL_ERROR`/`HY000`). `ApiKeyAuth.value` is required; `ApiKeyAuth.name`
  may be empty, in which case the sidecar applies its configured default name.
  `BearerAuth.token` carries the `AccessToken` value and keeps its field name.
  The host validates the token response before it builds this message, so a
  well-behaved host never sends a non-Bearer type.
- The material is per connection, sent once on `connect`. The sidecar holds
  only what the connection needs and zeroizes it on disconnect or free.
- **Refresh tokens, client secrets, and `code_verifier` values never cross
  the wire.** The host owns OAuth2 refresh and the token cache (decision 6).
  The sidecar receives one access token with its expiry.
- The connection string crosses the wire redacted (decision 9, **Redacted wire
  connection string**); the application's `OutConnectionString` echo is
  unchanged (ADR 0005 §6). A sidecar must not log the received text.

### 4. Auth-config exchange

A sidecar may tell the host which methods it accepts and what OAuth2 provider
metadata it has. This is a **pre-connect** exchange: after `alloc_connect`,
before `connect`, once per connect.

Capability negotiation, like cancellation (ADR 0002):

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

- The host sends `auth_config` only when the sidecar advertises
  `supports_auth_config`, and sends `ConnectRequest.auth` only when it
  advertises `supports_auth_material`. The full structured path (`auth_config`,
  then `auth`) requires both bits; `ConnectRequest.auth` is gated by
  `supports_auth_material` alone, and `supports_auth_config` without
  `supports_auth_material` is ignored. The OAuth2 family requires **both**
  bits: a sidecar that does not advertise `supports_auth_config` (including
  one that advertises only `supports_auth_material`) is `IM001` for any OAuth2
  family, even with a literal `OAuth2AccessToken`. There is no legacy
  connection-string credential fallback (owner decision 2026-12-24): a
  sidecar that does not advertise `supports_auth_material` is `IM001` before
  `auth_config` or `connect` for every family that carries a secret or
  exchange — Basic (`UID`/`PWD`), bearer, API key, OAuth2, integrated, and
  certificate — and the host never sends their secret keys on the wire.
  Integrated also requires `supports_integrated_auth` and certificate
  `supports_certificate_auth` (ADR 0011 §4); a bit without
  `supports_auth_material` is ignored. A `UID`-only or anonymous connect
  carries no secret and may still send the redacted connection string.
- `AuthConfigRequest` carries the `connection_id` and the redacted connection
  string (decision 9, **Redacted wire connection string**), the same text the
  sidecar receives on `connect`. The sidecar must not log it. The request
  carries no secret field of its own.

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
    string default_scope = 4;                     // full space-delimited string
    string default_client_id = 5;                 // public client id, never a secret
    repeated OAuth2Flow flows = 6;
    string discovery_url = 7;                     // exact discovery document URL
    string device_authorization_endpoint = 8;     // RFC 8628 device endpoint
    OAuth2TokenResponseFields token_response_fields = 9;
    OAuth2Flow default_flow = 10;                 // UNSPECIFIED = AUTHORIZATION_CODE
    OAuth2ClientAuth client_auth = 11;            // UNSPECIFIED = BASIC
    string redirect_uri = 12;                     // loopback redirect for authorization_code
    uint64 http_timeout_ms = 13;                  // 0 = 30000
    uint64 interactive_timeout_ms = 14;           // 0 = 300000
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

Merge rules:

- An **empty `methods` list** means the sidecar has no auth configuration for
  non-OAuth2 families; the host uses its own inference for those families and
  behaves as if the exchange had not happened. If OAuth2 is selected, an empty
  `methods` list is `IM001`, as is a reply without an `OAuth2Provider` message.
- The sidecar is the admin-configured source of truth for OAuth2 provider and
  client configuration (owner decision 2026-12-17). The host reads provider
  settings only from `AuthConfigResponse.oauth2`; there is no merge with
  connection-string/DSN provider keys because those keys are rejected with
  `IM001` before the exchange (decision 2). The host-side keys
  `OAuth2ClientSecret`, `OAuth2AccessToken`, `OAuth2RefreshToken`, and
  `OAuth2Proxy` (plus `UID`) are unchanged and remain authoritative for the
  material the application supplies. A client secret, refresh token, or access
  token is never taken from the sidecar.
- The host validates every provider value it consumes fail-closed as `IM001`:
  an unknown `default_flow` or `client_auth` enum value; a non-empty `flows`
  list that does not contain the effective default flow, or that contains an
  unknown or `OAUTH2_FLOW_UNSPECIFIED` entry; a non-https `discovery_url`,
  `authorization_endpoint`, `token_endpoint`, or
  `device_authorization_endpoint` when non-empty; an invalid `redirect_uri`
  for the authorization-code flow; a missing required provider setting for the
  effective flow; a `device_code` flow with a configured `OAuth2ClientSecret`;
  and an invalid `token_response_fields` map, including the reserved
  cross-name rule below. The provider `issuer` is not an endpoint and keeps
  the existing issuer rules. A malformed reply enum in `methods` or
  `required` is `HY000`, not `IM001`.
- Provider defaults: `default_flow` `UNSPECIFIED` means `AUTHORIZATION_CODE`;
  `client_auth` `UNSPECIFIED` means `BASIC`; an empty `redirect_uri` means
  `http://127.0.0.1:<ephemeral>/callback` for authorization code; a zero
  `http_timeout_ms` means 30000 and a zero `interactive_timeout_ms` means
  300000. A non-empty `flows` list restricts the supported flows: the
  effective default flow must be listed in it; an empty list means no
  restriction. A non-empty `redirect_uri` is validated only when the effective
  flow is authorization_code; it is ignored (not validated) for
  client_credentials and device_code. `http_timeout_ms` and
  `interactive_timeout_ms` are applied as supplied when non-zero.
- Flow requirements are sourced from the provider: `client_credentials`
  requires a client id, `OAuth2ClientSecret`, and a token endpoint (or
  discovery); `authorization_code` requires a client id, an authorization
  endpoint (or discovery), and a token endpoint (or discovery); `device_code`
  requires a client id, a device authorization endpoint (or discovery), and a
  token endpoint (or discovery), and forbids `OAuth2ClientSecret` (`IM001`). A
  literal `OAuth2AccessToken` skips discovery and token acquisition for every
  flow and relaxes the endpoint and client-id requirements, but the
  `OAuth2Provider` message must be present and every provided provider value
  is still validated fail-closed. The `device_code` client-secret prohibition
  applies even with a literal `OAuth2AccessToken`. A literal
  `OAuth2RefreshToken` still requires a token endpoint and client id.
- If the application supplied no family key (the anonymous candidate) and the
  sidecar sets `required`, the host selects that family and acquires its
  material using the sidecar's provider metadata. This is how a DSN whose
  provider needs OAuth2 works without the application knowing the endpoints.
- If the application supplied an explicit family and the sidecar does not
  list it, or lists a different `required`, the connect is rejected by the
  sidecar with `SQL_ERROR`/`28000`; the host does not silently switch
  families.
- A genuine exchange transport failure (a channel, TLS, or protocol failure
  the host observes instead of a deadline expiry) is `08001`; expiry of the
  exchange's `SQL_ATTR_LOGIN_TIMEOUT` deadline is `HYT00`. A `success = false`
  reply is surfaced on the DBC with its own `sql_state` and no `connect` is
  sent. A malformed reply is `HY000`.

The exchange is authoritative for OAuth2 provider configuration and the
sidecar's acceptance: the sidecar still validates the material it receives on
`connect`.

**Sidecar-driven OAuth2 discovery.** `OAuth2Provider` gains `discovery_url`
(field 7) and `device_authorization_endpoint` (field 8). Both are optional; the
addition is wire-compatible and needs no version bump. The host reads the
fields only when the sidecar advertises `supports_auth_config`; a sidecar that
does not advertise it cannot satisfy an OAuth2 connect (`IM001`), and one that
advertises it but omits the `oauth2` message is also `IM001` (merge rules).
`default_scope` remains the full space-delimited scope string; there is no
repeated-scopes field in v1.

- Precedence: a sidecar `discovery_url` wins over a sidecar `issuer`; the host
  fetches exactly the supplied URL instead of
  `<issuer>/.well-known/openid-configuration`; and no discovery runs when the
  provider endpoints already satisfy the selected flow. There is no
  connection-string discovery point (decision 2). The discovery cache key,
  issuer matching, TTL, single-flight, and token-failure re-fetch rules are
  unchanged (decision 6).
- The sidecar never supplies a client secret, refresh token, or access token.

**Sidecar-supplied token-response field names.** Some IdPs do not use the
RFC 6749 §5.1 token-response names. `OAuth2Provider.token_response_fields`
(field 9) is an optional map of JSON key names plus an expiry mode; both are
wire-compatible additions with no version bump and are read only when the
sidecar advertises `supports_auth_config`.

- The five names default to `access_token`, `token_type`, `expires_in`,
  `refresh_token`, and `scope`. An absent field, an empty string, or an
  `OAUTH2_EXPIRY_MODE_UNSPECIFIED` (or `RELATIVE_SECONDS`) expiry mode keeps
  the standard behavior. The map applies to every token response the host
  parses: the authorization-code exchange, client credentials, the refresh
  grant, and the device-code poll.
- Precedence: the sidecar map is the only source; there is no connection-string
  key for these names. The application's literal `OAuth2AccessToken` and
  `OAuth2RefreshToken` pass-through is unchanged and parses no response.
- The map names JSON keys only. The sidecar never supplies an access token,
  refresh token, client secret, or scope value: the values come from the IdP
  response, and the client secret comes only from the application.
- Validation: a non-empty name is 1 to 128 UTF-8 bytes and contains no C0
  control character (U+0000 to U+001F) or DEL (U+007F). The five effective
  names are distinct and none is `error`, which is reserved for the OAuth
  error object. An effective name may not reuse another slot's reserved RFC
  6749 default name (`access_token`, `token_type`, `expires_in`,
  `refresh_token`, `scope`), so the host can never read the IdP's
  `refresh_token` as the access token or otherwise cross-map slots; for
  example, `access_token = "refresh_token"` is `IM001`. An invalid name, a
  reserved cross-name, or an unknown expiry-mode value is `IM001` before any
  token request; it is validated whenever the sidecar provider is consumed,
  even when a literal access token means no response is parsed (the same
  fail-closed rule as `discovery_url`). Diagnostics name the field category,
  never the name value or the response body.
- Absent-field fallbacks are unchanged. A response missing the effective
  access-token or token-type key, or carrying a non-`Bearer` token type, is
  `HY000`. A missing (or null) `expires_in` keeps `expires_at = 0`, so the
  token is not reused as fresh. A missing `refresh_token` keeps today's
  fresh/interactive fallback: client credentials re-acquire, authorization
  code re-runs the interactive flow, and a literal `OAuth2RefreshToken` is
  used as before. A missing `scope` records no scope.
- Expiry mode: `relative_seconds` computes `expires_at = receipt time +
  expires_in`; `absolute_unix_seconds` uses `expires_in` directly as
  `expires_at`. In both modes the value is a non-negative integer or a string
  that parses as one; a negative, fractional, non-numeric, or unparseable
  value is `HY000` (malformed response). An absolute value in the past leaves
  the token already expired, so it is not reused and takes the ordinary
  refresh or fresh-acquisition path. The 60-second reuse margin, cache
  partition, and persisted `expires_at` rules are unchanged, and
  `OAuth2Auth.expires_at_unix_seconds` carries the computed value (0 for
  unknown).

**Accepted residual: sidecar-authoritative provider trust.** The
sidecar is admin-configured and trusted for OAuth2 provider settings; the host
adds no same-origin, scope-subset, or app-endpoint-beside-app-secret rule
(finding G6-3 accepted by design). The host still validates every provider
value it consumes before any network request: a non-empty
`authorization_endpoint`, `token_endpoint`, `device_authorization_endpoint`, or
`discovery_url` must be an absolute `https` URL with a host, no user info, and
no fragment (`IM001`), and endpoints in a fetched discovery document must be
`https` (`HY000`). The provider `issuer` is not an endpoint and is not
https-validated at configuration time; an issuer-derived discovery URL still
passes the https transport check before any request, and a fetched document's
`issuer` must match after one trailing slash is normalized (`IM001`, existing
behavior). An application's `OAuth2ClientSecret` or `OAuth2RefreshToken` is
sent only to the admin-configured token endpoint over `https`. Diagnostics name
the failing field, never a URL or supplied value.

### 5. OAuth2 configuration surface

OAuth2 is selected by any remaining host-side `OAuth2*` key (decision 1).
The sidecar is the admin-configured source of truth for OAuth2 provider and
client configuration (owner decision 2026-12-17): endpoints, discovery, issuer,
client id, flow, client authentication, scope, redirect URI, and timeouts come
from `AuthConfigResponse.oauth2` (decision 4). A connection string or DSN that
sets a sidecar-owned provider key is `IM001` before inference and before the
auth-config exchange (decision 2). All keys are ASCII case-insensitive
connection-string/DSN attributes.

**Sidecar-owned OAuth2 provider keys (presence is `IM001`).**

`OAuth2Preset`, `OAuth2Flow`, `OAuth2ClientId`, `OAuth2ClientAuth`,
`OAuth2DiscoveryUrl`, `OAuth2Issuer`, `OAuth2AuthorizationEndpoint`,
`OAuth2TokenEndpoint`, `OAuth2DeviceAuthorizationEndpoint`, `OAuth2Scope`,
`OAuth2RedirectUri`, `OAuth2HttpTimeoutMs`, `OAuth2InteractiveTimeoutMs`.

The diagnostic names the key and says the sidecar owns OAuth2 provider
configuration; it never includes the value. The keys are presence-only (an
empty value is still rejected) and are rejected even when a valid host-side key
is also present. There is no override and no fallback to the sidecar's value.
Removed keys are checked first (decision 2).

**Host-side OAuth2 keys (unchanged).**

| Key | Required | Meaning |
|---|---|---|
| `OAuth2ClientSecret` | conditional | secret for a confidential client; required for client credentials, forbidden for `device_code` |
| `OAuth2AccessToken` | no | literal pre-acquired access token (decision 2) |
| `OAuth2RefreshToken` | no | literal pre-acquired refresh token (decision 2) |
| `OAuth2Proxy` | no | `system` (default when absent or empty), `none`, or an explicit `http://host:port` |

`UID` remains a host-side key (Basic, UID-only, or token-cache partition). A
client secret, access token, refresh token, or proxy is never taken from the
sidecar.

**Provider fields (`AuthConfigResponse.oauth2`, decision 4).**

| Field | Default | Meaning and rules |
|---|---|---|
| `issuer` | absent | OIDC issuer for discovery when `discovery_url` is absent; the document's `issuer` must match it after one trailing slash is normalized, else `IM001`; not an endpoint, so not https-validated as a key (the discovery fetch is still https-only) |
| `authorization_endpoint` | absent | https when non-empty; required (or discovered) for authorization code |
| `token_endpoint` | absent | https when non-empty; required (or discovered) for every flow except a literal access token |
| `default_scope` | absent | full space-delimited scope string |
| `default_client_id` | absent | public client id, never a secret; required (or relaxed for a literal token) per flow |
| `flows` | empty | supported flows; every entry must be a known concrete `OAuth2Flow` value (`AUTHORIZATION_CODE`, `CLIENT_CREDENTIALS`, `DEVICE_CODE`); an unknown or `OAUTH2_FLOW_UNSPECIFIED` entry is `IM001`; when non-empty, the effective default flow must be listed, else `IM001`; empty means no restriction |
| `discovery_url` | absent | exact discovery document URL; https when non-empty; wins over `issuer`; no discovery runs when the provider endpoints satisfy the flow |
| `device_authorization_endpoint` | absent | https when non-empty; required (or discovered) for `device_code` |
| `token_response_fields` | RFC 6749 names | JSON key-name map and expiry mode; validation and reserved cross-name rule in decision 4 |
| `default_flow` | `AUTHORIZATION_CODE` | `UNSPECIFIED` means `AUTHORIZATION_CODE`; `AUTHORIZATION_CODE`, `CLIENT_CREDENTIALS`, or `DEVICE_CODE`; an unknown enum value is `IM001` |
| `client_auth` | `BASIC` | `UNSPECIFIED` means `BASIC`; `BASIC` or `POST`; an unknown enum value is `IM001` |
| `redirect_uri` | `http://127.0.0.1:<ephemeral>/callback` | loopback-only when the effective flow is authorization_code; ignored (not validated) for client_credentials and device_code |
| `http_timeout_ms` | 30000 | 0 means 30000; a non-zero value is the HTTP deadline in milliseconds |
| `interactive_timeout_ms` | 300000 | 0 means 300000; a non-zero value bounds the consent wait in milliseconds |

The OAuth2/OIDC provider HTTPS connection trusts the Windows system trust
store only. There is no external PEM trust-root key: `OAuth2CaFile` and
`OAuth2CaCert` are removed from the accepted surface, and a connection string
that still supplies either is `IM001` (fail closed) rather than silently
falling back to the system store.

- The effective flow is `default_flow` (`UNSPECIFIED` means
  `AUTHORIZATION_CODE`). There is no host preset table: the sidecar selects the
  flow and supplies the provider settings.
- `client_credentials` requires a client id, `OAuth2ClientSecret`, and a token
  endpoint (or discovery). `authorization_code` requires a client id, an
  authorization endpoint (or discovery), and a token endpoint (or discovery);
  the client secret is optional for a public client using PKCE. `device_code`
  requires a client id, a device authorization endpoint (or discovery), and a
  token endpoint (or discovery). It is a public-client flow in v1: a configured
  `OAuth2ClientSecret` is `IM001` and no client authentication is sent; PKCE,
  the provider `redirect_uri`, and the loopback callback do not apply.
- A literal pre-acquired token (`OAuth2AccessToken`) skips discovery and token
  acquisition for every flow, including `device_code`; the token is sent as-is
  with unknown expiry. The provider message must still be present and every
  provided provider value is still validated fail-closed. The `device_code`
  client-secret prohibition still applies. A literal `OAuth2RefreshToken` may
  be used for a silent refresh and still requires a token endpoint and client
  id. The removed `OAuth2AccessTokenFile`/`Env` and
  `OAuth2RefreshTokenFile`/`Env` keys are `IM001` (decision 2).
- `client_auth` selects how a configured secret is presented at the token
  endpoint: HTTP Basic (default, RFC 6749 §2.3.1) or form
  `client_secret_post`. A public client sends only `client_id`.
- Provider validation is fail-closed as `IM001`: an unknown `default_flow` or
  `client_auth` enum value, an unknown or `OAUTH2_FLOW_UNSPECIFIED` `flows`
  entry, a non-empty `flows` list that omits the effective default flow, a
  non-https `discovery_url` or provider endpoint when non-empty, an invalid
  `redirect_uri` for the authorization-code flow, a missing required provider
  setting for the effective flow, a `device_code` flow with a configured
  `OAuth2ClientSecret`, and an invalid `token_response_fields` map (including
  the reserved cross-name rule). The provider `issuer` keeps the existing
  issuer rules. A malformed reply enum in `methods` or `required` is `HY000`.
  A provided provider value is validated even when the selected flow makes no
  request (a pre-acquired access token), except that `redirect_uri` is ignored
  for client_credentials and device_code.
- A redirect URI must be `http` on a loopback host (`127.0.0.1`, `[::1]`, or
  `localhost`), have no query or fragment, and default its path to `/callback`;
  a non-loopback, `https`, or custom-scheme redirect is `IM001`. Desktop
  loopback is the only supported OAuth2 redirect (owner decision 2026-12-17;
  decision 12 is superseded and removed).
- A vendor preset catalog is not part of v1: provider metadata comes only from
  the sidecar's auth-config (decision 4). It is deferred (decision 10).
- The token-response field names are not connection-string keys. The map comes
  only from `AuthConfigResponse.oauth2.token_response_fields` (decision 4); an
  absent provider map keeps the RFC 6749 names.
- There is no external trust-root configuration. The provider certificate
  chain is validated against the Windows system trust store; hostname
  verification, certificate validity, key usage, and chain building are always
  enforced. There is no skip-verify, ignore-unknown-CA, plaintext, or other
  relax-validation option, and none may be added. A supplied `OAuth2CaFile` or
  `OAuth2CaCert` is `IM001` naming the system store as the only trust source;
  it is never silently ignored, so a user is not misled into believing
  certificate pinning is active.
- `OAuth2Proxy` is `system` (the default when absent or empty), `none`, or an
  explicit `http://host:port`. The scheme is case-insensitive; the port is
  required and must be `1..=65535`; a DNS name, an IPv4 literal, or a
  bracketed IPv6 literal is accepted. Userinfo, a path (including a trailing
  `/`), a query, or a fragment is `IM001`, and any other value is `IM001`.
  `https://host:port` is deferred and is `IM001`; the proxy is reached in
  plaintext and tunnels only `https` endpoints. There is no proxy-credential
  key in v1.
- The proxy is a transport (egress) setting only: it does not enter the token
  cache partition key (decision 6) and does not change any request field. It is
  validated whenever present, even when the selected flow makes no HTTP request
  (a pre-acquired access token), so a bad value is `IM001` rather than an
  ignored key. Because any remaining `OAuth2*` key selects the OAuth2 family
  (decision 1), a proxy key alone still requires a satisfiable flow.

### 6. OAuth2 acquisition, cache, and refresh

**Discovery.** When an endpoint is absent, the host discovers it. The discovery
point comes from the sidecar provider: `OAuth2Provider.discovery_url` when
non-empty, else `OAuth2Provider.issuer`. There is no connection-string
discovery point (decision 2). `discovery_url` wins over `issuer`. The host
fetches a discovery URL exactly as supplied over HTTPS; for an issuer it
fetches `<issuer>/.well-known/openid-configuration`. No discovery runs when the
provider endpoints already satisfy the selected flow.

If a provider issuer is supplied, the document's `issuer` must match it exactly
after exactly one trailing slash is normalized; a mismatch is `IM001`. If no
issuer is supplied, the document's `issuer` becomes the effective issuer and no
match is performed. `authorization_endpoint`, `token_endpoint`, and
`device_authorization_endpoint` must be https when present. The
authorization-code flow requires `authorization_endpoint` and `token_endpoint`;
the device-code flow requires `token_endpoint` and
`device_authorization_endpoint`. Missing required metadata or a non-https
advertised endpoint is `HY000`; a non-https provider endpoint or provider
`discovery_url` is `IM001`. A network or TLS failure is `08001`.

**Discovery cache.** Metadata is cached under a discovery cache key in a
process-global, in-memory cache; nothing is persisted, and a new process
fetches again. The key is the normalized supplied provider issuer when one is
configured, else the exact discovery URL. The document's issuer does not key
the entry, so a fetch that adopts it does not move the entry.

- **TTL.** An entry is fresh while `now - fetched_at < 300 seconds`, where
  `fetched_at` is the monotonic time the fetch completed. A fresh entry is
  served without a request. At `now - fetched_at >= 300 seconds` the entry is
  stale: the next acquisition re-fetches, and a successful fetch resets
  `fetched_at`. The TTL is fixed at five minutes in v1; it has no configuration
  key.
- **Expiry failure.** A stale entry is not served while its re-fetch runs. If
  the re-fetch fails, the error is the ordinary discovery mapping — malformed
  JSON or a missing or non-https required endpoint is `HY000`, an issuer
  mismatch is `IM001`, a network or TLS failure is `08001` — and the entry is
  discarded, so the next acquisition fetches again instead of serving metadata
  past its TTL.
- **Single-flight.** Concurrent acquisitions that need discovery for the same
  discovery cache key — a cold fetch, an expiry re-fetch, or a token-failure
  re-fetch — share one in-flight HTTP request and observe the same result or
  the same failure.
- **Token-failure trigger.** When a token request (code exchange,
  client-credentials, refresh, or device-code poll) against an endpoint
  supplied by discovery fails with a transport error (`08001`: network, TLS,
  or timeout), the host re-fetches that discovery entry's metadata once,
  best-effort, so a later acquisition uses the new endpoints. The current call
  still surfaces
  its original `08001` and does not retry the token request. A successful
  re-fetch replaces the cached metadata and resets `fetched_at`; a failed
  re-fetch keeps the previous metadata unchanged and does not replace the error
  being reported. A token failure that is not a transport error — an OAuth
  `error` classified by decision 8, a malformed response (`HY000`), or a
  non-success HTTP status from the endpoint — does not trigger a re-fetch. A
  endpoint supplied directly by the provider never triggers one: discovery is
  not consulted, so there is nothing to re-fetch.

**Token requests.**

- Client credentials: `POST` to the token endpoint with
  `grant_type=client_credentials` and `scope` when set, plus the client
  authentication selected by the provider `client_auth`.
- Authorization code: generate a `code_verifier` of 43-128 characters from a
  CSPRNG and `code_challenge = base64url(SHA-256(verifier))` (S256 only;
  `plain` is rejected). Generate a CSPRNG `state`. Open the system browser at
  the authorization endpoint with `response_type=code`, `client_id`,
  `redirect_uri` (the provider `redirect_uri`, or its default), `scope`,
  `state`, `code_challenge`, and `code_challenge_method=S256`. Receive exactly
  one callback on the loopback listener, validate `state`, then exchange the
  `code` with `grant_type=authorization_code`, `code`, `redirect_uri`,
  `client_id`, `code_verifier`, and the client secret when configured.
- The token response is read through the effective field map
  (decision 4, **Sidecar-supplied token-response field names**): the RFC 6749
  names unless the sidecar supplies `OAuth2Provider.token_response_fields`.
  It must carry the effective access-token and token-type keys, and the type
  must be `Bearer` (case-insensitive); a missing or different value is `HY000`
  (malformed response). The effective `expires_in` and `refresh_token` keys
  are optional, and a missing `expires_in` keeps `expires_at = 0` (unknown
  expiry). In `absolute_unix_seconds` mode the value is an absolute Unix
  timestamp rather than a duration; a past value is already expired and is
  not reused. An OAuth `error` response is classified by its `error` code
  (decision 8), never by echoing the raw body.

**Device authorization (RFC 8628).**

- The device flow `POST`s to the device authorization endpoint with form
  `client_id` and, when set, `scope`. It sends no client secret, no PKCE
  `code_verifier`, and no `redirect_uri`.
- The response must carry `device_code`, `user_code`, `verification_uri`, and
  a positive `expires_in`; `verification_uri_complete` and `interval` are
  optional, and an absent `interval` means 5 seconds. A missing required
  field, bad JSON, or a non-success HTTP status without an OAuth `error` is
  `HY000`; a non-success status with an `error` is classified by its code and
  is `28000` (decision 8); a network or TLS failure is `08001`.
- The host presents `user_code` and `verification_uri` (decision 7) and polls
  the token endpoint with
  `grant_type=urn:ietf:params:oauth:grant-type:device_code`, `device_code`,
  and `client_id`, waiting at least `interval` seconds before the first poll
  and between later polls. Each HTTP request is bounded by the provider
  `http_timeout_ms` (default 30000; a timeout is `08001`).
- `authorization_pending` keeps polling at the current interval. `slow_down`
  adds 5 seconds to the interval and keeps polling. `access_denied` and
  `expired_token` end the flow with `28000`; any other OAuth `error` is
  classified by its code and is also `28000`, never by echoing the raw body.
  A malformed token response is `HY000`.
- Polling ends at the device code's `expires_in` (`28000`, expired) or at the
  provider `interactive_timeout_ms` (`HY008`, default 300000), whichever is
  reached first. No poll is retried after the bound.
- A successful token response follows the token-response rules above. The
  `device_code` is single-use and is neither reused nor persisted.

**Enterprise HTTP policy.** Every OAuth2 HTTP request (discovery, token,
device authorization, and polling) uses the system trust store and one proxy
policy, built once from the validated host-side keys and provider values and
passed to the `HttpTransport` seam with each request.

- **TLS.** The server certificate chain is validated against the Windows
  system trust store. There is no per-connection root set and no configuration
  that replaces or extends the store. Hostname verification, certificate
  validity, key usage, and chain building are always enforced. There is no
  skip-verify flag, no ignore-unknown-CA or other relax-validation flag, no
  plaintext mode, and no configuration that disables validation. A supplied
  `OAuth2CaFile` or `OAuth2CaCert` is a configuration defect (`IM001`), not a
  fallback. A server certificate that does not chain to the system store, does
  not match the endpoint host, or is otherwise invalid is `08001`.
- **Proxy.** `system` uses WinHTTP's automatic proxy configuration (the
  machine or user WinHTTP proxy settings, automatic detection including a PAC
  file or WPAD, and the system bypass list). `none` connects directly and
  ignores that configuration. An explicit `http://host:port` proxy is used for
  every OAuth2 request and has no bypass list; it is reached in plaintext and
  tunnels only `https` endpoints. An `https://` proxy is deferred and is
  `IM001`. The endpoint stays `https` end to end; a proxy never terminates the
  endpoint TLS and never downgrades it to plaintext.
- **Endpoints.** Every provider or discovered endpoint is an absolute `https`
  URL with a non-empty host; the scheme is case-insensitive and the port
  defaults to 443. A userinfo component or a fragment is `IM001`. A query
  component is preserved for every endpoint as an explicit host rule (RFC 6749
  §3.1 permits one on the authorization endpoint). A configured proxy never
  relaxes this: an `http` endpoint is `IM001` even when a proxy is set, and the
  endpoint is never reached in plaintext.
- **Proxy authentication.** The host adds no proxy-credential key or source,
  sends no `Proxy-Authorization` on an explicit proxy, and never prompts. Under
  `system`, WinHTTP's automatic proxy handling may reuse ambient system proxy
  authentication (WPAD, NTLM, and similar); that is system configuration, not
  a host credential, and the host neither exposes nor stores it. A proxy that
  still demands credentials the system cannot supply surfaces as `08001`; an
  explicit proxy that answers 407 or refuses the CONNECT tunnel is `08001`, as
  are a DNS, TCP, TLS, or timeout failure at the proxy or endpoint. A
  non-success HTTP status from the endpoint itself keeps the flow's ordinary
  mapping (decision 8).
- **Transport requirement.** The production transport must honor the selected
  proxy policy and validate TLS against the system store. It must not relax
  validation or silently downgrade when it cannot express a configured proxy;
  that case is `IM001` (the driver does not support the configuration). The
  seam has no insecure or plaintext policy variant and no custom-root variant.
  `ScriptedTransport` observes the policy on every request as `System` (TLS)
  and as `System`, `None`, or the explicit host and port (proxy).

**Cache.** The token cache has two tiers. The first tier is in-memory and
process-global and applies the rules in this paragraph. The second tier is the
protected persistent store in **Persistent cache (protected store)**; it is
consulted only after an in-memory miss and never changes the in-memory rules.
An entry is partitioned by a SHA-256 key over the client identity and grant:
issuer (or token endpoint), client id, scope, flow, a hash of the client
secret, and the application `UID` when supplied. A device-code entry uses
`flow=device_code` with no secret hash, so it cannot collide with an
authorization-code entry for the same client and scope. Entries hold the
access token, expiry, refresh token, and scope; they are zeroized on
eviction, expiry, or process exit. A token with a known expiry is reused
while `expires_at - now > 60 seconds`; a token with an unknown expiry (a
response without `expires_in`) is not reused from the cache. Concurrent
connects with the same partition key share one acquisition (single-flight)
within a process; the persistent tier adds no cross-process lock.

**Persistent cache (protected store).** v1 adds a second-tier store that
survives process exit, so a later process can reuse an interactive grant
without opening a browser again. It is host-local and adds no wire field.

- **Store.** A per-user DPAPI-protected file store under
  `%LOCALAPPDATA%\flex-odbc\oauth2-token-cache\`, one file per partition key
  named `<lowercase hex of the 32-byte key>.bin`. `CryptProtectData` protects
  each file with user scope and a fixed application entropy value, with no UI
  (`CRYPTPROTECT_UI_FORBIDDEN`); `CryptUnprotectData` is the only reader. The
  production adapter lives in `sdk/src/platform.rs` behind the
  `ProtectedTokenStore` seam (`load(key, now)`, `save(key, entry, now)`, and
  `delete(key)`) in `sdk/src/oauth/protected_store.rs`. `CacheKey` keeps the
  non-secret flow beside its digest so the store can validate the payload, and
  `now` is the same injected Unix-seconds clock the in-memory tier uses.
  Windows Credential Manager is rejected:
  its 2,560-byte credential blob can be smaller than a JWT access token plus a
  refresh token, its entries are user-visible and user-deletable in the
  Credential Manager UI, it roams with a roaming profile, and it offers no
  atomic per-entry replacement with metadata. No persistence is rejected too:
  it forces a new interactive consent in every process and defeats the
  cross-process purpose of the cache; the DPAPI file keeps the same per-user
  protection as Credential Manager without its limits.
- **What is persisted.** Only an entry the host acquired through the
  authorization-code or device-code flow that carries a non-empty
  `refresh_token` and a known `expires_at` (`expires_in` present). The
  plaintext payload is a fixed binary layout: the 8-byte version tag
  `FXOTOK01`, the 32-byte partition key, a one-byte flow tag (`1` for
  authorization_code, `2` for device_code), u32-little-endian-length-prefixed
  UTF-8 `access_token`, `token_type`, `refresh_token`, and `scope`, then
  little-endian u64 `expires_at` and `last_written_at` Unix seconds, with no
  trailing bytes. A different tag is a version mismatch. Nothing else is
  stored: no client secret,
  no `code_verifier`, no `state`, no in-flight `device_code`, no `UID` text,
  and no issuer text. Client-credentials entries (re-acquirable without
  interaction), entries without a refresh token, entries with unknown expiry,
  and every static credential family (`AccessToken`, `ApiKey`, `PWD`, an
  explicit `OAuth2AccessToken`) stay in-memory only and are never written.
  A literal token is never cached.
- **Adjacent secret storage stays out.** Save-password, DSN secret
  persistence, encrypted client-secret storage, and Windows Credential
  Manager remain out of scope: ADR 0005 still stores no secret in a DSN, and
  this store holds only host-acquired OAuth2 tokens.
- **Key validation.** The file name is the current connection's partition key,
  recomputed from issuer (or token endpoint), client id, scope, flow, the
  client-secret hash, and the application `UID`. After decryption the embedded
  key and flow must equal the recomputed key; a mismatch, wrong version tag,
  malformed payload, non-`Bearer` token type, or any trailing byte is treated
  as a miss and the file is deleted. A different client, scope, secret, `UID`,
  or flow therefore never reads the entry, and a file copied to another name
  is rejected. A file that also fails to decrypt (another user's ciphertext,
  random bytes, or tampering) is likewise a miss and is deleted best-effort;
  the observable contract is the miss, never a particular DPAPI error code.
- **Load and reuse.** The store is read only on an in-memory miss, under the
  existing key single-flight. A loaded entry enters the in-memory tier and
  then follows the ordinary rules: a known-expiry token is reused while
  `expires_at - now > 60 seconds`; an expired entry with a refresh token is
  refreshed; an entry whose access token is expired and has no refresh token
  is discarded. A persisted entry never bypasses the 60-second margin and
  never suppresses a required interactive flow. Concurrent processes do not
  share a lock: each may load and refresh, and with refresh-token rotation the
  loser gets `invalid_grant` and follows the decision-6 fallback (a fresh flow
  only when the connect permits interaction).
- **Write.** A successful acquisition or refresh of a persistable entry writes
  the file atomically: a unique temporary file in the same directory, flushed,
  then `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH`.
  A rotated refresh token replaces the file in the same write, including one
  rotated by the reactive mid-session refresh (**Mid-session refresh
  (reactive)**). The plaintext serialization buffer is zeroized after
  protection, and the `CryptUnprotectData` output buffer is zeroized before
  `LocalFree`. A failed write leaves the previous file intact and is ignored.
- **Expiry and eviction.** `last_written_at` is reset on every successful
  write and is the authoritative age check on load: an entry is deleted when
  `now - last_written_at >= 30 days`, when validation or decryption fails, or
  on `invalid_grant` as below. A directory scan on write uses the file
  last-write time (set by the atomic replace) to delete files at or past the
  30-day cap and, when more than 64 remain, the oldest files until 64 remain;
  it never decrypts every file. The 30-day cap, the 64-entry bound, and the
  directory are fixed in v1 and have no configuration key.
- **`invalid_grant` invalidation.** An `invalid_grant` on a refresh deletes the
  persisted entry as well as evicting the in-memory one, before the decision-6
  fallback. No other rejection invalidates it: a `28000` from the sidecar or
  data source after acquisition leaves both tiers unchanged. There is no
  logout surface; a user removes the directory, and a later acquisition
  simply stores a new entry.
- **Store unavailable.** Any failure — `LocalAppData` unresolved, directory
  creation or ACL denied, `CryptProtectData`/`CryptUnprotectData` failure, a
  locked file, disk full, a read-only profile, or a container without DPAPI —
  degrades the cache to its in-memory tier. A missing file is a miss; a file
  that fails decryption or validation is deleted best-effort and is a miss.
  A failed save after a successful acquisition changes nothing. The seam must
  not panic: every adapter failure, including an unexpected OS error, becomes
  a miss or a no-op, because a panic would surface through the FFI guard as a
  failed connect. Persistence failure never fails the connect and posts no
  diagnostic. Denying write access to the directory is the operational
  opt-out; v1 adds no configuration key to disable persistence.
- **Test override.** `FLEX_ODBC_OAUTH_CACHE_ROOT`, when set to a non-empty
  value, replaces the `%LOCALAPPDATA%` cache directory; empty means unset. It
  is a test/deployment override in the
  same sense as `FLEX_ODBC_ODBCINST_ROOT`; production never sets it. The
  default gate points it at a throwaway directory, and hermetic tests use the
  seam instead of the real store.
- **Threat model.** Protected: another local user, who lacks the user's DPAPI
  master key; an offline disk or backup copy of the ciphertext on another
  account or machine, unless the master key is included or roamed; casual
  file inspection; logs and diagnostics, which never contain a token. Not
  protected: any process in the same user's security context, including
  malware, a debugger, and the application itself, which can call
  `CryptUnprotectData` and can already read the live token and the connection
  string from memory; an administrator who extracts the master key; and a
  compromised authorization server. A standard roaming profile does not roam
  `LocalAppData`, but a redirected `LocalAppData` or roaming DPAPI master keys
  can make the ciphertext decryptable on another machine for the same user —
  treat such a profile as secret-bearing. A backup that contains the DPAPI
  master key can recover the tokens; a ciphertext-only backup cannot. The
  file name is a SHA-256 partition digest that includes the client-secret
  hash; it is not treated as secret, and a low-entropy client secret could be
  brute-forced offline from the name, which v1 accepts because client secrets
  are expected to be high-entropy. Timestamps are absolute UTC; a manipulated
  system clock can extend the
  apparent lifetime but not an access token's validity at the data source.

**Refresh.** An expired entry with a refresh token is refreshed with
`grant_type=refresh_token`; a rotated refresh token replaces the cached one.
An `invalid_grant` response evicts the entry and falls back to a fresh flow,
which is interactive only when the connect call allows it (decision 7).
Without a refresh token or a permitted interactive flow, the connect fails
with `28000`.

**Mid-session refresh (reactive).** v1 supports exactly one mid-session path:
the sidecar signals a rejected access token on an operation response, and the
host acquires a fresh token, sends it, and retries the failed operation once.
The host does **not** proactively refresh near expiry; the 60-second reuse
margin above is a connect-time cache rule, never an operation trigger. The
frozen wire shape, host rules, sidecar behavior, tests, and SQLSTATEs are in
`docs/test-specs/phase-8/auth-refresh-wire.md`.

- **Capability.** `HelloRequest.supports_auth_refresh = 7` says the host can
  send a refresh; `HelloResponse.supports_auth_refresh = 7` says the sidecar
  can accept one. The feature is enabled only when both bits are true.
  `PROTOCOL_VERSION` stays 1; this is capability negotiation, like
  cancellation (ADR 0002).
- **Signal.** When the data source rejects the connection's access token during
  a data operation, the sidecar returns the operation's ordinary reply
  (`OperationResponse`, or `GetInfoResponse` for `get_info`) with
  `success = false` and `sql_state = "28000"`, having performed no part of the
  operation and changed no state. Only an OAuth2 connection with the capability
  enabled treats that reply as a refresh trigger; every other family and every
  other SQLSTATE is surfaced unchanged. `describe_param`'s own reply is not a
  trigger.
- **Wire.** The envelope gains `Request.refresh_auth = 37` carrying
  `RefreshAuthRequest { connection_id, auth }` (`auth` is the
  access-token-only `OAuth2Auth`) and `Response.refresh_auth = 15` carrying
  `RefreshAuthResponse { success, sql_state, error_message }`. The refresh is an
  ordered data-channel request, not an out-of-band control frame; it takes the
  normal round-trip slot and is bounded by `ipc.timeout.ms`. The sidecar checks
  the connection is open, replaces the held token atomically, zeroizes the
  previous copy, and answers `success = true`; an unknown or closed connection
  is `08003`, malformed material is `HY000`, and either leaves the held token
  unchanged.
- **Acquisition and retry.** The host discards the rejected token, never
  reuses it, and acquires non-interactively: a different unexpired token
  refreshed by another connection for the same partition key, or `grant_type=
  refresh_token` with a cached refresh token (a rotated token replaces the
  cached one). It never opens a browser, displays a device code, prompts, or
  repeats a client-credentials grant. It sends only the new access token, then
  resends the same logical operation once under a new `request_id`. A second
  `28000` is surfaced and not retried; there is no loop.
- **Failure.** A refresh acquisition failure (no refresh token, `invalid_grant`,
  an OAuth `error`, a malformed response, a network or TLS failure, or an HTTP
  timeout) is `28000` on the original operation and sends no frame;
  `invalid_grant` also evicts the cache entry. A `success = false` reply
  surfaces the reply's `sql_state` (`08003`, `HY000`, or the sidecar's own
  state) on the original operation and is not retried. A malformed
  `RefreshAuthResponse` is `HY000`. A transport failure or missed deadline on
  the refresh or retry is `08S01` under ADR 0002 and kills the sidecar; no
  retry follows a transport failure.
- **Cancel and deadline.** The application sees one blocking operation across
  the rejection, acquisition, refresh, and retry. A connection-level
  `SQLCancelHandle(SQL_HANDLE_DBC, dbc)` that wins anywhere in that span makes
  the original operation `HY008`, cancels the in-flight request, and suppresses
  the retry; the host registers the refresh and retry as the connection's
  in-flight request. A statement-level `SQLCancel` stays advisory (no frame,
  no abort), keeping its existing `SQL_SUCCESS`/`HYC00` rule. A canceled
  operation is never refreshed. Each request carries its
  own `ipc.timeout.ms` deadline; the retry does not inherit the original
  budget. The provider `interactive_timeout_ms` does not apply because
  acquisition is never interactive.
- **Lifetime and redaction.** The token is per connection; `SQLDisconnect`
  drops and zeroizes the sidecar's copy and ends refresh for that connection.
  The refreshed token and any rotated refresh token update the process-global
  in-memory cache and may be reused by a later connect. The refresh message
  carries only the access token, never the refresh token, client secret, or
  `code_verifier`, and no diagnostic or log includes a token value.

### 7. Interactive flow and NOPROMPT

The authorization-code flow and the device-code flow both need user consent;
the client-credentials flow and a pre-acquired token do not.

- `SQL_DRIVER_NOPROMPT` and `SQLConnect` never open a browser and never
  display a device code. A cached, unexpired access token, a silent refresh,
  the client-credentials flow, and a pre-acquired token are allowed;
  otherwise the connect fails with `SQL_ERROR`/`28000` and a diagnostic saying
  interactive consent is required. For `device_code` that check runs before
  any device authorization request, so no code is issued. A background
  service therefore uses client credentials, a pre-acquired token, or a
  configured refresh token.
- `SQL_DRIVER_PROMPT`, `SQL_DRIVER_COMPLETE`, and
  `SQL_DRIVER_COMPLETE_REQUIRED` may open the system browser or display a
  device code. The connect call's completion mode is the consent policy; there
  is no separate `OAuth2Interactive` key.
- Device code. The prompt completion modes present the code through a
  `DeviceCodePresenter` seam. The production presenter shows a Win32 message
  box with `user_code` and `verification_uri`; when `verification_uri_complete`
  is present it also opens the system browser at it. Because a message box
  blocks its thread, the production presenter shows it on its own thread while
  the connect thread polls, and the host dismisses it when polling ends. A
  failed `verification_uri_complete` launch is not fatal when the base URI and
  code are visible; a presenter that cannot display the prompt at all is
  `SQL_ERROR`/`HY000`. A test presenter records the prompt and returns
  immediately, so no real message box is opened. The device flow opens no
  loopback listener; the provider `redirect_uri` and PKCE do not apply.
- For the authorization-code flow, the loopback listener binds `127.0.0.1` on
  an ephemeral port unless the provider `redirect_uri` fixes the port, serves
  exactly one request, validates `state`, returns a minimal HTML page, and
  closes. A redirect URI must be
  `http` on a loopback host (`127.0.0.1`, `[::1]`, or `localhost`), have no
  query or fragment, and default its path to `/callback`; a non-loopback,
  `https`, or custom-scheme redirect is `IM001`. Desktop loopback is the only
  supported OAuth2 redirect (owner decision 2026-12-17; decision 12 is
  superseded and removed).
- The consent wait is bounded by the provider `interactive_timeout_ms`
  (default 300000) for both interactive flows. A timeout or a local
  cancellation is `SQL_ERROR`/`HY008`;
  a failure to launch the browser or the presenter is `SQL_ERROR`/`HY000`. The
  local cancellation is `SQLCancelHandle(SQL_HANDLE_DBC, ...)` from another
  thread (decision 11). The device flow also stops at the device code's
  `expires_in`, which is `28000` (decision 6). The application can retry.
- The browser launch is a `BrowserLauncher` seam so tests can drive the
  callback without a real browser; the device-code prompt is the
  `DeviceCodePresenter` seam for the same reason.

### 8. SQLSTATE mapping

| Condition | SQLSTATE |
|---|---|
| Host auth configuration defect: a sidecar-owned OAuth2 provider key (naming the key and sidecar ownership), unknown provider `default_flow`/`client_auth`/`flows` entry, a provider `flows` list omitting the effective default flow, a missing required provider setting for the flow, provider non-https endpoint/`discovery_url`, invalid provider `redirect_uri` for authorization code, a `device_code` flow with a configured client secret, an invalid provider `token_response_fields` map (including reserved cross-name), `PWD` without `UID`, a removed credential key (naming the replacement), a supplied `OAuth2CaFile`/`OAuth2CaCert` (naming the system store), issuer mismatch, an invalid `OAuth2Proxy` value or grammar, or an `https://` proxy | `IM001` |
| Sidecar lacks the capability bits for a selected family: `supports_auth_material` for an inferred Basic (`UID`/`PWD`), bearer, API-key, OAuth2, integrated, or certificate family; `supports_integrated_auth` for integrated and `supports_certificate_auth` for certificate (ADR 0011 §4); both `supports_auth_material` and `supports_auth_config` for any OAuth2 family (including a literal `OAuth2AccessToken`) | `IM001` |
| OAuth2 selected with an empty `methods` list or an absent `OAuth2Provider` message | `IM001` |
| Sidecar rejects the material at connect (family not accepted) | `28000` |
| Sidecar `AuthConfigResponse.success = false` | the reply's `sql_state` |
| Malformed `AuthConfigResponse` or `AuthMaterial` (including an unknown `AuthMethod` enum value in `methods` or `required`) | `HY000` |
| Auth-config exchange transport failure (channel, TLS, or protocol failure observed instead of a deadline expiry) | `08001` |
| Auth-config exchange login-timeout expiry (`SQL_ATTR_LOGIN_TIMEOUT`) | `HYT00` |
| Data source rejects Basic, UID-only, anonymous, bearer, API key, or OAuth2 material | `28000` |
| OAuth2 `access_denied`, `expired_token`, another device-flow OAuth error, state/PKCE mismatch, `invalid_grant` with no permitted fallback | `28000` |
| OAuth2 token, discovery, or device authorization endpoint network or TLS failure, including a failure or 407 at the configured proxy and a certificate that does not chain to the system store | `08001` |
| Malformed OAuth2 HTTP or JSON response (including a device authorization response missing a required field), or a missing/non-Bearer token type | `HY000` |
| Malformed authorization-code callback request (neither `code` nor `error`, an empty message, or an oversized message) | `HY000` |
| Interactive consent timeout or local cancellation | `HY008` |
| Browser launch or device-code presenter failure | `HY000` |
| Token rejected by the data source after connect | `28000` on that call |

`28000` is the ODBC "invalid authorization specification" state and is the
default for a credential the data source rejects. `IM001` remains the repo's
state for a host-side configuration defect and a sidecar capability gap (the
same rule ADR 0008 §5 uses for transport material); the reference defines
`IM001` as a Driver Manager state, so this reuse is a documented deviation.
`08001` is a connection-establishment failure;
expiry of the auth-config exchange's `SQL_ATTR_LOGIN_TIMEOUT` deadline is a
timeout rather than a connection-establishment failure, so it is `HYT00`
(a genuine channel, TLS, or protocol failure the host observes instead of
the deadline stays `08001`). `08S01` is reserved for the transport layer
(ADR 0002), not for data-source authorization. Mid-session token refresh is
not a connection-establishment path: its acquisition failures follow
decision 6 and surface `28000` on the operation, not `08001` (see
`docs/test-specs/phase-8/auth-refresh-wire.md`).

### 9. Secret handling and redaction

- All secret material is held behind the existing `Secret<T>` type
  (`sdk/src/secret.rs`), whose `Debug` is redacted and whose value is
  zeroized on drop. `AuthMaterial` construction uses it; the proto message
  itself cannot zeroize, so the host drops it promptly after send and the
  sidecar drops it after use (best effort).
- Diagnostics name the key that failed and never the value. A
  rejected credential is reported by category ("authentication failed"), with
  the OAuth `error` code when the authorization server supplied one, never
  the raw response body.
- The OAuth2 HTTP client logs only the endpoint host, the HTTP status, and
  the OAuth `error` code. It never logs `Authorization`, request or response
  bodies, `code`, `code_verifier`, `state`, `device_code`, `user_code`,
  `verification_uri`, `verification_uri_complete`, access or refresh tokens,
  `id_token`, `client_secret`, an API key, or a password. The device-code
  presenter shows `user_code` and the verification URI to the user by design;
  diagnostics and logs still never echo either, and the HTTP recorder keeps
  `device_code` by name only.
- **Redacted wire connection string.** The host redacts the connection string
  at the `auth_config` and `connect` send sites with
  `wire_connection_string(completed)`: `OAuth2ClientSecret`,
  `OAuth2RefreshToken`, `OAuth2AccessToken`, `CertificatePassword`, `PWD`,
  `ApiKey`, and `AccessToken` are dropped always (owner decision 2026-12-24:
  structured authentication is mandatory, so a secret never crosses the wire
  in the connection string). Every occurrence is dropped, brace-quoted values
  are one segment, and all other segments keep their original text and
  separators. An unparseable connection string is inferred Anonymous and
  sends no auth material; its lenient wire string is still redacted, so the
  secret keys are dropped and the sidecar sees no credential (it may reject
  the connect). `browse_connect` uses the same `wire_connection_string` and
  carries credentials in `BrowseConnectRequest.auth = 3` (additive, no
  `PROTOCOL_VERSION` bump; implemented by `browse-connect-structured-auth`,
  closing `DEF-2026-12-24-browse-connect-pwd-residual`). The
  application's `OutConnectionString` echo is unchanged. Neither the host nor
  the sidecar logs the received text, and no wire trace may print it.
- **Launch trust.** Launch mode rejects a non-loopback `--bind` value
  (`InvalidLaunchArgs`/`IM001`, reason only), and the launcher re-checks the
  launch executable's path and DACL immediately before every spawn: write
  means the write-specific file rights only, so read and execute ACEs are
  accepted, and write access is accepted only for the current user, the owner
  when an ACE uses `OWNER RIGHTS` and the owner is the current user,
  Administrators, or Local System (inherited ACEs count; every access-allowed
  ACE type, including object and callback ACEs, is checked; deny ACEs are
  ignored). A foreign write ACE, a NULL DACL, an oversized ACL, an
  enumeration failure, or an uninterpretable access-allowed ACE type is
  `InvalidLaunchPath`/`IM001` before a process is created. The per-child
  bearer token is 32 CSPRNG bytes encoded as 43 unpadded base64url characters,
  with the entropy buffer zeroized. Details are in ADR 0021 §5 and decision 9.
- `OAuth2AccessToken`, `OAuth2RefreshToken`, and `OAuth2ClientSecret` never
  appear in diagnostics, trace output, `Debug`, any recorded or logged HTTP
  body, or the `SQLDriverConnect` `OutConnectionString`.
- The `SQLDriverConnect` `OutConnectionString` echo redacts each supplied
  `OAuth2AccessToken`, `OAuth2RefreshToken`, and `OAuth2ClientSecret` value to
  `***`, even when the application supplied it. For every other secret,
  ADR 0005's rule applies: a secret is echoed only when the application
  supplied it, and a secret the application did not supply is never added.
  `PWD` echo behavior is unchanged. The echo is never logged.
- Token cache entries, the `code_verifier`, and the in-flight `device_code` are
  zeroized when dropped.

### 10. Deferred

Recorded in `docs/deferred.md`; none was required by the Phase 8
implementation, and each remains a v1 limitation:

- Vendor OAuth2 presets in the host. v1 provider metadata comes only from the
  sidecar's auth-config; there is no host preset table and no explicit provider
  key (owner decision 2026-12-17).
- Save-password, DSN secret persistence, and encrypted client-secret or
  Credential Manager storage. [ADR 0013](0013-protected-credential-storage.md)
  decides these stay out of scope in v1 and fixes the constraints a future
  protected store must satisfy; this ADR's no-persisted-secret rule is
  reaffirmed, not relaxed. The persistent protected token cache is no longer
  deferred as a design: decision 6 (**Persistent cache (protected store)**)
  freezes the DPAPI per-user file, its payload, partition-key validation, the
  30-day and 64-entry eviction, `invalid_grant` deletion, and the in-memory
  fallback, and the lane-1 task `8-oauth-protected-cache` landed that store.
  The host still never persists a client secret.
- A proactive mid-session token refresh near expiry. Mid-session refresh is no
  longer deferred as a design: decision 6 (**Mid-session refresh (reactive)**)
  freezes the reactive rejected-token path, the `refresh_auth` request/reply,
  the `supports_auth_refresh` capability bit, and the one-retry bound, and the
  lane-1 tasks `8-oauth-refresh-wire` and `8-oauth-refresh-samples` landed
  it. Proactive refresh stays out of v1.
- JWT bearer grant, token exchange, DPoP/token binding, and OAuth2 over
  mutual TLS to the data source are explicitly not supported and won't be done
  (owner decision 2026-12-24): none can be supported without a host-side
  change, and the implemented surface stays authorization code + PKCE, client
  credentials, device code, the refresh grant, and literal access/refresh
  tokens. Simple JWT bearer-token auth (a JWT access token presented as a
  bearer token, e.g. Trino's JWT authenticator) is already supported through
  `AccessToken` and `OAuth2AccessToken`. The device authorization grant is no
  longer deferred as a design: decisions 5-9 freeze its contract and the
  follow-up lane-1 task `8-oauth-device-code` landed it.
- Windows integrated authentication (`Trusted_Connection` / SSPI) and
  certificate-based data-source authentication.
- Encrypted client secrets, Windows Credential Manager, and certificate-store
  selection.
- OAuth2 proxy authentication and proxy-credential storage. The contract
  (decisions 5-6) supports `system`, `none`, and an explicit proxy with no
  host-configured credentials; under `system`, ambient system authentication
  is inherited. A proxy that requires credentials the system cannot supply is
  `08001`; an explicit proxy that answers 407 is `08001`.
- External PEM trust roots for OAuth2: `OAuth2CaFile` and `OAuth2CaCert` are
  not supported and are `IM001`. The Windows system trust store is the only
  source; there is no replace, augment, or certificate-store selection key,
  and no CA rotation or reload to design. A supplied CA key fails closed so a
  user is not misled into believing pinning is active.
- A real TLS OAuth2 test in the default gate. The hermetic gate drives the
  `ScriptedTransport` seam; a GH-runner-only tier provisions a test CA and
  installs it in the machine Root store for the duration of the test when a
  real HTTPS server is needed (see `docs/deferred.md`), and the default gate
  stays hermetic.
- A discovery-metadata TTL is no longer deferred as a design: decision 6
  (**Discovery cache**) freezes the fixed five-minute TTL, single-flight per
  issuer, and the expiry and token-failure re-fetch behavior, and the lane-1
  task `8-oauth-discovery-ttl` landed it.
- Cancel-during-connect is no longer an open design question: decision 11
  freezes the `SQLCancelHandle(SQL_HANDLE_DBC, ...)` contract and the
  lane-1 task `8-auth-cancel-connect` landed it; the consent and
  token-acquisition wait is now wakeable.
- Authorization policy (which principal may use which DSN) and audit logging;
  these are sidecar-owned. The gRPC authorization decision point landed per
  ADR 0007 §4a; remote audit-log shipping remains operator-owned.
- Custom-scheme redirect URIs are removed, not deferred: the owner decision of
  2026-12-17 makes desktop loopback the only supported OAuth2 redirect, and
  decision 12 is superseded. A custom-scheme provider `redirect_uri` is
  `IM001` for the authorization-code flow, and the sidecar-owned
  `OAuth2RedirectUri` key is `IM001`; the callback helper, named pipe, and
  setup registration are removed.
- Sidecar-supplied token-response field names and the expiry mode are no
  longer deferred as a design: decision 4 (**Sidecar-supplied token-response
  field names**) and decision 6 freeze the optional map, its validation
  (including the reserved cross-name rule), the sidecar-only authority, and
  the absent-field fallbacks. The lane-1 task `8-oauth-token-response-fields`
  landed the map (`proto/auth.proto` field 9, `sdk/src/oauth/config.rs`, and
  `test-harness/tests/oauth_flows.rs`); the reserved cross-name check and
  sidecar-only authority landed in `3fdd0ef6`.
- Explicit OAuth2 provider keys in the connection string are not deferred: the
  owner decision of 2026-12-17 makes the sidecar the admin-configured source of
  truth for OAuth2 provider and client configuration (decisions 4-6). The 13
  provider keys are rejected `IM001`; the additive `OAuth2Provider` fields
  10-14 and the reserved cross-name check landed in `3fdd0ef6`.

### 11. Cancelling an in-progress connect

The host supports `SQLCancelHandle(SQL_HANDLE_DBC, dbc)` from a second thread
while `SQLConnect` or `SQLDriverConnect` runs on the same DBC. This is the
reference's "Canceling Functions Executing on Another Thread" path, which does
not require asynchronous execution and whose `HY008` observable the
`SQLDriverConnect` reference names. Asynchronous connect is not required and
stays unsupported (`SQL_ATTR_ASYNC_ENABLE` on is `HYC00`; no
`SQL_STILL_EXECUTING`).

- **Observable.** When the cancel wins, the original connect returns
  `SQL_ERROR`/`HY008` and the DBC stays allocated and disconnected; the cancel
  returns `SQL_SUCCESS` and posts no diagnostic on the DBC (the reference
  returns "either SQL_SUCCESS or SQL_ERROR (no diagnostic information is
  returned)" on the another-thread path). The original call owns the `HY008`
  record. With no connect in progress the call has no effect and returns
  `SQL_SUCCESS`.
- **Race.** Cancellation is advisory. A connect that completes before the
  cancel is observed returns its normal result and the cancel is a
  `SQL_SUCCESS` no-op. A connect reported as `SQL_SUCCESS` is never later
  reported as cancelled.
- **Windows.** The host-side consent and token-acquisition wait is host-local;
  the cancel wakes it and abandons the acquisition with no sidecar frame and no
  `supports_cancel` requirement. A sidecar round trip before the connection
  opens (`auth_config`, `connect`) uses ADR 0002's out-of-band `CancelRequest`
  and capability rule: without `supports_cancel` it is `SQL_ERROR`/`HYC00`
  with no frame and the original call keeps its deadline.
- **`NOPROMPT` and `SQLConnect`.** They never run an interactive wait (decision
  7), so only the sidecar round-trip window applies. Cancellation never turns a
  prohibited prompt into an allowed one, and their existing SQLSTATEs are
  unchanged.
- **Sidecar connection.** The `connection_id` comes from the DBC's
  `alloc_connect`. A cancel during the host-side wait happens before
  `ConnectRequest`, so no data-source connection exists: the sidecar connection
  stays allocated and the DBC stays usable; a later connect reuses the id and
  `SQLFreeHandle(SQL_HANDLE_DBC)` still sends `free_connect`. A cancelled
  in-flight `ConnectRequest` is aborted by the sidecar's cancel hook (ADR 0002
  decision 5); the host sends no `disconnect` or `free_connect` for a cancelled
  connect and never marks the DBC connected.
- **Thread safety.** One connect per DBC. The cancel never takes the data
  round-trip slot. The host records the DBC's connect-in-progress state before
  any configuration, consent, or wire work and clears it before the connect
  returns; the cancel observes and signals that state, and does not clear or
  append the DBC's diagnostics while a connect is in progress. At most one
  connect cancel is outstanding, matching ADR 0002's single cancel slot.

The frozen tests are in `docs/test-specs/phase-8/cancel-connect.md`.

### 12. Custom-scheme redirects (native apps) — superseded and removed

**Superseded and removed (owner decision, 2026-12-17).** Desktop loopback is
the only supported OAuth2 redirect. The sidecar provider `redirect_uri`
accepts only `http` on a loopback host (`127.0.0.1`, `[::1]`, or `localhost`),
with no query or fragment and a path defaulting to `/callback`; a custom scheme
(for example `myapp:/callback` or `myapp://callback`) is `IM001` for the
authorization-code flow. `client_credentials` and `device_code` continue to
ignore the provider `redirect_uri`. The connection-string `OAuth2RedirectUri`
key is sidecar-owned and rejected `IM001` (decision 2). The custom-scheme
grammar, per-user `HKCU` registration, `flex-odbc-oauth-callback` helper, and
one-shot named-pipe callback are removed. No wire change.

## Alternatives considered

- **A generic `Authentication=` selector.** Rejected by the task's premise and
  on its merits: it duplicates what the family-specific keys already say,
  creates two sources of truth, and makes precedence and redaction harder.
  Inference from keys is unambiguous because the families have disjoint key
  sets.
- **Sidecar-owned OAuth2 acquisition and secrets.** Rejected: the sidecar may
  be a headless service written in any language, cannot reliably open a browser
  or hold the token cache, and would need the refresh token and client secret,
  widening the secret surface. The sidecar does own the OAuth2 provider and
  client configuration (endpoints, discovery, client id, flow, scope) by the
  owner decision of 2026-12-17; acquisition, tokens, and secrets stay host-side.
- **Explicit connection-string OAuth2 provider keys overriding sidecar
  metadata.** Rejected by the owner decision of 2026-12-17: the sidecar is the
  admin-configured source of truth for OAuth2 provider and client
  configuration. An override creates two sources of truth, lets an application
  redirect the sidecar's client secret to its own endpoint, and cannot be
  validated consistently. The provider keys are rejected `IM001` instead
  (decision 2).
- **Put the refresh token and client secret in `AuthMaterial`.** Rejected: the
  host owns refresh and the cache; the sidecar needs only one access token,
  and sending more secrets over the wire increases exposure for no gain.
- **One opaque `AuthConfig` blob in the connection string.** Rejected: it
  cannot be validated at connect, hides which key is missing, and makes
  redaction and precedence ambiguous (the same reason ADR 0008 rejected one
  opaque transport-auth blob).
- **A `PROTOCOL_VERSION = 2` bump for auth.** Rejected: the additions are new
  optional fields and new oneof entries gated by hello capabilities. A v1
  sidecar that does not advertise them never receives them. The 2026-12-24
  amendment removes the legacy connection-string credential path without a
  schema change: a sidecar that does not advertise `supports_auth_material`
  is `IM001` for every secret-bearing family.
- **Plaintext or loopback-exempt OAuth2 HTTP.** Rejected: tokens travel in
  the authorization code exchange and bearer headers; a local process could
  bind the endpoint and harvest them. Endpoints are HTTPS, including
  loopback, and tests use a trusted test CA or an injected transport.
- **Password grant and implicit flow.** Rejected: both are deprecated by
  OAuth 2.1 and unsafe for native clients; authorization code with PKCE and
  client credentials cover the supported cases.
- **Silently falling through to Basic when an OAuth2 key is malformed.**
  Rejected: it hides a configuration error and can authenticate with a weaker
  credential than the application intended.
- **Custom-scheme redirects.** Removed by the owner decision of 2026-12-17:
  desktop loopback is the only supported OAuth2 redirect, and a custom-scheme
  provider `redirect_uri` is `IM001` for the authorization-code flow (the
  sidecar-owned `OAuth2RedirectUri` key is itself `IM001`).

## Consequences and risks

- The wire schema is additive and capability-gated. The 2026-12-24 amendment
  makes structured authentication mandatory, so a sidecar that does not
  advertise `supports_auth_material` is `IM001` for Basic, bearer, API key,
  OAuth2, integrated, and certificate; `UID`-only and anonymous connects still
  work. Existing sidecars must advertise the bit and accept `AuthMaterial`.
- A sidecar that wants OAuth2 must implement the auth-config exchange and
  accept `AuthMaterial`; the CSV samples can advertise both and accept
  anonymous/basic without change to their data path. Because the sidecar owns
  OAuth2 provider configuration, a sidecar that advertises both bits but does
  not return an `OAuth2Provider` cannot use OAuth2 (`IM001`).
- The sidecar is the admin-configured source of truth for OAuth2 endpoints,
  discovery, client id, flow, and scope; connection-string provider keys are
  rejected. The host still validates every provider value fail-closed (https
  endpoints, loopback redirect, enum/flows membership, token-response map) and
  keeps the client secret, tokens, and proxy host-side. The residual SSRF
  exposure from a sidecar-configured endpoint/scope is accepted by design under
  the owner decision of 2026-12-17 (G6-3 in
  `docs/security/agreed-findings.md`).
- The host now performs network I/O during `SQLDriverConnect` (discovery,
  token requests) and may block on user consent. Both are bounded by the new
  timeouts, and NOPROMPT never prompts.
- The token cache keeps secrets in memory for the process lifetime, and the
  protected store keeps interactive grants at rest under the user's DPAPI key
  (decision 6). Partitioning by client identity and scope prevents
  cross-client reuse; a multi-user process must use distinct client ids or
  scopes, which is recorded as a limitation. Same-user processes can decrypt
  the store; the threat model is in decision 6.
- Inference precedence is a compatibility contract: adding a new family later
  needs an explicit precedence slot, and a key that overlaps an existing
  family must not be introduced silently.
- `PROTOCOL_VERSION = 1` and the pipe frame format are unchanged.

## References

- ODBC Programmer's Reference, `SQLDriverConnect` (completion modes,
  connection-string grammar, SQLSTATEs):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- ODBC Programmer's Reference, `SQLConnect` (UID/PWD arguments and SQLSTATEs):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconnect-function?view=sql-server-ver17
- ODBC error codes (`28000`, `08001`, `08S01`, `HY000`, `HY008`, `IM001`):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/appendix-a-odbc-error-codes?view=sql-server-ver17
- RFC 6749 (OAuth 2.0), RFC 7636 (PKCE), RFC 8252 (native apps and loopback
  redirects), and OpenID Connect Discovery 1.0.
- DPAPI `CryptProtectData`/`CryptUnprotectData` and known-folder resolution:
  https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata,
  https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptunprotectdata,
  and https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/nf-shlobj_core-shgetknownfolderpath.
- WinHTTP proxy and TLS behavior used by the OAuth2 client:
  https://learn.microsoft.com/en-us/windows/win32/winhttp/winhttp-sessions-overview,
  https://learn.microsoft.com/en-us/windows/win32/api/winhttp/ns-winhttp-winhttp_proxy_info,
  and automatic detection/PAC resolution via
  https://learn.microsoft.com/en-us/windows/win32/api/winhttp/nf-winhttp-winhttpgetproxyforurl.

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
  and `docs/deferred.md`.
- **`8-auth-docs-reconcile` — landed.** Reconciles this status, ADR 0008's
  system-trust status, `BUILD.md`, `DEVELOPMENT.md`, the three sample READMEs,
  the roadmap Phase 8 ledger, `docs/conformance-matrix.md`, and
  `docs/deferred.md` with the landed follow-ups.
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
(see `docs/deferred.md`).

Unchanged v1 limits (all recorded in `docs/deferred.md`): vendor OAuth2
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
