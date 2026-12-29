use super::replay::ReplayState;
use super::step::{DiagnosticPick, outcome, plain};
use super::*;
pub(super) fn alloc_handle(
    driver: &dyn DriverApi,
    state: &mut ReplayState,
    step: &Step,
    pick: DiagnosticPick,
) -> Result<ActualOutcome, String> {
    match arg_str(step, "handleType")? {
        "SQL_HANDLE_ENV" => {
            let (return_code, env) = driver.alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
            state.remember_env(env)?;
            Ok(plain(return_code))
        }
        "SQL_HANDLE_DBC" => {
            expect_arg(step, "input", "env")?;
            let (return_code, dbc) = driver.alloc_handle(SQL_HANDLE_DBC, state.env);
            state.remember_dbc(dbc)?;
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_ENV,
                state.env,
                pick,
            ))
        }
        "SQL_HANDLE_STMT" => {
            expect_arg(step, "input", "dbc")?;
            let (return_code, stmt) = driver.alloc_handle(SQL_HANDLE_STMT, state.dbc);
            state.remember_stmt(stmt)?;
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_DBC,
                state.dbc,
                pick,
            ))
        }
        "SQL_HANDLE_DESC" => {
            expect_arg(step, "input", "dbc")?;
            let (return_code, desc) = driver.alloc_handle(SQL_HANDLE_DESC, state.dbc);
            state.remember_desc(desc)?;
            Ok(outcome(
                driver,
                return_code,
                SQL_HANDLE_DBC,
                state.dbc,
                pick,
            ))
        }
        other => Err(format!("unsupported handle type '{other}'")),
    }
}

/// Decode one captured `SQLTables` filter argument.
///
/// `kind` is `"null"`, `"nts"`, or `"explicit"`; the matching `<name>Text`
/// carries the ANSI text (including an empty string) and `<name>Length` the
/// explicit length.
pub(super) fn filter_arg(step: &Step, name: &str) -> Result<FilterArg, String> {
    let kind = arg_str(step, name)?;
    if kind == "null" {
        return Ok(FilterArg::null());
    }
    let text_key = format!("{name}Text");
    let text = step
        .args
        .get(&text_key)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("step '{}': missing string arg '{text_key}'", step.id))?;
    match kind {
        "nts" => Ok(FilterArg::nts(text.as_bytes())),
        "explicit" => {
            let length_key = format!("{name}Length");
            let length = arg_i64(step, &length_key)?;
            let length = SQLSMALLINT::try_from(length).map_err(|_| {
                format!(
                    "step '{}': {length_key} {length} is outside SQLSMALLINT",
                    step.id
                )
            })?;
            Ok(FilterArg::explicit(text.as_bytes(), length))
        }
        other => Err(format!(
            "step '{}': unknown {name} filter kind '{other}'",
            step.id
        )),
    }
}

/// Map a captured `SQLStatistics.Unique` symbol onto its ODBC value.
pub(super) fn index_type_code(name: &str) -> Result<SQLUSMALLINT, String> {
    match name {
        "SQL_INDEX_UNIQUE" => Ok(0),
        "SQL_INDEX_ALL" => Ok(1),
        other => Err(format!("unknown SQLStatistics Unique option '{other}'")),
    }
}

/// Map a captured `SQLStatistics.Reserved` symbol onto its ODBC value.
pub(super) fn reserved_option_code(name: &str) -> Result<SQLUSMALLINT, String> {
    match name {
        "SQL_QUICK" => Ok(0),
        "SQL_ENSURE" => Ok(1),
        other => Err(format!("unknown SQLStatistics Reserved option '{other}'")),
    }
}

/// Map a captured `SQLSpecialColumns.IdentifierType` symbol onto its ODBC
/// value.
pub(super) fn identifier_type_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_BEST_ROWID" => Ok(1),
        "SQL_ROWVER" => Ok(2),
        other => Err(format!(
            "unknown SQLSpecialColumns IdentifierType '{other}'"
        )),
    }
}

/// Map a captured `SQLSpecialColumns.Scope` symbol onto its ODBC value.
pub(super) fn scope_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_SCOPE_CURROW" => Ok(0),
        "SQL_SCOPE_TRANSACTION" => Ok(1),
        "SQL_SCOPE_SESSION" => Ok(2),
        other => Err(format!("unknown SQLSpecialColumns Scope '{other}'")),
    }
}

/// Map a captured `SQLSpecialColumns.Nullable` symbol onto its ODBC value.
pub(super) fn nullability_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_NO_NULLS" => Ok(0),
        "SQL_NULLABLE" => Ok(1),
        other => Err(format!("unknown SQLSpecialColumns Nullable '{other}'")),
    }
}

/// Map a captured target-type symbol onto its C type identifier.
pub(super) fn target_type_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_C_CHAR" => Ok(SQL_C_CHAR),
        "SQL_C_WCHAR" => Ok(SQL_C_WCHAR),
        "SQL_C_BIT" => Ok(SQL_C_BIT),
        "SQL_C_STINYINT" => Ok(SQL_C_STINYINT),
        "SQL_C_UTINYINT" => Ok(SQL_C_UTINYINT),
        "SQL_C_SSHORT" => Ok(SQL_C_SSHORT),
        "SQL_C_USHORT" => Ok(SQL_C_USHORT),
        "SQL_C_SLONG" => Ok(SQL_C_SLONG),
        "SQL_C_ULONG" => Ok(SQL_C_ULONG),
        "SQL_C_SBIGINT" => Ok(SQL_C_SBIGINT),
        "SQL_C_UBIGINT" => Ok(SQL_C_UBIGINT),
        "SQL_C_FLOAT" => Ok(SQL_C_FLOAT),
        "SQL_C_DOUBLE" => Ok(SQL_C_DOUBLE),
        "SQL_C_TYPE_DATE" => Ok(SQL_C_TYPE_DATE),
        "SQL_C_TYPE_TIME" => Ok(SQL_C_TYPE_TIME),
        "SQL_C_TYPE_TIMESTAMP" => Ok(SQL_C_TYPE_TIMESTAMP),
        "SQL_C_DEFAULT" => Ok(SQL_C_DEFAULT),
        "SQL_C_BINARY" => Ok(SQL_C_BINARY),
        "SQL_C_NUMERIC" => Ok(SQL_C_NUMERIC),
        "SQL_C_GUID" => Ok(SQL_C_GUID),
        "SQL_C_INTERVAL_YEAR" => Ok(SQL_C_INTERVAL_YEAR),
        "SQL_C_INTERVAL_MONTH" => Ok(SQL_C_INTERVAL_MONTH),
        "SQL_C_INTERVAL_DAY" => Ok(SQL_C_INTERVAL_DAY),
        "SQL_C_INTERVAL_HOUR" => Ok(SQL_C_INTERVAL_HOUR),
        "SQL_C_INTERVAL_MINUTE" => Ok(SQL_C_INTERVAL_MINUTE),
        "SQL_C_INTERVAL_SECOND" => Ok(SQL_C_INTERVAL_SECOND),
        "SQL_C_INTERVAL_YEAR_TO_MONTH" => Ok(SQL_C_INTERVAL_YEAR_TO_MONTH),
        "SQL_C_INTERVAL_DAY_TO_HOUR" => Ok(SQL_C_INTERVAL_DAY_TO_HOUR),
        "SQL_C_INTERVAL_DAY_TO_MINUTE" => Ok(SQL_C_INTERVAL_DAY_TO_MINUTE),
        "SQL_C_INTERVAL_DAY_TO_SECOND" => Ok(SQL_C_INTERVAL_DAY_TO_SECOND),
        "SQL_C_INTERVAL_HOUR_TO_MINUTE" => Ok(SQL_C_INTERVAL_HOUR_TO_MINUTE),
        "SQL_C_INTERVAL_HOUR_TO_SECOND" => Ok(SQL_C_INTERVAL_HOUR_TO_SECOND),
        "SQL_C_INTERVAL_MINUTE_TO_SECOND" => Ok(SQL_C_INTERVAL_MINUTE_TO_SECOND),
        other => {
            // An unknown C identifier is captured as a bare numeric `SQL_C(n)`
            // so its error path can replay.
            let number = other
                .strip_prefix("SQL_C(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown SQLGetData target type '{other}'"))?;
            number
                .parse::<SQLSMALLINT>()
                .map_err(|_| format!("SQLGetData target type '{other}' is outside SQLSMALLINT"))
        }
    }
}

