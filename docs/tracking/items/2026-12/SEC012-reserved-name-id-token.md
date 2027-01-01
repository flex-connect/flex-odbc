---
id: SEC012-reserved-name-id-token
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-s12-id-token-reserved, PR #1022)
title: Reserved-name check omits `id_token`, so a sidecar can map `access_token` to `id_token`
date: 2026-12-27
track: security
priority: low
effort: M
rationale: Reserved-name check omits `id_token`, so a sidecar can map `access_token` to `id_token`
evidence: `sdk/src/oauth/config.rs`
action: add `id_token` to the reserved names in `TokenResponseFields::validate` (and its unit matrix).
source: docs/security/agreed-findings.md
plan: PT-26
updated: 2026-12-28
---

- Evidence: `sdk/src/oauth/config.rs:122-161` (`TokenResponseFields::validate`;
  `DEFAULT_NAMES` at `:134-140` lists `access_token`, `token_type`,
  `expires_in`, `refresh_token`, `scope`, but not `id_token`);
  `sdk/src/oauth/token.rs:276-280` (`parse_token_response` reads the
  `fields.access_token` key from the JSON); `sdk/src/oauth/token.rs:178`
  (comment names `id_token` as an unknown field).
- Problem: a sidecar can set `access_token = "id_token"`; the check accepts it
  because `id_token` is not a reserved default name, and the host then reads
  the ID token from the token response and sends it to the sidecar as the
  access token. This is a gap in the SEC050 reserved cross-name fix.
- Smallest proposed fix: add `id_token` to the reserved names in
  `TokenResponseFields::validate` (and its unit matrix).
- Scope: one PR in `sdk/src/oauth/config.rs` plus a unit test. Status: **open**.
- Policy: judgment call (resilience lens; token-response field mapping).
- From the Grok review reconciliation (Grok 2026-12-24 m4); re-verified at HEAD
  `ea76897d`.
- Resolved (2026-12-28, task refactor-s12-id-token-reserved, PR #1022): reserved `id_token` in the token-response field map.
