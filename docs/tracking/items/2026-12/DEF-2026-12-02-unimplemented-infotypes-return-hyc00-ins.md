---
id: DEF-2026-12-02-unimplemented-infotypes-return-hyc00-ins
kind: def
state: resolved
status_text: resolved
title: Unimplemented InfoTypes return HYC00 instead of the reference default values
date: 2026-12-02
track: odbc
order: 348
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetInfo
- Found by: tester, while capturing `SQLGetInfo` (Phase 4)
- Observed: the host slice implements only SQL_DRIVER_NAME, SQL_DRIVER_VER,
  SQL_DBMS_NAME, SQL_DBMS_VER, SQL_DRIVER_ODBC_VER, SQL_GETDATA_EXTENSIONS,
  SQL_MAX_CONCURRENT_ACTIVITIES, and SQL_ACTIVE_STATEMENTS, and answers every
  other InfoType with SQL_ERROR/HYC00. Ad-hoc probes (not scenarios in the
  checked-in catalog) showed the SQL Server driver returns SQL_SUCCESS with the
  reference's defaults for defined-but-unimplemented types (e.g.
  SQL_ALTER_DOMAIN, SQL_CURSOR_COMMIT_BEHAVIOR).
- Expected: the [SQLGetInfo
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  "Default Values for Unsupported/Inapplicable InfoTypes" requires a driver to
  return empty string, 0, or 0L for every information type defined by the
  supported ODBC version when it does not apply.
- Decision (architect): the first slice returns HYC00 for every unimplemented
  InfoType. HYC00 is the reference's answer for driver-specific values and
  matches the captured InfoType 9999; `get_info_invalid_info_type` therefore
  replays green. The reference defaults and the HY096 case for
  ODBC-reserved-undefined values are deferred together.
- Resolved (architect, 2026-12-08): the follow-up slice implements the reference
  default rule for every ODBC 3.5-defined InfoType that does not apply and the
  HY096 rule for ODBC-reserved-undefined values; the plain-SQLUINTEGER and
  SQLULEN defaults are an architect decision (0 at the named width). The
  fixtures are in `docs/test-specs/phase-4/sql-get-info.md`
  (`get_info_default_*`, `get_info_reserved_undefined_info_type`). The 999
  capture deviation stays as its own open item above.
- Needed: none; the coder implements the spec.
