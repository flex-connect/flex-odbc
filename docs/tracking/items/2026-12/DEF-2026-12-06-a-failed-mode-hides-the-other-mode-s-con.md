---
id: DEF-2026-12-06-a-failed-mode-hides-the-other-mode-s-con
kind: def
state: resolved
status_text: resolved
title: A failed mode hides the other mode's conformance log
date: 2026-12-06
track: ci
order: 310
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: ci
- Found by: reviewer, while restructuring the sample conformance CI jobs
- Observed: in each sample job's conformance step the non-zero-exit `throw`
  sits inside the log-printing loop, so when one mode fails the other mode's
  log and its `replay against:` line are not printed.
- Expected: every mode's log should be printed before the step fails, so one
  failing mode does not hide the other's output.
- Resolution: the DLL-only step prints every wave's log first and runs all
  exit checks afterwards, so one failing wave cannot hide the other's output.