/// Map a captured `SQLBindCol` target-type symbol onto its C type identifier.
/// Unlike `SQLGetData`, binding accepts the known-but-deferred targets; the
/// capture may also record a bare numeric identifier as `SQL_C(n)`.
pub(super) fn bind_target_type_code(name: &str) -> Result<SQLSMALLINT, String> {
    let target_type = match name {
        "SQL_C_CHAR" => SQL_C_CHAR,
        "SQL_C_WCHAR" => SQL_C_WCHAR,
        "SQL_C_BIT" => SQL_C_BIT,
        "SQL_C_STINYINT" => SQL_C_STINYINT,
        "SQL_C_UTINYINT" => SQL_C_UTINYINT,
        "SQL_C_SSHORT" => SQL_C_SSHORT,
        "SQL_C_USHORT" => SQL_C_USHORT,
        "SQL_C_SLONG" => SQL_C_SLONG,
        "SQL_C_ULONG" => SQL_C_ULONG,
        "SQL_C_SBIGINT" => SQL_C_SBIGINT,
        "SQL_C_UBIGINT" => SQL_C_UBIGINT,
        "SQL_C_FLOAT" => SQL_C_FLOAT,
        "SQL_C_DOUBLE" => SQL_C_DOUBLE,
        "SQL_C_TYPE_DATE" => SQL_C_TYPE_DATE,
        "SQL_C_TYPE_TIME" => SQL_C_TYPE_TIME,
        "SQL_C_TYPE_TIMESTAMP" => SQL_C_TYPE_TIMESTAMP,
        "SQL_C_DEFAULT" => SQL_C_DEFAULT,
        "SQL_C_BINARY" => SQL_C_BINARY,
        "SQL_C_NUMERIC" => SQL_C_NUMERIC,
        "SQL_C_GUID" => SQL_C_GUID,
        "SQL_C_INTERVAL_YEAR" => SQL_C_INTERVAL_YEAR,
        "SQL_C_INTERVAL_MONTH" => SQL_C_INTERVAL_MONTH,
        "SQL_C_INTERVAL_DAY" => SQL_C_INTERVAL_DAY,
        "SQL_C_INTERVAL_HOUR" => SQL_C_INTERVAL_HOUR,
        "SQL_C_INTERVAL_MINUTE" => SQL_C_INTERVAL_MINUTE,
        "SQL_C_INTERVAL_SECOND" => SQL_C_INTERVAL_SECOND,
        "SQL_C_INTERVAL_YEAR_TO_MONTH" => SQL_C_INTERVAL_YEAR_TO_MONTH,
        "SQL_C_INTERVAL_DAY_TO_HOUR" => SQL_C_INTERVAL_DAY_TO_HOUR,
        "SQL_C_INTERVAL_DAY_TO_MINUTE" => SQL_C_INTERVAL_DAY_TO_MINUTE,
        "SQL_C_INTERVAL_DAY_TO_SECOND" => SQL_C_INTERVAL_DAY_TO_SECOND,
        "SQL_C_INTERVAL_HOUR_TO_MINUTE" => SQL_C_INTERVAL_HOUR_TO_MINUTE,
        "SQL_C_INTERVAL_HOUR_TO_SECOND" => SQL_C_INTERVAL_HOUR_TO_SECOND,
        "SQL_C_INTERVAL_MINUTE_TO_SECOND" => SQL_C_INTERVAL_MINUTE_TO_SECOND,
        other => {
            let number = other
                .strip_prefix("SQL_C(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown SQLBindCol target type '{other}'"))?;
            return number
                .parse::<SQLSMALLINT>()
                .map_err(|_| format!("SQLBindCol target type '{other}' is outside SQLSMALLINT"));
        }
    };
    Ok(target_type)
}

/// `SQL_ATTR_KEYSET_SIZE` and the ODBC 2.x alias `SQL_ROWSET_SIZE`. The host
/// treats both as unknown attributes, but a capture that names them still has
/// to replay so its red outcome can be asserted.
pub(super) const SQL_ATTR_KEYSET_SIZE: SQLINTEGER = 8;
pub(super) const SQL_ROWSET_SIZE: SQLINTEGER = 9;

/// Map a captured statement-attribute symbol onto its identifier.
pub(super) fn statement_attribute_code(name: &str) -> Result<SQLINTEGER, String> {
    match name {
        "SQL_ATTR_APP_ROW_DESC" => Ok(SQL_ATTR_APP_ROW_DESC),
        "SQL_ATTR_APP_PARAM_DESC" => Ok(SQL_ATTR_APP_PARAM_DESC),
        "SQL_ATTR_IMP_ROW_DESC" => Ok(SQL_ATTR_IMP_ROW_DESC),
        "SQL_ATTR_IMP_PARAM_DESC" => Ok(SQL_ATTR_IMP_PARAM_DESC),
        "SQL_ATTR_CURSOR_TYPE" => Ok(SQL_ATTR_CURSOR_TYPE),
        "SQL_ATTR_CONCURRENCY" => Ok(SQL_ATTR_CONCURRENCY),
        "SQL_ATTR_USE_BOOKMARKS" => Ok(SQL_ATTR_USE_BOOKMARKS),
        "SQL_ATTR_ROW_BIND_TYPE" => Ok(SQL_ATTR_ROW_BIND_TYPE),
        "SQL_ATTR_ROW_BIND_OFFSET_PTR" => Ok(crate::SQL_ATTR_ROW_BIND_OFFSET_PTR),
        "SQL_ATTR_FETCH_BOOKMARK_PTR" => Ok(crate::SQL_ATTR_FETCH_BOOKMARK_PTR),
        "SQL_ATTR_ROW_ARRAY_SIZE" => Ok(SQL_ATTR_ROW_ARRAY_SIZE),
        "SQL_ATTR_ROW_STATUS_PTR" => Ok(crate::SQL_ATTR_ROW_STATUS_PTR),
        "SQL_ATTR_ROWS_FETCHED_PTR" => Ok(crate::SQL_ATTR_ROWS_FETCHED_PTR),
        "SQL_ATTR_MAX_ROWS" => Ok(SQL_ATTR_MAX_ROWS),
        "SQL_ATTR_ROW_NUMBER" => Ok(SQL_ATTR_ROW_NUMBER),
        "SQL_ATTR_CURSOR_SCROLLABLE" => Ok(SQL_ATTR_CURSOR_SCROLLABLE),
        "SQL_ATTR_CURSOR_SENSITIVITY" => Ok(SQL_ATTR_CURSOR_SENSITIVITY),
        "SQL_ATTR_KEYSET_SIZE" => Ok(SQL_ATTR_KEYSET_SIZE),
        "SQL_ROWSET_SIZE" => Ok(SQL_ROWSET_SIZE),
        other => Err(format!("unknown statement attribute '{other}'")),
    }
}

