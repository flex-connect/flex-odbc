# Secrets and authorization hardening (phase-10)

Task: `10-secrets-auth` (findings G6-1, G6-2, G6-3, G6-4, G6-5, G6-6, G6-7,
G6-20, G6-22). Branch: `feat/secrets-auth`. Frozen test contract for the coder;
the architect owns this file and commits it as the fixture.

There are **no SQL Server baseline scenarios and no capture** for this task.
Every part is host, server-SDK, proto, or sample behavior with no ODBC
function and no server row. `test-data/expected/*`,
`tools/sqlserver-baseline/`, `REQUIRED_SCENARIOS`, and
`test-data/expected/function-baselines.json` / `query-baselines.json` are
unchanged. No scenario carries SQL, so the ANSI/ODBC captured-SQL rule does not
apply: nothing is captured and no pass-through statement is introduced.

The oracle is the named tests below plus ADR 0009, ADR 0007 §4a, and ADR 0021
§5. Where the ODBC reference and an ADR differ, the reference decides ODBC
behavior and SQLSTATE meaning; the ADR decides the host's configuration
policy. This task invents no new SQLSTATE.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/windows/win32/winhttp/option-flags
- https://www.rfc-editor.org/rfc/rfc6749#section-5.1
- https://openid.net/specs/openid-connect-core-1_0.html#IDToken
- ADR 0009 `docs/adr/0009-data-source-auth.md`: decision 4 (auth-config
  exchange, sidecar provider metadata, token-response field names), decision
  12 (custom-scheme redirects and the one-shot pipe), the wire-secrecy text at
  lines 206-211 and 245-248, decision 8 (SQLSTATE mapping).
- ADR 0007 `docs/adr/0007-grpc-transport.md` §4a (server-side authorization
  decision point).
- ADR 0021 `docs/adr/0021-sidecar-launch.md` §5 (launch security boundaries),
  decision 9 (launch material).
- `docs/test-specs/phase-7/authorization-policy.md` (the frozen authorization
  contract this task extends).
- `docs/test-specs/phase-8/README.md` (the frozen auth/redaction rules and mock
  auth modes this task reuses) and `docs/test-specs/phase-8/oauth-flows.md`
  (system-only trust; no relax-validation flag).

## Reference digest

The two Microsoft pages were fetched once in this session. The RFC 6749 and
OpenID Connect pages are outside this session's WebFetch allowlist
(`.claude/settings.json` allows `learn.microsoft.com` only), so the digest
below reproduces the clauses the repository already freezes verbatim in ADR
0009 decision 4 and `docs/test-specs/phase-8/README.md`, and cites the external
section numbers. No behavior in this spec depends on a clause the ADRs do not
already state.

### SQLDriverConnect — Returns

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, SQL\_ERROR,
> SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

### SQLDriverConnect — connection-string grammar (Comments)

> A connection string has the following syntax:
>
> *connection-string* ::= *empty-string*[;] | *attribute*[;] |
> *attribute*; *connection-string*
>
> *attribute* ::= *attribute-keyword*=*attribute-value* |
> DRIVER=[{]*attribute-value*[}]
>
> *attribute-keyword* ::= DSN | UID | PWD | *driver-defined-attribute-keyword*
>
> where *character-string* has zero or more characters; *identifier* has one
> or more characters; *attribute-keyword* is not case-sensitive;
> *attribute-value* may be case-sensitive; and the value of the **DSN**
> keyword does not consist solely of blanks.

> Applications do not have to add braces around the attribute value after the
> **DRIVER** keyword unless the attribute contains a semicolon (;), in which
> case the braces are required. If the attribute value that the driver
> receives includes braces, the driver should not remove them but they should
> be part of the returned connection string.

> A DSN or connection string value enclosed with braces ({}) containing any of
> the characters **[]{}(),;?\*=!@** is passed intact to the driver.

> If any keywords are repeated in the connection string, the driver uses the
> value associated with the first occurrence of the keyword.

> | **PWD** | The password corresponding to the user ID, or an empty string if
> there is no password for the user ID (PWD=;). |
> | **SAVEFILE** | The file name of a .dsn file in which the attribute values
> of keywords used in making the present, successful connection should be
> saved. |

> If the **SAVEFILE** keyword is used, the attribute values of keywords used in
> making the present, successful connection will be saved as a .dsn file with
> the name of the attribute value of the **SAVEFILE** keyword. The **SAVEFILE**
> keyword must be used in conjunction with the **DRIVER** keyword, the
> **FILEDSN** keyword, or both, or the function returns
> SQL\_SUCCESS\_WITH\_INFO with SQLSTATE 01S09 (Invalid keyword).

### SQLDriverConnect — SQLSTATE rows used by this task

> | 08001 | Client unable to establish connection | The driver was unable to
> establish a connection with the data source. |
> | 28000 | Invalid authorization specification | Either the user identifier
> or the authorization string, or both, as specified in the connection string
> (*InConnectionString*), violated restrictions defined by the data source. |
> | 01S09 | Invalid keyword | (DM) The string in \**InConnectionString*
> contained a **SAVEFILE** keyword but not a **DRIVER** or a **FILEDSN**
> keyword. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
> | HY000 | General error | An error occurred for which there was no specific
> SQLSTATE and for which no implementation-specific SQLSTATE was defined. The
> error message returned by **SQLGetDiagRec** in the \***szMessageText* buffer
> describes the error and its cause. |
> | HY090 | Invalid string or buffer length | (DM) The value specified for
> argument *StringLength1* was less than 0 and was not equal to SQL\_NTS. (DM)
> The value specified for argument *BufferLength* was less than 0. |
> | IM001 | Driver does not support this function | (DM) The driver
> corresponding to the specified data source name does not support the
> function. |
> | IM002 | Data source not found and no default driver specified | (DM) The
> data source name specified in the connection string (*InConnectionString*)
> was not found in the system information, and there was no default driver
> specification. |

Reference-gap notes (ADR 0009 decides; not conflicts):

- The reference defines `IM001` as a Driver Manager state. ADR 0009 decision 8
  reuses it for a host-side auth configuration defect, including every
  rejection in Parts 2 and 6 of this task.
- The reference defines `42000` outside this page; ADR 0007 §4a defines the
  server policy denial as `42000` (ODBC "syntax error or access violation")
  and never `28000`, because the host treats `28000` as an OAuth2 token
  rejection.

### WinHTTP option flags — verbatim

> **WINHTTP\_OPTION\_DISABLE\_FEATURE**
>
> Sets an unsigned long integer value that specifies which features are
> disabled with one or more of the following flags. Be aware that this feature
> should only be passed to **WinHttpSetOption** on request handles after the
> request handle is created with **WinHttpOpenRequest**, and before the request
> is sent with **WinHttpSendRequest**.

> | WINHTTP\_DISABLE\_REDIRECTS | Automatic redirection is disabled when
> sending requests with **WinHttpSendRequest**. If automatic redirection is
> disabled, an application must register a callback function in order for
> Passport authentication to succeed. |

> **WINHTTP\_OPTION\_REDIRECT\_POLICY**
>
> Sets the behavior of WinHTTP regarding the handling of a 30x HTTP redirect
> status code.

> | WINHTTP\_OPTION\_REDIRECT\_POLICY\_DISALLOW\_HTTPS\_TO\_HTTP | All
> redirects are followed, except those that originate from a secure (https)
> URL to an unsecure (http) URL. This is the default setting. |
> | WINHTTP\_OPTION\_REDIRECT\_POLICY\_NEVER | Redirects are never followed.
> The 30x status is returned to the application. |

