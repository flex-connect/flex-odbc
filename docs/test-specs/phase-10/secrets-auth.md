# Secrets and authorization hardening (phase-10)

Task: `10-secrets-auth` (findings G6-1, G6-4, G6-5, G6-6, G6-7, G6-20,
G6-22; G6-2 is already resolved on main and G6-3 is accepted by design under
the sidecar-authoritative provider configuration). Branch: `feat/secrets-auth`.
Frozen test contract for the coder; the architect owns this file and commits
it as the fixture.

The sidecar-authoritative OAuth2 provider configuration landed on main in
commit `3fdd0ef6` (`8-oauth-sidecar-config`), and the custom-scheme OAuth2
helper and named pipe were removed by `8-remove-oauth-custom-scheme`; this
fixture is revised on top of both. Part 2(a) is already satisfied by main's
`TokenResponseFields::validate`; Part 2(b) is removed (superseded by the
sidecar-authoritative model). Parts 1, 3, 4, 5, 6, and 7 remain this task's
contract. Part 4's send-by-value change already landed in `fdbaccda`; the
remaining Part 4 items are listed below.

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
- ADR 0009 `docs/adr/0009-data-source-auth.md`: decisions 2, 4, and 5
  (sidecar-authoritative provider metadata, the auth-config exchange, the
  redacted wire connection string, and token-response field names), decision 6
  (discovery and issuer matching), decision 8 (SQLSTATE mapping), and
  decision 9 (secret handling and launch trust). Decision 12 (custom-scheme
  redirects and the one-shot pipe) is superseded and removed.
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
  reuses it for a host-side auth configuration defect, including the existing
  provider/token-response checks (Part 2(a)) and the launch-configuration
  rejections in Parts 5 and 6 of this task.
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
> for the OAuth error object. An effective name may not reuse another slot's
> reserved RFC 6749 default name (`access_token`, `token_type`, `expires_in`,
> `refresh_token`, `scope`), so the host can never read the IdP's
> `refresh_token` as the access token or otherwise cross-map slots; for
> example, `access_token = "refresh_token"` is `IM001`.

RFC 6749 §5.1 (Successful Response) parameter definitions, cited by section:
`access_token` and `token_type` are REQUIRED; `expires_in` is RECOMMENDED;
`refresh_token` is OPTIONAL; `scope` is OPTIONAL when identical to the request
scope and REQUIRED otherwise. RFC 6749 §5.2 (Error Response): `error` is
REQUIRED and is a single ASCII error code. `id_token` is the OpenID Connect
Core §2 ID Token response key; it is not one of the five RFC 6749 defaults
and is not part of the cross-name rule.

OpenID Connect Core 1.0 §2 ("ID Token Validation") requires the Issuer
Identifier to match the `iss` Claim exactly. This match is existing behavior
in `sdk/src/oauth/discovery.rs` (already implemented on main; not changed by
this task). Repository-verbatim (`sdk/src/oauth/discovery.rs` module
documentation, ADR 0009 decision 6):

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
  when the sidecar advertised `supports_auth_material` and the selected family
  has material to send: every family except an unparseable string, and except
  the UID-only/anonymous carve-out when the material bit is absent (a UID-only
  connect sends `UidOnlyAuth` when the bit is advertised, and an anonymous
  connect sends `AnonymousAuth` when it is advertised).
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

Add to `sdk/src/odbc/auth.rs` (implementation in `sdk/src/odbc/auth/echo.rs`):

```rust
/// The connection-string text the sidecar receives: secret segments removed.
pub fn wire_connection_string(completed: &str) -> String
```

There is no separate browse redactor: `browse_wire_connection_string` is
removed and `browse_connect` calls `wire_connection_string`.

`wire_connection_string` parses `completed` with `ConnectionString::parse_lenient`
(so an unparseable or bare segment is preserved and never rejected) and copies
it segment by segment. For a pair segment whose key matches (ASCII
case-insensitive), every one of the seven keys is dropped unconditionally:

| Key | Dropped when |
|---|---|
| `OAuth2ClientSecret` | always |
| `OAuth2RefreshToken` | always |
| `OAuth2AccessToken` | always |
| `CertificatePassword` | always |
| `PWD` | always |
| `ApiKey` | always |
| `AccessToken` | always |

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

All three send sites call `wire_connection_string` unconditionally:

- `sdk/src/odbc/connect.rs` `resolve_auth_selection`: the `auth_config_request`
  call receives `wire_connection_string(forwarded)`.
- `sdk/src/odbc/connect.rs` `send_connect`: `ConnectRequest.connection_string`
  is `wire_connection_string(forwarded)`.
- `sdk/src/odbc/connect.rs` `send_browse_connect_request`:
  `BrowseConnectRequest.in_connection_string` is
  `wire_connection_string(input)` and `BrowseConnectRequest.auth = 3`
  carries the inferred structured auth material.

It runs for every connect and every browse call, including when no structured
auth is sent (a UID-only or anonymous carve-out, an unparseable string, or a
sidecar without the material bit). `alloc_connect` and pre-connect attribute
replay carry no connection string. Browse uses the same family inference and
capability gates as connect: a strict-parse failure infers `Anonymous` and
sends no auth material; an inference error is `IM001` before bind/request;
material families need `supports_auth_material`; `Integrated` needs
`supports_integrated_auth` and sends `allow_ui = true`; `Certificate` needs
`supports_certificate_auth`; `OAuth2` needs both auth bits and builds only
from a literal `OAuth2AccessToken` (no `auth_config` exchange or token
acquisition; provider-only OAuth2 is `IM001` naming `OAuth2AccessToken`);
`UidOnly`/`Anonymous` send `Some(material)` only when the material bit is
advertised. A continuation gate failure terminates the sequence and releases
the binding. The residual
`DEF-2026-12-24-browse-connect-pwd-residual` is closed.
`auth_config_request` keeps its signature and copies whatever text it is
given. `echo_connection_string` and `resolved_connection_string` are
unchanged: the application still gets the completed string with `***`
substitutions and the `SAVEFILE` omission rules.

Replace the derived `Debug` on `RequestContext`
(`crates/flex-odbc-server/src/authorization.rs`) with a hand-written impl, and
change the `connection_string` field doc comment from "raw" to "redacted". The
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

### Behavior matrix (unit redactor: `wire_connection_string`)

| # | Input | Output |
|---|---|---|
| 1 | `OAuth2ClientSecret=s` | `` (empty) |
| 2 | `OAuth2RefreshToken=s` | `` |
| 3 | `OAuth2AccessToken=s` | `` |
| 4 | `CertificatePassword=s` | `` |
| 5 | `PWD=s` | `` |
| 6 | `ApiKey=s` | `` |
| 7 | `AccessToken=s` | `` |
| 8 | `PWD=s;DSN=d` | `DSN=d` |
| 9 | `ApiKey=s;DSN=d` | `DSN=d` |
| 10 | `AccessToken=s;DSN=d` | `DSN=d` |
| 11 | `OAuth2ClientSecret=s` | `` (always dropped) |
| 12 | `pWd=s;Pwd=s;PWD=s` | `` |
| 13 | `oAuTh2ClIeNtSeCrEt=s` | `` |
| 14 | `DRIVER=x;PWD=s;UID=u` | `DRIVER=x;UID=u` |
| 15 | `PWD=s;UID=u` | `UID=u` (no leading `;`) |
| 16 | `UID=u;PWD=s` | `UID=u;` (kept separator; grammar-valid) |
| 17 | `PWD={a;b};UID=u` | `UID=u` |
| 18 | `PWD={a}}b};UID=u` | `UID=u` |
| 19 | ` PWD = s ;UID=u` | `UID=u` (key trimmed) |
| 20 | `DSN=d;Database=app;UID=u` | unchanged |
| 21 | `` | `` |
| 22 | `bare text;UID=u` | `bare text;UID=u` |
| 23 | `PWD=s;PWD=t` | `` |
| 24 | `OAuth2AccessToken={a;b};DSN=d` | `DSN=d` |

The same `wire_connection_string` and these twenty-four rows apply to all
three send sites (`auth_config`, `connect`, and `browse_connect`). The former
`browse_wire_connection_string` rows 25-33 are removed; `browse_connect` now
drops all seven keys too, including `PWD`, `ApiKey`, and `AccessToken`.

### Mandatory structured authentication (owner decision 2026-12-24)

Structured authentication is mandatory: there is no legacy connection-string
credential fallback, because every sidecar is ours and speaks the secured gRPC
protocol.

- `Family::requires_auth_material()` (`sdk/src/odbc/auth/infer.rs`) returns
  true for `Integrated`, `Certificate`, `OAuth2`, `ApiKey`, `Bearer`, and
  `Basic`; it returns false only for `UidOnly` and `Anonymous`.
- A connect whose selected family carries a secret or exchange — Basic
  (`UID`/`PWD`), bearer, API key, OAuth2, integrated, or certificate — against a
  sidecar that does not advertise `supports_auth_material` fails
  `SQL_ERROR`/`IM001` before `auth_config` or `connect`: no credential-bearing
  frame is sent. `alloc_connect` and pre-connect attribute replay may already
  have run. OAuth2 still requires both `supports_auth_material` and
  `supports_auth_config`; integrated also requires `supports_integrated_auth`
  and certificate `supports_certificate_auth`; a bit without
  `supports_auth_material` is ignored (ADR 0011 §4).
