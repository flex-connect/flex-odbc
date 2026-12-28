---
id: DEF-2026-12-03-the-samples-do-not-substitute-parameters
kind: def
state: resolved
status_text: resolved
title: The samples do not substitute parameters
date: 2026-12-03
track: odbc
order: 341
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: architect, on the parameter-execution slice
- Observed: the host sends `repeated Parameter` and the mock substitutes each
  `?` marker; the Rust, C#, and Java samples ignore the field and execute the
  text with its markers, so a parameterized statement against a sample cannot
  return the bound row.
- Expected: a sidecar executes the statement with the values the application
  bound at execution time.
- Decision (architect): each sample renders each bound `Cell` value as a SQL
  literal and replaces the `?` markers in `exec_direct`/`execute` before query
  normalization, mirroring the mock. `OdbcBackend` substitutes literals too so
  both C# backends share one rule. A marker/count or number mismatch is
  `07002`; binary values are `HYC00`.
- Needed: none. The per-sample unit tests cover direct execution, per-execute
  rebinding, and the mismatch state; a cross-implementation harness scenario is
  tracked below.
