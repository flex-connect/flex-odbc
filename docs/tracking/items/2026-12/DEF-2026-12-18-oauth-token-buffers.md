---
id: DEF-2026-12-18-oauth-token-buffers
kind: def
state: resolved
status_text: resolved (2026-12-19, 10-oauth-token-buffer-zeroize)
title: OAuth token/device response buffers and Basic client-secret copies are not zeroized
date: 2026-12-18
track: security
order: 55
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: reviewer, while reviewing phase-10 secrets/auth hardening (Part 4).
- Observed: `sdk/src/oauth/token.rs:190` (also `device.rs:409`, `http.rs:30`)
  hold token/device response bodies in plain `Vec<u8>` and parsed
  `serde_json::Value` strings; `sdk/src/oauth/http.rs:1058` (also
  `sdk/src/platform/winhttp.rs:172-179`) clone the Basic client-secret
  `Authorization` header into plain `String`/UTF-16 buffers; and
  `sdk/src/oauth/mod.rs:31` `ConsentGrant.code` is a plain `String` that lives
  across the exchange until the closure returns.
- Expected: security-review checklist point 2 (key material buffers) and
  spec Part 4 item 6 ("no copy outlives the exchange").
- Needed: wrap response bodies in `Zeroizing`, parse without retaining secret
  `Value` strings, make `ConsentGrant.code` a `Secret<String>`, and zeroize
  header strings; scope as a follow-up task.
- Resolved: task `10-oauth-token-buffer-zeroize` (Part 4a of
  `docs/test-specs/phase-10/secrets-auth.md`): `HttpResponse.body` and
  `HttpsResponse.body` are `Zeroizing<Vec<u8>>`; the token/device parsers move
  secret strings into `Secret<String>` and zeroize every remaining `Value`
  string; the Basic `Authorization` header copies and the WinHTTP header
  buffers are zeroizing; `ConsentGrant.code` is `Secret<String>`.
