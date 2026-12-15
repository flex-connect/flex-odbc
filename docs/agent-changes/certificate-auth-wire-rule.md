# Wire-protocol certificate-auth rule — applyable proposal

- Target: `.claude/rules/wire-protocol.md` (the path-scoped wire-protocol rule)
- Status: proposal only; not applied. The queue brief forbids writes under
  `.claude/`, so a main session applies it.
- Scope: one replaced bullet ("Authentication material crosses the wire only by
  capability:"). No other rule text changes; do not reflow or renumber the
  surrounding bullets. The certificate family adds no new envelope entry and no
  request/reply, so nothing else in the rule changes. The unapplied
  `integrated-auth-wire-rule.md` proposal targets the same bullet; if both are
  applied, merge the two additions into one replacement and do not apply them
  blindly in sequence.

## Apply step

In `.claude/rules/wire-protocol.md`, replace the bullet that begins
"Authentication material crosses the wire only by capability:" with the
replacement text below. The next bullet ("Authentication material carries only
bare per-connection values:") is unchanged.

## Replacement text

```markdown
- Authentication material crosses the wire only by capability: the hello
  exchange negotiates `supports_auth_material`, `supports_auth_config`,
  `supports_auth_refresh`, and `supports_certificate_auth` (field 14 in both
  directions, alongside `supports_cancel` and `supports_static_cursor`), the
  host sends `ConnectRequest.auth = 3` only when the sidecar advertised
  material support, it sends `auth_config = 35` only when the sidecar
  advertised config support, and it sends `refresh_auth = 37` only when both
  peers advertised `supports_auth_refresh`. `AuthMaterial.certificate = 8`
  carries only a `StoreCertificate` thumbprint or a `FileCertificate`
  sidecar-local path with an optional `CertificatePassword`; the host sends it
  only when the sidecar advertises both `supports_auth_material` and
  `supports_certificate_auth`. `AUTH_METHOD_CERTIFICATE = 8` may appear in
  `auth_config`. The private key never crosses the wire. A sidecar that
  advertises none of them never receives the exchange, the refresh, or the
  material.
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
