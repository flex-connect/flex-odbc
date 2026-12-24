//! Function-level baselines captured from the SQL Server ODBC driver.
//!
//! `tools/sqlserver-baseline` (the `functions` command) runs the scenario
//! catalog against the installed SQL Server driver and writes
//! `test-data/expected/function-baselines.json`. This module validates the
//! checked-in document in CI (which has no SQL Server) and provides the matcher
//! used when replaying the scenarios against flex-odbc.

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The schema version this module understands.
pub const SCHEMA_VERSION: u32 = 1;

/// Every symbolic `SQLRETURN` the capture tool may emit.
pub const KNOWN_RETURNS: &[&str] = &[
    "SQL_SUCCESS",
    "SQL_SUCCESS_WITH_INFO",
    "SQL_NEED_DATA",
    "SQL_NO_DATA",
    "SQL_ERROR",
    "SQL_INVALID_HANDLE",
];

/// Scenarios the capture tool must produce. This is a completeness check on
/// the catalog, not a copy of the expectations, which live only in the JSON.
pub const REQUIRED_SCENARIOS: &[&str] = &[
    "set_env_attr_valid_odbc3",
    "set_env_attr_invalid_attribute",
    "set_env_attr_invalid_value",
    "set_env_attr_after_alloc_connect",
    "connect_empty_connection_string",
    "connect_reconnect",
    "connect_truncated_output",
    "disconnect_when_closed",
    "sqlconnect_empty_dsn",
    "driver_connect_dsn_not_found_noprompt",
    "sqlconnect_dsn_not_found",
    "driver_connect_registered_dsn_truncated_output",
    "driver_connect_registered_dsn_noprompt",
    "driver_connect_registered_dsn_explicit_server_wins",
    "sqlconnect_registered_dsn",
    "driver_connect_invalid_driver_completion",
    "driver_connect_noprompt_missing_required",
    "browse_connect_dsn_not_found",
    "free_env_with_live_dbc",
    "free_dbc_with_live_stmt",
    "diag_rec_iteration",
    "invalid_handle_prepare",
    "invalid_handle_free",
    "invalid_handle_get_diag",
    "alloc_stmt_on_allocated_connection",
    "alloc_stmt_with_null_output",
    "prepare_on_disconnected_connection",
    "prepare_execute_valid_select",
    "prepare_empty_string",
    "prepare_null_string",
    "prepare_invalid_sql",
    "execute_prepared_invalid_sql",
    "execute_before_prepare",
    "exec_direct_valid_select",
    "exec_direct_invalid_sql",
    "exec_direct_before_connect",
    "execute_after_exec_direct",
    "double_execute_after_prepare",
    "free_stmt_close_with_open_cursor",
    "free_stmt_close_without_cursor",
    "free_stmt_drop_then_use",
    "free_stmt_unbind",
    "free_stmt_reset_params",
    "free_stmt_invalid_option",
    "free_handle_stmt_double_free",
    "disconnect_with_live_statement",
    "alloc_stmt_after_disconnect",
    "free_handle_stmt",
    "free_handle_stmt_with_open_cursor",
    "exec_direct_empty_string",
    "exec_direct_null_sql",
    "exec_direct_explicit_length",
    "exec_direct_after_prepare",
    "num_result_cols_after_execute",
    "num_result_cols_country_revenue",
    "describe_col_identity",
    "describe_col_name",
    "describe_col_type",
    "describe_col_size",
    "describe_col_nullable",
    "row_count_for_select",
    "fetch_until_end",
    "fetch_before_execute",
    "get_data_by_column",
    "get_data_truncation",
    "close_cursor_then_fetch",
    "fetch_before_exec_direct",
    "fetch_empty_result_set",
    "get_data_before_fetch",
    "get_data_null_value",
    "get_data_invalid_column",
    "get_data_no_data_after_read",
    "get_data_buffer_length_zero",
    "free_stmt_close_then_fetch",
    "free_stmt_invalid_handle",
    "free_stmt_after_free",
    "free_stmt_after_disconnect",
    "close_cursor_without_cursor",
    "close_cursor_after_execute",
    "close_cursor_twice",
    "close_cursor_then_execute",
    "close_cursor_after_disconnect",
    "close_cursor_invalid_handle",
    "close_cursor_after_free",
    "set_cursor_name_allocated_statement",
    "set_cursor_name_prepared_statement",
    "set_cursor_name_rename_same_statement",
    "set_cursor_name_executed_cursor",
    "set_cursor_name_after_fetch",
    "set_cursor_name_after_close_cursor",
    "set_cursor_name_after_free_stmt_close",
    "set_cursor_name_duplicate",
    "set_cursor_name_duplicate_case_variant",
    "set_cursor_name_sqlcur_prefix",
    "set_cursor_name_sql_cur_prefix",
    "set_cursor_name_empty",
    "set_cursor_name_explicit_length",
    "set_cursor_name_length_18",
    "set_cursor_name_length_19",
    "set_cursor_name_length_32",
    "set_cursor_name_length_64",
    "set_cursor_name_length_128",
    "set_cursor_name_length_129",
    "set_cursor_name_length_256",
    "set_cursor_name_length_512",
    "set_cursor_name_persists_after_close_cursor",
    "set_cursor_name_released_on_free_handle",
    "set_cursor_name_null_name",
    "set_cursor_name_negative_length",
    "set_cursor_name_null_handle",
    "set_cursor_name_after_free",
    "set_cursor_name_w_allocated_statement",
    "set_cursor_name_w_prepared_statement",
    "set_cursor_name_w_explicit_length",
    "set_cursor_name_w_duplicate",
    "set_cursor_name_w_duplicate_case_variant",
    "set_cursor_name_w_sqlcur_prefix",
    "set_cursor_name_w_sql_cur_prefix",
    "set_cursor_name_w_length_18",
    "set_cursor_name_w_length_128",
    "set_cursor_name_w_length_129",
    "set_cursor_name_w_length_256",
    "set_cursor_name_w_non_ascii_length_128",
    "set_cursor_name_w_non_ascii_length_129",
    "set_cursor_name_w_non_bmp_length_128",
    "set_cursor_name_w_non_bmp_length_129",
    "set_cursor_name_w_non_bmp_duplicate",
    "set_cursor_name_w_executed_cursor",
    "set_cursor_name_w_after_fetch",
    "set_cursor_name_w_empty",
    "set_cursor_name_w_null_name",
    "set_cursor_name_w_negative_length",
    "set_cursor_name_w_null_handle",
    "set_cursor_name_w_after_free",
    "set_cursor_name_quoted_case_variant",
    "set_cursor_name_quoted_vs_bare",
    "set_cursor_name_quoted_duplicate",
    "set_cursor_name_quoted_space",
    "set_cursor_name_w_quoted_case_variant",
    "get_cursor_name_after_set",
    "get_cursor_name_after_rename",
    "get_cursor_name_prepared_after_set",
    "get_cursor_name_after_execute",
    "get_cursor_name_after_fetch",
    "get_cursor_name_after_close_cursor",
    "get_cursor_name_after_free_stmt_close",
    "get_cursor_name_truncated",
    "get_cursor_name_buffer_length_one",
    "get_cursor_name_exact_fit",
    "get_cursor_name_zero_buffer_length",
    "get_cursor_name_null_buffer",
    "get_cursor_name_default_allocated",
    "get_cursor_name_default_prepared",
    "get_cursor_name_default_after_execute",
    "get_cursor_name_after_disconnect",
    "get_cursor_name_null_handle",
    "get_cursor_name_after_free",
    "get_cursor_name_negative_buffer_length",
    "get_cursor_name_sql_nts_buffer_length",
    "get_cursor_name_ansi_multibyte_truncation",
    "get_cursor_name_w_after_set",
    "get_cursor_name_w_after_rename",
    "get_cursor_name_w_prepared_after_set",
    "get_cursor_name_w_after_execute",
    "get_cursor_name_w_after_fetch",
    "get_cursor_name_w_after_close_cursor",
    "get_cursor_name_w_after_free_stmt_close",
    "get_cursor_name_w_truncated",
    "get_cursor_name_w_buffer_length_one",
    "get_cursor_name_w_exact_fit",
    "get_cursor_name_w_zero_buffer_length",
    "get_cursor_name_w_null_buffer",
    "get_cursor_name_w_default_allocated",
    "get_cursor_name_w_default_prepared",
    "get_cursor_name_w_default_after_execute",
    "get_cursor_name_w_after_disconnect",
    "get_cursor_name_w_truncated_surrogate_pair",
    "get_cursor_name_w_non_ascii_round_trip",
    "get_cursor_name_w_non_ascii_truncated",
    "get_cursor_name_w_non_bmp_round_trip",
    "get_cursor_name_w_null_handle",
    "get_cursor_name_w_after_free",
    "get_cursor_name_w_negative_buffer_length",
    "get_cursor_name_w_sql_nts_buffer_length",
    "concurrency_limit_second_statement_busy",
    "concurrency_limit_close_cursor_releases",
    "concurrency_limit_free_stmt_close_releases",
    "describe_col_timestamp",
    "describe_col_date",
    "describe_col_time",
    "describe_col_bit",
    "describe_col_double",
    "get_data_integer_targets",
    "get_data_decimal_targets",
    "get_data_double_targets",
    "get_data_bit_targets",
    "get_data_varchar_to_wchar",
    "get_data_wvarchar_wchar_truncation",
    "get_data_timestamp_targets",
    "get_data_date_targets",
    "get_data_time_targets",
    "get_data_time_fraction_targets",
    "get_data_null_targets",
    "get_data_null_repeated",
    "get_data_null_indicator",
    "get_data_null_target",
    "get_data_null_target_zero_length",
    "fetch_scroll_next_forward_only",
    "fetch_scroll_prior_forward_only",
    "fetch_scroll_static_next",
    "fetch_scroll_static_prior",
    "fetch_scroll_static_absolute_zero",
    "fetch_scroll_static_absolute",
    "fetch_scroll_static_absolute_negative",
    "fetch_scroll_static_relative",
    "fetch_scroll_static_relative_overlap",
    "fetch_scroll_static_prior_overlap",
    "fetch_scroll_static_first",
    "fetch_scroll_static_last",
    "fetch_scroll_static_bookmark_off",
    "fetch_scroll_static_resume",
    "fetch_scroll_static_unknown_orientation",
    "fetch_scroll_before_execute",
    "fetch_scroll_executed_no_result",
    "fetch_scroll_absolute_non_scrollable",
    "fetch_scroll_mix_fetch_and_scroll",
    "fetch_scroll_row_number",
    "fetch_scroll_get_data_forward_only_rowset_two",
    "fetch_scroll_get_data_scrollable_rowset_two",
    "fetch_scroll_row_array_partial",
    "fetch_scroll_rows_fetched_zero_no_data",
    "fetch_scroll_row_bind_type",
    "fetch_scroll_row_bind_offset",
    "set_cursor_type_static",
    "set_cursor_type_keyset",
    "set_cursor_type_dynamic",
    "set_cursor_type_invalid",
    "set_cursor_scrollable_consistency",
    "set_cursor_sensitivity_insensitive",
    "set_cursor_sensitivity_sensitive",
    "set_concurrency_read_only",
    "set_concurrency_values",
    "set_concurrency_lock",
    "set_keyset_size_positive",
    "set_keyset_size_zero",
    "set_use_bookmarks_on",
    "set_use_bookmarks_invalid",
    "set_cursor_attr_state_gates",
    "set_cursor_type_prepared",
    "get_cursor_attrs_defaults",
    "rows_size_alias",
    "get_info_scroll_options_and_limits",
    "get_info_cursor_attributes_forward_static",
    "get_info_cursor_attributes_keyset_dynamic",
    "get_info_cursor_behavior",
    "extended_fetch_next",
    "extended_fetch_ard_array_size",
    "extended_fetch_partial_rowset",
    "extended_fetch_stmt_buffers_not_written",
    "extended_fetch_bind_offset_ignored",
    "extended_fetch_orientation_errors",
    "extended_fetch_row_warning_status_success",
    "extended_fetch_all_rows_error",
    "extended_fetch_mixing",
    "get_data_default_targets",
    "get_data_default_wvarchar_deviation",
    "get_data_numeric_target",
    "get_data_interval_targets",
    "get_data_interval_overflow",
    "get_data_interval_invalid",
    "get_data_char_to_numeric",
    "get_data_char_to_numeric_invalid",
    "get_data_char_to_temporal",
    "get_data_char_to_temporal_invalid",
    "get_data_null_new_targets",
    "get_data_read_state_fixed",
    "get_data_read_state_column_switch",
    "get_data_read_state_character_targets",
    "get_data_unknown_target",
    "get_data_negative_buffer",
    "set_use_bookmarks_fixed",
    "set_use_bookmarks_open_cursor",
    "set_use_bookmarks_prepared",
    "bind_bookmark_off",
    "bind_bookmark_variable_target_mismatch",
    "bind_bookmark_fixed_target_mismatch",
    "bind_bookmark_variable_short_length",
    "bind_bookmark_variable_forward_only",
    "fetch_scroll_static_bookmark_roundtrip",
    "fetch_scroll_static_bookmark_offset",
    "fetch_scroll_static_bookmark_null_ptr",
    "fetch_scroll_static_bookmark_zero",
    "fetch_scroll_static_bookmark_out_of_range",
    "fetch_scroll_static_bookmark_forward_only",
    "get_data_bookmark_variable",
    "get_data_bookmark_wrong_target",
    "get_data_bookmark_off",
    "extended_fetch_bookmark_invalid",
    "get_info_bookmark_support",
    "alloc_desc_on_connected_connection",
    "alloc_desc_on_allocated_connection",
    "alloc_desc_after_disconnect",
    "alloc_desc_null_output",
    "free_desc_handle",
    "free_desc_handle_twice",
    "free_dbc_with_live_desc",
    "disconnect_with_live_desc",
    "alloc_desc_from_env_parent",
    "alloc_desc_from_null_parent",
    "get_desc_field_alloc_type_implicit",
    "get_desc_field_alloc_type_explicit",
    "get_desc_field_header_defaults",
    "get_desc_field_header_with_rec_number",
    "get_desc_field_explicit_descriptor_empty",
    "get_desc_field_ird_metadata_after_execute",
    "get_desc_field_ird_names_after_execute",
    "get_desc_field_ird_after_prepare",
    "get_desc_field_ird_after_close_cursor",
    "get_desc_field_ird_before_prepare",
    "get_desc_field_ard_binding_after_bind_col",
    "get_desc_field_ard_count_after_bind",
    "get_desc_field_apd_binding_after_bind_param",
    "get_desc_field_ipd_parameter_type_after_bind_param",
    "get_desc_field_invalid_handle",
    "get_desc_field_wrong_handle_type",
    "get_desc_field_negative_rec_number",
    "get_desc_field_bookmark_rec_number_ird",
    "get_desc_field_unknown_field_identifier",
    "get_desc_field_negative_buffer_length",
    "get_desc_field_character_truncation",
    "get_stmt_attr_implicit_descriptor_handles",
    "set_stmt_attr_implicit_descriptors_read_only",
    "set_stmt_attr_app_descriptor_assignment",
    "set_desc_field_explicit_header_round_trip",
    "set_desc_field_explicit_record_round_trip",
    "set_desc_field_explicit_count_growth",
    "set_desc_field_negative_rec_number",
    "set_desc_field_ipd_bookmark_rec_number",
    "set_desc_field_unknown_field_identifier",
    "set_desc_field_read_only_alloc_type",
    "set_desc_field_ird_read_only",
    "set_desc_field_ipd_name_character",
    "set_desc_field_numeric_ignores_buffer_length",
    "set_desc_field_ard_pointers_after_bind_col",
    "set_desc_field_apd_octet_length_after_bind_param",
    "set_desc_field_rows_processed_ptr_ird",
    "set_desc_field_rows_processed_ptr_ipd",
    "set_desc_field_array_status_ptr_implicit",
    "set_desc_field_header_ignores_rec_number",
    "set_desc_field_negative_character_buffer_length",
    "set_desc_field_invalid_handle",
    "set_desc_field_wrong_handle_type",
    "get_desc_field_w_ird_names_after_execute",
    "get_desc_field_w_ird_metadata_after_execute",
    "get_desc_field_w_ard_binding_after_bind_col",
    "get_desc_field_w_header_defaults",
    "get_desc_field_w_header_with_rec_number",
    "get_desc_field_w_ird_before_prepare",
    "get_desc_field_w_ird_after_close_cursor",
    "get_desc_field_w_negative_rec_number",
    "get_desc_field_w_bookmark_rec_number_ird",
    "get_desc_field_w_unknown_field_identifier",
    "get_desc_field_w_negative_buffer_length",
    "get_desc_field_w_odd_buffer_length",
    "get_desc_field_w_character_null_value_ptr",
    "get_desc_field_w_character_truncation",
    "get_desc_field_w_truncation_across_surrogate",
    "set_desc_field_w_ipd_name_bmp_accent",
    "set_desc_field_w_ipd_name_surrogate_pair",
    "set_desc_field_w_ipd_name_nts",
    "set_desc_field_w_negative_character_buffer_length",
    "set_desc_field_w_odd_character_buffer_length",
    "set_desc_field_w_character_buffer_length_includes_terminator",
    "set_desc_field_w_explicit_header_round_trip",
    "set_desc_field_w_explicit_record_round_trip",
    "set_desc_field_w_numeric_ignores_buffer_length",
    "set_desc_field_w_negative_rec_number",
    "set_desc_field_w_read_only_alloc_type",
    "set_desc_field_w_ird_read_only",
    "set_desc_field_w_invalid_handle",
    "copy_desc_explicit_to_explicit_round_trip",
    "copy_desc_ard_to_apd",
    "copy_desc_ird_to_ipd_after_execute",
    "copy_desc_ard_to_explicit_descriptor",
    "copy_desc_source_ird_before_prepare",
    "copy_desc_source_ird_after_prepare",
    "copy_desc_source_ipd_before_prepare",
    "copy_desc_target_ird",
    "copy_desc_null_source",
    "copy_desc_null_target",
    "copy_desc_wrong_handle_type",
    "copy_desc_stale_source",
    "copy_desc_stale_target",
    "copy_desc_apd_to_ipd_data_ptr_inconsistent",
    "copy_desc_apd_to_ipd_data_ptr_consistent",
    "copy_desc_ard_to_apd_executes_parameter",
    "get_desc_rec_ird_after_prepare",
    "get_desc_rec_ird_after_execute",
    "get_desc_rec_ird_datetime_subtype",
    "get_desc_rec_ard_after_bind_col",
    "get_desc_rec_apd_after_bind_param",
    "get_desc_rec_explicit_round_trip",
    "get_desc_rec_explicit_defaults",
    "get_desc_rec_name_truncation",
    "get_desc_rec_null_output_pointers",
    "get_desc_rec_null_name_returns_length",
    "get_desc_rec_undefined_application_fields",
    "get_desc_rec_bookmark_rec_number_ird",
    "get_desc_rec_bookmark_rec_number_ipd",
    "get_desc_rec_bookmark_rec_number_application",
    "get_desc_rec_negative_rec_number",
    "get_desc_rec_past_count",
    "get_desc_rec_ird_before_prepare",
    "get_desc_rec_ird_after_close_cursor",
    "get_desc_rec_ird_after_prepared_close_cursor",
    "get_desc_rec_negative_buffer_length",
    "get_desc_rec_zero_buffer_length",
    "get_desc_rec_invalid_handle",
    "get_desc_rec_wrong_handle_type",
    "get_desc_rec_w_ird_names_after_execute",
    "get_desc_rec_w_ird_metadata_after_execute",
    "get_desc_rec_w_ird_datetime_subtype",
    "get_desc_rec_w_ard_after_bind_col",
    "get_desc_rec_w_apd_after_bind_param",
    "get_desc_rec_w_explicit_round_trip",
    "get_desc_rec_w_explicit_defaults",
    "get_desc_rec_w_name_truncation",
    "get_desc_rec_w_null_output_pointers",
    "get_desc_rec_w_null_name_returns_length",
    "get_desc_rec_w_undefined_application_fields",
    "get_desc_rec_w_bookmark_rec_number_ird",
    "get_desc_rec_w_bookmark_rec_number_ipd",
    "get_desc_rec_w_bookmark_rec_number_application",
    "get_desc_rec_w_negative_rec_number",
    "get_desc_rec_w_past_count",
    "get_desc_rec_w_ird_before_prepare",
    "get_desc_rec_w_ird_after_close_cursor",
    "get_desc_rec_w_ird_after_prepared_close_cursor",
    "get_desc_rec_w_negative_buffer_length",
    "get_desc_rec_w_zero_buffer_length",
    "get_desc_rec_w_odd_buffer_length",
    "get_desc_rec_w_truncation_across_surrogate",
    "get_desc_rec_w_invalid_handle",
    "get_desc_rec_w_wrong_handle_type",
    "set_desc_rec_explicit_record_round_trip",
    "set_desc_rec_explicit_numeric_precision_scale",
    "set_desc_rec_explicit_count_growth",
    "set_desc_rec_null_pointers",
    "set_desc_rec_implicit_ard_round_trip",
    "set_desc_rec_ard_null_data_ptr_unbinds",
    "set_desc_rec_implicit_apd_rec_zero",
    "set_desc_rec_negative_rec_number",
    "set_desc_rec_ipd_bookmark_rec_number",
    "set_desc_rec_ird_handle",
    "set_desc_rec_invalid_handle",
    "set_desc_rec_wrong_handle_type",
    "set_desc_rec_datetime_subtype_timestamp",
    "set_desc_rec_interval_subtype",
    "set_desc_rec_implicit_ard_bookmark_rec_number",
    "set_desc_rec_explicit_bookmark_rec_number",
    "set_desc_rec_inconsistent_length",
    "set_desc_rec_negative_length",
    "set_desc_rec_ipd_inconsistent_length",
    "set_desc_rec_explicit_fixed_length_consistent",
    "set_desc_field_data_ptr_inconsistent_length",
    "set_desc_field_ipd_data_ptr_inconsistent",
    "set_desc_field_ipd_data_ptr_not_stored",
    "set_desc_field_ird_data_ptr_no_check",
    "set_desc_field_explicit_numeric_fields_round_trip",
    "set_desc_field_ard_numeric_fields_round_trip",
    "set_desc_field_apd_numeric_fields_round_trip",
    "set_desc_field_ipd_numeric_fields_round_trip",
    "set_desc_field_num_prec_radix_application_descriptors",
    "set_desc_field_num_prec_radix_ipd",
    "set_desc_field_ipd_unnamed_named_rejected",
    "set_desc_field_ipd_parameter_type_invalid",
    "set_desc_field_ird_numeric_field_read_only",
    "set_desc_field_application_descriptor_implementation_fields_rejected",
    "set_stmt_attr_app_desc_assignment_round_trip",
    "set_stmt_attr_app_desc_revert_to_implicit",
    "set_stmt_attr_app_row_desc_implicit_apd",
    "free_desc_dissociates_app_descriptors",
    "num_result_cols_before_execute",
    "num_result_cols_after_non_query",
    "num_result_cols_after_failed_execute",
    "num_result_cols_after_close_cursor",
    "num_result_cols_after_free_stmt_close",
    "num_result_cols_after_disconnect",
    "num_result_cols_null_output",
    "num_result_cols_null_output_direct",
    "num_result_cols_invalid_handle",
    "describe_col_bookmark_zero",
    "describe_col_column_out_of_range",
    "describe_col_before_execute",
    "describe_col_after_close_cursor",
    "describe_col_after_free_stmt_close",
    "describe_col_after_non_query",
    "describe_col_after_disconnect",
    "describe_col_name_truncated",
    "describe_col_null_name_buffer",
    "describe_col_null_handle",
    "describe_col_after_free_stmt_drop",
    "col_attribute_core_integer",
    "col_attribute_info_integer",
    "col_attribute_character_integer",
    "col_attribute_core_varchar",
    "col_attribute_core_wvarchar",
    "col_attribute_core_decimal",
    "col_attribute_core_timestamp",
    "col_attribute_core_bit",
    "col_attribute_core_double",
    "col_attribute_nullable",
    "col_attribute_count_after_non_query",
    "col_attribute_after_non_query",
    "col_attribute_before_execute",
    "col_attribute_after_close_cursor",
    "col_attribute_after_free_stmt_close",
    "col_attribute_column_zero",
    "col_attribute_column_out_of_range",
    "col_attribute_invalid_field",
    "col_attribute_after_disconnect",
    "col_attribute_null_handle",
    "col_attribute_after_free_stmt_drop",
    "col_attribute_name_truncated",
    "col_attribute_null_character_buffer",
    "col_attribute_count_ignores_column",
    "col_attribute_unnamed_expression",
    "col_attribute_negative_buffer_length",
    "col_attribute_null_numeric_output",
    "describe_col_negative_buffer_length",
    "describe_col_null_outputs",
    "row_count_before_execute",
    "row_count_after_close_cursor",
    "row_count_after_free_stmt_close",
    "row_count_after_failed_execute",
    "row_count_empty_result_set",
    "row_count_after_disconnect",
    "row_count_null_handle",
    "row_count_after_update",
    "row_count_after_zero_row_update",
    "row_count_after_execute_update",
    "bind_col_char_target",
    "bind_col_wchar_target",
    "bind_col_integer_target",
    "bind_col_double_target",
    "bind_col_bit_target",
    "bind_col_timestamp_target",
    "bind_col_two_columns",
    "bind_col_null_value",
    "bind_col_null_value_no_indicator",
    "bind_col_char_truncation",
    "bind_col_unbind_null_target",
    "bind_col_unbind_free_stmt",
    "bind_col_rebind",
    "bind_col_across_close_cursor",
    "bind_col_across_free_stmt_close",
    "bind_col_get_data_after_fetch",
    "bind_col_column_zero",
    "bind_col_column_out_of_range",
    "bind_col_unknown_c_type",
    "bind_col_deferred_c_types",
    "bind_col_negative_buffer_length",
    "bind_col_stale_handle",
    "bind_col_after_disconnect",
    "bind_col_null_handle",
    "bind_col_default_target",
    "bind_col_default_wvarchar_deviation",
    "bind_col_numeric_target",
    "bind_col_interval_targets",
    "bind_col_char_to_numeric",
    "bind_col_char_to_temporal",
    "bind_col_decimal_to_char",
    "bind_col_null_new_targets",
    "bind_parameter_input_integer",
    "bind_parameter_input_character",
    "bind_parameter_rebind_same_number",
    "bind_parameter_parameter_number_grows_count",
    "bind_parameter_parameter_number_zero",
    "bind_parameter_output_kind",
    "bind_parameter_input_output_kind",
    "bind_parameter_streamed_output_kinds",
    "bind_parameter_invalid_kind",
    "bind_parameter_unknown_value_type",
    "bind_parameter_deferred_c_types",
    "bind_parameter_unknown_sql_type",
    "bind_parameter_negative_buffer_length",
    "bind_parameter_null_indicator",
    "bind_parameter_null_value_and_indicator",
    "bind_parameter_null_value_ordinary_indicator",
    "bind_parameter_null_value_null_data",
    "bind_parameter_null_value_data_at_exec",
    "bind_parameter_negative_decimal_digits_ignored",
    "bind_parameter_negative_decimal_digits_numeric",
    "bind_parameter_column_size_ignored_for_integer",
    "bind_parameter_column_size_out_of_range_character",
    "bind_parameter_execute_character_integer",
    "bind_parameter_execute_character_varchar",
    "bind_parameter_execute_integer",
    "bind_parameter_execute_double",
    "bind_parameter_execute_double_to_decimal",
    "bind_parameter_execute_float",
    "bind_parameter_execute_timestamp",
    "bind_parameter_execute_date",
    "bind_parameter_execute_time",
    "bind_parameter_execute_date_to_timestamp",
    "bind_parameter_execute_null",
    "bind_parameter_execute_input_output_value",
    "bind_parameter_execute_output_value",
    "bind_parameter_execute_default_integer",
    "bind_parameter_execute_default_varchar",
    "bind_parameter_execute_default_decimal",
    "bind_parameter_execute_default_double",
    "bind_parameter_execute_default_float",
    "bind_parameter_execute_default_timestamp",
    "bind_parameter_execute_default_input_output",
    "bind_parameter_execute_default_output",
    "bind_parameter_execute_output_binary",
    "bind_parameter_execute_output_numeric",
    "bind_parameter_execute_output_guid",
    "bind_col_before_exec_direct",
    "bind_col_before_prepare_execute",
    "bind_col_before_execute_column_out_of_range",
    "bind_col_before_prepare_execute_column_out_of_range",
    "get_info_driver_name",
    "get_info_driver_ver",
    "get_info_driver_odbc_ver",
    "get_info_dbms_name",
    "get_info_dbms_ver",
    "get_info_getdata_extensions",
    "get_info_max_concurrent_activities",
    "get_info_active_statements",
    "get_info_name_truncated",
    "get_info_buffer_length_zero",
    "get_info_null_info_value",
    "get_info_invalid_info_type",
    "get_info_before_connect",
    "get_info_after_disconnect",
    "get_info_negative_buffer_length",
    "get_info_invalid_handle",
    "get_info_default_row_updates_yn",
    "get_info_default_search_pattern_escape",
    "get_info_default_max_driver_connections",
    "get_info_default_string_functions",
    "get_info_string_functions",
    "get_info_default_async_mode",
    "get_info_default_driver_hdbc",
    "get_info_reserved_undefined_info_type",
    "get_info_driver_specific_info_type",
    "get_info_group_by",
    "get_info_max_columns_in_group_by",
    "get_info_max_columns_in_order_by",
    "get_info_max_columns_in_select",
    "get_info_oj_capabilities",
    "get_info_column_alias",
    "get_info_max_identifier_len",
    "get_info_identifier_quote_char",
    "get_info_sql92_relational_join_operators",
    "get_info_sql92_value_expressions",
    "get_info_convert_functions",
    "get_info_convert_bigint",
    "get_info_convert_binary",
    "get_info_convert_bit",
    "get_info_convert_char",
    "get_info_convert_date",
    "get_info_convert_decimal",
    "get_info_convert_double",
    "get_info_convert_float",
    "get_info_convert_integer",
    "get_info_convert_longvarchar",
    "get_info_convert_numeric",
    "get_info_convert_real",
    "get_info_convert_smallint",
    "get_info_convert_time",
    "get_info_convert_timestamp",
    "get_info_convert_tinyint",
    "get_info_convert_varbinary",
    "get_info_convert_varchar",
    "get_info_convert_longvarbinary",
    "get_info_convert_wchar",
    "get_info_convert_interval_day_time",
    "get_info_convert_interval_year_month",
    "get_info_convert_wlongvarchar",
    "get_info_convert_wvarchar",
    "get_info_convert_guid",
    "get_info_numeric_functions",
    "get_info_timedate_functions",
    "get_info_system_functions",
    "get_info_timedate_add_intervals",
    "get_info_timedate_diff_intervals",
    "get_info_order_by_columns_in_select",
    "get_info_sql_conformance",
    "get_info_odbc_interface_conformance",
    "get_info_catalog_name",
    "get_info_catalog_name_separator",
    "get_info_catalog_location",
    "get_info_catalog_usage",
    "get_info_schema_usage",
    "get_info_max_catalog_name_len",
    "get_info_max_schema_name_len",
    "get_info_max_table_name_len",
    "get_info_max_column_name_len",
    "get_info_catalog_term",
    "get_info_schema_term",
    "get_info_table_term",
    "get_info_txn_capable",
    "prepare_after_exec_direct",
    "prepare_twice",
    "prepare_after_open_cursor",
    "prepare_after_open_cursor_no_fetch",
    "prepare_after_close_cursor",
    "prepare_explicit_length",
    "prepare_negative_length",
    "prepare_null_handle",
    "num_result_cols_after_prepare",
    "num_result_cols_after_prepare_non_query",
    "describe_col_after_prepare",
    "col_attribute_after_prepare",
    "row_count_after_prepare",
    "get_data_after_prepare",
    "close_cursor_after_prepare",
    "free_stmt_close_after_prepare",
    "prepare_one_parameter_marker",
    "prepare_many_parameter_markers",
    "prepare_marker_in_string_literal",
    "prepare_marker_in_quoted_identifiers",
    "prepare_marker_in_line_comment",
    "prepare_marker_in_block_comment",
    "exec_direct_unbound_parameter_marker",
    "execute_after_close_cursor",
    "execute_after_close_fetched",
    "execute_after_free_stmt_close",
    "execute_after_exec_direct_then_prepare",
    "execute_after_exec_direct_non_query",
    "execute_non_query_twice",
    "execute_with_open_cursor_fetched",
    "execute_null_handle",
    "num_result_cols_after_execute_close",
    "describe_col_after_execute_close",
    "col_attribute_after_execute_close",
    "row_count_after_execute",
    "row_count_after_execute_empty_result",
    "row_count_after_execute_non_query",
    "fetch_after_execute_prepared",
    "execute_empty_string_prepared",
    "more_results_direct_two_result_sets",
    "more_results_prepared_two_result_sets",
    "more_results_direct_discards_unfetched_set",
    "more_results_prepared_discards_unfetched_set",
    "more_results_direct_row_count_only_intermediate",
    "more_results_zero_row_searched_dml",
    "more_results_last_and_repeat_no_data",
    "more_results_close_cursor_discards_prepared",
    "more_results_free_stmt_close_discards_prepared",
    "more_results_close_cursor_discards_direct",
    "more_results_free_stmt_close_discards_direct",
    "more_results_idle_statement",
    "more_results_prepared_not_executed",
    "more_results_after_close_cursor_no_cursor",
    "more_results_execute_open_cursor",
    "get_functions_supported",
    "get_functions_unsupported",
    "get_functions_invalid_id",
    "get_functions_odbc3_all",
    "get_functions_all",
    "get_functions_before_connect",
    "get_functions_after_disconnect",
    "get_functions_null_handle",
    "get_type_info_all_types",
    "get_type_info_integer",
    "get_type_info_decimal",
    "get_type_info_double",
    "get_type_info_bit",
    "get_type_info_varchar",
    "get_type_info_wvarchar",
    "get_type_info_timestamp",
    "get_type_info_unknown_type",
    "get_type_info_invalid_type",
    "get_type_info_after_disconnect",
    "get_type_info_null_handle",
    "get_type_info_with_open_cursor",
    "get_type_info_after_prepare",
    "get_type_info_then_metadata",
    "get_type_info_then_fetch",
    "sql_tables_all",
    "sql_tables_exact",
    "sql_tables_wildcard",
    "sql_tables_no_match",
    "sql_tables_table_type",
    "sql_tables_null_vs_empty",
    "sql_tables_open_cursor",
    "sql_tables_after_prepare",
    "sql_tables_then_metadata",
    "sql_tables_then_fetch",
    "sql_tables_null_handle",
    "sql_tables_empty_schema_null_table",
    "sql_tables_empty_schema_empty_table",
    "sql_tables_schema_wildcard",
    "sql_tables_all_catalogs",
    "sql_columns_all",
    "sql_columns_table",
    "sql_columns_table_wildcard",
    "sql_columns_column",
    "sql_columns_column_wildcard",
    "sql_columns_no_match",
    "sql_columns_null_vs_empty",
    "sql_columns_open_cursor",
    "sql_columns_after_prepare",
    "sql_columns_then_metadata",
    "sql_columns_then_fetch",
    "sql_columns_null_handle",
    "sql_primary_keys_all",
    "sql_primary_keys_table",
    "sql_primary_keys_table_orders",
    "sql_primary_keys_table_wildcard",
    "sql_primary_keys_schema",
    "sql_primary_keys_schema_no_match",
    "sql_primary_keys_catalog",
    "sql_primary_keys_catalog_no_match",
    "sql_primary_keys_no_match",
    "sql_primary_keys_null_vs_empty",
    "sql_primary_keys_negative_length",
    "sql_primary_keys_open_cursor",
    "sql_primary_keys_after_prepare",
    "sql_primary_keys_then_metadata",
    "sql_primary_keys_then_fetch",
    "sql_primary_keys_null_handle",
    "sql_foreign_keys_both_null",
    "sql_foreign_keys_pk_table",
    "sql_foreign_keys_fk_table",
    "sql_foreign_keys_both_tables",
    "sql_foreign_keys_pk_table_wildcard",
    "sql_foreign_keys_schema",
    "sql_foreign_keys_schema_no_match",
    "sql_foreign_keys_catalog",
    "sql_foreign_keys_catalog_no_match",
    "sql_foreign_keys_no_match",
    "sql_foreign_keys_null_vs_empty",
    "sql_foreign_keys_negative_length",
    "sql_foreign_keys_open_cursor",
    "sql_foreign_keys_after_prepare",
    "sql_foreign_keys_then_metadata",
    "sql_foreign_keys_then_fetch",
    "sql_foreign_keys_null_handle",
    "sql_statistics_table",
    "sql_statistics_table_orders",
    "sql_statistics_unique_only",
    "sql_statistics_reserved_ensure",
    "sql_statistics_table_percent_literal",
    "sql_statistics_table_underscore_literal",
    "sql_statistics_schema",
    "sql_statistics_schema_no_match",
    "sql_statistics_catalog",
    "sql_statistics_catalog_no_match",
    "sql_statistics_no_match",
    "sql_statistics_all",
    "sql_statistics_null_vs_empty",
    "sql_statistics_negative_length",
    "sql_statistics_open_cursor",
    "sql_statistics_after_prepare",
    "sql_statistics_then_metadata",
    "sql_statistics_then_fetch",
    "sql_statistics_after_disconnect",
    "sql_statistics_stale_handle",
    "sql_statistics_null_handle",
    "sql_procedures_all",
    "sql_procedures_catalog",
    "sql_procedures_catalog_no_match",
    "sql_procedures_catalog_percent_literal",
    "sql_procedures_schema",
    "sql_procedures_schema_pattern_percent",
    "sql_procedures_schema_no_match",
    "sql_procedures_proc",
    "sql_procedures_proc_pattern_percent",
    "sql_procedures_proc_pattern_underscore",
    "sql_procedures_proc_no_match",
    "sql_procedures_null_vs_empty",
    "sql_procedures_negative_length",
    "sql_procedures_open_cursor",
    "sql_procedures_after_prepare",
    "sql_procedures_then_metadata",
    "sql_procedures_then_fetch",
    "sql_procedures_after_disconnect",
    "sql_procedures_stale_handle",
    "sql_procedures_null_handle",
    "sql_procedure_columns_all",
    "sql_procedure_columns_catalog",
    "sql_procedure_columns_catalog_no_match",
    "sql_procedure_columns_catalog_percent_literal",
    "sql_procedure_columns_schema",
    "sql_procedure_columns_schema_pattern_percent",
    "sql_procedure_columns_schema_no_match",
    "sql_procedure_columns_proc",
    "sql_procedure_columns_proc_pattern_percent",
    "sql_procedure_columns_proc_pattern_underscore",
    "sql_procedure_columns_proc_no_match",
    "sql_procedure_columns_column",
    "sql_procedure_columns_column_pattern_percent",
    "sql_procedure_columns_column_pattern_underscore",
    "sql_procedure_columns_column_no_match",
    "sql_procedure_columns_null_vs_empty",
    "sql_procedure_columns_negative_length",
    "sql_procedure_columns_open_cursor",
    "sql_procedure_columns_after_prepare",
    "sql_procedure_columns_then_metadata",
    "sql_procedure_columns_then_fetch",
    "sql_procedure_columns_after_disconnect",
    "sql_procedure_columns_stale_handle",
    "sql_procedure_columns_null_handle",
    "sql_procedure_columns_catalog_empty",
    "sql_table_privileges_all",
    "sql_table_privileges_catalog",
    "sql_table_privileges_catalog_no_match",
    "sql_table_privileges_catalog_percent_literal",
    "sql_table_privileges_schema",
    "sql_table_privileges_schema_pattern_percent",
    "sql_table_privileges_schema_no_match",
    "sql_table_privileges_table",
    "sql_table_privileges_table_pattern_percent",
    "sql_table_privileges_table_pattern_underscore",
    "sql_table_privileges_table_no_match",
    "sql_table_privileges_combined",
    "sql_table_privileges_null_vs_empty",
    "sql_table_privileges_negative_length",
    "sql_table_privileges_open_cursor",
    "sql_table_privileges_after_prepare",
    "sql_table_privileges_then_metadata",
    "sql_table_privileges_then_fetch",
    "sql_table_privileges_after_disconnect",
    "sql_table_privileges_stale_handle",
    "sql_table_privileges_null_handle",
    "native_sql_passthrough",
    "native_sql_explicit_length_prefix",
    "native_sql_explicit_length_zero",
    "native_sql_exact_fit",
    "native_sql_truncated",
    "native_sql_zero_buffer_length",
    "native_sql_null_output",
    "native_sql_negative_buffer_length_null_output",
    "native_sql_unconnected_connection",
    "native_sql_after_disconnect",
    "native_sql_null_input",
    "native_sql_negative_text_length",
    "native_sql_negative_buffer_length",
    "native_sql_null_handle",
    "native_sql_after_free",
    "native_sql_escape_clause",
    "native_sql_w_passthrough",
    "native_sql_w_explicit_length_prefix",
    "native_sql_w_explicit_text_length_units",
    "native_sql_w_explicit_length_zero",
    "native_sql_w_exact_fit",
    "native_sql_w_truncated",
    "native_sql_w_zero_buffer_length",
    "native_sql_w_null_output",
    "native_sql_w_negative_buffer_length_null_output",
    "native_sql_w_unconnected_connection",
    "native_sql_w_after_disconnect",
    "native_sql_w_non_bmp_round_trip",
    "native_sql_w_truncated_surrogate_pair",
    "native_sql_w_null_input",
    "native_sql_w_negative_text_length",
    "native_sql_w_negative_buffer_length",
    "native_sql_w_null_handle",
    "native_sql_w_escape_clause",
    "sql_column_privileges_all",
    "sql_column_privileges_catalog",
    "sql_column_privileges_catalog_no_match",
    "sql_column_privileges_catalog_percent_literal",
    "sql_column_privileges_schema",
    "sql_column_privileges_schema_no_match",
    "sql_column_privileges_schema_percent_literal",
    "sql_column_privileges_table",
    "sql_column_privileges_table_percent_literal",
    "sql_column_privileges_table_no_match",
    "sql_column_privileges_column",
    "sql_column_privileges_column_pattern_percent",
    "sql_column_privileges_column_pattern_underscore",
    "sql_column_privileges_column_no_match",
    "sql_column_privileges_combined",
    "sql_column_privileges_null_vs_empty",
    "sql_column_privileges_table_name_null",
    "sql_column_privileges_negative_length",
    "sql_column_privileges_open_cursor",
    "sql_column_privileges_after_prepare",
    "sql_column_privileges_then_metadata",
    "sql_column_privileges_then_fetch",
    "sql_column_privileges_after_disconnect",
    "sql_column_privileges_stale_handle",
    "sql_column_privileges_null_handle",
    "sql_special_columns_best_rowid_customers",
    "sql_special_columns_best_rowid_orders",
    "sql_special_columns_rowver",
    "sql_special_columns_nullable",
    "sql_special_columns_scope_transaction",
    "sql_special_columns_scope_session",
    "sql_special_columns_catalog",
    "sql_special_columns_catalog_no_match",
    "sql_special_columns_schema",
    "sql_special_columns_schema_no_match",
    "sql_special_columns_null_vs_empty_names",
    "sql_special_columns_no_match",
    "sql_special_columns_table_percent_literal",
    "sql_special_columns_table_underscore_literal",
    "sql_special_columns_invalid_identifier_type",
    "sql_special_columns_invalid_scope",
    "sql_special_columns_invalid_nullable",
    "sql_special_columns_open_cursor",
    "sql_special_columns_after_prepare",
    "sql_special_columns_then_metadata",
    "sql_special_columns_then_fetch",
    "sql_special_columns_negative_length",
    "sql_special_columns_null_table",
    "sql_special_columns_null_handle",
    "sql_special_columns_stale_handle",
    "sql_special_columns_after_disconnect",
    "fetch_executed_no_result",
    "get_data_executed_no_result",
    "diag_cursor_row_count_static_exec_direct",
    "diag_cursor_row_count_static_execute",
    "diag_cursor_row_count_forward_only",
    "diag_cursor_row_count_before_execute",
    "diag_cursor_row_count_after_close",
    "get_info_cursor_attributes2_crc_bits",
    "param_data_length_known_multi_chunk",
    "param_data_unknown_length",
    "param_data_two_parameters_order",
    "param_data_prepared_path",
    "param_data_null_value_ptr",
    "param_data_zero_row_searched_dml",
    "param_data_wrong_state",
    "put_data_null_value",
    "put_data_negative_length",
    "put_data_null_data_ptr",
    "put_data_multiple_non_character",
    "put_data_null_then_data",
    "put_data_wrong_state",
    "put_data_insert_multi_chunk_verified",
];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaselineDocument {
    pub schema_version: u32,
    pub captured_with: CapturedWith,
    pub scenarios: Vec<Scenario>,
}