/// Map a captured `SQLFetchScroll` orientation symbol onto its value.
pub(super) fn fetch_orientation_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_FETCH_NEXT" => Ok(crate::SQL_FETCH_NEXT),
        "SQL_FETCH_PRIOR" => Ok(crate::SQL_FETCH_PRIOR),
        "SQL_FETCH_FIRST" => Ok(crate::SQL_FETCH_FIRST),
        "SQL_FETCH_LAST" => Ok(crate::SQL_FETCH_LAST),
        "SQL_FETCH_ABSOLUTE" => Ok(crate::SQL_FETCH_ABSOLUTE),
        "SQL_FETCH_RELATIVE" => Ok(crate::SQL_FETCH_RELATIVE),
        "SQL_FETCH_BOOKMARK" => Ok(crate::SQL_FETCH_BOOKMARK),
        "SQL_FETCH_RESUME" => Ok(crate::SQL_FETCH_RESUME),
        other => {
            let number = other
                .strip_prefix("FetchOrientation(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown fetch orientation '{other}'"))?;
            number
                .parse::<SQLSMALLINT>()
                .map_err(|_| format!("fetch orientation '{other}' is outside SQLSMALLINT"))
        }
    }
}

/// Map a row status value onto its captured symbol.
pub(super) fn row_status_symbol(status: SQLUSMALLINT) -> &'static str {
    match status {
        crate::SQL_ROW_SUCCESS => "SQL_ROW_SUCCESS",
        crate::SQL_ROW_SUCCESS_WITH_INFO => "SQL_ROW_SUCCESS_WITH_INFO",
        crate::SQL_ROW_ERROR => "SQL_ROW_ERROR",
        _ => "SQL_ROW_NOROW",
    }
}

/// Map a captured `SQLBindParameter` input/output-type symbol. A value outside
/// the defined kinds is captured as a bare numeric `ParameterKind(n)` so its
/// HY105 path can replay.
pub(super) fn parameter_kind_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_PARAM_INPUT" => Ok(SQL_PARAM_INPUT),
        "SQL_PARAM_INPUT_OUTPUT" => Ok(2),
        "SQL_PARAM_OUTPUT" => Ok(4),
        "SQL_PARAM_INPUT_OUTPUT_STREAM" => Ok(8),
        "SQL_PARAM_OUTPUT_STREAM" => Ok(16),
        other => {
            let number = other
                .strip_prefix("ParameterKind(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown parameter input/output type '{other}'"))?;
            number.parse::<SQLSMALLINT>().map_err(|_| {
                format!("parameter input/output type '{other}' is outside SQLSMALLINT")
            })
        }
    }
}

/// Map a captured `SQLBindParameter` SQL-type symbol.
pub(super) fn sql_type_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_INTEGER" => Ok(4),
        "SQL_SMALLINT" => Ok(5),
        "SQL_TINYINT" => Ok(-6),
        "SQL_BIGINT" => Ok(-5),
        "SQL_DECIMAL" => Ok(3),
        "SQL_NUMERIC" => Ok(2),
        "SQL_DOUBLE" => Ok(8),
        "SQL_REAL" => Ok(7),
        "SQL_FLOAT" => Ok(6),
        "SQL_BIT" => Ok(-7),
        "SQL_CHAR" => Ok(1),
        "SQL_VARCHAR" => Ok(12),
        "SQL_LONGVARCHAR" => Ok(-1),
        "SQL_BINARY" => Ok(-2),
        "SQL_VARBINARY" => Ok(-3),
        "SQL_LONGVARBINARY" => Ok(-4),
        "SQL_WCHAR" => Ok(-8),
        "SQL_WVARCHAR" => Ok(-9),
        "SQL_WLONGVARCHAR" => Ok(-10),
        "SQL_GUID" => Ok(-11),
        "SQL_TYPE_DATE" => Ok(91),
        "SQL_TYPE_TIME" => Ok(92),
        "SQL_TYPE_TIMESTAMP" => Ok(93),
        other => {
            // An unknown SQL type is captured as a bare numeric `SQL_TYPE(n)`
            // so its HY004 path can replay.
            let number = other
                .strip_prefix("SQL_TYPE(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown SQL type '{other}'"))?;
            number
                .parse::<SQLSMALLINT>()
                .map_err(|_| format!("SQL type '{other}' is outside SQLSMALLINT"))
        }
    }
}

/// Whether a descriptor field carries ANSI character data.
pub(super) fn is_character_descriptor_field(field: SQLUSMALLINT) -> bool {
    matches!(
        field,
        SQL_DESC_NAME
            | SQL_DESC_LABEL
            | SQL_DESC_TYPE_NAME
            | SQL_DESC_LOCAL_TYPE_NAME
            | SQL_DESC_SCHEMA_NAME
            | SQL_DESC_CATALOG_NAME
            | SQL_DESC_TABLE_NAME
            | SQL_DESC_BASE_COLUMN_NAME
            | SQL_DESC_BASE_TABLE_NAME
            | SQL_DESC_LITERAL_PREFIX
            | SQL_DESC_LITERAL_SUFFIX
    )
}

/// Whether a descriptor field carries a pointer.
pub(super) fn is_pointer_descriptor_field(field: SQLUSMALLINT) -> bool {
    matches!(
        field,
        SQL_DESC_DATA_PTR
            | SQL_DESC_INDICATOR_PTR
            | SQL_DESC_OCTET_LENGTH_PTR
            | SQL_DESC_ARRAY_STATUS_PTR
            | SQL_DESC_BIND_OFFSET_PTR
            | SQL_DESC_ROWS_PROCESSED_PTR
    )
}

/// Whether a captured pointer argument is a real buffer or a null pointer.
pub(super) fn pointer_mode(step: &Step, key: &str) -> Result<bool, String> {
    match step.args.get(key).and_then(serde_json::Value::as_str) {
        Some("buffer") => Ok(true),
        Some("null") => Ok(false),
        _ => Err(format!("step '{}': unknown {key} pointer mode", step.id)),
    }
}

