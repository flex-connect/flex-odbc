---
id: DEF-2026-12-02-invalid-infotype-9999-returns-hyc00-not
kind: def
state: resolved
status_text: resolved
title: Invalid InfoType 9999 returns HYC00, not the planned HY096
date: 2026-12-02
track: odbc
order: 349
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetInfo
- Found by: tester, while capturing `get_info_invalid_info_type` (Phase 4)
- Observed: InfoType 9999 returns SQL_ERROR/HYC00 from the SQL Server driver.
  Ad-hoc probes (not in the checked-in catalog) were illustrative only; the
  checked-in 999 scenario also returns HYC00 where the reference requires
  HY096. 200, 1000, and
  9999 returned HYC00. The checked-in `get_info_invalid_info_type` scenario
  pins the 9999 case; the probe values are illustrative only, not captured
  expectations. The capture therefore cannot pin HY096. The host slice plan
  said every unimplemented InfoType returns HY096.
- Expected: the [SQLGetInfo
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  reserves HY096 for values in the ODBC-reserved range that the supported
  version does not define, and HYC00 for driver-specific values it does not
  support.
- Decision (architect): follow the capture and the reference. 9999 is at or
  above `SQL_INFO_DRIVER_START` (1000) in the Windows SDK `um/sql.h`, so it is
  a driver-specific value the driver does not support and HYC00 is correct;
  the scenario replays green. The ODBC-reserved-undefined case (999) is the
  separate deviation above; the default-value rule is the item below.
- Needed: none for this slice.
