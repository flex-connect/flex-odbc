---
id: DEF-2026-12-02-directquery-trace-and-fixture-are-not-ca
kind: def
state: resolved
status_text: resolved (2026-12-12)
title: DirectQuery trace and fixture are not captured yet
date: 2026-12-02
track: cross-cutting
order: 356
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: coder, while implementing the client simulator
- Observed: only Import mode is captured. The simulator and fixture schema are
  generic, but there is no DirectQuery `SQL.LOG`, fixture, or expected call
  sequence.
- Expected: the tool plan treats DirectQuery as the next capture; the DM tier
  will eventually replay both through `odbc32.dll`.
- Needed: capture a DirectQuery load, extract
  `test-data/power-bi/direct-query/<fixture>.json`, and add it to the simulator
  tests once the capture exists; no code change is expected beyond the fixture.
- Resolved: the DirectQuery load is captured and extracted to
  `test-data/power-bi/direct-query/power-bi-directquery.json`; the mock answers
  its nine statement shapes from `direct-query/direct-query-cases.json`, and
  `tools/client-simulator/tests/replay_direct.rs` replays it with 0 DIFF and 0
  FAIL. Bound values are synthesized (the trace prints the value pointer), and
  the captured row counts are modeled rather than re-evaluated. The
  catalog/preview threads remain a bounded follow-up, recorded with the Import
  catalog-thread item above. Spec:
  `docs/test-specs/phase-4/power-bi-directquery-trace.md`.
