---
id: ARC026-ansi-truncation-reencode
kind: issue
state: resolved
status_text: resolved (2026-12-29, task F26, PR #1083)
title: ANSI whole-character truncation re-encodes the growing prefix per character (O(n²)) on sidecar-controlled descriptor text
date: 2026-12-27
track: architecture
priority: medium
effort: L
rationale: ANSI whole-character truncation re-encodes the growing prefix per character (O(n²)) on sidecar-controlled descriptor text
evidence: `sdk/src/odbc/ffi/strings.rs`
action: replace the prefix-clone loop in both helpers with the per-character accumulate loop already used by `write_output_string_whole_chars_short` (encode each character once into a `Vec<u8>` until `capacity`), or encode the full string once and truncate at the last character boundary that fits. Add a unit test with a long multi-byte source and a large buffer.
source: docs/architecture/agreed-findings.md
plan: PT-18
updated: 2026-12-31
---

- Evidence:
  - `sdk/src/odbc/ffi/strings.rs:252-266` (`write_output_string_whole_chars`):
    per character, `prefix.clone()` then `encode_ansi(&candidate)` over the
    growing prefix.
  - `sdk/src/odbc/ffi/strings.rs:364-378` (`write_desc_rec_name`): the same
    prefix-clone + re-encode loop.
  - Callers: `sdk/src/odbc/ffi/statement/descriptor.rs:456-466` (ANSI
    `SQLGetDescField` character fields) and `sdk/src/odbc/ffi/catalog.rs:204`
    (`SQLGetDescRec` name).
  - Source strings: `sdk/src/odbc/descriptor/record.rs:364-385`
    (`column.name`, `detail.type_name`, `detail.local_type_name`,
    `detail.table_name`, `detail.base_column_name`, `detail.schema_name`,
    `detail.catalog_name`) — sidecar `Column`/`ColumnDetail` values with no
    read-side length bound. `MAX_IDENTIFIER_LEN = 128`
    (`sdk/src/odbc/descriptor/mod.rs:68`) is enforced only on `SQLSetDescField`
    (`descriptor/mod.rs:1113`), not on materialization.
- Problem: a sidecar reply can carry a large `Column.name`/`type_name` (the
  only cap is `MAX_MESSAGE_SIZE`, 64 MiB). An application that calls
  `SQLGetDescField`/`SQLGetDescRec` with a large `BufferLength` makes the host
  re-encode the growing prefix once per character: O(n²) `WideCharToMultiByte`
  work and allocations. A 64 KiB name with a 64 KiB buffer is ~4 billion
  character operations; a 1 MiB name is ~10¹². The host hangs on a reply it
  accepted as valid.
- Spread checked: `write_output_string_whole_chars_short`
  (`strings.rs:288-328`) encodes each character once (O(n) calls, no prefix
  clone); `write_desc_rec_name_wide` (`:402-440`), `write_wide_output_string`
  (`:449-492`), `write_wide_output_string_bytes_whole_units` (`:506+`),
  `write_output_string` (`:215-224`), and `write_bytes` (`:180-213`) are O(n).
  Only the two ANSI whole-character helpers are quadratic.
- Smallest fix: replace the prefix-clone loop in both helpers with the
  per-character accumulate loop already used by
  `write_output_string_whole_chars_short` (encode each character once into a
  `Vec<u8>` until `capacity`), or encode the full string once and truncate at
  the last character boundary that fits. Add a unit test with a long
  multi-byte source and a large buffer.
- Scope: one PR in `sdk/src/odbc/ffi/strings.rs` plus the unit test.
- Classification: judgment call (no explicit rule against O(n²), but the host
  must not perform unbounded work on a sidecar reply; CLAUDE.md's
  "validate lengths before allocating" and the adversarial-input lens).
- Counter-round: accepted (medium).
- Status: open (medium).
- PR: #1083
- Resolved (2026-12-29, task F26): both helpers now use the shared `encode_whole_char_prefix` scan (each character encoded once, O(n)); the unit test `whole_char_writers_scan_long_multibyte_sources` covers long multi-byte sources.
