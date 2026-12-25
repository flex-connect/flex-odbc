//! P10/P14 pin tests: the release baselines and the ADR 0016 §5 sentence.

#![allow(clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use flex_odbc_perf::MachineTag;
use flex_odbc_perf::report::{PhaseReport, compare, parse_baseline};

fn baseline_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("baselines")
        .join(name)
}

fn load_baseline(name: &str) -> (String, Value) {
    let path = baseline_path(name);
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let value: Value =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{name} parses: {error}"));
    (text, value)
}

fn assert_string_field(object: &serde_json::Map<String, Value>, name: &str, key: &str) -> String {
    let value = object
        .get(key)
        .unwrap_or_else(|| panic!("{name} has {key}"))
        .as_str()
        .unwrap_or_else(|| panic!("{name} {key} is a string"));
    assert!(!value.is_empty(), "{name} {key} is non-empty");
    value.to_owned()
}

fn assert_common(name: &str, value: &Value, scan_rows: u64) -> serde_json::Map<String, Value> {
    let object = value.as_object().expect("a report object");
    assert_eq!(value["schema"].as_u64(), Some(1), "{name} schema");
    assert_eq!(value["iterations"].as_u64(), Some(30), "{name} iterations");
    assert_eq!(value["warmup"].as_u64(), Some(5), "{name} warmup");
    assert_eq!(
        value["scan_rows"].as_u64(),
        Some(scan_rows),
        "{name} scan_rows"
    );
    assert_eq!(
        value["environments"].as_u64(),
        Some(4),
        "{name} environments"
    );
    assert_eq!(value["cargo_profile"], "release", "{name} profile");

    let generated_at = value["generated_at"]
        .as_str()
        .unwrap_or_else(|| panic!("{name} generated_at is a string"));
    assert!(!generated_at.is_empty(), "{name} generated_at is non-empty");

    let tag = value["machine_tag"]
        .as_object()
        .unwrap_or_else(|| panic!("{name} machine_tag is an object"));
    assert_eq!(
        tag.get("cargo_profile").and_then(Value::as_str),
        Some("release"),
        "{name} tag profile"
    );
    // The identity keys (`commit`, `cpu`, and any artifact digest) are recorded
    // in the baseline's machine_tag for provenance only: tag matching ignores
    // them in every comparison, so a runner's own values never mismatch.
    for key in ["os", "os_build", "arch", "cpu", "rustc", "commit"] {
        assert_string_field(tag, name, key);
    }
    assert_eq!(
        tag.get("os").and_then(Value::as_str),
        Some("windows"),
        "{name} tag os"
    );
    assert!(
        tag.get("logical_cores")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            >= 1,
        "{name} tag logical_cores"
    );
    assert!(
        tag.get("ram_bytes").and_then(Value::as_u64).unwrap_or(0) > 0,
        "{name} tag ram_bytes"
    );
    for (key, expected) in [
        ("iterations", 30u64),
        ("warmup", 5),
        ("scan_rows", scan_rows),
        ("environments", 4),
    ] {
        assert_eq!(
            tag.get(key).and_then(Value::as_u64),
            Some(expected),
            "{name} tag {key}"
        );
    }
    assert_eq!(
        tag.get("mock_mode").and_then(Value::as_str),
        value["mock_mode"].as_str(),
        "{name} tag mock_mode"
    );

    for key in [
        "dll_sha256",
        "jar_sha256",
        "dm_version",
        "driver_registered",
    ] {
        assert!(!object.contains_key(key), "{name} carries top-level {key}");
    }
    for key in ["jar_sha256", "dm_version", "driver_registered"] {
        assert!(!tag.contains_key(key), "{name} tag carries {key}");
    }

    let phases = value["phases"]
        .as_array()
        .unwrap_or_else(|| panic!("{name} phases is an array"));
    for phase in phases {
        let phase_name = phase["name"]
            .as_str()
            .unwrap_or_else(|| panic!("{name} phase name is a string"));
        assert!(
            phase["samples"].is_u64(),
            "{name} {phase_name} samples is an integer"
        );
        for metric in ["p50_ns", "p95_ns", "p99_ns", "throughput_per_sec"] {
            let number = phase[metric]
                .as_f64()
                .unwrap_or_else(|| panic!("{name} {phase_name} {metric} is a JSON number"));
            assert!(
                number.is_finite() && number >= 0.0,
                "{name} {phase_name} {metric} = {number}"
            );
        }
    }
    tag.clone()
}

fn phase_names(value: &Value) -> Vec<&str> {
    value["phases"]
        .as_array()
        .expect("a phase array")
        .iter()
        .map(|phase| phase["name"].as_str().expect("a phase name"))
        .collect()
}

