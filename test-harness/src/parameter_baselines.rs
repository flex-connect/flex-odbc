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

use crate::convert::types::{
    SQL_C_CHAR, SQL_C_DOUBLE, SQL_C_FLOAT, SQL_C_SLONG, SQL_C_TYPE_DATE, SQL_C_TYPE_TIME,
    SQL_C_TYPE_TIMESTAMP, SQL_C_WCHAR,
};
use crate::query_baselines::data_dir;
use crate::{SQL_PARAM_INPUT, SQLSMALLINT, SQLULEN, SQLUSMALLINT};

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

/// A `SQL_TIMESTAMP_STRUCT` value: calendar fields plus billionths of a second.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timestamp {
    pub year: i16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub fraction: u32,
}

impl Timestamp {
    /// Parse `YYYY-MM-DDTHH:MM:SS` with an optional `.fraction`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let invalid = || format!("value.timestamp must be YYYY-MM-DDTHH:MM:SS, got {text:?}");
        let (date, clock) = text.split_once('T').ok_or_else(invalid)?;
        let mut date_parts = date.split('-');
        let year = parse_part::<i16>(date_parts.next(), &invalid)?.ok_or_else(invalid)?;
        let month = parse_part::<u16>(date_parts.next(), &invalid)?.ok_or_else(invalid)?;
        let day = parse_part::<u16>(date_parts.next(), &invalid)?.ok_or_else(invalid)?;
        if date_parts.next().is_some() {
            return Err(invalid());
        }
        let (time, fraction) = match clock.split_once('.') {
            Some((time, digits)) => (time, parse_fraction(digits, &invalid)?),
            None => (clock, 0),
        };
        let mut time_parts = time.split(':');
        let hour = parse_part::<u16>(time_parts.next(), &invalid)?.ok_or_else(invalid)?;
        let minute = parse_part::<u16>(time_parts.next(), &invalid)?.ok_or_else(invalid)?;
        let second = parse_part::<u16>(time_parts.next(), &invalid)?.ok_or_else(invalid)?;
        if time_parts.next().is_some()
            || !(0..=9999).contains(&year)
            || !(1..=12).contains(&month)
            || !(1..=31).contains(&day)
            || hour > 23
            || minute > 59
            || second > 59
        {
            return Err(invalid());
        }
        Ok(Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
            fraction,
        })
    }

    /// The 16-byte `SQL_TIMESTAMP_STRUCT` little-endian layout.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(16);
        bytes.extend_from_slice(&self.year.to_le_bytes());
        bytes.extend_from_slice(&self.month.to_le_bytes());
        bytes.extend_from_slice(&self.day.to_le_bytes());
        bytes.extend_from_slice(&self.hour.to_le_bytes());
        bytes.extend_from_slice(&self.minute.to_le_bytes());
        bytes.extend_from_slice(&self.second.to_le_bytes());
        bytes.extend_from_slice(&self.fraction.to_le_bytes());
        bytes
    }
}

/// A `SQL_DATE_STRUCT` value: a calendar date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    pub year: i16,
    pub month: u16,
    pub day: u16,
}

impl Date {
    /// Parse `YYYY-MM-DD`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let invalid = || format!("value.date must be YYYY-MM-DD, got {text:?}");
        let mut parts = text.split('-');
        let year = parse_part::<i16>(parts.next(), &invalid)?.ok_or_else(invalid)?;
        let month = parse_part::<u16>(parts.next(), &invalid)?.ok_or_else(invalid)?;
        let day = parse_part::<u16>(parts.next(), &invalid)?.ok_or_else(invalid)?;
        if parts.next().is_some()
            || !(0..=9999).contains(&year)
            || !(1..=12).contains(&month)
            || !(1..=31).contains(&day)
        {
            return Err(invalid());
        }
        Ok(Self { year, month, day })
    }

    /// The 6-byte `SQL_DATE_STRUCT` little-endian layout.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(6);
        bytes.extend_from_slice(&self.year.to_le_bytes());
        bytes.extend_from_slice(&self.month.to_le_bytes());
        bytes.extend_from_slice(&self.day.to_le_bytes());
        bytes
    }
}

/// A `SQL_TIME_STRUCT` value: a time of day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Time {
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

