---
id: FFI011-unaligned-app-pointer-writes
kind: grooming
state: resolved
status_text: resolved (2026-12-31, task FFI011-unaligned-app-pointer-writes, PR #1174)
title: unaligned app-pointer UB in diagnostics, descriptor, fetch, exec, and strings writes
date: 2026-12-27
track: ffi
priority: low
effort: L
rationale: unaligned app-pointer UB in diagnostics, descriptor, fetch, exec, and strings writes
evidence: Unaligned app-pointer UB: `diagnostics.rs` `.as_mut()` writes, direct derefs in `statement/descriptor.rs`, `statement/fetch.rs`, `statement/exec.rs`, `strings.rs`, plus Grok sites in `complete_async.rs`, `result_set.rs`, and `convert/parameter`.
action: replace unaligned app-pointer writes and derefs with aligned copies (`write_unaligned`/`read_unaligned`)
source: docs/ffi/agreed-findings.md
plan: PT-18
updated: 2027-01-01
---

- Evidence: Unaligned app-pointer UB: `diagnostics.rs` `.as_mut()` writes, direct derefs in `statement/descriptor.rs`, `statement/fetch.rs`, `statement/exec.rs`, `strings.rs`, plus Grok sites in `complete_async.rs`, `result_set.rs`, and `convert/parameter`.
- Status: resolved
- PR: #1174
- Resolved (2026-12-31, task FFI011-unaligned-app-pointer-writes, PR #1174): typed derefs of application pointers
  now use `write_unaligned`/`read_unaligned`, and slice copies use byte
  `copy_nonoverlapping` into an aligned `Vec`. Zero-length copies are skipped
  because `copy_nonoverlapping` still requires alignment. Files:
  `sdk/src/odbc/ffi/diagnostics.rs`, `statement/descriptor.rs`,
  `statement/fetch.rs`, `statement/exec.rs`, `strings.rs`,
  `complete_async.rs`, `sdk/src/odbc/result_set.rs` (including `bind_offset`),
  `sdk/src/odbc/convert/parameter/{mod,character,binary,array}.rs`,
  `sdk/src/odbc/stmt/fetch.rs` (rows-fetched and row-status),
  `statement/bulk.rs`, `allocation.rs`, `trace.rs`, `common.rs`,
  `connection.rs` (SQLGetInfo length, SQLNativeSqlW), and
  `statement/attributes.rs` (SQLGetCursorName(W)). Tests:
  `diag_field_header_fields_tolerate_unaligned_app_pointers`,
  `describe_col_col_attribute_and_row_count_tolerate_unaligned_outputs`,
  `param_data_writes_an_unaligned_value_token`,
  `get_data_length_or_indicator_tolerates_an_unaligned_pointer`,
  `complete_async_writes_an_unaligned_return_code`,
  `length_pointer_and_wide_nts_tolerate_unaligned_app_pointers`,
  `integer_and_timestamp_reads_tolerate_unaligned_app_pointers`,
  `character_and_binary_bytes_tolerate_unaligned_app_pointers`,
  `bind_offset_reads_an_unaligned_cell`,
  `alloc_handle_writes_an_unaligned_output`,
  `get_cursor_name_writes_an_unaligned_length`,
  `num_params_writes_an_unaligned_parameter_count`,
  `fetch_writes_unaligned_rows_fetched_and_row_status`,
  `wide_output_with_no_copied_units_tolerates_an_unaligned_destination`.
