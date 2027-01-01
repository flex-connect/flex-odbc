//! Replays captured function baselines against a driver through `DriverApi`.
//!
//! The checked-in captures (`test-data/expected/function-baselines.json`) describe
//! call sequences as steps. This module turns a scenario back into the same
//! calls against flex-odbc — the linked library or a built DLL — and asserts
//! the outcomes with [`step_matches`].
//!
//! Replay policy (`.claude/skills/odbc-test-author/SKILL.md`): only scenarios with
//! `replay == "flex" && portability == "portable"` run. `portability == "dm"`
//! captures are reference-only, because the Driver Manager screens those calls
//! before the driver sees them; `replay == "capture-only"` captures assert
//! server-specific behavior. A flex/portable scenario that cannot replay yet
//! must be listed in [`PENDING_REPLAY`] with a reason, or contain a call the
//! runner does not map yet; the classification tests in this module and the
//! coverage test in `test-harness/tests` fail otherwise.

use std::collections::BTreeSet;

use flex_odbc::odbc::convert::types::{
    SQL_C_BINARY, SQL_C_BIT, SQL_C_CHAR, SQL_C_DEFAULT, SQL_C_DOUBLE, SQL_C_FLOAT, SQL_C_GUID,
    SQL_C_INTERVAL_DAY, SQL_C_INTERVAL_DAY_TO_HOUR, SQL_C_INTERVAL_DAY_TO_MINUTE,
    SQL_C_INTERVAL_DAY_TO_SECOND, SQL_C_INTERVAL_HOUR, SQL_C_INTERVAL_HOUR_TO_MINUTE,
    SQL_C_INTERVAL_HOUR_TO_SECOND, SQL_C_INTERVAL_MINUTE, SQL_C_INTERVAL_MINUTE_TO_SECOND,
    SQL_C_INTERVAL_MONTH, SQL_C_INTERVAL_SECOND, SQL_C_INTERVAL_YEAR, SQL_C_INTERVAL_YEAR_TO_MONTH,
    SQL_C_NUMERIC, SQL_C_SBIGINT, SQL_C_SLONG, SQL_C_SSHORT, SQL_C_STINYINT, SQL_C_TYPE_DATE,
    SQL_C_TYPE_TIME, SQL_C_TYPE_TIMESTAMP, SQL_C_UBIGINT, SQL_C_ULONG, SQL_C_USHORT,
    SQL_C_UTINYINT, SQL_C_WCHAR,
};

use crate::function_baselines::{ActualOutcome, BaselineDocument, Scenario, Step, step_matches};
use crate::functions::{
    SQL_API_ALL_FUNCTIONS, SQL_API_ODBC3_ALL_FUNCTIONS, SQL_API_ODBC3_ALL_FUNCTIONS_SIZE,
    SQL_FALSE, SQL_TRUE, sql_func_exists,
};
use crate::parameter_baselines::{ParameterBinding, ParameterValue};
use crate::{
    BoundValue, DriverApi, FetchBookmarkSource, FilterArg, ParameterValuePointer,
    SQL_ATTR_APP_PARAM_DESC, SQL_ATTR_APP_ROW_DESC, SQL_ATTR_CONCURRENCY,
    SQL_ATTR_CURSOR_SCROLLABLE, SQL_ATTR_CURSOR_SENSITIVITY, SQL_ATTR_CURSOR_TYPE,
    SQL_ATTR_IMP_PARAM_DESC, SQL_ATTR_IMP_ROW_DESC, SQL_ATTR_MAX_ROWS, SQL_ATTR_ROW_ARRAY_SIZE,
    SQL_ATTR_ROW_BIND_TYPE, SQL_ATTR_ROW_NUMBER, SQL_ATTR_USE_BOOKMARKS, SQL_CLOSE,
    SQL_COLUMN_LENGTH, SQL_COLUMN_PRECISION, SQL_COLUMN_SCALE, SQL_DESC_ALLOC_TYPE,
    SQL_DESC_ARRAY_SIZE, SQL_DESC_ARRAY_STATUS_PTR, SQL_DESC_AUTO_UNIQUE_VALUE,
    SQL_DESC_BASE_COLUMN_NAME, SQL_DESC_BASE_TABLE_NAME, SQL_DESC_BIND_OFFSET_PTR,
    SQL_DESC_BIND_TYPE, SQL_DESC_CASE_SENSITIVE, SQL_DESC_CATALOG_NAME, SQL_DESC_CONCISE_TYPE,
    SQL_DESC_COUNT, SQL_DESC_DATA_PTR, SQL_DESC_DATETIME_INTERVAL_CODE, SQL_DESC_DISPLAY_SIZE,
    SQL_DESC_FIXED_PREC_SCALE, SQL_DESC_INDICATOR_PTR, SQL_DESC_LABEL, SQL_DESC_LENGTH,
    SQL_DESC_LITERAL_PREFIX, SQL_DESC_LITERAL_SUFFIX, SQL_DESC_LOCAL_TYPE_NAME, SQL_DESC_NAME,
    SQL_DESC_NULLABLE, SQL_DESC_NUM_PREC_RADIX, SQL_DESC_OCTET_LENGTH, SQL_DESC_OCTET_LENGTH_PTR,
    SQL_DESC_PARAMETER_TYPE, SQL_DESC_PRECISION, SQL_DESC_ROWS_PROCESSED_PTR, SQL_DESC_SCALE,
    SQL_DESC_SCHEMA_NAME, SQL_DESC_SEARCHABLE, SQL_DESC_TABLE_NAME, SQL_DESC_TYPE,
    SQL_DESC_TYPE_NAME, SQL_DESC_UNNAMED, SQL_DESC_UNSIGNED, SQL_DESC_UPDATABLE, SQL_DROP,
    SQL_ERROR, SQL_HANDLE_DBC, SQL_HANDLE_DESC, SQL_HANDLE_ENV, SQL_HANDLE_STMT, SQL_NEED_DATA,
    SQL_NO_DATA, SQL_NULL_DATA, SQL_PARAM_INPUT, SQL_RESET_PARAMS, SQL_SUCCESS,
    SQL_SUCCESS_WITH_INFO, SQL_UNBIND, SQLHANDLE, SQLHDBC, SQLHDESC, SQLHENV, SQLHSTMT, SQLINTEGER,
    SQLLEN, SQLPOINTER, SQLRETURN, SQLSMALLINT, SQLULEN, SQLUSMALLINT,
};

mod codes;
mod policy;
mod replay;
mod step;
#[cfg(test)]
mod tests;

pub use policy::{
    CallAttribution, ExpectedFailure, JAVA_PENDING, PENDING_REPLAY, PendingReplay, ReplayCoverage,
    ReplayStatus, Skipped, baseline_expects_success, call_attribution,
    call_attribution_with_type_info, classify_scenario, replay_coverage, replay_policy_allows,
    skip_for_unsupported,
};
pub use replay::{
    FailingStep, ReplayOptions, ReplaySummary, ScenarioFailure, replay_document,
    replay_document_with, replay_scenario, replay_scenario_failure,
};
