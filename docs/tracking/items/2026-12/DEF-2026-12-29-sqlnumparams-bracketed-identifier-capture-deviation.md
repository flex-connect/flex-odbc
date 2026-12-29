---
id: DEF-2026-12-29-sqlnumparams-bracketed-identifier-capture-deviation
kind: def
state: deferred
status_text: open
title: SQLNumParams replay scenario prepare_marker_in_quoted_identifiers is a SQLSRV32 bracketed-identifier capture deviation
date: 2026-12-29
track: odbc
order: 1
priority: medium
effort: S
rationale: SQLSRV32 treats the `?` inside `[name?column]` as identifier text and reports 0 markers; ADR 0043 decision 3 makes `[` ordinary text for every profile, so the host reports 1.
evidence: `test-harness/src/function_baseline_replay/policy.rs`, `test-data/expected/function-baselines.json`, `docs/adr/0043-dialect-neutral-sql-normalizer.md` decision 3
action: Keep the scenario in PENDING_REPLAY until the capture is re-recorded or the owner decides the bracketed-identifier marker rule; do not change the frozen baseline.
summary: SQLSRV32 treats the `?` inside `[name?column]` as identifier text and reports 0 markers; ADR 0043 decision 3 makes `[` ordinary text for every profile, so the host reports 1. The frozen baseline is unchanged; the scenario is in PENDING_REPLAY.
source: docs/architecture/agreed-findings.md
updated: 2026-12-29
---

- Function: SQLNumParams
- Found by: task-coder, while implementing F32 (ADR 0043).
- Observed: the SQLSRV32 capture for `prepare_marker_in_quoted_identifiers` reports 0 markers for a `?` inside a bracketed identifier (`[name?column]`); the host now counts 1 because ADR 0043 decision 3 makes `[` ordinary text for every profile.
- Expected: the reference says `SQLNumParams` reports the number of parameter markers in the prepared statement; a `?` inside a bracketed identifier is identifier text under SQL Server, but the dialect-neutral normalizer treats `[` as ordinary text. The capture contradicts the owner decision.
- Needed: keep the scenario in `PENDING_REPLAY` (`test-harness/src/function_baseline_replay/policy.rs`) until the capture is re-recorded or the owner decides the bracketed-identifier marker rule; do not change the frozen baseline.
