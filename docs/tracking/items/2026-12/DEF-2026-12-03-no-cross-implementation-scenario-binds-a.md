---
id: DEF-2026-12-03-no-cross-implementation-scenario-binds-a
kind: def
state: resolved
status_text: resolved
title: No cross-implementation scenario binds a parameter
date: 2026-12-03
track: odbc
order: 342
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: architect, after adding sample substitution
- Observed: the sample unit tests cover parameter substitution, but the
  cross-implementation harness (`--library`/`--dll`) runs only the golden
  function and query baselines, none of which carries a `?` marker.
- Expected: the same parameterized statement should return the same row through
  the mock and through every sample.
- Decision (architect): a new `--parameters` tier consumes the hand-authored
  `test-data/expected/parameter-baselines.json`, whose case format carries each
  bound value's C type, SQL type, size, digits, and typed value. The runner
  binds with `SQLBindParameter(SQL_PARAM_INPUT)`, executes with
  `SQLExecDirect`, and reuses the query tier's fetch and row comparison. The
  `customer_lookup_carol` and `customer_lookup_frank` cases target the one
  parameterized shape the mock and every CSV sample substitute; the expected
  names come from the captured `customer_types` case.
- Needed: none. The mock conformance test and the Rust, C#, and Java sample
  waves run the tier, and `--replay`/`--queries` are unchanged.
