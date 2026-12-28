---
id: DEF-2026-12-07-the-auth-sentinel-test-cannot-assert-the
kind: def
state: resolved
status_text: retired (obsolete; 2026-12-10, task `8-auth-docs-reconcile`)
title: The auth sentinel test cannot assert the mock sidecar's stderr
date: 2026-12-07
track: security
order: 247
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: reviewer, while reviewing `8-auth-wire-static`
- Observed: `secrets_never_appear_in_the_mock_report_or_diagnostics` asserts
  the report and diagnostics but not the sidecar's stderr, which the frozen
  contract names. The SDK spawned the sidecar with inherited stderr
  (`sdk/src/supervisor.rs`) and exposed no redirection seam; the mock writes
  only framing/decode errors, never auth material.
- Expected: the sentinel is absent from stderr by construction; asserting it
  needs a capture seam the harness does not have.
- Retired (2026-12-10, task `8-auth-docs-reconcile`): the gRPC-only host does
  not spawn or supervise the sidecar (ADR 0007), so the SDK has no
  `sdk/src/supervisor.rs` and no stderr of its own to redirect; this entry's
  premise no longer holds. The test harness spawns each sidecar; the
  remaining test-only accessor gap is recorded in the 2026-12-10 entry below.
- Needed: none for the host; see the new entry.
