//! Parameter baselines: a hand-authored, schema-version-1 fixture for the
//! `--parameters` tier.
//!
//! `test-data/expected/parameter-baselines.json` is not a SQL Server capture.
//! Each case binds typed values with `SQLBindParameter`, executes the
//! statement, and expects the rows the parameterized query returns. Row
//! comparison reuses [`crate::query_baselines::compare_rows`], so the numeric,
//! boolean, and exact-text rules match `--queries`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::query_baselines::data_dir;
use crate::{SQLSMALLINT, SQLULEN, SQLUSMALLINT};

/// The parameter-baseline schema this module understands.
pub const PARAMETER_SCHEMA_VERSION: u32 = 1;

/// A parameter-baseline document.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParameterBaselineDocument {
    pub schema_version: u32,
    pub cases: Vec<ParameterCaseRecord>,
}

/// One case as written in the fixture.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParameterCaseRecord {
    pub name: String,
    pub sql: String,
    #[serde(default = "ordered_by_default")]
    pub ordered: bool,
    pub parameters: Vec<ParameterBindingRecord>,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// One input binding as written in the fixture.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParameterBindingRecord {
    pub number: SQLUSMALLINT,
    pub value_type: SQLSMALLINT,
    pub parameter_type: SQLSMALLINT,
    pub column_size: SQLULEN,
    pub decimal_digits: SQLSMALLINT,
    pub value: serde_json::Value,
}

fn ordered_by_default() -> bool {
    true
}

/// A typed C value. The variant names the value's kind so the runner builds the
/// buffer from the value itself, not from a placeholder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParameterValue {
    /// Character text: active-code-page bytes for `SQL_C_CHAR` and UTF-16LE for
    /// `SQL_C_WCHAR`.
    Text(String),
}

impl ParameterValue {
    fn parse(value: &serde_json::Value) -> Result<Self, String> {
        let Some(object) = value.as_object() else {
            return Err("value must be a typed object".to_owned());
        };
        let mut entries = object.iter();
        let Some((variant, payload)) = entries.next() else {
            return Err("value must name one variant".to_owned());
        };
        if entries.next().is_some() {
            return Err("value must name exactly one variant".to_owned());
        }
        match variant.as_str() {
            "text" => payload
                .as_str()
                .map(|text| Self::Text(text.to_owned()))
                .ok_or_else(|| "value.text must be a string".to_owned()),
            other => Err(format!("unknown value variant '{other}'")),
        }
    }
}

/// A parameter case with its typed bindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParameterCase {
    pub name: String,
    pub sql: String,
    pub ordered: bool,
    pub parameters: Vec<ParameterBinding>,
    pub columns: Vec<String>,
    pub expected: Vec<Vec<String>>,
}

/// One input binding for `SQLBindParameter(SQL_PARAM_INPUT)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParameterBinding {
    pub number: SQLUSMALLINT,
    pub value_type: SQLSMALLINT,
    pub parameter_type: SQLSMALLINT,
    pub column_size: SQLULEN,
    pub decimal_digits: SQLSMALLINT,
    pub value: ParameterValue,
}

/// Path to the checked-in parameter fixture.
pub fn parameter_baselines_path() -> PathBuf {
    data_dir().join("expected").join("parameter-baselines.json")
}

/// Read and deserialize a parameter-baseline document.
pub fn load(path: &Path) -> Result<ParameterBaselineDocument, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