impl Time {
    /// Parse `HH:MM:SS`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let invalid = || format!("value.time must be HH:MM:SS, got {text:?}");
        let mut parts = text.split(':');
        let hour = parse_part::<u16>(parts.next(), &invalid)?.ok_or_else(invalid)?;
        let minute = parse_part::<u16>(parts.next(), &invalid)?.ok_or_else(invalid)?;
        let second = parse_part::<u16>(parts.next(), &invalid)?.ok_or_else(invalid)?;
        if parts.next().is_some() || hour > 23 || minute > 59 || second > 59 {
            return Err(invalid());
        }
        Ok(Self {
            hour,
            minute,
            second,
        })
    }

    /// The 6-byte `SQL_TIME_STRUCT` little-endian layout.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(6);
        bytes.extend_from_slice(&self.hour.to_le_bytes());
        bytes.extend_from_slice(&self.minute.to_le_bytes());
        bytes.extend_from_slice(&self.second.to_le_bytes());
        bytes
    }
}

fn parse_part<T: std::str::FromStr>(
    part: Option<&str>,
    invalid: &impl Fn() -> String,
) -> Result<Option<T>, String> {
    let Some(part) = part else {
        return Ok(None);
    };
    if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(invalid());
    }
    part.parse().map(Some).map_err(|_| invalid())
}

fn parse_fraction(digits: &str, invalid: &impl Fn() -> String) -> Result<u32, String> {
    if digits.is_empty() || digits.len() > 9 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(invalid());
    }
    let padded = format!("{digits:0<9}");
    padded.parse().map_err(|_| invalid())
}

/// A typed C value. The variant names the value's kind so the runner builds the
/// buffer from the value itself, not from a placeholder.
#[derive(Debug, Clone, PartialEq)]
pub enum ParameterValue {
    /// Character text: active-code-page bytes for `SQL_C_CHAR` and UTF-16LE for
    /// `SQL_C_WCHAR`.
    Text(String),
    /// A 32-bit signed integer (`SQL_C_SLONG`).
    Integer(i32),
    /// A 32-bit IEEE float (`SQL_C_FLOAT`).
    Float(f32),
    /// A 64-bit IEEE double (`SQL_C_DOUBLE`).
    Double(f64),
    /// A `SQL_DATE_STRUCT` (`SQL_C_TYPE_DATE`).
    Date(Date),
    /// A `SQL_TIME_STRUCT` (`SQL_C_TYPE_TIME`).
    Time(Time),
    /// A `SQL_TIMESTAMP_STRUCT` (`SQL_C_TYPE_TIMESTAMP`).
    Timestamp(Timestamp),
}

impl ParameterValue {
    /// Parse the fixture's single-variant typed object.
    pub fn parse(value: &serde_json::Value) -> Result<Self, String> {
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
            "integer" => {
                let number = payload
                    .as_i64()
                    .ok_or_else(|| "value.integer must be a number".to_owned())?;
                i32::try_from(number)
                    .map(Self::Integer)
                    .map_err(|_| format!("value.integer {number} does not fit SQL_C_SLONG"))
            }
            "double" => payload
                .as_f64()
                .map(Self::Double)
                .ok_or_else(|| "value.double must be a number".to_owned()),
            "float" => payload
                .as_f64()
                .map(|number| Self::Float(number as f32))
                .ok_or_else(|| "value.float must be a number".to_owned()),
            "date" => payload
                .as_str()
                .ok_or_else(|| "value.date must be a string".to_owned())
                .and_then(Date::parse)
                .map(Self::Date),
            "time" => payload
                .as_str()
                .ok_or_else(|| "value.time must be a string".to_owned())
                .and_then(Time::parse)
                .map(Self::Time),
            "timestamp" => payload
                .as_str()
                .ok_or_else(|| "value.timestamp must be a string".to_owned())
                .and_then(Timestamp::parse)
                .map(Self::Timestamp),
            other => Err(format!("unknown value variant '{other}'")),
        }
    }

    /// Whether the value's C type matches the binding's `ValueType`.
    pub fn matches_type(&self, value_type: SQLSMALLINT) -> bool {
        match self {
            Self::Text(_) => value_type == SQL_C_CHAR || value_type == SQL_C_WCHAR,
            Self::Integer(_) => value_type == SQL_C_SLONG,
            Self::Float(_) => value_type == SQL_C_FLOAT,
            Self::Double(_) => value_type == SQL_C_DOUBLE,
            Self::Date(_) => value_type == SQL_C_TYPE_DATE,
            Self::Time(_) => value_type == SQL_C_TYPE_TIME,
            Self::Timestamp(_) => value_type == SQL_C_TYPE_TIMESTAMP,
        }
    }
}

/// A parameter case with its typed bindings.
#[derive(Debug, Clone, PartialEq)]
pub struct ParameterCase {
    pub name: String,
    pub sql: String,
    pub ordered: bool,
    pub parameters: Vec<ParameterBinding>,
    pub columns: Vec<String>,
    pub expected: Vec<Vec<String>>,
}

