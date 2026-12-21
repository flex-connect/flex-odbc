// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::panic)]
#![allow(clippy::too_many_lines)]

//! Red contract tests for the query-fixture schema v2 and the NULL-aware
//! comparator.
//!
//! These pin the public API proposed in
//! `docs/test-specs/phase-0/query-fixture-schema.md`: the dual-version loader,
//! the metadata/NULL/readAs/parameter model, and `compare_query_rows`. They
//! do not compile until the coder extends `query_baselines`.

use flex_odbc_test_harness::parameter_baselines::ParameterValue;
use flex_odbc_test_harness::query_baselines::{
    ColumnMetadata, ExecMode, QueryCase, ReadMode, compare_query_rows, load_query_cases,
    parse_query_cases, query_baselines_path, query_cases,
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
            "execAs": "wchar",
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
fn checked_in_v2_baseline_loads_with_the_edge_case_matrix() {
    let cases = query_cases().expect("checked-in v2 baseline loads");
    assert_eq!(cases.len(), 10, "unexpected golden query set");

    let mut names: Vec<&str> = cases.iter().map(|case| case.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        vec![
            "country_revenue",
            "customer_lookup_by_id",
            "customer_types",
            "empty_result",
            "longvarchar_200kb",
            "many_rows",
            "order_types",
            "scalar_edge_values",
            "unicode_wchar",
            "wide_text",
        ]
    );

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
            "{} should carry v2 metadata on every column",
            case.name
        );
        let expected_read = if case.name == "unicode_wchar" {
            ReadMode::Wchar
        } else {
            ReadMode::Char
        };
        assert_eq!(case.read_as, expected_read, "{} readAs", case.name);
        let expected_exec = if matches!(case.name.as_str(), "unicode_wchar" | "wide_text") {
            ExecMode::Wchar
        } else {
            ExecMode::Char
        };
        assert_eq!(case.exec_as, expected_exec, "{} execAs", case.name);
    }

    // customer_lookup_by_id: the one parameterized case, a single SQL_C_CHAR
    // binding into a SQL_INTEGER marker.
    let parameterized = by_name("customer_lookup_by_id");
    assert_eq!(parameterized.parameters.len(), 1);
    let binding = &parameterized.parameters[0];
    assert_eq!(binding.number, 1);
    assert_eq!(binding.value_type, 1, "SQL_C_CHAR");
    assert_eq!(binding.parameter_type, 4, "SQL_INTEGER");
    assert_eq!(binding.column_size, 10);
    assert_eq!(binding.decimal_digits, 0);
    assert_eq!(binding.value, ParameterValue::Text("3".to_owned()));

    // scalar_edge_values: NULL / min / max / zero / empty in one row.
    let scalar = by_name("scalar_edge_values");
    assert_eq!(scalar.columns.len(), 14);
    assert_eq!(scalar.expected.len(), 1);
    let row = &scalar.expected[0];
    assert_eq!(row[0], Some("-2147483648".to_owned()));
    assert_eq!(row[1], Some("2147483647".to_owned()));
    assert_eq!(row[2], Some("0".to_owned()));
    assert_eq!(row[3], None);
    assert_eq!(row[4], Some(String::new()), "empty text cell");
    assert_eq!(row[5], None);
    assert_eq!(row[6], Some("12345.67".to_owned()));
    assert_eq!(row[7], None);
    assert_eq!(row[8], Some("0.0".to_owned()));
    assert_eq!(row[9], None);
    assert_eq!(row[10], Some("1".to_owned()));
    assert_eq!(row[11], None);
    assert_eq!(row[12], Some("2024-01-02 03:04:05.123".to_owned()));
    assert_eq!(row[13], None);
    let type_codes: Vec<i16> = scalar
        .columns
        .iter()
        .map(|column| column.metadata.as_ref().expect("metadata").type_code)
        .collect();
    assert_eq!(
        type_codes,
        vec![4, 4, 4, 4, 12, 12, 3, 3, 6, 6, -7, -7, 93, 93],
        "integer, text, decimal, double, bit, timestamp"
    );

    // wide_text: an exec-wchar case read as char over the 256-byte part
    // boundary with a non-ASCII character the active code page can carry.
    let wide = by_name("wide_text");
    assert_eq!(wide.read_as, ReadMode::Char);
    assert_eq!(wide.exec_as, ExecMode::Wchar);
    assert_eq!(wide.columns.len(), 2);
    let long_text = wide.expected[0][0].as_deref().expect("long text");
    assert!(
        long_text.len() > 256,
        "wide_text must force a 01004 part read"
    );
    let accented = wide.expected[0][1].as_deref().expect("accented text");
    assert!(!accented.is_ascii(), "wide_text needs a non-ASCII value");

    // longvarchar_200kb: one 200,000-byte SQL_LONGVARCHAR row read as char,
    // forcing 01004 part reads across the 256-byte buffer.
    let long = by_name("longvarchar_200kb");
    assert_eq!(long.read_as, ReadMode::Char);
    assert_eq!(long.exec_as, ExecMode::Char);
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
    let long_value = long.expected[0][0].as_deref().expect("long value");
    assert_eq!(long_value.len(), 200_000);
    assert!(
        long_value.bytes().all(|byte| byte == b'a'),
        "longvarchar_200kb row must be 200,000 ASCII 'a' bytes"
    );

    // unicode_wchar: SQL_C_WCHAR read of accented and emoji text.
    let unicode = by_name("unicode_wchar");
    assert_eq!(unicode.read_as, ReadMode::Wchar);
    assert_eq!(unicode.exec_as, ExecMode::Wchar);
    assert_eq!(unicode.columns.len(), 2);
    assert!(
        unicode.expected[0]
            .iter()
            .all(|cell| cell.as_deref().is_some_and(|text| !text.is_ascii())),
        "unicode_wchar needs non-ASCII text in every cell"
    );

    // many_rows: a deterministic 3-way cross join of 3 customers, 7 orders,
    // 7 orders (147 rows), within one PAGE_SIZE = 500 page.
    let many = by_name("many_rows");
    assert_eq!(many.expected.len(), 147);
    assert_eq!(
        many.expected[0],
        vec![
            Some("1".to_owned()),
            Some("1001".to_owned()),
            Some("1001".to_owned())
        ]
    );
    assert_eq!(
        many.expected[146],
        vec![
            Some("3".to_owned()),
            Some("1007".to_owned()),
            Some("1007".to_owned())
        ]
    );

    // empty_result: a real three-column schema with zero rows.
    let empty = by_name("empty_result");
    assert_eq!(empty.columns.len(), 3);
    assert!(empty.expected.is_empty());
}

