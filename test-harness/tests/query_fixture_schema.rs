//! Red contract tests for the query-fixture schema v2 and the NULL-aware
//! comparator.
//!
//! These pin the public API proposed in
//! `docs/test-specs/phase-0/query-fixture-schema.md`: the dual-version loader,
//! the metadata/NULL/readAs/parameter model, and `compare_query_rows`. They
//! do not compile until the coder extends `query_baselines`.

use flex_odbc_test_harness::parameter_baselines::ParameterValue;
use flex_odbc_test_harness::query_baselines::{
    ColumnMetadata, QueryCase, ReadMode, compare_query_rows, load_query_cases, parse_query_cases,
    query_baselines_path, query_cases,
};
use serde_json::{Value, json};

fn parse(document: &Value) -> Result<Vec<QueryCase>, String> {
    parse_query_cases(&document.to_string())
}

fn reject(document: &Value) -> String {
    match parse(document) {
        Ok(cases) => panic!(
            "document should be rejected, but it parsed {} case(s)",
            cases.len()
        ),
        Err(error) => error,
    }
}

fn v1_document() -> Value {
    json!({
        "schemaVersion": 1,
        "cases": [{
            "name": "legacy_columns",
            "sql": "select region, amount from totals",
            "ordered": true,
            "columns": ["region", "amount"],
            "rows": [["CA", "50.25"], ["DE", "300.00"]]
        }]
    })
}

fn v2_document() -> Value {
    json!({
        "schemaVersion": 2,
        "cases": [{
            "name": "typed_case",
            "sql": "select country, revenue from sales where customer_id = ? and country = ?",
            "ordered": true,
            "readAs": "wchar",
            "parameters": [
                integer_binding(1),
                {
                    "number": 2,
                    "valueType": 1,
                    "parameterType": 12,
                    "columnSize": 20,
                    "decimalDigits": 0,
                    "value": { "text": "CA" }
                }
            ],
            "columns": [
                {
                    "name": "country",
                    "typeCode": 12,
                    "columnSize": 20,
                    "decimalDigits": 0,
                    "nullable": false
                },
                {
                    "name": "revenue",
                    "typeCode": 8,
                    "columnSize": 15,
                    "decimalDigits": 2,
                    "nullable": true
                }
            ],
            "rows": [["CA", "50.25"], ["DE", null]]
        }]
    })
}

fn integer_binding(number: u64) -> Value {
    json!({
        "number": number,
        "valueType": -16,
        "parameterType": 4,
        "columnSize": 10,
        "decimalDigits": 0,
        "value": { "integer": 3 }
    })
}

fn option_rows(rows: &[&[Option<&str>]]) -> Vec<Vec<Option<String>>> {
    rows.iter()
        .map(|row| row.iter().map(|cell| cell.map(str::to_owned)).collect())
        .collect()
}

#[test]
fn checked_in_v1_baseline_loads_with_three_cases_and_no_metadata() {
    let cases = query_cases().expect("checked-in v1 baseline loads");
    assert_eq!(cases.len(), 3, "unexpected golden query set");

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
        assert_eq!(case.read_as, ReadMode::Char, "{} readAs", case.name);
        assert!(case.parameters.is_empty(), "{} parameters", case.name);
        assert!(
            case.columns.iter().all(|column| column.metadata.is_none()),
            "{} should have no v2 metadata",
            case.name
        );
        assert!(
            case.expected
                .iter()
                .all(|row| row.iter().all(|cell| cell.is_some())),
            "{} should have no NULL cells",
            case.name
        );
    }
}

#[test]
fn load_query_cases_reads_the_checked_in_v1_path() {
    let cases = load_query_cases(&query_baselines_path()).expect("checked-in path loads");
    assert_eq!(cases.len(), 3);
}

