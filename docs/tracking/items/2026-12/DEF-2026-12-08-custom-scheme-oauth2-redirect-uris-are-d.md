---
id: DEF-2026-12-08-custom-scheme-oauth2-redirect-uris-are-d
kind: def
state: resolved
status_text: resolved (2026-12-10, task `8-oauth-custom-scheme`)
title: Custom-scheme OAuth2 redirect URIs are deferred
date: 2026-12-08
track: security
order: 206
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, while completing the Phase 8 docs pass
- Observed: the interactive authorization-code flow accepted only `http`
  loopback redirect URIs (`127.0.0.1`, `[::1]`, or `localhost`, no query or
  fragment, path defaulting to `/callback`). A custom application scheme and
  its app-registered protocol handler were not implemented.
- Expected: ADR 0009 decision 12 and
  `docs/test-specs/phase-8/oauth-flows.md` freeze the private-use URI scheme
  grammar (`scheme:/path`; the `scheme://` authority form is `IM001`), the
  per-user `HKCU\Software\Classes` registration at DSN setup with no elevation,
  the one-shot named-pipe callback, the fail-closed behavior when another
  application owns or steals the scheme, and the `IM001`/`HY000`/`HY008`/`28000`
  mapping. The loopback default is unchanged.
- Needed: the lane-1 task `8-oauth-custom-scheme` implements it; no further
  design work.
- Resolved (2026-12-10, task `8-oauth-custom-scheme`): the `scheme:/path`
  grammar, the per-user `HKCU\Software\Classes` registration at DSN setup, the
  one-shot named-pipe callback through the `flex-odbc-oauth-callback` helper,
  the fail-closed behavior, and the `IM001`/`HY000`/`HY008`/`28000` mapping
  landed. The conformance job builds the callback helper before the harness
  tier runs.
- Superseded (2026-12-17, task `8-remove-oauth-custom-scheme`): the owner
  decision makes desktop loopback the only supported OAuth2 redirect.
  Custom-scheme redirects, the per-user registration, the callback helper, and
  the named pipe are removed; a custom-scheme `OAuth2RedirectUri` is `IM001`
  for the authorization-code flow. ADR 0009 decision 12 is superseded and
  removed.
