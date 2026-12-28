---
id: DEF-2026-12-08-claude-md-replay-sidecar-path-is-relativ
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: CLAUDE.md replay `--sidecar` path is relative
date: 2026-12-08
track: docs
order: 202
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: reviewer, while running the D3 gate for `9-scroll-cursor-wire`
  (Phase 9)
- Observed: the replay command in `CLAUDE.md` passes
  `--sidecar "target\debug\flex-odbc-mock-sidecar.exe"`. The harness resolves a
  relative sidecar program against the DLL directory (`target\debug`), so the
  path becomes `target\debug\target\debug\flex-odbc-mock-sidecar.exe` and the
  replay cannot spawn the mock. An absolute path works.
- Expected: the documented command should use an absolute path (or the harness
  should resolve relative to the process CWD).
- Needed: fix the command in a separate documentation change; it predates this
  slice and is unrelated to the wire behavior.
- Resolved (2026-12-10, task `7-docs-stale-deferred-entries`): the
  2026-12-09 closeout changed the command to
  `--sidecar "$PWD\target\debug\flex-odbc-mock-sidecar.exe"`. PowerShell
  expands `$PWD` before the harness parses the command line, so the mock path
  is absolute and resolves from the repository root.
