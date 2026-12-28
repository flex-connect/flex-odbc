---
id: DEF-2026-12-08-the-mock-oidc-server-is-an-in-process-tr
kind: def
state: resolved
status_text: resolved
title: The mock OIDC server is an in-process transport, not a local HTTPS server
date: 2026-12-08
track: security
order: 205
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, while planning `8-oauth-host`
- Observed: the Phase-8 test contract describes a hermetic mock OIDC server
  that binds `127.0.0.1:0` over HTTPS with a test CA the harness installs and
  removes. The production `WinHttpTransport` validates against the Windows
  system trust store, so a real local HTTPS server would require mutating the
  trust store (and, for the Current User Root store, an interactive consent
  dialog), which is not viable in the hermetic gate.
- Expected: `sdk/src/oauth/http.rs` exposes a public `ScriptedTransport`
  install seam whose discovery and token mode tables cover the frozen
  `discovery-*` / token modes and record only non-secret request fields; the
  `test-harness` OAuth2 tests drive it in-process. It satisfies the
  "no real network" determinism rule without a certificate store change.
- Needed: none. The landed `ScriptedTransport` seam in `sdk/src/oauth/http.rs`
  covers the frozen discovery and token modes, records only non-secret request
  fields, and the `test-harness/tests/oauth_flows.rs` tier drives it
  in-process. If a test ever needs real TLS through `WinHttpTransport`, add a
  GH-runner-only tier that provisions a test CA explicitly; the default gate
  stays hermetic.
