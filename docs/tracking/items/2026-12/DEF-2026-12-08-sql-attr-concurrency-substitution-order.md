---
id: DEF-2026-12-08-sql-attr-concurrency-substitution-order
kind: def
state: resolved
status_text: resolved (2026-12-12, task `5-concurrency-substitution-order`)
title: `SQL_ATTR_CONCURRENCY` substitution order differs from the reference
date: 2026-12-08
track: odbc
order: 230
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: the reference orders the substitution `SQL_CONCUR_VALUES` ->
  `SQL_CONCUR_ROWVER` and `SQL_CONCUR_LOCK` -> `SQL_CONCUR_ROWVER`/`VALUES`
  when the requested concurrency is unsupported. ADR 0010 substitutes
  `SQL_CONCUR_READ_ONLY` because flex supports neither row versions nor value
  comparison, and the capture (`set_concurrency_values`,
  `set_concurrency_lock`) records SQLSRV32's native values instead. This is
  flagged for the architect/user; the ADR and the spec expectation are
  unchanged pending that decision.
- Expected: [SQL_ATTR_CONCURRENCY](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Needed: an architect/user decision on whether to follow the reference's
  substitution order or keep ADR 0010's read-only substitute.
- Resolution: keep the read-only substitute as the driver-defined fallback,
  not a deviation. The reference's ordered alternatives
  (`SQL_CONCUR_ROWVER`/`SQL_CONCUR_VALUES`) are themselves unsupported by this
  driver, and the reference names no value for that case beyond "substitutes a
  different concurrency", so the driver falls back to the only concurrency it
  supports: `VALUES`, `ROWVER`, and `LOCK` each return
  `SQL_SUCCESS_WITH_INFO`/`01S02` and read back read-only. ADR 0010 decision 2
  records the ordered alternatives, the read-only fallback, and the
  temporary-substitute revert; the phase-5 spec pins the behavior in the SDK
  and ABI tiers. The SQLSRV32 native-value capture remains a permanent capture
  deviation in `PENDING_REPLAY`; no baseline or capture change.
