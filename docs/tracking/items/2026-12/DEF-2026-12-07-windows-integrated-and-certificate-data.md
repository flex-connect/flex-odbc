---
id: DEF-2026-12-07-windows-integrated-and-certificate-data
kind: def
state: resolved
status_text: resolved (2026-12-09, task `8-auth-integrated-cert-adr`)
title: Windows integrated and certificate data-source authentication are out of v1
date: 2026-12-07
track: security
order: 241
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, while writing ADR 0009
- Observed: `Trusted_Connection`/SSPI and certificate-based data-source
  authentication had no family or wire shape.
- Expected: ADR 0011 (proposed) now defines the contract for both families;
  ADR 0009 decision 1 listed only anonymous, Basic, UID-only, bearer, API key,
  and OAuth2.
- Needed: none for the design; the implementation is tracked by the
  `2026-12-09 — Windows integrated and certificate authentication contract
  proposed` entry.
