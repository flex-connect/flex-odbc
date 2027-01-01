# Wire-protocol integrated-auth rule — applyable proposal

- Target: `.claude/rules/wire-protocol.md` (the path-scoped wire-protocol rule)
- Status: applied 2026-12-20 by the main session (`docs/rules-sweep`); the
  `supports_integrated_auth` field is 9 (the proposal's field 8 was stale).
- Scope: one replaced bullet ("Authentication material crosses the wire only by
  capability:"). No other rule text changes; do not reflow or renumber the
  surrounding bullets. The integrated family adds no new envelope entry and no
  request/reply, so nothing else in the rule changes.

## Apply step

In `.claude/rules/wire-protocol.md`, replace the bullet that begins
"Authentication material crosses the wire only by capability:" with the
replacement text below. The next bullet ("Scrollable cursors are additive:")
is unchanged.

## Replacement text

```markdown
- Authentication material crosses the wire only by capability: the hello
  exchange negotiates `supports_auth_material`, `supports_auth_config`,
  `supports_auth_refresh`, and `supports_integrated_auth` (field 8 in both
  directions, alongside `supports_cancel` and `supports_static_cursor`), the
  host sends `ConnectRequest.auth = 3` only when the sidecar advertised
  material support, it sends `auth_config = 35` only when the sidecar
  advertised config support, and it sends `refresh_auth = 37` only when both
  peers advertised `supports_auth_refresh`. `AuthMaterial.integrated = 7`
  carries only `IntegratedAuth { bool allow_ui = 1 }`; it is the
  highest-precedence inferred family (`Trusted_Connection` or `Integrated
  Security` truthy) and the host sends it only when the sidecar advertises
  both `supports_auth_material` and `supports_integrated_auth`. The sidecar
  owns the SSPI exchange: no token, user name, or credential crosses the
  wire, and `allow_ui` is the host's consent policy (`false` for `SQLConnect`
  and `SQL_DRIVER_NOPROMPT`, `true` for the prompting modes). A cancelled
  sidecar prompt is `OperationStatus = NO_DATA` (host `SQL_NO_DATA`).
  `AUTH_METHOD_INTEGRATED = 7` may appear in `auth_config`. ADR 0011 reserves
  `AuthMaterial.certificate = 8` and `supports_certificate_auth = 10`, but
  neither is implemented: a recognized `Certificate*` key is `IM001`. A
  sidecar that advertises none of the bits never receives the exchange, the
  refresh, or the material.
```

## Before (verbatim, for context)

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
