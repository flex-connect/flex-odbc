---
id: DEF-2026-12-12-bookmark-capture-deviations-column-0-sho
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-fetch-scroll-deferred-closeout)
title: Bookmark capture deviations: column 0, short buffers, forward-only, and the open-cursor gate
date: 2026-12-12
track: odbc
order: 129
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLFetchScroll, SQLExtendedFetch
- Found by: tester, while capturing Phase 9 bookmarks (`9-cursor-bookmarks`)
- Observed (SQLSRV32, `function-baselines.json`):
  - `bind_bookmark_off` - `SQLBindCol(0)` with `SQL_UB_OFF` returns
    `SQL_SUCCESS`; the driver accepts the binding and reports the error at
    fetch. Decision 12, and the SQLGetData/SQLExtendedFetch SQLSTATE tables,
    return `07009`.
  - `bind_bookmark_variable_target_mismatch` and
    `bind_bookmark_fixed_target_mismatch` - a wrong column-0 C target returns
    SQLSRV32's `HY003`; decision 12 (and SQLFetchScroll's `07006` row) require
    `07006`.
  - `bind_bookmark_variable_short_length` - a 7-byte VARIABLE bookmark buffer
    binds with `SQL_SUCCESS` and fails at `SQLFetchScroll` with `22001`; the
    reference's SQLBindCol `HY090` covers a negative length only, and
    SQLFetchScroll's `HY090` is the "not equal to the maximum bookmark length"
    rule. Decision 12 applies it at bind, so flex returns `HY090` there.
  - `bind_bookmark_variable_forward_only` - a bound column 0 on a forward-only
    cursor returns `07009`; decision 12 writes `SQL_NULL_DATA` (a forward-only
    row has no bookmark).
  - `fetch_scroll_static_bookmark_forward_only` - SQLSRV32 validates the
    literal bookmark and returns `HY111` before the forward-only orientation
    gate; decision 12 returns `HY106`.
  - `get_data_bookmark_wrong_target` - `SQLGetData(0)` with `SQL_C_CHAR`
    returns `07006`; the reference's `HY003` row applies to a column-0
    non-bookmark target, so flex returns `HY003`.
  - `set_use_bookmarks_open_cursor` - the second set (an undefined value 99)
    returns `HY024` from the Driver Manager (the value check precedes the
    cursor gate); decision 12 returns `24000` before any value check.
  - `get_info_bookmark_support` - SQL Server's bookmark values are its own
    (`STATIC_CURSOR_ATTRIBUTES1` 528975, `FETCH_DIRECTION` 191,
    `BOOKMARK_PERSISTENCE` 82); flex reports the capability-gated ADR 0010
    section 8 values (static A1 `7` plus `SQL_CA1_BOOKMARK` = 8 with a
    bookmark-capable sidecar; `FETCH_DIRECTION` 0x3F plus
    `SQL_FD_FETCH_BOOKMARK` 0x80 = 0xBF/191, RESUME (0x40) clear; persistence
    0). The scenario matches only the call returns.
- Expected: [SQLBindCol](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17),
  [SQLGetData](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
  [SQLFetchScroll](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17),
  [SQLExtendedFetch](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlextendedfetch-function?view=sql-server-ver17),
  and ADR 0010 decision 12.
- Needed: nothing for the host's design; flex follows the reference and
  decision 12. The Phase 9 bookmark implementation has landed: the scenarios
  that match their host behavior replay green, and the listed deviations stay
  `PENDING_REPLAY` where the capture differs from the host (the capture is
  never the host expectation). The
  fixed-bookmark success path and the successful fixed-bookmark
  `SQLExtendedFetch` path have no capture: SQLSRV32 rejects every
  fixed-bookmark bind with `HY003` (both `SQL_C_ULONG` and `SQL_C_BINARY` in
  fixed mode); the fixed bind/fetch and `SQLExtendedFetch` success paths are
  covered host-only in `test-harness/tests/statement_bookmarks.rs`. The
  bookmark descriptor record (column 0 in the IRD, `SQLDescribeCol(0)`,
  `SQLColAttribute(0)`, and the ARD record 0) is implemented by task
  `9-bookmark-descriptor-record` (2026-12-15): the section 10 deferral is
  closed, and the frozen record shape plus the host-only tests are in
  `docs/test-specs/phase-9/sql-fetch-scroll.md`.
- Resolved (2026-12-23, sql-fetch-scroll-deferred-closeout): accepted as
  permanent documented capture deviations; the host follows the reference and
  ADR 0010 decision 12 (bookmarks-off `07009`, mode/target mismatch `07006`,
  variable buffer length `HY090`, forward-only `HY106`/`SQL_NULL_DATA`,
  column-0 wrong target `HY003`, open-cursor `24000` before the value check,
  and the capability-gated `SQLGetInfo` bits), and the listed scenarios stay
  `PENDING_REPLAY` where the capture differs.