/// Encode a captured `SQLPutData` chunk. A JSON null is a null `DataPtr`; a
/// `"value"` is a fixed-width C value written in native byte order and cut to
/// the captured length; otherwise the text is the chunk, with a NUL added for
/// `SQL_NTS`.
pub(super) fn put_data_bytes(step: &Step) -> Result<Option<Vec<u8>>, String> {
    let length = arg_i64(step, "length")? as SQLLEN;
    match step.args.get("data") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(text)) => {
            if let Some(value) = step.args.get("value").and_then(serde_json::Value::as_i64) {
                let mut bytes = value.to_ne_bytes().to_vec();
                if length >= 0 {
                    bytes.resize(usize::try_from(length).unwrap_or(0), 0);
                }
                Ok(Some(bytes))
            } else {
                let mut bytes = text.as_bytes().to_vec();
                if length == SQLLEN::from(crate::SQL_NTS) {
                    bytes.push(0);
                }
                Ok(Some(bytes))
            }
        }
        Some(other) => Err(format!(
            "step '{}': unsupported SQLPutData data {other:?}",
            step.id
        )),
    }
}

pub(super) fn is_character_target(target_type: SQLSMALLINT) -> bool {
    matches!(target_type, SQL_C_CHAR | SQL_C_WCHAR)
}

/// Build the captured bound-fetch `result` shape: one entry per bound column,
/// in column order, with `text` for character targets and `hex` for fixed
/// targets. A NULL value reports only the indicator (and `text: null` for a
/// character target, matching the SQLGetData capture convention).
pub(super) fn bound_result(bindings: &[BoundValue]) -> serde_json::Value {
    let entries: Vec<serde_json::Value> = bindings.iter().map(bound_value_result).collect();
    serde_json::json!({ "bindings": entries })
}

pub(super) fn bound_value_result(binding: &BoundValue) -> serde_json::Value {
    let mut object = serde_json::Map::new();
    object.insert("column".to_owned(), serde_json::json!(binding.column));
    if let Some(indicator) = binding.indicator {
        object.insert("indicator".to_owned(), serde_json::json!(indicator));
        if indicator == SQL_NULL_DATA {
            if is_character_target(binding.target_type) {
                object.insert("text".to_owned(), serde_json::Value::Null);
            }
            return serde_json::Value::Object(object);
        }
    }
    if binding.column == 0 {
        // A bookmark's bytes and length are driver-defined, so the capture
        // matches only the indicator. SQL Server and flex-odbc write different
        // bookmark bytes for the same row.
        return serde_json::Value::Object(object);
    }
    if is_character_target(binding.target_type) {
        object.insert(
            "text".to_owned(),
            serde_json::json!(decode_target_text(binding.target_type, &binding.bytes)),
        );
    } else if matches!(binding.target_type, SQL_C_BINARY | SQL_C_DEFAULT) {
        // Binary and default targets have no fixed C type: the indicator is
        // the byte count the driver made available, bounded by the buffer.
        let available = available_bytes(binding.bytes.len(), binding.indicator.unwrap_or(0));
        object.insert(
            "hex".to_owned(),
            serde_json::json!(hex_bytes(&binding.bytes[..available])),
        );
    } else if binding.target_type == SQL_C_NUMERIC {
        insert_numeric_fields(&mut object, &binding.bytes);
    } else {
        object.insert(
            "hex".to_owned(),
            serde_json::json!(hex_bytes(&binding.bytes)),
        );
    }
    serde_json::Value::Object(object)
}

/// The leading bytes a binary or default target made available: the
/// non-negative indicator, bounded by the allocation.
pub(super) fn available_bytes(allocation: usize, indicator: SQLLEN) -> usize {
    if indicator <= 0 {
        return 0;
    }
    usize::try_from(indicator)
        .unwrap_or(usize::MAX)
        .min(allocation)
}

/// Record the reference-defined fields of `SQL_NUMERIC_STRUCT`: the signed
/// scale, the sign (1 positive, 0 negative), and the 16-byte little-endian
/// scaled integer. The precision byte is driver-defined and omitted.
pub(super) fn insert_numeric_fields(
    object: &mut serde_json::Map<String, serde_json::Value>,
    bytes: &[u8],
) {
    let scale = bytes.get(1).map_or(0, |byte| i8::from_ne_bytes([*byte]));
    let sign = bytes.get(2).copied().unwrap_or(0);
    let val = bytes.get(3..19).unwrap_or(&[]);
    object.insert("scale".to_owned(), serde_json::json!(scale));
    object.insert("sign".to_owned(), serde_json::json!(sign));
    object.insert("val".to_owned(), serde_json::json!(hex_bytes(val)));
}

/// Build the captured `result` shape: character targets report text, fixed
/// targets report lowercase native bytes, and NULL reports only the indicator
/// (with `text: null` for character targets).
pub(super) fn get_data_result(
    target_type: SQLSMALLINT,
    indicator: SQLLEN,
    bytes: &[u8],
) -> serde_json::Value {
    if indicator == SQL_NULL_DATA {
        return if is_character_target(target_type) {
            serde_json::json!({ "indicator": indicator, "text": null })
        } else {
            serde_json::json!({ "indicator": indicator })
        };
    }
    if is_character_target(target_type) {
        serde_json::json!({
            "indicator": indicator,
            "text": decode_target_text(target_type, bytes),
        })
    } else if matches!(target_type, SQL_C_BINARY | SQL_C_DEFAULT) {
        // The indicator is the byte count the driver made available this call.
        let available = available_bytes(bytes.len(), indicator);
        serde_json::json!({
            "indicator": indicator,
            "hex": hex_bytes(&bytes[..available]),
        })
    } else if target_type == SQL_C_NUMERIC {
        let mut object = serde_json::Map::new();
        object.insert("indicator".to_owned(), serde_json::json!(indicator));
        insert_numeric_fields(&mut object, bytes);
        serde_json::Value::Object(object)
    } else {
        serde_json::json!({
            "indicator": indicator,
            "hex": hex_bytes(bytes),
        })
    }
}

pub(super) fn decode_target_text(target_type: SQLSMALLINT, bytes: &[u8]) -> String {
    if target_type == SQL_C_WCHAR {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .take_while(|unit| *unit != 0)
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        let length = bytes
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(bytes.len());
        crate::decode_ansi(&bytes[..length])
    }
}

pub(super) fn hex_bytes(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(text, "{byte:02x}").unwrap_or(());
    }
    text
}

pub(super) fn handle_type_code(name: &str) -> Result<SQLSMALLINT, String> {
    match name {
        "SQL_HANDLE_ENV" => Ok(SQL_HANDLE_ENV),
        "SQL_HANDLE_DBC" => Ok(SQL_HANDLE_DBC),
        "SQL_HANDLE_STMT" => Ok(SQL_HANDLE_STMT),
        "SQL_HANDLE_DESC" => Ok(SQL_HANDLE_DESC),
        other => Err(format!("unknown handle type '{other}'")),
    }
}

/// The recorded output buffer length, else the 256-byte buffer the capture
/// tool passes by default.
pub(super) fn output_buffer_length(step: &Step) -> Result<SQLSMALLINT, String> {
    match step.args.get("bufferLength") {
        None | Some(serde_json::Value::Null) => Ok(256),
        Some(value) => {
            let length = value
                .as_i64()
                .ok_or_else(|| format!("step '{}': bufferLength is not a number", step.id))?;
            SQLSMALLINT::try_from(length).map_err(|_| {
                format!(
                    "step '{}': bufferLength {length} is outside SQLSMALLINT",
                    step.id
                )
            })
        }
    }
}