#[test]
fn checked_in_document_is_v2_with_metadata_for_every_case() {
    let text = std::fs::read_to_string(query_baselines_path()).expect("baseline text");
    let document: Value = serde_json::from_str(&text).expect("baseline JSON");
    assert_eq!(document["schemaVersion"], json!(2));
    assert_eq!(
        document["capturedWith"]["tool"],
        json!("sqlserver-baseline/2")
    );

    let cases = document["cases"].as_array().expect("cases array");
    assert_eq!(cases.len(), 10);
    for case in cases {
        let columns = case["columns"].as_array().expect("column array");
        assert!(!columns.is_empty());
        for column in columns {
            for field in [
                "name",
                "typeCode",
                "columnSize",
                "decimalDigits",
                "nullable",
            ] {
                assert!(
                    column.get(field).is_some(),
                    "case {:?} is missing column field {field}",
                    case["name"]
                );
            }
        }
    }
}

#[test]
fn load_query_cases_reads_the_checked_in_v2_path() {
    let cases = load_query_cases(&query_baselines_path()).expect("checked-in path loads");
    assert_eq!(cases.len(), 10);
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
    assert_eq!(case.exec_as, ExecMode::Wchar);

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
fn v2_exec_as_defaults_to_char() {
    let mut document = v2_document();
    document["cases"][0]
        .as_object_mut()
        .expect("case object")
        .remove("execAs");
    let cases = parse(&document).expect("v2 document without execAs should load");
    assert_eq!(cases[0].exec_as, ExecMode::Char);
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
fn v1_exec_as_is_rejected() {
    let mut document = v1_document();
    document["cases"][0]["execAs"] = json!("char");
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
fn unknown_exec_as_is_rejected() {
    let mut document = v2_document();
    document["cases"][0]["execAs"] = json!("bytes");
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
