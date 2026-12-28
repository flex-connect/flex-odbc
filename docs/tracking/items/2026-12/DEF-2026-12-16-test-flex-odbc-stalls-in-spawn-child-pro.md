---
id: DEF-2026-12-16-test-flex-odbc-stalls-in-spawn-child-pro
kind: def
state: resolved
status_text: resolved (2026-12-16, PR #736)
title: `test-flex-odbc` stalls in `spawn_child_probe` under the parallel gate
date: 2026-12-16
track: tooling
order: 78
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: task-coder, while implementing `fix-test-gate-timeout-and-reaping`
- Observed: the 4-way parallel `test.ps1` gate stalled in
  `platform::tests::spawn_child_probe` for `test-flex-odbc`
  (`cargo test -p flex-odbc`) until the new 900 s per-job bound killed it. The
  same suite passes isolated (29 s) and in `gate.ps1 -Sequential`. Pre-existing
  and unrelated to the timeout/reaping diff.
- Cause: the probe child inherited the gate job's stdin pipe, and the probe's
  file-identity check called `GetFileInformationByHandle` on it, which blocks
  in `NtQueryVolumeInformationFile` for a pipe whose peer never answers.
- Fixed: `file_identity` reports no identity for a non-disk handle, and the
  probe wait is bounded and names the probe. The launch-mode host now also
  gives a launched child a host-owned stdin pipe instead of inheriting one.
