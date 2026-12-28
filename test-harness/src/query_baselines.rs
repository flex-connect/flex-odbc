//! Query baselines and expected-result validation.
//!
//! `tools/sqlserver-baseline` captures the query cases and writes
//! `test-data/expected/query-baselines.json` alongside the human-readable
//! `test-data/expected/*.csv` views. This module loads the JSON oracle; it does
//! not parse CSV. The samples read the **source** files
//! (`test-data/customers.csv`, `test-data/orders.csv`) from
//! `FLEX_ODBC_SAMPLE_DATA`, which is implementation data, not a test-layer
//! concern.
//!
//! The loader accepts schema version 1 (string columns and string cells) and
//! version 2 (typed column objects, string-or-null cells, an optional
//! `readAs` mode, and optional parameter bindings). The `--queries` tier drives
//! execute -> metadata -> fetch -> get-data end to end and compares the
//! accumulated rows with the captured ones.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use flex_odbc::odbc::convert::cell_text;
use flex_odbc_proto::Page;
use serde_json::{Map, Value};

use crate::parameter_baselines::{ParameterBinding, ParameterBindingRecord, ParameterValue};
use crate::{SQLSMALLINT, SQLULEN};

/// The string-column schema the capture tool writes today.
const SCHEMA_VERSION_1: i64 = 1;

/// The typed-column, NULL-aware schema the runner also accepts.
const SCHEMA_VERSION_2: i64 = 2;

/// A v2 column's result metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnMetadata {
    pub type_code: SQLSMALLINT,
    pub column_size: SQLULEN,
    pub decimal_digits: SQLSMALLINT,
    pub nullable: bool,
}

/// A result column: its name and, in v2, the metadata to assert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryColumn {
    pub name: String,
    pub metadata: Option<ColumnMetadata>,
}

/// The C target used to read result columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReadMode {
    #[default]
    Char,
    Wchar,
}

/// The entrypoint used to send the query text. `Wchar` executes UTF-16LE
/// through `SQLExecDirectW`, so an N-prefixed literal can carry characters the
/// active code page cannot encode. It is independent of [`ReadMode`]: a case
/// may execute wide and still read `SQL_C_CHAR`.
///
/// A `Char` case is executed through an ANSI entrypoint in the active code
/// page, so its SQL must be ASCII: for the 7-bit range its UTF-8 bytes are
/// exactly its active-code-page bytes. `parse_case` rejects a non-ASCII `Char`
/// case, which keeps every downstream `sql.as_bytes()` site lossless.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExecMode {
    #[default]
    Char,
    Wchar,
}

/// A query and its expected rows.
#[derive(Debug, Clone, PartialEq)]
pub struct QueryCase {
    pub name: String,
    pub sql: String,
    pub ordered: bool,
    pub columns: Vec<QueryColumn>,
    /// `None` is an expected `SQL_NULL_DATA` cell.
    pub expected: Vec<Vec<Option<String>>>,
    pub read_as: ReadMode,
    pub exec_as: ExecMode,
    pub parameters: Vec<ParameterBinding>,
}

/// Environment variable naming the fixture directory explicitly.
pub const TEST_DATA_ENV: &str = "FLEX_ODBC_TEST_DATA";

/// Resolve the fixture directory from the environment value, the executable
/// directory, and the crate manifest directory.
///
/// Order: a set and non-empty `FLEX_ODBC_TEST_DATA` (used unconditionally, with
/// no existence check or fallback), `exe_dir/test-data` when it is a directory,
/// `exe_dir/../test-data` when it is a directory, then
/// `manifest_dir/../test-data`. When the executable directory is unavailable
/// (`None`), the beside-exe candidates are skipped.
pub fn resolve_data_dir(
    env_value: Option<&OsStr>,
    exe_dir: Option<&Path>,
    manifest_dir: &Path,
) -> PathBuf {
    if let Some(value) = env_value
        && !value.is_empty()
    {
        return PathBuf::from(value);
    }
    if let Some(exe_dir) = exe_dir {
        let beside_exe = exe_dir.join("test-data");
        if beside_exe.is_dir() {
            return beside_exe;
        }
        let above_exe = exe_dir.join("..").join("test-data");
        if above_exe.is_dir() {
            return above_exe;
        }
    }
    manifest_dir.join("..").join("test-data")
}

