---
id: DEF-2026-12-08-review-fallout-stale-export-counts-lists
kind: def
state: resolved
status_text: resolved
title: Review fallout: stale export counts/lists and the untested mock failure mode
date: 2026-12-08
track: odbc
order: 232
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSpecialColumns
- Found by: reviewer, while reviewing `SQLSpecialColumns`
  (`5-sql-special-columns`)
- Observed: the entrypoint is complete and the gate is green, but (1)
  `README.md` was updated to 85 exports while `docs/odbc-support.md:4`,
  `DEVELOPMENT.md:267`, `docs/conformance-matrix.md:1`, `docs/handoff.md:29`,
  and `docs/roadmap.md:11` still say 84; (2) the function/surface lists in
  `docs/conformance-matrix.md:88`, `docs/handoff.md:33`, `docs/roadmap.md:774`,
  and `DEVELOPMENT.md:125` omit `SQLSpecialColumns`; (3) the mock's
  `special-columns-fail` mode has no conformance test exercising the
  operation-reply mapping (the host path is the same code as the tested
  catalog functions).
- Resolved by `5-sql-special-columns-w` (`feat/sql-special-columns-w`): the
  wide slice performs the docs/count sweep (86 exports, 30 wide, both
  `SQLSpecialColumns` and `SQLSpecialColumnsW` in every list) and
  `sdk/abi-tests/tests/exports.rs::special_columns_w_through_the_dll` exercises
  the `special-columns-fail` mapping through the DLL. The ANSI host code path
  is unchanged.
