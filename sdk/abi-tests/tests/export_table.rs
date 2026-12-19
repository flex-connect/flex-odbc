//! Proves the real C ABI: loads `flex_odbc.dll` the way an ODBC Driver Manager
//! would and calls the exported symbols through their function pointers.
//!
//! Build the driver and the mock sidecar first (`scripts/test.ps1` does both).
//! Override the DLL location with `FLEX_ODBC_DLL`.

#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;

/// The checked-in driver export surface, shared with client-simulator and
/// `scripts/test.ps1`: one symbol per line, with an optional `direct` token.
const EXPORTED_SYMBOLS: &str = include_str!("../exported-symbols.txt");

/// Parse the shared export list: the first whitespace-delimited token is the
/// symbol, blank and `#` lines are skipped, and the only allowed second token is
/// exactly `direct`.
fn parse_export_list(text: &str) -> Vec<&str> {
    let mut symbols = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split_whitespace();
        let symbol = fields.next().expect("an export line names a symbol");
        if let Some(token) = fields.next() {
            assert!(
                token == "direct" && fields.next().is_none(),
                "exported-symbols.txt line {} has an invalid token: {line}",
                index + 1
            );
        }
        symbols.push(symbol);
    }
    symbols
}

/// The names in `expected` that `actual` lacks, and the names in `actual` that
/// `expected` lacks. Comparison is set-based and names are unique.
fn compare_exports(expected: &[&str], actual: &[&str]) -> (Vec<String>, Vec<String>) {
    let missing = expected
        .iter()
        .filter(|name| !actual.contains(name))
        .map(|name| (*name).to_string())
        .collect();
    let unexpected = actual
        .iter()
        .filter(|name| !expected.contains(name))
        .map(|name| (*name).to_string())
        .collect();
    (missing, unexpected)
}

#[test]
fn exports_all_entrypoints() {
    let library = library();

    for name in parse_export_list(EXPORTED_SYMBOLS) {
        let mut terminated = name.as_bytes().to_vec();
        terminated.push(0);
        // SAFETY: the placeholder signature is never called; we only verify the
        // symbol exists in the export table.
        let symbol: Result<Symbol<'_, unsafe extern "system" fn()>, _> =
            unsafe { library.get(&terminated) };
        assert!(symbol.is_ok(), "missing export: {name}");
    }
}

#[test]
fn exports_match_the_checked_in_list() {
    let expected = parse_export_list(EXPORTED_SYMBOLS);
    let path = dll_path();
    let bytes = std::fs::read(&path)
        .unwrap_or_else(|error| panic!("could not read {}: {error}", path.display()));
    let actual: Vec<String> = pe_export_names(&bytes).unwrap_or_else(|error| {
        panic!(
            "could not parse the PE exports of {}: {error}",
            path.display()
        )
    });
    let actual: Vec<&str> = actual.iter().map(String::as_str).collect();

    let test_dll = is_test_dll_path(&path);
    let (missing, _) = compare_exports(&expected, &actual);
    let unexpected = unexpected_export_names(test_dll, &expected, &actual);
    assert!(
        missing.is_empty(),
        "missing exports: {}",
        missing.join(", ")
    );
    assert!(
        unexpected.is_empty(),
        "unexpected exports: {}",
        unexpected.join(", ")
    );
    if test_dll {
        let missing_seams: Vec<&str> = TEST_SEAM_EXPORTS
            .iter()
            .copied()
            .filter(|name| !actual.contains(name))
            .collect();
        assert!(
            missing_seams.is_empty(),
            "test DLL is missing the test seam exports: {}",
            missing_seams.join(", ")
        );
    }
    eprintln!("abi tests: {} driver exports match", expected.len());
}

#[test]
fn test_seam_exports_are_allowed_only_for_the_test_dll() {
    let release = std::path::Path::new("target/release/flex_odbc.dll");
    let test_dll = std::path::Path::new("target/test-dll/debug/flex_odbc.dll");
    let expected = ["SQLAllocHandle"];
    assert!(!is_test_dll_path(release));
    assert!(is_test_dll_path(test_dll));
    assert!(is_test_dll_path(std::path::Path::new(
        "target/debug/flex_odbc_test.dll"
    )));

    let with_seam = ["SQLAllocHandle", "FlexOdbcTestSetTrustRoots"];
    assert_eq!(
        unexpected_export_names(false, &expected, &with_seam),
        vec!["FlexOdbcTestSetTrustRoots".to_string()]
    );
    assert!(unexpected_export_names(true, &expected, &with_seam).is_empty());

    let with_private = ["SQLAllocHandle", "fetch_forward_only"];
    assert_eq!(
        unexpected_export_names(false, &expected, &with_private),
        vec!["fetch_forward_only".to_string()]
    );

    let with_both_seams = [
        "SQLAllocHandle",
        "FlexOdbcTestSetTrustRoots",
        "FlexOdbcTestClearTrustRoots",
    ];
    assert!(unexpected_export_names(true, &expected, &with_both_seams).is_empty());

    let with_unknown_seam = ["SQLAllocHandle", "FlexOdbcTestOther"];
    assert_eq!(
        unexpected_export_names(true, &expected, &with_unknown_seam),
        vec!["FlexOdbcTestOther".to_string()]
    );
}

#[test]
fn compare_exports_reports_both_directions() {
    let expected = ["SQLAllocHandle", "SQLFreeHandle"];

    let actual = ["SQLAllocHandle", "SQLFreeHandle", "SQLAccidental"];
    let (missing, unexpected) = compare_exports(&expected, &actual);
    assert!(missing.is_empty(), "unexpected missing: {missing:?}");
    assert_eq!(unexpected, ["SQLAccidental"]);

    let actual = ["SQLAllocHandle"];
    let (missing, unexpected) = compare_exports(&expected, &actual);
    assert_eq!(missing, ["SQLFreeHandle"]);
    assert!(unexpected.is_empty(), "unexpected extras: {unexpected:?}");
}

#[test]
fn export_list_is_well_formed() {
    let symbols = parse_export_list(EXPORTED_SYMBOLS);
    assert!(!symbols.is_empty(), "the export list is empty");
    let mut seen = std::collections::HashSet::new();
    for symbol in &symbols {
        assert!(
            symbol.starts_with("SQL"),
            "{symbol} is not a SQL-prefixed export"
        );
        assert!(seen.insert(*symbol), "{symbol} is listed more than once");
    }
}

#[test]
#[should_panic(expected = "invalid token")]
fn export_list_rejects_an_unknown_token() {
    let _ = parse_export_list("SQLFoo bogus\n");
}