/// The shared fixture directory that also holds the samples' source CSVs.
pub fn data_dir() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let env_value = std::env::var_os(TEST_DATA_ENV);
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    resolve_data_dir(env_value.as_deref(), exe_dir.as_deref(), manifest_dir)
}

/// Path to the checked-in query baselines.
pub fn query_baselines_path() -> PathBuf {
    data_dir().join("expected").join("query-baselines.json")
}

/// Read and validate a query-baseline document.
pub fn load_query_cases(path: &Path) -> Result<Vec<QueryCase>, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    parse_query_cases(&text).map_err(|error| format!("{}: {error}", path.display()))
}

/// Every golden query case.
pub fn query_cases() -> Result<Vec<QueryCase>, String> {
    load_query_cases(&query_baselines_path())
}

/// Parse and validate a query-baseline document in either supported version.
pub fn parse_query_cases(text: &str) -> Result<Vec<QueryCase>, String> {
    let document: Value = serde_json::from_str(text)
        .map_err(|error| format!("query baseline: invalid JSON: {error}"))?;
    let object = document
        .as_object()
        .ok_or_else(|| "query baseline: the document must be an object".to_owned())?;
    let version = object
        .get("schemaVersion")
        .and_then(Value::as_i64)
        .ok_or_else(|| "query baseline: missing or non-integer schemaVersion".to_owned())?;
    if version != SCHEMA_VERSION_1 && version != SCHEMA_VERSION_2 {
        return Err(format!(
            "query baseline: unsupported schemaVersion {version}; expected 1 or 2"
        ));
    }
    let cases = object
        .get("cases")
        .and_then(Value::as_array)
        .ok_or_else(|| "query baseline: missing cases array".to_owned())?;
    if cases.is_empty() {
        return Err("query baseline: no query cases".to_owned());
    }

    let mut names = BTreeSet::new();
    let mut parsed = Vec::with_capacity(cases.len());
    for value in cases {
        let case = parse_case(value, version)?;
        if !names.insert(case.name.clone()) {
            return Err(format!("query baseline: duplicate case '{}'", case.name));
        }
        parsed.push(case);
    }
    Ok(parsed)
}

fn parse_case(value: &Value, version: i64) -> Result<QueryCase, String> {
    let object = value
        .as_object()
        .ok_or_else(|| "query baseline: a case must be an object".to_owned())?;
    let name_value = object.get("name").and_then(Value::as_str);
    let label = name_value
        .map(|name| format!("query baseline '{name}'"))
        .unwrap_or_else(|| "query baseline: a case".to_owned());
    let name = name_value.ok_or_else(|| format!("{label}: missing string name"))?;
    if name.trim().is_empty() {
        return Err(format!("{label}: empty name"));
    }
    let sql = object
        .get("sql")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{label}: missing string sql"))?;
    if sql.trim().is_empty() {
        return Err(format!("{label}: empty sql"));
    }
    let ordered = match object.get("ordered") {
        None => true,
        Some(Value::Bool(ordered)) => *ordered,
        Some(_) => return Err(format!("{label}: ordered must be a boolean")),
    };
    if version == SCHEMA_VERSION_1 {
        if object.contains_key("readAs") {
            return Err(format!(
                "{label}: readAs is not supported by schemaVersion 1"
            ));
        }
        if object.contains_key("execAs") {
            return Err(format!(
                "{label}: execAs is not supported by schemaVersion 1"
            ));
        }
        if object.contains_key("parameters") {
            return Err(format!(
                "{label}: parameters are not supported by schemaVersion 1"
            ));
        }
    }

    let column_values = object
        .get("columns")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{label}: missing columns array"))?;
    if column_values.is_empty() {
        return Err(format!("{label}: no columns"));
    }
    let columns = column_values
        .iter()
        .map(|column| parse_column(column, version, &label))
        .collect::<Result<Vec<_>, String>>()?;

    let rows = object
        .get("rows")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{label}: missing rows array"))?;
    let expected = rows
        .iter()
        .enumerate()
        .map(|(index, row)| parse_row(row, index, columns.len(), version, &label))
        .collect::<Result<Vec<_>, String>>()?;

    let read_as = match object.get("readAs") {
        None => ReadMode::Char,
        Some(Value::String(mode)) => match mode.as_str() {
            "char" => ReadMode::Char,
            "wchar" => ReadMode::Wchar,
            other => return Err(format!("{label}: unknown readAs '{other}'")),
        },
        Some(_) => return Err(format!("{label}: readAs must be a string")),
    };

    let exec_as = match object.get("execAs") {
        None => ExecMode::Char,
        Some(Value::String(mode)) => match mode.as_str() {
            "char" => ExecMode::Char,
            "wchar" => ExecMode::Wchar,
            other => return Err(format!("{label}: unknown execAs '{other}'")),
        },
        Some(_) => return Err(format!("{label}: execAs must be a string")),
    };

    // A `Char` case goes through an ANSI entrypoint in the active code page, so
    // its SQL must stay in the 7-bit range where UTF-8 bytes are CP_ACP bytes.
    // Without this guard the harness would send UTF-8 bytes to an ANSI call.
    if exec_as == ExecMode::Char && !sql.is_ascii() {
        return Err(format!(
            "{label}: non-ASCII SQL requires execAs: wchar (an execAs: char case is sent through an ANSI entrypoint in the active code page and must be ASCII)"
        ));
    }

    let parameters = match object.get("parameters") {
        None => Vec::new(),
        Some(Value::Array(values)) if version == SCHEMA_VERSION_2 => {
            parse_parameters(values, &label)?
        }
        Some(Value::Array(_)) => Vec::new(),
        Some(_) => return Err(format!("{label}: parameters must be an array")),
    };

    Ok(QueryCase {
        name: name.to_owned(),
        sql: sql.to_owned(),
        ordered,
        columns,
        expected,
        read_as,
        exec_as,
        parameters,
    })
}