### RFC 6749 §5.1 / §5.2 and OpenID Connect Core §2 — governing clauses

Repository-verbatim (ADR 0009 decision 4, "Sidecar-supplied token-response
field names"):

> The five names default to `access_token`, `token_type`, `expires_in`,
> `refresh_token`, and `scope`.

> The five effective names are distinct and none is `error`, which is reserved
> for the OAuth error object.

RFC 6749 §5.1 (Successful Response) parameter definitions, cited by section:
`access_token` and `token_type` are REQUIRED; `expires_in` is RECOMMENDED;
`refresh_token` is OPTIONAL; `scope` is OPTIONAL when identical to the request
scope and REQUIRED otherwise. RFC 6749 §5.2 (Error Response): `error` is
REQUIRED and is a single ASCII error code. `id_token` is the OpenID Connect
Core §2 ID Token response key. The host never reads `id_token` as any other
token-response field; that is why it is a reserved cross-name target.

OpenID Connect Core 1.0 §2 ("ID Token Validation") requires the Issuer
Identifier to match the `iss` Claim exactly. Repository-verbatim
(`sdk/src/oauth/discovery.rs` module documentation, ADR 0009 decision 4):

> When an issuer is supplied (explicit or sidecar) the document's `issuer`
> must match it after exactly one trailing slash is removed from each side;
> with no supplied issuer the document's issuer is adopted.

## Shared definitions

- **Segment.** One `key=value` pair or bare text in a completed connection
  string, as `scan_segment` (`sdk/src/odbc/auth.rs`) reads it: a pair is the
  key, `=`, and value, including a brace-quoted value that contains `;` and a
  doubled `}}` escape; its trailing `;`, when present, is the segment's
  separator. Bare text (no `=`) is a non-pair segment.
- **Structured auth.** `ConnectRequest.auth` is present. The host sends it
  exactly when `AuthCapabilities::sends_connect_auth()` is true (the sidecar
  advertised `supports_auth_material`).
- **Origin.** For an absolute URL: the scheme (ASCII-lowercased), the host
  (ASCII-lowercased), and the effective port (the explicit port, else 443 for
  `https`, 80 for `http`). Userinfo, path, query, and fragment are ignored. A
  URL that does not parse to scheme + host is an invalid origin.
- **Scope subset.** Split a scope string on ASCII whitespace and ignore empty
  tokens. Scope tokens compare exactly and case-sensitively (RFC 6749 §3.3).
  Scope A is a subset of scope B when every token of A is in B.
- **Sentinel.** A unique high-entropy literal (`SENTINEL-<part>-<key>` in
  tests) that must never appear in a place the test inspects.
- **Mock request text.** The text the mock sidecar actually received, exposed
  only by the test knob `MOCK_SIDECAR_RECORD_CONNECTION_STRING=<file>`: the
  mock appends one line `connection_string <auth_config|connect> <text>` per
  received frame. The knob is unset in production, the file lives in a test
  temp directory, and the test deletes it. If redaction regresses, a sentinel
  lands in that temp file and the test fails; it is never a log.

## Part 1 — Wire and `RequestContext` redaction (G6-1, G6-6)

### Contract

Add to `sdk/src/odbc/auth.rs`:

```rust
/// The connection-string text the sidecar receives: secret segments removed.
pub fn wire_connection_string(completed: &str, auth_is_structured: bool) -> String
```

It walks `completed` with the existing `scan_segment` and copies it segment by
segment. For a pair segment whose key matches (ASCII case-insensitive):

| Key | Dropped when |
|---|---|
| `OAuth2ClientSecret` | always |
| `OAuth2RefreshToken` | always |
| `OAuth2AccessToken` | always |
| `CertificatePassword` | always |
| `PWD` | `auth_is_structured` |
| `ApiKey` | `auth_is_structured` |
| `AccessToken` | `auth_is_structured` |

- A dropped segment removes its key, `=`, value (including braces), and its
  own trailing `;`. Every other pair and bare segment keeps its original
  text, order, and separator. A dropped last segment that had no trailing `;`
  therefore leaves the preceding segment's `;` in place (grammar-valid:
  `attribute[;]`); do not remove it, because kept segments keep their own
  separators.
- Every occurrence of a dropped key is dropped (the reference's
  first-occurrence rule does not apply: no occurrence may cross the wire).
- Key matching trims surrounding blanks and is ASCII case-insensitive. A
  brace-quoted value is one segment even when it contains `;`.
- An empty input yields an empty string. A string with no matching key is
  returned unchanged. A missing key is not an error.
- No other key is inspected. Unknown keys and bare text are copied verbatim.

Both send sites use it with `auth_is_structured` equal to "this connect will
carry `ConnectRequest.auth`": `capabilities.sends_connect_auth() &&
parsed.is_some()` at the `auth_config` site (an unparseable string selects
Anonymous and sends no material) and `auth.is_some()` at the `connect` site.
The two predicates agree; the connect site can use the material it built.

- `sdk/src/odbc/connect.rs` `auth_config` exchange (around line 440): the
  `auth_config_request` call receives `wire_connection_string(forwarded, ...)`.
- `sdk/src/odbc/connect.rs` `ConnectRequest.connection_string` (around line
  597): the field is `wire_connection_string(forwarded, ...)`.

`auth_config_request` keeps its signature and copies whatever text it is
given. `echo_connection_string` and `resolved_connection_string` are
unchanged: the application still gets the completed string with `***`
substitutions and the `SAVEFILE` omission rules.

Replace the derived `Debug` on `RequestContext`
(`crates/flex-odbc-server/src/authorization.rs`) with a hand-written impl. The
rendering is the derive-style field list in declaration order
(`method`, `principal`, `operation`, `connection_id`, `statement_id`,
`connection_string`), with `connection_string` rendered as
`Some("<redacted>")` when present and `None` when absent. Exact expected
renderings:

```text
RequestContext { method: BearerToken, principal: "sidecar", operation: "connect", connection_id: Some(7), statement_id: None, connection_string: Some("<redacted>") }
RequestContext { method: MutualTls, principal: "sidecar", operation: "fetch", connection_id: Some(7), statement_id: Some(9), connection_string: None }
```

`format_audit_line` is unchanged: it already omits the connection string.

### Behavior matrix (unit redactor)

| # | Input (structured = true unless noted) | Output |
|---|---|---|
| 1 | `OAuth2ClientSecret=s` | `` (empty) |
| 2 | `OAuth2RefreshToken=s` | `` |
| 3 | `OAuth2AccessToken=s` | `` |
| 4 | `CertificatePassword=s` | `` |
| 5 | `PWD=s` | `` |
| 6 | `ApiKey=s` | `` |
| 7 | `AccessToken=s` | `` |
| 8 | `PWD=s`, structured = false | `PWD=s` |
| 9 | `ApiKey=s`, structured = false | `ApiKey=s` |
| 10 | `AccessToken=s`, structured = false | `AccessToken=s` |
| 11 | `OAuth2ClientSecret=s`, structured = false | `` (always dropped) |
| 12 | `pWd=s`, `Pwd=s`, `PWD=s` (structured) | `` |
| 13 | `oAuTh2ClIeNtSeCrEt=s` | `` |
| 14 | `DRIVER=x;PWD=s;UID=u` | `DRIVER=x;UID=u` |
| 15 | `PWD=s;UID=u` | `UID=u` (no leading `;`) |
| 16 | `UID=u;PWD=s` | `UID=u;` (kept separator; grammar-valid) |
| 17 | `PWD={a;b};UID=u` | `UID=u` |
| 18 | `PWD={a}}b};UID=u` | `UID=u` |
| 19 | ` PWD = s ;UID=u` | `UID=u` (key trimmed) |
| 20 | `DSN=d;OAuth2Scope=openid;UID=u` | unchanged |
| 21 | `` | `` |
| 22 | `bare text;UID=u` | `bare text;UID=u` |
| 23 | `PWD=s;PWD=t` | `` |
| 24 | `OAuth2AccessToken={a;b};DSN=d` | `DSN=d` |

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/odbc/auth.rs` | `wire_connection_string_drops_always_secret_keys` | rows 1-4, 11, 24 |
| unit | `wire_connection_string_drops_conditional_keys_only_when_structured` | rows 5-10 |
| unit | `wire_connection_string_key_match_is_ascii_case_insensitive` | rows 12-13 |
| unit | `wire_connection_string_preserves_order_and_separators` | rows 14-16, 20, 22 |
| unit | `wire_connection_string_preserves_brace_quoted_segments` | rows 17-18, 24 |
| unit | `wire_connection_string_empty_and_no_match` | rows 21-22 |
| unit | `wire_connection_string_duplicate_key_drops_every_occurrence` | row 23 |
| unit `crates/flex-odbc-server` | `request_context_debug_redacts_connection_string` | both exact renderings above; a sentinel in the `Some` string is absent |
| ABI `sdk/abi-tests/tests/wire_redaction.rs` (new) | `oauth2_client_secret_sentinel_never_reaches_the_sidecar` | `auth-both` mock; `MOCK_SIDECAR_RECORD_CONNECTION_STRING`; the `auth_config` line exists and contains no sentinel (acquisition may then fail `IM001` because no endpoint is configured, so `connect` may be absent) |
| ABI | `oauth2_refresh_token_sentinel_never_reaches_the_sidecar` | same; the `auth_config` line exists and contains no sentinel; no token request is made |
| ABI | `oauth2_access_token_sentinel_never_reaches_the_sidecar` | `auth-both`; `OAuth2AccessToken=<sentinel>`; both `auth_config` and `connect` lines present; sentinel absent from both |
| ABI | `certificate_password_sentinel_never_reaches_the_sidecar` | `auth-both` (it advertises the certificate bit) + `CertificateFile=C:\temp\x.pfx;CertificatePassword=<sentinel>`; the `auth_config` line exists and contains no sentinel; the connect outcome is not asserted |
| ABI | `pwd_sentinel_never_reaches_the_sidecar` | same, Basic family |
| ABI | `api_key_sentinel_never_reaches_the_sidecar` | same, API-key family |
| ABI | `access_token_sentinel_never_reaches_the_sidecar` | same, Bearer family |
| SDK conformance `test-harness/tests/auth_wire.rs` | `auth_config_and_connect_carry_the_redacted_connection_string` | `auth-both` + record knob; both lines keep `DRIVER`, `DSN`, `UID`, `OAuth2Scope`; none of the seven sentinels appears |

