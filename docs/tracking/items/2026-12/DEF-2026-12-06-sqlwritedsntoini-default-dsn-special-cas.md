---
id: DEF-2026-12-06-sqlwritedsntoini-default-dsn-special-cas
kind: def
state: resolved
status_text: resolved
title: `SQLWriteDSNToIni` `Default` DSN special case is not modeled
date: 2026-12-06
track: tooling
order: 281
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: reviewer, while reviewing `6-setup-odbcini-config`
- Observed: the SQLWriteDSNToIni reference also creates the default driver
  specification section when the data source name is `Default`;
  `OdbcIni::write_dsn` writes only the `<DSN>` section and the
  `[ODBC Data Sources]` entry.
- Expected: the SQLWriteDSNToIni reference.
- Resolved: `6-setup-dsn-ini-overrides`. `OdbcIni::write_dsn` writes the
  `Default` section with `Driver` and its values like any data source, but the
  reserved name is not listed in `[ODBC Data Sources]` and a stale listing is
  removed (Default Subkey: "it is not listed as a value under the ODBC Data
  Sources subkey"). The driver-side `DSN=DEFAULT` lookup already resolves the
  section through the ordinary `OdbcIni::resolve` path. Spec:
  `docs/test-specs/phase-6/setup-default-dsn.md`.
