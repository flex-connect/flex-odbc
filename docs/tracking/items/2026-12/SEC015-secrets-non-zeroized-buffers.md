---
id: SEC015-secrets-non-zeroized-buffers
kind: grooming
state: resolved
status_text: resolved (2026-12-28, task refactor-g6-5-oauth-token-clone, PR #1028)
title: secrets in non-zeroized buffers
date: 2026-12-27
track: security
priority: low
effort: M
rationale: secrets in non-zeroized buffers
evidence: `grpc.rs:377` clones the whole `Request`; the bearer `AsciiMetadataValue` lives for the session with no `set_sensitive` (`:330-339`); `read_material`/`read_token_file` return plain buffers (`transport.rs:614-618,701-716`); the WinHTTP body holds the token JSON (`winhttp.rs:400-426`); prost auth messages derive `Debug` with no `skip_debug` (`crates/flex-odbc-proto/build.rs:43-46`). The unlisted fifth site is the OAuth form (`token.rs:79,139`; `oauth/http.rs:134-140`).
action: `10-secrets-auth` Part 4: send by value (already landed in `fdbaccda`), `set_sensitive`, `Zeroizing` buffers, `skip_debug` plus redacting `Debug`, zeroize form fields.
source: docs/security/agreed-findings.md
plan: PT-25
updated: 2026-12-28
---

- **Evidence.** `grpc.rs:377` clones the whole `Request`; the bearer
  `AsciiMetadataValue` lives for the session with no `set_sensitive`
  (`:330-339`); `read_material`/`read_token_file` return plain buffers
  (`transport.rs:614-618,701-716`); the WinHTTP body holds the token JSON
  (`winhttp.rs:400-426`); prost auth messages derive `Debug` with no
  `skip_debug` (`crates/flex-odbc-proto/build.rs:43-46`). The unlisted fifth
  site is the OAuth form (`token.rs:79,139`; `oauth/http.rs:134-140`).
- **Correction.** Two of the review's four items are already fixed: the bearer
  `String` is zeroized (`grpc.rs:274-289`, #595/S3) and the token file is
  `Secret`-wrapped (`transport.rs:701-716`, #740). Medium over-rates the rest;
  S3 rated it low.
- **Disposition.** `10-secrets-auth` Part 4: send by value (already landed in
  `fdbaccda`), `set_sensitive`, `Zeroizing` buffers, `skip_debug` plus
  redacting `Debug`, zeroize form fields.
- **Status update (2026-12-24, OOB fix):** the tonic `AsciiMetadataValue`
  Zeroize limitation is resolved (PR #987, commit `e74447dc`): `token_metadata`
  backs the bearer metadata with a `Zeroizing<Vec<u8>>` owner via
  `Bytes::from_owner`, so the header bytes are wiped when the last clone drops;
  `set_sensitive(true)` stays set. The other Part 4 items landed:
  `set_sensitive(true)` (`sdk/src/ipc/grpc.rs`), `Zeroizing` buffers and form
  fields (`sdk/src/oauth/http.rs`), and `skip_debug` plus redacting `Debug`
  for the auth messages (`crates/flex-odbc-proto/build.rs`).
- **Status update (2026-12-26): still open (partially fixed).** Fixed:
  `sdk/src/ipc/grpc.rs:386-403`; `crates/flex-odbc-proto/build.rs:223-227`
  `skip_debug`; `sdk/src/oauth/http.rs:224-249`; `http.rs:25-33`. Residual:
  `sdk/src/odbc/auth/material.rs:164` and
  `sdk/src/odbc/auth/oauth_flow.rs:744` clone the token into a plain
  `OAuth2Auth.access_token`; `oauth_flow.rs:672-673` clones the retry body.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §1.4
  marks fixed; this ledger keeps the residual open (see Disputes).
- Resolved (2026-12-28, task refactor-g6-5-oauth-token-clone, PR #1028): zeroized `OAuth2Auth.access_token` and secret-bearing request bodies.
