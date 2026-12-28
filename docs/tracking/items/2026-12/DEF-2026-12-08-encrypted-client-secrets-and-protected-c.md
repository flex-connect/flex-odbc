---
id: DEF-2026-12-08-encrypted-client-secrets-and-protected-c
kind: def
state: resolved
status_text: resolved (2026-12-11, task `8-oauth-encrypted-secrets-adr`)
title: Encrypted client secrets and protected credential storage are deferred
date: 2026-12-08
track: security
order: 204
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, while completing the Phase 8 docs pass
- Observed: `OAuth2ClientSecret` and the token values are held behind `Secret`
  and zeroized, but there is no encrypted-at-rest client-secret store and no
  Windows Credential Manager integration. A DSN persists no secret (ADR 0005).
  The OAuth2 token cache now has a DPAPI-protected persistent tier (ADR 0009
  decision 6), but it stores no client secret or DSN secret. Data-source
  certificate-store selection is a separate layer and is designed in ADR 0011
  (proposed). The host→sidecar transport is settled separately: ADR 0008
  decision 10 keeps unencrypted PEM files, no passphrase source, and no
  certificate-store selection, with issuance and rotation owned by deployment
  tooling.
- Expected: ADR 0013 decides the storage surfaces stay out of scope in v1,
  reaffirms ADR 0005 §8 (no secret in a DSN or the registry) and ADR 0008
  decision 10 (unencrypted PEM, no passphrase source), and fixes the threat
  model and the constraints a future protected store must satisfy. ADR 0009
  decision 10 now points at it.
- Needed: none for v1. A named consumer that needs unattended connect without a
  per-connect secret must open a new ADR that explicitly revises ADR 0005 §8
  and ADR 0013 decision 1; the token-cache store remains decision 6.
