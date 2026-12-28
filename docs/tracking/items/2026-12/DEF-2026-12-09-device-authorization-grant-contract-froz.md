---
id: DEF-2026-12-09-device-authorization-grant-contract-froz
kind: def
state: resolved
status_text: resolved (2026-12-10, task `8-oauth-device-code`)
title: Device authorization grant contract frozen; implementation landed
date: 2026-12-09
track: security
order: 187
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, task `8-oauth-device-code-contract`
- Observed: RFC 8628 is frozen in ADR 0009 decisions 5-10 and
  `docs/test-specs/phase-8/oauth-device-code.md` (key surface, discovery,
  device authorization, polling with `slow_down` and expiry, token cache,
  Win32 presenter, NOPROMPT, and SQLSTATEs). `sdk/src/oauth` has no device
  flow yet.
- Expected: the contract is normative; the lane-1 follow-up
  `8-oauth-device-code` implements it without editing docs.
- Needed: close this entry when that task lands; no further design work.
- Resolved (2026-12-10, task `8-oauth-device-code`): the `device_code` preset
  and flow, `OAuth2DeviceAuthorizationEndpoint`, the Win32 presenter, polling
  with `slow_down`/expiry bounds, the `28000`/`HY000`/`HY008` mapping, and the
  cache integration landed. The frozen stderr assertion still needs the
  test-harness accessor recorded in the 2026-12-10 entry below.