The `auth_is_structured = false` branch is unit-only. `sends_auth_config()`
requires the material bit, and every family that uses `PWD`, `ApiKey`, or
`AccessToken` requires the material bit before `connect`; an anonymous string
carries none of them. The branch is still frozen and unit-tested so a future
legacy path cannot regress it.

### Files the coder may touch

`sdk/src/odbc/auth.rs`, `sdk/src/odbc/connect.rs`,
`crates/flex-odbc-server/src/authorization.rs`,
`sdk/abi-tests/tests/wire_redaction.rs` (new),
`test-harness/src/bin/mock_sidecar.rs` (record knob),
`test-harness/tests/auth_wire.rs`. ADR 0009 is the architect's amendment.

### Security-review checklist points

Items 1 (no secret in a request that does not need it; sentinel test) and 5
(the completed connection string is untrusted input parsed by `scan_segment`;
validate before use, never log). Item 2 applies to the conditional-key rule:
the credential still crosses only as structured material.

## Part 2 — Sidecar-supplied OAuth names, endpoints, scope, issuer (G6-2, G6-3)

### (a) Token-response field names — reserved cross-name check

`TokenResponseFields::validate` (`sdk/src/oauth/config.rs`) gains one rule on
top of the existing empty/length/control/`error`/duplicate checks:

- Reserved default names: `access_token`, `refresh_token`, `id_token`,
  `error`.
- Reject (`IM001`) when a field's effective name differs from that field's own
  RFC default **and** equals a reserved default of another field.
- Accept when the effective name equals the field's own default.
- Accept when the effective name is not a reserved default and not a
  duplicate of another effective name.
- `error` stays rejected for every field by the existing rule (it is also a
  reserved default, so the two rules agree).

The matrix covers the four reserved defaults against every effective field
(five), which is the brief's "4 x 4" made complete: leaving `scope` out would
leave a reachable cross-name hole.

| Effective field (own default) | `access_token` | `refresh_token` | `id_token` | `error` |
|---|---|---|---|---|
| access-token (`access_token`) | accept (own) | reject | reject | reject |
| token-type (`token_type`) | reject | reject | reject | reject |
| expires-in (`expires_in`) | reject | reject | reject | reject |
| refresh-token (`refresh_token`) | reject | accept (own) | reject | reject |
| scope (`scope`) | reject | reject | reject | reject |

Additional accept cases: `token-type = token_type`, `expires-in =
expires_in`, `scope = scope` (own defaults outside the reserved set); and
unrelated names `accessToken`, `refreshToken`, `tokenType`, `expires`,
`openid`. Additional reject cases already frozen: empty name falls back to
the default (accept), a duplicate across two effective names (`IM001`), a
name over 128 UTF-8 bytes (`IM001`), a C0/DEL control character (`IM001`).

Every rejection is `AuthError::config` → `SQL_ERROR`/`IM001` before any token
request. The diagnostic names the field category and never the supplied name
value. Freeze the new message:

```text
the sidecar token-response {category} field name collides with a reserved OAuth field default
```

`{category}` is one of `access-token`, `token-type`, `expires-in`,
`refresh-token`, `scope` (the existing categories).

### (b) Endpoint, discovery, scope, and issuer trust

The provider validation runs in `oauth2_material` (`sdk/src/odbc/auth.rs`)
before `merge_provider_defaults` and before `OAuth2Config::parse`, so it
precedes every network request. `merge_provider_defaults` may become fallible
or a sibling `validate_provider_trust(explicit, provider)` may run first; the
behavior is frozen, not the signature.

ADR 0009 decision 4's endpoint fill stays (explicit values win; the sidecar
fills only absent values). Three rejections and one match rule are added; all
are `SQL_ERROR`/`IM001` before any network I/O.

1. **App secret with no app endpoint or discovery point.** If the application
   supplied a non-empty `OAuth2ClientSecret` or `OAuth2RefreshToken`, and
   supplied none of `OAuth2TokenEndpoint`, `OAuth2AuthorizationEndpoint`,
   `OAuth2DeviceAuthorizationEndpoint`, `OAuth2DiscoveryUrl`,
   `OAuth2Issuer`, then any non-empty sidecar
   `token_endpoint`/`authorization_endpoint`/`device_authorization_endpoint`/
   `discovery_url` is rejected. Message:

   ```text
   the sidecar-supplied OAuth2 endpoints are refused because the application supplied a client secret or refresh token and no endpoint or discovery point
   ```

   If the application supplied any one endpoint or discovery point, the fill
   is allowed subject to rule 2. An empty value counts as absent.

