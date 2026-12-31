---
id: DEF-2026-12-29-sqlnumparams-bracketed-identifier-capture-deviation
kind: def
state: resolved
status_text: resolved (2026-12-31, documented limitation)
title: SQLNumParams replay scenario prepare_marker_in_quoted_identifiers is a SQLSRV32 bracketed-identifier capture deviation
date: 2026-12-29
track: odbc
order: 1
priority: medium
effort: S
rationale: Documented limitation, not a host bug. The host parser uses the SQLGetInfo default `"` identifier quote char; SQL Server's `[name]` bracket extension is a SQL Server extension beyond its own `SQL_IDENTIFIER_QUOTE_CHAR` answer (`"`), so the host counts the `?` inside `[name?column]` as a marker.
evidence: `sdk/src/odbc/parameters.rs`, `sdk/src/odbc/sql_normalize/engine.rs`, `sdk/src/odbc/info.rs`, `tools/sqlserver-baseline/Scenarios/PrepareScenarios.cs`, `test-harness/src/function_baseline_replay/policy.rs`
action: Re-capture `prepare_marker_in_quoted_identifiers` with the ANSI/ODBC `"name?column"` scenario source, then remove the `PENDING_REPLAY` entry; do not change the frozen baseline by hand.
summary: Documented limitation: the host parser uses the SQLGetInfo default `"` identifier quote char, so `[name?column]` counts 1 marker; the frozen SQLSRV32 capture counts 0. The scenario source now uses `"name?column"`; re-capture is pending and the scenario stays in PENDING_REPLAY.
source: docs/architecture/agreed-findings.md
updated: 2026-12-31
---

- Function: SQLNumParams
- Found by: task-coder, while implementing F32 (ADR 0043).
- Observed: the SQLSRV32 capture for `prepare_marker_in_quoted_identifiers` reports 0 markers for a `?` inside a bracketed identifier (`[name?column]`); the host counts 1 because `[` is ordinary text.
- Expected: the host parser uses the same identifier quote char SQLGetInfo returns by default (`"`), so `"name?column"` is an identifier and `[name?column]` is not. SQL Server accepts `[name]` as an extension but reports `"` for `SQL_IDENTIFIER_QUOTE_CHAR`; that is a SQL Server extension, not a host bug.
- Owner decision (2026-12-30): do not support a dynamic or sidecar-advertised identifier quote char; the host does not call the sidecar for `SQL_IDENTIFIER_QUOTE_CHAR`; remove the `bracket_identifiers` scanner rule and all bracket-identifier scanning. Mark this as a documented limitation, not a bug. Captured SQL is ANSI/ODBC, so the capture scenario uses `"name?column"`, not `[name?column]`.
- Needed: re-capture `prepare_marker_in_quoted_identifiers` with the updated scenario source, then remove the `PENDING_REPLAY` entry; do not change the frozen baseline by hand.
- Resolved (2026-12-31, documented limitation): `ScanRules` and the bracket-identifier scanner are removed; the host scanner, marker counter, and normalizer use the SQLGetInfo default `"` only and `[` is ordinary text; the host does not call the sidecar for `SQL_IDENTIFIER_QUOTE_CHAR`. The capture scenario source uses `"name?column"`; the frozen SQLSRV32 capture stays in `PENDING_REPLAY` until the operator re-captures it.
