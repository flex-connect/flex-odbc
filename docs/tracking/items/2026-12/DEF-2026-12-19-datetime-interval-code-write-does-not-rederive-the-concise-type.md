---
id: DEF-2026-12-19-datetime-interval-code-write-does-not-rederive-the-concise-type
kind: def
state: resolved
status_text: resolved (2026-12-20, sqlsetdescfield-datetime-interval-code)
title: A `SQL_DESC_DATETIME_INTERVAL_CODE` write does not re-derive the concise type on a concise datetime/interval record
date: 2026-12-19
track: odbc
order: 41
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetDescField
- Found by: reviewer, while `3-sql-bind-parameter-apd-datetime-fields`.
- Observed: `set_record_numeric` (`sdk/src/odbc/descriptor/mod.rs`) re-derives
  `SQL_DESC_CONCISE_TYPE` from a `SQL_DESC_DATETIME_INTERVAL_CODE` write only
  when the record was written through the verbose `SQL_DESC_TYPE` family; a
  record with a concise `SQL_TYPE_DATE` (91) keeps 91 when the subcode changes
  to 2.
- Expected: the SQLSetDescField reference's interdependence rule says setting
  `SQL_DESC_DATETIME_INTERVAL_CODE` sets `SQL_DESC_TYPE` to `SQL_DATETIME` or
  `SQL_INTERVAL` and `SQL_DESC_CONCISE_TYPE` to the corresponding concise type.
- Needed: derive the concise type from the subcode for any datetime/interval
  effective type, update the phase-5 spec's override rule, and add a test;
  separate fix PR per D4.
- Resolved: task `sqlsetdescfield-datetime-interval-code`: the
  `SQL_DESC_DATETIME_INTERVAL_CODE` arm of `set_record_numeric`
  (`sdk/src/odbc/descriptor/mod.rs`) re-derives `SQL_DESC_CONCISE_TYPE` from
  the subcode for any datetime/interval effective type (concise 91/92/93 or
  2.x 9/10/11, interval 101-113, and binding-derived types), while a
  non-datetime or unset type keeps the override-only behavior and the verbose
  `SQL_DESC_TYPE` path is unchanged; the unit test
  `datetime_interval_code_write_rederives_concise_type_for_datetime_and_interval_records`
  and the extended ABI test `datetime_descriptor_fields_through_the_dll` pin
  it.