/// Map a captured information-type symbol onto its numeric value. The capture
/// records `InfoType(n)` for a value it has no symbol for.
pub(super) fn info_type_code(name: &str) -> Result<SQLUSMALLINT, String> {
    match name {
        "SQL_ACTIVE_STATEMENTS" => Ok(crate::SQL_ACTIVE_STATEMENTS),
        "SQL_MAX_CONCURRENT_ACTIVITIES" => Ok(crate::SQL_MAX_CONCURRENT_ACTIVITIES),
        "SQL_DRIVER_NAME" => Ok(crate::SQL_DRIVER_NAME),
        "SQL_DRIVER_VER" => Ok(crate::SQL_DRIVER_VER),
        "SQL_DBMS_NAME" => Ok(crate::SQL_DBMS_NAME),
        "SQL_DBMS_VER" => Ok(crate::SQL_DBMS_VER),
        "SQL_DRIVER_ODBC_VER" => Ok(crate::SQL_DRIVER_ODBC_VER),
        "SQL_GETDATA_EXTENSIONS" => Ok(crate::SQL_GETDATA_EXTENSIONS),
        // Default-value and range scenarios. The values come from um/sql.h and
        // um/sqlext.h in the Windows SDK, the same source the capture tool
        // uses; the SDK crate does not export these symbols.
        "SQL_MAX_DRIVER_CONNECTIONS" => Ok(0),
        "SQL_DRIVER_HDBC" => Ok(3),
        "SQL_SEARCH_PATTERN_ESCAPE" => Ok(14),
        "SQL_ROW_UPDATES" => Ok(11),
        "SQL_STRING_FUNCTIONS" => Ok(50),
        "SQL_ASYNC_MODE" => Ok(10021),
        // SQL_BOOKMARK_PERSISTENCE (um/sql.h): the SQL_BP_* bookmark-persistence
        // bitmask.
        "SQL_BOOKMARK_PERSISTENCE" => Ok(82),
        "SQL_SCROLL_OPTIONS" => Ok(crate::SQL_SCROLL_OPTIONS),
        "SQL_SCROLL_CONCURRENCY" => Ok(crate::SQL_SCROLL_CONCURRENCY),
        "SQL_FETCH_DIRECTION" => Ok(crate::SQL_FETCH_DIRECTION),
        "SQL_STATIC_SENSITIVITY" => Ok(crate::SQL_STATIC_SENSITIVITY),
        "SQL_CURSOR_COMMIT_BEHAVIOR" => Ok(crate::SQL_CURSOR_COMMIT_BEHAVIOR),
        "SQL_CURSOR_ROLLBACK_BEHAVIOR" => Ok(crate::SQL_CURSOR_ROLLBACK_BEHAVIOR),
        "SQL_DYNAMIC_CURSOR_ATTRIBUTES1" => Ok(crate::SQL_DYNAMIC_CURSOR_ATTRIBUTES1),
        "SQL_DYNAMIC_CURSOR_ATTRIBUTES2" => Ok(crate::SQL_DYNAMIC_CURSOR_ATTRIBUTES2),
        "SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1" => Ok(crate::SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1),
        "SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2" => Ok(crate::SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2),
        "SQL_KEYSET_CURSOR_ATTRIBUTES1" => Ok(crate::SQL_KEYSET_CURSOR_ATTRIBUTES1),
        "SQL_KEYSET_CURSOR_ATTRIBUTES2" => Ok(crate::SQL_KEYSET_CURSOR_ATTRIBUTES2),
        "SQL_STATIC_CURSOR_ATTRIBUTES1" => Ok(crate::SQL_STATIC_CURSOR_ATTRIBUTES1),
        "SQL_STATIC_CURSOR_ATTRIBUTES2" => Ok(crate::SQL_STATIC_CURSOR_ATTRIBUTES2),
        // Capability information types (um/sql.h and um/sqlext.h values).
        "SQL_COLUMN_ALIAS" => Ok(87),
        "SQL_GROUP_BY" => Ok(88),
        "SQL_IDENTIFIER_QUOTE_CHAR" => Ok(29),
        "SQL_MAX_IDENTIFIER_LEN" => Ok(10005),
        "SQL_MAX_COLUMNS_IN_GROUP_BY" => Ok(97),
        "SQL_MAX_COLUMNS_IN_ORDER_BY" => Ok(99),
        "SQL_MAX_COLUMNS_IN_SELECT" => Ok(100),
        "SQL_MAX_CATALOG_NAME_LEN" => Ok(34),
        "SQL_MAX_SCHEMA_NAME_LEN" => Ok(32),
        "SQL_MAX_TABLE_NAME_LEN" => Ok(35),
        "SQL_MAX_COLUMN_NAME_LEN" => Ok(30),
        "SQL_OJ_CAPABILITIES" => Ok(115),
        "SQL_SQL92_RELATIONAL_JOIN_OPERATORS" => Ok(161),
        "SQL_SQL92_VALUE_EXPRESSIONS" => Ok(165),
        "SQL_CONVERT_FUNCTIONS" => Ok(48),
        "SQL_NUMERIC_FUNCTIONS" => Ok(49),
        "SQL_SYSTEM_FUNCTIONS" => Ok(51),
        "SQL_TIMEDATE_FUNCTIONS" => Ok(52),
        "SQL_TIMEDATE_ADD_INTERVALS" => Ok(109),
        "SQL_TIMEDATE_DIFF_INTERVALS" => Ok(110),
        "SQL_ORDER_BY_COLUMNS_IN_SELECT" => Ok(90),
        "SQL_SQL_CONFORMANCE" => Ok(118),
        "SQL_ODBC_INTERFACE_CONFORMANCE" => Ok(152),
        "SQL_CATALOG_NAME" => Ok(10003),
        "SQL_CATALOG_NAME_SEPARATOR" => Ok(41),
        "SQL_CATALOG_LOCATION" => Ok(114),
        "SQL_CATALOG_USAGE" => Ok(92),
        "SQL_SCHEMA_USAGE" => Ok(91),
        "SQL_CATALOG_TERM" => Ok(42),
        "SQL_SCHEMA_TERM" => Ok(39),
        "SQL_TABLE_TERM" => Ok(45),
        // SQL_TXN_CAPABLE (um/sqlext.h; ADR 0027).
        "SQL_TXN_CAPABLE" => Ok(46),
        "SQL_CONVERT_BIGINT" => Ok(53),
        "SQL_CONVERT_BINARY" => Ok(54),
        "SQL_CONVERT_BIT" => Ok(55),
        "SQL_CONVERT_CHAR" => Ok(56),
        "SQL_CONVERT_DATE" => Ok(57),
        "SQL_CONVERT_DECIMAL" => Ok(58),
        "SQL_CONVERT_DOUBLE" => Ok(59),
        "SQL_CONVERT_FLOAT" => Ok(60),
        "SQL_CONVERT_INTEGER" => Ok(61),
        "SQL_CONVERT_LONGVARCHAR" => Ok(62),
        "SQL_CONVERT_NUMERIC" => Ok(63),
        "SQL_CONVERT_REAL" => Ok(64),
        "SQL_CONVERT_SMALLINT" => Ok(65),
        "SQL_CONVERT_TIME" => Ok(66),
        "SQL_CONVERT_TIMESTAMP" => Ok(67),
        "SQL_CONVERT_TINYINT" => Ok(68),
        "SQL_CONVERT_VARBINARY" => Ok(69),
        "SQL_CONVERT_VARCHAR" => Ok(70),
        "SQL_CONVERT_LONGVARBINARY" => Ok(71),
        "SQL_CONVERT_WCHAR" => Ok(122),
        "SQL_CONVERT_INTERVAL_DAY_TIME" => Ok(123),
        "SQL_CONVERT_INTERVAL_YEAR_MONTH" => Ok(124),
        "SQL_CONVERT_WLONGVARCHAR" => Ok(125),
        "SQL_CONVERT_WVARCHAR" => Ok(126),
        "SQL_CONVERT_GUID" => Ok(173),
        other => {
            let number = other
                .strip_prefix("InfoType(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown information type '{other}'"))?;
            number
                .parse::<SQLUSMALLINT>()
                .map_err(|_| format!("information type '{other}' is outside SQLUSMALLINT"))
        }
    }
}

