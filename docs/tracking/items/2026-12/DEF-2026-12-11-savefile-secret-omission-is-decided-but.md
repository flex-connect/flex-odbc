---
id: DEF-2026-12-11-savefile-secret-omission-is-decided-but
kind: def
state: resolved
status_text: resolved (2026-12-12 closeout)
title: SAVEFILE secret omission is decided but not implemented
date: 2026-12-11
track: tooling
order: 133
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while writing ADR 0014
- Observed: the host has no `SAVEFILE` special case. `OutConnectionString`
  echoes an application `PWD` (ADR 0005 §7) and redacts only
  `OAuth2AccessToken`, `OAuth2RefreshToken`, and `OAuth2ClientSecret`;
  `PWD`, `ApiKey`, and the bearer `AccessToken` are echoed, so a Driver
  Manager that writes `OutConnectionString` on `SAVEFILE` would persist the
  password in a plaintext `.dsn`.
- Expected: ADR 0014 decision 5 — when the incoming connection string carries
  `SAVEFILE`, omit `PWD`, `OAuth2ClientSecret`, `OAuth2AccessToken`,
  `OAuth2RefreshToken`, `ApiKey`, `AccessToken`, and any connection keyword
  the setup schema marks `secret` from `OutConnectionString`; leave non-secret
  keywords so the file remains a usable file data source. The non-`SAVEFILE`
  echo stays as it is.
- Needed: implement the omission in the `SQLDriverConnect` echo path, add an
  SDK conformance case (and update the phase-8 auth-wire spec), and keep the
  default gate DM-free.
- Resolved (2026-12-12): when the completed string carries `SAVEFILE`, the
  echo omits the six reserved keys and every setup-schema secret keyword,
  reading only the driver key's `SetupSchema` value with no DSN resolution and
  no sidecar; a missing or unreadable schema still omits the reserved keys, and
  the non-`SAVEFILE` echo is unchanged (`CertificatePassword` keeps its `***`
  redaction). Covered by the phase-8 `auth-wire` unit and SDK conformance
  tests; see `docs/test-specs/phase-8/auth-wire.md` §5.
