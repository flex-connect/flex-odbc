---
id: DEF-2026-12-16-test-flex-odbc-server-cancel-metric-asse
kind: def
state: resolved
status_text: resolved (2026-12-16)
title: `test-flex-odbc-server` cancel-metric assertion flakes under the parallel gate
date: 2026-12-16
track: tooling
order: 79
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: task-coder, while implementing `fix-test-gate-timeout-and-reaping`
- Observed: under the 4-way parallel `test.ps1` gate, `test-flex-odbc-server`
  failed `cancel_trips_the_handler_token...` on its cancel-metric assertion; it
  passes isolated and sequentially. Pre-existing and unrelated to the
  timeout/reaping diff.
- Cause: the transport answers a cancelled call with `HY008` as soon as the
  cancel signal fires, independently of the blocking handler, so the test could
  read the metric before the handler recorded it.
- Fixed: the handler signals after it records the observation, and the test
  waits for that signal under the shared test deadline before asserting.