2. **Same origin.** For every non-empty sidecar endpoint or `discovery_url`
   (including a value the merge would ignore because the application pinned a
   discovery point), when the application supplied `OAuth2DiscoveryUrl` or
   `OAuth2Issuer`, the sidecar value's origin must equal the origin of the
   application's effective discovery point: `OAuth2DiscoveryUrl` when
   present, else `OAuth2Issuer`. A different scheme, host, or effective port
   is rejected, as is an unparseable URL. Message:

   ```text
   the sidecar-supplied OAuth2 endpoint is not on the application's issuer origin
   ```

   Scheme and host compare ASCII-lowercased; the default port is 443 for
   `https` and 80 for `http`. `https://idp.example/token`,
   `HTTPS://IDP.EXAMPLE:443/token`, and `https://idp.example:443/x` share an
   origin; `https://idp.example:8443/token`, `http://idp.example/token`, and
   `https://evil.example/token` do not. Diagnostics never contain the URL.

3. **Scope widening.** When the application supplied a non-empty
   `OAuth2Scope` and the sidecar's `default_scope` is non-empty, the sidecar
   scope must be a subset of the application scope. A wider or disjoint scope
   is rejected even though the merge would keep the application value; the
   rejection is the trust signal. With no application scope the sidecar scope
   is accepted. Message:

   ```text
   the sidecar-supplied OAuth2 scope widens the application's scope
   ```

   `openid` and `openid profile` are subsets of `openid profile`; `openid
   profile email` is not; token comparison is exact and case-sensitive.

4. **Issuer match (stated exactly).** When a discovery document is fetched and
   a configured issuer is known, the document's `issuer` must equal it after
   removing **exactly one** trailing `/` from each side; the comparison is
   otherwise byte-exact and case-sensitive. Mismatch is
   `SQL_ERROR`/`IM001` with the existing message:

   ```text
   the OIDC discovery issuer does not match the configured OAuth2Issuer
   ```

   The configured issuer is the application `OAuth2Issuer`, else a sidecar
   issuer adopted as the discovery point. When no configured issuer exists,
   the document's issuer is adopted unchanged. When the application supplied
   `OAuth2Issuer`, it is the discovery point and a sidecar `discovery_url` is
   not filled (decision 4: explicit values win), so the application issuer is
   matched, never replaced.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/oauth/config.rs` | `token_response_field_cross_name_matrix` | all 20 cells plus the own-default and unrelated-name accepts; `IM001` on every reject |
| unit | `token_response_field_cross_name_diagnostic_names_category_not_value` | message contains the category, never `refresh_token`/the supplied value |
| unit `sdk/src/odbc/auth.rs` | `sidecar_endpoint_refused_beside_app_secret_without_discovery_point` | client secret and refresh token each trigger `IM001`; any one app endpoint or discovery point allows the fill |
| unit | `sidecar_endpoint_origin_must_match_app_issuer` | equal origin (case/port variants) accepted; scheme, host, port, and unparseable URL rejected; diagnostic has no URL |
| unit | `sidecar_discovery_url_origin_must_match_app_discovery_url` | same-origin accepted; foreign rejected |
| unit | `sidecar_scope_must_not_widen_the_app_scope` | subset and equal accepted; widening and disjoint rejected; no app scope accepted |
| unit `sdk/src/oauth/discovery.rs` | `discovery_issuer_match_trims_exactly_one_trailing_slash` | `https://i/` vs `https://i` accepted; `https://i//` vs `https://i` rejected; case mismatch rejected |
| unit | `discovery_issuer_adopted_without_configured_issuer` | adopted unchanged |
| SDK conformance `test-harness/tests/auth_wire.rs` | `sidecar_cross_mapped_token_name_is_im001_before_any_token_request` | `auth-both`, `MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_ACCESS_TOKEN=refresh_token`; app supplies `OAuth2ClientId=app;OAuth2AuthorizationEndpoint=https://idp.example/auth;OAuth2TokenEndpoint=https://idp.example/token` so the config parses and the token-field check is the only failure; `SQL_ERROR`/`IM001`; report has `request auth_config`, no `request connect`; the scripted transport records no token request |
| SDK conformance | `sidecar_foreign_endpoint_is_im001` | app `OAuth2Issuer=https://idp.example;OAuth2ClientId=app;OAuth2ClientSecret=s`, mock `MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT=https://evil.example/token`; `IM001`; no token request |
| SDK conformance | `sidecar_foreign_discovery_url_is_im001` | app `OAuth2Issuer=https://idp.example;OAuth2ClientId=app;OAuth2ClientSecret=s`, mock `MOCK_SIDECAR_AUTH_OAUTH2_DISCOVERY_URL=https://evil.example/.well-known/openid-configuration`; `IM001`; no token request |
| SDK conformance | `sidecar_scope_widening_is_im001` | app `OAuth2Scope=openid;OAuth2ClientId=app;OAuth2AuthorizationEndpoint=https://idp.example/auth;OAuth2TokenEndpoint=https://idp.example/token`, mock `MOCK_SIDECAR_AUTH_OAUTH2_SCOPE=openid profile`; `IM001`; no token request |

### Files the coder may touch

`sdk/src/oauth/config.rs`, `sdk/src/odbc/auth.rs`,
`sdk/src/oauth/discovery.rs`, `sdk/src/odbc/connect.rs` (tests only),
`test-harness/tests/auth_wire.rs`, `test-harness/tests/oauth_flows.rs`.
Existing mock provider knobs (`MOCK_SIDECAR_AUTH_OAUTH2_*`) are reused; no new
mock mode is needed. ADR 0009 decision 4 is the architect's amendment.

### Security-review checklist points

Items 1 (diagnostics name the category/key, never a URL, scope, or name value)
and 5 (sidecar provider metadata is untrusted input; validate before any
network I/O). Item 3 is unaffected: TLS verification is never relaxed by the
origin check.

## Part 3 — WinHTTP redirect policy (G6-4)

### Contract

In `sdk/src/platform/winhttp.rs`, immediately after the successful
`WinHttpOpenRequest` and before `WinHttpSendRequest`:

```rust
WinHttpSetOption(
    request,
    WINHTTP_OPTION_DISABLE_FEATURE,
    &WINHTTP_DISABLE_REDIRECTS as *const u32 as *const c_void,
    size_of::<u32>() as u32,
)
```

A zero return is the existing `last_error` transport failure (its current
mapping is unchanged). With redirects disabled, WinHTTP returns the 30x to the
caller. Every OAuth HTTP consumer (`sdk/src/oauth/http.rs`: discovery, token
endpoint, device authorization, device token poll) maps a response status in
`300..=399` to `AuthError::protocol` (`SQL_ERROR`/`HY000`) before parsing any
body. The message names the status only, never a `Location` header or a body.
No request is retried, so no form body is re-sent.

`WINHTTP_OPTION_REDIRECT_POLICY` is not used; the frozen contract is the
stronger "never follow" (`WINHTTP_DISABLE_REDIRECTS`), and the Microsoft page
documents the default as `DISALLOW_HTTPS_TO_HTTP`, which still follows
https-to-https redirects.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/oauth/http.rs` | `redirect_status_is_protocol_error` | a `ScriptedTransport` answering `307` to a token POST yields `AuthError::protocol`/`HY000`; exactly one request recorded; the recorded body is the original form body once |
| unit `sdk/src/platform/winhttp.rs` (`#[cfg(windows)]`) | `winhttp_sets_disable_redirects_before_send` | the option step sets `WINHTTP_OPTION_DISABLE_FEATURE` to `WINHTTP_DISABLE_REDIRECTS` on the request handle after `WinHttpOpenRequest` and before `WinHttpSendRequest`; the test calls the factored option helper or a test observer, not the live network |
| GH-runner-only real-TLS tier `sdk/src/platform/winhttp.rs` (ignored by default) | `winhttp_does_not_follow_a_307` | a loopback HTTPS listener with a certificate signed by the provisioned test CA answers the first request with `307 Temporary Redirect` and a `Location` to a second path; the request returns status 307; the listener accepted exactly one request and the body sentinel appears exactly once; bounded accept/read deadline and a drop guard that closes the listener and joins the thread |

