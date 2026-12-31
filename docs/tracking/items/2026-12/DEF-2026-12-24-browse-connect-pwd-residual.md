---
id: DEF-2026-12-24-browse-connect-pwd-residual
kind: def
state: resolved
status_text: resolved (2026-12-30, task DEF-2026-12-24-browse-connect-pwd-residual, PR #1166)
title: `browse_connect` still sends `PWD`, `ApiKey`, and `AccessToken` in `in_connection_string`
date: 2026-12-24
track: odbc
order: 11
priority: low
effort: S
rationale: accepted residual: `BrowseConnectRequest` has no auth material field, so `browse_wire_connection_string` keeps `PWD`, `ApiKey`, and `AccessToken` in `in_connection_string`; the `auth_config`/`connect` path drops all seven keys
evidence: `docs/deferred/archive/2026-12.md:148-153`, `docs/deferred/open.md:31-34`, `sdk/src/odbc/auth/echo.rs:39-63`, `proto/connection.proto:75-78`, ADR 0009 decision 9
action: a wire change adding structured auth to browse; drop the three keys and close the DEF
summary: `BrowseConnectRequest` has no auth material field, so `browse_wire_connection_string` keeps `PWD`, `ApiKey`, and `AccessToken` in `in_connection_string` (ADR 0009 decision 9); a wire change adding structured auth to browse is required to drop them.
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLBrowseConnect, SQLBrowseConnectW
- Found by: architect, while making structured authentication mandatory (`structured-auth-mandatory`).
- Observed: `BrowseConnectRequest { connection_id, in_connection_string }` has no auth material field, so `browse_connect` cannot send structured auth; `browse_wire_connection_string` drops only the four always-secret keys (`OAuth2ClientSecret`, `OAuth2RefreshToken`, `OAuth2AccessToken`, `CertificatePassword`) and keeps `PWD`, `ApiKey`, and `AccessToken` in `in_connection_string` (ADR 0009 decision 9).
- Expected: no secret crosses the wire in the connection string (ADR 0009 decision 9; owner decision 2026-12-24 that structured authentication is mandatory).
- Needed: a wire change adding structured auth material to `BrowseConnectRequest` (or a browse-specific redaction that drops the three keys once the sidecar can receive the credential another way); until then the residual is accepted because browse is an interactive setup path and the sidecar is ours. Removal criterion: drop the three keys from `browse_wire_connection_string` and delete this entry when the browse wire change lands.
- PR: #1166
- Resolved (2026-12-30, task DEF-2026-12-24-browse-connect-pwd-residual): `BrowseConnectRequest` gains `AuthMaterial auth = 3` (additive, no `PROTOCOL_VERSION` bump) and `browse_connect` sends `wire_connection_string(input)`, dropping all seven secret keys; browse applies the same family inference and capability gates as connect (`allow_ui = true` for integrated, OAuth2 from a literal `OAuth2AccessToken` only, no `auth_config` exchange). The mock validates and records browse auth material and restores `PWD` from Basic material in the completed string. `browse_wire_connection_string` is removed.
