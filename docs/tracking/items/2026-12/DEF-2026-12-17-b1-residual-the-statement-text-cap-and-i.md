---
id: DEF-2026-12-17-b1-residual-the-statement-text-cap-and-i
kind: def
state: resolved
status_text: resolved (2026-12-19, task 10-statement-text-cap)
title: B1 residual: the statement-text cap and its SQLSTATE
date: 2026-12-17
track: cross-cutting
order: 63
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: audit finding B1, `docs/compliance/agreed-findings.md` (C4-14).
- Resolved in this slice: `SQL_MAX_STATEMENT_LEN` reports 524,288 (the honest
  encoding-independent maximum) instead of 0, for both the ANSI and wide
  entrypoints, so an application is no longer told there is no limit.
- Remaining: the cap itself is unchanged (`MAX_STRING_BYTES` 1 MiB,
  `MAX_STRING_UNITS` 524,288), and an over-cap `SQLExecDirect(W)`/
  `SQLPrepare(W)` text is still rejected before the round trip as `HY090`
  "Invalid string or buffer length" (`DriverError::StringTooLong`), while the
  reference's `HY090` row is about an invalid length value, not a
  valid-but-too-long statement.
- Needed: raise the statement-text cap toward the 64 MiB gRPC message bound
  minus headroom (or drop the cap when `TextLength` is explicit), and report
  `HY000`/`42000` for valid-but-too-long text. The cap also governs other input
  strings, but only statement text has the `SQL_MAX_STATEMENT_LEN` mismatch.
- Resolved (2026-12-19, task `10-statement-text-cap`): statement text now has
  its own caps in `sdk/src/odbc/ffi/strings.rs` derived from the 64 MiB gRPC
  message bound minus 64 KiB envelope headroom (`MAX_STATEMENT_BYTES` =
  67,043,328 bytes, `MAX_STATEMENT_UNITS` = 33,521,664 units); over-cap
  `SQLExecDirect(W)`/`SQLPrepare(W)` text is `SQL_ERROR`/`HY000` (GeneralError)
  before the round trip, and `SQL_MAX_STATEMENT_LEN` reports 33,521,664 for
  both entrypoints. Other input strings keep the 1 MiB / 524,288-unit cap and
  `HY090`.