/// Every parameter case, validated and with each typed value parsed.
pub fn parameter_cases() -> Result<Vec<ParameterCase>, String> {
    let document = load(&parameter_baselines_path())?;
    validate(&document)?;
    document
        .cases
        .into_iter()
        .map(|case| {
            let parameters = case
                .parameters
                .into_iter()
                .map(|binding| {
                    let value = ParameterValue::parse(&binding.value).map_err(|error| {
                        format!(
                            "parameter baseline '{}' parameter {}: {error}",
                            case.name, binding.number
                        )
                    })?;
                    Ok(ParameterBinding {
                        number: binding.number,
                        value_type: binding.value_type,
                        parameter_type: binding.parameter_type,
                        column_size: binding.column_size,
                        decimal_digits: binding.decimal_digits,
                        value,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(ParameterCase {
                name: case.name,
                sql: case.sql,
                ordered: case.ordered,
                parameters,
                columns: case.columns,
                expected: case.rows,
            })
        })
        .collect()
}

fn validate(document: &ParameterBaselineDocument) -> Result<(), String> {
    if document.schema_version != PARAMETER_SCHEMA_VERSION {
        return Err(format!(
            "{}: unsupported schemaVersion {}; expected {PARAMETER_SCHEMA_VERSION}",
            parameter_baselines_path().display(),
            document.schema_version
        ));
    }
    if document.cases.is_empty() {
        return Err(format!(
            "{}: no parameter cases",
            parameter_baselines_path().display()
        ));
    }

    let mut names = BTreeSet::new();
    for case in &document.cases {
        if case.name.trim().is_empty() {
            return Err("parameter baseline: a case has an empty name".to_owned());
        }
        if !names.insert(case.name.as_str()) {
            return Err(format!(
                "parameter baseline: duplicate case '{}'",
                case.name
            ));
        }
        if case.sql.trim().is_empty() {
            return Err(format!("parameter baseline '{}': empty sql", case.name));
        }
        if case.columns.is_empty() {
            return Err(format!("parameter baseline '{}': no columns", case.name));
        }

        let mut numbers = BTreeSet::new();
        for binding in &case.parameters {
            if binding.number < 1 {
                return Err(format!(
                    "parameter baseline '{}': parameter number {} is not 1-based",
                    case.name, binding.number
                ));
            }
            if !numbers.insert(binding.number) {
                return Err(format!(
                    "parameter baseline '{}': duplicate parameter number {}",
                    case.name, binding.number
                ));
            }
            ParameterValue::parse(&binding.value).map_err(|error| {
                format!(
                    "parameter baseline '{}' parameter {}: {error}",
                    case.name, binding.number
                )
            })?;
        }

        for (index, row) in case.rows.iter().enumerate() {
            if row.len() != case.columns.len() {
                return Err(format!(
                    "parameter baseline '{}': row {index} has {} cells; expected {}",
                    case.name,
                    row.len(),
                    case.columns.len()
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(cases: Vec<ParameterCaseRecord>) -> ParameterBaselineDocument {
        ParameterBaselineDocument {
            schema_version: PARAMETER_SCHEMA_VERSION,
            cases,
        }
    }

    fn case(name: &str, parameters: Vec<ParameterBindingRecord>) -> ParameterCaseRecord {
        ParameterCaseRecord {
            name: name.to_owned(),
            sql: "select name from customers where customer_id = ?".to_owned(),
            ordered: true,
            parameters,
            columns: vec!["name".to_owned()],
            rows: vec![vec!["Carol".to_owned()]],
        }
    }

    fn binding(number: SQLUSMALLINT, value: serde_json::Value) -> ParameterBindingRecord {
        ParameterBindingRecord {
            number,
            value_type: 1,
            parameter_type: 4,
            column_size: 10,
            decimal_digits: 0,
            value,
        }
    }

    #[test]
    fn checked_in_fixture_loads_the_expected_cases() {
        let cases = parameter_cases().expect("parameter baselines load");
        assert_eq!(cases.len(), 2);
        let names: Vec<&str> = cases.iter().map(|case| case.name.as_str()).collect();
        assert_eq!(names, ["customer_lookup_carol", "customer_lookup_frank"]);
        for case in &cases {
            assert_eq!(case.parameters.len(), 1);
            assert_eq!(case.parameters[0].number, 1);
            assert_eq!(
                case.parameters[0].value,
                ParameterValue::Text(if case.name.ends_with("carol") {
                    "3".to_owned()
                } else {
                    "6".to_owned()
                })
            );
            assert_eq!(
                case.expected,
                vec![vec![if case.name.ends_with("carol") {
                    "Carol".to_owned()
                } else {
                    "Frank".to_owned()
                }]]
            );
        }
    }

    #[test]
    fn schema_version_is_checked() {
        let mut document = fixture(vec![case(
            "one",
            vec![binding(1, serde_json::json!({"text": "3"}))],
        )]);
        document.schema_version = PARAMETER_SCHEMA_VERSION + 1;
        let error = validate(&document).expect_err("wrong version should fail");
        assert!(error.contains("schemaVersion"), "{error}");
    }

    #[test]
    fn duplicate_case_names_are_rejected() {
        let document = fixture(vec![
            case("one", vec![binding(1, serde_json::json!({"text": "3"}))]),
            case("one", vec![binding(1, serde_json::json!({"text": "6"}))]),
        ]);
        let error = validate(&document).expect_err("duplicate names should fail");
        assert!(error.contains("duplicate"), "{error}");
    }

    #[test]
    fn parameter_numbers_must_be_one_based_and_unique() {
        let document = fixture(vec![case(
            "one",
            vec![binding(0, serde_json::json!({"text": "3"}))],
        )]);
        let error = validate(&document).expect_err("zero number should fail");
        assert!(error.contains("1-based"), "{error}");

        let document = fixture(vec![case(
            "one",
            vec![
                binding(1, serde_json::json!({"text": "3"})),
                binding(1, serde_json::json!({"text": "6"})),
            ],
        )]);
        let error = validate(&document).expect_err("duplicate number should fail");
        assert!(error.contains("duplicate parameter number"), "{error}");
    }

    #[test]
    fn unknown_or_ambiguous_value_variants_are_rejected() {
        let unknown = fixture(vec![case(
            "one",
            vec![binding(1, serde_json::json!({"integer": 3}))],
        )]);
        let error = validate(&unknown).expect_err("unknown variant should fail");
        assert!(error.contains("unknown value variant"), "{error}");

        let ambiguous = fixture(vec![case(
            "one",
            vec![binding(1, serde_json::json!({"text": "3", "integer": 3}))],
        )]);
        let error = validate(&ambiguous).expect_err("two variants should fail");
        assert!(error.contains("exactly one"), "{error}");
    }

    #[test]
    fn ragged_rows_are_rejected() {
        let mut case = case("one", vec![binding(1, serde_json::json!({"text": "3"}))]);
        case.columns.push("extra".to_owned());
        let document = fixture(vec![case]);
        let error = validate(&document).expect_err("ragged row should fail");
        assert!(error.contains("row 0"), "{error}");
    }
}
