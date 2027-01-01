//! Red contract tests for the large-file-splits spec
//! (`docs/test-specs/phase-11/large-file-splits.md`).
//!
//! These read the repository tree directly. They fail on the pre-split tree and
//! pass once the coder splits the ABI tests, the mock sidecar,
//! `convert/parameter`, and `descriptor` into the required layout.

#![allow(clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const STATEMENT_TEST_COUNT: usize = 90;
const CATALOG_TEST_COUNT: usize = 27;

// DP020-large-files-agent-tooling (Phase 11 narrowed scope): catalog ABI test split by function.
const CATALOG_SPLIT: [(&str, &[&str]); 11] = [
    (
        "catalog_statistics.rs",
        &["statistics_through_the_dll", "statistics_w_through_the_dll"],
    ),
    (
        "catalog_special_columns.rs",
        &[
            "special_columns_through_the_dll",
            "special_columns_w_through_the_dll",
        ],
    ),
    (
        "catalog_procedures.rs",
        &["procedures_through_the_dll", "procedures_w_through_the_dll"],
    ),
    (
        "catalog_procedure_columns.rs",
        &[
            "procedure_columns_through_the_dll",
            "procedure_columns_w_through_the_dll",
        ],
    ),
    (
        "catalog_table_privileges.rs",
        &[
            "table_privileges_through_the_dll",
            "table_privileges_w_through_the_dll",
        ],
    ),
    (
        "catalog_column_privileges.rs",
        &[
            "column_privileges_through_the_dll",
            "column_privileges_w_through_the_dll",
        ],
    ),
    (
        "catalog_tables.rs",
        &[
            "tables_through_the_dll",
            "tables_w_through_the_dll",
            "tables_metadata_id_true_table_type_unaffected",
            "tables_metadata_id_true_all_catalogs_literal",
        ],
    ),
    (
        "catalog_columns.rs",
        &["columns_through_the_dll", "columns_w_through_the_dll"],
    ),
    (
        "catalog_primary_keys.rs",
        &[
            "primary_keys_through_the_dll",
            "primary_keys_w_through_the_dll",
        ],
    ),
    (
        "catalog_foreign_keys.rs",
        &["foreign_keys_w_through_the_dll"],
    ),
    (
        "catalog_metadata_id.rs",
        &[
            "metadata_id_scope_inherit_and_override_in_catalog",
            "wide_metadata_id_true_identifier_semantics",
        ],
    ),
];

const CATALOG_TYPE_INFO_TESTS: [&str; 4] = [
    "get_type_info_through_the_dll",
    "get_type_info_w_through_the_dll",
    "get_type_info_sidecar_through_the_dll",
    "get_type_info_w_sidecar_modes_through_the_dll",
];

// DP020-large-files-agent-tooling: descriptor tests move under descriptor/tests/.
const DESCRIPTOR_TEST_SUBMODULES: [&str; 6] = [
    "materialize",
    "bindings",
    "fields",
    "header",
    "copy",
    "records",
];

const DESCRIPTOR_MODULE_LINE_LIMIT: usize = 3000;

const DESCRIPTOR_TEST_NAMES: [&str; 109] = [
    "implicit_descriptors_carry_their_kind_and_statement_parent",
    "an_explicit_descriptor_has_no_role_until_it_is_bound",
    "records_are_addressed_by_one_based_column_number",
    "materializing_replaces_records_with_one_per_column",
    "integer_attributes_match_the_capture",
    "varchar_is_unsigned_and_searchable",
    "wide_character_octet_length_doubles_and_prefix_is_n",
    "decimal_includes_sign_and_decimal_point_in_octet_and_display",
    "timestamp_reports_the_datetime_family_and_fractional_precision",
    "odbc2_datetime_identifiers_report_the_datetime_metadata",
    "ird_reports_the_derived_datetime_interval_code",
    "bit_is_treated_as_exact_numeric",
    "approximate_numeric_uses_bit_precision_and_decimal_column_precision",
    "nullable_and_unnamed_follow_the_column",
    "nullability_carries_the_wire_tri_state_with_the_legacy_fallback",
    "materialize_rejects_a_malformed_nullability_without_touching_records",
    "materialize_stores_supplied_detail_values_verbatim",
    "absent_detail_reproduces_every_fallback",
    "local_type_name_falls_back_to_supplied_type_name_then_type_name_of_type_code",
    "supplied_type_name_overrides_guid_and_timestamp",
    "empty_string_detail_is_not_absent",
    "malformed_detail_values_are_rejected_without_touching_records",
    "absent_detail_equals_present_detail_with_every_field_absent",
    "base_table_name_feeds_both_table_name_fields",
    "unknown_field_identifiers_have_no_value",
    "bindings_live_in_the_descriptor_records_and_replace_by_column",
    "unbind_column_resets_the_count_only_for_the_count_record",
    "indicator_only_binding_is_effective_and_grows_the_count",
    "unbind_column_trims_trailing_records_but_keeps_indicator_only_columns",
    "effective_column_binding_returns_none_only_without_binding_state",
    "record_overrides_synthesize_the_fetch_binding_and_separate_lengths",
    "bind_column_rejects_an_index_above_the_host_cap",
    "parameter_bindings_live_in_the_apd_records_and_reset_by_number",
    "bind_parameter_rejects_a_parameter_number_above_the_host_cap",
    "numeric_struct_source_precision_and_scale_come_from_the_apd",
    "materializing_metadata_records_clears_application_bindings",
    "rows_processed_pointer_defaults_to_null_for_implementation_descriptors",
    "ipd_rows_processed_pointer_ignores_rec_number_zero",
    "bind_type_header_defaults_and_round_trips",
    "bind_offset_ptr_header_defaults_and_round_trips",
    "set_stmt_attr_and_desc_field_share_the_bind_header",
    "array_size_header_defaults_and_round_trips",
    "header_snapshot_reads_the_three_fetch_fields",
    "ird_pointer_headers_default_to_null_and_round_trip",
    "set_stmt_attr_and_desc_field_share_the_block_headers",
    "array_size_rejects_values_above_the_host_cap",
    "header_and_record_writes_round_trip",
    "writable_record_numeric_fields_round_trip_on_every_application_descriptor",
    "ipd_parameter_type_and_unnamed_round_trip",
    "parameter_type_and_unnamed_are_rejected_on_non_ipd_descriptors",
    "ipd_unnamed_named_is_invalid_attribute",
    "implementation_row_rejects_every_writable_record_field",
    "writable_record_fields_use_the_shared_integer_set_path",
    "datetime_interval_code_override_wins_over_the_derived_code",
    "record_zero_is_an_invalid_index_for_a_record_field",
    "read_only_and_implementation_row_fields_are_rejected",
    "ipd_name_is_writable_and_reads_back",
    "name_field_validity_outranks_the_identifier_length",
    "data_ptr_check_accepts_default_and_consistent_records",
    "data_ptr_check_uses_the_fixed_type_size_of_an_ard_binding",
    "data_ptr_check_rejects_inconsistent_type_and_length",
    "data_ptr_write_runs_the_check_on_the_shared_set_path",
    "copy_replaces_the_target_fields_but_keeps_its_allocation_type",
    "copying_an_ard_binding_into_an_apd_exposes_the_ard_fields",
    "copying_an_ard_binding_into_an_apd_materializes_an_executable_parameter",
    "copying_an_ard_binding_with_a_null_indicator_materializes_nothing",
    "copying_an_ard_binding_onto_a_bound_apd_retains_the_sql_side",
    "copying_an_ard_fixed_binding_with_zero_buffer_length_succeeds",
    "copying_an_apd_data_ptr_record_into_an_ipd_is_inconsistent",
    "copying_a_consistent_cross_kind_data_ptr_record_succeeds",
    "copying_a_record_without_a_data_ptr_runs_no_check",
    "copying_a_data_ptr_record_with_a_mismatched_length_is_inconsistent",
    "get_desc_rec_length_is_octet_length_on_every_descriptor_type",
    "get_desc_rec_type_defaults_and_datetime_subtypes",
    "get_desc_rec_datetime_subtype_maps_date_and_time",
    "set_desc_rec_writes_the_record_fields_and_grows_the_count",
    "set_desc_rec_stores_numeric_precision_and_scale",
    "set_desc_rec_null_data_ptr_unbinds_and_drops_the_count",
    "set_desc_rec_accepts_a_consistent_fixed_length_record",
    "set_desc_rec_rejects_inconsistent_type_and_length",
    "set_desc_rec_checks_the_datetime_interval_code_bullet",
    "set_desc_rec_checks_the_numeric_precision_scale_bullet",
    "set_desc_rec_checks_the_seconds_precision_bullet",
    "data_ptr_record_check_applies_the_datetime_and_precision_bullets",
    "ipd_reports_column_size_and_decimal_digits_for_mapped_types",
    "apd_binding_does_not_map_column_size_or_decimal_digits",
    "ipd_binding_consistency_check_uses_the_mapped_precision_and_scale",
    "set_desc_rec_accepts_verbose_datetime_and_interval_type_codes",
    "set_desc_rec_stores_and_derives_datetime_and_interval_subtypes",
    "set_field_type_distinguishes_verbose_interval_from_concise_time",
    "data_ptr_check_treats_concise_time_as_fixed_size",
    "set_desc_rec_ignores_subtype_for_a_non_datetime_type",
    "set_desc_rec_checks_ipd_records_and_does_not_store_data_ptr",
    "set_desc_rec_ipd_verbose_datetime_fixed_length_uses_the_concise_type",
    "set_desc_rec_clears_datetime_interval_code_on_a_non_datetime_rewrite",
    "set_desc_rec_record_zero_on_an_implicit_apd_is_rejected_for_every_pointer_set",
    "set_desc_rec_rejects_negative_implicit_and_ird_records",
    "bookmark_record_shape_follows_the_use_bookmarks_mode",
    "bookmark_record_does_not_change_the_descriptor_count",
    "ard_bookmark_record_reflects_the_bind_col_binding",
    "clear_bindings_keeps_the_bookmark_record_and_its_binding",
    "bookmark_record_zero_type_distinguishes_verbose_interval_from_concise_time",
    "ard_bookmark_record_zero_data_ptr_written_while_off_is_stored_but_inactive",
    "ird_bookmark_record_write_is_rejected",
    "explicit_descriptor_accepts_a_bookmark_record_while_apd_and_ipd_reject_it",
    "set_field_type_rejects_concise_datetime_and_interval_types",
    "set_field_type_change_clears_data_ptr",
    "set_field_type_change_clears_bookmark_data_ptr",
    "datetime_interval_code_write_rederives_concise_type_for_datetime_and_interval_records",
];

