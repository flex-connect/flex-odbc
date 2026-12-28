---
id: DEF-2026-12-08-two-dsn-seeding-fixture-structs-restore
kind: def
state: resolved
status_text: resolved (2026-12-09, task `6-setup-fixture-drop-order`)
title: Two DSN-seeding Fixture structs restore a deleted ODBC.INI root
date: 2026-12-08
track: tooling
order: 207
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: reviewer, while reviewing `6-test-isolation-odbc-ini`
- Observed: `test-harness/tests/setup_config_dsn.rs::Fixture` declares `_config`
  before `_root_guard`, and
  `test-harness/tests/connection_driver_connect_prompt.rs::Fixture` declares
  `sidecar` before `_root_guard`. Rust drops struct fields in declaration order,
  so the shared `DriverConfigFixture` restores the prior
  `FLEX_ODBC_ODBCINI_ROOT` first, and `_root_guard` then restores the fixture's
  now-deleted `...-ini` root. The process variable is left pointing at a deleted
  key after the fixture drops. No test observes it today because every
  ODBC.INI reader either holds a live fixture or sets its own root.
- Expected: a fixture restores the environment to its value from before the
  fixture, never to a deleted intermediate root.
- Needed: none. `_root_guard` is declared before `_config` and `sidecar` in the
  two structs, the spec's "must not change" note now freezes that order, and
  `dropping_the_fixture_restores_the_odbc_ini_root` in each file asserts the
  prior `FLEX_ODBC_ODBCINI_ROOT` value is restored after the fixture drops.
