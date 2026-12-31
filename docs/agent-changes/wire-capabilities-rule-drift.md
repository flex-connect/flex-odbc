# wire-capabilities rule drift — applyable proposal

- Target: `.claude/rules/wire-capabilities.md:55,73-87,129,135-138`
- Status: open (operator-applied).
- Finding: V8 in `docs/wire/agreed-findings.md`.
- Why: the rule says `auth_config = 35` is gated on config support alone, but
  the host requires `supports_auth_material && supports_auth_config`
  (`sends_auth_config`); the rule says `wire_connection_string` drops `PWD`,
  `ApiKey`, and `AccessToken` only when `ConnectRequest.auth` is present, but
  the code drops all seven secret keys unconditionally; the browse bullet still
  shows `BrowseConnectRequest { connection_id, in_connection_string }` and
  omits the redaction and structured auth material.
- Browse residual: the finding's four-key browse residual was resolved on
  2026-12-30 by `DEF-2026-12-24-browse-connect-pwd-residual`.
  `browse_wire_connection_string` is removed; `browse_connect` uses
  `wire_connection_string` (all seven keys dropped) and sends
  `BrowseConnectRequest.auth = 3`. The rule text below states that behavior
  instead of a residual.
- Overlap: `docs/agent-changes/structured-auth-wire-rule.md` (open) replaces
  the same auth and redaction bullets. Its redaction replacement already
  matches the corrected text below; its auth replacement still says "config
  support" alone. Apply the line-55 gate correction and the browse corrections
  whether or not that draft is applied first; if it is applied first, skip the
  redaction bullet replacement below (already covered).

## `.claude/rules/wire-capabilities.md:55` — before (verbatim)

```markdown
  it sends `auth_config = 35` only when the sidecar advertised config support,
```

## `.claude/rules/wire-capabilities.md:55` — after

```markdown
  it sends `auth_config = 35` only when the sidecar advertised both
  `supports_auth_material` and `supports_auth_config`,
```

## `.claude/rules/wire-capabilities.md:73-87` — before (verbatim)

```markdown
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

## `.claude/rules/wire-capabilities.md:73-87` — after

```markdown
- The connection string on the wire is redacted (ADR 0009 decision 9):
  `wire_connection_string` drops every `OAuth2ClientSecret`,
  `OAuth2RefreshToken`, `OAuth2AccessToken`, `CertificatePassword`, `PWD`,
  `ApiKey`, and `AccessToken` segment always (structured authentication is
  mandatory, so no secret key crosses the wire in the connection string); a
  dropped pair removes its key, `=`, value, and its own trailing `;`, while
  every other pair and bare segment keeps its original text, order, and
  separator. `auth_config`, `connect`, and `browse_connect` all use
  `wire_connection_string`; browse credentials cross only in
  `BrowseConnectRequest.auth = 3`. The `OutConnectionString` echo is
  independent of the wire redaction: it replaces every supplied
  `OAuth2AccessToken`, `OAuth2RefreshToken`, `OAuth2ClientSecret`, and
  `CertificatePassword` value with `***` (key names and separators unchanged),
  and when the completed string contains `SAVEFILE` it instead omits each
  secret-valued keyword (`PWD`, `OAuth2ClientSecret`, `OAuth2AccessToken`,
  `OAuth2RefreshToken`, `ApiKey`, `AccessToken`, and every keyword the resolved
  driver's setup schema marks secret). The connection string is never logged.
```

## `.claude/rules/wire-capabilities.md:129` — before (verbatim)

```markdown
  47` carries `BrowseConnectRequest { connection_id, in_connection_string }`;
```

## `.claude/rules/wire-capabilities.md:129` — after

```markdown
  47` carries `BrowseConnectRequest { connection_id, in_connection_string,
  auth }` (`auth = 3`, authoritative when present);
```

## `.claude/rules/wire-capabilities.md:135-138` — before (verbatim)

```markdown
  The first valid call binds a sidecar connection with `alloc_connect` (plus
  the recorded pre-connect attribute replay) and sends the merged DSN/explicit
  browse string; continuation calls reuse the same `connection_id` and send no
  additional `alloc_connect`. A `success = false` reply maps through its
```

## `.claude/rules/wire-capabilities.md:135-138` — after

```markdown
  The first valid call binds a sidecar connection with `alloc_connect` (plus
  the recorded pre-connect attribute replay); every browse request sends its
  browse string (the first call the merged DSN/explicit string) redacted with
  `wire_connection_string` (all seven secret keys dropped) and, when the
  sidecar advertised material support, the structured `auth` material under
  the same family inference and capability gates as `connect` (no `auth_config`
  exchange). Continuation calls reuse the same `connection_id` and send no
  additional `alloc_connect`. A `success = false` reply maps through its
```

## Verification

- `sdk/src/sidecar.rs:51-55`: `sends_auth_config` is
  `supports_auth_material && supports_auth_config`; `sends_connect_auth` is
  `supports_auth_material` alone.
- `sdk/src/odbc/connect.rs:1666`: the `auth_config` exchange runs only when
  `sends_auth_config()`; `:1779` gates OAuth2 acquisition on both bits.
- `sdk/src/odbc/auth/echo.rs:39-50`: `wire_connection_string` drops the seven
  keys unconditionally (`DROPPED` array: `OAuth2ClientSecret`,
  `OAuth2RefreshToken`, `OAuth2AccessToken`, `CertificatePassword`, `PWD`,
  `ApiKey`, `AccessToken`).
- `sdk/src/odbc/connect.rs:1676,1813`: `auth_config` and `connect` use
  `wire_connection_string`.
- `sdk/src/odbc/connect.rs:306`: `build_browse_auth` uses
  `wire_connection_string`; `:302-341` applies the same family inference and
  capability gates as `connect`; `:373-389` sends `BrowseConnectRequest.auth`.
- `proto/connection.proto:81-86`: `BrowseConnectRequest { connection_id = 1,
  in_connection_string = 2, AuthMaterial auth = 3 }`.
- `proto/driver.proto:53`: `AuthConfigRequest auth_config = 35`.
- `docs/tracking/items/2026-12/DEF-2026-12-24-browse-connect-pwd-residual.md`:
  resolved 2026-12-30; `browse_wire_connection_string` removed, browse drops
  all seven keys.
- `docs/agent-changes/structured-auth-wire-rule.md`: open draft replacing the
  same auth and redaction bullets; its redaction replacement already matches
  the corrected text, its auth replacement still has the config-only gate.