// DP020-large-files-agent-tooling: parameter tests move under parameter/tests/.
const PARAMETER_TEST_SUBMODULES: [&str; 11] = [
    "character",
    "numeric",
    "binary",
    "interval",
    "output",
    "data_at_execution",
    "pairs",
    "guid",
    "temporal",
    "odbc2",
    "diagnostics",
];

const PARAMETER_MODULE_LINE_LIMIT: usize = 3000;

const PARAMETER_TEST_NAMES: [&str; 118] = [
    "text_is_parsed_for_integer_and_bit_targets",
    "conversion_states_follow_the_reference_tables",
    "a_null_indicator_becomes_a_null_cell",
    "a_null_indicator_reads_character_text_to_its_terminator",
    "a_null_indicator_reads_a_fixed_c_value_at_its_type_size",
    "integer_bindings_are_range_checked",
    "tinyint_parameter_accepts_the_reference_range",
    "unsigned_bindings_use_the_full_range",
    "fixed_and_text_timestamp_forms_round_trip_through_text_targets",
    "unsupported_c_types_and_data_at_execution_are_unimplemented",
    "numeric_struct_decodes_the_little_endian_magnitude",
    "numeric_struct_ignores_its_precision_and_scale_bytes",
    "numeric_struct_sign_zero_is_negative",
    "numeric_struct_zero_magnitude_is_zero",
    "numeric_struct_rejects_a_magnitude_beyond_i128",
    "numeric_struct_uses_the_apd_scale",
    "numeric_struct_reads_nineteen_bytes_whatever_the_indicator",
    "numeric_struct_decodes_assembled_data_at_execution_bytes",
    "decimal_bindings_apply_the_scale_and_precision",
    "aggregate_parameter_size_is_capped_before_the_frame",
    "the_parameter_budget_subtracts_the_request_reserve",
    "character_decimal_text_converts_at_the_bound_precision_and_scale",
    "character_decimal_text_states_follow_the_character_table",
    "numeric_exponent_cap_covers_the_parameter_size_bound",
    "character_timestamp_text_accepts_the_reference_literals",
    "character_timestamp_text_error_states_follow_the_character_table",
    "an_absent_output_record_writes_null_data_and_leaves_the_buffer_untouched",
    "a_both_null_output_binding_is_discarded_without_writing",
    "an_output_binding_with_a_null_indicator_writes_the_value_without_an_indicator",
    "a_null_output_cell_with_a_null_indicator_is_22002",
    "an_absent_output_record_with_a_null_indicator_is_22002",
    "a_malformed_output_cell_is_a_protocol_error",
    "an_output_binding_with_an_odbc2_numeric_c_type_writes_the_signed_layout",
    "sql_c_default_resolves_to_the_bound_sql_type_default_c_type",
    "output_write_back_gate_defers_to_the_sql_to_c_matrix",
    "sqlsetpos_bound_column_numeric_uses_ard_precision_and_scale",
    "data_at_execution_numbers_follow_the_indicator",
    "assembled_data_at_execution_values_materialize_without_reading_the_binding",
    "validation_skips_data_at_execution_bindings",
    "binary_values_convert_to_binary_character_and_fixed_targets",
    "binary_length_states_follow_the_binary_table",
    "binary_sql_length_pins_the_driver_defined_layouts",
    "temporal_structures_convert_across_the_temporal_and_character_targets",
    "character_text_converts_to_date_and_time_targets",
    "approximate_values_convert_to_decimal_targets",
    "character_binary_is_a_known_pair",
    "character_hex_pairs_convert_to_binary",
    "character_hex_varbinary_and_longvarbinary_share_the_row",
    "character_hex_pairs_accept_lowercase",
    "character_hex_pairs_drop_an_odd_trailing_unit",
    "character_hex_pairs_ignore_the_nts_terminator",
    "character_hex_pairs_use_the_explicit_length",
    "character_hex_empty_and_one_unit_are_empty_binary",
    "character_hex_column_size_is_a_hard_limit",
    "character_hex_non_hexadecimal_is_22018",
    "character_hex_non_ascii_byte_is_22018",
    "character_hex_over_length_precedes_validity",
    "wide_character_hex_pairs_convert_like_ansi",
    "wide_character_hex_non_ascii_unit_is_22018",
    "wide_character_hex_pairs_use_the_utf16_unit_count",
    "wide_parameter_rejects_lone_surrogate",
    "wide_data_at_execution_rejects_lone_surrogate",
    "wide_parameter_decodes_a_valid_surrogate_pair",
    "character_hex_null_data_is_a_null_parameter",
    "character_hex_default_param_is_07s01",
    "character_hex_target_guid_is_07006",
    "character_interval_target_converts_the_literal",
    "character_interval_literal_converts_to_all_thirteen_targets",
    "character_interval_literal_requires_the_full_form_and_uppercase_keyword",
    "character_interval_literal_sign_is_outside_the_quotes",
    "character_interval_literal_implied_precision_overflow_is_22018",
    "character_interval_literal_declared_precision_overflow_is_22015",
    "character_interval_literal_fits_the_target_precision",
    "character_interval_literal_calendar_trailing_field_is_22018",
    "wide_character_interval_literal_converts_like_ansi",
    "character_interval_null_data_is_a_null_parameter",
    "character_interval_column_size_is_not_a_conversion_bound",
    "undefined_and_deferred_pairs_follow_the_family_check",
    "interval_and_guid_family_boundaries_follow_the_tables",
    "interval_character_lengths_follow_the_type",
    "interval_wide_character_counts_characters",
    "interval_negative_character_reserves_the_sign",
    "interval_single_field_to_exact_numeric",
    "interval_single_field_whole_digit_truncation_is_22003",
    "interval_single_field_fraction_to_integer_succeeds",
    "interval_multi_field_to_exact_numeric_is_07006",
    "interval_same_class_target_succeeds",
    "interval_field_truncation_is_22015",
    "interval_leading_precision_overflow_is_22015",
    "interval_seconds_precision_truncation_is_22015",
    "interval_cross_class_target_is_07006",
    "interval_approximate_target_is_07006",
    "interval_bit_binary_temporal_guid_targets_are_07006",
    "interval_ignores_indicator_and_buffer_length",
    "interval_null_data_is_null",
    "interval_default_param_is_07s01",
    "interval_data_at_execution_pair_check",
    "guid_struct_reorders_to_canonical",
    "guid_struct_renders_canonical_uppercase_text",
    "guid_character_target_36_succeeds",
    "guid_character_target_35_is_22001",
    "guid_character_target_zero_is_22001",
    "guid_wide_character_target_counts_characters",
    "guid_input_ignores_indicator_and_buffer_length",
    "guid_null_data_is_a_null_parameter",
    "guid_default_param_is_07s01",
    "guid_undefined_target_is_07006",
    "bit_to_interval_is_undefined",
    "leap_second_bounds_follow_the_gregorian_calendar",
    "odbc2_numeric_c_types_convert_like_the_3x_signed_aliases",
    "odbc2_numeric_c_ids_follow_the_c_to_sql_numeric_rows",
    "odbc2_numeric_c_ids_read_by_argument_position",
    "odbc2_numeric_c_ids_decode_data_at_execution_and_indicator_modes",
    "conversion_diagnostics_do_not_echo_the_bound_text",
    "conversion_diagnostics_do_not_echo_the_bound_double",
    "conversion_diagnostics_do_not_echo_the_bound_bit_or_binary_text",
    "integer_and_timestamp_reads_tolerate_unaligned_app_pointers",
    "character_and_binary_bytes_tolerate_unaligned_app_pointers",
];

// DP020-large-files-agent-tooling: test-harness/src/lib.rs splits into harness submodules.
const HARNESS_SUBMODULES: [&str; 8] = [
    "connection",
    "sidecar",
    "buffers",
    "driver_api",
    "library_driver",
    "dll_driver",
    "helpers",
    "run",
];

const HARNESS_MODULE_LINE_LIMIT: usize = 3000;

const HARNESS_PUBLIC_MODULES: [&str; 10] = [
    "dm",
    "function_baseline_replay",
    "function_baselines",
    "grpc_conformance",
    "parameter_baseline_replay",
    "parameter_baselines",
    "query_baseline_replay",
    "query_baselines",
    "setup_sql",
    "back_compat",
];