/// Whether a `SQLGetInfo` step passes a null `InfoValuePtr`. The capture
/// records `"null"` for a null pointer and omits the argument for a real one.
pub(super) fn info_value_null(step: &Step) -> Result<bool, String> {
    match step.args.get("infoValue") {
        None | Some(serde_json::Value::Null) => Ok(false),
        Some(serde_json::Value::String(value)) if value == "null" => Ok(true),
        Some(other) => Err(format!(
            "step '{}': unknown infoValue kind {other:?}",
            step.id
        )),
    }
}

/// Build the captured `SQLGetInfo` result shape: numeric InfoTypes report the
/// value at their C width, character InfoTypes report the decoded text (or
/// just the length for a null `InfoValuePtr`).
pub(super) fn get_info_result(
    info_type: SQLUSMALLINT,
    null_value: bool,
    bytes: &[u8],
    string_length: SQLSMALLINT,
) -> serde_json::Value {
    match info_type {
        crate::SQL_MAX_CONCURRENT_ACTIVITIES => {
            let value = bytes
                .get(..2)
                .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
                .unwrap_or(0);
            serde_json::json!({ "value": value, "stringLength": string_length })
        }
        crate::SQL_GETDATA_EXTENSIONS => {
            let value = bytes
                .get(..4)
                .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                .unwrap_or(0);
            serde_json::json!({ "value": value, "stringLength": string_length })
        }
        crate::SQL_DRIVER_HDBC => {
            let value = bytes
                .get(..8)
                .map(|bytes| {
                    u64::from_le_bytes([
                        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6],
                        bytes[7],
                    ])
                })
                .unwrap_or(0);
            serde_json::json!({ "value": value, "stringLength": string_length })
        }
        crate::SQL_SCROLL_OPTIONS
        | crate::SQL_SCROLL_CONCURRENCY
        | crate::SQL_FETCH_DIRECTION
        | crate::SQL_STATIC_SENSITIVITY
        | crate::SQL_DYNAMIC_CURSOR_ATTRIBUTES1
        | crate::SQL_DYNAMIC_CURSOR_ATTRIBUTES2
        | crate::SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1
        | crate::SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2
        | crate::SQL_KEYSET_CURSOR_ATTRIBUTES1
        | crate::SQL_KEYSET_CURSOR_ATTRIBUTES2
        | crate::SQL_STATIC_CURSOR_ATTRIBUTES1
        | crate::SQL_STATIC_CURSOR_ATTRIBUTES2
        | 82 => {
            let value = bytes
                .get(..4)
                .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                .unwrap_or(0);
            serde_json::json!({ "value": value, "stringLength": string_length })
        }
        crate::SQL_CURSOR_COMMIT_BEHAVIOR | crate::SQL_CURSOR_ROLLBACK_BEHAVIOR => {
            let value = bytes
                .get(..2)
                .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
                .unwrap_or(0);
            serde_json::json!({ "value": value, "stringLength": string_length })
        }
        _ if null_value => serde_json::json!({ "stringLength": string_length }),
        _ => {
            let length = bytes
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(bytes.len());
            serde_json::json!({
                "text": crate::decode_ansi(&bytes[..length]),
                "stringLength": string_length,
            })
        }
    }
}

/// Map a captured `SQLGetFunctions` id symbol onto its numeric value. The two
/// array selectors have their own symbols; `FunctionId(n)` records an id the
/// capture has no symbol for.
pub(super) fn function_id_code(name: &str) -> Result<SQLUSMALLINT, String> {
    match name {
        "SQL_API_ALL_FUNCTIONS" => Ok(SQL_API_ALL_FUNCTIONS),
        "SQL_API_ODBC3_ALL_FUNCTIONS" => Ok(SQL_API_ODBC3_ALL_FUNCTIONS),
        other => {
            if let Some(id) = crate::functions::id(other) {
                return Ok(id);
            }
            let number = other
                .strip_prefix("FunctionId(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown function id '{other}'"))?;
            number
                .parse::<SQLUSMALLINT>()
                .map_err(|_| format!("function id '{other}' is outside SQLUSMALLINT"))
        }
    }
}

/// The ODBC symbol for a function id, or its numeric form.
pub(super) fn function_symbol(function_id: SQLUSMALLINT) -> String {
    crate::functions::name(function_id)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("FunctionId({function_id})"))
}

/// Build the recorded `result` shape for a `SQLGetFunctions` step. The capture
/// matches only the return code, so this is documentation, not an assertion.
pub(super) fn get_functions_result(
    function_id: SQLUSMALLINT,
    words: &[SQLUSMALLINT],
) -> serde_json::Value {
    match function_id {
        SQL_API_ALL_FUNCTIONS => {
            let supported: Vec<String> = words
                .iter()
                .enumerate()
                .filter(|(_, value)| **value != 0)
                .map(|(id, _)| function_symbol(id as SQLUSMALLINT))
                .collect();
            serde_json::json!({
                "supportedFunctions": supported,
                "supportedCount": supported.len(),
            })
        }
        SQL_API_ODBC3_ALL_FUNCTIONS => {
            let supported: Vec<String> = (0..SQL_API_ODBC3_ALL_FUNCTIONS_SIZE * 16)
                .filter(|id| sql_func_exists(words, *id as SQLUSMALLINT))
                .map(|id| function_symbol(id as SQLUSMALLINT))
                .collect();
            serde_json::json!({
                "supportedFunctions": supported,
                "supportedCount": supported.len(),
            })
        }
        _ => {
            let value = words.first().copied().unwrap_or(SQL_FALSE);
            let name = if value == SQL_TRUE {
                "SQL_TRUE"
            } else {
                "SQL_FALSE"
            };
            serde_json::json!({ "supported": value, "supportedName": name })
        }
    }
}

/// Whether a `SQLColAttribute` step passes a null `CharacterAttributePtr`.
/// The capture records `"null"` for a null pointer and `"buffer"` for a real
/// one.
pub(super) fn attribute_null_buffer(step: &Step) -> Result<bool, String> {
    match step.args.get("characterAttribute") {
        Some(serde_json::Value::String(kind)) if kind == "null" => Ok(true),
        Some(serde_json::Value::String(kind)) if kind == "buffer" => Ok(false),
        Some(other) => Err(format!(
            "step '{}': unknown characterAttribute kind {other:?}",
            step.id
        )),
        None => Ok(false),
    }
}