- **UID-only and anonymous carve-out.** A `UID`-only connect carries no
  secret: it sends `UidOnlyAuth` when `supports_auth_material` is advertised;
  otherwise it sends no `auth` material, the redacted connection string keeps
  `UID` (not a secret), and the sidecar may read `UID` from it. The connect
  still succeeds against a sidecar without `supports_auth_material`. An
  anonymous connect carries no credential: it sends `AnonymousAuth` when the
  bit is advertised and no material otherwise, and still succeeds against a
  sidecar without the bit.
- **Unparseable connection string.** Strict parsing
  (`ConnectionString::parse`) fails, so the host infers `Anonymous` and sends no
  auth material. The lenient wire string is still redacted by
  `wire_connection_string`, so all seven secret keys are dropped and the sidecar
  sees no credential. `auth_config` may run when both bits are advertised and
  carries the redacted text. The sidecar may reject the connect; that is the
  sidecar's reply, not a host `IM001`, and no new `IM001` heuristic is added.
- **`browse_connect` structured auth.** `BrowseConnectRequest` gains
  `AuthMaterial auth = 3` (additive, no `PROTOCOL_VERSION` bump; authoritative
  when present, ADR 0009 decision 3) and `in_connection_string` uses
  `wire_connection_string`, dropping all seven keys. Browse applies the same
  family inference, capability gates, and `IM001` mappings as connect above,
  including `Integrated` with `allow_ui = true`, `Certificate` requiring its
  bit, OAuth2 building only from a literal `OAuth2AccessToken` with no
  `auth_config` exchange (a provider-only OAuth2 request is `IM001` naming
  `OAuth2AccessToken`), and `UidOnly`/`Anonymous` sending no material when the
  material bit is absent. A first-call resolution/gate failure happens before
  `alloc_connect` and `browse_connect`; a continuation failure terminates the
  sequence and releases the binding. The residual
  `DEF-2026-12-24-browse-connect-pwd-residual` is closed.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/odbc/auth.rs` | `wire_connection_string_drops_always_secret_keys` | rows 1-4, 11, 24 |
| unit | `wire_connection_string_drops_remaining_secret_keys_unconditionally` | rows 5-10 (renamed from `wire_connection_string_drops_conditional_keys_only_when_structured`) |
| unit | `wire_connection_string_key_match_is_ascii_case_insensitive` | rows 12-13 |
| unit | `wire_connection_string_preserves_order_and_separators` | rows 14-16, 19-20, 22 |
| unit | `wire_connection_string_preserves_brace_quoted_segments` | rows 17-18, 24 |
| unit | `wire_connection_string_empty_and_no_match` | rows 21-22 |
| unit | `wire_connection_string_duplicate_key_drops_every_occurrence` | row 23 |
| unit `sdk/src/odbc/auth.rs` | (removed) `browse_wire_connection_string_*` | the two browse-redactor tests are removed with that function; all seven keys are covered by the `wire_connection_string_*` tests |
| unit `sdk/src/odbc/auth` | `sidecar_with_neither_bit_makes_material_families_im001` | `requires_auth_material()` is true for Basic, Integrated, Certificate, OAuth2, Bearer, and ApiKey and false for UidOnly and Anonymous (renamed from `sidecar_with_neither_bit_keeps_the_legacy_path`) |
| unit `crates/flex-odbc-server` | `request_context_debug_redacts_connection_string` | both exact renderings above; a sentinel in the `Some` string is absent |
| unit/refusal `crates/flex-odbc-server` | existing browse-refusal tests updated | `BrowseConnectRequest` fixtures set `auth: None`; add a refusal test whose browse request carries Basic material with a sentinel: the refusal is unchanged and the sentinel is absent from the audit line and `RequestContext` `Debug` (which still reads only `in_connection_string`) |
| sample `samples/csharp-sample/test/Server/GrpcServerTests.cs` | browse-refusal test (sentinel) | `BrowseConnectRequest` builder updated; Basic material sentinel is absent from the audit line and `RequestContext`; `RequestContext` still reads only `InConnectionString` |
| sample `samples/java-sample/.../GrpcServerTest.java` | browse-refusal test (sentinel) | same as C#: builder updated, Basic material sentinel absent from the audit line and `RequestContext`, which still reads only `InConnectionString` |
| ABI `sdk/abi-tests/tests/wire_redaction.rs` | `oauth2_client_secret_sentinel_never_reaches_the_sidecar` | `auth-both` mock; `MOCK_SIDECAR_RECORD_CONNECTION_STRING`; the `auth_config` line exists and contains no sentinel (the sidecar supplies no provider metadata, so the connect may fail `IM001` and the `connect` line may be absent) |
| ABI | `oauth2_refresh_token_sentinel_never_reaches_the_sidecar` | same; the `auth_config` line exists and contains no sentinel; no token request is made |
| ABI | `oauth2_access_token_sentinel_never_reaches_the_sidecar` | `auth-both`; configure a minimal mock provider (`MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_ENDPOINT=https://token.invalid/token`) so the sidecar-authoritative model accepts the family and sends `connect`; `OAuth2AccessToken=<sentinel>`; both `auth_config` and `connect` lines present; sentinel absent from both |
| ABI | `certificate_password_sentinel_never_reaches_the_sidecar` | `auth-both` (it advertises the certificate bit) + `CertificateFile=C:\temp\x.pfx;CertificatePassword=<sentinel>`; the `auth_config` line exists and contains no sentinel; the connect outcome is not asserted |
| ABI | `pwd_sentinel_never_reaches_the_sidecar` | same, Basic family |
| ABI | `api_key_sentinel_never_reaches_the_sidecar` | same, API-key family |
| ABI | `access_token_sentinel_never_reaches_the_sidecar` | same, Bearer family |
| ABI `sdk/abi-tests/tests/wire_redaction.rs` | `browse_connect_pwd_sentinel_never_reaches_the_sidecar` | `auth-both` + `MOCK_SIDECAR_RECORD_CONNECTION_STRING`; per-family browse calls (Basic, ApiKey, Bearer, OAuth2, Certificate, Integrated) each record one `browse_connect` wire line keeping non-secret keys and dropping all seven secret keys and sentinels; Basic and ApiKey calls prove structured auth reached the sidecar |
| ABI `sdk/abi-tests/tests/auth_abi.rs` | `legacy_sidecar_still_connects_with_uid_pwd` | flipped (name retained): `auth-none` mock; `SQLConnect` with UID/PWD is `SQL_ERROR`/`IM001`; the report has no `request connect` |
| SDK conformance `test-harness/tests/auth_wire.rs` | `auth_config_and_connect_carry_the_redacted_connection_string` | `auth-both` + record knob; one certificate-family connect (`CertificateFile=C:\temp\x.pfx`) whose connection string also carries `DRIVER`, `DSN`, `UID`, a kept non-secret key (`Database=app`), and all seven secret keys; both `auth_config` and `connect` lines exist and keep the non-secret keys; none of the seven sentinels appears |
| SDK conformance | `legacy_sidecar_without_bits_uses_the_connection_string` | flipped (name retained): `auth-none` mock; Basic UID/PWD is `SQL_ERROR`/`IM001`; no `request auth_config` and no `request connect` |
| SDK conformance | `uid_only_and_anonymous_connect_without_the_material_bit` | `auth-none` mock; UID-only (`DSN=mock;UID=user`) and anonymous (`DSN=mock`) both return `SQL_SUCCESS`; no `request auth_config`, one `request connect`, no `auth` line; the report shows the redacted string with `UID` kept for UID-only |
| SDK conformance | `unparseable_connection_string_is_redacted_and_sends_no_material` | `auth-both` + record knob; `DSN=mock;bare segment;UID=user;PWD=<sentinel>;ApiKey=<sentinel>;AccessToken=<sentinel>`; both `auth_config` and `connect` lines keep the bare and non-secret segments and drop `PWD`/`ApiKey`/`AccessToken`; no `auth` line; the connect succeeds through the mock's no-material path |
| SDK conformance `test-harness/tests/connection_browse_connect.rs` | `browse_connect_redacts_secret_wire_keys` (updated) | `auth-both` + record knob; per-family browse calls (Basic, ApiKey, Bearer, OAuth2, Certificate, Integrated) each record one wire line keeping non-secret keys and dropping all seven secret keys and sentinels; the report records each family's `auth` line including `integrated allow_ui=true` and certificate `password=present` |
| SDK conformance | `browse_connect_sends_structured_auth_material` | default mode + record knob; the three-level UID/PWD browse completes with `PWD` in the completed string, records `auth basic`, and every browse wire line drops `PWD` and the secret |
| SDK conformance | `browse_connect_material_family_without_material_bit_is_im001` | `auth-none`; Basic, ApiKey, and Bearer first calls are `SQL_ERROR`/`IM001` with the family message before any `alloc_connect`/`browse_connect`; a Basic continuation is `IM001`, releases the binding, and a later call starts a new first call |
| SDK conformance | `browse_connect_unparseable_string_is_redacted_and_sends_no_material` | default mode + record knob; an unparseable browse string returns `SQL_NEED_DATA`, records no `auth` line, and the wire line keeps `DSN`/bare/`UID` while dropping all seven secret keys and sentinels |
| SDK conformance | `browse_connect_uid_only_and_anonymous_send_no_secret` | default mode + record knob; anonymous and UID-only sequences complete, record `auth anonymous`/`auth uid_only`, and no wire line carries a secret key |
| SDK conformance | `browse_connect_auth_inference_error_is_im001`, `browse_connect_oauth2_material_rules`, `browse_connect_integrated_and_certificate_bits_are_required` | browse inference errors, OAuth2 both-bit/literal-token rules (no `auth_config`), and integrated/certificate bit gates match the connect rules, with no sentinel in diagnostics |

