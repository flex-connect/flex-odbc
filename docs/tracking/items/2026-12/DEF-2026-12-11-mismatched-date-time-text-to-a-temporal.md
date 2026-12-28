---
id: DEF-2026-12-11-mismatched-date-time-text-to-a-temporal
kind: def
state: resolved
status_text: resolved (2026-12-12, task `2-temporal-mismatch-22018`)
title: Mismatched date/time text to a temporal struct succeeds with defaults
date: 2026-12-11
track: odbc
order: 147
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: reviewer, while reviewing the remaining SQL-to-C targets (Phase 2)
- Observed: time-only text to `SQL_C_TYPE_DATE` and date-only text to
  `SQL_C_TYPE_TIME` succeed with default fields; time-only text to
  `SQL_C_TYPE_TIMESTAMP` uses 1970-01-01 for the date.
- Expected: the SQL-to-C Character table requires `22018` for a value that is
  not a valid literal of the target, and its timestamp footnote uses the
  current date for a time-only value.
- Needed: reject the mismatched values with `22018` and use the current date;
  no captured scenario exercises them.
- Resolved (2026-12-12, task `2-temporal-mismatch-22018`): `text_to_fixed` now
  classifies a trimmed literal as date-only, time-only, or full timestamp.
  Malformed or out-of-range text stays `22007`; a valid literal of the wrong
  target kind (time-only to `SQL_C_TYPE_DATE`, date-only to `SQL_C_TYPE_TIME`)
  is `22018`. Time-only text to `SQL_C_TYPE_TIMESTAMP` takes its time fields
  from the text and its date from the existing UTC `current_date()` helper in
  `parameter.rs`, now `pub(super)`; date-only to timestamp stays midnight, and
  the full-timestamp truncation warnings are unchanged. The unit-test contract
  is the mismatched-kinds section of
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`.