/// Map a captured `SQLColAttribute` field symbol onto its descriptor-field
/// identifier. `FieldIdentifier(n)` records a numeric identifier the capture
/// does not have a symbol for.
pub(super) fn field_identifier_code(step: &Step, name: &str) -> Result<SQLUSMALLINT, String> {
    let field = match name {
        "SQL_DESC_CONCISE_TYPE" => SQL_DESC_CONCISE_TYPE,
        "SQL_DESC_TYPE" => SQL_DESC_TYPE,
        "SQL_DESC_NULLABLE" => SQL_DESC_NULLABLE,
        "SQL_DESC_PRECISION" => SQL_DESC_PRECISION,
        "SQL_COLUMN_PRECISION" => SQL_COLUMN_PRECISION,
        "SQL_DESC_SCALE" => SQL_DESC_SCALE,
        "SQL_COLUMN_SCALE" => SQL_COLUMN_SCALE,
        "SQL_DESC_LENGTH" => SQL_DESC_LENGTH,
        "SQL_COLUMN_LENGTH" => SQL_COLUMN_LENGTH,
        "SQL_DESC_OCTET_LENGTH" => SQL_DESC_OCTET_LENGTH,
        "SQL_DESC_DISPLAY_SIZE" => SQL_DESC_DISPLAY_SIZE,
        "SQL_DESC_UNSIGNED" => SQL_DESC_UNSIGNED,
        "SQL_DESC_UPDATABLE" => SQL_DESC_UPDATABLE,
        "SQL_DESC_SEARCHABLE" => SQL_DESC_SEARCHABLE,
        "SQL_DESC_CASE_SENSITIVE" => SQL_DESC_CASE_SENSITIVE,
        "SQL_DESC_AUTO_UNIQUE_VALUE" => SQL_DESC_AUTO_UNIQUE_VALUE,
        "SQL_DESC_NUM_PREC_RADIX" => SQL_DESC_NUM_PREC_RADIX,
        "SQL_DESC_FIXED_PREC_SCALE" => SQL_DESC_FIXED_PREC_SCALE,
        "SQL_DESC_UNNAMED" => SQL_DESC_UNNAMED,
        "SQL_DESC_COUNT" => SQL_DESC_COUNT,
        "SQL_DESC_NAME" => SQL_DESC_NAME,
        "SQL_DESC_LABEL" => SQL_DESC_LABEL,
        "SQL_DESC_TYPE_NAME" => SQL_DESC_TYPE_NAME,
        "SQL_DESC_TABLE_NAME" => SQL_DESC_TABLE_NAME,
        "SQL_DESC_BASE_COLUMN_NAME" => SQL_DESC_BASE_COLUMN_NAME,
        "SQL_DESC_BASE_TABLE_NAME" => SQL_DESC_BASE_TABLE_NAME,
        "SQL_DESC_SCHEMA_NAME" => SQL_DESC_SCHEMA_NAME,
        "SQL_DESC_CATALOG_NAME" => SQL_DESC_CATALOG_NAME,
        "SQL_DESC_LITERAL_PREFIX" => SQL_DESC_LITERAL_PREFIX,
        "SQL_DESC_LITERAL_SUFFIX" => SQL_DESC_LITERAL_SUFFIX,
        "SQL_DESC_LOCAL_TYPE_NAME" => SQL_DESC_LOCAL_TYPE_NAME,
        "SQL_DESC_ALLOC_TYPE" => SQL_DESC_ALLOC_TYPE,
        "SQL_DESC_ARRAY_SIZE" => SQL_DESC_ARRAY_SIZE,
        "SQL_DESC_ARRAY_STATUS_PTR" => SQL_DESC_ARRAY_STATUS_PTR,
        "SQL_DESC_BIND_OFFSET_PTR" => SQL_DESC_BIND_OFFSET_PTR,
        "SQL_DESC_BIND_TYPE" => SQL_DESC_BIND_TYPE,
        "SQL_DESC_ROWS_PROCESSED_PTR" => SQL_DESC_ROWS_PROCESSED_PTR,
        "SQL_DESC_DATETIME_INTERVAL_CODE" => SQL_DESC_DATETIME_INTERVAL_CODE,
        "SQL_DESC_DATA_PTR" => SQL_DESC_DATA_PTR,
        "SQL_DESC_INDICATOR_PTR" => SQL_DESC_INDICATOR_PTR,
        "SQL_DESC_OCTET_LENGTH_PTR" => SQL_DESC_OCTET_LENGTH_PTR,
        "SQL_DESC_PARAMETER_TYPE" => SQL_DESC_PARAMETER_TYPE,
        other => {
            let number = other
                .strip_prefix("FieldIdentifier(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("step '{}': unknown field identifier '{other}'", step.id))?;
            return number.parse::<SQLUSMALLINT>().map_err(|_| {
                format!(
                    "step '{}': field identifier '{other}' is outside SQLUSMALLINT",
                    step.id
                )
            });
        }
    };
    Ok(field)
}

/// Whether a `SQLDescribeCol` step passes a null `ColumnName` pointer. The
/// capture records `"null"` for a null pointer and `"buffer"` for a real one.
pub(super) fn describe_col_null_name(step: &Step) -> Result<bool, String> {
    match step.args.get("columnName") {
        None | Some(serde_json::Value::Null) => Ok(false),
        Some(serde_json::Value::String(name)) if name == "null" => Ok(true),
        Some(serde_json::Value::String(name)) if name == "buffer" => Ok(false),
        Some(other) => Err(format!(
            "step '{}': unknown columnName kind {other:?}",
            step.id
        )),
    }
}

/// The captured symbol for an ODBC concise SQL type.
pub(super) fn data_type_symbol(code: SQLSMALLINT) -> Result<&'static str, String> {
    match code {
        -10 => Ok("SQL_WLONGVARCHAR"),
        -9 => Ok("SQL_WVARCHAR"),
        -8 => Ok("SQL_WCHAR"),
        -7 => Ok("SQL_BIT"),
        -6 => Ok("SQL_TINYINT"),
        -5 => Ok("SQL_BIGINT"),
        -4 => Ok("SQL_BINARY"),
        -3 => Ok("SQL_VARBINARY"),
        -2 => Ok("SQL_LONGVARBINARY"),
        -1 => Ok("SQL_LONGVARCHAR"),
        1 => Ok("SQL_CHAR"),
        2 => Ok("SQL_NUMERIC"),
        3 => Ok("SQL_DECIMAL"),
        4 => Ok("SQL_INTEGER"),
        5 => Ok("SQL_SMALLINT"),
        6 => Ok("SQL_FLOAT"),
        7 => Ok("SQL_REAL"),
        8 => Ok("SQL_DOUBLE"),
        12 => Ok("SQL_VARCHAR"),
        91 => Ok("SQL_TYPE_DATE"),
        92 => Ok("SQL_TYPE_TIME"),
        93 => Ok("SQL_TYPE_TIMESTAMP"),
        other => Err(format!("unknown SQL data type code {other}")),
    }
}