const HARNESS_PUBLIC_ITEMS: [&str; 124] = [
    "DllTrustRootsGuard",
    "SQL_NTS_LEN",
    "SQL_DIAG_NUMBER",
    "SQL_DIAG_CURSOR_ROW_COUNT",
    "target_dir",
    "SIDECAR_COMMANDS_ENV",
    "SAMPLE_DATA_ENV",
    "parse_sidecar_commands",
    "configured_sidecar_commands",
    "DEFAULT_LIFECYCLE_CONNECTION_STRING",
    "DEFAULT_REPLAY_CONNECTION_STRING",
    "DEFAULT_QUERIES_CONNECTION_STRING",
    "DEFAULT_PARAMETERS_CONNECTION_STRING",
    "ConnectionStrings",
    "ConnectionInputs",
    "UserDsnSeed",
    "ResolvedConnections",
    "parse_dsn_key",
    "BASELINE_DIR_ENV",
    "BaselinePaths",
    "baseline_dir_from_env",
    "validate_baseline_dir",
    "parse_sidecar_env",
    "connection_inputs_from_env",
    "resolve_connections",
    "is_bundled_mock_sidecar",
    "UserDsnFixture",
    "SidecarConfig",
    "Expectations",
    "LifecycleConfig",
    "FilterKind",
    "FilterArg",
    "BoundValue",
    "FetchBookmarkSource",
    "ExtendedFetchOutcome",
    "ParameterValuePointer",
    "DriverApi",
    "LibraryDriver",
    "DllDriver",
    "DriverMode",
    "run_commands",
    "alloc_handle",
    "alloc_env",
    "alloc_connect",
    "set_env_attr",
    "set_connect_attr",
    "get_diag_field",
    "get_diag_cursor_row_count",
    "driver_connect",
    "connect",
    "disconnect",
    "prepare",
    "exec_direct",
    "execute",
    "more_results",
    "param_data",
    "put_data",
    "bind_parameter",
    "get_stmt_attr_handle",
    "set_stmt_attr_handle",
    "get_desc_field_numeric",
    "get_desc_field_pointer",
    "get_desc_field_character",
    "get_desc_field_numeric_w",
    "get_desc_field_pointer_w",
    "get_desc_field_character_w",
    "get_desc_rec",
    "get_desc_rec_w",
    "exec_direct_w",
    "set_desc_field_numeric",
    "set_desc_field_pointer",
    "set_desc_field_character",
    "set_desc_rec",
    "copy_desc",
    "set_desc_field_numeric_w",
    "set_desc_field_pointer_w",
    "set_desc_field_character_w",
    "num_params",
    "describe_param",
    "fetch",
    "fetch_scroll",
    "extended_fetch",
    "set_stmt_attr",
    "num_result_cols",
    "num_result_cols_null_output",
    "describe_col",
    "col_attribute_numeric",
    "col_attribute_character",
    "col_attribute_character_w",
    "row_count",
    "get_type_info",
    "tables",
    "columns",
    "primary_keys",
    "statistics",
    "special_columns",
    "procedures",
    "procedure_columns",
    "table_privileges",
    "column_privileges",
    "foreign_keys",
    "get_info",
    "get_functions",
    "get_data",
    "get_data_bytes",
    "free_stmt",
    "close_cursor",
    "set_cursor_name",
    "set_cursor_name_w",
    "get_cursor_name",
    "get_cursor_name_w",
    "native_sql",
    "native_sql_w",
    "free_handle",
    "cancel_handle",
    "cancel",
    "complete_async",
    "diagnostics",
    "get_diag_rec",
    "expect_success",
    "expect_sqlstate_with",
    "expect_sqlstate",
    "process_exited",
    "run_ok_path",
];

const HARNESS_TEST_NAMES: [&str; 9] = [
    "fixed_parameter_values_encode_their_c_type",
    "redaction_treats_braced_escapes_and_inner_braces_as_literal",
    "mock_lifecycle_accepts_a_short_connection_string",
    "sidecar_commands_split_on_newlines",
    "sidecar_commands_drop_blank_lines",
    "sidecar_commands_trim_surrounding_whitespace",
    "sidecar_commands_empty_input_yields_nothing",
    "sidecar_commands_single_line_yields_one_command",
    "retained_buffers_are_keyed_by_statement_and_column",
];

// DP020-large-files-agent-tooling: function_baseline_replay.rs splits into a module directory.
const REPLAY_SUBMODULES: [&str; 5] = ["policy", "replay", "step", "codes", "tests"];

const REPLAY_MODULE_LINE_LIMIT: usize = 3000;

const REPLAY_PUBLIC_ITEMS: [&str; 18] = [
    "PENDING_REPLAY",
    "JAVA_PENDING",
    "replay_policy_allows",
    "ReplayStatus",
    "classify_scenario",
    "ReplayCoverage",
    "replay_coverage",
    "CallAttribution",
    "call_attribution",
    "call_attribution_with_type_info",
    "baseline_expects_success",
    "skip_for_unsupported",
    "Skipped",
    "ReplayOptions",
    "ReplaySummary",
    "replay_document",
    "replay_document_with",
    "replay_scenario",
];

const REPLAY_TEST_NAMES: [&str; 10] = [
    "catalog_calls_are_known",
    "get_data_target_types_are_known",
    "pending_entries_name_real_flex_portable_scenarios",
    "every_flex_portable_scenario_is_replayed_or_pending",
    "policy_excludes_dm_and_capture_only_scenarios",
    "replayable_scenarios_are_the_expected_set",
    "java_pending_entries_name_real_flex_portable_scenarios",
    "java_pending_entries_do_not_cover_replayable_scenarios",
    "java_pending_is_empty",
    "replay_coverage_matches_the_pinned_replayable_set",
];

// DP020-large-files-agent-tooling: statement_descriptor.rs, statement_attributes.rs, and connect.rs stay
// single files; only repetitive setup is consolidated.
const STATEMENT_DESCRIPTOR_TEST_NAMES: [&str; 27] = [
    "bind_parameter_through_the_dll",
    "describe_param_repeats_identical_metadata_and_reprepare_reasks_through_the_dll",
    "descriptor_handles_follow_the_captured_states",
    "bind_col_through_the_dll",
    "get_desc_field_through_the_dll",
    "get_desc_rec_through_the_dll",
    "get_desc_rec_w_through_the_dll",
    "set_desc_rec_through_the_dll",
    "copy_desc_through_the_dll",
    "copy_desc_ard_to_apd_executes_through_the_dll",
    "get_desc_field_w_through_the_dll",
    "set_desc_field_w_through_the_dll",
    "set_desc_field_identifier_length_through_the_dll",
    "set_desc_field_data_ptr_check_through_the_dll",
    "set_desc_field_clear_on_type_change_through_the_dll",
    "get_data_c_targets_through_the_dll",
    "get_data_wchar_pair_part_read",
    "get_data_wchar_pair_exact_fit",
    "get_data_wchar_pair_insufficient_buffer",
    "describe_col_bookmark_record_through_the_dll",
    "col_attribute_bookmark_record_through_the_dll",
    "get_desc_bookmark_record_through_the_dll",
    "free_stmt_unbind_keeps_the_bookmark_binding_through_the_dll",
    "set_desc_bookmark_record_through_the_dll",
    "get_desc_rec_bookmark_record_through_the_dll",
    "datetime_descriptor_fields_through_the_dll",
    "column_detail_descriptor_fields_through_the_dll",
];

const STATEMENT_ATTRIBUTES_TEST_NAMES: [&str; 25] = [
    "attributes_through_the_dll",
    "async_execution_through_the_dll",
    "set_stmt_attr_app_descriptor_assignment_through_the_dll",
    "set_stmt_attr_row_bind_type_through_the_dll",
    "set_stmt_attr_row_bind_offset_ptr_through_the_dll",
    "fetch_applies_bind_offset_through_the_dll",
    "wide_stmt_attr_bind_attributes_through_the_dll",
    "wide_attributes_through_the_dll",
    "set_cursor_name_through_the_dll",
    "set_cursor_name_w_through_the_dll",
    "get_cursor_name_through_the_dll",
    "get_cursor_name_w_through_the_dll",
    "native_sql_through_the_dll",
    "native_sql_w_through_the_dll",
    "set_stmt_attr_row_array_size_through_the_dll",
    "set_stmt_attr_row_status_and_rows_fetched_ptr_through_the_dll",
    "fetch_scroll_through_the_dll",
    "extended_fetch_through_the_dll",
    "fetch_block_rowset_through_the_dll",
    "fetch_block_rowset_end_and_max_rows_through_the_dll",
    "fetch_block_rowset_row_errors_through_the_dll",
    "fetch_block_rowset_getdata_and_row_number_through_the_dll",
    "wide_stmt_attr_block_attributes_through_the_dll",
    "native_sql_returns_normalized_text",
    "native_sql_w_returns_normalized_units",
];

const CONNECT_TEST_NAMES: [&str; 42] = [
    "allocates_sets_env_attr_and_frees_through_the_dll",
    "environment_attributes_through_the_dll",
    "environment_attributes_through_a_host_only_dll",
    "driver_connect_w_through_the_dll",
    "connect_w_through_the_dll",
    "end_tran_through_the_dll",
    "get_functions_through_the_dll",
    "get_functions_sidecar_unimplemented_override_through_the_dll",
    "get_functions_type_info_gate_through_the_dll",
    "get_info_through_the_dll",
    "get_info_w_through_the_dll",
    "get_info_override_changes_the_reported_value",
    "get_info_hello_advertisement_and_override_precedence_at_the_abi",
    "get_info_overrides_reach_defaulted_and_yes_no_info_types",
    "get_info_absent_override_keeps_the_default",
    "get_info_malformed_override_reports_the_default",
    "get_info_override_is_visible_before_connect_and_in_the_wide_form",
    "get_info_override_does_not_relax_the_connection_rule",
    "get_info_txn_capable_override_precedence_and_availability_at_the_abi",
    "get_info_user_name_override_precedence_and_availability_at_the_abi",
    "config_missing_file_surfaces_im002_on_connect",
    "config_invalid_property_surfaces_im001_on_connect",
    "config_grammar_failures_surface_im001_on_connect",
    "config_unsupported_protocol_surfaces_im001_on_connect",
    "config_stale_keys_are_ignored_on_connect",
    "config_missing_file_surfaces_im002_through_wide_diag",
    "config_invalid_property_surfaces_im001_through_wide_diag",
    "config_failure_precedes_empty_connection_string",
    "config_failed_handles_free_without_a_sidecar",
    "connection_attributes_through_the_dll",
    "driver_connect_noprompt_uid_without_pwd_28000_no_prompt",
    "driver_connect_complete_complete_string_connects_no_dialog",
    "driver_connect_complete_null_window_im008",
    "driver_connect_complete_28000_no_schema_returns_28000",
    "driver_connect_noprompt_pwd_without_uid_im001",
    "driver_connect_complete_pwd_without_uid_no_schema_or_user_property_im001",
    "browse_connect_unsupported_sidecar_hyc00",
    "browse_connect_invalid_handle",
    "browse_connect_get_functions_supported",
    "browse_connect_get_functions_false_when_sidecar_withholds_capability",
    "browse_connect_through_the_dll",
    "browse_connect_with_uid_and_pwd_completes_through_the_dll",
];

