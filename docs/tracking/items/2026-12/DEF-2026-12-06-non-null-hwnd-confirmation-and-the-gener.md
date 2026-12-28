---
id: DEF-2026-12-06-non-null-hwnd-confirmation-and-the-gener
kind: def
state: resolved
status_text: resolved
title: Non-null `HWND` confirmation and the generic dialog are not implemented
date: 2026-12-06
track: tooling
order: 278
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: coder, while implementing `6-setup-configdsn-headless`
- Observed: `ConfigDSN`/`ConfigDSNW` reject a non-null `HWND` with
  `ODBC_ERROR_REQUEST_FAILED`; there is no overwrite/remove confirmation and no
  masked-secret dialog.
- Expected: ADR 0005 §8 and `docs/setup-dialog-plan.md` phase 2.
- Resolved: `6-setup-configdsn-dialog` adds the schema-driven dialog model and
  Win32 adapter, provider precedence for add/configure with the decimal `HWND`,
  the host-owned overwrite/remove confirmations, and the headless
  `config_dsn_with` seam. The `.claude/rules` staleness item remains open until
  writes under `.claude/` are permitted.