#[test]
fn release_baselines_are_valid() {
    // Local release baseline.
    let (local_text, local) = load_baseline("local-release.json");
    let local_tag = assert_common("local-release.json", &local, 1_000_000);
    let local_object = local.as_object().expect("a report object");
    assert_eq!(local["mode"], "local");
    assert_eq!(local["mock_mode"], "none");
    assert!(
        !local_tag.contains_key("dll_sha256"),
        "local-release.json tag carries dll_sha256"
    );
    for key in ["target", "transport", "sidecar"] {
        assert!(
            !local_object.contains_key(key),
            "local-release.json carries top-level {key}"
        );
        assert!(
            !local_tag.contains_key(key),
            "local-release.json tag carries {key}"
        );
    }
    assert_eq!(
        phase_names(&local),
        flex_odbc_perf::PHASES,
        "local-release.json phase order"
    );
    for phase in local["phases"].as_array().expect("a phase array") {
        assert_eq!(
            phase["samples"].as_u64(),
            Some(30),
            "{} samples",
            phase["name"]
        );
    }
    let parsed_local = parse_baseline(&local_text).expect("local-release.json parses");
    assert_eq!(parsed_local.phases.len(), flex_odbc_perf::PHASES.len());

    // Mock release baseline.
    let (mock_text, mock) = load_baseline("mock-release.json");
    let mock_tag = assert_common("mock-release.json", &mock, 100_000);
    assert_eq!(mock["mode"], "mock");
    assert_eq!(mock["mock_mode"], "ok");
    assert_eq!(mock["target"], "mock");
    assert_eq!(mock["transport"], "dll");
    assert_eq!(mock_tag.get("target").and_then(Value::as_str), Some("mock"));
    assert_eq!(
        mock_tag.get("transport").and_then(Value::as_str),
        Some("dll")
    );
    // The DLL digest is provenance only: identity keys are ignored in every
    // comparison.
    let dll_sha256 = assert_string_field(&mock_tag, "mock-release.json", "dll_sha256");
    assert_eq!(dll_sha256.len(), 64, "mock-release.json dll_sha256 length");
    assert!(
        dll_sha256.chars().all(|c| c.is_ascii_hexdigit()),
        "mock-release.json dll_sha256 is hex"
    );
    assert_eq!(
        phase_names(&mock),
        flex_odbc_perf::mock::PHASES,
        "mock-release.json phase order"
    );

    let mut non_scan_non_lob = 0;
    for phase in mock["phases"].as_array().expect("a phase array") {
        let name = phase["name"].as_str().expect("a phase name");
        let samples = phase["samples"].as_u64().expect("a sample count");
        let expected = match name {
            "mock.scan.getdata.call" => Some(800_000),
            "mock.scan.getdata.page100" => Some(1_000),
            "mock.scan.bindcol.call" => Some(100_000),
            "mock.scan.bindcol.page100" => Some(1_000),
            "mock.lob.getdata.page" => Some(30),
            "mock.lob.getdata.call" => Some(2_400),
            _ => None,
        };
        match expected {
            Some(expected) => assert_eq!(samples, expected, "{name} samples"),
            None => {
                non_scan_non_lob += 1;
                assert_eq!(samples, 30, "{name} samples");
            }
        }
    }
    assert_eq!(non_scan_non_lob, 22, "non-scan/non-LOB phase count");
    let parsed_mock = parse_baseline(&mock_text).expect("mock-release.json parses");
    assert_eq!(parsed_mock.phases.len(), flex_odbc_perf::mock::PHASES.len());

    // Cross-profile comparison is impossible: the tag key differs, so both
    // directions mismatch with no compared phases.
    let mock_phases: Vec<PhaseReport> =
        serde_json::from_value(mock["phases"].clone()).expect("mock phases deserialize");
    let mut debug_tag_value = mock["machine_tag"].clone();
    debug_tag_value["cargo_profile"] = Value::String("debug".to_owned());
    let debug_tag: MachineTag =
        serde_json::from_value(debug_tag_value).expect("a debug machine tag");
    let debug_vs_release =
        compare(&debug_tag, &mock_phases, &parsed_mock, &[]).expect("the comparison runs");
    assert!(!debug_vs_release.matched, "debug vs release matches");
    assert!(
        debug_vs_release.phases.is_empty(),
        "debug vs release compares no phases"
    );

    let release_tag: MachineTag =
        serde_json::from_value(mock["machine_tag"].clone()).expect("a release machine tag");
    let mut debug_baseline = parsed_mock;
    debug_baseline.machine_tag.insert(
        "cargo_profile".to_owned(),
        Value::String("debug".to_owned()),
    );
    let release_vs_debug =
        compare(&release_tag, &mock_phases, &debug_baseline, &[]).expect("the comparison runs");
    assert!(!release_vs_debug.matched, "release vs debug matches");
    assert!(
        release_vs_debug.phases.is_empty(),
        "release vs debug compares no phases"
    );
}

#[test]
fn adr_0016_names_dll_and_local_separately() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("docs")
        .join("adr")
        .join("0016-performance-benchmarking.md");
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // The ADR marks the two modes as inline code; match the sentence with the
    // markdown ticks removed.
    let plain = collapsed.replace('`', "");
    assert!(
        plain.contains("The gate runs --local and --target mock --dll <path> separately."),
        "ADR 0016 §5 names --local and --target mock --dll separately"
    );
    assert!(
        !text.contains("--dll --local"),
        "ADR 0016 has no --dll --local"
    );
    assert!(
        !text.contains("--local --dll"),
        "ADR 0016 has no --local --dll"
    );
}
