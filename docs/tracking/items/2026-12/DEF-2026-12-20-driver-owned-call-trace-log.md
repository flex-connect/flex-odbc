---
id: DEF-2026-12-20-driver-owned-call-trace-log
kind: def
state: resolved
status_text: resolved (2026-12-21, driver-owned-call-trace-log)
title: No driver-owned ODBC call trace log
date: 2026-12-20
track: cross-cutting
order: 34
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Task: driver-owned-call-trace-log
- Found by: operator, while testing ODBC Test Full Connect (2026-12-20).
- Observed: the host has only `crate::trace::warn` (`sdk/src/trace.rs`), a
  best-effort warning/error channel that appends to `FLEX_ODBC_TRACE_FILE` when
  set to a non-empty path and otherwise writes to stderr. It is not documented
  for users and does not record ODBC calls, arguments, return codes, or
  SQLSTATEs. Sidecars log to stderr. Call-level tracing today comes only from
  the Windows Driver Manager (`SQL.LOG`), which shows the DM's view and not the
  host's internal decisions.
- Expected: no ODBC reference requirement; a driver-owned trace is a
  driver-defined diagnostic feature. The Windows DM trace is the standard tool.
- Needed: decide whether flex-odbc should ship a driver-owned call trace (for
  example a DSN/registry trace switch with credential redaction and a bounded
  file) or document `FLEX_ODBC_TRACE_FILE` and rely on the DM `SQL.LOG`; if
  accepted, an ADR and a queued task.
- Resolved: ADR 0030 adds the opt-in driver-owned call trace (`TraceFile` and
  `TraceMaxBytes` in the driver key), with fail-closed connection-string
  redaction, bounded lines, single-backup rotation, and the independent
  `FLEX_ODBC_TRACE_FILE` warning channel; documented in
  `docs/developer/odbc-support.md` ("Diagnostics and tracing").
