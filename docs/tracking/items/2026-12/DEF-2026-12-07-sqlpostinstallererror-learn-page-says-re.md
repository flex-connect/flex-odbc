---
id: DEF-2026-12-07-sqlpostinstallererror-learn-page-says-re
kind: def
state: resolved
status_text: resolved (G7 corrected)
title: SQLPostInstallerError: Learn page says RETCODE, SDK header declares BOOL
date: 2026-12-07
track: tooling
order: 250
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: tester, while authoring `6-setup-installer-bool`
- Observed: the Microsoft Learn page shows `RETCODE SQLPostInstallerError(DWORD,
  LPSTR)` and Returns "SQL_SUCCESS or SQL_ERROR", while
  `docs/architecture/design-review.md` G7 and the task record claimed the SDK
  `odbcinst.h` declares `BOOL SQLPostInstallerError(DWORD, LPSTR)` (TRUE
  non-zero, FALSE 0). A direct probe of the installed 64-bit `odbccp32.dll`
  through the real setup DLL settled it: code 5 returns `0` and code 24 returns
  `65535` (`0xFFFF`), i.e. `-1` as a 16-bit return. The BOOL retry-on-0 change
  regressed the ABI test `invalid_request_posts_an_installer_error`
  (`left: 1, right: 5`).
- Expected: the function is a 16-bit `RETCODE` (`SQL_SUCCESS` 0, `SQL_ERROR`
  -1); the existing `i16` + `result < 0` retry is correct and reachable. The
  reference page's `RETCODE` wording is right and design-review G7's BOOL
  premise is corrected.
- Needed: none. Task `6-setup-installer-bool` keeps `i16`/`< 0`, adds hermetic
  retry tests, and corrects the comments; see
  `docs/test-specs/phase-6/setup-installer-bool.md`.
