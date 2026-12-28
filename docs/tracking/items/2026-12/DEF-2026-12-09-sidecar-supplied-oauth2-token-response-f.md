---
id: DEF-2026-12-09-sidecar-supplied-oauth2-token-response-f
kind: def
state: resolved
status_text: resolved
title: Sidecar-supplied OAuth2 token-response field names — contract frozen; implemented
date: 2026-12-09
track: security
order: 186
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, task `8-oauth-token-response-fields-contract`
- Observed: the host parses token responses with the fixed RFC 6749 names
  (`access_token`, `token_type`, `expires_in`, `refresh_token`, `scope`) and a
  relative-seconds `expires_in`. A host-driven IdP that renames a field or
  returns an absolute expiry cannot connect without a connector.
- Expected: ADR 0009 decisions 4 and 6 and
  `docs/test-specs/phase-8/auth-wire.md` and `oauth-flows.md` freeze the
  optional `OAuth2Provider.token_response_fields` map (field 9,
  `OAuth2TokenResponseFields`) with `access_token`, `token_type`,
  `expires_in`, `refresh_token`, and `scope` names, each defaulting to the
  RFC 6749 name, plus `expiry_mode` (`relative_seconds` default,
  `absolute_unix_seconds`). The map applies to every token response (code
  exchange, client credentials, refresh, and device-code poll); explicit
  connection-string values win; the sidecar fills only absent values and never
  supplies an access token, refresh token, client secret, or scope value; a
  non-empty name is 1 to 128 UTF-8 bytes with no control character; a missing
  `expires_in` keeps `expires_at = 0`; a missing `refresh_token` keeps the
  fresh/interactive fallback. No wire version bump; `PROTOCOL_VERSION` stays 1;
  the fields are gated by `supports_auth_config`.
- Resolved (2026-12-11, task `8-oauth-token-response-fields`): the proto message
  (`proto/auth.proto` field 9, `expiry_mode = 6`), the host merge and validation
  (`sdk/src/oauth/config.rs`), and the SDK conformance cases
  (`test-harness/tests/oauth_flows.rs:2849,2946`) landed. No further design
  work.
