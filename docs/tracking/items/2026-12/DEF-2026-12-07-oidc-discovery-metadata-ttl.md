---
id: DEF-2026-12-07-oidc-discovery-metadata-ttl
kind: def
state: resolved
status_text: resolved (2026-12-10, task `8-oauth-discovery-ttl`)
title: OIDC discovery metadata TTL
date: 2026-12-07
track: security
order: 243
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, while writing ADR 0009
- Observed: ADR 0009 decision 6 cached discovery metadata per issuer for the
  process lifetime; a changed endpoint needed a new process.
- Expected: ADR 0009 decision 6 (**Discovery cache**) and
  `docs/test-specs/phase-8/oauth-flows.md` §2 plus the Discovery unit and SDK
  conformance tables freeze a fixed five-minute TTL measured from fetch
  completion, single-flight per normalized issuer, an expiry re-fetch whose
  failure surfaces the ordinary discovery mapping and discards the stale
  entry, and a best-effort token-failure re-fetch that keeps the previous
  metadata and does not replace the original `08001`.
- Needed: implement it in `8-oauth-discovery-ttl`
  (`sdk/src/oauth/discovery.rs`, `config.rs`, `test-harness/tests/oauth_flows.rs`);
  no wire message and no new SQLSTATE.
- Resolved (2026-12-10, task `8-oauth-discovery-ttl`): the five-minute TTL
  measured from fetch completion, per-issuer single-flight, the expiry re-fetch
  (with the ordinary discovery mapping on failure), and the token-failure
  re-fetch that keeps the previous metadata landed in `sdk/src/oauth/` with the
  clock seam and SDK-conformance tests.
