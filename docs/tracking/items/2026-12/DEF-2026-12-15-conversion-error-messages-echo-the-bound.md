---
id: DEF-2026-12-15-conversion-error-messages-echo-the-bound
kind: def
state: resolved
status_text: resolved (2026-12-20, conversion-diagnostics-redact-values)
title: Conversion error messages echo the bound character value
date: 2026-12-15
track: odbc
order: 92
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: reviewer, on `3-sql-bind-parameter-input-conversion`
- Observed: `character_date_text`, `character_time_text`, `timestamp_text`, and
  the numeric-literal path put the bound text (`parameter text {text:?}`) into
  the diagnostic message, so a value bound where a numeric or datetime value is
  expected is readable through `SQLGetDiagRec`. The message shape predates this
  slice (present on `main`); the slice widens the set of conversions that can
  emit it.
- Expected: a conversion diagnostic describes the failure without reproducing
  the application's bound value.
- Needed: drop the value from the conversion messages (or redact it) in a
  separate fix PR across the parameter conversion paths (D4, a pre-existing
  defect gets its own change).
- Resolved: task `conversion-diagnostics-redact-values`: the result-set
  conversion diagnostics in `sdk/src/odbc/convert/interval.rs`,
  `numeric.rs`, `temporal.rs`, and `value.rs` no longer interpolate the source
  text, numeric value, or wire integer, keeping the SQLSTATEs unchanged; the
  inline unit tests `conversion_diagnostics_do_not_echo_the_source_text`,
  `_double`, `_integer_or_decimal`, `_interval`, `_temporal`, and
  `_wire_integer` pin the redaction.