const DEDUPE_FILES: [(&str, &[&str], usize); 3] = [
    (
        "statement_descriptor.rs",
        &STATEMENT_DESCRIPTOR_TEST_NAMES,
        7685,
    ),
    (
        "statement_attributes.rs",
        &STATEMENT_ATTRIBUTES_TEST_NAMES,
        6820,
    ),
    ("connect.rs", &CONNECT_TEST_NAMES, 6375),
];

const PARAMETER_PUBLIC_ITEMS: [&str; 14] = [
    "is_character_sql_type",
    "is_binary_sql_type",
    "ParameterValues",
    "apply_wide_decimal",
    "is_output_capable",
    "MAX_PARAMETER_BYTES",
    "bound_column_value",
    "parameter_values",
    "parameter_values_with_capabilities",
    "data_at_execution_numbers",
    "validate_parameter_values",
    "parameter_values_with_data_at_execution",
    "write_output_parameters",
    "current_date",
];

const PARAMETER_SUBMODULES: [&str; 4] = ["character", "numeric", "binary", "interval"];

const DESCRIPTOR_PUBLIC_ITEMS: [&str; 15] = [
    "MAX_IDENTIFIER_LEN",
    "NUMERIC_SOURCE_PRECISION_DEFAULT",
    "DescriptorKind",
    "RecordOverrides",
    "DescriptorRecord",
    "column_nullability",
    "ColumnBinding",
    "ParameterBinding",
    "HeaderSnapshot",
    "DescriptorFieldValueKind",
    "DescriptorFieldValue",
    "DescriptorSetError",
    "set_field_value_kind",
    "is_header_field",
    "ParameterMetadata",
];

const DESCRIPTOR_SUBMODULES: [&str; 3] = ["record", "field", "binding"];

fn repo_root() -> PathBuf {
    match PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent() {
        Some(parent) => parent.to_path_buf(),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")),
    }
}

fn read_normalized(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map(|text| text.replace("\r\n", "\n"))
        .map_err(|error| format!("read {}: {error}", path.display()))
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_ident_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Replace Rust comments and string-literal contents with spaces, preserving
/// newlines, so attribute and `use` scanning ignores them.
fn strip_rust_comments_and_strings(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'/' && index + 1 < bytes.len() && bytes[index + 1] == b'/' {
            index += 2;
            while index < bytes.len() && bytes[index] != b'\n' {
                index += 1;
            }
            continue;
        }
        if bytes[index] == b'/' && index + 1 < bytes.len() && bytes[index + 1] == b'*' {
            index += 2;
            let mut depth = 1usize;
            while index < bytes.len() && depth > 0 {
                if bytes[index] == b'/' && index + 1 < bytes.len() && bytes[index + 1] == b'*' {
                    depth += 1;
                    index += 2;
                } else if bytes[index] == b'*'
                    && index + 1 < bytes.len()
                    && bytes[index + 1] == b'/'
                {
                    depth -= 1;
                    index += 2;
                } else {
                    if bytes[index] == b'\n' {
                        out.push('\n');
                    }
                    index += 1;
                }
            }
            continue;
        }
        if bytes[index] == b'"' {
            out.push(' ');
            index += 1;
            while index < bytes.len() {
                if bytes[index] == b'\\' {
                    index += 2;
                } else if bytes[index] == b'"' {
                    index += 1;
                    break;
                } else {
                    if bytes[index] == b'\n' {
                        out.push('\n');
                    }
                    index += 1;
                }
            }
            continue;
        }
        let ch = source[index..].chars().next().unwrap_or('\0');
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

fn count_test_attributes(source: &str) -> usize {
    strip_rust_comments_and_strings(source)
        .matches("#[test]")
        .count()
}

fn declares_mod_common(source: &str) -> bool {
    let cleaned = strip_rust_comments_and_strings(source);
    let bytes = cleaned.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if is_ident_start(bytes[index]) {
            let start = index;
            while index < bytes.len() && is_ident_char(bytes[index]) {
                index += 1;
            }
            if &cleaned[start..index] == "mod" {
                let mut cursor = index;
                while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                let name_start = cursor;
                while cursor < bytes.len() && is_ident_char(bytes[cursor]) {
                    cursor += 1;
                }
                if &cleaned[name_start..cursor] == "common" {
                    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                        cursor += 1;
                    }
                    if cursor < bytes.len() && bytes[cursor] == b';' {
                        return true;
                    }
                }
            }
        } else {
            index += 1;
        }
    }
    false
}

fn collect_rs_files(dir: &Path, prefix: &str) -> Result<Vec<PathBuf>, String> {
    let entries =
        std::fs::read_dir(dir).map_err(|error| format!("read {}: {error}", dir.display()))?;
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("read {}: {error}", dir.display()))?;
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if path.is_file() && name.starts_with(prefix) && name.ends_with(".rs") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn contains_identifier(text: &str, name: &str) -> bool {
    let bytes = text.as_bytes();
    for (offset, _) in text.match_indices(name) {
        let before_ok = offset == 0 || !is_ident_char(bytes[offset - 1]);
        let after = offset + name.len();
        let after_ok = after >= bytes.len() || !is_ident_char(bytes[after]);
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

fn identifiers(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if is_ident_start(bytes[index]) {
            let start = index;
            while index < bytes.len() && is_ident_char(bytes[index]) {
                index += 1;
            }
            out.push(text[start..index].to_string());
        } else {
            index += 1;
        }
    }
    out
}

/// Collect the names imported by `pub`-visibility `use` statements and the
/// module names of any glob re-exports (`pub use module::*;`).
fn collect_pub_use_names(source: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let cleaned = strip_rust_comments_and_strings(source);
    let bytes = cleaned.as_bytes();
    let mut explicit = BTreeSet::new();
    let mut globs = BTreeSet::new();
    let mut index = 0;
    while index < bytes.len() {
        if is_ident_start(bytes[index]) {
            let start = index;
            while index < bytes.len() && is_ident_char(bytes[index]) {
                index += 1;
            }
            if &cleaned[start..index] == "use" {
                let mut boundary = start;
                while boundary > 0 {
                    let previous = bytes[boundary - 1];
                    if previous == b';' || previous == b'{' || previous == b'}' {
                        break;
                    }
                    boundary -= 1;
                }
                let prefix = &cleaned[boundary..start];
                if contains_identifier(prefix, "pub") {
                    let mut end = index;
                    while end < bytes.len() && bytes[end] != b';' {
                        end += 1;
                    }
                    let tree = &cleaned[index..end];
                    let names = identifiers(tree);
                    if tree.contains('*')
                        && let Some(module) = names.last()
                    {
                        globs.insert(module.clone());
                    }
                    let mut cursor = 0;
                    while cursor < names.len() {
                        let name = &names[cursor];
                        if name == "as" {
                            if cursor + 1 < names.len() {
                                explicit.insert(names[cursor + 1].clone());
                                cursor += 2;
                                continue;
                            }
                        } else if cursor + 1 < names.len() && names[cursor + 1] == "as" {
                            cursor += 1;
                            continue;
                        } else if name != "self" && name != "super" && name != "crate" {
                            explicit.insert(name.clone());
                        }
                        cursor += 1;
                    }
                }
            }
        } else {
            index += 1;
        }
    }
    (explicit, globs)
}

/// Tokenize cleaned Rust source into identifiers and single-character
/// punctuation tokens.
fn tokenize(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if is_ident_start(bytes[index]) {
            let start = index;
            while index < bytes.len() && is_ident_char(bytes[index]) {
                index += 1;
            }
            tokens.push(text[start..index].to_string());
        } else {
            let ch = text[index..].chars().next().unwrap_or('\0');
            if !ch.is_whitespace() {
                tokens.push(ch.to_string());
            }
            index += ch.len_utf8();
        }
    }
    tokens
}

