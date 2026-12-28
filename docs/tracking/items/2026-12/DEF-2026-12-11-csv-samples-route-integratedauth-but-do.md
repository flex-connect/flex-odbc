---
id: DEF-2026-12-11-csv-samples-route-integratedauth-but-do
kind: def
state: wontfix
status_text: resolved (2026-12-24, won't-do / by design)
title: CSV samples route `IntegratedAuth` but do not run SSPI
date: 2026-12-11
track: docs
order: 132
rationale: owner decision 2026-12-24: the CSV/H2 samples stay accept-and-route only and will not run SSPI; the host contract is verified against the mock sidecar
evidence: `docs/deferred/archive/2026-12.md:3082-3100`, ADR 0011 decision 2
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, task `8-oauth-integrated-auth`
- Observed: the three samples are CSV-backed. They advertise
  `supports_integrated_auth`, list `AUTH_METHOD_INTEGRATED`, and accept and
  route the marker (recording `allow_ui`), but they perform no Windows SSPI
  exchange and authenticate no real identity.
- Expected: a real data-source backend owns the SSPI exchange and the identity
  (ADR 0011 §2 and §5); the mock scripts every outcome so the default gate
  stays hermetic.
- Needed: none for the host contract. A real Windows-auth backend is
  deployment/backend work, not a driver entrypoint.
- Resolved (2026-12-24, won't-do / by design): owner decision — the CSV/H2
  samples stay accept-and-route only and will not run SSPI; a real Windows-auth
  backend is deployment/backend work outside the samples. The host contract is
  verified against the mock sidecar (`test-harness/tests/auth_integrated.rs`),
  and the samples' own tests cover accepting and recording the marker
  (`samples/rust-sample/src/router_tests.rs`,
  `samples/csharp-sample/test/`, `samples/java-sample/src/test/`).
