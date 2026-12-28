---
id: DEF-2026-12-04-dsn-level-odbc-ini-overrides-are-deferre
kind: def
state: resolved
status_text: resolved
title: DSN-level ODBC.INI overrides are deferred
date: 2026-12-04
track: tooling
order: 337
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: coder, while implementing driver-level ODBCINST.INI discovery
- Observed: the configuration is resolved during
  `SQLAllocHandle(SQL_HANDLE_ENV)`, which spawns the sidecar before any DSN is
  supplied.
- Expected: `ODBC.INI\<DSN>` values are per-connection configuration applied at
  `SQLConnect`/`SQLDriverConnect`.
- Resolved: `6-setup-dsn-resolution` implements host-side, connection-level
  resolution at connect (`OdbcIni::resolve`: user scope then system, explicit
  connection-string values win, canonical completed `OutConnectionString`),
  per ADR 0005 §6 and `docs/test-specs/phase-6/connect-dsn-resolution.md`. The
  setup engine applies the same DSN values in its Configure/ConnectPrompt
  prefill. No sidecar-spawn deferral was needed.
