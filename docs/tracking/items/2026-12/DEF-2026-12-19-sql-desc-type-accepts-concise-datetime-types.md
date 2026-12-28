---
id: DEF-2026-12-19-sql-desc-type-accepts-concise-datetime-types
kind: def
state: resolved
status_text: resolved (2026-12-20, sql-desc-type-concise-datetime-hy021)
title: `SQL_DESC_TYPE` accepts concise datetime/interval types instead of `HY021`
date: 2026-12-19
track: odbc
order: 42
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetDescField
- Found by: reviewer, while `3-sql-bind-parameter-apd-datetime-fields`.
- Observed: the `SQL_DESC_TYPE` arm of `set_record_numeric`
  (`sdk/src/odbc/descriptor/mod.rs`) accepts a concise datetime/interval type
  (11, 91/92/93, 101-113) and normalizes it instead of rejecting it.
- Expected: the SQLSetDescField reference says trying to set `SQL_DESC_TYPE` to
  one of the concise datetime or interval types returns `HY021` (inconsistent
  descriptor information).
- Needed: reject a `SQL_DESC_TYPE` write of a concise datetime/interval type
  with `HY021` and add a test; separate fix PR per D4.
- Resolved: task `sql-desc-type-concise-datetime-hy021`: the `SQL_DESC_TYPE`
  arms of `set_record_numeric` and `set_bookmark_field`
  (`sdk/src/odbc/descriptor/mod.rs`) reject a concise datetime/interval type
  (11, 91/92/93, 101-113) with `DescriptorSetError::InconsistentData` (`HY021`)
  through the new `is_concise_datetime_or_interval_type` helper
  (`sdk/src/odbc/descriptor/field.rs`), while verbose `SQL_DATETIME` (9) and
  `SQL_INTERVAL` (10) and non-datetime concise types stay accepted and the IRD
  `HY016` and APD/IPD record-0 `07009` rules keep precedence; the unit test
  `set_field_type_rejects_concise_datetime_and_interval_types` and the folded
  ABI assertions in `set_desc_rec_through_the_dll` pin it.