fn parse_column(column: &Value, version: i64, label: &str) -> Result<QueryColumn, String> {
    if version == SCHEMA_VERSION_1 {
        let name = column.as_str().ok_or_else(|| {
            format!("{label}: schemaVersion 1 columns must be strings, not objects")
        })?;
        return Ok(QueryColumn {
            name: name.to_owned(),
            metadata: None,
        });
    }

    let object = column.as_object().ok_or_else(|| {
        format!("{label}: schemaVersion 2 columns must be metadata objects, not strings")
    })?;
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{label}: a column object is missing string name"))?;
    let type_code = required_smallint(object, "typeCode", label, name)?;
    let column_size = object
        .get("columnSize")
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("{label}: column '{name}' is missing non-negative columnSize"))?;
    let column_size = SQLULEN::try_from(column_size)
        .map_err(|_| format!("{label}: column '{name}' columnSize does not fit SQLULEN"))?;
    let decimal_digits = required_smallint(object, "decimalDigits", label, name)?;
    let nullable = object
        .get("nullable")
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("{label}: column '{name}' is missing boolean nullable"))?;
    Ok(QueryColumn {
        name: name.to_owned(),
        metadata: Some(ColumnMetadata {
            type_code,
            column_size,
            decimal_digits,
            nullable,
        }),
    })
}

fn required_smallint(
    object: &Map<String, Value>,
    field: &str,
    label: &str,
    column: &str,
) -> Result<SQLSMALLINT, String> {
    let value = object
        .get(field)
        .and_then(Value::as_i64)
        .ok_or_else(|| format!("{label}: column '{column}' is missing integer {field}"))?;
    SQLSMALLINT::try_from(value)
        .map_err(|_| format!("{label}: column '{column}' {field} {value} does not fit SQLSMALLINT"))
}

fn parse_row(
    row: &Value,
    index: usize,
    width: usize,
    version: i64,
    label: &str,
) -> Result<Vec<Option<String>>, String> {
    let cells = row
        .as_array()
        .ok_or_else(|| format!("{label}: row {index} is not an array"))?;
    if cells.len() != width {
        return Err(format!(
            "{label}: row {index} has {} cells; expected {width}",
            cells.len()
        ));
    }
    cells
        .iter()
        .map(|cell| {
            if cell.is_null() {
                if version == SCHEMA_VERSION_1 {
                    return Err(format!(
                        "{label}: row {index} has a null cell, which schemaVersion 1 does not support"
                    ));
                }
                Ok(None)
            } else if let Some(text) = cell.as_str() {
                Ok(Some(text.to_owned()))
            } else {
                Err(format!("{label}: row {index} has a non-string cell"))
            }
        })
        .collect()
}

