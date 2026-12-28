---
id: DEF-2026-12-06-engine-run-does-not-assert-the-hwnd-hand
kind: def
state: resolved
status_text: resolved
title: Engine `run` does not assert the HWND handoff end to end
date: 2026-12-06
track: tooling
order: 282
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: reviewer, while reviewing `6-setup-engine-core`
- Observed: `SetupEngine::provider_request` unit-tests a non-empty `hwnd`, and
  `run` passes `RunOptions::hwnd` through to it, but no test proves the
  handoff: the headless `run` unit test has no provider, and the `ok` stub
  does not observe request fields. The spec's required test 21 names "through
  `run`".
- Expected: a provider-backed assertion that a non-empty `RunOptions::hwnd`
  reaches `SetupRequest::hwnd`.
- Resolved: `6-setup-configdsn-dialog` adds the stub provider's
  `--expect-hwnd <decimal>` flag and a conformance test that configures a
  provider, calls `config_dsn_with` with a non-null `HWND`, and fails unless the
  request carries that decimal handle.
