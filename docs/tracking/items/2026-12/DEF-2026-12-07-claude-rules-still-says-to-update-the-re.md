---
id: DEF-2026-12-07-claude-rules-still-says-to-update-the-re
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules` still says to update the removed `EXPORTED`
date: 2026-12-07
track: cross-cutting
order: 258
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, while landing `5-export-check-bidirectional` (F7)
- Observed: `.claude/rules/odbc-behavior.md` ends its add-an-entrypoint
  instruction with "update `sdk/abi-tests`'s `EXPORTED`, `scripts/test.ps1`,
  and the docs". The private `EXPORTED` array was removed; an entrypoint now
  adds one line to `sdk/abi-tests/exported-symbols.txt`, which the ABI test and
  `scripts/test.ps1` both read. The rule file also carries the older
  supported-id/export-count staleness.
- Expected: the rule file names the shared list, not the removed array.
- Needed: apply the update when writes under `.claude/` are permitted. No code
  change.