The redactor has no conditional branch: all seven keys are dropped in every
case on `auth_config`, `connect`, and `browse_connect`, including an
unparseable string and a call with no structured auth (UID-only, anonymous,
or a sidecar without the material bit). The UID-only/anonymous carve-out is
proven end to end against `auth-none` for connect and browse.

### Files the coder may touch

`sdk/src/odbc/auth.rs`, `sdk/src/odbc/auth/echo.rs`,
`sdk/src/odbc/auth/infer.rs`, `sdk/src/odbc/auth/material.rs`,
`sdk/src/odbc/connect.rs`,
`crates/flex-odbc-server/src/authorization.rs`,
`crates/flex-odbc-server/src/tests.rs`,
`sdk/abi-tests/tests/wire_redaction.rs`,
`sdk/abi-tests/tests/auth_abi.rs`,
`test-harness/src/bin/mock_sidecar.rs` (record knob),
`test-harness/src/lib.rs` (`run_ok_path` signature ripple),
`test-harness/tests/auth_wire.rs`,
`test-harness/tests/connection_browse_connect.rs`,
`test-harness/tests/mock_default_auth.rs`, `proto/connection.proto`,
`crates/flex-odbc-proto/src/lib.rs`, and the sidecar browse constructors
(Rust, C#, Java). ADR 0009 is amended in this fixture revision.

### Security-review checklist points

Items 1 (no secret in a request that does not need it; sentinel test) and 5
(the completed connection string is untrusted input parsed by `scan_segment`;
validate before use, never log). Item 2 applies to the unconditional-key rule:
no secret key crosses the wire in the connection string, and Basic without
`supports_auth_material` sends no credential-bearing frame.

## Part 2 — Sidecar-supplied OAuth names (G6-2, G6-3)

### (a) Token-response field names — already satisfied on main

This requirement is already implemented on main (commit `3fdd0ef6`, task
`8-oauth-sidecar-config`) and needs no code change in this task.
`TokenResponseFields::validate` (`sdk/src/oauth/config.rs`) enforces:

- The five effective names default to `access_token`, `token_type`,
  `expires_in`, `refresh_token`, and `scope`; an absent or empty sidecar name
  falls back to its RFC 6749 §5.1 default.
- A non-empty name is 1 to 128 UTF-8 bytes and contains no C0 control
  character or DEL; an over-long or control-character name is `IM001`.
- `error` is rejected for every field (`IM001`, message
  `the sidecar token-response {category} field name is reserved for the OAuth error object`).
- Two effective names that are equal are rejected (`IM001`, message
  `the sidecar token-response {category} field name duplicates another effective name`).
- An effective name may not equal another slot's reserved RFC 6749 default
  (`access_token`, `token_type`, `expires_in`, `refresh_token`, `scope`); a
  match is `IM001` with the frozen message:

  ```text
  the sidecar token-response {category} field name reuses another slot's reserved RFC 6749 default name
  ```

  An effective name equal to the field's own default is accepted. `{category}`
  is one of `access-token`, `token-type`, `expires-in`, `refresh-token`,
  `scope`. Diagnostics name the category only, never the supplied name value.
- An unknown expiry mode is `IM001`. The map is validated whenever the
  sidecar provider is consumed, even when a literal `OAuth2AccessToken` means
  no token response is parsed, so a defect is `IM001` before any token
  request.

The rule covers every ordered pair of the five slots, not a four-name subset;
`id_token` is not one of the reserved RFC 6749 defaults and is not part of the
rule. Existing tests of record (keep them green; no new test name is frozen
for Part 2(a)):

| Tier | Existing test | Covers |
|---|---|---|
| unit `sdk/src/oauth/config.rs` | `token_response_field_map_defaults_to_the_standard_names` | defaults and expiry modes |
| unit | `invalid_token_response_field_name_is_im001` | over-length, C0, DEL |
| unit | `reserved_or_duplicate_token_response_field_name_is_im001` | `error`, duplicate; diagnostic omits the value |
| unit | `reserved_cross_name_token_response_field_name_is_im001` | five cross-mapped slots; diagnostic omits the name |
| unit | `token_response_field_map_is_validated_without_a_token_request` | validation with a literal access token |
| SDK conformance `test-harness/tests/auth_wire.rs` and `test-harness/tests/oauth_flows.rs` | `provider_validation_failures_are_im001_end_to_end` | the `"reserved cross-name token_response_fields"` case: `auth-both`, installed provider, `MOCK_SIDECAR_AUTH_OAUTH2_TOKEN_RESPONSE_ACCESS_TOKEN=refresh_token`, `OAuth2AccessToken=literal`; `SQL_ERROR`/`IM001`, `auth_config` sent, no `connect`, no HTTP request |
| SDK conformance `test-harness/tests/oauth_flows.rs` | `sidecar_token_response_field_names_drive_the_connect`, `invalid_sidecar_token_response_field_map_is_im001_end_to_end` | a valid map drives parsing; an invalid map is `IM001` |

### (b) Endpoint, discovery, scope, and issuer trust — superseded; not part of this task

The owner decision of 2026-12-17 makes the sidecar the admin-configured source
of truth for OAuth2 provider and client configuration (commit `3fdd0ef6`;
ADR 0009 decisions 2, 4, 5). The 13 provider keys (`OAuth2Preset`,
`OAuth2Flow`, `OAuth2ClientId`, `OAuth2ClientAuth`, `OAuth2DiscoveryUrl`,
`OAuth2Issuer`, `OAuth2AuthorizationEndpoint`, `OAuth2TokenEndpoint`,
`OAuth2DeviceAuthorizationEndpoint`, `OAuth2Scope`, `OAuth2RedirectUri`,
`OAuth2HttpTimeoutMs`, `OAuth2InteractiveTimeoutMs`) are rejected `IM001` by
presence before inference, `auth_config`, or `connect`. There is therefore no
application-supplied endpoint, discovery point, or scope to compare against
the sidecar, and the earlier "app secret with no app endpoint", "same origin",
and "scope widening" rules are removed: they would require changing main's
sidecar-authoritative code. G6-3 is accepted by design under the
sidecar-authoritative model; the accepted residual is recorded in ADR 0009
decision 4 (**Accepted residual: sidecar-authoritative provider trust**).

Discovery issuer matching is existing behavior and unchanged:
`sdk/src/oauth/discovery.rs` compares the document's `issuer` with a configured
issuer after removing exactly one trailing `/` from each side, and a mismatch
is `IM001` with `the OIDC discovery issuer does not match the configured
sidecar provider issuer`; with no configured issuer the document's issuer is
adopted. Existing tests: `discovery_issuer_must_match_exactly_with_trailing_slash_normalized`,
`discovery_url_issuer_must_match_when_supplied`, and the adoption test in
`sdk/src/oauth/discovery.rs`. The provider `issuer` itself is not an endpoint
and is not https-validated at config time; non-empty `authorization_endpoint`,
`token_endpoint`, `device_authorization_endpoint`, and `discovery_url` must be
absolute `https` URLs (`IM001` otherwise), and a fetched document's endpoints
must be `https` (`HY000`). No new endpoint-origin, scope-subset, or issuer
check is part of this task.

### Files the coder may touch

No Part 2 code change is required. ADR 0009 decision 4 is amended in this
fixture revision. If a coder run touches `sdk/src/oauth/config.rs`,
`sdk/src/odbc/auth.rs`, `sdk/src/oauth/discovery.rs`,
`test-harness/tests/auth_wire.rs`, or `test-harness/tests/oauth_flows.rs`, it
must keep the existing Part 2(a) tests green; no new mock mode is needed.

### Security-review checklist points

Items 1 (diagnostics name the category, never the supplied name value) and 5
(sidecar provider metadata is untrusted input; the existing fail-closed
validation stays). Item 3 is unaffected: TLS verification is never relaxed.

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
caller. Every OAuth HTTP consumer — the token exchange and refresh in
`sdk/src/oauth/token.rs`, discovery in `sdk/src/oauth/discovery.rs`, and device
authorization and device token poll in `sdk/src/oauth/device.rs` — maps a
response status in `300..=399` to `AuthError::protocol` (`SQL_ERROR`/`HY000`)
before parsing any body or OAuth `error` code; a shared helper in
`sdk/src/oauth/http.rs` is fine. In particular the device token poll's existing
body-first `authorization_pending`/`slow_down` handling must not run for a
3xx. The message names the status only, never a `Location` header or a body.
No request is retried, so no form body is re-sent.

`WINHTTP_OPTION_REDIRECT_POLICY` is not used; the frozen contract is the
stronger "never follow" (`WINHTTP_DISABLE_REDIRECTS`), and the Microsoft page
documents the default as `DISALLOW_HTTPS_TO_HTTP`, which still follows
https-to-https redirects.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/oauth/token.rs` | `redirect_status_is_protocol_error` | a scripted transport answering `307` to a token POST (body `{"error":"invalid_grant"}`, which would otherwise be `28000`) yields `AuthError::protocol`/`HY000`; exactly one request recorded; the recorded body is the original form body once |
| unit `sdk/src/oauth/discovery.rs` | `redirect_status_is_protocol_error` | a scripted transport answering `307` to the discovery GET yields `AuthError::protocol`/`HY000`; exactly one request recorded |
| unit `sdk/src/oauth/device.rs` | `redirect_status_is_protocol_error` | a scripted transport answering `307` with `{"error":"authorization_pending"}` to the device authorization POST and to a device token poll yields `AuthError::protocol`/`HY000` (not `Pending`); one request per exchange |
| unit `sdk/src/platform/winhttp.rs` (`#[cfg(windows)]`) | `winhttp_sets_disable_redirects_before_send` | the option step sets `WINHTTP_OPTION_DISABLE_FEATURE` to `WINHTTP_DISABLE_REDIRECTS` on the request handle after `WinHttpOpenRequest` and before `WinHttpSendRequest`; the test calls the factored option helper or a test observer, not the live network |
| GH-runner-only real-TLS tier `sdk/src/platform/winhttp.rs` (`#[cfg(windows)]`, `#[ignore]` by default; gate `FLEX_ODBC_REAL_TLS=1`) | `winhttp_does_not_follow_a_307` | runs only when `FLEX_ODBC_REAL_TLS=1` (when the gate is unset the test returns without binding, minting, or touching the trust store); mints a fresh test CA and a `localhost`/`127.0.0.1` leaf certificate with `rcgen`, installs the CA public certificate in `Cert:\LocalMachine\Root` (`certutil -addstore -f Root` or `Import-Certificate`; the GH `windows-latest` runner is elevated as `.github/workflows/ci.yml` asserts) and removes that CA's unique thumbprint in a drop guard; a loopback HTTPS listener (`rustls` on `127.0.0.1:0`) answers the first request with `307 Temporary Redirect` and `Location: https://127.0.0.1:<port>/second`; the production `https_request` with `TlsPolicy::System` and `ProxyPolicy::None` returns status 307; the listener accepted exactly one request and the unique body sentinel appears exactly once, with no request reaching `/second`; bounded accept/read deadline; a drop guard closes the listener, joins the listener thread, and removes the CA; the GH-runner-only `TLS 307 tests` step in the `Unit tests` job of `.github/workflows/ci.yml` asserts elevation, runs the test with `FLEX_ODBC_REAL_TLS=1` and `--ignored`, and has an `if: always()` CA-cleanup step that removes any leftover test CA even on an aborted run |

The end-to-end 307 test needs a real HTTPS listener. `winhttp_does_not_follow_a_307`
implements that tier (task `real-tls-307-no-resend-tier`) with a generated test
CA installed for the duration of the test and removed in a drop guard; there is
no custom-root, skip-verify, or plaintext seam. The frozen rule remains that
the host must never set `SECURITY_FLAG_IGNORE_UNKNOWN_CA` or any other
relax-validation flag (`docs/test-specs/phase-8/oauth-flows.md`, conflicts).
The test is `#[ignore]`d in the default hermetic gate and runs only in the
GH-runner-only tier (step `TLS 307 tests` in the `Unit tests` job, following
the `test-dm.ps1 -Provision` pattern), which also runs an `if: always()`
CA-cleanup step. The default gate still carries the status-mapping and option assertions
above, which together prove the chain hermetically without a real network or a
trust-store change. No test contacts an external host.

### Files the coder may touch

`sdk/src/platform/winhttp.rs`, `sdk/src/oauth/http.rs`,
`sdk/src/oauth/token.rs`, `sdk/src/oauth/discovery.rs`,
`sdk/src/oauth/device.rs`. No mock change.

### Security-review checklist points

Items 1 (a redirect target is never contacted; no body re-sent), 3 (TLS
verification and the TLS floor are untouched), and 5 (a 30x is untrusted
server output; parse nothing from it).

## Part 4 — Zeroize on every token path (G6-5)

### Contract

1. **Send by value — already satisfied on main.** Commit `fdbaccda` (#753)
   already changed `SessionSender::send` to
   `fn send(&mut self, request: Request, deadline: Option<Instant>) -> Result<(), IpcError>`,
   made `GrpcSender::send` encode `request.encoded_len()` and move the request
   into `request_tx.send((request, deadline))`, and updated the `sidecar.rs`
   call sites and test sender. No whole-`Request` clone remains on the send
   path; `is_fatal`/routing behavior is unchanged. No change is needed for this
   item; keep the reviewer grep below.
2. **Bearer metadata.** The `AsciiMetadataValue` built from the token calls
   `set_sensitive(true)` before it is stored in `Shared.token`. The header
   bytes are owned by a `Zeroizing<Vec<u8>>` handed to `Bytes::from_owner`, so
   the buffer is wiped when the last clone drops (2026-12-24 OOB fix).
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

   The manual impls render non-secret fields normally and replace each secret
   field with `"<redacted>"`; `ConnectRequest.auth` renders through
   `AuthMaterial`'s derived `Debug` (the redacted leaves above), and the
   example below uses `auth: None`. No SDK type adds a `Debug` that prints a
   secret. `AuthMaterial`, `CertificateAuth`, and `Request` keep their derived
   `Debug`, which now calls the redacting impls.
6. **OAuth form.** The URL-encoded form body is built in a
   `Zeroizing<Vec<u8>>` (or `Zeroizing<String>`). The encoder takes the
   `FormRequest` mutably and zeroizes `client_secret`, `code`, `code_verifier`,
   `refresh_token`, and `device_code` after writing them into the body. The
   fields are `Zeroizing<String>`/`Secret<String>` where owned; no copy
   outlives the exchange. (`device_code` is a secret under RFC 8628 and is
   carried in the device token poll form; the fixture's earlier list omitted
   it.)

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
| unit `sdk/src/oauth/http.rs` | `oauth_form_secret_fields_are_zeroized_after_encoding` | after encoding, `client_secret`/`code`/`code_verifier`/`refresh_token`/`device_code` are empty; the body (before drop) contains each value exactly once |
| ABI `sdk/abi-tests/tests/wire_redaction.rs` | `auth_material_sentinel_never_appears_in_diagnostics_or_report` | one sentinel per family (Basic password, Bearer token, API-key value, OAuth2 access token with the minimal mock provider configured, certificate password, connection string) is absent from every `SQLGetDiagRec` text and every mock report line |

The send-by-value change is already in place and compile-checked; the reviewer
greps `sdk/src/ipc/grpc.rs` for `request.clone()` and requires none on the
send path.

### Files the coder may touch

`sdk/src/ipc/mod.rs`, `sdk/src/ipc/grpc.rs`, `sdk/src/sidecar.rs`,
`sdk/src/transport.rs`, `sdk/src/platform/winhttp.rs`,
`sdk/src/oauth/http.rs`, `sdk/src/oauth/token.rs`, `sdk/src/oauth/device.rs`,
`sdk/src/oauth/mod.rs`, `sdk/src/oauth/interactive.rs`,
`sdk/src/oauth/discovery.rs`, `sdk/src/oauth/config.rs` (only if the
`HttpResponse.body` type ripple requires it; no behavior change),
`sdk/src/odbc/auth.rs` (test-support `DiscoveryTransport` constructor ripple),
`sdk/src/odbc/auth/oauth_flow.rs` (`ConsentGrant.code` consumer and test
constructor), `crates/flex-odbc-proto/build.rs`,
`crates/flex-odbc-proto/src/lib.rs` (manual `Debug` impls),
`sdk/abi-tests/tests/wire_redaction.rs`. No proto field changes. Part 4a below
is the follow-up contract for `DEF-2026-12-18-oauth-token-buffers`.

### Security-review checklist points

Items 1 (no secret in a `Debug`, log, diagnostic, or report) and 2 (zeroize on
token paths; no token copied into a longer-lived `String`). The prost
`skip_debug` change is the compile-time guard for item 1.

## Part 4a — OAuth token-buffer zeroization (DEF-2026-12-18-oauth-token-buffers)

Closes `DEF-2026-12-18-oauth-token-buffers` (recorded in
`docs/archive/deferred/archive/2026-12.md` and `docs/archive/deferred/open.md`; the architect
closes the deferred entry). Host-only security hardening: no SQL Server baseline
scenarios and no capture; `test-data/expected/*`,
`tools/sqlserver-baseline/`, `REQUIRED_SCENARIOS`, and the baseline JSON files
are unchanged. No wire, proto, or baseline change. The session-lifetime bearer
`AsciiMetadataValue` remains the documented accepted limitation (Part 4 item 2
and Accepted limitations row 3).

### Contract

1. **Response bodies.** `HttpResponse.body` (`sdk/src/oauth/http.rs`) is
   `Zeroizing<Vec<u8>>`; `HttpsResponse.body` (`sdk/src/platform/winhttp.rs`)
   is `Zeroizing<Vec<u8>>` and is moved into `HttpResponse.body` without a
   copy. `HttpResponse` `Debug` still prints only `status`, `header_count`, and
   `body_len`; `HttpsResponse` `Debug` likewise. No response body or header
   value is printed.
2. **Parsed JSON.** `parse_token_response` (`sdk/src/oauth/token.rs`),
   `parse_authorization_response` and `parse_poll_response`
   (`sdk/src/oauth/device.rs`), and `oauth_error` (`sdk/src/oauth/token.rs`)
   parse without retaining secret `serde_json::Value` strings:
   - move every string the returned struct keeps out of the `Value` (secret
     strings into `Secret<String>` without copying, for example with
     `Map::remove`/`Value::take` rather than `as_str().to_owned()`; non-secret
     strings such as `token_type` and `scope` moved or copied);
   - zeroize every remaining `Value` string (including unknown fields such as
     `id_token` and `error_description`) before the `Value` drops;
   - keep the existing classification, field-map, and error behavior
     unchanged. `parse_poll_response`'s inline error-code parse and
     `parse_authorization_response`'s error path follow the same rule.
   The zeroization of the remaining `Value` strings is a code-review
   requirement; the frozen tests do not read memory after drop (undefined
   behavior). They assert the observable `Secret<String>` types, redaction, and
   unchanged behavior.
3. **Basic `Authorization` header copies.** The Basic client-secret
   `Authorization` header copy is zeroized after the request:
   - `sdk/src/oauth/http.rs` factors
     `pub(crate) fn form_request_headers(request: &FormRequest) -> Vec<(Zeroizing<String>, Zeroizing<String>)>`
     returning `Content-Type: application/x-www-form-urlencoded` and, when
     `request.basic_authorization` is `Some`, `Authorization: <value>`; both
     name and value are `Zeroizing<String>`. `WinHttpTransport` uses it and
     passes the headers to `https_request`; the header list drops (zeroizing)
     after the request.
   - `sdk/src/platform/winhttp.rs` takes
     `headers: &[(Zeroizing<String>, Zeroizing<String>)]` in `https_request`
     and factors
     `fn encode_header_buffers(headers: &[(Zeroizing<String>, Zeroizing<String>)]) -> (Zeroizing<String>, Zeroizing<Vec<u16>>)`
     building the `\r\n`-joined header text and its NUL-terminated UTF-16 form;
     both buffers are `Zeroizing` and drop after the request.
4. **Consent code.** `ConsentGrant.code` (`sdk/src/oauth/mod.rs`) becomes
   `Secret<String>`. `sdk/src/oauth/interactive.rs` constructs it as
   `Secret::new(code)`; `sdk/src/odbc/auth/oauth_flow.rs` consumes it with
   `grant.code.expose()` (the actual consumer; `sdk/src/odbc/auth.rs` only
   re-exports the flow). `ConsentGrant` `Debug` still redacts the code as
   `"***"`.
5. **Unchanged behavior.** The existing no-logging contract and every OAuth2
   flow behavior are unchanged. No wire, proto, or baseline change. The
   session-lifetime bearer `AsciiMetadataValue` stays the documented accepted
   limitation.

### Test contract

New tests (all hermetic; no live network; no memory read after drop). The
response-body tests follow the existing `read_material_returns_a_zeroizing_buffer`
pattern (`sdk/src/transport.rs`): bind the field to the explicit
`Zeroizing<Vec<u8>>` type and compare the bytes before drop.

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/oauth/http.rs` | `http_response_body_is_a_zeroizing_buffer` | `let body: &Zeroizing<Vec<u8>> = &response.body;` and `body.as_slice() == b"token-sentinel"` |
| unit `sdk/src/oauth/http.rs` | `http_response_debug_prints_only_status_header_count_and_body_length` | exact `HttpResponse { status: 200, header_count: 1, body_len: 14 }`; neither the body sentinel nor the header sentinel appears |
| unit `sdk/src/oauth/http.rs` | `basic_authorization_header_is_a_zeroizing_buffer` | `form_request_headers` returns `Vec<(Zeroizing<String>, Zeroizing<String>)>`; with `basic_authorization: Some(Secret::new("Basic header-sentinel"))` the `Authorization` value is `&Zeroizing<String>` equal to `"Basic header-sentinel"` and the `Content-Type` header is present; with `None` no `Authorization` header is returned |
| unit `sdk/src/platform/winhttp.rs` (`#[cfg(windows)]`) | `https_response_body_is_a_zeroizing_buffer` | `let body: &Zeroizing<Vec<u8>> = &response.body;` and `body.as_slice() == b"token-sentinel"` |
| unit `sdk/src/platform/winhttp.rs` (`#[cfg(windows)]`) | `https_response_debug_prints_only_status_header_count_and_body_length` | exact `HttpsResponse { status: 200, header_count: 1, body_len: 14 }`; neither the body sentinel nor the header sentinel appears |
| unit `sdk/src/platform/winhttp.rs` (`#[cfg(windows)]`) | `winhttp_header_buffers_are_zeroizing` | `encode_header_buffers` returns `(Zeroizing<String>, Zeroizing<Vec<u16>>)`; text is `"Authorization: Basic header-sentinel\r\n"`; UTF-16 is the same text plus a trailing NUL |
| unit `sdk/src/oauth/mod.rs` | `consent_grant_debug_redacts_the_code` | `let code: &Secret<String> = &grant.code;`; `code.expose() == "code-sentinel"`; exact `ConsentGrant { code: "***", redirect_uri: "http://127.0.0.1:45123/callback" }`; `code-sentinel` absent |
| unit `sdk/src/oauth/token.rs` | `parsed_token_response_secrets_stay_secret_and_redacted` | `parse_token_response` returns `access_token: Secret<String>` and `refresh_token: Option<Secret<String>>`; `expose()` returns the sentinels; `format!("{token:?}")` contains `Secret(***)` and none of `access-sentinel`, `refresh-sentinel`, `id-token-sentinel`, `error-description-sentinel` |
| unit `sdk/src/oauth/device.rs` | `parsed_device_authorization_secrets_stay_secret_and_redacted` | `parse_authorization_response` returns `device_code`, `user_code`, `verification_uri`, and `verification_uri_complete` as `Secret<String>`; `expose()` returns the sentinels; `format!("{authorization:?}")` contains `Secret(***)` and none of the sentinels (including an unknown `id_token` sentinel) |
| unit `sdk/src/oauth/device.rs` | `parsed_device_poll_token_secrets_stay_secret_and_redacted` | `parse_poll_response` returns `PollOutcome::Token` with `access_token: Secret<String>` and `refresh_token: Option<Secret<String>>`; `expose()` returns the sentinels; `format!("{outcome:?}")` contains `Secret(***)` and none of the sentinels (including an unknown `id_token` sentinel) |

Existing tests that must stay green (the `HttpResponse.body` type ripple
updates test constructors to `Zeroizing::new(...)`; the `ConsentGrant.code`
type ripple updates `interactive.rs`'s
`loopback_listener_binds_127_0_0_1_on_an_ephemeral_port_and_serves_one_request`
assertion to `grant.code.expose() == "test-code"` and `oauth_flow.rs`'s
`FakeConsent` constructor to `Secret::new(...)`; no assertion changes other
than that):

| Tier | Existing test | Covers |
|---|---|---|
| unit `sdk/src/oauth/http.rs` | `oauth_form_secret_fields_are_zeroized_after_encoding` | form secret zeroization unchanged |
| unit `sdk/src/oauth/http.rs` | `scripted_transport_records_the_tls_and_proxy_policy`, `recorded_policy_is_system_trust_and_never_trust_material`, `tls_and_proxy_policy_have_no_custom_or_insecure_variant` | transport policy and no-logging unchanged |
| unit `sdk/src/oauth/token.rs` | `client_credentials_posts_grant_type_scope_and_client_auth`, `basic_client_authentication_uses_form_urlencoded_credentials`, `authorization_code_exchanges_code_with_verifier_and_configured_secret` | request construction and Basic encoding unchanged |
| unit `sdk/src/oauth/token.rs` | `token_response_requires_access_token_and_bearer_type`, `token_response_uses_the_standard_field_names_by_default`, `token_response_renamed_fields_are_parsed_for_every_grant`, `missing_expires_in_keeps_unknown_expiry`, `missing_refresh_token_keeps_the_fresh_or_interactive_fallback` | classification, field map, and parsing unchanged |
| unit `sdk/src/oauth/token.rs` | `token_error_is_classified_by_error_code_never_the_body`, `redirect_status_is_protocol_error`, `provider_http_timeout_bounds_the_request` | error classification, redirect, and timeout unchanged |
| unit `sdk/src/oauth/device.rs` | `device_authorization_request_posts_client_id_and_scope`, `device_authorization_response_requires_device_code_user_code_verification_uri_and_expires_in`, `device_authorization_interval_defaults_to_5`, `device_authorization_network_or_tls_failure_is_08001`, `device_authorization_oauth_error_is_28000` | device authorization parsing and errors unchanged |
| unit `sdk/src/oauth/device.rs` | `redirect_status_is_protocol_error`, `device_poll_uses_the_device_code_grant_and_client_id`, `device_poll_waits_interval_before_the_first_request_and_between_requests`, `authorization_pending_keeps_polling`, `slow_down_adds_5_seconds_to_the_interval`, `access_denied_is_28000`, `expired_token_is_28000`, `device_code_expiry_stops_polling_as_28000`, `interactive_timeout_stops_polling_as_hy008`, `device_token_requires_access_token_and_bearer_type`, `token_response_renamed_fields_are_parsed_for_the_device_poll` | device poll behavior unchanged |
| unit `sdk/src/oauth/device.rs` | `device_token_caches_under_the_device_code_flow`, `device_refresh_token_refreshes_silently`, `device_flow_values_never_appear_in_a_diagnostic`, `presenter_shows_user_code_and_verification_uri`, `verification_uri_complete_launches_the_browser`, `presenter_failure_is_hy000`, `verification_uri_complete_launch_failure_falls_back_to_the_base_uri` | cache, refresh, presenter, and no-logging unchanged |
| unit `sdk/src/oauth/discovery.rs` | `redirect_status_is_protocol_error`, `discovery_fetches_the_well_known_document`, `discovery_issuer_must_match_exactly_with_trailing_slash_normalized`, `discovery_requires_https_present_endpoints`, `malformed_discovery_metadata_is_hy000`, `discovery_network_or_tls_failure_is_08001`, `discovery_supplies_the_device_authorization_endpoint`, `discovery_without_a_device_authorization_endpoint_is_hy000`, `discovery_non_https_device_authorization_endpoint_is_hy000`, `discovery_metadata_is_cached_per_issuer_for_the_ttl`, `discovery_metadata_is_refetched_at_the_ttl_boundary`, `expired_discovery_refetch_failure_surfaces_the_discovery_mapping`, `discovery_refetch_is_single_flight_per_issuer`, `discovery_leader_panic_releases_the_flight`, `token_transport_failure_refetches_discovery_once_without_retrying_the_token_request`, `token_transport_failure_with_a_failed_refetch_keeps_the_previous_metadata`, `non_transport_token_failure_does_not_refetch_discovery`, `provider_token_endpoint_does_not_refetch_discovery`, `discovery_url_fetches_the_exact_supplied_url`, `sidecar_discovery_url_wins_over_sidecar_issuer`, `non_https_discovery_url_is_im001`, `device_code_discovery_url_fetches_the_exact_supplied_url`, `device_code_non_https_discovery_url_is_im001`, `sidecar_default_scope_is_the_full_space_delimited_string`, `discovery_url_issuer_must_match_when_supplied`, `discovery_url_without_an_issuer_adopts_the_document_issuer`, `discovery_cache_key_is_the_normalized_issuer_or_the_discovery_url`, `token_transport_failure_refetches_the_same_discovery_url`, `discovery_cache_entries_are_bounded_to_the_cap`, `discovery_cache_evicts_the_oldest_entry_at_the_cap` | discovery behavior unchanged |
| unit `sdk/src/oauth/config.rs` | `token_response_field_map_defaults_to_the_standard_names`, `invalid_token_response_field_name_is_im001`, `reserved_or_duplicate_token_response_field_name_is_im001`, `reserved_cross_name_token_response_field_name_is_im001`, `token_response_field_map_is_validated_without_a_token_request`, `pre_acquired_access_token_requires_no_issuer_endpoints_or_client_id`, `host_side_oauth2_keys_remain_available` | Part 2(a) and config behavior unchanged |
| unit `sdk/src/oauth/interactive.rs` | `loopback_listener_binds_127_0_0_1_on_an_ephemeral_port_and_serves_one_request` (assertion updated to `grant.code.expose()`), `fixed_redirect_port_is_honored`, `callback_state_mismatch_is_28000`, `interactive_timeout_is_hy008`, `interactive_timeout_interrupts_a_dribbling_callback`, `browser_launch_failure_is_hy000`, `consent_returns_a_minimal_html_page_and_closes`, `noprompt_is_never_interactive`, `access_denied_is_28000` | consent behavior unchanged |
| unit `sdk/src/odbc/auth/oauth_flow.rs` | `oauth2_secrets_never_appear_in_diagnostics_trace_debug_or_recorded_http_bodies`, `authorization_code_discovery_without_an_authorization_endpoint_is_hy000`, `authorization_code_exchange_uses_the_consent_redirect_uri`, `the_host_side_acquisition_carries_the_connection_cancel_window`, `cancel_before_the_token_post_skips_the_exchange_and_returns_hy008`, `retry_policy_maps_refresh_failures_to_sqlstates` | flow, consent consumption, and no-logging unchanged |
| unit `sdk/src/odbc/auth/material.rs` | `sidecar_discovery_url_wins_over_sidecar_issuer` | `DiscoveryTransport` ripple unchanged |
| unit `sdk/src/platform/winhttp.rs` | `winhttp_sets_disable_redirects_before_send`, `one_configured_deadline_bounds_the_host_side_exchange` | redirect option and deadline unchanged |
| unit `sdk/src/secret.rs` | `debug_is_redacted`, `clone_keeps_the_value_but_not_the_debug` | `Secret` redaction unchanged |
| unit `sdk/src/transport.rs` | `read_material_returns_a_zeroizing_buffer` | the zeroizing-buffer test pattern; unchanged |

### Files the coder may touch

`sdk/src/oauth/http.rs`, `sdk/src/oauth/token.rs`, `sdk/src/oauth/device.rs`,
`sdk/src/oauth/mod.rs`, `sdk/src/oauth/interactive.rs`,
`sdk/src/oauth/discovery.rs`, `sdk/src/oauth/config.rs` (only if the
`HttpResponse.body` type ripple requires it; no behavior change),
`sdk/src/odbc/auth.rs` (test-support `DiscoveryTransport` constructor ripple),
`sdk/src/odbc/auth/oauth_flow.rs` (`ConsentGrant.code` consumer and test
constructor), `sdk/src/platform/winhttp.rs`. No wire, proto, or baseline
change. `docs/archive/deferred/open.md` and `docs/archive/deferred/archive/2026-12.md` are
architect-owned; the architect closes `DEF-2026-12-18-oauth-token-buffers`.

### Security-review checklist points

Items 1 (no secret in a `Debug`, log, diagnostic, or report; the response-body
`Debug` prints only lengths) and 2 (zeroize on token paths; no token copied into
a longer-lived `String`; the Basic header copies and the consent code are
wiped). The `Value`-string zeroization is verified by inspection because a
memory-after-drop test is undefined behavior.

## Part 5 — Launch token and launch-argument diagnostics (G6-7)

### Contract

- **Token mint.** `LaunchMaterial::mint` mints the token as the unpadded
  base64url encoding of the 32 CSPRNG bytes: alphabet `A-Z a-z 0-9 - _`, length
  43, no `=`. Encoding takes `&mut [u8; 32]`, builds the string, and calls
  `zeroize()` on the array before returning. Base64 maps six bits per
  character with no modulo reduction, so there is no modulo bias. The 42nd
  character carries bits 0-251 and the 43rd carries the last four bits plus two
  zero bits, so it is one of the sixteen base64url indices 0, 4, 8, ..., 60:
  `A E I M Q U Y c g k o s w 0 4 8`. The token stays a `Secret<String>` and is
  a legal gRPC metadata value.
  The old `TOKEN_FIRST + byte % 94` mapping is removed.
- **Diagnostics.** `ConfigError::InvalidLaunchArgs` renders the reason only:
  `invalid SidecarLaunchArgs: <reason>`. The `value` field may stay in the
  variant for internal use but is not rendered. `InvalidLaunchPath` keeps its
  `value` (a path is not a secret) and is unchanged.

The custom-scheme callback helper and its one-shot pipe are removed by
`8-remove-oauth-custom-scheme` (owner decision 2026-12-17; ADR 0009 decision
12 superseded); the former helper-argv accepted limitation is withdrawn and
is not part of this task.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/launcher.rs` | `launch_token_is_base64url_without_padding` | over 256 mints: length 43, every char in the base64url alphabet, no `=`, last char in `{A, E, I, M, Q, U, Y, c, g, k, o, s, w, 0, 4, 8}` |
| unit | `launch_token_encoding_zeroizes_the_entropy_buffer` | the `&mut [u8; 32]` passed to the encoder is all zeros after the call |
| unit `sdk/src/error.rs` | `invalid_launch_args_diagnostic_omits_the_value` | a sentinel `value` is absent from `to_string()`; the reason is present; the `InvalidLaunchPath` rendering still contains its path |

### Files the coder may touch

`sdk/src/launcher.rs`, `sdk/src/error.rs` (and tests in those modules).
`docs/archive/deferred.md` is the architect's.

### Security-review checklist points

Items 1 (the diagnostic must not echo the registry text) and 2 (the entropy
buffer is wiped).

## Part 6 — Launch trust (G6-20)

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
3. Walk every ACE in the DACL. "Write" means the write-specific bits only,
   after mapping the mask through `MapGenericMask` with the file generic
   mapping: the mask intersects `FILE_WRITE_DATA` (0x2) |
   `FILE_APPEND_DATA` (0x4) | `FILE_WRITE_EA` (0x10) |
   `FILE_WRITE_ATTRIBUTES` (0x100) | `DELETE` (0x10000) | `WRITE_DAC`
   (0x40000) | `WRITE_OWNER` (0x80000). Read and execute rights, including
   `READ_CONTROL` (0x20000) and `SYNCHRONIZE` (0x100000) that
   `FILE_GENERIC_WRITE` also carries, are not write rights, so an ACE granting
   a foreign principal only read/execute (for example `Users:(RX)` or
   `Everyone:(FRFX)`) is accepted. Deny ACEs are ignored (they restrict, never
   grant); inherited ACEs count. The walk fails closed: if the ACL cannot be
   fully enumerated (walk all `AceCount` entries; a `GetAce` failure before
   that count is reached), if `AceCount` exceeds a bounded cap, or if the DACL
   contains an access-allowed ACE type whose mask cannot be interpreted, the
   check is `InvalidLaunchPath` with reason `the file's access control could
   not be verified`. An empty DACL (`AceCount` zero) grants nothing and is
   accepted. Every access-allowed ACE type that carries an access mask,
   including object ACE types (`ACCESS_ALLOWED_OBJECT_ACE_TYPE` and the
   callback variants), must be checked, not skipped.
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

The former OAuth named-pipe hardening (deterministic pipe name, pipe DACL) was
withdrawn with the pipe transport by `8-remove-oauth-custom-scheme`; ADR 0009
decision 12 is superseded and removed. It is not part of this task.

### Test contract

| Tier | Test | Assertion |
|---|---|---|
| unit `sdk/src/config.rs` | `launch_path_accepts_an_own_user_write_ace` | temp file with a protected DACL granting full access to `OW` only → accepted |
| unit | `launch_path_accepts_a_foreign_read_execute_ace` | temp file whose protected DACL grants `OW` full access and `WD` (Everyone) read/execute only (`FRFX`, or `RX`) → accepted |
| unit | `launch_path_refuses_another_principals_write_ace` | a DACL adding full access for `WD` (Everyone) → `IM001` with `the file grants write access to another principal` |
| unit | `launch_path_refuses_a_foreign_object_ace` | a protected DACL granting `WD` write through an object ACE (`(OA;;FA;;;WD)`) → `IM001` with `the file grants write access to another principal` |
| unit | `launch_path_refuses_a_null_dacl` | a NULL DACL → `IM001` with `the file's access control could not be verified` |
| unit `sdk/src/platform/security.rs` | `dacl_walk_fails_closed_when_the_acl_cannot_be_enumerated` | an ACL over the bounded ACE cap, or one whose `GetAce` enumeration fails before `AceCount`, returns `the file's access control could not be verified` (not accepted) |
| unit `sdk/src/launcher.rs` | `launch_rechecks_the_path_dacl_at_spawn` | a DACL changed after configuration validation makes the spawn fail with `InvalidLaunchPath`; no process is created |
| unit `sdk/src/config.rs` | `launch_args_accept_loopback_binds` | `--bind 127.0.0.1:{port}`, `--bind=[::1]:{port}`, `-bind localhost:{port}` accepted |
| unit | `launch_args_reject_non_loopback_binds` | `0.0.0.0:{port}`, `[::]:{port}`, `example.com:{port}`, `*:{port}`, `--bind=0.0.0.0:{port}`, and `--bind` with no value rejected with `IM001` |

### Files the coder may touch

`sdk/src/config.rs`, `sdk/src/launcher.rs`, `sdk/src/platform.rs` and
`sdk/src/platform/security.rs` (helper and its unit tests), and tests in those
modules.
ADR 0009 decision 9 (Administrators and SYSTEM admitted to the launch-path
DACL) is amended in this fixture revision.

### Security-review checklist points

Items 2 (key material buffers), 4 (validate lengths before allocating or
reading; bound the DACL walk and fail closed on an unreadable or oversized
ACL), and 5 (registry values and the launch path are untrusted; fail closed
with `IM001`).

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
  than "not offered". `reply_shape` and `error_response` already map `enumerate`
  to that reply on main; keep them.

**C# (`samples/csharp-sample/src/Server/GrpcService.cs`).**
`GovernedOperation` adds `SetPos => "set_pos"`, `MoreResults =>
"more_results"`, `Enumerate => "enumerate"`. `BuildContext` maps `MoreResults`
to its `ConnectionId`/`StatementId` and `Enumerate` to its `ConnectionId` with
`statementId = null` (`SetPos` already maps both ids). `Shape`/`ReplyShape`
gain `Enumerate`; `DeniedResponse` and `CancelledResponse` map `Enumerate` to
an `EnumerateResponse` (`supported = true`, `success = false`, `sql_state`
`"42000"`/`"HY008"`, fixed message, no items), constructed in `GrpcService` or
through a new helper in `samples/csharp-sample/src/View/ResponseFactory.cs`.
With a policy, a request whose `BodyCase` is `None` returns
`Status.InvalidArgument` before the handler. The C# oneof is closed, so `None`
is the only unknown case.

**Java (`samples/java-sample/.../server/GrpcService.java`).**
`governedOperation` adds `SET_POS`, `MORE_RESULTS`, `ENUMERATE`. `buildContext`
maps `MORE_RESULTS` to its connection and statement ids and `ENUMERATE` to its
connection id with `statementId = null` (`SET_POS` already maps both ids).
`shape`/`ReplyShape` gain `ENUMERATE`; `deniedResponse` and `cancelledResponse`
map `ENUMERATE` through the existing `ResponseFactory.enumerate(requestId,
ResponseFactory.enumerateFailure(...))` (`enumerateFailure` sets
`supported = true`, `success = false`, and the SQLSTATE/message; no items). With
a policy, `BODY_NOT_SET` returns `Status.INVALID_ARGUMENT` before the handler. The Java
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
| C# unit `samples/csharp-sample/test/Server/GrpcServerTests.cs` | `PolicyDeniesSetPosWith42000`, `PolicyDeniesMoreResultsWith42000`, `PolicyDeniesEnumerateWith42000` | same shapes; enumerate uses `EnumerateResponse`; audit context carries the ids |
| C# unit | `PolicyRejectsANoneBodyWithInvalidArgument` | `InvalidArgument`, handler not reached |
| Java unit `.../server/GrpcServerTest.java` | `policyDeniesSetPosWith42000`, `policyDeniesMoreResultsWith42000`, `policyDeniesEnumerateWith42000` | same shapes; enumerate uses `EnumerateResponse`; audit context carries the ids |
| Java unit | `policyRejectsABodyNotSetWithInvalidArgument` | `INVALID_ARGUMENT`, handler not reached |
| SDK conformance `test-harness/tests/statement_set_pos.rs` | `authorization_deny_on_set_pos_returns_42000` | `MOCK_SIDECAR_MODE=set-pos` and `MOCK_SIDECAR_AUTHZ_DENY=set_pos`: `SQLSetPos` is `SQL_ERROR`/`42000` with the fixed message; a following `SQLFetch`/execute succeeds |
| SDK conformance `test-harness/tests/grpc_fixture.rs` | `mock_rejects_an_unknown_authz_deny_operation` | an unrecognized `MOCK_SIDECAR_AUTHZ_DENY` name exits with code 2 and stderr naming the unknown governed operation |

`MOCK_SIDECAR_AUTHZ_DENY` is a comma list of governed operation names; the
mock installs an `AuthorizationPolicy` denying exactly those with reason
`test` and passes it to `flex_odbc_server::bind`. An unrecognized name is a
startup usage error (stderr + non-zero), so a typo cannot silently allow.

### Files the coder may touch

`crates/flex-odbc-server/src/authorization.rs`,
`crates/flex-odbc-server/src/service.rs`,
`crates/flex-odbc-server/src/tests.rs`,
`samples/csharp-sample/src/Server/GrpcService.cs`,
`samples/csharp-sample/src/View/ResponseFactory.cs` (only if it gains the
`Enumerate` helper),
`samples/csharp-sample/test/Server/GrpcServerTests.cs`,
`samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java`,
`samples/java-sample/src/test/java/dev/flexconnect/odbc/server/GrpcServerTest.java`,
`test-harness/src/bin/mock_sidecar.rs`,
`test-harness/tests/statement_set_pos.rs`,
`test-harness/tests/grpc_fixture.rs`. ADR 0007 §4a and
`docs/test-specs/phase-7/authorization-policy.md` are already amended (governed
list, `EnumerateResponse` denial family, `body: None` rejection).

### Security-review checklist points

Items 1 (the audit line and the denial message never carry a secret or the
policy reason across the wire) and 5 (an unclassified request is untrusted
input; fail closed with `InvalidArgument` when a policy is configured).

## Expected outcomes

No SQL Server capture exists; every value below is from the reference digest,
an ADR decision, or the frozen contract above. `Match` is exact unless stated.

| Call / case | Return | SQLSTATE | Match |
|---|---|---|---|
| Connect, material bit advertised, `OAuth2AccessToken` sentinel with minimal mock provider endpoint | `SQL_SUCCESS` | — | `auth_config` and `connect` texts contain no sentinel |
| Connect, material bit advertised, `OAuth2ClientSecret`/`OAuth2RefreshToken`/`CertificatePassword` sentinel | `SQL_SUCCESS` or `SQL_ERROR` | `IM001` when the OAuth2 family has no endpoint | the `auth_config` text (and any `connect` text) contains no sentinel |
| Connect, material bit advertised, `PWD`/`ApiKey`/`AccessToken` sentinel | `SQL_SUCCESS` | — | no sentinel on the wire |
| Connect, no material bit, Basic (`UID`/`PWD`)/`ApiKey`/`AccessToken`/OAuth2/integrated/certificate sentinel | `SQL_ERROR` | `IM001` | no `auth_config` and no `connect` frame (the family requires the material bit; Basic included); no credential-bearing frame; the redactor has no conditional branch |
| Connect, no material bit, UID-only or anonymous | `SQL_SUCCESS` | — | no `auth_config`, one `connect`, no `auth` material; the redacted string keeps `UID` (not a secret) |
| Unparseable connection string with secret keys | sidecar's reply (mock `auth-both`: `SQL_SUCCESS`) | — | inferred Anonymous, no `auth` material, no new `IM001` heuristic; `wire_connection_string` still drops all seven keys from the lenient text |
| `SQLBrowseConnect` with any of the seven secret keys | per browse contract | — | all seven are dropped from `in_connection_string`; credentials travel only in `BrowseConnectRequest.auth = 3`; the residual `DEF-2026-12-24-browse-connect-pwd-residual` is closed |
| Cross-mapped token-response name (already satisfied on main) | `SQL_ERROR` | `IM001` | no `connect`, no token request; message names the category |
| OAuth endpoint answers `307` | `SQL_ERROR` | `HY000` | exactly one request; body not re-sent (seam in the default gate; real-listener assertion in `winhttp_does_not_follow_a_307`, GH-runner only) |
| Any auth `Debug` rendering with a sentinel | — | — | `<redacted>`; sentinel absent |
| OAuth response body, parsed secret, Basic header copy, or `ConsentGrant.code` with a sentinel | — | — | zeroizing buffer or `Secret<String>`; `Debug` prints only lengths or `***`/`Secret(***)`; sentinel absent |
| Launch token | — | — | 43 chars, base64url, no `=`, last char in the sixteen-char set above; entropy buffer zeroed |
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
  reviewer does not look for a baseline diff. Part 4a adds only
  `sdk/src/oauth/*` and `sdk/src/platform/winhttp.rs` unit tests; no scenario,
  no `PENDING_REPLAY` entry, and no `REQUIRED_SCENARIOS` change.
- Deferred sub-item `DEF-2026-12-17-end-to-end-30x-no-resend-over-a-real-htt`:
  closed by the test `winhttp_does_not_follow_a_307` in
  `sdk/src/platform/winhttp.rs`. It is `#[ignore]`d in the default hermetic
  gate and runs only in the GH-runner-only real-TLS tier (gate
  `FLEX_ODBC_REAL_TLS=1`, step `TLS 307 tests` in the `Unit tests` job), so it adds no
  `function_baselines.json` scenario, no `PENDING_REPLAY` entry, and no
  golden-list change.
- Assertions: exact SQLSTATE and return code; sentinel absence; exact `Debug`
  renderings; exact token alphabet/length; exact gRPC status for the
  `body: None` case. No server message text is matched.

## Accepted limitations / deferrals

The architect records these rows in `docs/archive/deferred.md` and files them in the
next approved batch.

| # | Item | Status | Owner / note |
|---|---|---|---|
| 1 | Authenticode signature / `SidecarLaunchSha256` pin of the launch executable | deferred | The per-child SPKI pin and token are the current authentication (ADR 0021 §5, decision 9). A binary signature check is a separate change. |
| 2 | Server principal is the fixed listener string; no mTLS peer identity | accepted | ADR 0007 §4a: deployments needing per-caller identity run one listener per principal. |
| 3 | The session-lifetime `AsciiMetadataValue` cannot be zeroized | resolved | 2026-12-24 OOB fix: the header bytes are backed by a `Zeroizing<Vec<u8>>` owner via `Bytes::from_owner`, so they are wiped when the last clone drops; `set_sensitive(true)` stays set. |
| 4 | `browse_connect` keeps `PWD`, `ApiKey`, `AccessToken` in `BrowseConnectRequest.in_connection_string` | resolved by this wire change (`DEF-2026-12-24-browse-connect-pwd-residual`) | `BrowseConnectRequest.auth = 3` and `wire_connection_string` drop all seven keys on browse; the architect removes the open deferred entry and tracking item. |
| 5 | `.claude/rules/wire-protocol.md` still describes the raw connection string on `auth_config`/`connect` | open (operator draft ready) | Operator-owned file (the lane cannot write `.claude/`); the replacement text is in `docs/archive/agent-changes/structured-auth-wire-rule.md` for the operator to apply. |
| 6 | End-to-end 30x no-resend over a real HTTPS listener | resolved (2026-12-24, real-tls-307-no-resend-tier) | Landed `winhttp_does_not_follow_a_307` in `sdk/src/platform/winhttp.rs` (ignored by default, gate `FLEX_ODBC_REAL_TLS=1`): mints a test CA with `rcgen`, installs it in `Cert:\LocalMachine\Root`, serves a real loopback HTTPS listener answering 307, and asserts one request and one body sentinel; the GH-runner-only `TLS 307 tests` step in the `Unit tests` job runs it with an `if: always()` CA-cleanup step. The default gate still proves the status mapping and the option setting at the seam. The oauth-flows real-TLS/proxy cases remain a separate deferred follow-up. |

## Conflicts / pending

- **ADR 0009 decisions 3, 4, 8, 9 vs Part 1.** Resolved by this fixture
  amendment: all seven secret keys are dropped unconditionally by
  `wire_connection_string` at all three send sites (`auth_config`, `connect`,
  and `browse_connect`); structured authentication is mandatory, with the
  UID-only/anonymous carve-out; `auth_config`/`connect`/`browse_connect`
  failing `IM001` before the credential-bearing frame when
  `supports_auth_material` is absent reuses the reference's `IM001` as a
  documented deviation (the reference defines `IM001` as a Driver Manager
  state; ADR 0009 decision 8). The former `browse_connect` residual
  (`DEF-2026-12-24-browse-connect-pwd-residual`) is closed by this wire
  change. This spec and the amended ADR agree; the coder implements both.
- **ADR 0007 §4a vs Part 7.** Resolved on main and by this fixture amendment:
  §4a and the phase-7 authorization spec already list `set_pos`,
  `more_results`, and `enumerate` as governed, carry the `EnumerateResponse`
  denial family, and require the `body: None` `InvalidArgument` rejection.
  C# and Java need the context mapping and `EnumerateResponse` shape named in
  Part 7.
- **Part 2(b) removed by `3fdd0ef6`.** The earlier endpoint/discovery/scope
  origin and scope-subset rules and the sidecar-filled endpoint rule are
  superseded by the sidecar-authoritative model (13 provider keys rejected
  `IM001` by presence; G6-3 accepted by design). Part 2(a) is already
  satisfied on main. No new provider-trust check is part of this task.
- **RFC 6749 / OIDC pages are outside the WebFetch allowlist.** The digest
  above uses the repository's verbatim clauses plus the external section
  numbers. No frozen behavior depends on an unfetched sentence; if the
  architect wants a literal RFC/OIDC quote in the ADR, the operator must widen
  the allowlist or paste the clause.
- **No capture conflict.** There is no SQL Server capture for any part, so no
  capture can contradict the reference and no `PENDING_REPLAY` entry exists.

## Acceptance criteria

- Part 1: none of the seven secret keys reaches the mock on `auth_config`,
  `connect`, or `browse_connect` in any case (structured, unparseable,
  UID-only, anonymous, or capability-gapped); `RequestContext` `Debug` prints
  `Some("<redacted>")`. Basic, OAuth2, API-key, bearer, certificate, and
  integrated calls against a sidecar without `supports_auth_material` are
  `SQL_ERROR`/`IM001` with no credential-bearing frame; UID-only and anonymous
  still connect and browse; browse sends structured auth from
  `BrowseConnectRequest.auth = 3` and drops all seven keys from
  `in_connection_string`.
- Part 2: Part 2(a) is already satisfied on main (no new code); G6-3 is
  accepted by design and no new provider-trust check is added.
- Part 3: a 30x from a token, discovery, or device endpoint is `HY000` with
  exactly one request; no body is re-sent. The default gate proves the status
  mapping and the `WINHTTP_DISABLE_REDIRECTS` setting at the seam; the
  real-listener assertion is `winhttp_does_not_follow_a_307` in the
  GH-runner-only real-TLS tier (gate `FLEX_ODBC_REAL_TLS=1`, ignored in the
  default gate).
- Part 4: no whole-`Request` clone on the send path (already landed in
  `fdbaccda`); the bearer metadata is sensitive; every listed `Debug` prints
  `<redacted>`; the form secret fields, including `device_code`, are zeroized
  after encoding.
- Part 4a: `HttpResponse.body` and `HttpsResponse.body` are
  `Zeroizing<Vec<u8>>` and their `Debug` prints only status, header count, and
  body length; `parse_token_response`, `parse_authorization_response`,
  `parse_poll_response`, and `oauth_error` move secret strings into
  `Secret<String>` without copying and zeroize every remaining `Value` string
  before drop; the Basic `Authorization` header copies in `http.rs` and the
  `String`/UTF-16 header buffers in `winhttp.rs` are zeroizing; `ConsentGrant.code`
  is `Secret<String>` and its `Debug` still prints `"***"`; the new tests pass
  and the existing tests listed in Part 4a stay green; no memory-after-drop test
  and no live network.
- Part 5: the launch token is 43 base64url characters from 32 CSPRNG bytes and
  the entropy buffer is zeroed; `InvalidLaunchArgs` prints the reason only.
- Part 6: a foreign write ACE (including one carried by an object ACE) or a
  NULL or unenumerable DACL refuses the launch at config time and at every
  spawn; a foreign read/execute-only ACE is accepted; a non-loopback bind is
  refused.
- Part 7: `set_pos`, `more_results`, and `enumerate` are governed in Rust, C#,
  and Java; the Rust match is exhaustive; a configured policy rejects
  `body: None` with `InvalidArgument`; a `set_pos` deny is `42000`; an
  `enumerate` deny returns `EnumerateResponse`.
- No `test-data/expected/*`, `tools/sqlserver-baseline/`, or
  `REQUIRED_SCENARIOS` change; gate green; one PR.
