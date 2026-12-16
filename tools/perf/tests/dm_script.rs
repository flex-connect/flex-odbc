//! The `scripts/perf.ps1` usage matrix and its report-only mock run.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

fn script() -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("scripts")
        .join("perf.ps1")
        .canonicalize()
        .expect("the perf script exists");
    // `canonicalize` yields a `\\?\` extended path, which `Push-Location`
    // rejects; strip the prefix.
    let text = path.to_string_lossy();
    PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
}

fn run(args: &[&str]) -> Output {
    Command::new("pwsh")
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(script())
        .args(args)
        .output()
        .expect("PowerShell runs")
}

#[test]
fn perf_script_validation() {
    // Each probe is a separate PowerShell process that exits during parameter
    // validation, so process startup dominates its work. Run the independent
    // probes together instead of one after another.
    let probes: &[(&[&str], &str)] = &[
        (&["-Provision"], "-Provision"),
        (&["-VerifyCleanup"], "-VerifyCleanup"),
        (&["-Dm", "-Target", "local"], "-Dm"),
        (&["-Dm", "-Dsn", ""], "-Dsn"),
        (&["-Dm", "-Dsn", "flex*"], "-Dsn"),
        (&["-Dm", "-DriverName", "flex*"], "-DriverName"),
        (&["-Dsn", "x"], "-Dsn"),
        (&["-Dll", "p"], "-Dll"),
        (&["-DriverName", "x"], "-DriverName"),
        (&["-Enforce"], "-Enforce"),
        (&["-RequireMatch"], "-RequireMatch"),
        (&["-Iterations", "0"], "-Iterations"),
        (&["-Warmup", "-1"], "-Warmup"),
        (&["-ScanRows", "5"], "-ScanRows"),
        (&["-Target", "mock", "-ScanRows", "0"], "-ScanRows"),
        (&["-Target", "bogus"], "-Target"),
        (&["-Target", "java/h2", "-Sidecar", ""], "-Sidecar"),
    ];
    std::thread::scope(|scope| {
        let outputs: Vec<_> = probes
            .iter()
            .map(|(args, _)| scope.spawn(move || run(args)))
            .collect();
        for ((args, named), output) in probes.iter().zip(outputs) {
            let output = output.join().expect("the probe process starts");
            assert_eq!(output.status.code(), Some(2), "args {args:?}");
            assert!(output.stdout.is_empty(), "stdout is empty for {args:?}");
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.contains(named),
                "stderr {stderr:?} names {named} for {args:?}"
            );
        }
    });

    // A plain mock run is report-only, unprivileged, and names the linked SDK.
    // Two 100-row pages exercise the paged scan without the tool's default
    // 1,000,000-row scan, which the scan phases run regardless of -Iterations
    // and -Warmup.
    let directory = tempfile::tempdir().expect("a temporary directory");
    let out = directory.path().join("mock.json");
    let output = run(&[
        "-Target",
        "mock",
        "-Iterations",
        "1",
        "-Warmup",
        "0",
        "-ScanRows",
        "200",
        "-Out",
        &out.display().to_string(),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty(), "stdout is empty");
    let text = fs::read_to_string(&out).expect("the report is written");
    let report: Value = serde_json::from_str(&text).expect("the report parses");
    assert_eq!(report["mode"], "mock");
    assert_eq!(report["transport"], "library");
    assert_eq!(report["machine_tag"]["transport"], "library");
    assert!(
        !report["machine_tag"]
            .as_object()
            .expect("a machine tag")
            .contains_key("dm_version")
    );

    // The bounded scan still crosses a page boundary.
    let phases = report["phases"].as_array().expect("a phase array");
    let samples = |name: &str| {
        phases
            .iter()
            .find(|phase| phase["name"] == name)
            .unwrap_or_else(|| panic!("the report has {name}"))["samples"]
            .as_u64()
            .expect("a sample count")
    };
    assert_eq!(samples("mock.scan.getdata.page"), 2);
    assert_eq!(samples("mock.scan.bindcol.page"), 2);
}

#[test]
fn perf_script_require_match() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let out = directory.path().join("mock.json");

    // A baseline recorded for another machine tag is a loud failure, not a
    // skipped comparison: the checked-in Java/H2 baseline is a sidecar run.
    let mismatched = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("baselines")
        .join("java-h2.json");
    let output = run(&[
        "-Target",
        "mock",
        "-Iterations",
        "1",
        "-Warmup",
        "0",
        "-ScanRows",
        "200",
        "-Compare",
        &mismatched.display().to_string(),
        "-RequireMatch",
        "-Out",
        &out.display().to_string(),
    ]);
    assert_eq!(
        output.status.code(),
        Some(4),
        "stderr {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("does not match this machine's tag"),
        "stderr {stderr:?}"
    );
    let report: Value =
        serde_json::from_str(&fs::read_to_string(&out).expect("the report is written"))
            .expect("the report parses");
    assert_eq!(report["comparison"]["matched"], false);
    assert!(
        report["comparison"]["phases"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // A baseline recorded on this machine matches, so -RequireMatch passes
    // even though the report is only compared, never enforced.
    let baseline = directory.path().join("baseline.json");
    fs::copy(&out, &baseline).expect("the report becomes a baseline");
    let output = run(&[
        "-Target",
        "mock",
        "-Iterations",
        "1",
        "-Warmup",
        "0",
        "-ScanRows",
        "200",
        "-Compare",
        &baseline.display().to_string(),
        "-RequireMatch",
        "-Out",
        &out.display().to_string(),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value =
        serde_json::from_str(&fs::read_to_string(&out).expect("the report is written"))
            .expect("the report parses");
    assert_eq!(report["comparison"]["matched"], true);
}