/// One input binding for `SQLBindParameter`.
#[derive(Debug, Clone, PartialEq)]
pub struct ParameterBinding {
    pub number: SQLUSMALLINT,
    pub input_output_type: SQLSMALLINT,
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
    parameter_cases_from(&parameter_baselines_path())
}

/// Every parameter case loaded from `path`, validated and with each typed
/// value parsed.
pub fn parameter_cases_from(path: &Path) -> Result<Vec<ParameterCase>, String> {
    let document = load(path)?;
    validate_at(&document, path)?;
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
                        input_output_type: SQL_PARAM_INPUT,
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

#[cfg(test)]
fn validate(document: &ParameterBaselineDocument) -> Result<(), String> {
    validate_at(document, &parameter_baselines_path())
}

fn validate_at(document: &ParameterBaselineDocument, path: &Path) -> Result<(), String> {
    if document.schema_version != PARAMETER_SCHEMA_VERSION {
        return Err(format!(
            "{}: unsupported schemaVersion {}; expected {PARAMETER_SCHEMA_VERSION}",
            path.display(),
            document.schema_version
        ));
    }
    if document.cases.is_empty() {
        return Err(format!("{}: no parameter cases", path.display()));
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
            vec![binding(1, serde_json::json!({"binary": "00"}))],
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
    fn typed_numeric_and_timestamp_values_parse() {
        assert_eq!(
            ParameterValue::parse(&serde_json::json!({"integer": -7})).expect("integer"),
            ParameterValue::Integer(-7)
        );
        assert_eq!(
            ParameterValue::parse(&serde_json::json!({"double": 2.5})).expect("double"),
            ParameterValue::Double(2.5)
        );
        assert_eq!(
            ParameterValue::parse(&serde_json::json!({"float": 3.0})).expect("float"),
            ParameterValue::Float(3.0)
        );
        assert_eq!(
            ParameterValue::parse(&serde_json::json!({"date": "2023-01-15"})).expect("date"),
            ParameterValue::Date(Date {
                year: 2023,
                month: 1,
                day: 15,
            })
        );
        assert_eq!(
            ParameterValue::parse(&serde_json::json!({"time": "10:30:00"})).expect("time"),
            ParameterValue::Time(Time {
                hour: 10,
                minute: 30,
                second: 0,
            })
        );
        assert_eq!(
            ParameterValue::parse(&serde_json::json!({"timestamp": "2023-01-01T00:00:00"}))
                .expect("timestamp"),
            ParameterValue::Timestamp(Timestamp {
                year: 2023,
                month: 1,
                day: 1,
                hour: 0,
                minute: 0,
                second: 0,
                fraction: 0,
            })
        );
    }

    #[test]
    fn malformed_timestamps_are_rejected() {
        for text in [
            "2023-01-01",
            "2023-13-01T00:00:00",
            "2023-01-01T24:00:00",
            "2023-01-01T00:00:00.1234567890",
            "not-a-timestamp",
        ] {
            let error = ParameterValue::parse(&serde_json::json!({"timestamp": text}))
                .expect_err("malformed timestamp");
            assert!(error.contains("timestamp"), "{text}: {error}");
        }
    }

    #[test]
    fn typed_values_require_their_c_type() {
        assert!(ParameterValue::Integer(0).matches_type(SQL_C_SLONG));
        assert!(!ParameterValue::Integer(0).matches_type(SQL_C_DOUBLE));
        assert!(ParameterValue::Double(0.0).matches_type(SQL_C_DOUBLE));
        assert!(ParameterValue::Float(0.0).matches_type(SQL_C_FLOAT));
        assert!(!ParameterValue::Float(0.0).matches_type(SQL_C_DOUBLE));
        assert!(
            ParameterValue::Date(Date {
                year: 2023,
                month: 1,
                day: 1,
            })
            .matches_type(SQL_C_TYPE_DATE)
        );
        assert!(
            ParameterValue::Time(Time {
                hour: 1,
                minute: 2,
                second: 3,
            })
            .matches_type(SQL_C_TYPE_TIME)
        );
        assert!(
            ParameterValue::Timestamp(Timestamp::parse("2023-01-01T00:00:00").unwrap())
                .matches_type(SQL_C_TYPE_TIMESTAMP)
        );
        assert!(ParameterValue::Text(String::new()).matches_type(SQL_C_CHAR));
        assert!(ParameterValue::Text(String::new()).matches_type(SQL_C_WCHAR));
        assert!(!ParameterValue::Text(String::new()).matches_type(SQL_C_SLONG));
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