/// The driver and server that produced the baselines. Never contains credentials.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapturedWith {
    pub tool: String,
    pub driver: String,
    pub driver_version: String,
    pub dbms_name: String,
    pub dbms_version: String,
    pub server: String,
    pub database: String,
    pub odbc_version: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scenario {
    pub name: String,
    pub phase: u32,
    pub replay: String,
    pub portability: String,
    pub steps: Vec<Step>,
}

/// One ODBC call and the response SQL Server returned.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: String,
    pub call: String,
    pub role: String,
    pub args: serde_json::Value,
    #[serde(rename = "return")]
    pub return_symbol: String,
    pub return_code: i16,
    pub sql_state: Option<String>,
    pub native_error: Option<i32>,
    pub message: Option<String>,
    pub origin: String,
    #[serde(rename = "match")]
    pub match_fields: Vec<String>,
    pub result: Option<serde_json::Value>,
    pub diagnostics: Option<Vec<Diagnostic>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub sql_state: String,
    pub native_error: i32,
    pub message: String,
}

/// The outcome of replaying one call through flex-odbc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActualOutcome {
    pub return_code: i16,
    pub sql_state: Option<String>,
    pub native_error: Option<i32>,
    pub message: Option<String>,
    /// Output values the step captured in `result` (column counts, row
    /// counts, indicators, text). Produced by the replay runner when the
    /// call exposes them; required when the step matches on `result`.
    pub result: Option<serde_json::Value>,
}

