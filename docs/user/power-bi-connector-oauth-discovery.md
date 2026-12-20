# Power BI connector: OAuth2 discovery

Design note for a Power Query (`M`) custom connector over the flex-odbc
driver, modeled on the Starburst connector. It records what the driver does
today, what the queued sidecar-discovery contract will add, and how a connector
should resolve its OAuth2 discovery point. The connector is a separate artifact;
this note is the interface it builds against.

## 1. Why the connector needs its own discovery

Power Query `M` has no way to read the driver's OAuth2 metadata:

- `SQLGetInfo` is not reachable from `M`, and no ODBC function exposes the
  driver's OAuth2 configuration.
- The sidecar's `AuthConfigResponse.oauth2` (`issuer`, endpoints, scope,
  client id) is consumed by the **host**, inside `SQLDriverConnect`; the
  connector never sees it.
- The DSN registry key is not readable from `M`. A `DSN=`-only connection hides
  every OAuth2 key the DSN holds.

The only pre-connect channels the connector has are **the ODBC connection
string it builds** and **its own function parameters**. That is the source of
truth for connector-driven OAuth2.

## 2. Two ownership models

| Model | Who runs OAuth2 | Input | Works in |
| --- | --- | --- | --- |
| Host-driven | The driver (`SQLDriverConnect`) | connection string/DSN keys, or sidecar provider metadata | Desktop; interactive consent in a service/gateway is the open problem |
| Connector-driven | The `M` connector | connection string/connector parameters | Desktop and the Power BI service/gateway refresh (the Starburst model) |

This note is about the connector-driven model. The connector does discovery,
PKCE, and the token exchange, then passes the token to the driver as
`OAuth2AccessToken`; the driver short-circuits discovery and acquisition.

## 3. What the driver does today

`main`, before the queued `8-oauth-sidecar-discovery` tasks:

| Input | Behavior | Code |
| --- | --- | --- |
| `OAuth2AccessToken` present | Short-circuits discovery and acquisition; sends it as `Bearer`, expiry `0`, no cache entry | `sdk/src/oauth/config.rs:218`, `sdk/src/odbc/auth.rs:772` |
| `OAuth2DiscoveryUrl` present | **Not implemented**; the key is unknown today | queued contract |
| `OAuth2Issuer` present | Fetches `<issuer>/.well-known/openid-configuration` when an endpoint is missing | `sdk/src/oauth/discovery.rs:81`, `sdk/src/odbc/auth.rs:690` |
| Complete explicit endpoints | No discovery; uses `OAuth2TokenEndpoint` plus the flow's other endpoint | `sdk/src/odbc/auth.rs:679` |
| Derive from the data source `server:port` | **Never**; not planned | — |
| None of the above | `IM001`: "the OAuth2 flow requires an endpoint or an issuer for discovery" | `sdk/src/odbc/auth.rs:690` |

"Complete explicit endpoints" means:

- authorization code: `OAuth2AuthorizationEndpoint` + `OAuth2TokenEndpoint`;
- device code: `OAuth2DeviceAuthorizationEndpoint` + `OAuth2TokenEndpoint`;
- client credentials or refresh-only: `OAuth2TokenEndpoint`.

When discovery runs, explicit values override the document field by field:
`config.authorization_endpoint.or(metadata.authorization_endpoint)`, and the
same for the token and device endpoints (`sdk/src/odbc/auth.rs:696`).

The planned contract (`8-oauth-sidecar-discovery-contract`) adds
`OAuth2DiscoveryUrl` and a sidecar `OAuth2Provider.discovery_url`. Precedence
becomes: explicit keys win; sidecar full endpoints fill absent values; a sidecar
`discovery_url` fills an absent discovery point and wins over a sidecar
`issuer`; the host fetches exactly the supplied URL; complete explicit or
sidecar endpoints still mean no discovery.

## 4. Resolution order for the connector

Use the driver's order so the connector and the host agree:

1. `OAuth2AccessToken` is present: pass it through, run no OAuth2 flow.
2. The configured endpoints are complete for the chosen flow: no discovery.
3. `OAuth2DiscoveryUrl` is present: `GET` that exact URL.
4. `OAuth2Issuer` is present: `GET <issuer>/.well-known/openid-configuration`.
5. Only if the backend/product commits to it: derive
   `https://<server>:<port>/.well-known/openid-configuration`.
6. Otherwise: fail with a clear message asking for `OAuth2Issuer` or
   `OAuth2DiscoveryUrl`.

Step 5 is the Starburst shape, and it is **not a generic default**. Starburst's
coordinator hosts its own OAuth config endpoint at its public origin. A
flex-odbc `server:port` is usually a database, and the connector's HTTP
discovery runs in the `M` engine (Desktop or the Power BI service), not
necessarily on the gateway, so a local sidecar endpoint is not a discovery
point. Adopt step 5 only as a documented backend convention.