#[test]
fn v1_text_columns_and_cells_map_into_the_new_model() {
    let cases = parse(&v1_document()).expect("v1 document should load");
    assert_eq!(cases.len(), 1);
    let case = &cases[0];

    assert_eq!(case.name, "legacy_columns");
    assert!(case.ordered);
    assert_eq!(case.columns.len(), 2);
    assert_eq!(case.columns[0].name, "region");
    assert!(case.columns[0].metadata.is_none());
    assert_eq!(case.columns[1].name, "amount");
    assert!(case.columns[1].metadata.is_none());
    assert_eq!(
        case.expected,
        vec![
            vec![Some("CA".to_owned()), Some("50.25".to_owned())],
            vec![Some("DE".to_owned()), Some("300.00".to_owned())],
        ]
    );
    assert_eq!(case.read_as, ReadMode::Char);
    assert!(case.parameters.is_empty());
}

#[test]
fn v2_document_parses_object_columns_nulls_read_as_and_parameters() {
    let cases = parse(&v2_document()).expect("v2 document should load");
    assert_eq!(cases.len(), 1);
    let case = &cases[0];

    assert_eq!(case.name, "typed_case");
    assert_eq!(case.read_as, ReadMode::Wchar);

    assert_eq!(case.parameters.len(), 2);
    assert_eq!(case.parameters[0].number, 1);
    assert_eq!(case.parameters[0].value, ParameterValue::Integer(3));
    assert_eq!(case.parameters[1].number, 2);
    assert_eq!(
        case.parameters[1].value,
        ParameterValue::Text("CA".to_owned())
    );

    assert_eq!(case.columns.len(), 2);
    assert_eq!(case.columns[0].name, "country");
    assert_eq!(
        case.columns[0].metadata,
        Some(ColumnMetadata {
            type_code: 12,
            column_size: 20,
            decimal_digits: 0,
            nullable: false,
        })
    );
    assert_eq!(case.columns[1].name, "revenue");
    assert_eq!(
        case.columns[1].metadata,
        Some(ColumnMetadata {
            type_code: 8,
            column_size: 15,
            decimal_digits: 2,
            nullable: true,
        })
    );

    assert_eq!(case.expected[0][0], Some("CA".to_owned()));
    assert_eq!(case.expected[0][1], Some("50.25".to_owned()));
    assert_eq!(case.expected[1][0], Some("DE".to_owned()));
    assert_eq!(case.expected[1][1], None);
}

#[test]
fn v2_read_as_defaults_to_char() {
    let mut document = v2_document();
    document["cases"][0]
        .as_object_mut()
        .expect("case object")
        .remove("readAs");
    let cases = parse(&document).expect("v2 document without readAs should load");
    assert_eq!(cases[0].read_as, ReadMode::Char);
}

#[test]
fn unsupported_schema_version_is_rejected() {
    for version in [0, 3] {
        let mut document = v1_document();
        document["schemaVersion"] = json!(version);
        let error = reject(&document);
        assert!(
            error.contains("schemaVersion"),
            "version {version}: {error}"
        );
    }
}

#[test]
fn v1_object_columns_are_rejected() {
    let mut document = v1_document();
    document["cases"][0]["columns"] = json!([{
        "name": "region",
        "typeCode": 12,
        "columnSize": 20,
        "decimalDigits": 0,
        "nullable": false
    }]);
    document["cases"][0]["rows"] = json!([["CA"]]);
    let _ = reject(&document);
}

#[test]
fn v1_null_cells_are_rejected() {
    let mut document = v1_document();
    document["cases"][0]["rows"][0][1] = Value::Null;
    let _ = reject(&document);
}

#[test]
fn v1_read_as_is_rejected() {
    let mut document = v1_document();
    document["cases"][0]["readAs"] = json!("char");
    let _ = reject(&document);
}

#[test]
fn v1_parameters_are_rejected() {
    let mut document = v1_document();
    document["cases"][0]["parameters"] = json!([integer_binding(1)]);
    let _ = reject(&document);
}

#[test]
fn v2_string_columns_are_rejected() {
    let mut document = v2_document();
    document["cases"][0]["columns"] = json!(["country", "revenue"]);
    document["cases"][0]["rows"] = json!([["CA", "1"]]);
    let _ = reject(&document);
}

