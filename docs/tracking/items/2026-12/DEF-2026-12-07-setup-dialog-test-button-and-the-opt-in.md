---
id: DEF-2026-12-07-setup-dialog-test-button-and-the-opt-in
kind: def
state: resolved
status_text: resolved
title: Setup dialog Test button and the opt-in DM smoke are implemented
date: 2026-12-07
track: tooling
order: 251
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while implementing `6-setup-test-button`
- Observed: the generic dialog now has an inline Test (one environment ->
  connect `NOPROMPT` -> free, freeing the DBC then the ENV on success, a
  connect failure, and a discovery/spawn failure), every provider request the
  host sends carries `flags.test = true`, and `scripts/test-dm.ps1` is the
  opt-in 64-bit `odbcad32.exe` smoke.
- Expected: ADR 0005 §4 and `docs/setup-dialog-plan.md` phase 4; Test spawns
  and reaps exactly one child, an invalid value spawns nothing, and opening
  the dialog spawns no sidecar.
- Needed: none for the contract. The `test-dm.ps1` human add/Test/remove smoke
  was not run in this task because it opens an interactive window; run it on a
  provisioned 64-bit machine. Database/schema enumeration was tracked
  separately (the 2026-12-05 entry, resolved 2026-12-15).
