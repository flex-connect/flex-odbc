# Wire-protocol structured-auth rule — applyable proposal

- Target: `.claude/rules/wire-capabilities.md` (the path-scoped wire-capabilities rule)
- Status: proposed 2026-12-24 by the `structured-auth-mandatory` task, amended
  2026-12-30 for `BrowseConnectRequest.auth = 3`; the lane cannot write
  `.claude/`, so the operator applies it.
- Scope: two replaced bullets ("Authentication material crosses the wire only
  by capability:" and "The connection string on the wire is redacted (ADR 0009
  decision 9):") plus the browse sentence appended to the bullet ("Browse
  connection sequences are negotiated by capability, not a protocol version
  bump:"). No other rule text changes; do not reflow or renumber the
  surrounding bullets. The amendment adds `BrowseConnectRequest.auth = 3`
  (additive, no `PROTOCOL_VERSION` bump) and no new request name, capability
  bit, or RPC.

## Apply step

In `.claude/rules/wire-capabilities.md`, replace the bullet that begins
"Authentication material crosses the wire only by capability:" with the first
replacement below, replace the bullet that begins "The connection string on
the wire is redacted (ADR 0009 decision 9):" with the second replacement, and
append the browse sentence to the bullet that begins "Browse
connection sequences are negotiated by capability, not a protocol version
bump:". The next bullet ("Authentication material carries only bare
per-connection values:") is unchanged.

## Replacement text — capability bullet

```markdown
- Authentication material crosses the wire only by capability: the hello
  exchange negotiates `supports_auth_material`, `supports_auth_config`,
  `supports_auth_refresh`, `supports_integrated_auth` (field 9 in both
  directions), and `supports_certificate_auth` (field 14 in both directions),
  alongside `supports_cancel` and `supports_static_cursor`. The host sends
  `ConnectRequest.auth = 3` and `BrowseConnectRequest.auth = 3` only when the
  sidecar advertised material support,
  it sends `auth_config = 35` only when the sidecar advertised config support,
  and it sends `refresh_auth = 37` only when both peers advertised
  `supports_auth_refresh`. Structured authentication is mandatory (owner
  decision 2026-12-24): there is no legacy connection-string credential
  fallback, so a sidecar that does not advertise `supports_auth_material` is
  `IM001` before `auth_config` or `connect` for Basic (`UID`/`PWD`), bearer,
  API key, OAuth2, integrated, and certificate; a `UID`-only or anonymous
  connect carries no secret and may still send the redacted connection string.
  `AuthMaterial.integrated = 7` carries only
  `IntegratedAuth { bool allow_ui = 1 }`; it is the highest-precedence inferred
  family (`Trusted_Connection` or `Integrated Security` truthy) and the host
  sends it only when the sidecar advertises both `supports_auth_material` and
  `supports_integrated_auth`. The sidecar owns the SSPI exchange: no token,
  user name, or credential crosses the wire, and `allow_ui` is the host's
  consent policy (`false` for `SQLConnect` and `SQL_DRIVER_NOPROMPT`, `true`
  for the prompting modes). A cancelled sidecar prompt is `OperationStatus =
  NO_DATA` (host `SQL_NO_DATA`). `AUTH_METHOD_INTEGRATED = 7` may appear in
  `auth_config`. `AuthMaterial.certificate = 8` carries only a
  `StoreCertificate` thumbprint or a `FileCertificate` sidecar-local path with
  an optional `CertificatePassword`; the host sends it only when the sidecar
  advertises both `supports_auth_material` and `supports_certificate_auth`.
  `AUTH_METHOD_CERTIFICATE = 8` may appear in `auth_config`. The private key
  never crosses the wire. A sidecar that advertises none of the bits never
  receives the exchange, the refresh, or the material.
```

## Replacement text — redaction bullet

```markdown
- The connection string on the wire is redacted (ADR 0009 decision 9):
  `wire_connection_string` drops every `OAuth2ClientSecret`,
  `OAuth2RefreshToken`, `OAuth2AccessToken`, `CertificatePassword`, `PWD`,
  `ApiKey`, and `AccessToken` segment always (owner decision 2026-12-24:
  structured authentication is mandatory, so a secret never crosses the wire
  in the connection string); a dropped pair removes its key, `=`, value, and
  its own trailing `;`, while every other pair and bare segment keeps its
  original text, order, and separator. An unparseable connection string is
  inferred Anonymous and sends no auth material; its lenient wire string is
  still redacted, so the secret keys are dropped and the sidecar sees no
  credential. `auth_config`, `connect`, and `browse_connect` all use
  `wire_connection_string`; browse credentials cross only in
  `BrowseConnectRequest.auth = 3`. The `OutConnectionString`
  echo is independent of the wire redaction: it replaces every supplied
  `OAuth2AccessToken`, `OAuth2RefreshToken`, `OAuth2ClientSecret`, and
  `CertificatePassword` value with `***` (key names and separators unchanged),
  and when the completed string contains `SAVEFILE` it instead omits each
  secret-valued keyword (`PWD`, `OAuth2ClientSecret`, `OAuth2AccessToken`,
  `OAuth2RefreshToken`, `ApiKey`, `AccessToken`, and every keyword the
  resolved driver's setup schema marks secret). The connection string is never
  logged.
```

## Browse bullet addition

Append to the bullet that begins "Browse connection sequences are negotiated
by capability, not a protocol version bump:":

```markdown
  `BrowseConnectRequest` gains `AuthMaterial auth = 3` (authoritative when
  present, additive without a protocol version bump), and `in_connection_string`
  is redacted with `wire_connection_string`, dropping all seven secret keys;
  browse applies the same family inference and capability gates as `connect`.
```

## Before (verbatim, for context)

```markdown
- Authentication material crosses the wire only by capability: the hello
  exchange negotiates `supports_auth_material`, `supports_auth_config`,
  `supports_auth_refresh`, `supports_integrated_auth` (field 9 in both
  directions), and `supports_certificate_auth` (field 14 in both directions),
  alongside `supports_cancel` and `supports_static_cursor`. The host sends
  `ConnectRequest.auth = 3` only when the sidecar advertised material support,
  it sends `auth_config = 35` only when the sidecar advertised config support,
  and it sends `refresh_auth = 37` only when both peers advertised
  `supports_auth_refresh`. `AuthMaterial.integrated = 7` carries only
  `IntegratedAuth { bool allow_ui = 1 }`; it is the highest-precedence inferred
  family (`Trusted_Connection` or `Integrated Security` truthy) and the host
  sends it only when the sidecar advertises both `supports_auth_material` and
  `supports_integrated_auth`. The sidecar owns the SSPI exchange: no token,
  user name, or credential crosses the wire, and `allow_ui` is the host's
  consent policy (`false` for `SQLConnect` and `SQL_DRIVER_NOPROMPT`, `true`
  for the prompting modes). A cancelled sidecar prompt is `OperationStatus =
  NO_DATA` (host `SQL_NO_DATA`). `AUTH_METHOD_INTEGRATED = 7` may appear in
  `auth_config`. `AuthMaterial.certificate = 8` carries only a
  `StoreCertificate` thumbprint or a `FileCertificate` sidecar-local path with
  an optional `CertificatePassword`; the host sends it only when the sidecar
  advertises both `supports_auth_material` and `supports_certificate_auth`.
  `AUTH_METHOD_CERTIFICATE = 8` may appear in `auth_config`. The private key
  never crosses the wire. A sidecar that advertises none of the bits never
  receives the exchange, the refresh, or the material.
- The connection string on the wire is redacted (ADR 0009 decision 9):
  `wire_connection_string` drops every `OAuth2ClientSecret`,
  `OAuth2RefreshToken`, `OAuth2AccessToken`, and `CertificatePassword` segment
  always, and `PWD`, `ApiKey`, and `AccessToken` when `ConnectRequest.auth` is
  present (the credential then crosses only as structured material); a dropped
  pair removes its key, `=`, value, and its own trailing `;`, while every other
  pair and bare segment keeps its original text, order, and separator. The
  `OutConnectionString` echo is independent of the wire redaction: it replaces
  every supplied `OAuth2AccessToken`, `OAuth2RefreshToken`,
  `OAuth2ClientSecret`, and `CertificatePassword` value with `***` (key names
  and separators unchanged), and when the completed string contains `SAVEFILE`
  it instead omits each secret-valued keyword (`PWD`, `OAuth2ClientSecret`,
  `OAuth2AccessToken`, `OAuth2RefreshToken`, `ApiKey`, `AccessToken`, and every
  keyword the resolved driver's setup schema marks secret). The connection
  string is never logged.
```
