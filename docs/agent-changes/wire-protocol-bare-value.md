# Wire-protocol bare-value auth rule — applyable proposal

- Target: `.claude/rules/wire-protocol.md` (the path-scoped wire-protocol rule)
- Status: proposal only; not applied. The queue brief forbids writes under
  `.claude/`, so a main session applies it.
- Scope: one inserted bullet. No other rule text changes; do not reflow or
  renumber the surrounding bullets.

## Apply step

In `.claude/rules/wire-protocol.md`, find the bullet that begins
"Authentication material crosses the wire only by capability:" and insert the
bullet below immediately after it, before the bullet that begins
"Scrollable cursors are additive:".

## Exact text to insert

```markdown
- Authentication material carries only bare per-connection values: the host
  sends `ApiKey` (with an optional `ApiKeyName`), `AccessToken`, or a literal
  `OAuth2AccessToken`; a literal `OAuth2RefreshToken` stays host-side and never
  crosses the wire. The sidecar owns API-key placement, so `ApiKeyAuth` is
  `{ name = 1, value = 2 }` (`name` may be empty, which means the sidecar's
  configured default), it has no `location` field, and the `ApiKeyLocation`
  enum is removed. A connection string that still sets a removed credential key
  (a file/env key, `BearerToken`, or `ApiKeyLocation`) is `IM001`: a file/env
  key's diagnostic names the replacement, and `ApiKeyLocation`'s states that
  the sidecar owns placement.
```

## Before (verbatim, for context)

The bullet above the insertion point is unchanged:

```markdown
- Authentication material crosses the wire only by capability: the hello
  exchange negotiates `supports_auth_material`, `supports_auth_config`, and
  `supports_auth_refresh` (alongside `supports_cancel` and
  `supports_static_cursor`), the host sends `ConnectRequest.auth = 3` only when
  the sidecar advertised material support, it sends `auth_config = 35` only
  when the sidecar advertised config support, and it sends `refresh_auth = 37`
  only when both peers advertised `supports_auth_refresh`. A sidecar that
  advertises none of them never receives the exchange, the refresh, or the
  material.
```

The bullet below the insertion point ("- Scrollable cursors are additive: ...")
is unchanged.

## Verification

- `proto/auth.proto:16-24` defines `AuthMaterial` with the six `oneof` arms;
  `proto/auth.proto:44-50` defines `ApiKeyAuth { name = 1; value = 2 }` with no
  `location` field and no `ApiKeyLocation` enum anywhere in the `proto/` set.
- `proto/driver.proto:51-55` carries `AuthConfigRequest auth_config = 35` and
  `RefreshAuthRequest refresh_auth = 37`; `proto/driver.proto:88-102` carries
  the `supports_auth_material`, `supports_auth_config`, and
  `supports_auth_refresh` bits on both hello sides.
- `docs/adr/0009-data-source-auth.md` decision 2 (bare values and
  sidecar-owned placement; `ApiKeyLocation` has no replacement), decision 3
  (`AuthMaterial` is per connection, `ApiKeyAuth.name` optional, refresh
  tokens/client secrets/`code_verifier` never cross the wire), and the
  implementation-status entry for `8-auth-bare-value-surface` agree with the
  inserted text.
- `sdk/src/odbc/auth.rs:303-328` lists the ten removed keys, including
  `ApiKeyLocation` with no replacement, and raises the `IM001` diagnostic
  ("the 'ApiKeyLocation' key was removed; the sidecar owns API-key
  header/query placement").
- Already-resolved wording stays correct: the rule's `refresh_auth = 37`,
  `Response.refresh_auth = 15`, `supports_auth_refresh`, and both-peers
  condition match `proto/driver.proto:53-55,79,92,102` and ADR 0009 decision 6;
  no change is proposed there.
- `-TlsCa` needs no change here: the rule contains no `-TlsCa` or
  `TransportTlsCa` wording, and `docs/sidecar-guide.md` already states the
  system-store truth (D34, resolved 2026-12-11).
