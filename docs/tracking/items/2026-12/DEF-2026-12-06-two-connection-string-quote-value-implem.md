---
id: DEF-2026-12-06-two-connection-string-quote-value-implem
kind: def
state: resolved
status_text: resolved
title: Two connection-string `quote_value` implementations
date: 2026-12-06
track: tooling
order: 277
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: coder, while implementing `6-setup-schema-dsn`
- Observed: `sdk/src/setup_engine/dsn.rs` adds `quote_value` with the same
  brace/`}}` rule as the existing `sdk/src/odbc/ffi/strings.rs::quote_value`;
  the slice was kept to new files so it did not edit a shared ODBC module.
- Expected: one quoting rule for connection-string rendering.
- Resolved: `6-setup-dsn-resolution` widens the rule to the reference grammar's
  full brace set and makes `odbc::ffi::strings::quote_value` delegate to
  `setup_engine::dsn::quote_value`, with the FFI-helper test pinning it.