/// Map a captured `SQLGetTypeInfo` data-type symbol onto its numeric value.
/// The capture records `SQL_TYPE(n)` for a value it has no symbol for.
pub(super) fn data_type_code(name: &str) -> Result<SQLSMALLINT, String> {
    let code = match name {
        "SQL_ALL_TYPES" => 0,
        "SQL_CHAR" => 1,
        "SQL_NUMERIC" => 2,
        "SQL_DECIMAL" => 3,
        "SQL_INTEGER" => 4,
        "SQL_SMALLINT" => 5,
        "SQL_FLOAT" => 6,
        "SQL_REAL" => 7,
        "SQL_DOUBLE" => 8,
        "SQL_DATETIME" | "SQL_DATE" => 9,
        "SQL_TIME" => 10,
        "SQL_TIMESTAMP" => 11,
        "SQL_VARCHAR" => 12,
        "SQL_LONGVARCHAR" => -1,
        "SQL_BINARY" => -2,
        "SQL_VARBINARY" => -3,
        "SQL_LONGVARBINARY" => -4,
        "SQL_BIGINT" => -5,
        "SQL_TINYINT" => -6,
        "SQL_BIT" => -7,
        "SQL_WCHAR" => -8,
        "SQL_WVARCHAR" => -9,
        "SQL_WLONGVARCHAR" => -10,
        "SQL_GUID" => -11,
        "SQL_TYPE_DATE" => 91,
        "SQL_TYPE_TIME" => 92,
        "SQL_TYPE_TIMESTAMP" => 93,
        "SQL_INTERVAL_YEAR" => 101,
        "SQL_INTERVAL_MONTH" => 102,
        "SQL_INTERVAL_DAY" => 103,
        "SQL_INTERVAL_HOUR" => 104,
        "SQL_INTERVAL_MINUTE" => 105,
        "SQL_INTERVAL_SECOND" => 106,
        "SQL_INTERVAL_YEAR_TO_MONTH" => 107,
        "SQL_INTERVAL_DAY_TO_HOUR" => 108,
        "SQL_INTERVAL_DAY_TO_MINUTE" => 109,
        "SQL_INTERVAL_DAY_TO_SECOND" => 110,
        "SQL_INTERVAL_HOUR_TO_MINUTE" => 111,
        "SQL_INTERVAL_HOUR_TO_SECOND" => 112,
        "SQL_INTERVAL_MINUTE_TO_SECOND" => 113,
        "SQL_TYPE_UTCDATETIME" => 144,
        "SQL_TYPE_UTCTIME" => 145,
        other => {
            let number = other
                .strip_prefix("SQL_TYPE(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("unknown SQL data type '{other}'"))?;
            return number
                .parse::<SQLSMALLINT>()
                .map_err(|_| format!("SQL data type '{other}' is outside SQLSMALLINT"));
        }
    };
    Ok(code)
}

pub(super) fn arg_str<'a>(step: &'a Step, key: &str) -> Result<&'a str, String> {
    step.args
        .get(key)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("step '{}': missing string arg '{key}'", step.id))
}

/// Validate a recorded handle-name argument when the capture records one, so
/// a capture/runner divergence over which handle a step targets fails loudly.
pub(super) fn expect_arg(step: &Step, key: &str, expected: &str) -> Result<(), String> {
    match step.args.get(key) {
        None | Some(serde_json::Value::Null) => Ok(()),
        Some(serde_json::Value::String(value)) if value == expected => Ok(()),
        Some(other) => Err(format!(
            "step '{}': arg '{key}' is {other:?}, expected '{expected}'",
            step.id
        )),
    }
}

/// The connect output buffer length, bounded: a mangled baseline must fail
/// with an error, not abort the harness on a huge allocation.
pub(super) fn output_length(step: &Step) -> Result<usize, String> {
    const MAX_OUTPUT_LENGTH: i64 = 1024 * 1024;
    let length = arg_i64(step, "outputLength")?;
    if (1..=MAX_OUTPUT_LENGTH).contains(&length) {
        Ok(length as usize)
    } else {
        Err(format!(
            "step '{}': outputLength {length} is outside 1..={MAX_OUTPUT_LENGTH}",
            step.id
        ))
    }
}

/// The diagnostic record number, range-checked so a mangled baseline cannot
/// truncate silently.
pub(super) fn record_number(step: &Step) -> Result<SQLSMALLINT, String> {
    let record = arg_i64(step, "record")?;
    if (0..=i16::MAX as i64).contains(&record) {
        Ok(record as SQLSMALLINT)
    } else {
        Err(format!(
            "step '{}': record {record} is out of range",
            step.id
        ))
    }
}

pub(super) fn arg_i64(step: &Step, key: &str) -> Result<i64, String> {
    step.args
        .get(key)
        .and_then(serde_json::Value::as_i64)
        .ok_or_else(|| format!("step '{}': missing numeric arg '{key}'", step.id))
}

/// An unsigned numeric argument (for example `SQLBindParameter`'s `SQLULEN`
/// `ColumnSize`, whose range exceeds `i64`).
pub(super) fn arg_u64(step: &Step, key: &str) -> Result<u64, String> {
    step.args
        .get(key)
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| format!("step '{}': missing unsigned numeric arg '{key}'", step.id))
}

/// The `SQLFreeStmt` option: a named capture symbol, or `option(<n>)` for an
/// option whose numeric value the capture records by value.
pub(super) fn free_stmt_option(step: &Step) -> Result<SQLUSMALLINT, String> {
    let name = arg_str(step, "option")?;
    match name {
        "SQL_CLOSE" => Ok(SQL_CLOSE),
        "SQL_DROP" => Ok(SQL_DROP),
        "SQL_UNBIND" => Ok(SQL_UNBIND),
        "SQL_RESET_PARAMS" => Ok(SQL_RESET_PARAMS),
        other => {
            let number = other
                .strip_prefix("option(")
                .and_then(|rest| rest.strip_suffix(')'))
                .ok_or_else(|| format!("step '{}': unknown free-stmt option '{other}'", step.id))?;
            number.parse::<SQLUSMALLINT>().map_err(|_| {
                format!(
                    "step '{}': free-stmt option '{other}' is outside SQLUSMALLINT",
                    step.id
                )
            })
        }
    }
}

/// The captured SQL text buffer, or `None` for a null `StatementText` pointer.
pub(super) fn statement_text(step: &Step) -> Result<Option<Vec<u8>>, String> {
    match step.args.get("sql") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(sql)) => {
            let mut bytes = sql.as_bytes().to_vec();
            bytes.push(0);
            Ok(Some(bytes))
        }
        Some(other) => Err(format!(
            "step '{}': unsupported sql argument {other:?}",
            step.id
        )),
    }
}

/// The `SQLPrepare`/`SQLExecDirect` text length: the recorded `textLength`, or
/// `SQL_NTS` when the capture used a NUL-terminated buffer.
pub(super) fn statement_text_length(step: &Step) -> Result<SQLINTEGER, String> {
    match step.args.get("textLength") {
        None | Some(serde_json::Value::Null) => Ok(crate::SQL_NTS_LEN as SQLINTEGER),
        Some(value) => {
            let length = value
                .as_i64()
                .ok_or_else(|| format!("step '{}': textLength is not a number", step.id))?;
            SQLINTEGER::try_from(length).map_err(|_| {
                format!(
                    "step '{}': textLength {length} is outside the SQLINTEGER range",
                    step.id
                )
            })
        }
    }
}