/// Path to the checked-in function baselines.
pub fn baselines_path() -> PathBuf {
    crate::query_baselines::data_dir()
        .join("expected")
        .join("function-baselines.json")
}

/// Read and deserialize a baseline document.
pub fn load(path: &Path) -> Result<BaselineDocument, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

/// Assert the fields named by the step's `match` policy.
///
/// Captured values that are not named (SQL Server message text, native errors,
/// and driver-specific states) are advisory: they are recorded for reference,
/// never compared.
pub fn step_matches(step: &Step, actual: &ActualOutcome) -> Result<(), String> {
    // Setup steps reproduce the state a scenario needs; their return codes
    // belong to the SQL Server driver (for example, 5701/5703 warnings on
    // connect) and are not portable. Assert only the scenario's own calls.
    if step.role == "setup" {
        return Ok(());
    }

    for field in &step.match_fields {
        match field.as_str() {
            "return" => {
                if actual.return_code != step.return_code {
                    return Err(format!(
                        "{}: return {} (expected {} / {})",
                        step.id, actual.return_code, step.return_code, step.return_symbol
                    ));
                }
            }
            "sql_state" => {
                if actual.sql_state.as_deref() != step.sql_state.as_deref() {
                    return Err(format!(
                        "{}: SQLSTATE {:?} (expected {:?})",
                        step.id, actual.sql_state, step.sql_state
                    ));
                }
            }
            "native_error" => {
                if actual.native_error != step.native_error {
                    return Err(format!(
                        "{}: native error {:?} (expected {:?})",
                        step.id, actual.native_error, step.native_error
                    ));
                }
            }
            "message" => {
                if actual.message != step.message {
                    return Err(format!(
                        "{}: message {:?} (expected {:?})",
                        step.id, actual.message, step.message
                    ));
                }
            }
            "result" => {
                if actual.result != step.result {
                    return Err(format!(
                        "{}: result {:?} (expected {:?})",
                        step.id, actual.result, step.result
                    ));
                }
            }
            other => return Err(format!("{}: unknown match field '{other}'", step.id)),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn document() -> BaselineDocument {
        load(&baselines_path()).expect("the checked-in function baselines load")
    }

    fn step(match_fields: &[&str]) -> Step {
        Step {
            id: "probe".to_owned(),
            call: "SQLExecute".to_owned(),
            role: "assert".to_owned(),
            args: serde_json::Value::Null,
            return_symbol: "SQL_ERROR".to_owned(),
            return_code: -1,
            sql_state: Some("HY010".to_owned()),
            native_error: Some(0),
            message: Some("expected".to_owned()),
            origin: "driver".to_owned(),
            match_fields: match_fields
                .iter()
                .map(|field| (*field).to_owned())
                .collect(),
            result: None,
            diagnostics: None,
        }
    }

    fn actual(sql_state: Option<&str>, message: Option<&str>) -> ActualOutcome {
        ActualOutcome {
            return_code: -1,
            sql_state: sql_state.map(str::to_owned),
            native_error: Some(0),
            message: message.map(str::to_owned),
            result: None,
        }
    }

    #[test]
    fn checked_in_function_baselines_parse() {
        let document = document();
        assert!(!document.scenarios.is_empty());
        assert_eq!(document.schema_version, SCHEMA_VERSION);
    }

    #[test]
    fn captured_with_records_driver_and_dbms() {
        let captured = document().captured_with;
        assert!(!captured.driver.is_empty());
        assert!(!captured.dbms_name.is_empty());
        assert!(!captured.dbms_version.is_empty());
        assert_eq!(captured.odbc_version, "SQL_OV_ODBC3");
    }

    #[test]
    fn scenario_names_are_unique() {
        let document = document();
        let mut names = HashSet::new();
        for scenario in &document.scenarios {
            assert!(
                names.insert(scenario.name.clone()),
                "duplicate scenario '{}'",
                scenario.name
            );
        }
    }

    #[test]
    fn required_function_scenarios_are_present() {
        let document = document();
        let present: HashSet<&str> = document
            .scenarios
            .iter()
            .map(|scenario| scenario.name.as_str())
            .collect();
        let missing: Vec<&str> = REQUIRED_SCENARIOS
            .iter()
            .copied()
            .filter(|name| !present.contains(name))
            .collect();
        assert!(missing.is_empty(), "missing scenarios: {missing:?}");
    }

    #[test]
    fn every_step_has_a_known_return_symbol() {
        for scenario in &document().scenarios {
            for step in &scenario.steps {
                assert!(
                    KNOWN_RETURNS.contains(&step.return_symbol.as_str()),
                    "{} / {}: unknown return '{}'",
                    scenario.name,
                    step.id,
                    step.return_symbol
                );
            }
        }
    }

    #[test]
    fn matched_sql_states_are_well_formed() {
        for scenario in &document().scenarios {
            for step in &scenario.steps {
                if !step.match_fields.iter().any(|field| field == "sql_state") {
                    continue;
                }
                match &step.sql_state {
                    Some(state) => assert_eq!(
                        state.len(),
                        5,
                        "{} / {}: SQLSTATE '{state}' is not five characters",
                        scenario.name,
                        step.id
                    ),
                    None => assert_ne!(
                        step.return_symbol, "SQL_ERROR",
                        "{} / {}: a matched SQL_ERROR has no SQLSTATE",
                        scenario.name, step.id
                    ),
                }
            }
        }
    }

    #[test]
    fn steps_have_unique_ids_per_scenario() {
        for scenario in &document().scenarios {
            let mut ids = HashSet::new();
            for step in &scenario.steps {
                assert!(
                    ids.insert(step.id.clone()),
                    "{}: duplicate step id '{}'",
                    scenario.name,
                    step.id
                );
            }
        }
    }

    #[test]
    fn captured_metadata_omits_credentials() {
        let text = std::fs::read_to_string(baselines_path()).expect("baselines text");
        let lowered = text.to_lowercase();
        for needle in [
            "password",
            "pwd=",
            "flex_odbc_baseline_password",
            "mssql_sa_password",
        ] {
            assert!(
                !lowered.contains(needle),
                "function baselines contain credential marker '{needle}'"
            );
        }
    }

    #[test]
    fn matcher_asserts_only_named_fields() {
        let expected = step(&["return"]);
        let matched = actual(Some("99999"), Some("different message"));
        assert!(step_matches(&expected, &matched).is_ok());
    }

    #[test]
    fn matcher_rejects_wrong_return() {
        let expected = step(&["return"]);
        let mut matched = actual(Some("HY010"), Some("expected"));
        matched.return_code = 0;
        assert!(step_matches(&expected, &matched).is_err());
    }

    #[test]
    fn matcher_rejects_wrong_sqlstate() {
        let expected = step(&["return", "sql_state"]);
        let matched = actual(Some("24000"), Some("expected"));
        let error = step_matches(&expected, &matched).expect_err("wrong state");
        assert!(error.contains("SQLSTATE"), "unexpected error: {error}");
    }

    #[test]
    fn matcher_ignores_unmatched_message() {
        let expected = step(&["return", "sql_state"]);
        let matched = actual(Some("HY010"), Some("a different message"));
        assert!(step_matches(&expected, &matched).is_ok());
    }

    #[test]
    fn matcher_skips_setup_steps() {
        let mut expected = step(&["return"]);
        expected.role = "setup".to_owned();
        let mut matched = actual(Some("HY010"), Some("expected"));
        matched.return_code = 0;
        assert!(step_matches(&expected, &matched).is_ok());
    }

    #[test]
    fn matcher_rejects_unknown_match_field() {
        let expected = step(&["return", "not_a_field"]);
        let matched = actual(Some("HY010"), Some("expected"));
        assert!(step_matches(&expected, &matched).is_err());
    }

    #[test]
    fn matcher_asserts_result_when_named() {
        let mut expected = step(&["return", "result"]);
        expected.result = Some(serde_json::json!({ "columnCount": 2 }));
        let mut matched = actual(Some("HY010"), Some("expected"));
        matched.result = Some(serde_json::json!({ "columnCount": 2 }));
        assert!(step_matches(&expected, &matched).is_ok());
    }

    #[test]
    fn matcher_rejects_wrong_result() {
        let mut expected = step(&["return", "result"]);
        expected.result = Some(serde_json::json!({ "columnCount": 2 }));
        let mut matched = actual(Some("HY010"), Some("expected"));
        matched.result = Some(serde_json::json!({ "columnCount": 3 }));
        let error = step_matches(&expected, &matched).expect_err("wrong result");
        assert!(error.contains("result"), "unexpected error: {error}");
    }

    #[test]
    fn matcher_rejects_missing_result() {
        let mut expected = step(&["return", "result"]);
        expected.result = Some(serde_json::json!({ "rowCount": 0 }));
        let matched = actual(Some("HY010"), Some("expected"));
        let error = step_matches(&expected, &matched).expect_err("missing result");
        assert!(error.contains("result"), "unexpected error: {error}");
    }
}
