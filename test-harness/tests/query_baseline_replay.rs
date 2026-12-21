//! SDK conformance: the golden query cases through the mock sidecar.
//!
//! This is the same suite the harness `--queries` tier runs against the real
//! Rust/C#/Java samples. The mock serves the captured rows directly, so here it
//! validates the SDK's execute -> fetch -> get-data translation.

#![allow(clippy::too_many_lines)]

use flex_odbc_test_harness::*;

#[test]
fn golden_queries_against_the_mock() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let cases = query_baselines::query_cases().expect("query baselines load");
    assert_eq!(cases.len(), 10, "unexpected golden query set");
    for name in [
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
    ] {
        assert!(
            cases.iter().any(|case| case.name == name),
            "the golden set is missing {name}"
        );
    }

    let outcomes = query_baseline_replay::run_query_cases(&LibraryDriver::default(), &cases);
    assert_eq!(outcomes.len(), cases.len());

    let failures: Vec<String> = outcomes
        .iter()
        .filter_map(|outcome| {
            outcome
                .result
                .as_ref()
                .err()
                .map(|error| format!("{}: {error}", outcome.name))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "query tier failures: {}",
        failures.join("; ")
    );
}