The discovery document is standard OIDC Discovery 1.0. The driver reads
`issuer`, `authorization_endpoint`, `token_endpoint`, and
`device_authorization_endpoint`; it does **not** read `scopes_supported`. The
connector may read `scopes_supported` to pick a default scope, but the driver
never will.

## 5. Scope and token response are standard-only

### Scope

`OAuth2Scope` is a separate key, never derived from discovery. It is a single
space-delimited string. The driver sends it as the `scope` form/query parameter:

| Request | Sends `scope` | Code |
| --- | --- | --- |
| Authorization URL (authorization code) | yes, when non-empty | `sdk/src/oauth/pkce.rs:110` |
| Client-credentials token request | yes, when non-empty | `sdk/src/oauth/token.rs:37` |
| Device authorization request | yes, when non-empty | `sdk/src/oauth/device.rs:182` |
| Authorization-code token exchange | no | `sdk/src/oauth/token.rs:49` |
| Refresh grant | no | `sdk/src/oauth/token.rs:70` |

With only `OAuth2AuthorizationEndpoint` and `OAuth2TokenEndpoint`, and no
`OAuth2Scope`, the request carries **no `scope` parameter**: the IdP applies its
default scopes or rejects the request. Supply `OAuth2Scope` explicitly (or let
the sidecar's `default_scope` fill it in host-driven mode).

### Token response

The driver parses the standard RFC 6749 §5.1 JSON object
(`sdk/src/oauth/token.rs:159`):

| Field | Required | Handling |
| --- | --- | --- |
| `access_token` | yes | non-empty string; held in `Secret` |
| `token_type` | yes | must be `Bearer`, case-insensitive |
| `expires_in` | no | non-negative integer, or a string that parses as one |
| `refresh_token` | no | non-empty string; held in `Secret`; a rotated value replaces the cached one |
| `scope` | no | string; recorded with the token |

Without a sidecar map it does **not** understand IdP-specific names or shapes:
no `expires_on`, no `id_token`, no nested `result`, no vendor error envelope.
An OAuth error response is classified by its `error` code (`invalid_grant` →
`28000` with a fresh-flow fallback; other codes → `28000`), never by echoing
the body.

The host-driven path can adapt to a renamed token response without a
connector: the sidecar supplies `OAuth2Provider.token_response_fields` (ADR
0009 decision 4), an optional map of JSON key names for `access_token`,
`token_type`, `expires_in`, `refresh_token`, and `scope`, each defaulting to
the RFC 6749 name, plus an `expiry_mode` (`relative_seconds` default or
`absolute_unix_seconds`). The map names keys only and never supplies a token,
secret, refresh token, or scope value. A missing `expires_in` keeps an unknown
expiry; a missing `refresh_token` keeps the fresh/interactive fallback. This
applies to every token response the host parses (code exchange, client
credentials, refresh, and device-code poll).

The connector-driven path below is unchanged: the connector does the exchange
in `M`, maps the response itself, and passes the result as
`OAuth2AccessToken`; the driver then needs no discovery and no token parsing,
so the sidecar map does not apply.

## 6. Flow requirements

The driver validates the flow's configuration (`sdk/src/oauth/config.rs:217`):

| Flow | Required keys |
| --- | --- |
| authorization code (default) | `OAuth2ClientId`, `OAuth2AuthorizationEndpoint`, `OAuth2TokenEndpoint`; `OAuth2ClientSecret` optional (public client + PKCE) |
| client credentials | `OAuth2ClientId`, `OAuth2ClientSecret`, `OAuth2TokenEndpoint` |
| device code | `OAuth2ClientId`, `OAuth2DeviceAuthorizationEndpoint`, `OAuth2TokenEndpoint`; no client secret |
| refresh-only | `OAuth2ClientId`, `OAuth2TokenEndpoint`, `OAuth2RefreshToken` |

`OAuth2Issuer` can supply the endpoints through discovery, but never the client
id, secret, scope, or tokens. The sidecar may supply issuer, endpoints,
`default_scope`, and `default_client_id`; it never supplies a secret, refresh
token, or access token.

## 7. Connector shape

```text
FlexOdbc.Contents(ConnectionString as text, optional Options as record)
  -> Odbc.DataSource(ConnectionStringWithToken, OdbcOptions)

FlexOdbc.Contents(Server, Port, optional Issuer, optional DiscoveryUrl,
                  optional ClientId, optional Scope, optional Options)
  -> build the connection string, then the same
```

- Authentication kinds: `OAuth` (`StartLogin`, `FinishLogin`, `Refresh`,
  `Logout`) for the interactive flow, and `Key` for a pre-acquired token.
- `StartLogin(resourceUrl, state, display)`:
  1. resolve the discovery point with §4;
  2. `Web.Contents` the document (https only);
  3. read `authorization_endpoint`, `token_endpoint`, `scopes_supported`;
  4. build the authorize URL with `response_type=code`, `client_id`, `state`,
     `scope`, `redirect_uri=https://oauth.powerbi.com/views/oauthredirect.html`,
     PKCE `code_challenge`/`code_challenge_method=S256`;
  5. return `LoginUri`, `CallbackUri`, and a context holding the verifier and
     token endpoint.
- `FinishLogin(context, callbackUri, state)`: exchange `code` at the token
  endpoint with `code_verifier`, `client_id`, `redirect_uri`; map the standard
  fields; return the credential record.
- `Refresh(resourceUrl, refreshToken)`: standard refresh grant.
- Data function: `Extension.CurrentCredential()[access_token]` →
  `CredentialConnectionString = [OAuth2AccessToken = token]` →
  `Odbc.DataSource`.
- `TestConnection` for the gateway; `GatewayRequired = true` when the connector
  must run there.
- No client secret: public client + PKCE. Do not send `OAuth2ClientSecret`.
- https only. Validate the document's issuer and endpoints.
- Never log the token. Do not put it in an error message, URL, or telemetry.

The connector's `Web.Contents` uses Power BI's network stack, not the driver's
WinHTTP, so the driver's system-trust-only/proxy policy does not apply to
discovery. The driver's policy applies only when the **host** does the
discovery.

## 8. Connection string examples

```text
; connector-driven, discovery URL
Driver={flex_odbc};Server=host;Port=443;OAuth2DiscoveryUrl=https://idp.example/.well-known/openid-configuration;OAuth2ClientId=app;OAuth2Scope=read write;OAuth2AccessToken=<token>

; connector-driven, issuer
Driver={flex_odbc};Server=host;Port=443;OAuth2Issuer=https://idp.example;OAuth2ClientId=app;OAuth2Scope=read write;OAuth2AccessToken=<token>

; connector-driven, explicit endpoints
Driver={flex_odbc};Server=host;Port=443;OAuth2AuthorizationEndpoint=https://idp.example/authorize;OAuth2TokenEndpoint=https://idp.example/token;OAuth2ClientId=app;OAuth2Scope=read write;OAuth2AccessToken=<token>

; host-driven, no connector OAuth2
Driver={flex_odbc};Server=host;Port=443;OAuth2Issuer=https://idp.example;OAuth2ClientId=app;OAuth2Scope=read write
```

With `OAuth2AccessToken` present, the driver's `OAuth2Config::validate`
returns early, so the other OAuth2 keys are not required. The connector should
still pass a valid https discovery URL or issuer if it includes one, because the
planned contract validates `OAuth2DiscoveryUrl` whenever it is present.

## 9. Redaction and the echo

The queued contract changes `SQLDriverConnect`'s output string to redact
`OAuth2AccessToken`, `OAuth2RefreshToken`, and `OAuth2ClientSecret` to `***`,
even when the application supplied them. `PWD` behavior is unchanged. Until
that lands, `echo_connection_string` returns the completed application string
unchanged (`sdk/src/odbc/auth.rs:655`), so the connector must not rely on the
echo being safe and must not log it.

## 10. Open decisions

1. Does the target backend host a **public** OIDC discovery document at the
   data source origin (or a flex-odbc config endpoint)? If yes, step 5 can be a
   documented default. If no, the connector must require
   `OAuth2DiscoveryUrl`/`OAuth2Issuer` or the full endpoint set.
2. Does the connector take the full ODBC connection string, or explicit UI
   parameters (`Server`, `Port`, `Issuer`, `ClientId`, `Scope`)? A DSN-only
   connection hides the keys from `M`; the UI parameters are the reliable
   channel.
3. Standard OIDC document, or a vendor-specific document like Starburst's
   `/oauth2/<public-reference>/public-client`? Standard OIDC is preferable;
   a vendor-specific shape needs its own contract.
4. Which scopes does the backend require, and do they come from the connector
   UI, `OAuth2Scope`, or `scopes_supported`?

## 11. References

- `docs/adr/0009-data-source-auth.md` — decisions 4 (auth-config exchange and
  merge), 5 (key surface), 6 (discovery/token/cache), 9 (secret handling).
- `docs/test-specs/phase-8/oauth-flows.md`, `docs/test-specs/phase-8/auth-wire.md`.
- RFC 6749 (OAuth 2.0), RFC 7636 (PKCE), RFC 8414 (authorization server
  metadata), OpenID Connect Discovery 1.0.
- Power Query: `OAuth` authentication kind (`StartLogin`/`FinishLogin`/
  `Refresh`/`Logout`), `Extension.CurrentCredential`,
  `CredentialConnectionString`, `TestConnection`, `GatewayRequired`.
- Starburst `StarburstPresto.pqx`: `GetOAuthConfig`, `OAuthStartLogin`,
  `OAuthFinishLogin`, `OAuthGetToken`, `CredentialConnectionString`.