The end-to-end 307 test needs a real HTTPS listener. The repository has no
custom-root seam for WinHTTP, and a real-TLS tier with a provisioned test CA is
deferred (`docs/deferred.md`, 2026-12-07 and 2026-12-08); the frozen rule is
that the host must never set `SECURITY_FLAG_IGNORE_UNKNOWN_CA` or any other
relax-validation flag (`docs/test-specs/phase-8/oauth-flows.md`, conflicts).
The end-to-end test therefore belongs to that deferred GH-runner-only tier and
is not part of this task's default gate. The default gate carries the status
mapping and the option assertion, which together prove the chain hermetically
without a real network or a trust-store change. No test contacts an external
host.

### Files the coder may touch

`sdk/src/platform/winhttp.rs`, `sdk/src/oauth/http.rs` (and
`sdk/src/oauth/token.rs` only if the status check lives there). No mock
change.

### Security-review checklist points

Items 1 (a redirect target is never contacted; no body re-sent), 3 (TLS
verification and the TLS floor are untouched), and 5 (a 30x is untrusted
server output; parse nothing from it).

## Part 4 — Zeroize on every token path (G6-5)

### Contract

1. **Send by value.** `SessionSender::send` becomes
   `fn send(&mut self, request: Request, deadline: Option<Instant>) -> Result<(), IpcError>`.
   `GrpcSender::send` encodes `request.encoded_len()` and moves the request
   into `request_tx.send((request, deadline))`; no whole-`Request` clone
   remains on the send path. Update every `sidecar.rs` call site and the
   test sender to pass ownership. `is_fatal`/routing behavior is unchanged.
