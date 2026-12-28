---
id: DEF-2026-12-15-the-apd-reports-the-concise-type-for-sql
kind: def
state: resolved
status_text: resolved (2026-12-19, 3-sql-bind-parameter-apd-datetime-fields)
title: The APD reports the concise type for `SQL_DESC_TYPE` and rejects `SQL_DESC_DATETIME_INTERVAL_CODE`
date: 2026-12-15
track: odbc
order: 93
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: tester, on `3-sql-bind-parameter-2x-c-ids`
- Observed: the SQLBindParameter reference's *ValueType* section says a datetime
  `ValueType` sets the APD record's `SQL_DESC_TYPE` to `SQL_DATETIME`, its
  `SQL_DESC_CONCISE_TYPE` to the concise datetime C type, and its
  `SQL_DESC_DATETIME_INTERVAL_CODE` to a subcode. The host's `SQLGetDescField`
  on the APD returns the concise value (9/10/11, and already 91/92/93) for
  `SQL_DESC_TYPE` and `HY091` for `SQL_DESC_DATETIME_INTERVAL_CODE`; `SQLGetDescRec`
  reports `TypePtr` 9/10/11 with `SubTypePtr` 0 because `ColumnFamily::of` and
  `derived_datetime_interval_code` know only the 3.x identifiers.
- Expected: `SQL_DESC_TYPE` = `SQL_DATETIME` and `SQL_DESC_DATETIME_INTERVAL_CODE`
  = `SQL_CODE_DATE`/`SQL_CODE_TIME`/`SQL_CODE_TIMESTAMP` for a datetime C type,
  per the reference.
- Needed: a descriptor-reporting change in `sdk/src/odbc/descriptor.rs` and the
  `SQLGetDescField`/`SQLGetDescRec` paths it feeds, for both the 3.x and 2.x
  identifiers. It is a pre-existing descriptor-reporting defect, not specific
  to 9/10/11, so it gets its own change (D4); `3-sql-bind-parameter-2x-c-ids`
  freezes only the green `SQL_DESC_CONCISE_TYPE`/`SQL_DESC_OCTET_LENGTH`
  behavior.
- Resolved: `ColumnFamily::of` and `derived_datetime_interval_code` recognize
  both the 3.x (91/92/93) and 2.x (9/10/11) datetime identifiers, and
  `descriptor_numeric` reports `SQL_DESC_TYPE` = `SQL_DATETIME` and
  `SQL_DESC_DATETIME_INTERVAL_CODE` = 1/2/3 on the APD, ARD, and IPD for both
  families; `SQLGetDescField`/`W` and `SQLGetDescRec`/`W` report the same
  fields. The interval mapping is unchanged (spec section "Resolved
  descriptor-reporting rules").