/// Collect the names of items defined directly in `source` with `pub`
/// visibility (`pub`, `pub(crate)`, `pub(super)`, `pub(in ...)`) as a
/// `struct`, `enum`, `fn`, `unsafe fn`, `const`, `static`, `type`, or `trait`.
fn collect_pub_definitions(source: &str) -> BTreeSet<String> {
    let cleaned = strip_rust_comments_and_strings(source);
    let tokens = tokenize(&cleaned);
    let mut defined = BTreeSet::new();
    let mut index = 0;
    while index < tokens.len() {
        if tokens[index] != "pub" {
            index += 1;
            continue;
        }
        let mut cursor = index + 1;
        if cursor < tokens.len() && tokens[cursor] == "(" {
            let mut depth = 1usize;
            cursor += 1;
            while cursor < tokens.len() && depth > 0 {
                if tokens[cursor] == "(" {
                    depth += 1;
                } else if tokens[cursor] == ")" {
                    depth -= 1;
                }
                cursor += 1;
            }
        }
        while let Some(token) = tokens.get(cursor).map(String::as_str) {
            if matches!(token, "unsafe" | "async" | "extern") {
                cursor += 1;
                continue;
            }
            if token == "const"
                && tokens.get(cursor + 1).is_some_and(|next| {
                    matches!(next.as_str(), "fn" | "unsafe" | "async" | "extern")
                })
            {
                cursor += 1;
                continue;
            }
            break;
        }
        let Some(keyword) = tokens.get(cursor).map(String::as_str) else {
            index += 1;
            continue;
        };
        if matches!(
            keyword,
            "struct" | "enum" | "fn" | "const" | "static" | "type" | "trait"
        ) && let Some(name) = tokens.get(cursor + 1)
            && is_ident_start(name.as_bytes()[0])
        {
            defined.insert(name.clone());
        }
        index += 1;
    }
    defined
}

/// Strip a `#` comment that is outside a double-quoted string.
fn strip_toml_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
        } else if ch == '#' {
            return &line[..index];
        }
    }
    line
}

fn unquote(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .or_else(|| {
            value
                .strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''))
        })
        .unwrap_or(value)
}

/// Parse the `[[bin]]` array-of-tables entries from a Cargo manifest.
fn parse_bin_tables(text: &str) -> Vec<BTreeMap<String, String>> {
    let mut bins = Vec::new();
    let mut current: Option<BTreeMap<String, String>> = None;
    for raw_line in text.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("[[")
            && let Some(name) = rest.strip_suffix("]]")
        {
            if let Some(bin) = current.take() {
                bins.push(bin);
            }
            if name.trim() == "bin" {
                current = Some(BTreeMap::new());
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix('[')
            && rest.ends_with(']')
        {
            if let Some(bin) = current.take() {
                bins.push(bin);
            }
            continue;
        }
        if let Some(bin) = current.as_mut()
            && let Some((key, value)) = line.split_once('=')
        {
            bin.insert(key.trim().to_string(), unquote(value.trim()).to_string());
        }
    }
    if let Some(bin) = current.take() {
        bins.push(bin);
    }
    bins
}

fn assert_reexports(
    mod_rs: &Path,
    required: &[&str],
    submodules: &[&str],
    label: &str,
    failures: &mut Vec<String>,
) {
    let text = match read_normalized(mod_rs) {
        Ok(text) => text,
        Err(error) => {
            failures.push(error);
            return;
        }
    };
    let (explicit, globs) = collect_pub_use_names(&text);
    let defined = collect_pub_definitions(&text);
    let mut submodule_texts = BTreeMap::new();
    for submodule in submodules {
        let path = mod_rs.with_file_name(format!("{submodule}.rs"));
        if let Ok(text) = read_normalized(&path) {
            submodule_texts.insert(
                (*submodule).to_string(),
                strip_rust_comments_and_strings(&text),
            );
        }
    }
    for item in required {
        if explicit.contains(*item) || defined.contains(*item) {
            continue;
        }
        let covered_by_glob = globs.iter().any(|module| {
            submodule_texts
                .get(module)
                .is_some_and(|text| contains_identifier(text, item))
        });
        if !covered_by_glob {
            failures.push(format!("{label}: missing re-export of {item}"));
        }
    }
}

fn assert_submodules_non_empty(
    dir: &Path,
    submodules: &[&str],
    label: &str,
    failures: &mut Vec<String>,
) {
    for submodule in submodules {
        let path = dir.join(format!("{submodule}.rs"));
        if !path.is_file() {
            continue;
        }
        match read_normalized(&path) {
            Ok(text) => {
                if strip_rust_comments_and_strings(&text).trim().is_empty() {
                    failures.push(format!("{label}/{submodule}.rs must not be empty"));
                }
            }
            Err(error) => failures.push(error),
        }
    }
}

fn declares_named_mod(source: &str, module: &str) -> bool {
    let cleaned = strip_rust_comments_and_strings(source);
    let bytes = cleaned.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if is_ident_start(bytes[index]) {
            let start = index;
            while index < bytes.len() && is_ident_char(bytes[index]) {
                index += 1;
            }
            if &cleaned[start..index] == "mod" {
                let mut cursor = index;
                while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                let name_start = cursor;
                while cursor < bytes.len() && is_ident_char(bytes[cursor]) {
                    cursor += 1;
                }
                if &cleaned[name_start..cursor] == module {
                    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                        cursor += 1;
                    }
                    if cursor < bytes.len() && bytes[cursor] == b';' {
                        return true;
                    }
                }
            }
        } else {
            index += 1;
        }
    }
    false
}

fn tokenize_cleaned(source: &str) -> Vec<String> {
    tokenize(&strip_rust_comments_and_strings(source))
}

fn tokens_contain_sequence(tokens: &[String], sequence: &[&str]) -> bool {
    if sequence.is_empty() || tokens.len() < sequence.len() {
        return false;
    }
    (0..=tokens.len() - sequence.len()).any(|offset| {
        sequence
            .iter()
            .enumerate()
            .all(|(index, expected)| tokens[offset + index] == *expected)
    })
}

fn collect_pub_mod_names(source: &str) -> BTreeSet<String> {
    let tokens = tokenize_cleaned(source);
    let mut names = BTreeSet::new();
    let mut index = 0;
    while index + 2 < tokens.len() {
        if tokens[index] == "pub" && tokens[index + 1] == "mod" {
            names.insert(tokens[index + 2].clone());
        }
        index += 1;
    }
    names
}

fn collect_test_names(source: &str) -> Vec<String> {
    let tokens = tokenize_cleaned(source);
    let mut names = Vec::new();
    let mut index = 0;
    while index + 4 < tokens.len() {
        if tokens[index] == "#"
            && tokens[index + 1] == "["
            && tokens[index + 2] == "test"
            && tokens[index + 3] == "]"
        {
            let mut cursor = index + 4;
            while cursor + 1 < tokens.len() {
                if tokens[cursor] == "fn" {
                    let name = &tokens[cursor + 1];
                    if !name.is_empty() && is_ident_start(name.as_bytes()[0]) {
                        names.push(name.clone());
                    }
                    break;
                }
                cursor += 1;
            }
            index = cursor + 1;
            continue;
        }
        index += 1;
    }
    names
}

fn collect_rs_files_recursive(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files.extend(collect_rs_files_recursive(&path));
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            files.push(path);
        }
    }
    files.sort();
    files
}

fn directory_test_names(dir: &Path, extra_files: &[PathBuf]) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for file in extra_files {
        names.extend(collect_test_names(&read_normalized(file)?));
    }
    for file in collect_rs_files_recursive(dir) {
        names.extend(collect_test_names(&read_normalized(&file)?));
    }
    Ok(names)
}

fn assert_test_names(
    actual: &[String],
    expected: &[&str],
    label: &str,
    failures: &mut Vec<String>,
) {
    let actual_set: BTreeSet<&str> = actual.iter().map(String::as_str).collect();
    let expected_set: BTreeSet<&str> = expected.iter().copied().collect();
    if actual.len() != actual_set.len() {
        let mut sorted = actual.to_vec();
        sorted.sort();
        let mut duplicates = Vec::new();
        for pair in sorted.windows(2) {
            if pair[0] == pair[1] && duplicates.last() != Some(&pair[0]) {
                duplicates.push(pair[0].clone());
            }
        }
        failures.push(format!(
            "{label}: duplicate test names: {}",
            duplicates.join(", ")
        ));
    }
    let missing: Vec<&str> = expected_set.difference(&actual_set).copied().collect();
    if !missing.is_empty() {
        failures.push(format!(
            "{label}: missing test names: {}",
            missing.join(", ")
        ));
    }
    let extra: Vec<&str> = actual_set.difference(&expected_set).copied().collect();
    if !extra.is_empty() {
        failures.push(format!(
            "{label}: unexpected test names: {}",
            extra.join(", ")
        ));
    }
    if actual.len() != expected.len() {
        failures.push(format!(
            "{label}: #[test] count is {}, expected {}",
            actual.len(),
            expected.len()
        ));
    }
}

fn assert_files_exist_non_empty(files: &[PathBuf], label: &str, failures: &mut Vec<String>) {
    for path in files {
        if !path.is_file() {
            failures.push(format!("{label}: missing {}", path.display()));
            continue;
        }
        match read_normalized(path) {
            Ok(text) => {
                if strip_rust_comments_and_strings(&text).trim().is_empty() {
                    failures.push(format!("{label}: {} must not be empty", path.display()));
                }
            }
            Err(error) => failures.push(error),
        }
    }
}

fn module_glob_files(search_dirs: &[PathBuf], glob: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for dir in search_dirs {
        let flat = dir.join(format!("{glob}.rs"));
        if flat.is_file() {
            files.push(flat);
        }
        let nested_dir = dir.join(glob);
        if nested_dir.is_dir() {
            files.extend(collect_rs_files_recursive(&nested_dir));
        }
    }
    files
}

fn assert_reexports_tree(
    mod_rs: &Path,
    required: &[&str],
    search_dirs: &[PathBuf],
    label: &str,
    failures: &mut Vec<String>,
) {
    let text = match read_normalized(mod_rs) {
        Ok(text) => text,
        Err(error) => {
            failures.push(error);
            return;
        }
    };
    let (explicit, globs) = collect_pub_use_names(&text);
    let defined = collect_pub_definitions(&text);
    let pub_mods = collect_pub_mod_names(&text);
    let mut glob_texts = Vec::new();
    for glob in &globs {
        for file in module_glob_files(search_dirs, glob) {
            if let Ok(file_text) = read_normalized(&file) {
                glob_texts.push(strip_rust_comments_and_strings(&file_text));
            }
        }
    }
    let glob_pub_mods: BTreeSet<String> = glob_texts
        .iter()
        .flat_map(|text| collect_pub_mod_names(text))
        .collect();
    for item in required {
        if explicit.contains(*item)
            || defined.contains(*item)
            || pub_mods.contains(*item)
            || glob_pub_mods.contains(*item)
        {
            continue;
        }
        let covered = glob_texts
            .iter()
            .any(|text| contains_identifier(text, item));
        if !covered {
            failures.push(format!("{label}: missing re-export of {item}"));
        }
    }
}

