---
id: DEF-2026-12-05-configdriver-file-dsns-and-save-password
kind: def
state: resolved
status_text: resolved except ConfigDriver (save-password: ADR 0013; file DSNs/SAVEFILE: ADR 0014)
title: ConfigDriver, file DSNs, and save-password are out of v1
date: 2026-12-05
track: tooling
order: 316
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while designing the setup dialog
- Observed: v1 covers `ConfigDSN`/`ConfigDSNW` add/configure/remove and
  `SQLDriverConnect` prompting only.
- Expected: driver installation, `FILEDSN`/`SAVEFILE`/file DSNs, and secret
  persistence are separate surfaces.
- Resolved (2026-12-11): ADR 0013 decides save-password and every DSN secret
  store out of scope in v1 (no save-password, no DSN secret, no protected
  credential store). ADR 0014 decides file DSNs and `SAVEFILE`: the Driver
  Manager resolves `FILEDSN` and writes the `.dsn` on `SAVEFILE`, `odbccp32`
  owns file-DSN create/read/write, the host reads and writes no `.dsn`, and
  `SAVEFILE` keeps secret keywords out of `OutConnectionString`. The
  `SAVEFILE` omission itself is tracked by the 2026-12-11 entry above.
- Needed: decide `ConfigDriver` in its own ADR. Save-password needs no further
  design unless a named consumer appears (ADR 0013 decision 4).
