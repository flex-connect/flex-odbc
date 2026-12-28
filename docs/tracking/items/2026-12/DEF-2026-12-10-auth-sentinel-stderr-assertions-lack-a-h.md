---
id: DEF-2026-12-10-auth-sentinel-stderr-assertions-lack-a-h
kind: def
state: resolved
status_text: resolved (2026-12-11, task `8-auth-sentinel-stderr-accessor`)
title: Auth sentinel stderr assertions lack a harness accessor
date: 2026-12-10
track: security
order: 165
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: odbc-device-code reviewer (lane-1 deviation), folded in by task
  `8-auth-docs-reconcile`
- Observed: the frozen phase-8 specs name sidecar stderr as an observable for
  `secrets_never_appear_in_the_mock_report_or_diagnostics`,
  `refresh_token_is_never_in_the_mock_report_or_diagnostics`, and
  `device_flow_values_never_appear_in_the_mock_report_diagnostics_or_stderr`.
  The test harness spawns the sidecar but exposes no stderr accessor, so those
  cases assert the mock report and diagnostics only. The sidecars write no auth
  material to stderr by construction.
- Expected: the sentinel absent from stderr, asserted by the frozen cases.
- Needed: add a test-harness stderr-capture accessor (or a mock-side redirect)
  in a test-infrastructure change; no production change.
- Resolved: `GrpcForwarder` now appends every child's stderr to one shared
  bounded tail (`STDERR_TAIL_CAP`, 64 KiB, oldest whole lines evicted), exposed
  as `stderr_tail()` through `DriverConfigFixture` and `SidecarConfig`. The
  three frozen cases assert the sentinel absent from the captured tail and
  keep their report and diagnostic assertions; a `grpc listening on` positive
  control proves the capture is live. Test infrastructure only.