fn count_identifier_occurrences(text: &str, name: &str) -> usize {
    let bytes = text.as_bytes();
    text.match_indices(name)
        .filter(|(offset, _)| {
            let before_ok = *offset == 0 || !is_ident_char(bytes[offset - 1]);
            let after = offset + name.len();
            let after_ok = after >= bytes.len() || !is_ident_char(bytes[after]);
            before_ok && after_ok
        })
        .count()
}

#[test]
fn abi_tests_are_split_by_function_group() {
    let root = repo_root();
    let tests_dir = root.join("sdk/abi-tests/tests");
    let mut failures = Vec::new();

    for old in ["statement.rs", "catalog.rs"] {
        if tests_dir.join(old).exists() {
            failures.push(format!("sdk/abi-tests/tests/{old} must be removed"));
        }
    }
    if !tests_dir.join("common/mod.rs").is_file() {
        failures.push("sdk/abi-tests/tests/common/mod.rs must exist".to_string());
    }

    for (prefix, expected) in [
        ("statement_", STATEMENT_TEST_COUNT),
        ("catalog_", CATALOG_TEST_COUNT),
    ] {
        let files = match collect_rs_files(&tests_dir, prefix) {
            Ok(files) => files,
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        if files.len() < 2 {
            failures.push(format!(
                "sdk/abi-tests/tests/{prefix}*.rs: expected at least 2 split files, found {}",
                files.len()
            ));
        }
        let mut total = 0usize;
        for file in &files {
            let name = file
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("<non-utf8>");
            match read_normalized(file) {
                Ok(text) => {
                    if !declares_mod_common(&text) {
                        failures.push(format!("sdk/abi-tests/tests/{name}: missing `mod common;`"));
                    }
                    total += count_test_attributes(&text);
                }
                Err(error) => failures.push(error),
            }
        }
        if total != expected {
            failures.push(format!(
                "sdk/abi-tests/tests/{prefix}*.rs: total #[test] count is {total}, expected {expected}"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "ABI test split:\n{}",
        failures.join("\n")
    );
}

#[test]
fn mock_sidecar_is_split_into_handlers() {
    let root = repo_root();
    let mut failures = Vec::new();

    if root.join("test-harness/src/bin/mock_sidecar.rs").exists() {
        failures.push("test-harness/src/bin/mock_sidecar.rs must be removed".to_string());
    }
    if !root
        .join("test-harness/src/bin/mock_sidecar/mod.rs")
        .is_file()
    {
        failures.push("test-harness/src/bin/mock_sidecar/mod.rs must exist".to_string());
    }

    let handlers_dir = root.join("test-harness/src/bin/mock_sidecar/handlers");
    match std::fs::read_dir(&handlers_dir) {
        Ok(entries) => {
            let mut count = 0usize;
            for entry in entries {
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(error) => {
                        failures.push(format!(
                            "read test-harness/src/bin/mock_sidecar/handlers: {error}"
                        ));
                        continue;
                    }
                };
                let path = entry.path();
                if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                    count += 1;
                }
            }
            if count < 2 {
                failures.push(format!(
                    "test-harness/src/bin/mock_sidecar/handlers: expected at least 2 .rs files, found {count}"
                ));
            }
        }
        Err(error) => failures.push(format!(
            "read test-harness/src/bin/mock_sidecar/handlers: {error}"
        )),
    }

    let manifest_path = root.join("test-harness/Cargo.toml");
    match read_normalized(&manifest_path) {
        Ok(manifest) => {
            let bins = parse_bin_tables(&manifest);
            let mock = bins
                .iter()
                .find(|bin| bin.get("name").map(String::as_str) == Some("flex-odbc-mock-sidecar"));
            match mock {
                Some(bin) => match bin.get("path").map(String::as_str) {
                    Some("src/bin/mock_sidecar/mod.rs") => {}
                    Some(other) => failures.push(format!(
                        "test-harness/Cargo.toml: [[bin]] flex-odbc-mock-sidecar path = {other:?}, expected \"src/bin/mock_sidecar/mod.rs\""
                    )),
                    None => failures.push(
                        "test-harness/Cargo.toml: [[bin]] flex-odbc-mock-sidecar is missing path"
                            .to_string(),
                    ),
                },
                None => failures.push(
                    "test-harness/Cargo.toml: missing [[bin]] name = \"flex-odbc-mock-sidecar\""
                        .to_string(),
                ),
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "mock sidecar split:\n{}",
        failures.join("\n")
    );
}

#[test]
fn parameter_module_is_split_by_responsibility() {
    let root = repo_root();
    let dir = root.join("sdk/src/odbc/convert/parameter");
    let mut failures = Vec::new();

    if root.join("sdk/src/odbc/convert/parameter.rs").exists() {
        failures.push("sdk/src/odbc/convert/parameter.rs must be removed".to_string());
    }
    for file in [
        "mod.rs",
        "character.rs",
        "numeric.rs",
        "binary.rs",
        "interval.rs",
    ] {
        if !dir.join(file).is_file() {
            failures.push(format!("sdk/src/odbc/convert/parameter/{file} must exist"));
        }
    }
    assert_submodules_non_empty(
        &dir,
        &PARAMETER_SUBMODULES,
        "sdk/src/odbc/convert/parameter",
        &mut failures,
    );
    assert_reexports(
        &dir.join("mod.rs"),
        &PARAMETER_PUBLIC_ITEMS,
        &PARAMETER_SUBMODULES,
        "sdk/src/odbc/convert/parameter/mod.rs",
        &mut failures,
    );

    assert!(
        failures.is_empty(),
        "parameter module split:\n{}",
        failures.join("\n")
    );
}

#[test]
fn descriptor_module_is_split_by_responsibility() {
    let root = repo_root();
    let dir = root.join("sdk/src/odbc/descriptor");
    let mut failures = Vec::new();

    if root.join("sdk/src/odbc/descriptor.rs").exists() {
        failures.push("sdk/src/odbc/descriptor.rs must be removed".to_string());
    }
    for file in ["mod.rs", "record.rs", "field.rs", "binding.rs"] {
        if !dir.join(file).is_file() {
            failures.push(format!("sdk/src/odbc/descriptor/{file} must exist"));
        }
    }
    assert_submodules_non_empty(
        &dir,
        &DESCRIPTOR_SUBMODULES,
        "sdk/src/odbc/descriptor",
        &mut failures,
    );
    assert_reexports(
        &dir.join("mod.rs"),
        &DESCRIPTOR_PUBLIC_ITEMS,
        &DESCRIPTOR_SUBMODULES,
        "sdk/src/odbc/descriptor/mod.rs",
        &mut failures,
    );

    assert!(
        failures.is_empty(),
        "descriptor module split:\n{}",
        failures.join("\n")
    );
}

#[test]
fn catalog_abi_tests_are_split_by_function() {
    let root = repo_root();
    let tests_dir = root.join("sdk/abi-tests/tests");
    let mut failures = Vec::new();

    for old in [
        "catalog_procedures_privileges.rs",
        "catalog_tables_columns.rs",
    ] {
        if tests_dir.join(old).exists() {
            failures.push(format!("sdk/abi-tests/tests/{old} must be removed"));
        }
    }

    let mut expected_files = BTreeSet::new();
    expected_files.insert("catalog_type_info.rs".to_string());

    let type_info_path = tests_dir.join("catalog_type_info.rs");
    if !type_info_path.is_file() {
        failures.push("sdk/abi-tests/tests/catalog_type_info.rs must exist".to_string());
    } else {
        match read_normalized(&type_info_path) {
            Ok(text) => {
                if !declares_mod_common(&text) {
                    failures.push(
                        "sdk/abi-tests/tests/catalog_type_info.rs: missing `mod common;`"
                            .to_string(),
                    );
                }
                let actual = collect_test_names(&text);
                assert_test_names(
                    &actual,
                    &CATALOG_TYPE_INFO_TESTS,
                    "catalog_type_info.rs",
                    &mut failures,
                );
            }
            Err(error) => failures.push(error),
        }
    }

    for (file, names) in CATALOG_SPLIT {
        expected_files.insert(file.to_string());
        let path = tests_dir.join(file);
        if !path.is_file() {
            failures.push(format!("sdk/abi-tests/tests/{file} must exist"));
            continue;
        }
        match read_normalized(&path) {
            Ok(text) => {
                if !declares_mod_common(&text) {
                    failures.push(format!("sdk/abi-tests/tests/{file}: missing `mod common;`"));
                }
                if !tokens_contain_sequence(
                    &tokenize_cleaned(&text),
                    &["use", "common", ":", ":", "*", ";"],
                ) {
                    failures.push(format!(
                        "sdk/abi-tests/tests/{file}: missing `use common::*;`"
                    ));
                }
                let actual = collect_test_names(&text);
                assert_test_names(&actual, names, file, &mut failures);
            }
            Err(error) => failures.push(error),
        }
    }

    match collect_rs_files(&tests_dir, "catalog_") {
        Ok(files) => {
            let actual_files: BTreeSet<String> = files
                .iter()
                .filter_map(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .map(str::to_owned)
                })
                .collect();
            let missing: Vec<&str> = expected_files
                .difference(&actual_files)
                .map(String::as_str)
                .collect();
            if !missing.is_empty() {
                failures.push(format!(
                    "sdk/abi-tests/tests/catalog_*.rs: missing files: {}",
                    missing.join(", ")
                ));
            }
            let extra: Vec<&str> = actual_files
                .difference(&expected_files)
                .map(String::as_str)
                .collect();
            if !extra.is_empty() {
                failures.push(format!(
                    "sdk/abi-tests/tests/catalog_*.rs: unexpected files: {}",
                    extra.join(", ")
                ));
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "catalog ABI test split:\n{}",
        failures.join("\n")
    );
}

#[test]
fn descriptor_tests_are_split_by_responsibility() {
    let root = repo_root();
    let dir = root.join("sdk/src/odbc/descriptor");
    let tests_dir = dir.join("tests");
    let mod_rs = dir.join("mod.rs");
    let mut failures = Vec::new();

    if !mod_rs.is_file() {
        failures.push("sdk/src/odbc/descriptor/mod.rs must exist".to_string());
    } else {
        match read_normalized(&mod_rs) {
            Ok(text) => {
                let lines = text.lines().count();
                if lines >= DESCRIPTOR_MODULE_LINE_LIMIT {
                    failures.push(format!(
                        "sdk/src/odbc/descriptor/mod.rs: {lines} lines, expected under {DESCRIPTOR_MODULE_LINE_LIMIT}"
                    ));
                }
                if !declares_named_mod(&text, "tests") {
                    failures
                        .push("sdk/src/odbc/descriptor/mod.rs: missing `mod tests;`".to_string());
                }
            }
            Err(error) => failures.push(error),
        }
    }

    let mut required = vec![tests_dir.join("mod.rs")];
    for submodule in DESCRIPTOR_TEST_SUBMODULES {
        required.push(tests_dir.join(format!("{submodule}.rs")));
    }
    assert_files_exist_non_empty(&required, "sdk/src/odbc/descriptor/tests", &mut failures);

    let tests_mod = tests_dir.join("mod.rs");
    if tests_mod.is_file() {
        match read_normalized(&tests_mod) {
            Ok(text) => {
                for submodule in DESCRIPTOR_TEST_SUBMODULES {
                    if !declares_named_mod(&text, submodule) {
                        failures.push(format!(
                            "sdk/src/odbc/descriptor/tests/mod.rs: missing `mod {submodule};`"
                        ));
                    }
                }
            }
            Err(error) => failures.push(error),
        }
    }

    match directory_test_names(&tests_dir, &[mod_rs]) {
        Ok(names) => assert_test_names(
            &names,
            &DESCRIPTOR_TEST_NAMES,
            "sdk/src/odbc/descriptor tests",
            &mut failures,
        ),
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "descriptor tests split:\n{}",
        failures.join("\n")
    );
}

#[test]
fn parameter_tests_are_split_by_responsibility() {
    let root = repo_root();
    let dir = root.join("sdk/src/odbc/convert/parameter");
    let tests_dir = dir.join("tests");
    let mod_rs = dir.join("mod.rs");
    let mut failures = Vec::new();

    if !mod_rs.is_file() {
        failures.push("sdk/src/odbc/convert/parameter/mod.rs must exist".to_string());
    } else {
        match read_normalized(&mod_rs) {
            Ok(text) => {
                let lines = text.lines().count();
                if lines >= PARAMETER_MODULE_LINE_LIMIT {
                    failures.push(format!(
                        "sdk/src/odbc/convert/parameter/mod.rs: {lines} lines, expected under {PARAMETER_MODULE_LINE_LIMIT}"
                    ));
                }
                if !declares_named_mod(&text, "tests") {
                    failures.push(
                        "sdk/src/odbc/convert/parameter/mod.rs: missing `mod tests;`".to_string(),
                    );
                }
            }
            Err(error) => failures.push(error),
        }
    }

    let mut required = vec![tests_dir.join("mod.rs")];
    for submodule in PARAMETER_TEST_SUBMODULES {
        required.push(tests_dir.join(format!("{submodule}.rs")));
    }
    assert_files_exist_non_empty(
        &required,
        "sdk/src/odbc/convert/parameter/tests",
        &mut failures,
    );

    let tests_mod = tests_dir.join("mod.rs");
    if tests_mod.is_file() {
        match read_normalized(&tests_mod) {
            Ok(text) => {
                for submodule in PARAMETER_TEST_SUBMODULES {
                    if !declares_named_mod(&text, submodule) {
                        failures.push(format!(
                            "sdk/src/odbc/convert/parameter/tests/mod.rs: missing `mod {submodule};`"
                        ));
                    }
                }
            }
            Err(error) => failures.push(error),
        }
    }

    match directory_test_names(&tests_dir, &[mod_rs]) {
        Ok(names) => assert_test_names(
            &names,
            &PARAMETER_TEST_NAMES,
            "sdk/src/odbc/convert/parameter tests",
            &mut failures,
        ),
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "parameter tests split:\n{}",
        failures.join("\n")
    );
}

#[test]
fn test_harness_is_split_by_responsibility() {
    let root = repo_root();
    let src_dir = root.join("test-harness/src");
    let lib_rs = src_dir.join("lib.rs");
    let harness_dir = src_dir.join("harness");
    let mut failures = Vec::new();

    if !lib_rs.is_file() {
        failures.push("test-harness/src/lib.rs must exist".to_string());
    } else {
        match read_normalized(&lib_rs) {
            Ok(text) => {
                let lines = text.lines().count();
                if lines >= HARNESS_MODULE_LINE_LIMIT {
                    failures.push(format!(
                        "test-harness/src/lib.rs: {lines} lines, expected under {HARNESS_MODULE_LINE_LIMIT}"
                    ));
                }
                if !declares_named_mod(&text, "harness") {
                    failures.push("test-harness/src/lib.rs: missing `mod harness;`".to_string());
                }
            }
            Err(error) => failures.push(error),
        }
    }

    let mut required = vec![harness_dir.join("mod.rs")];
    for submodule in HARNESS_SUBMODULES {
        required.push(harness_dir.join(format!("{submodule}.rs")));
    }
    assert_files_exist_non_empty(&required, "test-harness/src/harness", &mut failures);

    let harness_mod = harness_dir.join("mod.rs");
    if harness_mod.is_file() {
        match read_normalized(&harness_mod) {
            Ok(text) => {
                for submodule in HARNESS_SUBMODULES {
                    if !declares_named_mod(&text, submodule) {
                        failures.push(format!(
                            "test-harness/src/harness/mod.rs: missing `mod {submodule};`"
                        ));
                    }
                }
            }
            Err(error) => failures.push(error),
        }
    }

    assert_reexports_tree(
        &lib_rs,
        &HARNESS_PUBLIC_ITEMS,
        std::slice::from_ref(&src_dir),
        "test-harness/src/lib.rs",
        &mut failures,
    );

    if let Ok(text) = read_normalized(&lib_rs) {
        let (explicit, globs) = collect_pub_use_names(&text);
        let pub_mods = collect_pub_mod_names(&text);
        let mut glob_pub_mods = BTreeSet::new();
        for glob in &globs {
            for file in module_glob_files(std::slice::from_ref(&src_dir), glob) {
                if let Ok(file_text) = read_normalized(&file) {
                    glob_pub_mods.extend(collect_pub_mod_names(&file_text));
                }
            }
        }
        for module in HARNESS_PUBLIC_MODULES {
            if !(explicit.contains(module)
                || pub_mods.contains(module)
                || glob_pub_mods.contains(module))
            {
                failures.push(format!(
                    "test-harness/src/lib.rs: missing public module {module}"
                ));
            }
        }

        let mut token_sets = vec![tokenize_cleaned(&text)];
        for file in collect_rs_files_recursive(&harness_dir) {
            if let Ok(file_text) = read_normalized(&file) {
                token_sets.push(tokenize_cleaned(&file_text));
            }
        }
        for sequence in [
            &[
                "pub",
                "use",
                "flex_odbc",
                ":",
                ":",
                "odbc",
                ":",
                ":",
                "ffi",
                ":",
                ":",
                "*",
            ][..],
            &["pub", "use", "flex_odbc", ":", ":", "odbc", ":", ":", "*"][..],
        ] {
            if !token_sets
                .iter()
                .any(|tokens| tokens_contain_sequence(tokens, sequence))
            {
                failures.push(format!(
                    "test-harness/src/lib.rs: missing re-export `{}`",
                    sequence.join(" ")
                ));
            }
        }
    }

    match directory_test_names(&harness_dir, &[lib_rs]) {
        Ok(names) => assert_test_names(
            &names,
            &HARNESS_TEST_NAMES,
            "test-harness/src lib and harness tests",
            &mut failures,
        ),
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "test harness split:\n{}",
        failures.join("\n")
    );
}

#[test]
fn function_baseline_replay_is_split_by_responsibility() {
    let root = repo_root();
    let src_dir = root.join("test-harness/src");
    let old = src_dir.join("function_baseline_replay.rs");
    let dir = src_dir.join("function_baseline_replay");
    let mod_rs = dir.join("mod.rs");
    let mut failures = Vec::new();

    if old.exists() {
        failures.push("test-harness/src/function_baseline_replay.rs must be removed".to_string());
    }

    let mut required = vec![mod_rs.clone()];
    for submodule in REPLAY_SUBMODULES {
        required.push(dir.join(format!("{submodule}.rs")));
    }
    assert_files_exist_non_empty(
        &required,
        "test-harness/src/function_baseline_replay",
        &mut failures,
    );

    if mod_rs.is_file() {
        match read_normalized(&mod_rs) {
            Ok(text) => {
                let lines = text.lines().count();
                if lines >= REPLAY_MODULE_LINE_LIMIT {
                    failures.push(format!(
                        "test-harness/src/function_baseline_replay/mod.rs: {lines} lines, expected under {REPLAY_MODULE_LINE_LIMIT}"
                    ));
                }
                for submodule in REPLAY_SUBMODULES {
                    if !declares_named_mod(&text, submodule) {
                        failures.push(format!(
                            "test-harness/src/function_baseline_replay/mod.rs: missing `mod {submodule};`"
                        ));
                    }
                }
            }
            Err(error) => failures.push(error),
        }
    }

    assert_reexports_tree(
        &mod_rs,
        &REPLAY_PUBLIC_ITEMS,
        std::slice::from_ref(&dir),
        "test-harness/src/function_baseline_replay/mod.rs",
        &mut failures,
    );

    match directory_test_names(&dir, &[]) {
        Ok(names) => assert_test_names(
            &names,
            &REPLAY_TEST_NAMES,
            "test-harness/src/function_baseline_replay tests",
            &mut failures,
        ),
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "function_baseline_replay split:\n{}",
        failures.join("\n")
    );
}

#[test]
fn abi_test_helpers_are_deduplicated_without_splitting() {
    let root = repo_root();
    let tests_dir = root.join("sdk/abi-tests/tests");
    let mut failures = Vec::new();

    for (file, expected_names, current_lines) in DEDUPE_FILES {
        let path = tests_dir.join(file);
        if !path.is_file() {
            failures.push(format!("sdk/abi-tests/tests/{file} must exist"));
            continue;
        }
        let stem = file.strip_suffix(".rs").unwrap_or(file);
        let split_prefix = format!("{stem}_");
        match collect_rs_files(&tests_dir, &split_prefix) {
            Ok(extra) => {
                if !extra.is_empty() {
                    failures.push(format!(
                        "sdk/abi-tests/tests/{file} must remain a single file; found split sibling(s): {}",
                        extra
                            .iter()
                            .filter_map(|path| path.file_name().and_then(|n| n.to_str()))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
            }
            Err(error) => failures.push(error),
        }
        match read_normalized(&path) {
            Ok(text) => {
                let lines = text.lines().count();
                if lines >= current_lines {
                    failures.push(format!(
                        "sdk/abi-tests/tests/{file}: {lines} lines, expected fewer than {current_lines}"
                    ));
                }
                let names = collect_test_names(&text);
                assert_test_names(&names, expected_names, file, &mut failures);
                let cleaned = strip_rust_comments_and_strings(&text);
                let mock_calls = count_identifier_occurrences(&cleaned, "mock_sidecar_path");
                if mock_calls > 1 {
                    failures.push(format!(
                        "sdk/abi-tests/tests/{file}: mock_sidecar_path appears {mock_calls} times, expected at most 1"
                    ));
                }
                let fixture_calls = cleaned.matches("DriverConfigFixture::with_sidecar").count();
                if fixture_calls > 1 {
                    failures.push(format!(
                        "sdk/abi-tests/tests/{file}: DriverConfigFixture::with_sidecar appears {fixture_calls} times, expected at most 1"
                    ));
                }
            }
            Err(error) => failures.push(error),
        }
    }

    assert!(
        failures.is_empty(),
        "ABI test helper dedupe:\n{}",
        failures.join("\n")
    );
}

const DIALOG_MODULE_LINE_LIMIT: usize = 3000;
const DIALOG_TEST_COUNT: usize = 97;

const DIALOG_MODEL_PUBLIC_ITEMS: [&str; 19] = [
    "DialogField",
    "DialogTab",
    "ControlKind",
    "control_kind",
    "control_style",
    "TestStatus",
    "TestRequest",
    "ConnectionTester",
    "TestOutcome",
    "ScriptedConnectionTester",
    "EnumerationStatus",
    "EnumerateRequest",
    "Enumerator",
    "ScriptedEnumerator",
    "DialogModel",
    "MIN_LABEL_WIDTH",
    "LABEL_GAP",
    "label_column_width",
    "INTERNAL_ERROR_STATUS",
];

const DIALOG_WIN32_TEST_HOOKS: [&str; 17] = [
    "set_test_panic",
    "set_test_script",
    "set_headless",
    "set_show_message_hook",
    "set_class_name_override",
    "set_unregister_failures",
    "set_module_handle_failure",
    "record_hinstance",
    "record_window",
    "record_window_hinstance",
    "record_user_data_before_destroy",
    "record_window_alive_after_destroy",
    "record_status_text",
    "record_class_name",
    "record_class_during_loop",
    "render_probe",
    "test_model",
];

fn check_test_hook_is_cfg_test(source: &str, hook: &str) -> Result<(), String> {
    let plain = format!("fn {hook}(");
    let pub_super = format!("pub(super) fn {hook}(");
    let lines: Vec<&str> = source.lines().collect();
    let mut found = false;
    for (index, raw) in lines.iter().enumerate() {
        let line = raw.trim();
        if !(line.starts_with(&plain) || line.starts_with(&pub_super)) {
            continue;
        }
        found = true;
        let previous = lines[..index]
            .iter()
            .rev()
            .map(|line| line.trim())
            .find(|line| !line.is_empty());
        if previous != Some("#[cfg(test)]") {
            return Err(format!(
                "{hook}: defining line is not immediately preceded by #[cfg(test)]"
            ));
        }
    }
    if !found {
        return Err(format!("missing `fn {hook}`"));
    }
    Ok(())
}

#[test]
fn setup_dialog_is_split_into_model_and_win32_adapter() {
    let root = repo_root();
    let dir = root.join("sdk/src/setup_engine/dialog");
    let legacy = root.join("sdk/src/setup_engine/dialog.rs");
    let mod_rs = dir.join("mod.rs");
    let win32_rs = dir.join("win32.rs");
    let mut failures = Vec::new();

    if legacy.exists() {
        failures.push("sdk/src/setup_engine/dialog.rs must be removed".to_string());
    }
    assert_files_exist_non_empty(
        &[mod_rs.clone(), win32_rs.clone()],
        "sdk/src/setup_engine/dialog",
        &mut failures,
    );

    if mod_rs.is_file() {
        match read_normalized(&mod_rs) {
            Ok(text) => {
                if !declares_named_mod(&text, "win32") {
                    failures.push(
                        "sdk/src/setup_engine/dialog/mod.rs: missing `mod win32;`".to_string(),
                    );
                }
                let (explicit, globs) = collect_pub_use_names(&text);
                if !explicit.contains("Win32Dialog") && !globs.contains("win32") {
                    failures.push(
                        "sdk/src/setup_engine/dialog/mod.rs: missing `pub use` re-export of Win32Dialog"
                            .to_string(),
                    );
                }
                let defined = collect_pub_definitions(&text);
                for item in DIALOG_MODEL_PUBLIC_ITEMS {
                    if !defined.contains(item) {
                        failures.push(format!(
                            "sdk/src/setup_engine/dialog/mod.rs: missing public definition of {item}"
                        ));
                    }
                }
                if defined.contains("Win32Dialog") {
                    failures.push(
                        "sdk/src/setup_engine/dialog/mod.rs: must not define Win32Dialog (re-export it from win32)"
                            .to_string(),
                    );
                }
                let cleaned = strip_rust_comments_and_strings(&text);
                if contains_identifier(&cleaned, "windows_sys") {
                    failures.push(
                        "sdk/src/setup_engine/dialog/mod.rs: must not reference windows_sys"
                            .to_string(),
                    );
                }
                if contains_identifier(&cleaned, "unsafe") {
                    failures.push(
                        "sdk/src/setup_engine/dialog/mod.rs: must not contain unsafe".to_string(),
                    );
                }
                for hook in DIALOG_WIN32_TEST_HOOKS {
                    if contains_identifier(&cleaned, hook) {
                        failures.push(format!(
                            "sdk/src/setup_engine/dialog/mod.rs: references Win32 test hook {hook}"
                        ));
                    }
                }
            }
            Err(error) => failures.push(error),
        }
    }

    if win32_rs.is_file() {
        match read_normalized(&win32_rs) {
            Ok(text) => {
                let cleaned = strip_rust_comments_and_strings(&text);
                for identifier in ["Win32Dialog", "window_proc", "run"] {
                    if !contains_identifier(&cleaned, identifier) {
                        failures.push(format!(
                            "sdk/src/setup_engine/dialog/win32.rs: missing {identifier}"
                        ));
                    }
                }
                for hook in DIALOG_WIN32_TEST_HOOKS {
                    if let Err(error) = check_test_hook_is_cfg_test(&text, hook) {
                        failures.push(format!("sdk/src/setup_engine/dialog/win32.rs: {error}"));
                    }
                }
            }
            Err(error) => failures.push(error),
        }
    }

    let files = collect_rs_files_recursive(&dir);
    let mut total_tests = 0usize;
    for file in &files {
        match read_normalized(file) {
            Ok(text) => {
                let lines = text.lines().count();
                if lines >= DIALOG_MODULE_LINE_LIMIT {
                    failures.push(format!(
                        "{}: {lines} lines, expected under {DIALOG_MODULE_LINE_LIMIT}",
                        file.strip_prefix(&root).unwrap_or(file).display()
                    ));
                }
                total_tests += count_test_attributes(&text);
            }
            Err(error) => failures.push(error),
        }
    }
    if dir.is_dir() && total_tests != DIALOG_TEST_COUNT {
        failures.push(format!(
            "sdk/src/setup_engine/dialog: total #[test] count is {total_tests}, expected {DIALOG_TEST_COUNT}"
        ));
    }

    assert!(
        failures.is_empty(),
        "setup dialog split:\n{}",
        failures.join("\n")
    );
}
