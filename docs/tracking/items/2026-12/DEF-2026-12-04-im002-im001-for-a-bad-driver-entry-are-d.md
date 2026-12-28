---
id: DEF-2026-12-04-im002-im001-for-a-bad-driver-entry-are-d
kind: def
state: resolved
status_text: resolved
title: IM002/IM001 for a bad driver entry are deferred
date: 2026-12-04
track: tooling
order: 338
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: coder, while implementing driver-level ODBCINST.INI discovery
- Observed: a missing or invalid driver entry returns `SQL_ERROR` with a stderr
  message, because environment allocation has no returned handle to carry a
  diagnostic record.
- Expected: `IM002` (data source not found) and `IM001` (driver does not
  support this function) are diagnostic records, which need a DBC or statement
  handle.
- Needed: a handle-bearing configuration failure path; depends on the same
  lifecycle change as the DSN overrides.
- Resolved: `6-config-bad-driver-diagnostic`, fixture 04253c0 / implementation
  2ddf137. A discovery failure stores an exhaustive `ConfigError`→SQLSTATE
  classification on the environment (`IM002` for a missing configuration,
  `IM001` for a present-but-unusable one); a host-only DBC is allocated and the
  four connect entrypoints report the state on it before DSN resolution or any
  request. The DM observation remains open above.
