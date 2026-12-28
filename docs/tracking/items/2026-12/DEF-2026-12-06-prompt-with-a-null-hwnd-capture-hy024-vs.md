---
id: DEF-2026-12-06-prompt-with-a-null-hwnd-capture-hy024-vs
kind: def
state: resolved
status_text: resolved (deviation)
title: PROMPT with a null HWND: capture HY024 vs reference HY092
date: 2026-12-06
track: tooling
order: 274
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: tester, while authoring `6-setup-prompt-modes`
- Observed: the installed 64-bit Windows Driver Manager returns
  `SQL_ERROR`/`HY024` ("[Microsoft][ODBC Driver Manager] Invalid argument
  value") for `SQLDriverConnect` with `SQL_DRIVER_PROMPT` and a null
  `WindowHandle`, reproducing with a complete and a DRIVER-only string. The
  SQLDriverConnect reference documents `HY092` for that case.
- Expected: `HY092` is a (DM) check that never reaches the driver, and the
  reference is authoritative over the capture, so the capture is not a host
  expectation. The `driver_connect_prompt_null_window` baseline scenario is
  dropped. Flex's driver-side rule is unchanged: a null `WindowHandle` in any
  non-NOPROMPT mode is `SQL_ERROR`/`IM008` (ADR 0005 §7), covered by host
  tests (`driver_connect_prompt_null_window_im008` and siblings).
- Needed: none. The scenario is dropped and the reference governs; no driver
  behavior change. Cite task `6-setup-prompt-modes`.
