---
id: DEF-2026-12-06-dsn-names-accept-characters-sqlvaliddsn
kind: def
state: resolved
status_text: resolved
title: DSN names accept characters `SQLValidDSN` rejects
date: 2026-12-06
track: tooling
order: 280
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: reviewer, while reviewing `6-setup-odbcini-config`
- Observed: `setup_engine::dsn::validate_dsn_name` rejects empty, blank-only,
  leading-blank, backslash, and over-length names, but accepts `[]{}(),;?*=!@`,
  which the ConfigDSN page's `SQLValidDSN` text rejects. The phase-1a fixture
  froze the accepted set.
- Expected: the ConfigDSN reference on `lpszAttributes` and `SQLValidDSN`.
- Resolved: `6-setup-configdsn-headless` extends the helper with
  `DsnError::InvalidCharacter` in the frozen check order, so the ConfigDSN
  character set is rejected. The name rule stays limited to the DSN name;
  schema-typed values may contain commas and semicolons.