fn parse_parameters(values: &[Value], label: &str) -> Result<Vec<ParameterBinding>, String> {
    let mut numbers = BTreeSet::new();
    let mut parameters = Vec::with_capacity(values.len());
    for value in values {
        let record: ParameterBindingRecord = serde_json::from_value(value.clone())
            .map_err(|error| format!("{label}: invalid parameter binding: {error}"))?;
        if record.number < 1 {
            return Err(format!(
                "{label}: parameter number {} is not 1-based",
                record.number
            ));
        }
        if !numbers.insert(record.number) {
            return Err(format!(
                "{label}: duplicate parameter number {}",
                record.number
            ));
        }
        let binding_value = ParameterValue::parse(&record.value)
            .map_err(|error| format!("{label} parameter {}: {error}", record.number))?;
        parameters.push(ParameterBinding {
            number: record.number,
            input_output_type: crate::SQL_PARAM_INPUT,
            value_type: record.value_type,
            parameter_type: record.parameter_type,
            column_size: record.column_size,
            decimal_digits: record.decimal_digits,
            value: binding_value,
        });
    }
    Ok(parameters)
}

/// Compare the rows of a sidecar `Page` with expected text rows.
pub fn compare_page(actual: &Page, expected: &[Vec<String>], ordered: bool) -> Result<(), String> {
    let actual_rows: Vec<Vec<String>> = actual
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| {
                    let cell = flex_odbc::odbc::domain::Cell::from(cell.clone());
                    cell_text(&cell).map_err(|error| error.message)
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()?;
    compare_rows(&actual_rows, expected, ordered)
}

/// Compare text rows, normalising numeric cells and optionally ignoring order.
pub fn compare_rows(
    actual: &[Vec<String>],
    expected: &[Vec<String>],
    ordered: bool,
) -> Result<(), String> {
    if actual.len() != expected.len() {
        return Err(format!(
            "row count: expected {}, got {}",
            expected.len(),
            actual.len()
        ));
    }

    let mut actual: Vec<Vec<String>> = actual.to_vec();
    let mut expected: Vec<Vec<String>> = expected.to_vec();
    if !ordered {
        actual.sort();
        expected.sort();
    }

    for (row_index, (actual_row, expected_row)) in actual.iter().zip(expected.iter()).enumerate() {
        if actual_row.len() != expected_row.len() {
            return Err(format!(
                "row {row_index}: expected {} columns, got {}",
                expected_row.len(),
                actual_row.len()
            ));
        }
        for (column_index, (actual_cell, expected_cell)) in
            actual_row.iter().zip(expected_row.iter()).enumerate()
        {
            if !cells_equal(actual_cell, expected_cell) {
                return Err(format!(
                    "row {row_index}, column {column_index}: expected {expected_cell:?}, got {actual_cell:?}"
                ));
            }
        }
    }
    Ok(())
}

/// Compare NULL-aware rows, normalising non-NULL cells and optionally
/// ignoring row order.
pub fn compare_query_rows(
    actual: &[Vec<Option<String>>],
    expected: &[Vec<Option<String>>],
    ordered: bool,
) -> Result<(), String> {
    if actual.len() != expected.len() {
        return Err(format!(
            "row count: expected {}, got {}",
            expected.len(),
            actual.len()
        ));
    }

    let mut actual: Vec<Vec<Option<String>>> = actual.to_vec();
    let mut expected: Vec<Vec<Option<String>>> = expected.to_vec();
    if !ordered {
        actual.sort();
        expected.sort();
    }

    for (row_index, (actual_row, expected_row)) in actual.iter().zip(expected.iter()).enumerate() {
        if actual_row.len() != expected_row.len() {
            return Err(format!(
                "row {row_index}: expected {} columns, got {}",
                expected_row.len(),
                actual_row.len()
            ));
        }
        for (column_index, (actual_cell, expected_cell)) in
            actual_row.iter().zip(expected_row.iter()).enumerate()
        {
            match (actual_cell, expected_cell) {
                (None, None) => {}
                (Some(actual), Some(expected)) if cells_equal(actual, expected) => {}
                _ => {
                    return Err(format!(
                        "row {row_index}, column {column_index}: expected {expected_cell:?}, got {actual_cell:?}"
                    ));
                }
            }
        }
    }
    Ok(())
}

fn cells_equal(actual: &str, expected: &str) -> bool {
    let actual = actual.trim();
    let expected = expected.trim();
    if let (Ok(actual), Ok(expected)) = (actual.parse::<f64>(), expected.parse::<f64>()) {
        return (actual - expected).abs() <= 1e-9;
    }
    if let (Some(actual), Some(expected)) = (parse_bool_value(actual), parse_bool_value(expected)) {
        return actual == expected;
    }
    actual == expected
}

fn parse_bool_value(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flex_odbc_proto::{Cell, Row, Value as ProtoValue, value};
    use serde_json::json;

    fn typed_cell(text: &str) -> Cell {
        let kind = if let Ok(integer) = text.parse::<i64>() {
            value::Kind::Integer(integer)
        } else if let Ok(double) = text.parse::<f64>() {
            value::Kind::DoubleValue(double)
        } else {
            value::Kind::Text(text.to_owned())
        };
        Cell {
            null: false,
            value: Some(ProtoValue { kind: Some(kind) }),
        }
    }

    fn page(rows: &[&[&str]]) -> Page {
        Page {
            rows: rows
                .iter()
                .map(|row| Row {
                    cells: row.iter().map(|cell| typed_cell(cell)).collect(),
                    bookmark: 0,
                })
                .collect(),
            has_more: false,
            ..Default::default()
        }
    }

    fn option_rows(rows: &[&[Option<&str>]]) -> Vec<Vec<Option<String>>> {
        rows.iter()
            .map(|row| row.iter().map(|cell| cell.map(str::to_owned)).collect())
            .collect()
    }

    fn v1_document() -> Value {
        json!({
            "schemaVersion": 1,
            "cases": [{
                "name": "legacy_columns",
                "sql": "select region, amount from totals",
                "columns": ["region", "amount"],
                "rows": [["CA", "50.25"]]
            }]
        })
    }

    #[test]
    fn checked_in_baselines_load_with_the_expected_cases() {
        let cases = query_cases().expect("query baselines load");
        assert_eq!(cases.len(), 10);

        let by_name = |name: &str| {
            cases
                .iter()
                .find(|case| case.name == name)
                .unwrap_or_else(|| panic!("missing case '{name}'"))
        };

        let country = by_name("country_revenue");
        assert_eq!(country.columns.len(), 2);
        assert_eq!(country.expected.len(), 4);

        let customers = by_name("customer_types");
        assert_eq!(customers.columns.len(), 7);
        assert_eq!(customers.expected.len(), 6);

        let orders = by_name("order_types");
        assert_eq!(orders.columns.len(), 7);
        assert_eq!(orders.expected.len(), 7);

        for case in &cases {
            assert!(!case.sql.trim().is_empty(), "{} has no sql", case.name);
            assert!(case.ordered, "{} should preserve capture order", case.name);
            let expected_parameters = usize::from(case.name == "customer_lookup_by_id");
            assert_eq!(
                case.parameters.len(),
                expected_parameters,
                "{} parameters",
                case.name
            );
            assert!(
                case.columns.iter().all(|column| column.metadata.is_some()),
                "{} should carry v2 metadata",
                case.name
            );
        }

        let parameterized = by_name("customer_lookup_by_id");
        assert_eq!(parameterized.parameters.len(), 1);
        let binding = &parameterized.parameters[0];
        assert_eq!(binding.number, 1);
        assert_eq!(binding.value_type, 1, "SQL_C_CHAR");
        assert_eq!(binding.parameter_type, 4, "SQL_INTEGER");
        assert_eq!(binding.column_size, 10);
        assert_eq!(binding.decimal_digits, 0);
        assert_eq!(binding.value, ParameterValue::Text("3".to_owned()));

        let scalar = by_name("scalar_edge_values");
        assert!(
            scalar
                .expected
                .iter()
                .any(|row| row.iter().any(Option::is_none)),
            "scalar_edge_values should exercise NULL cells"
        );

        let unicode = by_name("unicode_wchar");
        assert_eq!(unicode.read_as, ReadMode::Wchar);
        assert_eq!(unicode.exec_as, ExecMode::Wchar);

        let wide = by_name("wide_text");
        assert_eq!(wide.read_as, ReadMode::Char);
        assert_eq!(wide.exec_as, ExecMode::Wchar);

        let long = by_name("longvarchar_20kb");
        assert_eq!(long.columns.len(), 1);
        assert_eq!(long.columns[0].name, "long_text");
        assert_eq!(
            long.columns[0].metadata,
            Some(ColumnMetadata {
                type_code: -1,
                column_size: 2_147_483_647,
                decimal_digits: 0,
                nullable: true,
            })
        );
        assert_eq!(long.expected.len(), 1);
        assert_eq!(long.expected[0].len(), 1);
        let long_text = long.expected[0][0].as_deref().expect("long text");
        assert_eq!(long_text.len(), 20_000);
        assert!(
            long_text.bytes().all(|byte| byte == b'a'),
            "longvarchar_20kb row must be 20,000 ASCII 'a' bytes"
        );

        for case in &cases {
            let expected_exec = if matches!(case.name.as_str(), "unicode_wchar" | "wide_text") {
                ExecMode::Wchar
            } else {
                ExecMode::Char
            };
            assert_eq!(case.exec_as, expected_exec, "{} execAs", case.name);
        }

        let many = by_name("many_rows");
        assert_eq!(many.expected.len(), 147);

        let empty = by_name("empty_result");
        assert!(empty.expected.is_empty());
    }

    #[test]
    fn checked_in_path_and_text_parse_to_the_same_cases() {
        let from_path = load_query_cases(&query_baselines_path()).expect("path loads");
        let from_text = parse_query_cases(
            &std::fs::read_to_string(query_baselines_path()).expect("baseline text"),
        )
        .expect("text loads");
        assert_eq!(from_path.len(), 10);
        assert_eq!(from_path, from_text);
    }

    #[test]
    fn v1_columns_map_to_names_without_metadata() {
        let cases = parse_query_cases(&v1_document().to_string()).expect("v1 document");
        assert_eq!(
            cases[0].columns,
            vec![
                QueryColumn {
                    name: "region".to_owned(),
                    metadata: None,
                },
                QueryColumn {
                    name: "amount".to_owned(),
                    metadata: None,
                },
            ]
        );
        assert_eq!(
            cases[0].expected,
            vec![vec![Some("CA".to_owned()), Some("50.25".to_owned())]]
        );
    }

    #[test]
    fn unsupported_versions_are_rejected() {
        let mut document = v1_document();
        document["schemaVersion"] = json!(3);
        let error = parse_query_cases(&document.to_string()).expect_err("version 3");
        assert!(error.contains("schemaVersion"), "{error}");
    }

    #[test]
    fn v1_presence_rules_are_enforced() {
        let mut document = v1_document();
        document["cases"][0]["readAs"] = json!("char");
        let error = parse_query_cases(&document.to_string()).expect_err("readAs");
        assert!(error.contains("readAs"), "{error}");

        let mut document = v1_document();
        document["cases"][0]["parameters"] = json!([]);
        let error = parse_query_cases(&document.to_string()).expect_err("parameters");
        assert!(error.contains("parameters"), "{error}");

        let mut document = v1_document();
        document["cases"][0]["rows"][0][0] = Value::Null;
        let error = parse_query_cases(&document.to_string()).expect_err("null");
        assert!(error.contains("null"), "{error}");
    }

    fn one_case_document(sql: &str, exec_as: Option<&str>) -> Value {
        let mut case = json!({
            "name": "one",
            "sql": sql,
            "columns": [{
                "name": "a",
                "typeCode": 12,
                "columnSize": 10,
                "decimalDigits": 0,
                "nullable": false
            }],
            "rows": [["1"]]
        });
        if let Some(exec_as) = exec_as {
            case["execAs"] = json!(exec_as);
        }
        json!({ "schemaVersion": 2, "cases": [case] })
    }

    #[test]
    fn non_ascii_char_case_is_rejected() {
        let document = one_case_document("select N'caf\u{e9}'", Some("char"));
        let error = parse_query_cases(&document.to_string()).expect_err("non-ASCII char");
        assert!(error.contains("'one'"), "{error}");
        assert!(error.contains("wchar"), "{error}");
    }

    #[test]
    fn non_ascii_wchar_case_parses() {
        let document = one_case_document("select N'caf\u{e9}'", Some("wchar"));
        let cases = parse_query_cases(&document.to_string()).expect("non-ASCII wchar");
        assert_eq!(cases[0].exec_as, ExecMode::Wchar);
    }

    #[test]
    fn ascii_char_case_is_unchanged() {
        let document = one_case_document("select 'cafe'", Some("char"));
        let cases = parse_query_cases(&document.to_string()).expect("ASCII char");
        assert_eq!(cases[0].exec_as, ExecMode::Char);
    }

    #[test]
    fn v1_non_ascii_sql_is_rejected() {
        let mut document = v1_document();
        document["cases"][0]["sql"] = json!("select N'caf\u{e9}'");
        let error = parse_query_cases(&document.to_string()).expect_err("non-ASCII v1");
        assert!(error.contains("wchar"), "{error}");
    }

    #[test]
    fn non_integer_column_metadata_is_rejected() {
        let document = json!({
            "schemaVersion": 2,
            "cases": [{
                "name": "one",
                "sql": "select a from t",
                "columns": [{
                    "name": "a",
                    "typeCode": 12,
                    "columnSize": -1,
                    "decimalDigits": 0,
                    "nullable": false
                }],
                "rows": [["1"]]
            }]
        });
        let error = parse_query_cases(&document.to_string()).expect_err("negative size");
        assert!(error.contains("columnSize"), "{error}");
    }

    #[test]
    fn boolean_cells_are_normalized_by_comparison() {
        let actual = vec![vec!["1".to_owned(), "false".to_owned()]];
        let expected = vec![vec!["true".to_owned(), "0".to_owned()]];
        compare_rows(&actual, &expected, true).expect("booleans should normalize");
    }

    #[test]
    fn compare_page_accepts_expected_rows() {
        let case = query_cases()
            .expect("cases")
            .into_iter()
            .find(|case| case.name == "country_revenue")
            .expect("country_revenue");
        let expected: Vec<Vec<String>> = case
            .expected
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cell| cell.clone().unwrap_or_default())
                    .collect()
            })
            .collect();
        let actual = page(&[
            &["CA", "50.25"],
            &["DE", "300.0"],
            &["FR", "100.00"],
            &["US", "400"],
        ]);
        compare_page(&actual, &expected, true).expect("rows should match");
    }

    #[test]
    fn compare_page_rejects_wrong_values() {
        let case = query_cases()
            .expect("cases")
            .into_iter()
            .find(|case| case.name == "country_revenue")
            .expect("country_revenue");
        let expected: Vec<Vec<String>> = case
            .expected
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cell| cell.clone().unwrap_or_default())
                    .collect()
            })
            .collect();
        let actual = page(&[
            &["CA", "50.25"],
            &["DE", "300.00"],
            &["FR", "100.00"],
            &["US", "1"],
        ]);
        let error = compare_page(&actual, &expected, true).expect_err("should differ");
        assert!(error.contains("400.00"), "unexpected error: {error}");
    }

    #[test]
    fn null_cells_need_matching_null_cells() {
        let expected = option_rows(&[&[None, Some("1")]]);
        let actual = option_rows(&[&[None, Some("1")]]);
        compare_query_rows(&actual, &expected, true).expect("NULLs match");

        let text_actual = option_rows(&[&[Some("x"), Some("1")]]);
        assert!(compare_query_rows(&text_actual, &expected, true).is_err());

        let null_actual = option_rows(&[&[None, None]]);
        assert!(compare_query_rows(&null_actual, &expected, true).is_err());
    }

    #[test]
    fn unordered_comparison_sorts_option_cells() {
        let expected = option_rows(&[&[None], &[Some("1")]]);
        let actual = option_rows(&[&[Some("1")], &[None]]);
        compare_query_rows(&actual, &expected, false).expect("unordered rows match");
    }

    #[test]
    fn resolve_data_dir_uses_non_empty_env_unconditionally() {
        let temp = tempfile::tempdir().expect("tempdir");
        let exe_dir = temp.path().join("bin");
        let manifest_dir = temp.path().join("crate");
        std::fs::create_dir_all(exe_dir.join("test-data")).expect("beside-exe fixture");
        let selected = temp.path().join("does-not-exist");
        assert_eq!(
            resolve_data_dir(Some(selected.as_os_str()), Some(&exe_dir), &manifest_dir),
            selected,
            "a non-empty env value wins even when it does not exist"
        );
    }

    #[test]
    fn resolve_data_dir_treats_empty_env_as_unset() {
        let temp = tempfile::tempdir().expect("tempdir");
        let exe_dir = temp.path().join("bin");
        let manifest_dir = temp.path().join("crate");
        std::fs::create_dir_all(exe_dir.join("test-data")).expect("beside-exe fixture");
        assert_eq!(
            resolve_data_dir(
                Some(std::ffi::OsStr::new("")),
                Some(&exe_dir),
                &manifest_dir
            ),
            exe_dir.join("test-data"),
            "an empty env value falls through to the beside-exe directory"
        );
    }

    #[test]
    fn resolve_data_dir_finds_beside_exe_directory() {
        let temp = tempfile::tempdir().expect("tempdir");
        let exe_dir = temp.path().join("bin");
        let manifest_dir = temp.path().join("crate");
        std::fs::create_dir_all(exe_dir.join("test-data")).expect("beside-exe fixture");
        assert_eq!(
            resolve_data_dir(None, Some(&exe_dir), &manifest_dir),
            exe_dir.join("test-data")
        );
    }

    #[test]
    fn resolve_data_dir_finds_parent_directory() {
        let temp = tempfile::tempdir().expect("tempdir");
        let exe_dir = temp.path().join("bin");
        let manifest_dir = temp.path().join("crate");
        std::fs::create_dir_all(temp.path().join("test-data")).expect("parent fixture");
        assert_eq!(
            resolve_data_dir(None, Some(&exe_dir), &manifest_dir),
            exe_dir.join("..").join("test-data")
        );
    }

    #[test]
    fn resolve_data_dir_prefers_beside_exe_over_parent() {
        let temp = tempfile::tempdir().expect("tempdir");
        let exe_dir = temp.path().join("bin");
        let manifest_dir = temp.path().join("crate");
        std::fs::create_dir_all(exe_dir.join("test-data")).expect("beside-exe fixture");
        std::fs::create_dir_all(temp.path().join("test-data")).expect("parent fixture");
        assert_eq!(
            resolve_data_dir(None, Some(&exe_dir), &manifest_dir),
            exe_dir.join("test-data")
        );
    }

    #[test]
    fn resolve_data_dir_falls_back_to_manifest_directory() {
        let temp = tempfile::tempdir().expect("tempdir");
        let exe_dir = temp.path().join("elsewhere").join("bin");
        let manifest_dir = temp.path().join("repo").join("test-harness");
        let manifest_data = temp.path().join("repo").join("test-data");
        std::fs::create_dir_all(&manifest_data).expect("manifest fixture");
        assert_eq!(
            resolve_data_dir(None, Some(&exe_dir), &manifest_dir),
            manifest_dir.join("..").join("test-data")
        );
    }

    #[test]
    fn resolve_data_dir_ignores_a_non_directory_test_data_file() {
        let temp = tempfile::tempdir().expect("tempdir");
        let exe_dir = temp.path().join("bin");
        let manifest_dir = temp.path().join("repo").join("test-harness");
        let manifest_data = temp.path().join("repo").join("test-data");
        std::fs::create_dir_all(&exe_dir).expect("exe dir");
        std::fs::create_dir_all(&manifest_data).expect("manifest fixture");
        std::fs::write(exe_dir.join("test-data"), "not a directory").expect("file fixture");
        assert_eq!(
            resolve_data_dir(None, Some(&exe_dir), &manifest_dir),
            manifest_dir.join("..").join("test-data")
        );
    }

    #[test]
    fn resolve_data_dir_without_exe_dir_falls_back_to_manifest_directory() {
        let temp = tempfile::tempdir().expect("tempdir");
        let manifest_dir = temp.path().join("repo").join("test-harness");
        let manifest_data = temp.path().join("repo").join("test-data");
        std::fs::create_dir_all(&manifest_data).expect("manifest fixture");
        // A `test-data` directory inside the manifest directory itself is not a
        // candidate; the fallback is always `manifest_dir/../test-data`.
        std::fs::create_dir_all(manifest_dir.join("test-data")).expect("manifest-local fixture");
        assert_eq!(
            resolve_data_dir(None, None, &manifest_dir),
            manifest_dir.join("..").join("test-data")
        );
    }

    #[test]
    fn resolve_data_dir_without_exe_dir_still_prefers_non_empty_env() {
        let temp = tempfile::tempdir().expect("tempdir");
        let manifest_dir = temp.path().join("repo").join("test-harness");
        let selected = temp.path().join("does-not-exist");
        assert_eq!(
            resolve_data_dir(Some(selected.as_os_str()), None, &manifest_dir),
            selected,
            "a non-empty env value wins even when exe_dir is unavailable"
        );
    }
}
