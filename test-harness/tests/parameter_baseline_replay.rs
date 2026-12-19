//! SDK conformance: the golden parameter cases through the mock sidecar.
//!
//! This is the same suite the harness `--parameters` tier runs against the real
//! Rust/C#/Java samples. The mock substitutes the bound value into its
//! parameterized customer lookup, so here it validates the SDK's
//! bind -> execute -> fetch -> get-data translation.

#![allow(clippy::too_many_lines)]

use flex_odbc_test_harness::*;

#[test]
fn golden_parameter_cases_against_the_mock() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let cases = parameter_baselines::parameter_cases().expect("parameter baselines load");
    assert_eq!(cases.len(), 2, "unexpected golden parameter set");
    let names: Vec<&str> = cases.iter().map(|case| case.name.as_str()).collect();
    assert_eq!(names, ["customer_lookup_carol", "customer_lookup_frank"]);

    let outcomes =
        parameter_baseline_replay::run_parameter_cases(&LibraryDriver::default(), &cases);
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
        "parameter tier failures: {}",
        failures.join("; ")
    );
}