#[test]
fn v2_columns_missing_metadata_fields_are_rejected() {
    for field in ["typeCode", "columnSize", "decimalDigits", "nullable"] {
        let mut document = v2_document();
        let removed = document["cases"][0]["columns"][0]
            .as_object_mut()
            .expect("column object")
            .remove(field);
        assert!(removed.is_some(), "the fixture should carry {field}");
        let _ = reject(&document);
    }
}

#[test]
fn unknown_read_as_is_rejected() {
    let mut document = v2_document();
    document["cases"][0]["readAs"] = json!("bytes");
    let _ = reject(&document);
}

#[test]
fn ragged_rows_are_rejected() {
    let mut document = v2_document();
    document["cases"][0]["rows"] = json!([["CA"]]);
    let _ = reject(&document);

    // A NULL is a cell: one NULL against two columns is still ragged.
    let mut document = v2_document();
    document["cases"][0]["rows"] = json!([[null]]);
    let _ = reject(&document);
}

#[test]
fn duplicate_case_names_are_rejected() {
    let mut document = v2_document();
    let duplicate = document["cases"][0].clone();
    document["cases"]
        .as_array_mut()
        .expect("cases array")
        .push(duplicate);
    let _ = reject(&document);
}

#[test]
fn parameter_numbers_must_be_one_based_and_unique() {
    let mut document = v2_document();
    document["cases"][0]["parameters"][0]["number"] = json!(0);
    let _ = reject(&document);

    let mut document = v2_document();
    document["cases"][0]["parameters"][1]["number"] = json!(1);
    let _ = reject(&document);
}

#[test]
fn empty_name_empty_sql_and_no_columns_are_rejected() {
    let mut document = v2_document();
    document["cases"][0]["name"] = json!("  ");
    let _ = reject(&document);

    let mut document = v2_document();
    document["cases"][0]["sql"] = json!("  ");
    let _ = reject(&document);

    let mut document = v2_document();
    document["cases"][0]["columns"] = json!([]);
    document["cases"][0]["rows"] = json!([]);
    let _ = reject(&document);
}

#[test]
fn expected_null_requires_a_null_actual() {
    let expected = option_rows(&[&[None]]);
    let actual = option_rows(&[&[Some("CA")]]);
    let _ = compare_query_rows(&actual, &expected, true)
        .expect_err("a text cell must not satisfy an expected NULL");
}

#[test]
fn expected_text_requires_a_text_actual() {
    let expected = option_rows(&[&[Some("CA")]]);
    let actual = option_rows(&[&[None]]);
    let _ = compare_query_rows(&actual, &expected, true)
        .expect_err("a NULL cell must not satisfy an expected text");
}

#[test]
fn matching_null_cells_compare_equal() {
    let expected = option_rows(&[&[None, Some("50.25")]]);
    let actual = option_rows(&[&[None, Some("50.25")]]);
    compare_query_rows(&actual, &expected, true).expect("matching NULLs should compare equal");
}

#[test]
fn non_null_cells_keep_the_existing_comparison_rules() {
    let expected = option_rows(&[&[Some("400.00"), Some("true"), Some("CA")]]);
    let actual = option_rows(&[&[Some("400"), Some("1"), Some("CA")]]);
    compare_query_rows(&actual, &expected, true)
        .expect("numeric and boolean cells should normalize");

    let expected = option_rows(&[&[Some("CA")]]);
    let actual = option_rows(&[&[Some("CB")]]);
    let _ = compare_query_rows(&actual, &expected, true)
        .expect_err("text cells should compare exactly");
}

#[test]
fn unordered_comparison_ignores_row_order_with_nulls() {
    let expected = option_rows(&[&[None], &[Some("1")]]);
    let actual = option_rows(&[&[Some("1")], &[None]]);
    compare_query_rows(&actual, &expected, false).expect("unordered rows should match");
}
