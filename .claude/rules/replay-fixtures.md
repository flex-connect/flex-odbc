---
paths:
  - "tools/client-simulator/**"
  - "tools/client-simulator/**/*"
  - "test-data/power-bi/**"
  - "test-data/power-bi/**/*"
  - "docs/test-specs/phase-4/**"
  - "docs/test-specs/phase-4/**/*"
---

## Replay fixtures

A trace-derived fixture takes its argument shapes and operation order from the
capture, never a call count to reproduce. Keep one step per distinct
(function, meaningful-argument) shape and per distinct state transition, in
first-occurrence order, and keep the state-establishing steps (alloc, connect,
and handle setup) that the distinct shapes depend on. Repeat a call only when
the repeat reaches a distinct state: the first result row, `SQL_NO_DATA`, an
error path, or handle reuse. No assertion encodes the raw trace's call counts.

The fixture must stay reviewable and reproducible by the mock; a real
application repeating a call is not itself specified behavior. Worked examples:
the distilled catalog fixture
`test-data/power-bi/direct-query/power-bi-directquery-catalog.json` and the
Power BI DirectQuery spec
`docs/test-specs/phase-4/power-bi-directquery-trace.md`.