2. **Bearer metadata.** The `AsciiMetadataValue` built from the token calls
   `set_sensitive(true)` before it is stored in `Shared.token`. The
   per-connect `String` zeroize (#595) stays. The session-lifetime
   `AsciiMetadataValue` remains an accepted limitation (no `Zeroize` in tonic).
3. **Token file and PEM buffers.** `read_token_file` stays `Secret<String>`
   (#740). `read_material` returns `Zeroizing<Vec<u8>>` (or the caller wraps
   it in `Zeroizing`) so certificate and key bytes are wiped when dropped.
4. **WinHTTP body buffer.** The request body is a `Zeroizing<Vec<u8>>` owned by
   the caller and passed as `&[u8]`; it is wiped when dropped after
   `WinHttpSendRequest`/`WinHttpReceiveResponse`.
5. **Generated auth messages.** `crates/flex-odbc-proto/build.rs` adds
   `skip_debug` for `.dev.flexconnect.odbc.BasicAuth`,
   `.BearerAuth`, `.ApiKeyAuth`, `.OAuth2Auth`, `.FileCertificate`,
   `.ConnectRequest`, `.AuthConfigRequest`. `crates/flex-odbc-proto` then
   provides hand-written redacting `Debug` impls for those seven types so a
   parent message's derived `Debug` still compiles. Exact renderings:

   ```text
   BasicAuth { user: "u", password: "<redacted>" }
   BearerAuth { token: "<redacted>" }
   ApiKeyAuth { name: "n", value: "<redacted>" }
   OAuth2Auth { access_token: "<redacted>", token_type: "Bearer", expires_at_unix_seconds: 0, scope: "s", issuer: "i" }
   FileCertificate { certificate_file: "C:\\c.pfx", key_file: "C:\\k.pem", password: "<redacted>" }
   ConnectRequest { connection_string: "<redacted>", connection_id: 7, auth: None }
   AuthConfigRequest { connection_id: 7, connection_string: "<redacted>" }
   ```

   No SDK type adds a `Debug` that prints a secret. `AuthMaterial`,
   `CertificateAuth`, and `Request` keep their derived `Debug`, which now
   calls the redacting impls.
6. **OAuth form.** The URL-encoded form body is built in a
   `Zeroizing<Vec<u8>>` (or `Zeroizing<String>`). The encoder takes the
   `FormRequest` mutably and zeroizes `client_secret`, `code`, `code_verifier`,
   and `refresh_token` after writing them into the body. The fields are
   `Zeroizing<String>`/`Secret<String>` where owned; no copy outlives the
   exchange.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `crates/flex-odbc-proto` | `basic_auth_debug_redacts_the_password` | exact rendering; sentinel absent |
| unit | `bearer_auth_debug_redacts_the_token` | exact rendering; sentinel absent |
| unit | `api_key_auth_debug_redacts_the_value` | exact rendering; sentinel absent |
| unit | `oauth2_auth_debug_redacts_the_access_token` | exact rendering; sentinel absent |
| unit | `file_certificate_debug_redacts_the_password` | exact rendering; sentinel absent |
| unit | `connect_request_debug_redacts_the_connection_string` | exact rendering; sentinel absent |
| unit | `auth_config_request_debug_redacts_the_connection_string` | exact rendering; sentinel absent |
| unit `sdk/src/ipc/grpc.rs` | `bearer_metadata_is_marked_sensitive` | the built `AsciiMetadataValue::is_sensitive()` is true |
| unit `sdk/src/transport.rs` | `read_material_returns_a_zeroizing_buffer` | returned type is `Zeroizing<Vec<u8>>`; bytes match the file |
| unit `sdk/src/oauth/http.rs` | `oauth_form_secret_fields_are_zeroized_after_encoding` | after encoding, `client_secret`/`code`/`code_verifier`/`refresh_token` are empty; the body (before drop) contains each value exactly once |
| ABI `sdk/abi-tests/tests/wire_redaction.rs` | `auth_material_sentinel_never_appears_in_diagnostics_or_report` | one sentinel per family (Basic password, Bearer token, API-key value, OAuth2 access token, certificate password, connection string) is absent from every `SQLGetDiagRec` text and every mock report line |

The send-by-value change is compile-checked; the reviewer greps
`sdk/src/ipc/grpc.rs` for `request.clone()` and requires none on the send
path.

### Files the coder may touch

`sdk/src/ipc/grpc.rs`, `sdk/src/sidecar.rs`, `sdk/src/transport.rs`,
`sdk/src/platform/winhttp.rs`, `sdk/src/oauth/http.rs`,
`sdk/src/oauth/token.rs`, `crates/flex-odbc-proto/build.rs`,
`crates/flex-odbc-proto/src/lib.rs` (manual `Debug` impls),
`sdk/abi-tests/tests/wire_redaction.rs`. No proto field changes.

### Security-review checklist points

Items 1 (no secret in a `Debug`, log, diagnostic, or report) and 2 (zeroize on
token paths; no token copied into a longer-lived `String`). The prost
`skip_debug` change is the compile-time guard for item 1.

## Part 5 — Launch token and launch-argument diagnostics (G6-7)

### Contract

- **Token mint.** `LaunchMaterial::mint` mints the token as the unpadded
  base64url encoding of the 32 CSPRNG bytes: alphabet `A-Z a-z 0-9 - _`, length
  43, no `=`. Encoding takes `&mut [u8; 32]`, builds the string, and calls
  `zeroize()` on the array before returning. Base64 maps six bits per
  character with no modulo reduction, so there is no modulo bias; the 43rd
  character carries the last four bits and is therefore one of `A`, `Q`, `g`,
  `w`. The token stays a `Secret<String>` and is a legal gRPC metadata value.
  The old `TOKEN_FIRST + byte % 94` mapping is removed.
- **Diagnostics.** `ConfigError::InvalidLaunchArgs` renders the reason only:
  `invalid SidecarLaunchArgs: <reason>`. The `value` field may stay in the
  variant for internal use but is not rendered. `InvalidLaunchPath` keeps its
  `value` (a path is not a secret) and is unchanged.
- **Accepted limitation (recorded, not changed).** The custom-scheme helper
  receives the callback URI with `code` and `state` on its command line
  (browser-to-scheme-handler contract, ADR 0009 decision 12). PKCE S256, the
  one-shot `state` check, and the one-shot pipe bound it; the interface does
  not change.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/launcher.rs` | `launch_token_is_base64url_without_padding` | over 256 mints: length 43, every char in the base64url alphabet, no `=`, last char in `{A, Q, g, w}` |
| unit | `launch_token_encoding_zeroizes_the_entropy_buffer` | the `&mut [u8; 32]` passed to the encoder is all zeros after the call |
| unit `sdk/src/error.rs` | `invalid_launch_args_diagnostic_omits_the_value` | a sentinel `value` is absent from `to_string()`; the reason is present; the `InvalidLaunchPath` rendering still contains its path |

### Files the coder may touch

`sdk/src/launcher.rs`, `sdk/src/error.rs` (and tests in those modules).
`docs/deferred.md` is the architect's.

### Security-review checklist points

Items 1 (the diagnostic must not echo the registry text) and 2 (the entropy
buffer is wiped).

## Part 6 — Launch and pipe trust (G6-20)

### Contract

**A. Spawn-time launch-path DACL check.** `validate_launch_path`
(`sdk/src/config.rs`) keeps its absolute/exists/is_file checks and adds a
DACL decision; the launcher re-runs the same check immediately before every
spawn and relaunch, so a DACL changed after configuration discovery is
caught. The check:

1. Open the file with `CreateFileW(path, GENERIC_READ, FILE_SHARE_READ, NULL,
   OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL)`. An open failure (including a
   writer holding the file without sharing) is `InvalidLaunchPath` with reason
   `the file could not be opened for a write-sharing check`.
2. Read the DACL with `GetSecurityInfo(handle, SE_FILE_OBJECT,
   DACL_SECURITY_INFORMATION, ...)`. A failure or a NULL DACL (which grants
   everyone full control) is `InvalidLaunchPath` with reason `the file's
   access control could not be verified`.
3. For every access-allowed ACE, map the mask through `MapGenericMask` with
   the file generic mapping. "Write" means the mask intersects
   `FILE_GENERIC_WRITE | DELETE | WRITE_DAC | WRITE_OWNER`. Deny ACEs are
   ignored (they restrict, never grant); inherited ACEs count.
4. A write ACE whose SID is the current process user, the object owner when
   the ACE uses the OWNER RIGHTS SID (`S-1-3-4`) and the object's owner is the
   current user, the built-in Administrators group (`S-1-5-32-544`), or SYSTEM
   (`S-1-5-18`) is accepted. A write ACE for any other principal is
   `InvalidLaunchPath` with reason `the file grants write access to another
   principal`. Read the owner with `OWNER_SECURITY_INFORMATION` to resolve
   `S-1-3-4`.
5. The handle and descriptor are closed with drop guards.

**B. Non-loopback bind rejection.** `validate_launch_args` (`sdk/src/config.rs`)
keeps the required/`{port}` checks and rejects a non-loopback bind. Tokenize
the args on ASCII whitespace. For `--bind=<v>` / `-bind=<v>`, the value is
`<v>`; for `--bind` / `-bind`, the value is the next token, and a missing next
token is `InvalidLaunchArgs` with reason `the bind option has no value`.
Extract the host: a bracketed `[<host>]:<port>` host is inside the brackets;
otherwise the host is the text before the last `:` when the suffix is all
digits or `{port}`, else the whole value. Accept `127.0.0.1`, `::1`, and
`localhost` (ASCII case-insensitive). Reject everything else (`0.0.0.0`,
`[::]`, `*`, a hostname, an empty host) with reason
`the bind address must be loopback`. The check is on launch mode only.

**C. OAuth pipe.** `sdk/src/platform/oauth_pipe.rs` builds explicit
`SECURITY_ATTRIBUTES` from the SDDL
`D:P(A;;GA;;;OW)(A;;GA;;;SY)` with
`ConvertStringSecurityDescriptorToSecurityDescriptorW(SDDL_REVISION_1)`,
`bInheritHandle = FALSE`, and passes `&sa` to `CreateNamedPipeW` instead of a
null pointer. The descriptor is freed with `LocalFree` by a drop guard. The
open mode adds `PIPE_REJECT_REMOTE_CLIENTS` and
`FILE_FLAG_FIRST_PIPE_INSTANCE`. The DACL admits the object owner (the current
user) and Local System with generic-all; nothing else. The deterministic pipe
name stays (ADR 0009 decision 12); a same-user process pre-creating the pipe
is accepted (same-user trust boundary; `FIRST_PIPE_INSTANCE` does not fix it),
and a concurrent connect still fails `HY000`.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/config.rs` | `launch_path_accepts_an_own_user_write_ace` | temp file with a protected DACL granting full access to `OW` only → accepted |
| unit | `launch_path_refuses_another_principals_write_ace` | a DACL adding full access for `WD` (Everyone) → `IM001` with `the file grants write access to another principal` |
| unit | `launch_path_refuses_a_null_dacl` | a NULL DACL → `IM001` with `the file's access control could not be verified` |
| unit `sdk/src/launcher.rs` | `launch_rechecks_the_path_dacl_at_spawn` | a DACL changed after configuration validation makes the spawn fail with `InvalidLaunchPath`; no process is created |
| unit `sdk/src/config.rs` | `launch_args_accept_loopback_binds` | `--bind 127.0.0.1:{port}`, `--bind=[::1]:{port}`, `-bind localhost:{port}` accepted |
| unit | `launch_args_reject_non_loopback_binds` | `0.0.0.0:{port}`, `[::]:{port}`, `example.com:{port}`, `*:{port}`, `--bind=0.0.0.0:{port}`, and `--bind` with no value rejected with `IM001` |
| unit `sdk/src/platform/oauth_pipe.rs` | `oauth_pipe_security_descriptor_admits_only_owner_and_system` | read the created pipe's DACL back: exactly two access-allowed ACEs, `S-1-3-4` (OWNER RIGHTS) and `S-1-5-18` (SYSTEM), each generic-all; no other ACE |
| unit | `oauth_pipe_open_mode_rejects_remote_clients_and_a_second_instance` | the open-mode helper contains `PIPE_REJECT_REMOTE_CLIENTS` and `FILE_FLAG_FIRST_PIPE_INSTANCE`; a second `FIRST_PIPE_INSTANCE` create of the same name while the first is open fails |

### Files the coder may touch

`sdk/src/config.rs`, `sdk/src/launcher.rs`,
`sdk/src/platform/oauth_pipe.rs`, `sdk/src/platform.rs` (or a new
`sdk/src/platform/security.rs` helper; say which), tests in those modules.
ADR 0009 decision 12 (SYSTEM admitted to the pipe DACL; Administrators and
SYSTEM admitted to the launch-path DACL) is the architect's amendment.

### Security-review checklist points

Items 2 (key material buffers), 4 (validate lengths before allocating or
reading; bound the SDDL and DACL walk), and 5 (registry values and the launch
path are untrusted; fail closed with `IM001`).

## Part 7 — Authorization coverage (G6-22)

### Contract

**Rust (`crates/flex-odbc-server`).** Replace the `Option<&'static str>` return
with an exhaustive classification and add no `_` arm:

```rust
pub(crate) enum Operation { Governed(&'static str), Exempt, Unknown }
pub(crate) fn governed_operation(request: &Request) -> Operation
```

- Governed: the existing twenty plus `set_pos`, `more_results`, `enumerate`.
- Exempt: `hello`, `alloc_env`, `free_env`, `set_env_attr`, `alloc_connect`,
  `disconnect`, `free_connect`, `free_stmt`, `free_cursor`, `auth_config`,
  `cancel`.
- `body: None` → `Unknown`. Every `request::Body` variant is listed; a new
  variant is a compile error until it is classified.
- Dispatch: with a policy configured, `Unknown` returns the gRPC
  `Status::invalid_argument("the request carries no operation")` before the
  handler, with no audit line (there is no operation name). `Exempt` dispatches
  as today. `Governed` builds the context, decides, audits, and either
  dispatches or denies. Without a policy, `Unknown` dispatches as today
  (pre-authorization behavior preserved).
- `RequestContext` mapping for the new operations: `set_pos` and
  `more_results` carry `connection_id` and `statement_id`; `enumerate` carries
  `connection_id` and `statement_id: None` (its request has no statement id).
- Denial shapes: `set_pos` and `more_results` use `OperationResponse`
  (`success = false`, `status = ERROR`, `sql_state = "42000"`, fixed message
  `Request denied by the server authorization policy`). `enumerate` uses
  `EnumerateResponse { supported: true, success: false, sql_state: "42000",
  error_message: <fixed> }` (no items) so the host reports the denial rather
  than "not offered". `reply_shape` maps `enumerate` to that reply.

**C# (`samples/csharp-sample/src/Server/GrpcService.cs`).**
`GovernedOperation` adds `SetPos => "set_pos"`, `MoreResults =>
"more_results"`, `Enumerate => "enumerate"`. With a policy, a request whose
`BodyCase` is `None` returns `Status.InvalidArgument` before the handler. The
C# oneof is closed, so `None` is the only unknown case.

**Java (`samples/java-sample/.../server/GrpcService.java`).**
`governedOperation` adds `SET_POS`, `MORE_RESULTS`, `ENUMERATE`. With a policy,
`BODY_NOT_SET` returns `Status.INVALID_ARGUMENT` before the handler. The Java
oneof is closed, so `BODY_NOT_SET` is the only unknown case.

The recorded exemptions stay, and the principal stays the fixed listener
string (no mTLS peer identity; one listener per principal). The audit line is
unchanged and never contains a secret.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| Rust unit `crates/flex-odbc-server/src/tests.rs` | `policy_denies_set_pos_with_42000` | `OperationResponse` 42000, fixed message, session usable afterwards |
| Rust unit | `policy_denies_more_results_with_42000` | `OperationResponse` 42000 |
| Rust unit | `policy_denies_enumerate_with_42000` | `EnumerateResponse { supported: true, success: false, sql_state: "42000" }` |
| Rust unit | `policy_rejects_a_none_body_with_invalid_argument` | gRPC `InvalidArgument`, handler not reached, no audit line |
| Rust unit | `without_policy_a_none_body_still_dispatches` | pre-authorization behavior preserved |
| Rust unit | `new_governed_operations_carry_their_context` | set_pos/more_results ids; enumerate `statement_id: None` |
| C# unit `samples/csharp-sample/test/Server/GrpcServerTests.cs` | `PolicyDeniesSetPosWith42000`, `PolicyDeniesMoreResultsWith42000`, `PolicyDeniesEnumerateWith42000` | same shapes |
| C# unit | `PolicyRejectsANoneBodyWithInvalidArgument` | `InvalidArgument`, handler not reached |
| Java unit `.../server/GrpcServerTest.java` | `policyDeniesSetPosWith42000`, `policyDeniesMoreResultsWith42000`, `policyDeniesEnumerateWith42000` | same shapes |
| Java unit | `policyRejectsABodyNotSetWithInvalidArgument` | `INVALID_ARGUMENT`, handler not reached |
| SDK conformance `test-harness/tests/statement_set_pos.rs` | `authorization_deny_on_set_pos_returns_42000` | `MOCK_SIDECAR_AUTHZ_DENY=set_pos`: `SQLSetPos` is `SQL_ERROR`/`42000` with the fixed message; a following `SQLFetch`/execute succeeds |

`MOCK_SIDECAR_AUTHZ_DENY` is a comma list of governed operation names; the
mock installs an `AuthorizationPolicy` denying exactly those with reason
`test` and passes it to `flex_odbc_server::bind`. An unrecognized name is a
startup usage error (stderr + non-zero), so a typo cannot silently allow.

### Files the coder may touch

`crates/flex-odbc-server/src/authorization.rs`,
`crates/flex-odbc-server/src/service.rs`,
`crates/flex-odbc-server/src/tests.rs`,
`samples/csharp-sample/src/Server/GrpcService.cs`,
`samples/csharp-sample/test/Server/GrpcServerTests.cs`,
`samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java`,
`samples/java-sample/src/test/java/dev/flexconnect/odbc/server/GrpcServerTest.java`,
`test-harness/src/bin/mock_sidecar.rs`,
`test-harness/tests/statement_set_pos.rs`. ADR 0007 §4a and
`docs/test-specs/phase-7/authorization-policy.md` are the architect's
amendments (governed list, `EnumerateResponse` denial family, `body: None`
rejection).

### Security-review checklist points

Items 1 (the audit line and the denial message never carry a secret or the
policy reason across the wire) and 5 (an unclassified request is untrusted
input; fail closed with `InvalidArgument` when a policy is configured).

## Expected outcomes

No SQL Server capture exists; every value below is from the reference digest,
an ADR decision, or the frozen contract above. `Match` is exact unless stated.

| Call / case | Return | SQLSTATE | Match |
|---|---|---|---|
| Connect, material bit advertised, `OAuth2AccessToken` sentinel | `SQL_SUCCESS` | — | `auth_config` and `connect` texts contain no sentinel |
| Connect, material bit advertised, `OAuth2ClientSecret`/`OAuth2RefreshToken`/`CertificatePassword` sentinel | `SQL_SUCCESS` or `SQL_ERROR` | `IM001` when no endpoint is configured | the `auth_config` text (and any `connect` text) contains no sentinel |
| Connect, material bit advertised, `PWD`/`ApiKey`/`AccessToken` sentinel | `SQL_SUCCESS` | — | no sentinel on the wire |
| Connect, no material bit, `PWD`/`ApiKey`/`AccessToken` sentinel | `SQL_ERROR` | `IM001` | no `auth_config` and no `connect` frame (the family requires the material bit); the redactor's false branch is unit-only |
| Cross-mapped token-response name | `SQL_ERROR` | `IM001` | no `connect`, no token request; message names the category |
| Sidecar endpoint beside an app secret with no app endpoint/discovery point | `SQL_ERROR` | `IM001` | no token request |
| Sidecar endpoint on a foreign origin | `SQL_ERROR` | `IM001` | no token request; no URL in the diagnostic |
| Sidecar scope widens the app scope | `SQL_ERROR` | `IM001` | no token request |
| Discovery issuer mismatch | `SQL_ERROR` | `IM001` | no token request |
| OAuth endpoint answers `307` | `SQL_ERROR` | `HY000` | exactly one request; body not re-sent (seam in the default gate; real-listener row deferred) |
| Any auth `Debug` rendering with a sentinel | — | — | `<redacted>`; sentinel absent |
| Launch token | — | — | 43 chars, base64url, no `=`; entropy buffer zeroed |
| `InvalidLaunchArgs` with a sentinel value | `SQL_ERROR` | `IM001` | reason only; sentinel absent |
| Launch path with a foreign write ACE or NULL DACL | `SQL_ERROR` | `IM001` | refused before spawn |
| Non-loopback `--bind` | `SQL_ERROR` | `IM001` | refused before spawn |
| Policy deny on `set_pos`/`more_results` | `SQL_ERROR` | `42000` | `OperationResponse`, fixed message; session usable |
| Policy deny on `enumerate` | `SQL_ERROR` | `42000` | `EnumerateResponse`, `supported = true`, no items |
| Policy configured, `body: None` | gRPC `InvalidArgument` | — | handler not reached; no audit line |

## Replay plan

- `DriverApi` methods needed: none new. The SDK-conformance cases use
  `SQLDriverConnect`/`SQLConnect`, `SQLSetPos`, `SQLFetch`, `SQLMoreResults`,
  and `SQLExecDirect` as they exist.
- Replay test location and scenario filter: **no `function_baselines.json`
  scenario is added**, so no `PENDING_REPLAY` entry, no golden-list change, and
  no `REQUIRED_SCENARIOS` change. The new coverage lives in `sdk/` unit tests,
  `sdk/abi-tests/tests/wire_redaction.rs`,
  `crates/flex-odbc-proto` unit tests, `crates/flex-odbc-server` unit tests,
  `test-harness/tests/auth_wire.rs`, `test-harness/tests/statement_set_pos.rs`,
  and the C#/Java sample suites.
- Scenario outcomes: not applicable (zero scenarios); there is no flex/portable
  scenario to replay green or mark pending. State this in the PR body so a
  reviewer does not look for a baseline diff.
- Assertions: exact SQLSTATE and return code; sentinel absence; exact `Debug`
  renderings; exact token alphabet/length; exact gRPC status for the
  `body: None` case. No server message text is matched.

## Accepted limitations / deferrals

The architect copies these rows into `docs/deferred.md` (one `###` item each)
and files them in the next approved batch.

| # | Item | Status | Owner / note |
|---|---|---|---|
| 1 | Custom-scheme helper receives `code` and `state` on its command line | accepted | Browser-to-scheme-handler contract; PKCE S256, one-shot `state`, one-shot pipe bound it (ADR 0009 decision 12). No interface change. |
| 2 | Authenticode signature / `SidecarLaunchSha256` pin of the launch executable | deferred | The per-child SPKI pin and token are the current authentication (ADR 0021 §5, decision 9). A binary signature check is a separate change. |
| 3 | Deterministic OAuth pipe name can be pre-created by a same-user process | accepted | Same-user trust boundary; `FILE_FLAG_FIRST_PIPE_INSTANCE` does not fix pre-creation (ADR 0009 decision 12). Concurrent connects still fail `HY000`. |
| 4 | Server principal is the fixed listener string; no mTLS peer identity | accepted | ADR 0007 §4a: deployments needing per-caller identity run one listener per principal. |
| 5 | The session-lifetime `AsciiMetadataValue` cannot be zeroized | accepted | Third-party tonic type has no `Zeroize`; `set_sensitive(true)` marks it, and the `String` it came from is wiped (#595). |
| 6 | Conditional keys (`PWD`, `ApiKey`, `AccessToken`) stay on the wire when the sidecar does not advertise `supports_auth_material` | accepted | Those families then fail `IM001` before `connect`; a legacy sidecar already receives the raw string by ADR 0009 decision 4. The keys are dropped whenever structured auth is present. |
| 7 | A sidecar-filled token endpoint is allowed beside an app authorization/device endpoint but no app token endpoint or discovery point | accepted | Frozen plan rule (b)(i): fill is refused only when the app supplied no endpoint and no discovery point. The same-origin rule (b)(ii) applies when the app supplied an issuer or discovery URL. |
| 8 | `.claude/rules/wire-protocol.md` still describes the raw connection string on `auth_config`/`connect` | open | Operator-owned file (the lane cannot write `.claude/`); the architect records it for the operator. |
| 9 | End-to-end 30x no-resend over a real HTTPS listener | deferred | Needs the GH-runner-only real-TLS tier with a provisioned test CA already recorded in `docs/deferred.md` (2026-12-07, 2026-12-08). The default gate proves the status mapping and the option setting at the seam. |

## Conflicts / pending

- **ADR 0009 lines 209-211 vs Part 1.** The ADR says the connection string is
  forwarded unchanged and the sidecar must not log it; G6-1 records that this
  contradicts the wire-secrecy text at 206-208. This spec follows the task
  disposition (redact at both send sites) and is the frozen contract until the
  architect amends ADR 0009 decision 4 and the wire-secrecy paragraph. The
  coder implements the spec, not the unamended ADR text.
- **ADR 0007 §4a vs Part 7.** The ADR's governed list and its four denial
  reply families predate `set_pos`, `more_results`, `enumerate`, and
  `EnumerateResponse`. The architect amends §4a and the phase-7 spec first
  (governed list, `EnumerateResponse` denial family, `body: None` rejection).
  Until then the spec is authoritative for this task.
- **RFC 6749 / OIDC pages are outside the WebFetch allowlist.** The digest
  above uses the repository's verbatim clauses plus the external section
  numbers. No frozen behavior depends on an unfetched sentence; if the
  architect wants a literal RFC/OIDC quote in the ADR, the operator must widen
  the allowlist or paste the clause.
- **No capture conflict.** There is no SQL Server capture for any part, so no
  capture can contradict the reference and no `PENDING_REPLAY` entry exists.

## Acceptance criteria

- Part 1: no always-drop key and no conditional key (with structured auth)
  reaches the mock; `RequestContext` `Debug` prints `Some("<redacted>")`.
- Part 2: every cross-name, foreign-endpoint, widened-scope, and issuer
  mismatch is `IM001` before any network request.
- Part 3: a 30x from a token or device endpoint is `HY000` with exactly one
  request; no body is re-sent. The default gate proves the status mapping and
  the `WINHTTP_DISABLE_REDIRECTS` setting at the seam; the real-listener
  assertion is the deferred GH-runner-only real-TLS tier.
- Part 4: no whole-`Request` clone on the send path; the bearer metadata is
  sensitive; every listed `Debug` prints `<redacted>`; the form secret fields
  are zeroized after encoding.
- Part 5: the launch token is 43 base64url characters from 32 CSPRNG bytes and
  the entropy buffer is zeroed; `InvalidLaunchArgs` prints the reason only.
- Part 6: a foreign write ACE or NULL DACL refuses the launch at config time
  and at every spawn; a non-loopback bind is refused; the pipe DACL admits
  only the owner and SYSTEM with both pipe flags set.
- Part 7: `set_pos`, `more_results`, and `enumerate` are governed in Rust, C#,
  and Java; the Rust match is exhaustive; a configured policy rejects
  `body: None` with `InvalidArgument`; a `set_pos` deny is `42000`.
- No `test-data/expected/*`, `tools/sqlserver-baseline/`, or
  `REQUIRED_SCENARIOS` change; gate green; one PR.
